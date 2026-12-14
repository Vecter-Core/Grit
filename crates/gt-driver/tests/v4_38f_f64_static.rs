//! V4-38f E2 (ADR §27.1(1), §27.4(3); hợp đồng G12(b) ở `docs/TCB_INTRINSICS.md`): `■ [f64; N]` liệt kê toàn hằng HỮU HẠN, N > 1 024 ⇒ global có bộ khởi tạo
//! `[N x i64]` chứa ẢNH BIT `f64::to_bits` (không hàm init, không `store`; Guard G12 không đổi chữ).
//! Vi sai exe ≡ MÔ HÌNH Rust độc lập: băm đa thức mod 1 000 003 của `to_bits()` TỪNG phần tử (bit-exact, phân biệt `0.0`/`-0.0`, subnormal), `to_bits` của phần tử mẫu, tổng có trọng số 2^-20 (cộng tuần tự IEEE), số phần tử âm theo `1.0 / x < 0` (phân biệt `0.0`/`-0.0`), số phần tử `== 0.0`,
//! và so từng phần tử mẫu với literal (cùng chữ). Giá trị: `0.0`, `-0.0`, `1.0`, `0.1`, min normal, subnormal nhỏ nhất, max, literal cần làm tròn (17+ chữ số), hạt cố định.
//! N ∈ {1 025, 4 096, 65 536} × 3 hồ sơ; biên phạm vi (≤ 1 024, phần tử không hằng, tuple chứa f64 ⇒ đường V4-38c). Chỉ Unix.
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
        .join("v4_38f")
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
        if t0.elapsed() >= Duration::from_secs(120) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{tag}: quá 120 s (hết giờ)");
        }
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
}

/// literal Grit của một f64 hữu hạn (chữ ngắn nhất khứ hồi của Rust; âm đặt trong ngoặc)
fn lit(x: f64) -> String {
    assert!(x.is_finite());
    let s = format!("{x:e}");
    if x.is_sign_negative() {
        format!("({s}f64)")
    } else {
        format!("{s}f64")
    }
}

/// modulo của băm theo BIT (`to_bits`, đường lấy bit của Grit): so từng phần tử bit-exact
const HM: u64 = 1_000_003;

const SCALE: f64 = 1.0 / 1_048_576.0; // 2^-20, chính xác

/// giá trị phần tử `i`: 14 giá trị đặc biệt đầu, sau đó bit ngẫu nhiên hữu hạn (gồm subnormal)
fn values(n: usize, seed: u64) -> Vec<f64> {
    let special = [
        0.0,
        -0.0,
        1.0,
        0.1,
        2.225_073_858_507_201_4e-308,
        4.9e-324,
        f64::MAX,
        0.300_000_000_000_000_04,
        f64::MIN,
        -4.9e-324,
        123_456_789.123_456_789_012_345_678,
        1e22,
        9_007_199_254_740_993.0,
        -2.225_073_858_507_201_4e-308,
    ];
    let mut rng = Rng(seed ^ 0x9E37_79B9_7F4A_7C15);
    (0..n)
        .map(|i| {
            if i < special.len() {
                special[i]
            } else {
                let r = rng.next();
                let e = (rng.next() % 0x7ff) & 0x7ff; // 0..=0x7fe: không NaN/inf
                f64::from_bits((r & !(0x7ffu64 << 52)) | (e << 52))
            }
        })
        .collect()
}

