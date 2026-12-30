//! Đột biến sống sót trong phần mới của `analysis.rs`: mỗi vòng dưới đây có một đường không giảm nên phải bị từ chối.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_kernel::CertifiedProver;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

#[test]
fn a_loop_with_one_path_that_does_not_shrink_is_rejected() {
    for body in [
        "μi ≔ 0u64; ⟳ i < n ↓ n - i { ⎇ c { i ← i + 1u64; } }",
        "μi ≔ 0u64; ⟳ i < n { ⎇ c { i ← i + 1u64; } }",
        "μi ≔ 0u64; ⟳ i < n ↓ n - i { ⎇ c { i ← i + 1u64; } ⇝ { ⎇ e { i ← i + 1u64; } } }",
        "μi ≔ 0u64; ⟳ i < n ↓ n - i { μj ≔ i; ⎇ c { j ← i + 1u64; } i ← j; }",
        "μi ≔ 0u64; ⟳ i < n ↓ n - i { j ≔ ⎇ c { i + 1u64 } ⇝ { i + 0u64 }; i ← j; }",
        "μi ≔ 0u64; μk ≔ 0u64; ⟳ i < n ∨ k < n ↓ n - i { ⎇ i < n { i ← i + 1u64; } }",
        "μi ≔ 0u64; ⟳ i < n ↓ n - i { d ≔ ⎇ c { 1u64 } ⇝ { 0u64 }; i ← i + d; }",
        "μi ≔ 0u64; μj ≔ 0u64; ⟳ i < n ↓ (n - i) + (n - j) { ⎇ c ∧ j < n { j ← j + 1u64; } }",
        "μp ≔ P { i: 0u64, n: n }; ⟳ p.i < p.n ↓ p.n - p.i { ⎇ c { p.i ← p.i + 1u64; } }",
        "μp ≔ P { i: 0u64, n: n }; ⟳ p.i < p.n ↓ p.n - p.i { bump(&!p); }",
        "μp ≔ P { i: 0u64, n: n }; ⟳ p.i < p.n ↓ p.n - p.i { q ≔ &!p; q.i ← q.i + 0u64; }",
        "μi ≔ 0u64; ⟳ i < n ↓ n - i { ⟳ c ∧ i < n ↓ n - i { i ← i + 1u64; } }",
    ] {
        let src = format!(
            "▢ P {{ i: u64, n: u64 }}\nƒ bump(p: &!P) ! ∅ {{ }}\nƒ f(n: u64, c: bool, e: bool) ! ∅ {{ {body} }}\nƒ main() ! ∅ {{ }}"
        );
        let (t, m) = common::mir(&src);
        assert!(
            m.report.diagnostics.is_empty(),
            "{:?}\n{src}",
            common::mir_codes(&m)
        );
        let info = build_prog_info(&t, &m);
        let mut prover = CertifiedProver::new(ZoneProver::new(24));
        prover.require_kernel = true;
        assert!(
            !check_termination(&t, &m, &info, &mut prover)
                .report
                .diagnostics
                .is_empty(),
            "nhận sai: {body}"
        );
    }
}
