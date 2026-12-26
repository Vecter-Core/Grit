//! Thông báo lỗi cú pháp phải nêu cách sửa. Chỉ kiểm lời, không đổi việc nhận hay bác.
fn first(src: &str) -> String {
    let ds = gt_parser::parse("t.gt", src).report.diagnostics;
    ds.first().map(|d| d.message.clone()).unwrap_or_default()
}

#[test]
fn a_missing_semicolon_names_the_statement_that_needs_it() {
    let block = first("ƒ f() → u32 ! ∅ { μx ≔ 1u32; { x ← 2u32; } x }");
    assert!(block.contains("khối `{ … }` đứng riêng"), "{block}");
    for (stmt, sym) in [("⏎ 1u32", "⏎"), ("⊠", "⊠"), ("⊡", "⊡")] {
        let m = first(&format!("ƒ f() → u32 ! ∅ {{ ⟳ {{ {stmt} }} }}"));
        assert!(m.contains(&format!("sau câu lệnh `{sym}`")), "{m}");
    }
}

#[test]
fn a_missing_comma_after_a_braced_arm_says_the_comma_is_required() {
    let m = first("ƒ f(x: u8) ! ∅ { ⌥ x { 0u8 ↦ { } _ ↦ { } } }");
    assert!(m.contains("cũng cần `,`"), "{m}");
    let m = first("ƒ f(x: u8) → u8 ! ∅ { ⌥ x { 0u8 ↦ 1u8 _ ↦ 2u8 } }");
    assert!(
        !m.contains("cũng cần `,`") && m.contains("sau nhánh match"),
        "{m}"
    );
}

#[test]
fn a_generic_trait_before_for_says_what_is_not_supported() {
    let m = first("⊐ Tr<u32> for S { }");
    assert!(m.contains("chưa hỗ trợ"), "{m}");
}
