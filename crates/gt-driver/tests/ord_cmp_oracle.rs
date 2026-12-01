//! Kiểm kê GĐ1 (2026-11-30): `<`/`>`/`≤`/`≥` trên kiểu có `Ord` — M5 khai triển thành `Ord::cmp(&a, &b)` + so thẻ `Ordering`.
//! Oracle: mô hình Rust ĐỘC LẬP (`#[derive(PartialOrd, Ord)]`: thứ tự từ điển theo trường, biến thể theo thứ tự khai báo) ⇄ thông dịch MIR
//! ⇄ exe LLVM (dev và release-o2), 30 chương trình sinh ngẫu nhiên (hạt giống cố định), mỗi chương trình 16 phép so: trực tiếp trên giá trị
//! (struct, enum lồng struct) và qua hàm generic `T: Ord` nhận `&T`. Mẫu E2E: `tests/pass/ord_lt_generic_and_struct.gt`.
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

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct P {
    v: i8,
    w: u8,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum E {
    A,
    B(P),
}

fn gen_p(r: &mut Rng) -> P {
    P {
        v: r.below(3) as i8 - 1,
        w: r.below(3) as u8,
    }
}

fn gen_e(r: &mut Rng) -> E {
    if r.below(4) == 0 {
        E::A
    } else {
        E::B(gen_p(r))
    }
}

fn lit_p(p: &P) -> String {
    format!("(P {{ v: {}i8, w: {}u8 }})", p.v, p.w)
}

fn lit_e(e: &E) -> String {
    match e {
        E::A => "E::A".to_string(),
        E::B(p) => format!("E::B({})", lit_p(p)),
    }
}

const HEADER: &str = "\
▢ P { v: i8, w: u8 }
⊐ Ord for P {
  ƒ cmp(&self, o: &P) → Ordering ! ∅ {
    ⎇ self.v < o.v { Ordering::Less } ⇝ { ⎇ self.v > o.v { Ordering::Greater } ⇝ { ⎇ self.w < o.w { Ordering::Less } ⇝ { ⎇ self.w > o.w { Ordering::Greater } ⇝ { Ordering::Equal } } } }
  }
}
⊔ E { A, B(P) }
⊐ Ord for E {
  ƒ cmp(&self, o: &E) → Ordering ! ∅ {
    ⌥ self {
      E::A ↦ ⌥ o { E::A ↦ Ordering::Equal, E::B(_) ↦ Ordering::Less },
      E::B(x) ↦ ⌥ o { E::A ↦ Ordering::Greater, E::B(y) ↦ ⎇ x < y { Ordering::Less } ⇝ { ⎇ x > y { Ordering::Greater } ⇝ { Ordering::Equal } } },
    }
  }
}
ƒ lt<T: Ord>(a: &T, b: &T) → bool ! ∅ { a < b }
ƒ gt<T: Ord>(a: &T, b: &T) → bool ! ∅ { a > b }
ƒ le<T: Ord>(a: &T, b: &T) → bool ! ∅ { a <= b }
ƒ ge<T: Ord>(a: &T, b: &T) → bool ! ∅ { a >= b }
";

fn run(src: &str, backend: &str, profile: &str, tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("gt-ord-{}-{tag}", std::process::id()));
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
    assert_eq!(
        o.status.code(),
        Some(0),
        "{backend}/{profile}: {text}\n{}\n{src}",
        String::from_utf8_lossy(&o.stderr)
    );
    let line = text
        .lines()
        .rev()
        .find(|l| l.starts_with('{'))
        .unwrap_or("");
    let v: serde_json::Value = serde_json::from_str(line).expect("JSON");
    let raw = v["run"]["value"].as_str().unwrap_or("").to_string();
    let _ = std::fs::remove_dir_all(&d);
    raw.strip_prefix("Int(")
        .and_then(|s| s.split(',').next())
        .map_or(raw.clone(), str::to_string)
}

#[test]
fn ordering_operators_match_an_independent_model_on_both_backends() {
    let mut r = Rng(0x0DD5_0C3A);
    let (mut holds_n, mut total) = (0usize, 0usize);
    for case in 0..30 {
        let mut body = String::from("ƒ main() → u64 ! ∅ {\n  μr ≔ 0u64;\n");
        let mut want: u64 = 0;
        for i in 0..16u32 {
            let ops = ["<", ">", "<=", ">="];
            let k = r.below(4) as usize;
            let pick = |o: std::cmp::Ordering| match k {
                0 => o.is_lt(),
                1 => o.is_gt(),
                2 => o.is_le(),
                _ => o.is_ge(),
            };
            // nửa số phép so trên struct, nửa trên enum lồng struct; một phần ba qua hàm generic `T: Ord`
            let (la, lb, ord) = if r.below(2) == 0 {
                let a = gen_p(&mut r);
                let b = if r.below(3) == 0 {
                    a.clone()
                } else {
                    gen_p(&mut r)
                };
                (lit_p(&a), lit_p(&b), a.cmp(&b))
            } else {
                let a = gen_e(&mut r);
                let b = if r.below(3) == 0 {
                    a.clone()
                } else {
                    gen_e(&mut r)
                };
                (lit_e(&a), lit_e(&b), a.cmp(&b))
            };
            let cond = if r.below(3) == 0 {
                let f = ["lt", "gt", "le", "ge"][k];
                format!("{f}(&{la}, &{lb})")
            } else {
                format!("{la} {} {lb}", ops[k])
            };
            let holds = pick(ord);
            if holds {
                want |= 1u64 << i;
            }
            holds_n += usize::from(holds);
            total += 1;
            body.push_str(&format!("  ⎇ {cond} {{ r ← r + {}u64; }}\n", 1u64 << i));
        }
        body.push_str("  r\n}\n");
        let src = format!("{HEADER}{body}");
        for (backend, profile) in [
            ("interpreter", "dev"),
            ("llvm", "dev"),
            ("llvm", "release-o2"),
        ] {
            let got = run(
                &src,
                backend,
                profile,
                &format!("{case}-{backend}-{profile}"),
            );
            assert_eq!(
                got,
                want.to_string(),
                "ca {case} {backend}/{profile}:\n{src}"
            );
        }
    }
    // phủ cả hai phía: không phải gần như mọi phép so đều đúng (hay đều sai)
    assert!(
        holds_n * 5 > total && holds_n * 5 < total * 4,
        "phân bố đúng/sai lệch: {holds_n}/{total}"
    );
}
