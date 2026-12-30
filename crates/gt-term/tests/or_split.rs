//! ADR-M8-14: `↓` của vòng `⟳ a ∨ b` được chứng minh riêng cho từng đường vào thân. Chỉ thử khi cách thường thất bại.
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

// các trần của phần tách: đổi trần là đổi tập chương trình được nhận
#[test]
fn the_split_limits_are_pinned() {
    let body = "↓ (n - i) + (m - j) { ⎇ i < n { i ← i + 1u64; } ⇝ { j ← j + 1u64; } }";
    let four = "i < n ∨ j < m ∨ (i < n ∧ h < k) ∨ (j < m ∧ h < k)";
    let five = format!("{four} ∨ (i < n ∧ j < m)");
    assert_eq!(
        codes(&format!("{DECLS} ⟳ {four} {body} }}")),
        Vec::<String>::new()
    );
    assert_eq!(codes(&format!("{DECLS} ⟳ {five} {body} }}")), vec!["E0702"]);
    // vòng lồng trong thân: không tách
    let nested = "⟳ i < n ∨ j < m ↓ (n - i) + (m - j) { ⎇ i < n { i ← i + 1u64; } ⇝ { j ← j + 1u64; } μt ≔ 0u64; ⟳ t < k { t ← t + 1u64; } }";
    assert_eq!(codes(&format!("{DECLS} {nested} }}")), vec!["E0702"]);
}

// sáu vòng dùng đúng 24 biến bóng: vẫn được chạy lại
#[test]
fn six_disjunction_loops_still_fit_the_ghost_budget() {
    let mut f = String::from("ƒ f(n: u64, m: u64) ! ∅ { ");
    for x in 0..6 {
        f += &format!(
            "μi{x} ≔ 0u64; μj{x} ≔ 0u64; ⟳ i{x} < n ∨ j{x} < m ↓ (n - i{x}) + (m - j{x}) {{ ⎇ i{x} < n {{ i{x} ← i{x} + 1u64; }} ⇝ {{ j{x} ← j{x} + 1u64; }} }} "
        );
    }
    f += "}";
    assert_eq!(codes(&f), Vec::<String>::new(), "{f}");
}

// trần 200 khối chép thêm: thân nhỏ hơn thì được tách, lớn hơn thì không
#[test]
fn the_copied_body_size_is_capped() {
    let loop_with = |ifs: usize| {
        let pad = "⎇ k > 0u64 { } ⇝ { } ".repeat(ifs);
        format!(
            "{DECLS} ⟳ i < n ∨ j < m ↓ (n - i) + (m - j) {{ {pad}⎇ i < n {{ i ← i + 1u64; }} ⇝ {{ j ← j + 1u64; }} }} }}"
        )
    };
    assert_eq!(codes(&loop_with(30)), Vec::<String>::new());
    assert_eq!(codes(&loop_with(120)), vec!["E0702"]);
}

// đường đi tắt bằng `⊡` trong thân đã tách vẫn là cạnh lùi phải giảm
#[test]
fn a_continue_that_skips_progress_is_rejected() {
    for f in [
        "⟳ i < n ∨ j < m ↓ (n - i) + (m - j) { ⎇ i < n { i ← i + 1u64; ⊡; } ⊡; }",
        "⟳ i < n ∨ j < m ↓ (n - i) + (m - j) { ⎇ k > 0u64 { ⊡; } ⎇ i < n { i ← i + 1u64; } ⇝ { j ← j + 1u64; } }",
    ] {
        assert_eq!(codes(&format!("{DECLS} {f} }}")), vec!["E0702"], "{f}");
    }
}

// vòng `∨` nằm TRONG vòng khác vẫn được tách (kiểu trộn từng đoạn của sắp xếp trộn); CHỨA một vòng thì không
#[test]
fn a_merge_loop_nested_in_another_loop_is_accepted() {
    let merge =
        "μx ≔ 0u64; μy ≔ 0u64; ⟳ x < p ∨ y < p { ⎇ x < p { x ← x + 1u64; } ⇝ { y ← y + 1u64; } }";
    let outer = format!("{DECLS} μp ≔ 0u64; ⟳ p < n {{ {merge} p ← p + 1u64; }} }}");
    assert_eq!(codes(&outer), Vec::<String>::new());
    let stalls = merge.replace("y ← y + 1u64;", "");
    let outer = format!("{DECLS} μp ≔ 0u64; ⟳ p < n {{ {stalls} p ← p + 1u64; }} }}");
    assert_eq!(codes(&outer), vec!["E0701"]);
}

#[test]
fn a_merge_loop_that_contains_a_loop_is_rejected() {
    let f = "⟳ i < n ∨ j < m ↓ (n - i) + (m - j) { ⎇ i < n { μc ≔ 0u64; ⟳ c < k { c ← c + 1u64; } i ← i + 1u64; } ⇝ { j ← j + 1u64; } }";
    assert_eq!(codes(&format!("{DECLS} {f} }}")), vec!["E0702"]);
}

