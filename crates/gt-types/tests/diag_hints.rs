//! Thông báo lỗi kiểu và khớp mẫu phải nêu đúng nguyên nhân và một cách sửa. Chỉ kiểm lời, không đổi việc nhận hay bác.
mod common;
use common::*;

fn says(src: &str, code: &str, parts: &[&str]) {
    let out = one(src);
    let all: Vec<String> = out
        .report
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str() == code)
        .map(|d| d.message.clone())
        .collect();
    for p in parts {
        assert!(
            all.iter().any(|m| m.contains(p)),
            "{src}\nthiếu `{p}`: {all:?}"
        );
    }
}

#[test]
fn a_variant_used_as_a_value_is_an_error_not_an_internal_crash() {
    let e = "⊔ C { Red, Blue(u64) }\n";
    for body in [
        "ƒ f() ! ∅ { c ≔ C::Blue; }",
        "ƒ f() ! ∅ { x ≔ (C::Blue, 1u64); }",
        "ƒ h() → ƒ(u64) → C ! ∅ ! ∅ { C::Blue }",
    ] {
        says(&format!("{e}{body}"), "E0301", &["C::Blue(…)"]);
    }
    ok(&format!("{e}ƒ f() → C ! ∅ {{ (C::Blue)(1u64) }}"));
}

#[test]
fn a_missing_match_case_is_named_as_precisely_as_the_arms_allow() {
    let e = "⊔ E { A, B(bool), C(bool, bool) }\n";
    let m = |arms: &str| format!("{e}ƒ f(x: E) → u64 ! ∅ {{ ⌥ x {{ {arms} }} }}");
    says(&m("A ↦ 1, B(_) ↦ 2"), "E0305", &["`C(_, _)`"]);
    says(
        &m("A ↦ 1, B(true) ↦ 2, C(_, _) ↦ 3"),
        "E0305",
        &["`B(false)`"],
    );
    says(
        "ƒ f(t: (bool, bool)) → u64 ! ∅ { ⌥ t { (true, _) ↦ 1, (false, true) ↦ 2 } }",
        "E0305",
        &["`(false, false)`"],
    );
    says(
        &m("E::Z ↦ 1, _ ↦ 2"),
        "E0301",
        &["`E` không có biến thể `Z`", "A, B, C"],
    );
}

#[test]
fn a_reference_off_by_one_layer_says_which_way_to_go() {
    let f = |p: &str, body: &str| format!("ƒ g(x: {p}) ! ∅ {{}}\nƒ f() ! ∅ {{ {body} }}");
    says(&f("&u64", "a ≔ 1u64; g(a);"), "E0301", &["ví dụ `&x`"]);
    says(&f("&!u64", "a ≔ 1u64; g(&a);"), "E0301", &["`&!x`"]);
    says(&f("u64", "a ≔ 1u64; g(&a);"), "E0301", &["ví dụ `*x`"]);
    says(
        "ƒ f(x: &u64) ! ∅ { *x ← 1; }",
        "E0308",
        &["tham chiếu chỉ đọc `&u64`"],
    );
}

#[test]
fn messages_about_type_parameters_use_the_written_name() {
    says(
        "ƒ mx<Elem>(a: Elem, b: Elem) → bool ! ∅ { a > b }",
        "E0301",
        &["gặp `Elem`", "`Elem: Ord`"],
    );
    says(
        "ƒ f<Elem>(a: Elem) → u64 ! ∅ { a.area() }",
        "E0309",
        &["cho kiểu `Elem`", "<Elem: Trait>"],
    );
}

#[test]
fn an_if_without_else_that_has_a_value_says_so() {
    says("ƒ f() ! ∅ { ⎇ true { 1u64 } }", "E0301", &["không có `⇝`"]);
}

#[test]
fn a_for_loop_over_a_double_reference_or_a_vec_says_what_to_write() {
    says("ƒ f(s: &[u8]) ! ∅ { ⟳ c in &s { } }", "E0301", &["bỏ `&`"]);
    says(
        "ƒ f<'a>(v: &Vec<'a, u32>) ! ∅ { ⟳ x in v { } }",
        "E0301",
        &["theo chỉ số"],
    );
}
