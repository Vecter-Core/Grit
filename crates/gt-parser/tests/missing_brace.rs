//! Thiếu một `}` chỉ được báo một lỗi: khai báo lùi lề ngang khối đang mở thì khối đó coi như đã đóng.
use gt_parser::parse;

fn messages(src: &str) -> Vec<String> {
    parse("t.gt", src)
        .report
        .diagnostics
        .iter()
        .map(|d| d.message.clone())
        .collect()
}

#[test]
fn one_missing_brace_is_one_error() {
    for src in [
        // thân hàm thiếu `}`, sau đó là nhiều item
        "ƒ a() ! ∅ { f();\n■ X: u32 ≔ 1u32;\nƒ b() ! ∅ { }\n■ Y: u32 ≔ 2u32;\nƒ main() ! ∅ { }\n",
        "ƒ a(n: u32) ! ∅ {\n  ⎇ n > 0u32 {\n    f();\n}\nƒ b() ! ∅ { }\nƒ main() ! ∅ { }\n",
        // biểu thức cuối không có `;`
        "ƒ a() → u32 ! ∅ { 1u32\nƒ b() ! ∅ { }\n□ Z: u32 ≔ 1u32;\nƒ main() ! ∅ { }\n",
        // phương thức trong `⊐`
        "▢ P { x: u32 }\n⊐ P {\n  ƒ a(&self) ! ∅ {\n    f();\n  ƒ b(&self) ! ∅ { }\n  ƒ c(&self) ! ∅ { }\n}\nƒ main() ! ∅ { }\n",
    ] {
        let m = messages(src);
        assert_eq!(m.len(), 1, "{src}{m:?}");
        assert!(m[0].contains("`}`"), "{src}{m:?}");
    }
}

#[test]
fn an_indented_item_inside_a_block_keeps_the_old_message() {
    let m = messages("ƒ a() ! ∅ {\n  ƒ b() ! ∅ { }\n}\n");
    assert!(!m.is_empty() && !m[0].contains("thiếu `}`"), "{m:?}");
}

#[test]
fn a_missing_closing_delimiter_does_not_end_the_enclosing_block_early() {
    for src in [
        "▢ S { a: u32, n: u32 }\nƒ a() ! ∅ { f(S { a: g(1, n: 8 }) + 1); h(); }\nƒ main() ! ∅ { }\n",
        "ƒ a() ! ∅ { ⎇ c { f([1, 2); } h(); }\nƒ main() ! ∅ { }\n",
        "ƒ a() ! ∅ { x ≔ f(1; h(); }\nƒ main() ! ∅ { }\n",
    ] {
        let m = messages(src);
        assert_eq!(m.len(), 1, "{src}{m:?}");
    }
}

#[test]
fn an_error_inside_the_block_is_not_followed_by_a_missing_brace_report() {
    let m = messages("ƒ a(c: bool) → u32 ! ∅ { ⎇ c { 1u32 ⇝ { 2u32 } }\nƒ main() ! ∅ { }\n");
    assert_eq!(m.len(), 1, "{m:?}");
}
