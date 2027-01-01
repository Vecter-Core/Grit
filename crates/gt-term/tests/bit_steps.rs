//! ADR-M8-41: cho nghĩa vụ dừng, `shr(x, n)` với hằng `n` là `x / 2^n`, và `band(a, b)` không lớn hơn `a` lẫn `b`.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_kernel::CertifiedProver;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

fn accepted(f: &str) -> bool {
    let src = format!("{f}\nƒ main() ! ∅ {{ }}\n");
    let (t, m) = common::mir(&src);
    assert!(
        m.report.diagnostics.is_empty(),
        "{:?}\n{src}",
        common::mir_codes(&m)
    );
    let info = build_prog_info(&t, &m);
    let mut prover = CertifiedProver::new(ZoneProver::new(24));
    prover.require_kernel = true;
    check_termination(&t, &m, &info, &mut prover)
        .report
        .diagnostics
        .is_empty()
}

#[test]
fn a_loop_that_clears_or_shifts_out_bits_terminates_adr_m8_41() {
    for f in [
        "ƒ f(x: u32) → u32 ! ∅ { μv ≔ x; μn ≔ 0u32; ⟳ v ≠ 0u32 { v ← band(v, v - 1u32); n ← n +% 1u32; } n }",
        "ƒ f(x: u32) → u32 ! ∅ { μv ≔ x; μr ≔ 0u32; ⟳ v > 1u32 { v ← shr(v, 1u32); r ← r + 1u32; } r }",
        "ƒ f(x: u32) ! ∅ { μv ≔ x; ⟳ v > 0u32 { v ← shr(v, 7u32); } }",
        "ƒ f(t: &[u64], at: u32) → u64 ! ∅ { μs ≔ 0u64; μi ≔ at; ⟳ i > 0u32 { s ← s +% t[(i - 1u32) as usize]; i ← band(i, i - 1u32); } s }",
    ] {
        assert!(accepted(f), "{f}");
    }
}

#[test]
fn bit_steps_that_may_not_shrink_stay_rejected_adr_m8_41() {
    for f in [
        "ƒ f(x: u32) ! ∅ { μv ≔ x; ⟳ v > 0u32 { v ← shr(v, 0u32); } }",
        "ƒ f(x: u32, k: u32) ! ∅ ⊳ k < 32u32 { μv ≔ x; ⟳ v > 0u32 { v ← shr(v, k); } }",
        "ƒ f(x: u32, m: u32) ! ∅ { μv ≔ x; ⟳ v ≠ 0u32 { v ← band(v, m); } }",
        "ƒ f(x: u32) ! ∅ { μv ≔ x; ⟳ v ≠ 0u32 { v ← band(v, v); } }",
        "ƒ f(x: u32) ! ∅ { μv ≔ x; ⟳ v ≠ 0u32 { v ← bor(v, v - 1u32); } }",
        "ƒ f(x: u32) ! ∅ { μv ≔ x; μi ≔ 0u32; ⟳ i < v { v ← v +^ 1u32; i ← band(i +^ 1u32, v); } }",
        // hàm người dùng trùng tên không được coi là của prelude
        "ƒ g(a: u32, b: u32) → u32 ! ∅ { a }\nƒ f(x: u32) ! ∅ { μv ≔ x; ⟳ v ≠ 0u32 { v ← g(v, v - 1u32); } }",
    ] {
        assert!(!accepted(f), "{f}");
    }
}
