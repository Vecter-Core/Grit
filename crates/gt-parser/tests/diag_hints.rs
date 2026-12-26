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

#[test]
fn a_bit_operator_names_the_function_to_call() {
    let f = |e: &str| first(&format!("ƒ f(a: u32) → u32 ! ∅ {{ x ≔ {e}; x }}"));
    for (e, name) in [
        ("a >> 1u32", "shr(a, n)"),
        ("a << 1u32", "shl(a, n)"),
        ("a & 3u32", "band(a, b)"),
        ("a ^ 3u32", "bxor(a, b)"),
        ("~a", "bnot(a)"),
    ] {
        let m = f(e);
        assert!(m.contains(name), "{e}: {m}");
    }
    let m = gt_parser::parse_file_with_edition(
        gt_span::FileId::new(0),
        "t.gt",
        "ƒ f(a: u32) → u32 ! ∅ { a | 3u32 }",
        2,
    )
    .report
    .diagnostics[0]
        .message
        .clone();
    assert!(m.contains("bor(a, b)"), "{m}");
}

#[test]
fn compound_assignment_and_increment_show_the_assignment_to_write() {
    for op in ["+", "-", "*", "/", "%"] {
        let m = first(&format!("ƒ f() ! ∅ {{ μx ≔ 5u32; x {op}= 1u32; }}"));
        assert!(m.contains(&format!("x ← x {op} e")), "{op}: {m}");
    }
    let m = first("ƒ f() ! ∅ { μx ≔ 5u32; x++; }");
    assert!(m.contains("x ← x + 1"), "{m}");
}

#[test]
fn a_variant_with_named_fields_says_what_to_write_and_reports_once() {
    let out = gt_parser::parse(
        "t.gt",
        "⊔ E { A, B { need: u64, have: u64 }, C(u32) }\n⊔ F { D }",
    );
    let ds = out.report.diagnostics;
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert!(ds[0].message.contains("V(T1, T2)"), "{}", ds[0].message);
}
