//! V4-38e (ADR §25.2–§25.4): `■` liệt kê toàn hằng nguyên (Int/Bool/Char) > 1 024 ô ⇒ global có BỘ KHỞI TẠO HẰNG (không hàm init, không `store`).
//! Vi sai exe ≡ MÔ HÌNH Rust độc lập (thông dịch MIR chưa hỗ trợ `■`: "hằng ngoài phạm vi thông dịch"): mọi kiểu nguyên (u8…u128, i8…i128), `bool`, `char`;
//! N ∈ {1 025, 4 096, 65 536}; giá trị biên + hạt cố định; một `■` đọc `■` kia (sao chép `U ≔ T`) và một `■` đọc `T[1]` trong bộ khởi tạo (thứ tự);
//! chỉ số ngoài biên (abort như cũ); biên phạm vi (phần tử không hằng / f64 / tuple ⇒ đường V4-38c, IR có hàm init). Mọi hồ sơ. Chỉ Unix.
#![cfg(all(feature = "llvm", unix))]
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

struct Run {
    code: Option<i32>,
    out: String,
    secs: f64,
    ir: String,
}

fn gritc(tag: &str, src: &str, profile: &str) -> Run {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("v4_38e")
        .join(tag);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tạo thư mục");
    let p = dir.join("main.gt");
    std::fs::write(&p, src).expect("ghi");
    let out_file = std::fs::File::create(dir.join("out.txt")).expect("tạo tệp ra");
    let err_file = out_file.try_clone().expect("nhân bản");
    let ir_path = dir.join("main.ll");
    let mut child = Command::new("sh")
        .arg("-c")
        .arg("ulimit -v 4194304; exec \"$0\" \"$@\"")
        .arg(env!("CARGO_BIN_EXE_gritc"))
        .arg("run")
        .arg(&p)
        .arg(format!("--profile={profile}"))
        .env("GRITC_DUMP_IR", &ir_path)
        .stdin(Stdio::null())
        .stdout(out_file)
        .stderr(err_file)
        .spawn()
        .expect("chạy gritc");
    let t0 = Instant::now();
    let code = loop {
        if let Some(st) = child.try_wait().expect("chờ") {
            break st.code();
        }
        assert!(t0.elapsed() < Duration::from_secs(120), "{tag}: quá 120 s");
        std::thread::sleep(Duration::from_millis(20));
    };
    Run {
        code,
        out: std::fs::read_to_string(dir.join("out.txt")).unwrap_or_default(),
        secs: t0.elapsed().as_secs_f64(),
        ir: std::fs::read_to_string(&ir_path).unwrap_or_default(),
    }
}

fn head(r: &Run) -> String {
    r.out.chars().take(600).collect()
}

/// xorshift64* cố định hạt
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn next128(&mut self) -> u128 {
        (u128::from(self.next()) << 64) | u128::from(self.next())
    }
}

/// một kiểu phần tử: tên Grit, văn bản literal, đóng góp `c(x)` của mô hình (khớp hàm `c` trong chương trình)
struct Kind {
    name: &'static str,
    /// (literal, đóng góp) của phần tử `i`
    elem: fn(&mut Rng, usize) -> (String, u64),
    /// thân hàm `ƒ c(x: T) → u64`
    cfn: &'static str,
}

const M: u64 = 1_000_003;

fn uns(bits: u32, name: &'static str, rng: &mut Rng, i: usize, m: u128) -> (String, u64) {
    let max: u128 = if bits == 128 {
        u128::MAX
    } else {
        (1u128 << bits) - 1
    };
    let v = match i {
        0 => 0,
        1 => max,
        2 => 1,
        3 => max - 1,
        _ => rng.next128() & max,
    };
    (format!("{v}{name}"), (v % m) as u64)
}

fn sig(bits: u32, name: &'static str, rng: &mut Rng, i: usize) -> (String, u64) {
    let (min, max): (i128, i128) = if bits == 128 {
        (i128::MIN, i128::MAX)
    } else {
        (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1)
    };
    let v: i128 = match i {
        0 => min,
        1 => max,
        2 => -1,
        3 => 0,
        4 => 1,
        _ => {
            let r = rng.next128() as i128;
            if bits == 128 {
                r
            } else {
                r.rem_euclid(1i128 << bits) + min
            }
        }
    };
    let lit = if v < 0 {
        format!("(-{}{name})", v.unsigned_abs())
    } else {
        format!("{v}{name}")
    };
    let k = if v < 0 { 1000 } else { 0 };
    let r = v % 11;
    (lit, k + (r * r) as u64)
}

