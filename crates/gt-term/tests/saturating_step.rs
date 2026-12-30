//! ADR-M8-37 (FB-SATSTEP-1): với nghĩa vụ dừng, `a +^ b` không dấu được viết thành đúng định nghĩa của nó để M7 thấy bước tiến.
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
fn a_saturating_step_below_a_bound_is_progress() {
    for f in [
        "ƒ f(n: usize, p: usize) ! ∅ ⊳ p > 0usize { μm ≔ p; ⟳ m < n { m ← m +^ p; } }",
        // sàng số nguyên tố (d05 của khảo sát 30 hàm)
        "ƒ f(c: &![bool]) → usize ! ∅ { μp ≔ 2usize; μn ≔ 0usize; ⟳ p < c.len() { ⎇ ¬c[p] { n ← n +% 1usize; μm ≔ p *^ p; ⟳ m < c.len() { c[m] ← true; m ← m +^ p; } } p ← p + 1usize; } n }",
        "ƒ f(n: u8) ! ∅ { μm ≔ 0u8; ⟳ m < n ↓ n - m { m ← m +^ 200u8; } }",
    ] {
        assert!(accepted(f), "bị từ chối oan: {f}");
    }
}

#[test]
fn a_saturating_step_that_can_stand_still_is_rejected() {
    for f in [
        // bước 0
        "ƒ f(n: usize, p: usize) ! ∅ { μm ≔ 0usize; ⟳ m < n { m ← m +^ p; } }",
        // `≤` tới tận cận trên của kiểu: bão hoà đứng yên
        "ƒ f(n: u8) ! ∅ { μm ≔ 0u8; ⟳ m <= n { m ← m +^ 1u8; } }",
        // có dấu: bước âm
        "ƒ f(n: i64) ! ∅ { μm ≔ 0i64; ⟳ m < n ↓ n - m { m ← m +^ (0i64 - 1i64); } }",
        // bão hoà trừ đi ngược
        "ƒ f(n: usize) ! ∅ { μm ≔ 0usize; ⟳ m < n ↓ n - m { m ← m -^ 1usize; } }",
        // bước bị đặt về 0 qua tham chiếu
        "ƒ f(n: usize) ! ∅ { μm ≔ 0usize; μp ≔ 1usize; ⟳ m < n ↓ n - m { r ≔ &!p; *r ← 0usize; m ← m +^ p; } }",
    ] {
        assert!(!accepted(f), "nhận sai: {f}");
    }
}

#[test]
fn a_body_with_too_many_loops_skips_the_extra_retries() {
    let one = |i: usize| format!("μm{i} ≔ 1usize; ⟳ m{i} < n {{ m{i} ← m{i} +^ 1usize; }} ");
    let f = |loops: usize| {
        format!(
            "ƒ f(n: usize) ! ∅ {{ {} }}",
            (0..loops).map(one).collect::<String>()
        )
    };
    assert!(accepted(&f(2)));
    assert!(!accepted(&f(33)));
}
