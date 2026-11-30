//! Kiểm kê GĐ1 (2026-11-30): `==`/`≠` theo cấu trúc (tuple, `Option`, struct/enum có `⊐ Eq`) — M5 khai triển thành so lá + `Discriminant`.
//! Oracle: mô hình Rust ĐỘC LẬP (`#[derive(PartialEq)]`) ⇄ thông dịch MIR ⇄ exe LLVM (dev và release-o2), 40 chương trình sinh ngẫu nhiên
//! (hạt giống cố định), mỗi chương trình 16 cặp giá trị (nửa số cặp được làm GẦN bằng: chép rồi đổi một lá) qua `==` và `≠`.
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

#[derive(Clone, PartialEq, Debug)]
struct P {
    x: u8,
    s: &'static str,
    o: Option<i16>,
}

#[derive(Clone, PartialEq, Debug)]
enum E {
    A,
    B(u8),
    C(P, bool),
    D(Option<u32>, (char, u8)),
}

const STRS: [&str; 4] = ["", "a", "hé", "ab"];
const CHARS: [char; 3] = ['a', 'é', 'z'];

fn gen_p(r: &mut Rng) -> P {
    P {
        x: r.below(3) as u8,
        s: STRS[r.below(4) as usize],
        o: match r.below(3) {
            0 => None,
            _ => Some(r.below(3) as i16 - 1),
        },
    }
}

fn gen_e(r: &mut Rng) -> E {
    match r.below(4) {
        0 => E::A,
        1 => E::B(r.below(3) as u8),
        2 => E::C(gen_p(r), r.below(2) == 0),
        _ => E::D(
            if r.below(2) == 0 {
                None
            } else {
                Some(r.below(3) as u32)
            },
            (CHARS[r.below(3) as usize], r.below(2) as u8),
        ),
    }
}

/// đổi đúng MỘT lá (có thể vô tình giữ nguyên giá trị — mô hình quyết định kết quả, không giả định "khác")
fn tweak(e: &E, r: &mut Rng) -> E {
    let mut e = e.clone();
    match &mut e {
        E::A => return E::B(0),
        E::B(x) => *x = (*x + 1) % 3,
        E::C(p, b) => match r.below(4) {
            0 => p.x = (p.x + 1) % 3,
            1 => p.s = STRS[r.below(4) as usize],
            2 => p.o = if p.o.is_some() { None } else { Some(0) },
            _ => *b = !*b,
        },
        E::D(o, (c, u)) => match r.below(3) {
            0 => *o = if o.is_some() { None } else { Some(1) },
            1 => *c = CHARS[r.below(3) as usize],
            _ => *u ^= 1,
        },
    }
    e
}

fn lit_p(p: &P) -> String {
    let o = match p.o {
        None => "none16()".to_string(),
        Some(v) => format!("Some({v}i16)"),
    };
    format!("P {{ x: {}u8, s: {:?}, o: {o} }}", p.x, p.s)
}

fn lit_e(e: &E) -> String {
    match e {
        E::A => "E::A".to_string(),
        E::B(x) => format!("E::B({x}u8)"),
        E::C(p, b) => format!("E::C({}, {b})", lit_p(p)),
        E::D(o, (c, u)) => {
            let o = match o {
                None => "none32()".to_string(),
                Some(v) => format!("Some({v}u32)"),
            };
            format!("E::D({o}, ('{c}', {u}u8))")
        }
    }
}

const HEADER: &str = "\
▢ P { x: u8, s: &'static str, o: Option<i16> }
⊐ Eq for P { }
⊔ E { A, B(u8), C(P, bool), D(Option<u32>, (char, u8)) }
⊐ Eq for E { }
ƒ none16() → Option<i16> ! ∅ { None }
ƒ none32() → Option<u32> ! ∅ { None }
";

fn run(src: &str, backend: &str, profile: &str, tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("gt-seq-{}-{tag}", std::process::id()));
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
fn structural_equality_matches_an_independent_model_on_both_backends() {
    let mut r = Rng(0x5EC0_E901);
    let (mut eqs, mut total) = (0usize, 0usize);
    for case in 0..40 {
        let mut body = String::from("ƒ main() → u64 ! ∅ {\n  μr ≔ 0u64;\n");
        let mut want: u64 = 0;
        for i in 0..16u32 {
            let a = gen_e(&mut r);
            let b = match r.below(3) {
                0 => a.clone(),
                1 => tweak(&a, &mut r),
                _ => gen_e(&mut r),
            };
            // nửa số phép so dùng tuple bọc `(E, u8)`/`Option<E>` để phủ tuple/Option lồng enum người dùng
            let (la, lb, eq) = match r.below(3) {
                0 => (lit_e(&a), lit_e(&b), a == b),
                1 => {
                    let k = r.below(2) as u8;
                    (
                        format!("({}, {k}u8)", lit_e(&a)),
                        format!("({}, {k}u8)", lit_e(&b)),
                        a == b,
                    )
                }
                _ => (
                    format!("Some({})", lit_e(&a)),
                    format!("Some({})", lit_e(&b)),
                    a == b,
                ),
            };
            let (op, holds) = if r.below(2) == 0 {
                ("==", eq)
            } else {
                ("≠", !eq)
            };
            if holds {
                want |= 1u64 << i;
            }
            eqs += usize::from(eq);
            total += 1;
            body.push_str(&format!(
                "  ⎇ {la} {op} {lb} {{ r ← r + {}u64; }}\n",
                1u64 << i
            ));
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
    // phủ cả hai phía: không phải gần như mọi cặp đều khác (hay đều bằng)
    assert!(
        eqs * 5 > total && eqs * 5 < total * 4,
        "phân bố bằng/khác lệch: {eqs}/{total}"
    );
}
