//! Lời gợi ý phải làm được theo: ép kiểu cả biểu thức hai ngôi cần ngoặc, ghi qua `&T` không sửa bằng `μ`.
mod common;

#[test]
fn a_cast_hint_on_a_binary_expression_keeps_the_parentheses() {
    let out = common::one("ƒ f(n: i32) → u32 ! ∅ { n + 1 }");
    let m = common::show(&out).join("\n");
    assert!(m.contains("viết `(…) as u32`"), "{m}");
    common::ok("ƒ f(n: i32) → u32 ! ∅ { (n + 1) as u32 }");
}

#[test]
fn a_write_method_behind_a_shared_reference_asks_for_a_unique_one() {
    for src in [
        "ƒ f(v: &Vec<u32>) ! ∅ { v.push(1u32); }",
        "ƒ f(μv: &Vec<u32>) ! ∅ { v.push(1u32); }",
        "▢ P<'a> { v: Vec<'a, u32> } ƒ f<'a>(p: &P<'a>) ! ∅ { p.v.push(1u32); }",
    ] {
        let m = common::show(&common::one(src)).join("\n");
        assert!(
            m.contains("tham chiếu đó phải là `&!`") && !m.contains("khai báo bằng `μ`"),
            "{src}\n{m}"
        );
    }
}