/// (nguồn, giá trị mong đợi `0`)
fn program(n: usize, seed: u64) -> String {
    let v = values(n, seed);
    let list = v.iter().map(|&x| lit(x)).collect::<Vec<_>>().join(", ");
    // mô hình độc lập
    let mut sum = 0.0f64;
    let (mut neg, mut zero, mut hash) = (0u64, 0u64, 0u64);
    for &x in &v {
        hash = (hash * 31 + x.to_bits() % HM) % HM;
        sum += x * SCALE;
        if x.is_sign_negative() {
            neg += 1;
        }
        if x == 0.0 {
            zero += 1;
        }
    }
    // phần tử mẫu: 14 đặc biệt + 8 ngẫu nhiên + cuối
    let mut idx: Vec<usize> = (0..14).collect();
    let mut rng = Rng(seed ^ 0xABCD);
    for _ in 0..8 {
        idx.push((rng.next() as usize) % n);
    }
    idx.push(n - 1);
    let samples: String = idx
        .iter()
        .map(|&k| {
            format!(
                "  mis ← mis + 8u64 * ne(T[{k}usize], {l}) + 8u64 * ne(U[{k}usize], {l});\n  ⎇ T[{k}usize].to_bits() != {b}u64 {{ mis ← mis + 128u64; }}\n",
                l = lit(v[k]),
                b = v[k].to_bits()
            )
        })
        .collect();
    format!(
        "■ T: [f64; {n}] ≔ [{list}];\n■ U: [f64; {n}] ≔ T;\n■ W: f64 ≔ T[1usize];\n\
ƒ ne(a: f64, b: f64) → u64 ! ∅ {{ ⎇ a < b {{ 1u64 }} ⇝ {{ ⎇ a > b {{ 1u64 }} ⇝ {{ 0u64 }} }} }}\n\
ƒ main() → u64 ! ∅ {{\n  μmis ≔ 0u64;\n  μs ≔ 0.0f64;\n  μsu ≔ 0.0f64;\n  μneg ≔ 0u64;\n  μzero ≔ 0u64;\n  μh ≔ 0u64;\n  μhu ≔ 0u64;\n  μi ≔ 0usize;\n\
  ⟳ i < {n}usize ↓ {n}usize - i {{\n    s ← s + T[i] * 0.00000095367431640625f64;\n    su ← su + U[i] * 0.00000095367431640625f64;\n    h ← (h * 31u64 + T[i].to_bits() % 1000003u64) % 1000003u64;\n    hu ← (hu * 31u64 + U[i].to_bits() % 1000003u64) % 1000003u64;\n    ⎇ (1.0f64 / T[i]) < 0.0f64 {{ neg ← neg + 1u64; }}\n    ⎇ ne(T[i], 0.0f64) == 0u64 {{ zero ← zero + 1u64; }}\n    i ← i + 1usize;\n  }}\n\
  mis ← mis + ne(s, {sum}) + ne(su, {sum});\n  ⎇ h != {hash}u64 {{ mis ← mis + 32u64; }}\n  ⎇ hu != {hash}u64 {{ mis ← mis + 64u64; }}\n  ⎇ neg != {neg}u64 {{ mis ← mis + 2u64; }}\n  ⎇ zero != {zero}u64 {{ mis ← mis + 4u64; }}\n  ⎇ (1.0f64 / W) > 0.0f64 {{ mis ← mis + 16u64; }}\n{samples}  mis\n}}\n",
        sum = lit(sum),
    )
}

fn global_line(ir: &str) -> String {
    ir.lines()
        .find(|l| l.starts_with("@\"static.") && l.contains("::T\""))
        .unwrap_or_else(|| panic!("thiếu global T"))
        .to_string()
}

fn check_profile(profile: &str) {
    let seed = 20_261_214;
    for n in [1025usize, 4096, 65536] {
        let src = program(n, seed ^ n as u64);
        let r = gritc(&format!("f64_{n}_{profile}"), &src, profile);
        println!("MEAS f64 {n} {profile} {:.1}s", r.secs);
        assert_eq!(r.code, Some(0), "{n}/{profile}: phải exit 0: {}", head(&r));
        assert!(
            r.out.contains("main trả về 0"),
            "{n}/{profile}: exe ≠ mô hình (đòi 0 lệch): {}",
            head(&r)
        );
        // đường hằng: global T mang bộ khởi tạo ảnh bit `[N x i64]` (không `zeroinitializer`, không `double`)
        let g = global_line(&r.ir);
        assert!(
            !g.contains("zeroinitializer"),
            "{n}/{profile}: T không có bộ khởi tạo hằng"
        );
        assert!(
            g.contains(&format!("= global [{n} x i64] [")),
            "{n}/{profile}: bộ khởi tạo phải là [N x i64] ảnh bit: {}",
            &g[..g.len().min(100)]
        );
        assert!(
            !g.contains("double"),
            "{n}/{profile}: bộ khởi tạo không được chứa double (G12 không đổi)"
        );
        // không hàm init của T: đường V4-38c cũ có ≥ N `store double` (một mỗi phần tử); `main` ở dev chỉ có ~90 `store double` (đối số, biến cục bộ)
        let stores = r
            .ir
            .lines()
            .filter(|l| l.contains(" store double "))
            .count();
        assert!(stores < 500, "{n}/{profile}: còn {stores} `store double`");
        assert!(r.secs <= 20.0, "{n}/{profile}: {:.1} s > 20 s", r.secs);
    }
}

