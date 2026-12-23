//! FB-EXPX-6: vị trí báo lỗi và khôi phục sau lỗi của bộ phân tích cú pháp.
fn errors(src: &str) -> Vec<(String, String)> {
    let ds = gt_parser::parse("t.gt", src).report.diagnostics;
    ds.into_iter()
        .map(|d| {
            let at = src[d.span.start as usize..d.span.end as usize].to_string();
            (d.message, at)
        })
        .collect()
}

#[test]
fn a_second_rest_pattern_is_reported_at_that_pattern() {
    let src = "ƒ f(t: (u8, u8, u8)) → u8 ! ∅ { ⌥ t { (a, b, .., ..) ↦ a, } }";
    let (tok, span) = &errors(src)[0];
    assert!(tok.contains("một `..`"), "{tok}");
    assert_eq!(span, "..");
}

#[test]
fn a_stray_doc_comment_does_not_swallow_the_next_statement() {
    let src = "ƒ f() → u8 ! ∅ {\n/// lạc chỗ\nx ≔ +;\n0 }";
    assert_eq!(errors(src).len(), 2, "{:?}", errors(src));
}
