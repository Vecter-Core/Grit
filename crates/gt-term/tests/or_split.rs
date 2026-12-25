//! ADR-M8-12: `↓` của vòng `⟳ a ∨ b` được chứng minh riêng cho từng đường vào thân. Chỉ thử khi cách thường thất bại.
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

const DECLS: &str = "ƒ f(n: u64, m: u64, k: u64) ! ∅ { μi ≔ 0u64; μj ≔ 0u64; μh ≔ 0u64;";

#[test]
fn a_merge_loop_with_a_variant_is_accepted() {
    for f in [
        "⟳ i < n ∨ j < m ↓ (n - i) + (m - j) { ⎇ i < n { i ← i + 1u64; } ⇝ { j ← j + 1u64; } }",
        "⟳ i < n ∨ j < m ↓ (n - i) + (m - j) { ⎇ j < m { j ← j + 1u64; } ⇝ { i ← i + 1u64; } }",
        // ba vế: điểm hợp của thân có ba đường vào (tổng BA hiệu thì zone không chứng được, kể cả vòng không có `∨`)
        "⟳ i < n ∨ j < m ∨ (i < n ∧ h < k) ↓ (n - i) + (m - j) { ⎇ i < n { i ← i + 1u64; } ⇝ { j ← j + 1u64; } }",
        "⟳ (i < n ∨ j < m) ∧ h < k ↓ (n - i) + (m - j) { ⎇ i < n { i ← i + 1u64; } ⇝ { j ← j + 1u64; } }",
        "⟳ i < n ∨ j < m ↓ (n - i) + (m - j) { ⎇ j >= m { i ← i + 1u64; } ⇝ ⎇ i >= n { j ← j + 1u64; } ⇝ ⎇ k > 0u64 { i ← i + 1u64; } ⇝ { j ← j + 1u64; } }",
    ] {
        assert_eq!(
            codes(&format!("{DECLS} {f} }}")),
            Vec::<String>::new(),
            "{f}"
        );
    }
}

#[test]
fn a_merge_loop_that_can_stall_or_run_past_is_rejected() {
    for f in [
        // một đường không tiến
        "⟳ i < n ∨ j < m ↓ (n - i) + (m - j) { ⎇ i < n { i ← i + 1u64; } }",
        "⟳ i < n ∨ j < m ↓ (n - i) + (m - j) { ⎇ j < m { j ← j + 1u64; } }",
        // tiến nhầm biến: vế đã hết lại tăng tiếp
        "⟳ i < n ∨ j < m ↓ (n - i) + (m - j) { i ← i + 1u64; }",
        "⟳ i < n ∨ j < m ↓ (n - i) + (m - j) { ⎇ i < n { j ← j + 1u64; } ⇝ { i ← i + 1u64; } }",
        // lùi
        "⟳ i < n ∨ j < m ↓ (n - i) + (m - j) { ⎇ i < n { i ← i + 1u64; j ← 0u64; } ⇝ { j ← j + 1u64; } }",
        // biến thể thiếu một vế
        "⟳ i < n ∨ j < m ↓ n - i { ⎇ i < n { i ← i + 1u64; } ⇝ { j ← j + 1u64; } }",
    ] {
        assert_eq!(codes(&format!("{DECLS} {f} }}")), vec!["E0702"], "{f}");
    }
}

// một hàm nhiều vòng `∨`: tách cùng một lượt, mỗi vòng vẫn được xét riêng
#[test]
fn several_disjunction_loops_are_judged_one_by_one() {
    let good =
        "⟳ i < n ∨ j < m ↓ (n - i) + (m - j) { ⎇ i < n { i ← i + 1u64; } ⇝ { j ← j + 1u64; } }";
    let bad = "⟳ h < k ∨ h < n ↓ (k - h) + (n - h) { }";
    assert_eq!(
        codes(&format!("{DECLS} {good} {good} }}")),
        Vec::<String>::new()
    );
    for f in [format!("{good} {bad}"), format!("{bad} {good}")] {
        assert_eq!(codes(&format!("{DECLS} {f} }}")), vec!["E0702"], "{f}");
    }
}
