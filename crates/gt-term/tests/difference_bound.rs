//! ADR-M8-09: gán `a ← a - b` đọc quan hệ zone `a - b ≥ 1`, không chỉ khoảng riêng của `a` và `b`.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_kernel::CertifiedProver;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

fn codes(src: &str) -> Vec<String> {
    let (t, m) = common::mir(src);
    assert!(
        m.report.diagnostics.is_empty(),
        "{:?}\n{src}",
        common::mir_codes(&m)
    );
    let info = build_prog_info(&t, &m);
    // cùng bộ chứng minh với gritc: zone tìm, kernel quyết định
    let mut prover = CertifiedProver::new(ZoneProver::new(24));
    prover.require_kernel = true;
    let o = check_termination(&t, &m, &info, &mut prover);
    let mut v: Vec<String> = o
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect();
    v.sort();
    v.dedup();
    v
}

fn program(f: &str) -> String {
    format!("{f}\nƒ main() ! ∅ {{ }}\n")
}

#[test]
fn a_difference_known_positive_keeps_the_variable_positive() {
    for f in [
        // thuật toán trừ Euclid viết đủ hai nhánh so sánh
        "ƒ f(x: u32, y: u32) → u32 ! ∅ ⊳ x > 0u32 ⊳ y > 0u32 { μa ≔ x; μb ≔ y; ⟳ a ≠ b ↓ a + b { ⎇ a > b { a ← a - b; } ⇝ { ⎇ b > a { b ← b - a; } ⇝ { ⏎ a; } } } a }",
        "ƒ f(x: u32, y: u32) → u32 ! ∅ ⊳ x > 0u32 ⊳ y > 0u32 { μa ≔ x; μb ≔ y; ⟳ b < a ↓ a { a ← a - b; } ⟳ a < b ↓ b { b ← b - a; } a }",
    ] {
        assert_eq!(codes(&program(f)), Vec::<String>::new(), "{f}");
    }
}

#[test]
fn a_difference_that_may_be_zero_does_not_prove_progress() {
    for f in [
        // a >= b: hiệu có thể bằng 0, b có thể thành 0 và vòng đứng yên
        "ƒ f(x: u32, y: u32) → u32 ! ∅ ⊳ x > 0u32 ⊳ y > 0u32 { μa ≔ x; μb ≔ y; ⟳ a > 0u32 ↓ a { ⎇ a >= b { a ← a - b; } ⇝ { b ← b - a; } } b }",
        "ƒ f(x: u32, y: u32) → u32 ! ∅ ⊳ x >= y { μa ≔ x; μb ≔ y; d ≔ a - b; μn ≔ 10u32; ⟳ n > 0u32 ↓ n { n ← n - d; } a }",
        // bước là hiệu chỉ biết `≥ 0`: khi hi == lo thì i đứng yên
        "ƒ f(n: u64, m: u64) ! ∅ { μi ≔ 0u64; μs ≔ 1u64; lo ≔ m % 5u64; hi ≔ n % 5u64; ⟳ i < n { ⎇ hi >= lo { s ← hi - lo; i ← i + s; } ⇝ { i ← i + 1u64; } } }",
    ] {
        assert!(!codes(&program(f)).is_empty(), "nhận nhầm: {f}");
    }
}