#[test]
fn f64_const_static_matches_model_in_dev_v4_38f() {
    check_profile("dev");
}

#[test]
fn f64_const_static_matches_model_in_release_v4_38f() {
    check_profile("release");
}

#[test]
fn f64_const_static_matches_model_in_release_o2_v4_38f() {
    check_profile("release-o2");
}

/// ca ĐỎ-đo của ADR §27.4(2): `static_f64_list` 65 536 ở release-o2 ≤ 20 s (trước sửa: > 60 s, D0)
#[test]
fn static_f64_list_65536_release_o2_within_threshold_v4_38f() {
    let n = 65536usize;
    let list = (0..n)
        .map(|i| format!("{}.5f64", i % 1000))
        .collect::<Vec<_>>()
        .join(", ");
    let src = format!(
        "■ T: [f64; {n}] ≔ [{list}];\nƒ main() → u64 ! ∅ {{ ⎇ T[7usize] > 6.5f64 {{ 1u64 }} ⇝ {{ 0u64 }} }}\n"
    );
    let r = gritc("static_f64_list_o2", &src, "release-o2");
    println!("MEAS static_f64_list {n} release-o2 {:.1}s", r.secs);
    assert!(r.out.contains("main trả về 1"), "{}", head(&r));
    assert!(r.secs <= 20.0, "{:.1} s > 20 s", r.secs);
}

