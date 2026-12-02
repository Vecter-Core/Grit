//! M12/1.3 (2026-12-02): chia và lấy dư 128 bit (`/`, `%`) ở backend LLVM — trước đây `build` mã 3 ("chia 128 bit"). Hạ bằng chia dài dịch-trừ
//! inline (không `__udivti3`). Oracle: mô hình Rust ĐỘC LẬP (`/`, `%` của `u128`/`i128`) ⇄ thông dịch MIR ⇄ exe LLVM dev/release-o2.
//! 30 chương trình × 16 phép trên u128/i128 (nửa số phép) và mọi độ rộng khác; giá trị thiên về biên (0, ±1, MIN, MAX, 2^k, k·2^64).
#![cfg(feature = "llvm")]
use std::path::PathBuf;
use std::process::Command;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// (tên kiểu, số bit, có dấu)
const TYS: [(&str, u32, bool); 10] = [
    ("u8", 8, false),
    ("i8", 8, true),
    ("u16", 16, false),
    ("i16", 16, true),
    ("u32", 32, false),
    ("i32", 32, true),
    ("u64", 64, false),
    ("i64", 64, true),
    ("u128", 128, false),
    ("i128", 128, true),
];

fn bounds(bits: u32, signed: bool) -> (i128, u128) {
    // (min có dấu dạng i128, max dạng u128)
    if signed {
        let max = (1u128 << (bits - 1)) - 1;
        (-(max as i128) - 1, max)
    } else {
        (
            0,
            if bits == 128 {
                u128::MAX
            } else {
                (1u128 << bits) - 1
            },
        )
    }
}

/// giá trị toán học (i256 mô phỏng bằng (âm?, |x|) không cần: dùng i128 cho có dấu, u128 cho không dấu)
#[derive(Clone, Copy)]
enum V {
    S(i128),
    U(u128),
}

fn gen_v(r: &mut Rng, bits: u32, signed: bool) -> V {
    let (min, max) = bounds(bits, signed);
    let pick = r.below(8);
    if signed {
        let v: i128 = match pick {
            0 => 0,
            1 => 1,
            2 => -1,
            3 => min,
            4 => max as i128,
            5 => 1i128 << r.below(u64::from(bits - 1)),
            6 => -(1i128 << r.below(u64::from(bits - 1))),
            _ => {
                let raw = (u128::from(r.next()) << 64 | u128::from(r.next())) as i128;
                let sh = 128 - bits + r.below(u64::from(bits)) as u32;
                raw >> sh.min(127)
            }
        };
        V::S(v.clamp(min, max as i128))
    } else {
        let v: u128 = match pick {
            0 => 0,
            1 => 1,
            2 => 2,
            3 => max,
            4 => max / 2 + 1,
            5 => 1u128 << r.below(u64::from(bits)),
            _ => {
                let raw = u128::from(r.next()) << 64 | u128::from(r.next());
                raw >> (128 - bits + r.below(u64::from(bits)) as u32).min(127)
            }
        };
        V::U(v.min(max))
    }
}

fn lit(v: V, ty: &str) -> String {
    match v {
        V::S(x) => format!("({x}{ty})"),
        V::U(x) => format!("{x}{ty}"),
    }
}

/// kết quả theo mô hình Rust (None nếu chia 0 hoặc MIN / -1: bị loại khi sinh)
fn model(op: &str, a: V, b: V, bits: u32) -> Option<V> {
    match (a, b) {
        (V::S(x), V::S(y)) => {
            if y == 0 || (y == -1 && x == bounds(bits, true).0) {
                return None; // chia 0 hoặc MIN / -1 và MIN % -1 (abort `overflow`)
            }
            let r = if op == "/" {
                x.checked_div(y)
            } else {
                x.checked_rem(y)
            };
            r.filter(|v| *v >= bounds(bits, true).0 && *v <= bounds(bits, true).1 as i128)
                .map(V::S)
        }
        (V::U(x), V::U(y)) => {
            if y == 0 {
                return None;
            }
            Some(V::U(if op == "/" { x / y } else { x % y }))
        }
        _ => unreachable!(),
    }
}

