//! ADR-M8-04: biến thể hai biến mà mỗi nhánh tiến một biến (`trộn`, hai con trỏ, zigzag). Nghĩa vụ biến thể được thử lại trên từng đường vào
//! cạnh lùi; nhận khi MỌI đường đều giảm, một đường đứng yên là vẫn E0702.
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
    v
}

fn two(body: &str) -> String {
    format!(
        "ƒ f(n: u32, k: u32) → u32 ! ∅ ⊳ n < 1000u32 {{ μi ≔ 0u32; μj ≔ n; ⟳ i < j ↓ j - i {{ {body} }} i }}\n\
         ƒ main() ! ∅ {{ }}\n"
    )
}

fn accepted(body: &str) {
    let src = two(body);
    assert_eq!(codes(&src), Vec::<String>::new(), "\n{src}");
}

fn rejected(body: &str) {
    let src = two(body);
    assert_eq!(codes(&src), vec!["E0702".to_string()], "\n{src}");
}

#[test]
fn each_branch_advancing_one_side_is_accepted() {
    accepted("⎇ k < 5u32 { i ← i + 1u32; } ⇝ { j ← j - 1u32; }");
    accepted("⎇ (j - i) % 2u32 == 0u32 { i ← i + 1u32; } ⇝ { j ← j - 1u32; }");
    accepted("⎇ k < 5u32 { i ← i + 1u32; } ⇝ { ⎇ k < 2u32 { j ← j - 1u32; } ⇝ { i ← i + 1u32; } }");
    // phần chung sau điểm nối
    accepted("μx ≔ 0u32; ⎇ k < 5u32 { i ← i + 1u32; } ⇝ { j ← j - 1u32; } x ← x +% 1u32;");
}

#[test]
fn merging_two_slices_is_accepted() {
    let src = "ƒ f(a: &[u32], b: &[u32]) → u64 ! ∅ { μi ≔ 0usize; μj ≔ 0usize; μs ≔ 0u64; \
               ⟳ i < a.len() ∧ j < b.len() ↓ (a.len() - i) + (b.len() - j) { \
               ⎇ a[i] < b[j] { s ← s +% a[i] as u64; i ← i + 1usize; } ⇝ { s ← s +% b[j] as u64; j ← j + 1usize; } } s }\n\
               ƒ main() ! ∅ { }\n";
    assert_eq!(codes(src), Vec::<String>::new());
}

#[test]
fn one_branch_that_does_not_advance_is_rejected() {
    rejected("⎇ k < 5u32 { i ← i + 1u32; }");
    rejected("⎇ k < 5u32 { i ← i + 1u32; } ⇝ { j ← j; }");
    rejected("⎇ k < 5u32 { i ← i + 1u32; } ⇝ { j ← j - 0u32; }");
    rejected("⎇ k < 5u32 { i ← i + 1u32; } ⇝ { ⎇ k < 7u32 { j ← j - 1u32; } }");
    // nhánh lùi ra xa
    rejected("⎇ k < 5u32 { i ← i + 1u32; } ⇝ { ⎇ j < 2000u32 { j ← j + 1u32; } }");
    // một nhánh đổi cả hai cùng chiều
    rejected("⎇ k < 5u32 { i ← i + 1u32; } ⇝ { ⎇ j < 2000u32 { i ← i + 1u32; j ← j + 1u32; } }");
}