const SIG_C: &str = "ƒ c(x: @T@) → u64 ! ∅ {\n  μr ≔ x % 11@T@;\n  μk ≔ 0u64;\n  ⎇ x < 0@T@ { k ← 1000u64; }\n  k + ((r * r) as u64)\n}";

fn kinds() -> Vec<Kind> {
    vec![
        Kind {
            name: "u8",
            elem: |r, i| uns(8, "u8", r, i, 251),
            cfn: "ƒ c(x: u8) → u64 ! ∅ { ((x % 251u8) as u64) }",
        },
        Kind {
            name: "u16",
            elem: |r, i| uns(16, "u16", r, i, 65521),
            cfn: "ƒ c(x: u16) → u64 ! ∅ { ((x % 65521u16) as u64) }",
        },
        Kind {
            name: "u32",
            elem: |r, i| uns(32, "u32", r, i, u128::from(M)),
            cfn: "ƒ c(x: u32) → u64 ! ∅ { ((x % 1000003u32) as u64) }",
        },
        Kind {
            name: "u64",
            elem: |r, i| uns(64, "u64", r, i, u128::from(M)),
            cfn: "ƒ c(x: u64) → u64 ! ∅ { x % 1000003u64 }",
        },
        Kind {
            name: "u128",
            elem: |r, i| uns(128, "u128", r, i, u128::from(M)),
            cfn: "ƒ c(x: u128) → u64 ! ∅ { ((x % 1000003u128) as u64) }",
        },
        Kind {
            name: "i8",
            elem: |r, i| sig(8, "i8", r, i),
            cfn: SIG_C,
        },
        Kind {
            name: "i64",
            elem: |r, i| sig(64, "i64", r, i),
            cfn: SIG_C,
        },
        Kind {
            name: "i128",
            elem: |r, i| sig(128, "i128", r, i),
            cfn: SIG_C,
        },
        Kind {
            name: "bool",
            elem: |r, i| {
                let b = if i < 2 { i == 0 } else { r.next() & 1 == 1 };
                (b.to_string(), u64::from(b))
            },
            cfn: "ƒ c(x: bool) → u64 ! ∅ {\n  μk ≔ 0u64;\n  ⎇ x { k ← 1u64; }\n  k\n}",
        },
        Kind {
            name: "char",
            elem: |r, i| {
                let v: u32 = match i {
                    0 => 0x61,
                    1 => 0x10_FFFF,
                    2 => 0,
                    3 => 0xD7FF,
                    4 => 0xE000,
                    _ => {
                        let x = (r.next() % 0x10_F800) as u32;
                        if x >= 0xD800 { x + 0x800 } else { x }
                    }
                };
                (format!("'\\u{{{v:X}}}'"), u64::from(v) % M)
            },
            cfn: "ƒ c(x: char) → u64 ! ∅ { (x as u64) % 1000003u64 }",
        },
    ]
}

/// (nguồn, giá trị mong đợi của `main`)
fn program(k: &Kind, n: usize, seed: u64) -> (String, u64) {
    let mut rng = Rng(seed ^ 0x9E37_79B9_7F4A_7C15);
    let (mut lits, mut cs) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for i in 0..n {
        let (l, c) = (k.elem)(&mut rng, i);
        lits.push(l);
        cs.push(c);
    }
    let cfn = k.cfn.replace("@T@", k.name);
    let t = k.name;
    let src = format!(
        "■ T: [{t}; {n}] ≔ [{list}];\n■ U: [{t}; {n}] ≔ T;\n■ W: u64 ≔ c(T[1usize]);\n{cfn}\nƒ main() → u64 ! ∅ {{\n  μs ≔ 0u64;\n  μi ≔ 0usize;\n  ⟳ i < {n}usize ↓ {n}usize - i {{ s ← (s * 31u64 + c(T[i]) + c(U[i])) % 1000003u64; i ← i + 1usize; }}\n  (s * 31u64 + W + c(T[0usize]) + c(T[{l}usize])) % 1000003u64\n}}\n",
        list = lits.join(", "),
        l = n - 1,
    );
    let mut s = 0u64;
    for &c in &cs {
        s = (s * 31 + c + c) % M;
    }
    (src, (s * 31 + cs[1] + cs[0] + cs[n - 1]) % M)
}

