//! ADR-M8-15: biến thể tự suy cho vòng trộn (`a ∧ b`, `a ∨ b`: tổng hai hiệu) và cho `x ≠ 0` (chính `x`). Chỉ là ứng viên: M7 vẫn phải chứng minh.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_kernel::CertifiedProver;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

fn codes(f: &str) -> Vec<String> {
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
        .map(|d| d.code.as_str().to_string())
        .collect()
}

const HEAD: &str =
    "ƒ f(a: &[u64], b: &[u64], out: &![u64]) → usize ! ∅ { μi ≔ 0usize; μj ≔ 0usize; μk ≔ 0usize;";

#[test]
fn a_merge_loop_needs_no_written_variant() {
    for f in [
        "⟳ i < a.len() ∧ j < b.len() { ⎇ a[i] <= b[j] { i ← i + 1usize; } ⇝ { j ← j + 1usize; } } k }",
        // trộn thật: đọc và GHI ra `out`, hàng nào cạn thì lấy hàng kia
        "⟳ i < a.len() ∨ j < b.len() { ⎇ j >= b.len() ∨ (i < a.len() ∧ a[i] <= b[j]) { out[k] ← a[i]; i ← i + 1usize; } ⇝ { out[k] ← b[j]; j ← j + 1usize; } k ← k +% 1usize; } k }",
        "⟳ i < a.len() ∧ j < b.len() { ⎇ a[i] < b[j] { i ← i + 1usize; } ⇝ ⎇ a[i] > b[j] { j ← j + 1usize; } ⇝ { k ← k +% 1usize; i ← i + 1usize; j ← j + 1usize; } } k }",
    ] {
        assert_eq!(codes(&format!("{HEAD} {f}")), Vec::<String>::new(), "{f}");
    }
}

#[test]
fn a_loop_until_zero_needs_no_written_variant() {
    for f in [
        "ƒ f(a: u64, b: u64) → u64 ! ∅ { μx ≔ a; μy ≔ b; ⟳ y ≠ 0u64 { r ≔ x % y; x ← y; y ← r; } x }",
        "ƒ f(a: u64) → u32 ! ∅ { μn ≔ a; μc ≔ 0u32; ⟳ n ≠ 0u64 { c ← c +% 1u32; n ← n / 2u64; } c }",
        "ƒ f(a: u64) → u32 ! ∅ { μn ≔ a; μc ≔ 0u32; ⟳ 0u64 ≠ n { n ← n / 10u64; c ← c +% 1u32; } c }",
    ] {
        assert_eq!(codes(f), Vec::<String>::new(), "{f}");
    }
}

#[test]
fn the_new_candidates_do_not_accept_a_loop_that_can_stall() {
    for f in [
        "⟳ i < a.len() ∧ j < b.len() { ⎇ a[i] <= b[j] { i ← i + 1usize; } } k }",
        "⟳ i < a.len() ∨ j < b.len() { ⎇ i < a.len() { i ← i + 1usize; } } k }",
        "⟳ i < a.len() ∨ j < b.len() { i ← i + 1usize; } k }",
        "⟳ i < a.len() ∧ j < b.len() { i ← i + 1usize; j ← 0usize; k ← k + 1usize; i ← i - 1usize; } k }",
    ] {
        assert_eq!(codes(&format!("{HEAD} {f}")), vec!["E0701"], "{f}");
    }
    for f in [
        "ƒ f(a: u64) ! ∅ { μn ≔ a; ⟳ n ≠ 0u64 { n ← n -% 2u64; } }",
        "ƒ f(a: u64) ! ∅ { μn ≔ a; ⟳ n ≠ 0u64 { n ← n % 7u64 +% 1u64; } }",
        "ƒ f(a: i64) ! ∅ { μn ≔ a; ⟳ n ≠ 0i64 { n ← n - 1i64; } }",
    ] {
        assert_eq!(codes(f), vec!["E0701"], "{f}");
    }
}

// mỗi dạng so sánh trong `∨`
#[test]
fn every_comparison_form_joins_the_disjunction_sum() {
    let head = "ƒ f(n: u64, m: u64) ! ∅ { μi ≔ 0u64; μj ≔ 0u64; μx ≔ n; μy ≔ m;";
    for f in [
        "⟳ i <= n ∨ j < m { ⎇ i <= n ∧ n < 9u64 { i ← i + 1u64; } ⇝ ⎇ j < m { j ← j + 1u64; } ⇝ { ⊠; } } }",
        "⟳ x > 0u64 ∨ y > 0u64 { ⎇ x > 0u64 { x ← x - 1u64; } ⇝ { y ← y - 1u64; } } }",
        "⟳ x >= 1u64 ∨ y >= 1u64 { ⎇ x >= 1u64 { x ← x - 1u64; } ⇝ { y ← y - 1u64; } } }",
    ] {
        assert_eq!(codes(&format!("{head} {f}")), Vec::<String>::new(), "{f}");
    }
}

// `≠ 0` đứng trước vế khác không được làm mất ứng viên của vế sau
#[test]
fn an_inequality_does_not_hide_a_later_comparison() {
    let f = "ƒ f(n: u64) ! ∅ { μi ≔ 0u64; μg ≔ 1u64; ⟳ g ≠ 0u64 ∧ i < n { i ← i + 1u64; } }";
    assert_eq!(codes(f), Vec::<String>::new(), "{f}");
}

// nhiều ứng viên trên thân đã tách: chỉ cần MỘT ứng viên qua
#[test]
fn one_good_candidate_is_enough_after_splitting() {
    let f = "ƒ f(n: u64, m: u64, k: u64) ! ∅ { μi ≔ 0u64; μj ≔ 0u64; μh ≔ 0u64; μg ≔ 0u64; ⟳ (i < n ∨ j < m) ∧ g < k ∧ h < k { ⎇ i < n { h ← h + 1u64; } ⇝ ⎇ j < m { h ← h + 1u64; } ⇝ { } } }";
    assert_eq!(codes(f), Vec::<String>::new(), "{f}");
}
