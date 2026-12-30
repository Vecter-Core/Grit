//! ADR-M8-36 (FB-SIFT-1): sau phép nhân có kiểm tra `k * x` (không dấu, `k ≥ 1`), M8 biết `x ≤ k * x`.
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
fn a_heap_sift_down_is_accepted() {
    for f in [
        "ƒ f(m: usize) → usize ! ∅ { μi ≔ 0usize; ⟳ 2usize * i + 1usize < m { μc ≔ 2usize * i + 1usize; ⎇ c + 1usize < m { c ← c + 1usize; } i ← c; } i }",
        "ƒ f(m: usize) → usize ! ∅ { μi ≔ 0usize; ⟳ 2usize * i + 1usize < m ↓ m - i { i ← 2usize * i + 1usize; } i }",
        "ƒ f(m: usize) → usize ! ∅ { μi ≔ 0usize; ⟳ i * 2usize < m { i ← i + 1usize; } i }",
    ] {
        assert!(accepted(f), "bị từ chối oan: {f}");
    }
}

#[test]
fn a_product_bound_needs_every_side_condition() {
    for f in [
        // không dấu: i = -1 đứng yên mãi
        "ƒ f(m: i64) → i64 ! ∅ { μi ≔ 0i64 - 1i64; ⟳ 2i64 * i < m ↓ m - i { i ← 2i64 * i + 1i64; } i }",
        // hằng 0: không được suy ra i ≤ 0
        "ƒ f(m: usize) → usize ! ∅ { μi ≔ m; ⟳ i > 0usize ↓ i { c ≔ 0usize * i; ⎇ i <= c { i ← i - 1usize; } } i }",
        // nhân quấn
        "ƒ f(m: usize) → usize ! ∅ { μi ≔ 0usize; ⟳ true ↓ m - i { c ≔ 2usize *% i; ⎇ c > m { ⊠; } i ← c; } i }",
        // ghi chính thừa số
        "ƒ f(m: usize) → usize ! ∅ { μi ≔ 0usize; ⟳ i < m ↓ m - i { i ← 2usize * i; } i }",
        // thừa số không phải hằng
        "ƒ f(k: usize) → usize ! ∅ { μi ≔ 5usize; ⟳ i > 0usize ↓ i { c ≔ k * i; ⎇ i <= c { i ← i - 1usize; } } i }",
        // tích bị gán lại, ghi qua tham chiếu, thừa số đổi sau phép nhân
        "ƒ f(m: usize) → usize ! ∅ { μi ≔ m; ⟳ i > 0usize ↓ i { μd ≔ 2usize * i; d ← 0usize; ⎇ i <= d { i ← i - 1usize; } } i }",
        "ƒ f(m: usize) → usize ! ∅ { μi ≔ m; ⟳ i > 0usize ↓ i { μd ≔ 2usize * i; r ≔ &!d; *r ← 0usize; ⎇ i <= d { i ← i - 1usize; } } i }",
        "ƒ f(m: usize) → usize ! ∅ { μi ≔ 0usize; ⟳ i < m ↓ m - i { d ≔ 2usize * i; i ← i + 1usize; ⎇ i > d { i ← 0usize; } } i }",
        "ƒ f(m: usize) → usize ! ∅ { μi ≔ 0usize; ⟳ 2usize * i < m { } i }",
    ] {
        assert!(!accepted(f), "nhận sai: {f}");
    }
}