/// biên phạm vi: ≤ 1 024 ô giữ đường cũ; phần tử không hằng ⇒ đường V4-38c; tuple chứa f64 ⇒ đường cũ; số âm hằng ⇒ đường hằng
#[test]
fn f64_scope_boundary_v4_38f() {
    let list = |n: usize, f: &dyn Fn(usize) -> String| -> String {
        (0..n).map(f).collect::<Vec<_>>().join(", ")
    };
    // (tên, nguồn, giá trị main, đòi đường hằng?)
    let mut cases: Vec<(&str, String, u64, bool)> = Vec::new();
    cases.push((
        "f64_1024",
        format!(
            "■ T: [f64; 1024] ≔ [{}];\nƒ main() → u64 ! ∅ {{ ⎇ T[7usize] > 6.5f64 {{ 1u64 }} ⇝ {{ 0u64 }} }}\n",
            list(1024, &|i| format!("{i}.0f64"))
        ),
        1,
        false,
    ));
    cases.push((
        "f64_1500",
        format!(
            "■ T: [f64; 1500] ≔ [{}];\nƒ main() → u64 ! ∅ {{ ⎇ T[7usize] > 6.5f64 {{ 1u64 }} ⇝ {{ 0u64 }} }}\n",
            list(1500, &|i| format!("{i}.0f64"))
        ),
        1,
        true,
    ));
    cases.push((
        "f64_neg_zero_1500",
        format!(
            "■ T: [f64; 1500] ≔ [-0.0f64, {}];\nƒ main() → u64 ! ∅ {{ ⎇ (1.0f64 / T[0usize]) < 0.0f64 {{ 1u64 }} ⇝ {{ 0u64 }} }}\n",
            list(1499, &|i| format!("(-{i}.25f64)"))
        ),
        1,
        true,
    ));
    // literal có `_` (f64_lit bỏ `_`): 1_0.5 = 10.5
    cases.push((
        "f64_underscore_1500",
        format!(
            "■ T: [f64; 1500] ≔ [1_0.5f64, {}];\nƒ main() → u64 ! ∅ {{ ⎇ T[0usize] > 10.25f64 {{ ⎇ T[0usize] < 10.75f64 {{ 1u64 }} ⇝ {{ 0u64 }} }} ⇝ {{ 0u64 }} }}\n",
            list(1499, &|i| format!("{i}.0f64"))
        ),
        1,
        true,
    ));
    // literal tràn `1e999f64` = +inf (không hữu hạn ⇒ ĐƯỜNG CŨ, ADR §27.1(1)); NaN không viết được bằng literal
    cases.push((
        "f64_inf_1500",
        format!(
            "■ T: [f64; 1500] ≔ [{}, 1e999f64];\nƒ main() → u64 ! ∅ {{ ⎇ T[1499usize] > 1.0e308f64 {{ 1u64 }} ⇝ {{ 0u64 }} }}\n",
            list(1499, &|i| format!("{i}.0f64"))
        ),
        1,
        false,
    ));
    cases.push((
        "call_elem",
        format!(
            "ƒ h() → f64 ! ∅ {{ 41.5f64 }}\n■ T: [f64; 1500] ≔ [{}, h()];\nƒ main() → u64 ! ∅ {{ ⎇ T[1499usize] > 41.0f64 {{ 1u64 }} ⇝ {{ 0u64 }} }}\n",
            list(1499, &|i| format!("{i}.0f64"))
        ),
        1,
        false,
    ));
    cases.push((
        "static_elem",
        format!(
            "■ K: f64 ≔ 9.5f64;\n■ T: [f64; 1500] ≔ [{}, K];\nƒ main() → u64 ! ∅ {{ ⎇ T[1499usize] > 9.0f64 {{ 1u64 }} ⇝ {{ 0u64 }} }}\n",
            list(1499, &|i| format!("{i}.0f64"))
        ),
        1,
        false,
    ));
    cases.push((
        "tuple_f64",
        format!(
            "■ T: [(f64, u8); 600] ≔ [{}];\nƒ main() → u64 ! ∅ {{ ⎇ T[5usize].0 > 4.5f64 {{ 1u64 }} ⇝ {{ 0u64 }} }}\n",
            list(600, &|i| format!("({i}.0f64, 1u8)"))
        ),
        1,
        false,
    ));
    cases.push((
        "nested_f64",
        format!(
            "■ T: [[f64; 4]; 400] ≔ [{}];\nƒ main() → u64 ! ∅ {{ ⎇ T[3usize][1] > 0.5f64 {{ 1u64 }} ⇝ {{ 0u64 }} }}\n",
            list(400, &|i| format!("[{i}.0f64, 1.0f64, 2.0f64, 3.0f64]"))
        ),
        1,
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
            let g = global_line(&r.ir);
            assert_eq!(
                !g.contains("zeroinitializer"),
                hard,
                "{name}/{p}: sai đường (hằng = {hard}): {}",
                &g[..g.len().min(80)]
            );
            if hard {
                assert!(g.contains("x i64] ["), "{name}/{p}: phải là ảnh bit i64");
            }
        }
    }
}

/// chỉ số ngoài biên trên static f64 có bộ khởi tạo hằng: abort như mọi mảng (exit 70)
#[test]
fn f64_out_of_bounds_still_aborts_v4_38f() {
    let n = 1025usize;
    let list = (0..n)
        .map(|i| format!("{i}.5f64"))
        .collect::<Vec<_>>()
        .join(", ");
    let src = format!(
        "■ T: [f64; {n}] ≔ [{list}];\nƒ main() → u64 ! ∅ {{\n  μs ≔ 0.0f64;\n  μi ≔ 0usize;\n  ⟳ i < {m}usize ↓ {m}usize - i {{ s ← s + T[i]; i ← i + 1usize; }}\n  ⎇ s > 1.0f64 {{ 1u64 }} ⇝ {{ 0u64 }}\n}}\n",
        m = n + 3
    );
    for p in ["dev", "release", "release-o2"] {
        let r = gritc(&format!("f64_oob_{p}"), &src, p);
        assert_eq!(r.code, Some(70), "{p}: {}", head(&r));
        assert!(r.out.contains("abort"), "{p}: {}", head(&r));
        assert!(
            !global_line(&r.ir).contains("zeroinitializer"),
            "{p}: phải đi đường hằng"
        );
    }
}
