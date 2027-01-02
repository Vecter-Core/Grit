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

#[test]
fn edition_2_syntax_in_edition_1_is_one_error_that_names_the_edition() {
    for src in [
        "⊏ T { ƒ a(&self) ! ∅ { } }",
        "ƒ f(x: u32) → u32 ! ∅ { ⌥ x { y ⎇ y > 0u32 ↦ 1u32, _ ↦ 0u32 } }",
        "ƒ f(o: Option<u32>) → u32 ! ∅ { ⌥ o { Some(μ v) ↦ v, None ↦ 0u32 } }",
        "▢ S { a: u8 }\nƒ f(s: S) ! ∅ { ⌥ s { S { μ a } ↦ {} } }",
        "ƒ f() ! ∅ { (a, b) ≔ (1u8, 2u8); }",
        "▢ P { x: u8 }\nƒ f(p: P) ! ∅ { P { x } ≔ p; }",
    ] {
        let ds = gt_parser::parse("t.gt", src).report.diagnostics;
        let all: Vec<&str> = ds.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(all.len(), 1, "{src}: {all:?}");
        assert!(all[0].contains("thuộc edition 2"), "{src}: {all:?}");
        let ed2 = gt_parser::parse_file_with_edition(gt_span::FileId::new(0), "t.gt", src, 2);
        assert!(ed2.report.diagnostics.is_empty(), "{src}: gợi ý phải qua");
    }
    // viết nhầm `≔` cho `←` không phải cú pháp edition 2
    let m = first("ƒ f(μ s: S) ! ∅ { s.a ≔ 1u8; }");
    assert!(!m.contains("edition"), "{m}");
}

#[test]
fn recovery_does_not_add_a_second_error() {
    for (src, part) in [
        (
            "▢ P { x: i32 }\nƒ f() → P ! ∅ { P { x: 0 } \nƒ g() ! ∅ { }",
            "mong đợi",
        ),
        (
            "▢ P { x: i32, y: i32 }\nƒ f() → P ! ∅ { P { x: 0 y: 0 } }",
            "giữa các phần tử",
        ),
    ] {
        let ds = gt_parser::parse("t.gt", src).report.diagnostics;
        let all: Vec<&str> = ds.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(all.len(), 1, "{src}: {all:?}");
        assert!(all[0].contains(part), "{src}: {all:?}");
    }
    // chỉ thiếu `}` cuối tệp thì vẫn phải báo
    let m = first("ƒ f() ! ∅ { ");
    assert!(m.contains("hết tệp"), "{m}");
}

#[test]
fn a_bang_after_the_lifetime_says_the_order_to_write() {
    let m = first("▢ S<'a> { c: &'a !u64 }");
    assert!(m.contains("`&!'a T`"), "{m}");
    // tham chiếu tới never vẫn parse như cũ
    assert_eq!(first("ƒ f<'a>(x: &'a !) ! ∅ { }"), "");
}

#[test]
fn rust_guards_and_typed_closures_say_what_to_write() {
    let m = first("ƒ f(a: u32) → u32 ! ∅ { ⌥ a { x if x > 1u32 ↦ x, _ ↦ 0u32 } }");
    assert!(m.contains("mẫu ⎇ đk ↦"), "{m}");
    for closure in ["|x: u32| x", "|x| x"] {
        let m = first(&format!("ƒ f() ! ∅ {{ g ≔ {closure}; }}"));
        assert!(m.contains("viết hàm riêng"), "{closure}: {m}");
    }
}

#[test]
fn a_mutable_self_parameter_says_how_to_get_a_mutable_binding() {
    let m = first("▢ S { a: u64 }\n⊐ S { ƒ f(μself) ! ∅ { } }");
    assert!(m.contains("`μb ≔ self;`"), "{m}");
}
