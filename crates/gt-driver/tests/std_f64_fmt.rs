//! M12 (bước 1–2): số lớn nhỏ `bn_*` và in `f64` (`fmt_f64`, Dragon4 dạng ngắn nhất đúng) của std viết bằng Grit THUẦN.
//! Oracle độc lập: (1) `bn_*` so với mô hình Rust `Vec<u32>` (mod 2^1280) và `u128` khi vừa; (2) `fmt_f64` so với `format!("{:?}")` của Rust
//! trên biên (±0, ±inf, NaN, 2^53, 1e22, 5e-324, MAX, MIN_POSITIVE, ngưỡng 1e-4/1e16), MỌI luỹ thừa 2 (trường hợp khoảng không đối xứng) và ngẫu nhiên.
//! Chương trình thử đi qua cùng cổng gritc như mã người dùng; ca nhỏ so BA NGUỒN: mô hình Rust ≡ thông dịch MIR ≡ exe LLVM; ca lớn so từng byte stdout của exe.
#![cfg(feature = "llvm")]
#[path = "../../gt-mir/tests/support/progen.rs"]
mod progen;

use gt_driver::native::{build_exe_profile, run_exe_timeout};
use gt_driver::pipeline::{attestation, mir_dump};
use gt_driver::runner::run_main;
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;
use progen::Rng;
use std::process::Command;
use std::time::Duration;

const STD: &str = include_str!("../../../lib/std/src/std.gt");
const STD_ORD: &str = include_str!("../../../lib/std/src/std_ord.gt");
const STD_ORD_INT: &str = include_str!("../../../lib/std/src/std_ord_int.gt");

fn inputs(main: &str) -> Vec<SourceInput> {
    [
        ("std.gt", STD),
        ("std_ord.gt", STD_ORD),
        ("std_ord_int.gt", STD_ORD_INT),
        ("main.gt", main),
    ]
    .iter()
    .map(|(n, t)| SourceInput {
        name: (*n).to_string(),
        text: (*t).to_string(),
    })
    .collect()
}

fn norm(v: &Option<String>) -> Option<String> {
    let s = v.as_deref()?;
    if let Some(inner) = s.strip_prefix("Int(") {
        return inner.split(',').next().map(str::to_string);
    }
    Some(s.to_string())
}

fn tmp_dir() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("gt-stdf64-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tạo thư mục");
    dir
}