// trần biến bóng đếm mỗi (đầu vòng, biến) MỘT lần như M7 cấp: vòng `∧` có ba ứng viên dùng chung biến không được làm vòng `∨` mất lượt tách
#[test]
fn candidates_sharing_variables_do_not_block_the_split() {
    let mut f = DECLS.to_string();
    for x in 0..3 {
        f += &format!(
            "μa{x} ≔ 0u64; μb{x} ≔ 0u64; ⟳ a{x} < n ∧ b{x} < m {{ a{x} ← a{x} + 1u64; b{x} ← b{x} + 1u64; }} "
        );
    }
    f += "⟳ i < n ∨ j < m { ⎇ i < n { i ← i + 1u64; } ⇝ { j ← j + 1u64; } } }";
    assert_eq!(codes(&f), Vec::<String>::new(), "{f}");
}

// quá trần ở một vòng SAU (vòng đó vẫn qua nhờ ứng viên đủ biến bóng) không được làm vòng `∨` đứng trước mất lượt tách
#[test]
fn a_later_loop_over_the_ghost_cap_does_not_block_the_split() {
    let and_loop = |x: u32| {
        format!(
            "μa{x} ≔ 0u64; μb{x} ≔ 0u64; ⟳ a{x} < n ∧ b{x} < m {{ a{x} ← a{x} + 1u64; b{x} ← b{x} + 1u64; }} "
        )
    };
    let mut f = DECLS.to_string();
    f += "⟳ i < n ∨ j < m { ⎇ i < n { i ← i + 1u64; } ⇝ { j ← j + 1u64; } } ";
    for x in 0..4 {
        f += &and_loop(x);
    }
    f += "μc ≔ 0u64; ⟳ c < n { c ← c + 1u64; } ";
    f += &and_loop(4);
    f += "}";
    assert_eq!(codes(&f), Vec::<String>::new(), "{f}");
}

const LENS: &str = "ƒ g(a: &[u32], b: &[u32]) ! ∅ { μi ≔ 0usize; μj ≔ 0usize;";

/// FB-ORLEN-1: thân đọc `a.len()` lại sau khi tách đường vào; mỗi bản chép phải vẫn là độ dài của CÙNG lát đó.
#[test]
fn a_merge_loop_reading_len_in_every_place_is_accepted() {
    for f in [
        "⟳ i < a.len() ∨ j < b.len() { ⎇ i < a.len() { i ← i + 1usize; } ⇝ { j ← j + 1usize; } }",
        "⟳ i < a.len() ∨ j < b.len() { ⎇ j >= b.len() ∨ (i < a.len() ∧ a[i] <= b[j]) { i ← i + 1usize; } ⇝ { j ← j + 1usize; } }",
        "⟳ i < a.len() ∨ j < b.len() ↓ (a.len() - i) + (b.len() - j) { ⎇ j >= b.len() { i ← i + 1usize; } ⇝ ⎇ i >= a.len() { j ← j + 1usize; } ⇝ ⎇ a[i] <= b[j] { i ← i + 1usize; } ⇝ { j ← j + 1usize; } }",
    ] {
        assert_eq!(
            codes(&format!("{LENS} {f} }}")),
            Vec::<String>::new(),
            "{f}"
        );
    }
}

/// Phía đối: đặt tên mới cho tạm không được làm hai lát khác nhau thành một, hay quên rằng biến lát đã bị gán lại.
#[test]
fn a_merge_loop_reading_the_wrong_or_a_changing_len_is_rejected() {
    for f in [
        // so nhầm lát: `j` chạy quá `b.len()`
        "⟳ i < a.len() ∨ j < b.len() { ⎇ i < b.len() { i ← i + 1usize; } ⇝ { j ← j + 1usize; } }",
        "⟳ i < a.len() ∨ j < b.len() { ⎇ j < a.len() { j ← j + 1usize; } ⇝ { i ← i + 1usize; } }",
        // một đường không tiến
        "⟳ i < a.len() ∨ j < b.len() { ⎇ i < a.len() { i ← i + 1usize; } }",
        // lát đổi giữa các lượt
        "μs ≔ a; ⟳ i < s.len() ∨ j < b.len() { ⎇ i < s.len() { i ← i + 1usize; } ⇝ { j ← j + 1usize; s ← b; i ← 0usize; } }",
        "μs ≔ a; μt ≔ b; ⟳ i < s.len() ∨ j < t.len() { ⎇ i < s.len() { i ← i + 1usize; } ⇝ { j ← j + 1usize; u ≔ s; s ← t; t ← u; i ← 0usize; j ← 0usize; } }",
    ] {
        let c = codes(&format!("{LENS} {f} }}"));
        assert!(
            c.iter().any(|c| c == "E0701" || c == "E0702"),
            "PHẢI bác: {f}\n{c:?}"
        );
    }
}