fn gritc_run(src: &str, backend: &str, profile: &str, tag: &str) -> serde_json::Value {
    let d = std::env::temp_dir().join(format!("gt-d128-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("tạo thư mục tạm");
    let f: PathBuf = d.join("prog.gt");
    std::fs::write(&f, src).expect("ghi");
    let o = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .args([
            "run",
            "--json",
            &format!("--backend={backend}"),
            &format!("--profile={profile}"),
        ])
        .arg(&f)
        .output()
        .expect("chạy gritc");
    let text = String::from_utf8_lossy(&o.stdout).into_owned();
    let line = text
        .lines()
        .rev()
        .find(|l| l.starts_with('{'))
        .unwrap_or("");
    let _ = std::fs::remove_dir_all(&d);
    serde_json::from_str(line).unwrap_or_else(|e| {
        panic!(
            "{backend}/{profile}: JSON hỏng ({e}): {text}\n{}\n{src}",
            String::from_utf8_lossy(&o.stderr)
        )
    })
}

const BACKENDS: [(&str, &str); 3] = [
    ("interpreter", "dev"),
    ("llvm", "dev"),
    ("llvm", "release-o2"),
];

#[test]
fn wide_division_and_remainder_match_an_independent_model() {
    let mut r = Rng(0x0D12_8A11);
    for case in 0..30 {
        let mut fns = String::new();
        let mut body = String::from("ƒ main() → u64 ! ∅ {\n  μr ≔ 0u64;\n");
        let mut want: u64 = 0;
        for i in 0..16u32 {
            let (ty, bits, signed) = if r.below(2) == 0 {
                TYS[8 + r.below(2) as usize]
            } else {
                TYS[r.below(10) as usize]
            };
            let op = ["/", "%"][r.below(2) as usize];
            let (mut a, mut b) = (gen_v(&mut r, bits, signed), gen_v(&mut r, bits, signed));
            // một nửa số ca: số bị chia lớn, số chia nhỏ hơn nhiều (thương nhiều bit)
            if r.below(2) == 0 {
                if let (V::U(x), V::U(y)) = (a, b) {
                    b = V::U(y >> r.below(u64::from(bits)).min(127));
                    a = V::U(x);
                }
            }
            for _ in 0..50 {
                if model(op, a, b, bits).is_some() {
                    break;
                }
                a = gen_v(&mut r, bits, signed);
                b = gen_v(&mut r, bits, signed);
            }
            if model(op, a, b, bits).is_none() {
                b = if signed { V::S(1) } else { V::U(1) };
            }
            let res = model(op, a, b, bits).expect("mô hình");
            let honest = r.below(4) != 0;
            let cmp = if honest {
                res
            } else {
                match res {
                    V::S(x) => V::S(if x == bounds(bits, true).1 as i128 {
                        x - 1
                    } else {
                        x + 1
                    }),
                    V::U(x) => V::U(if x == bounds(bits, false).1 {
                        x - 1
                    } else {
                        x + 1
                    }),
                }
            };
            if honest {
                want |= 1u64 << i;
            }
            fns.push_str(&format!(
                "ƒ o{i}(a: {ty}, b: {ty}) → {ty} ! ∅ {{ a {op} b }}\n"
            ));
            body.push_str(&format!(
                "  ⎇ o{i}({}, {}) == {} {{ r ← r + {}u64; }}\n",
                lit(a, ty),
                lit(b, ty),
                lit(cmp, ty),
                1u64 << i
            ));
        }
        body.push_str("  r\n}\n");
        let src = format!("{fns}{body}");
        for (backend, profile) in BACKENDS {
            let v = gritc_run(
                &src,
                backend,
                profile,
                &format!("{case}-{backend}-{profile}"),
            );
            let raw = v["run"]["value"].as_str().unwrap_or("");
            let got = raw
                .strip_prefix("Int(")
                .and_then(|s| s.split(',').next())
                .unwrap_or(raw);
            assert_eq!(
                got,
                want.to_string(),
                "ca {case} {backend}/{profile}: {v}\n{src}"
            );
        }
    }
}