/// số `store` trong IR (đường V4-38c cũ: một `store` mỗi phần tử trong hàm init; đường hằng: chỉ vài `store` của `main`/`c`)
fn stores(ir: &str) -> usize {
    ir.lines().filter(|l| l.contains(" store ")).count()
}

fn check_profile(profile: &str) {
    let seed = 20_261_210;
    for k in kinds() {
        for n in [1025usize, 4096, 65536] {
            let (src, want) = program(&k, n, seed ^ n as u64);
            let r = gritc(&format!("{}_{n}_{profile}", k.name), &src, profile);
            println!("MEAS {} {n} {profile} {:.1}s", k.name, r.secs);
            assert_eq!(
                r.code,
                Some(0),
                "{}/{n}/{profile}: phải exit 0: {}",
                k.name,
                head(&r)
            );
            assert!(
                r.out.contains(&format!("main trả về {want}")),
                "{}/{n}/{profile}: exe ≠ mô hình (đòi {want}): {}",
                k.name,
                head(&r)
            );
            // đường hằng: global T mang bộ khởi tạo (không `zeroinitializer`) và KHÔNG còn một `store` mỗi phần tử
            let g =
                r.ir.lines()
                    .find(|l| l.starts_with("@\"static.") && l.contains("::T\""))
                    .unwrap_or_else(|| panic!("{}/{n}: thiếu global T", k.name));
            assert!(
                !g.contains("zeroinitializer"),
                "{}/{n}/{profile}: T không có bộ khởi tạo hằng",
                k.name
            );
            assert!(
                stores(&r.ir) < 100,
                "{}/{n}/{profile}: còn {} `store` (hàm init liệt kê?)",
                k.name,
                stores(&r.ir)
            );
            assert!(
                r.secs <= 20.0,
                "{}/{n}/{profile}: {:.1} s > 20 s",
                k.name,
                r.secs
            );
        }
    }
}

#[test]
fn const_static_matches_model_in_dev_v4_38e() {
    check_profile("dev");
}

#[test]
fn const_static_matches_model_in_release_v4_38e() {
    check_profile("release");
}

#[test]
fn const_static_matches_model_in_release_o2_v4_38e() {
    check_profile("release-o2");
}

/// chỉ số ngoài biên trên static có bộ khởi tạo hằng: abort như mọi mảng (exit 70), không đọc ngoài global
#[test]
fn out_of_bounds_index_still_aborts_v4_38e() {
    let n = 1025usize;
    let list = (0..n)
        .map(|i| format!("{}u8", i % 251))
        .collect::<Vec<_>>()
        .join(", ");
    let src = format!(
        "■ T: [u8; {n}] ≔ [{list}];\nƒ main() → u64 ! ∅ {{\n  μs ≔ 0u64;\n  μi ≔ 0usize;\n  ⟳ i < {m}usize ↓ {m}usize - i {{ s ← s + (T[i] as u64); i ← i + 1usize; }}\n  s\n}}\n",
        m = n + 3
    );
    for p in ["dev", "release", "release-o2"] {
        let r = gritc(&format!("oob_{p}"), &src, p);
        assert_eq!(r.code, Some(70), "{p}: {}", head(&r));
        assert!(r.out.contains("abort"), "{p}: {}", head(&r));
        let g =
            r.ir.lines()
                .find(|l| l.starts_with("@\"static."))
                .expect("global");
        assert!(!g.contains("zeroinitializer"), "{p}: phải đi đường hằng");
    }
}