/// (giá trị thông dịch, giá trị llvm, stdout của exe). `interp_too = false` ⇒ bỏ thông dịch (ca lớn vượt nhiên liệu).
fn run3(
    main: &str,
    tag: &str,
    interp_too: bool,
) -> Result<(Option<String>, Option<String>, Vec<u8>), String> {
    let mut res = check(&inputs(main), &Options::default()).map_err(|e| e.to_string())?;
    if !res.verdict.allows_output() {
        let d: Vec<String> = res
            .report
            .diagnostics
            .iter()
            .filter(|d| d.code.as_str().starts_with('E'))
            .take(6)
            .map(|d| format!("{} {} @{}", d.code.as_str(), d.message, d.span.start))
            .collect();
        return Err(format!("cổng ĐỎ/ICE: {d:?}"));
    }
    let att = {
        let art = res.open_gate().expect("cổng mở");
        attestation(&res, &mir_dump(art))
    };
    let exe = tmp_dir().join(format!("{tag}.exe"));
    let art = res.take_gated().expect("cổng");
    build_exe_profile(&art, &exe, true, &att, gt_codegen_llvm::Opt::Dev)
        .map_err(|e| format!("backend lỗi (mã {}): {e}", e.exit_code()))?;
    // chạy trực tiếp để lấy stdout; kết quả `main` qua tệp kết quả của runtime
    let result_file = exe.with_extension("result");
    let _ = std::fs::remove_file(&result_file);
    let out = Command::new(&exe)
        .env("GRITRT_RESULT_FILE", &result_file)
        .output()
        .map_err(|e| format!("không chạy được exe: {e}"))?;
    let llvm_value = std::fs::read_to_string(&result_file).ok();
    let _ = std::fs::remove_file(&result_file);
    let _ = std::fs::remove_file(&exe);
    if !out.status.success() && out.status.code() != Some(0) {
        // exit code của `main` trả `u64` không phải trạng thái; chỉ coi abort (70) là lỗi
        if out.status.code() == Some(70) {
            return Err(format!(
                "exe abort: {}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
    }
    if !interp_too {
        return Ok((llvm_value.clone(), llvm_value, out.stdout));
    }
    let interp = run_main(art);
    if interp.end != RunEnd::Normal {
        return Err(format!("thông dịch kết thúc bất thường: {:?}", interp.end));
    }
    Ok((norm(&interp.value), llvm_value, out.stdout))
}

fn fold_bytes(acc: u64, b: &[u8]) -> u64 {
    let mut a = acc;
    for &x in b {
        a = a.wrapping_mul(31).wrapping_add(x as u64 + 1);
    }
    a
}

// ------------------------------------------------------------------ in f64
fn rust_fmt(bits: u64) -> String {
    format!("{:?}", f64::from_bits(bits))
}

/// chương trình: in mỗi giá trị (một dòng), trả hàm băm cuộn của mọi byte đã in (chỉ chữ số, không gồm `\n`)
fn fmt_program(vals: &[u64], with_out: bool) -> String {
    let n = vals.len();
    let lits: Vec<String> = vals.iter().map(|v| format!("{v}u64")).collect();
    format!(
        "ƒ main() → u64 ! {eff} {{\n  {root}vals ≔ [{}];\n  μh ≔ 0u64;\n  μi ≔ 0usize;\n  ⟳ i < {n}usize ↓ {n}usize - i {{\n    μb ≔ [0u8; 32];\n    len_ ≔ std::fmt_f64(&!b, core::f64_from_bits(vals[i]));\n    {w1}{w2}μj ≔ 0usize;\n    ⟳ j < len_ ↓ len_ - j {{\n      h ← h *% 31u64 +% ((b[j] as u64) +% 1u64);\n      j ← j + 1usize;\n    }}\n    i ← i + 1usize;\n  }}\n  h\n}}\n",
        lits.join(", "),
        eff = if with_out { "{io}" } else { "∅" },
        root = if with_out {
            "o ≔ root_out();\n  "
        } else {
            ""
        },
        w1 = if with_out {
            "o.write_bytes(&b[0usize..len_]);\n    "
        } else {
            ""
        },
        w2 = if with_out {
            "o.write_byte(10u8);\n    "
        } else {
            ""
        },
    )
}

fn model_hash(vals: &[u64]) -> u64 {
    let mut h = 0u64;
    for &v in vals {
        h = fold_bytes(h, rust_fmt(v).as_bytes());
    }
    h
}

fn edge_values() -> Vec<u64> {
    let f = |x: f64| x.to_bits();
    let mut v = vec![
        f(0.0),
        f(-0.0),
        f64::INFINITY.to_bits(),
        f64::NEG_INFINITY.to_bits(),
        0x7ff8_0000_0000_0000,
        0xfff8_0000_0000_0000,
        0x7ff0_0000_0000_0001,
        0xffff_ffff_ffff_ffff,
        f(1.0),
        f(-1.0),
        f(0.1),
        f(0.2),
        f(0.3),
        f(0.5),
        f(1.0 / 3.0),
        f(2.0 / 3.0),
        f(123456.789),
        f(9007199254740992.0),
        f(9007199254740994.0),
        f(9007199254740993.0),
        f(1e22),
        f(1e23),
        f(5e-324),
        f(1e-323),
        f(2.5e-323),
        f64::MAX.to_bits(),
        f64::MIN.to_bits(),
        f64::MIN_POSITIVE.to_bits(),
        f64::MIN_POSITIVE.to_bits() - 1,
        f64::MIN_POSITIVE.to_bits() + 1,
        0x000f_ffff_ffff_ffff,
        f(1e16),
        f(9999999999999998.0),
        f(1e15),
        f(123456789012345680.0),
        f(1e-4),
        f(9.999999999999999e-5),
        f(1e-5),
        f(0.00012345678901234567),
        f(1e100),
        f(1e-100),
        f(1e300),
        f(1e-300),
        f(1.7976931348623157e308),
        f(4.35),
        f(2.2250738585072014e-308),
        f(f64::EPSILON),
        f(std::f64::consts::PI),
        f(std::f64::consts::E),
        f(-std::f64::consts::PI),
        f(100.0),
        f(1e7),
        f(12345678.9),
    ];
    // lân cận ngưỡng bố cục
    for base in [1e16f64, 1e-4f64, 1e15, 1e-3, 1.0, 10.0, 0.1, 1e21, 1e-7] {
        for d in [-3i64, -2, -1, 0, 1, 2, 3] {
            v.push((base.to_bits() as i64 + d) as u64);
        }
    }
    // MỌI luỹ thừa 2 (f = 2^52: khoảng không đối xứng) và lân cận ±1 ulp
    for ef in 1u64..2047 {
        let b = ef << 52;
        v.push(b);
        v.push(b + 1);
        v.push(b - 1);
        v.push(b | 0x000f_ffff_ffff_ffff);
    }
    for sh in 0..52 {
        v.push(1u64 << sh);
    }
    v
}

fn random_values(rng: &mut Rng, n: usize) -> Vec<u64> {
    let mut v = Vec::with_capacity(n);
    for i in 0..n {
        let x = match i % 5 {
            // bit ngẫu nhiên đều
            0 => rng.next(),
            // số "đẹp" k / 10^j
            1 => {
                let k = rng.below(1_000_000_000) as f64;
                let j = rng.below(12) as i32;
                (k / 10f64.powi(j)).to_bits()
            }
            // số nguyên lớn
            2 => (rng.next() >> rng.below(64)) as f64 as u64 | 0,
            // mũ ngẫu nhiên trong miền bố cục (1e-6..1e18)
            3 => {
                let m = 1.0 + (rng.below(1 << 52) as f64) / (1u64 << 52) as f64;
                let e = rng.below(80) as i32 - 20;
                (m * 2f64.powi(e)).to_bits()
            }
            // dưới chuẩn
            _ => rng.next() & 0x800f_ffff_ffff_ffff,
        };
        // kiểu 2 đã là bit của số nguyên ⇒ bọc lại thành f64 hợp lệ
        let x = if i % 5 == 2 { (x as f64).to_bits() } else { x };
        v.push(x);
    }
    v
}

#[test]
fn fmt_f64_matches_rust_debug_bytewise() {
    let mut vals = edge_values();
    let mut rng = Rng(0x00f6_4f64_0000_0001);
    vals.extend(random_values(&mut rng, 3000));
    let mut bad = Vec::new();
    for (ci, chunk) in vals.chunks(400).enumerate() {
        let src = fmt_program(chunk, true);
        let (_, llvm, stdout) = run3(&src, &format!("big{ci}"), false)
            .unwrap_or_else(|e| panic!("chương trình thử {ci}: {e}"));
        let want: String = chunk
            .iter()
            .map(|&b| format!("{}\n", rust_fmt(b)))
            .collect();
        let got = String::from_utf8_lossy(&stdout).into_owned();
        if got != want {
            for (k, (g, w)) in got.lines().zip(want.lines()).enumerate() {
                if g != w {
                    bad.push(format!("bits {:#018x}: Grit {g:?} ≠ Rust {w:?}", chunk[k]));
                    if bad.len() > 10 {
                        break;
                    }
                }
            }
            if got.lines().count() != want.lines().count() {
                bad.push(format!("số dòng lệch ở khối {ci}"));
            }
        }
        assert_eq!(
            llvm.as_deref(),
            Some(model_hash(chunk).to_string().as_str()),
            "băm khối {ci}"
        );
    }
    assert!(
        bad.is_empty(),
        "lệch {} giá trị:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

#[test]
fn fmt_f64_interpreter_equals_llvm_equals_model() {
    // nhiên liệu thông dịch hữu hạn ⇒ khối nhỏ; gồm các ca khó (xuống tới 5e-324 và MAX)
    let mut rng = Rng(0x00f6_4f64_0000_0002);
    let mut vals = vec![
        0.0f64.to_bits(),
        (-0.0f64).to_bits(),
        0x7ff0_0000_0000_0000,
        0x7ff8_0000_0000_0001,
        1u64,
        f64::MAX.to_bits(),
        0.1f64.to_bits(),
        1e22f64.to_bits(),
        9007199254740992.0f64.to_bits(),
    ];
    vals.extend(random_values(&mut rng, 6));
    for (ci, chunk) in vals.chunks(8).enumerate() {
        let src = fmt_program(chunk, false);
        let (interp, llvm, _) = run3(&src, &format!("tri{ci}"), true)
            .unwrap_or_else(|e| panic!("chương trình thử {ci}: {e}"));
        let want = model_hash(chunk).to_string();
        assert_eq!(llvm.as_deref(), Some(want.as_str()), "llvm khối {ci}");
        assert_eq!(
            interp.as_deref(),
            Some(want.as_str()),
            "thông dịch khối {ci}"
        );
    }
}

// ------------------------------------------------------------------ số lớn
const LIMBS: usize = 40;
type Big = Vec<u32>;

fn b_from(v: u64) -> Big {
    let mut a = vec![0u32; LIMBS];
    a[0] = v as u32;
    a[1] = (v >> 32) as u32;
    a
}
fn b_mul_small(a: &Big, m: u32) -> Big {
    let mut c = 0u128;
    a.iter()
        .map(|&x| {
            let t = x as u128 * m as u128 + c;
            c = t >> 32;
            t as u32
        })
        .collect()
}
fn b_add(a: &Big, b: &Big) -> Big {
    let mut c = 0u64;
    (0..LIMBS)
        .map(|i| {
            let t = a[i] as u64 + b[i] as u64 + c;
            c = t >> 32;
            t as u32
        })
        .collect()
}
fn b_sub(a: &Big, b: &Big) -> Big {
    // a − b mod 2^1280 qua bù hai: a + (~b) + 1
    let nb: Big = b.iter().map(|x| !x).collect();
    b_add(&b_add(a, &nb), &b_from(1))
}
fn b_shl(a: &Big, n: usize) -> Big {
    // dịch bit thật (khác thuật toán nhân dần của Grit)
    let (ls, bs) = (n / 32, n % 32);
    let mut r = vec![0u32; LIMBS];
    for i in 0..LIMBS {
        if i >= ls {
            let lo = a[i - ls] as u64;
            let carry_in = if i > ls { a[i - ls - 1] as u64 } else { 0 };
            r[i] = if bs == 0 {
                a[i - ls]
            } else {
                ((lo << bs) as u32) | ((carry_in >> (32 - bs)) as u32)
            };
        }
    }
    r
}
fn b_pow10(a: &Big, n: usize) -> Big {
    let mut r = a.clone();
    for _ in 0..n {
        r = b_mul_small(&r, 10);
    }
    r
}
fn b_cmp(a: &Big, b: &Big) -> u64 {
    for i in (0..LIMBS).rev() {
        if a[i] != b[i] {
            return if a[i] < b[i] { 1 } else { 3 };
        }
    }
    2
}
fn b_u128(a: &Big) -> Option<u128> {
    if a[4..].iter().any(|&x| x != 0) {
        return None;
    }
    Some(a[0] as u128 | (a[1] as u128) << 32 | (a[2] as u128) << 64 | (a[3] as u128) << 96)
}

/// kịch bản: (mã, tham số). 0: a←u64; 1: b←u64; 2: a·=m; 3: a+=b; 4: a−=b (vòng); 5: a·=2^n; 6: a·=10^n; 7: t←a+b; 8: so sánh a b
fn bn_script(rng: &mut Rng, steps: usize, small: bool) -> Vec<(u32, u64)> {
    let mut s = Vec::new();
    for _ in 0..steps {
        let op = rng.below(9) as u32;
        let p = match op {
            0 | 1 => match rng.below(4) {
                0 => u64::MAX,
                1 => rng.next() >> rng.below(64),
                _ => rng.next(),
            },
            2 => match rng.below(3) {
                0 => u32::MAX as u64,
                1 => 1_000_000_000,
                _ => rng.below(1 << 32),
            },
            5 => rng.below(if small { 40 } else { 700 }),
            6 => rng.below(if small { 6 } else { 120 }),
            _ => 0,
        };
        s.push((op, p));
    }
    s
}

fn bn_program(script: &[(u32, u64)]) -> String {
    let n = script.len();
    let ops: Vec<String> = script.iter().map(|(o, _)| format!("{o}u32")).collect();
    let ps: Vec<String> = script.iter().map(|(_, p)| format!("{p}u64")).collect();
    format!(
        "ƒ fold(h: u64, v: u64) → u64 ! ∅ {{ h *% 31u64 +% v }}\nƒ fold_big(h0: u64, a: &[u32; 40]) → u64 ! ∅ {{\n  μh ≔ h0;\n  μi ≔ 0usize;\n  ⟳ i < 40usize ↓ 40usize - i {{ h ← fold(h, a[i] as u64); i ← i + 1usize; }}\n  h\n}}\nƒ main() → u64 ! ∅ {{\n  ops ≔ [{}];\n  ps ≔ [{}];\n  μa ≔ [0u32; 40];\n  μb ≔ [0u32; 40];\n  μt ≔ [0u32; 40];\n  μh ≔ 7u64;\n  μi ≔ 0usize;\n  ⟳ i < {n}usize ↓ {n}usize - i {{\n    op ≔ ops[i];\n    p ≔ ps[i];\n    ⎇ op == 0u32 {{ std::bn_from_u64(&!a, p); }} ⇝ {{\n      ⎇ op == 1u32 {{ std::bn_from_u64(&!b, p); }} ⇝ {{\n        ⎇ op == 2u32 {{ std::bn_mul_small(&!a, p as u32); }} ⇝ {{\n          ⎇ op == 3u32 {{ std::bn_add(&!a, &b); }} ⇝ {{\n            ⎇ op == 4u32 {{ std::bn_sub(&!a, &b); }} ⇝ {{\n              ⎇ op == 5u32 {{ std::bn_mul_pow2(&!a, p as usize); }} ⇝ {{\n                ⎇ op == 6u32 {{ std::bn_mul_pow10(&!a, p as usize); }} ⇝ {{\n                  ⎇ op == 7u32 {{ std::bn_add_into(&!t, &a, &b); h ← fold_big(h, &t); }} ⇝ {{\n                    c ≔ std::bn_cmp(&a, &b);\n                    h ← fold(h, ⌥ c {{ Ordering::Less ↦ 1u64, Ordering::Equal ↦ 2u64, Ordering::Greater ↦ 3u64 }});\n                  }}\n                }}\n              }}\n            }}\n          }}\n        }}\n      }}\n    }}\n    h ← fold_big(h, &a);\n    i ← i + 1usize;\n  }}\n  h\n}}\n",
        ops.join(", "),
        ps.join(", ")
    )
}

/// chạy mô hình; kiểm chéo với u128 khi cả hai toán hạng vừa 128 bit
fn bn_model(script: &[(u32, u64)]) -> u64 {
    let fold = |h: u64, v: u64| h.wrapping_mul(31).wrapping_add(v);
    let fold_big = |mut h: u64, a: &Big| {
        for &x in a {
            h = fold(h, x as u64);
        }
        h
    };
    let (mut a, mut b) = (b_from(0), b_from(0));
    let mut h = 7u64;
    for &(op, p) in script {
        let before = (b_u128(&a), b_u128(&b));
        match op {
            0 => a = b_from(p),
            1 => b = b_from(p),
            2 => {
                a = b_mul_small(&a, p as u32);
                if let (Some(x), _) = before {
                    if let Some(w) = x.checked_mul(p as u32 as u128) {
                        assert_eq!(b_u128(&a), Some(w), "mul_small ≠ u128");
                    }
                }
            }
            3 => {
                a = b_add(&a, &b);
                if let (Some(x), Some(y)) = before {
                    if let Some(w) = x.checked_add(y) {
                        assert_eq!(b_u128(&a), Some(w), "add ≠ u128");
                    }
                }
            }
            4 => {
                a = b_sub(&a, &b);
                if let (Some(x), Some(y)) = before {
                    if x >= y {
                        assert_eq!(b_u128(&a), Some(x - y), "sub ≠ u128");
                    }
                }
            }
            5 => {
                a = b_shl(&a, p as usize);
                if let (Some(x), _) = before {
                    if p < 128 && x.leading_zeros() as u64 >= p {
                        assert_eq!(b_u128(&a), Some(x << p), "mul_pow2 ≠ u128");
                    }
                }
            }
            6 => {
                a = b_pow10(&a, p as usize);
                if let (Some(x), _) = before {
                    if p < 39 {
                        if let Some(w) = x.checked_mul(10u128.pow(p as u32)) {
                            assert_eq!(b_u128(&a), Some(w), "mul_pow10 ≠ u128");
                        }
                    }
                }
            }
            7 => h = fold_big(h, &b_add(&a, &b)),
            _ => h = fold(h, b_cmp(&a, &b)),
        }
        h = fold_big(h, &a);
    }
    h
}

#[test]
fn bignum_ops_match_model_three_ways() {
    let mut rng = Rng(0x00b1_6000_0000_0001);
    // ca nhỏ (vừa 128 bit, kiểm chéo u128 trong mô hình) + ca lớn (tới 1280 bit, có tràn bị bỏ)
    for (ci, (small, steps)) in [(true, 24), (true, 24), (false, 24), (false, 24)]
        .into_iter()
        .enumerate()
    {
        let script = bn_script(&mut rng, steps, small);
        let src = bn_program(&script);
        let (interp, llvm, _) = run3(&src, &format!("bn{ci}"), true)
            .unwrap_or_else(|e| panic!("chương trình bn {ci}: {e}"));
        let want = bn_model(&script).to_string();
        assert_eq!(llvm.as_deref(), Some(want.as_str()), "llvm bn {ci}");
        assert_eq!(interp.as_deref(), Some(want.as_str()), "thông dịch bn {ci}");
    }
    // ca LLVM dài hơn
    for ci in 0..6 {
        let script = bn_script(&mut rng, 300, ci % 2 == 0);
        let src = bn_program(&script);
        let (_, llvm, _) =
            run3(&src, &format!("bnl{ci}"), false).unwrap_or_else(|e| panic!("bn dài {ci}: {e}"));
        assert_eq!(
            llvm.as_deref(),
            Some(bn_model(&script).to_string().as_str()),
            "llvm bn dài {ci}"
        );
    }
}

#[allow(dead_code)]
fn _unused(_: Duration) {
    let _ = run_exe_timeout;
}
