//! Đợt V3 (Gemini, 2026-12-01), V3-22: lỗi "hậu-xanh" ở backend LLVM — `check` XANH nhưng `build`/`run --backend=llvm` ĐỎ (E1101).
//! (cg06) IR Guard báo giả cờ UB `fast` vì khớp chuỗi trong TÊN symbol `@"static.<m>::fast"` (FB-V3-22a);
//! (cg04) `i128/u128 as f64` sinh hằng `i64` trộn với toán hạng `i128` ⇒ LLVM verifier từ chối (FB-V3-22b).
//! Chạy exe thật ở cả 3 hồ sơ và so với thông dịch MIR.
#![cfg(feature = "llvm")]
use std::process::Command;

fn run(name: &str, src: &str, profile: &str, backend: &str) -> (Option<i32>, String) {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let d = std::env::temp_dir().join(format!("gt-v3guard-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("tạo thư mục tạm");
    let f = d.join(format!("{name}.gt"));
    std::fs::write(&f, src).expect("ghi");
    let o = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .args([
            "run",
            &format!("--backend={backend}"),
            &format!("--profile={profile}"),
        ])
        .arg(&f)
        .output()
        .expect("chạy gritc");
    let out = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    let _ = std::fs::remove_dir_all(&d);
    (o.status.code(), out)
}

const PROFILES: [&str; 3] = ["dev", "release", "release-o2"];

fn expect_llvm_value(name: &str, src: &str, want: &str) {
    for p in PROFILES {
        let (code, out) = run(name, src, p, "llvm");
        assert!(
            out.contains(&format!("main trả về {want}")),
            "[llvm/{p}] {code:?}\n{out}"
        );
    }
}

/// FB-V3-22a (cg06): tên của Grit (static, hàm, biến, trường, kiểu) trùng từ khoá cờ LLVM (`fast`, `nsw`, `nuw`, `exact`, `contract`,
/// `samesign`, `nneg`, `disjoint`, `inttoptr`...) KHÔNG được làm IR Guard từ chối. Trước sửa: `E1101` "cờ sinh poison/UB `fast`" ở mọi hồ sơ.
#[test]
fn identifiers_spelled_like_llvm_flags_are_not_rejected_by_the_guard_v3_22() {
    expect_llvm_value(
        "cg06",
        "■ fast: i64 ≔ 1i64;\nƒ main() → i64 ! ∅ { fast }\n",
        "1",
    );
    let src = "■ nsw: u32 ≔ 1u32;\n■ samesign: u32 ≔ 2u32;\n□ exact: u32 ≔ 3u32;\n\
               ▢ contract { nuw: u32, disjoint: u32 }\n\
               ƒ nneg(inttoptr: u32) → u32 ! ∅ { inttoptr }\n\
               ƒ main() → u32 ! ∅ {\n  reassoc ≔ contract { nuw: nsw, disjoint: samesign };\n  \
               afn ≔ nneg(reassoc.nuw +% reassoc.disjoint);\n  afn +% exact\n}\n";
    expect_llvm_value("flagnames", src, "6");
}

/// FB-V3-22b (cg04): `i128`/`u128` `as f64` (kiểm "chính xác" |x| ≤ 2^53, D1) phải dựng được và trùng thông dịch MIR, kể cả abort
/// `cast_lossy` ngay trên biên 2^53+1. Trước sửa: `E1101` "LLVM verifier từ chối: Both operands to a binary operator are not of the same type".
#[test]
fn i128_and_u128_as_f64_build_and_agree_with_the_interpreter_v3_22() {
    let ok = "ƒ s(x: i128) → i64 ! ∅ { ⌥ (x as f64).to_i64() { Some(v) ↦ v, None ↦ 0i64 } }\n\
              ƒ u(x: u128) → i64 ! ∅ { ⌥ (x as f64).to_i64() { Some(v) ↦ v, None ↦ 0i64 } }\n\
              ƒ main() → i64 ! ∅ { s(-9007199254740992i128) +% s(5i128) +% u(9007199254740992u128) }\n";
    expect_llvm_value("cg04", ok, "5");
    let (_, out) = run("cg04", ok, "dev", "interpreter");
    assert!(out.contains("Int(5, I64)"), "[interp] {out}");
    for (name, src) in [
        (
            "cg04s",
            "ƒ s(x: i128) → i64 ! ∅ { ⌥ (x as f64).to_i64() { Some(v) ↦ v, None ↦ 0i64 } }\n\
             ƒ main() → i64 ! ∅ { s(9007199254740993i128) }\n",
        ),
        (
            "cg04n",
            "ƒ s(x: i128) → i64 ! ∅ { ⌥ (x as f64).to_i64() { Some(v) ↦ v, None ↦ 0i64 } }\n\
             ƒ main() → i64 ! ∅ { s(-9007199254740993i128) }\n",
        ),
        (
            "cg04u",
            "ƒ u(x: u128) → i64 ! ∅ { ⌥ (x as f64).to_i64() { Some(v) ↦ v, None ↦ 0i64 } }\n\
             ƒ main() → i64 ! ∅ { u(340282366920938463463374607431768211455u128) }\n",
        ),
    ] {
        for p in PROFILES {
            let (code, out) = run(name, src, p, "llvm");
            assert!(
                code == Some(70) && out.contains("cast_lossy"),
                "[llvm/{p}] {name}: {code:?}\n{out}"
            );
        }
        let (code, out) = run(name, src, "dev", "interpreter");
        assert!(
            code == Some(70) && out.contains("cast_lossy"),
            "[interp] {name}: {code:?}\n{out}"
        );
    }
}