/// biên phạm vi (ADR §25.2(1)(3), §25.4(4)): ≤ 1 024 ô giữ đường cũ; phần tử không hằng / f64 / tuple / mảng lồng ⇒ đường V4-38c (hàm init, `store`);
/// kết quả vẫn đúng. `N = 1 025` hằng ⇒ bộ khởi tạo; `N = 1 024` ⇒ `zeroinitializer` + `store`.
#[test]
fn scope_boundary_falls_back_to_the_v4_38c_path_v4_38e() {
    let list = |n: usize, f: &dyn Fn(usize) -> String| -> String {
        (0..n).map(f).collect::<Vec<_>>().join(", ")
    };
    // (tên, nguồn, giá trị main, đòi đường hằng?)
    let mut cases: Vec<(&str, String, u64, bool)> = Vec::new();
    cases.push((
        "n1025",
        format!(
            "■ T: [u8; 1025] ≔ [{}];\nƒ main() → u64 ! ∅ {{ (T[1024usize] as u64) + (T[3usize] as u64) }}\n",
            list(1025, &|i| format!("{}u8", i % 251))
        ),
        (1024 % 251 + 3) as u64,
        true,
    ));
    cases.push((
        "n1024",
        format!(
            "■ T: [u8; 1024] ≔ [{}];\nƒ main() → u64 ! ∅ {{ (T[1023usize] as u64) + (T[3usize] as u64) }}\n",
            list(1024, &|i| format!("{}u8", i % 251))
        ),
        (1023 % 251 + 3) as u64,
        false,
    ));
    cases.push((
        "call_elem",
        format!(
            "ƒ h() → u64 ! ∅ {{ 41u64 }}\n■ T: [u64; 1500] ≔ [{}, h()];\nƒ main() → u64 ! ∅ {{ T[1usize] + T[1499usize] }}\n",
            list(1499, &|i| format!("{i}u64"))
        ),
        1 + 41,
        false,
    ));
    cases.push((
        "static_elem",
        format!(
            "■ K: u64 ≔ 9u64;\n■ T: [u64; 1500] ≔ [{}, K];\nƒ main() → u64 ! ∅ {{ T[2usize] + T[1499usize] }}\n",
            list(1499, &|i| format!("{i}u64"))
        ),
        2 + 9,
        false,
    ));
    // V4-38f: `[f64; N]` toàn hằng hữu hạn ĐÃ vào đường hằng (ảnh bit i64) — kiểm ở `v4_38f_f64_static.rs`; ở đây giữ ca f64 KHÔNG hằng (gọi hàm)
    cases.push((
        "f64_call",
        format!(
            "ƒ h() → f64 ! ∅ {{ 7.5f64 }}\n■ T: [f64; 1500] ≔ [{}, h()];\nƒ main() → u64 ! ∅ {{ ⎇ T[7usize] > 6.5f64 {{ 1u64 }} ⇝ {{ 0u64 }} }}\n",
            list(1499, &|i| format!("{i}.0f64"))
        ),
        1,
        false,
    ));
    cases.push((
        "tuple",
        format!(
            "■ T: [(u8, u8); 600] ≔ [{}];\nƒ main() → u64 ! ∅ {{ (T[5usize].0 as u64) + (T[599usize].1 as u64) }}\n",
            list(600, &|i| format!("({}u8, {}u8)", i % 200, (i + 1) % 200))
        ),
        5, // T[5].0 = 5; T[599].1 = (599 + 1) % 200 = 0
        false,
    ));
    cases.push((
        "nested",
        format!(
            "■ T: [[u8; 4]; 400] ≔ [{}];\nƒ main() → u64 ! ∅ {{ (T[3usize][1] as u64) + (T[399usize][2] as u64) }}\n",
            list(400, &|i| format!("[{}u8, 1u8, 2u8, 3u8]", i % 200))
        ),
        (1 + 2) as u64,
        false,
    ));
    for (name, src, want, hard) in cases {
        for p in ["dev", "release", "release-o2"] {
            let r = gritc(&format!("scope_{name}_{p}"), &src, p);
            assert_eq!(r.code, Some(0), "{name}/{p}: {}", head(&r));
            assert!(
                r.out.contains(&format!("main trả về {want}")),
                "{name}/{p}: sai giá trị (đòi {want}): {}",
                head(&r)
            );
            let g =
                r.ir.lines()
                    .find(|l| l.starts_with("@\"static.") && l.contains("::T\""))
                    .unwrap_or_else(|| panic!("{name}/{p}: thiếu global T"));
            assert_eq!(
                !g.contains("zeroinitializer"),
                hard,
                "{name}/{p}: sai đường (hằng = {hard}): {}",
                &g[..g.len().min(80)]
            );
            // ≤ 1 024 ô: hạ dạng giá trị SSA (một `store` cả mảng) — chỉ đường V4-38c (> 1 024 ô) có một `store` mỗi phần tử
            if !hard && name != "n1024" {
                assert!(
                    stores(&r.ir) >= 400,
                    "{name}/{p}: đường cũ phải có `store` mỗi phần tử"
                );
            }
        }
    }
}
