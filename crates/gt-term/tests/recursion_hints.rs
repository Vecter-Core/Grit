//! Lời nhắc E0702 ở lời gọi đệ quy (ADR-M8-46). Mỗi cách viết được nhắc đều phải được nhận. CHỈ đổi thông báo.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_kernel::CertifiedProver;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

fn messages(f: &str) -> String {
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
        .iter()
        .map(|d| d.message.clone())
        .collect()
}

const LEN: &str = "không còn biết độ dài";
const BOTH: &str = "và ≥ 0 kể cả khi";

#[test]
fn a_length_lost_after_writing_through_the_slice_is_explained() {
    for (bad, good) in [
        (
            "ƒ f(a: &![u64], k: usize) ! ∅ ↓ a.len() - k { ⎇ k >= a.len() { ⏎; } a[k] ← 0u64; f(a, k + 1usize); }",
            "ƒ f(a: &![u64], n: usize, k: usize) ! ∅ ↓ n - k { ⎇ k >= n { ⏎; } a[k] ← 0u64; f(a, n, k + 1usize); }",
        ),
        (
            "ƒ g(a: &![u64]) ! ∅ { }\nƒ f(a: &![u64], k: usize) ! ∅ ↓ a.len() - k { ⎇ k >= a.len() { ⏎; } g(a); f(a, k + 1usize); }",
            "ƒ g(a: &![u64]) ! ∅ { }\nƒ f(a: &![u64], n: usize, k: usize) ! ∅ ↓ n - k { ⎇ k >= n { ⏎; } g(a); f(a, n, k + 1usize); }",
        ),
    ] {
        let m = messages(bad);
        assert!(m.contains(LEN), "{bad}: {m}");
        assert_eq!(messages(good), "", "{good}");
    }
}

#[test]
fn a_difference_variant_says_both_halves_are_needed() {
    for (bad, good) in [
        (
            "ƒ f(a: &[u64], i: usize) ! ∅ ↓ a.len() - i { ⎇ i < a.len() { f(a, i + i + 1usize); } }",
            "ƒ f(a: &[u64], i: usize) ! ∅ ↓ a.len() - i { ⎇ i < a.len() { j ≔ i + i + 1usize; ⎇ j < a.len() { f(a, j); } } }",
        ),
        (
            "ƒ f(next: &[usize], i: usize) ! ∅ ↓ next.len() - i { ⎇ i >= next.len() { ⏎; } j ≔ next[i]; ⎇ j > i { f(next, j); } }",
            "ƒ f(next: &[usize], i: usize) ! ∅ ↓ next.len() - i { ⎇ i >= next.len() { ⏎; } j ≔ next[i]; ⎇ j > i ∧ j < next.len() { f(next, j); } }",
        ),
    ] {
        let m = messages(bad);
        assert!(m.contains(BOTH) && !m.contains(LEN), "{bad}: {m}");
        assert_eq!(messages(good), "", "{good}");
    }
}

#[test]
fn a_plain_counter_gets_neither_hint() {
    let m = messages("ƒ f(n: u64) ! ∅ ↓ n { f(n); }");
    assert!(
        m.contains("giảm nghiêm ngặt") && !m.contains(LEN) && !m.contains(BOTH),
        "{m}"
    );
}
