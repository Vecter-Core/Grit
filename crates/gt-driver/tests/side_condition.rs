//! ADR-M8-30: vế điều kiện không bao giờ tiến (hai vế bất biến) không được che ứng viên biến thể của vế kia.
use gt_driver::{Options, check};
use gt_resolve::SourceInput;

fn codes(body: &str) -> Vec<String> {
    let text = format!(
        "ƒ f(s: &[u8], n: usize) ! ∅ {{\n μk ≔ 0usize; μd ≔ n;\n {body}\n}}\nƒ main() ! ∅ {{ }}\n"
    );
    check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text,
        }],
        &Options::default(),
    )
    .expect("đầu vào hợp lệ")
    .report
    .diagnostics
    .iter()
    .filter(|d| d.code.as_str().starts_with('E'))
    .map(|d| d.code.as_str().to_string())
    .collect()
}

#[test]
fn a_side_condition_does_not_hide_the_candidate_of_the_other_conjunct_adr_m8_30() {
    for l in [
        "⟳ k < n / 2usize ∧ n <= s.len() { k ← k + 1usize; }",
        "⟳ n <= s.len() ∧ k < n / 2usize { k ← k + 1usize; }",
        "⟳ d ≠ 0usize ∧ n <= s.len() { d ← d - 1usize; }",
        "⟳ (k as u128) < (n as u128) ∧ 0usize < s.len() { k ← k + 1usize; }",
        "⟳ k < n ∧ n <= s.len() { k ← k + 1usize; }",
    ] {
        assert_eq!(codes(l), Vec::<String>::new(), "{l}");
    }
    // vế phụ chỉ có biến bất biến, vòng chạy tối đa một lượt: vẫn qua như trước
    assert_eq!(codes("⟳ n < s.len() { ⊠; }"), Vec::<String>::new());
}

#[test]
fn a_loop_that_makes_no_progress_stays_rejected_adr_m8_30() {
    for l in [
        "⟳ k < n / 2usize ∧ n <= s.len() { d ← d +% 1usize; }",
        "⟳ d ≠ 0usize ∧ n <= s.len() { d ← d -% 2usize; }",
        "⟳ n <= s.len() { k ← k + 1usize; }",
        "μm ≔ n; ⟳ k < n / 2usize ∧ m <= s.len() { m ← m; }",
    ] {
        assert!(!codes(l).is_empty(), "nhận sai: {l}");
    }
}
