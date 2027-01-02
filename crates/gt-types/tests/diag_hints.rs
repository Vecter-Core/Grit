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

#[test]
fn an_item_that_takes_the_name_of_a_prelude_variant_is_named_where_it_bites() {
    says(
        "⊔ Err { A }\nƒ f() → Result<u64, u64> ! ∅ { Err(1u64) }",
        "E0301",
        &["che `Result::Err`"],
    );
    says(
        "⊔ Some { A }\nƒ f(x: Option<u64>) → u64 ! ∅ { ⌥ x { Some(v) ↦ v, _ ↦ 0u64 } }",
        "E0301",
        &["che `Option::Some`"],
    );
    ok("⊔ Err { A }\nƒ f() → Result<u64, u64> ! ∅ { Result::Err(1u64) }");
}

#[test]
fn an_impl_header_that_is_not_a_type_is_one_error_not_a_cascade() {
    let out = one(
        "⊐ Copy for Err { }\n▢ P { a: u64 }\n⊐ Copy for P { }\nƒ g<T: Copy>(x: T) ! ∅ { }\nƒ f() ! ∅ { g(P { a: 1u64 }); }",
    );
    let all: Vec<String> = out
        .report
        .diagnostics
        .iter()
        .map(|d| format!("{} {}", d.code.as_str(), d.message))
        .collect();
    assert_eq!(all.len(), 1, "{all:?}");
}

#[test]
fn a_prelude_function_written_with_the_core_prefix_is_told_to_drop_it() {
    says(
        "ƒ f() → u32 ! ∅ { core::band(3u32, 1u32) }",
        "E0201",
        &["gọi không tiền tố: `band(…)`"],
    );
    for name in ["Option", "Vec", "Arena", "Drop", "Cap"] {
        let out = one(&format!("ƒ f() ! ∅ {{ core::{name}(1u32); }}"));
        assert!(
            out.report
                .diagnostics
                .iter()
                .all(|d| !d.message.contains("không tiền tố")),
            "{name}: {:?}",
            out.report.diagnostics
        );
    }
}

#[test]
fn an_array_asked_for_a_slice_method_is_told_how_to_borrow_it() {
    says(
        "ƒ f() ! ∅ { a ≔ [1u8]; b ≔ a.as_slice(); }",
        "E0309",
        &["viết `&a`"],
    );
    says(
        "ƒ f() ! ∅ { μa ≔ [1u8]; b ≔ a.as_mut_slice(); }",
        "E0309",
        &["viết `&!a`"],
    );
    ok("ƒ f() ! ∅ { a ≔ [1u8]; x: &[u8] ≔ &a; μb ≔ [1u8]; y: &![u8] ≔ &!b; }");
    says(
        "ƒ f(a: &[u8; 4]) ! ∅ { b ≔ a.as_slice(); }",
        "E0309",
        &["viết `&*a`"],
    );
    says(
        "ƒ f(a: &![u8; 4]) ! ∅ { b ≔ a.as_mut_slice(); }",
        "E0309",
        &["viết `&!*a`"],
    );
    ok("ƒ f(a: &[u8; 4], b: &![u8; 4]) ! ∅ { x: &[u8] ≔ &*a; y: &![u8] ≔ &!*b; }");
    let other = one("ƒ f(a: u64) ! ∅ { b ≔ a.as_slice(); }");
    assert!(
        other
            .report
            .diagnostics
            .iter()
            .all(|d| !d.message.contains("viết `&a`")),
        "{:?}",
        other.report.diagnostics
    );
}

/// Trước đây lỗi này chỉ vào dòng 1 cột 1 (đầu tệp) bất kể biến nằm đâu.
#[test]
fn an_uninferred_type_points_at_the_binding_that_needs_the_annotation() {
    let src = "▢ S { a: u8 }\nƒ f() ! ∅ {\n    y ≔ 1u8;\n    x ≔ Option::None;\n}";
    let out = common::one(src);
    assert_eq!(common::codes(&out), ["E0301"], "{:?}", common::show(&out));
    let d = &out.report.diagnostics[0];
    let at = src.find("x ≔").unwrap() as u32;
    assert_eq!(d.span.start, at, "{}", d.message);
    assert!(d.message.contains("kiểu của `x`"), "{}", d.message);
}

/// Vế trái không phải số: MỘT lỗi, không kéo theo "sai kiểu" ở vế phải hay ở chỗ dùng kết quả.
#[test]
fn arithmetic_on_a_non_number_is_reported_once() {
    for (src, hint) in [
        ("ƒ f(a: &u8) → u8 ! ∅ { a + 1u8 }", "`*x`"),
        ("ƒ f(a: &u8, b: u8) → u8 ! ∅ { a + b }", "`*x`"),
        ("ƒ f(a: &u8) → u8 ! ∅ { a +? 1u8; 0u8 }", "`*x`"),
        ("ƒ f(a: bool) → u8 ! ∅ { a * 2u8 }", "cần kiểu số"),
        ("ƒ f(a: &u8) → bool ! ∅ { a < 1u8 }", "`*a < *b`"),
        ("ƒ f(a: &u8) → bool ! ∅ { a == 1u8 }", "`*a == *b`"),
        ("ƒ f(a: &u8) → u8 ! ∅ { -a }", "cần kiểu số"),
    ] {
        let out = common::one(src);
        let shown = common::show(&out);
        assert_eq!(common::codes(&out), ["E0301"], "{src}: {shown:?}");
        assert!(
            out.report.diagnostics[0].message.contains(hint),
            "{shown:?}"
        );
    }
}

#[test]
fn one_mistake_is_not_reported_again_by_its_consequences() {
    for (src, code) in [
        // một chỗ thiếu `μ`, ghi hai lần
        ("ƒ f() → i32 ! ∅ { n ≔ 0; n ← 5; n ← 6; n }", "E0308"),
        // sai số đối số làm kiểu không suy ra được
        (
            "ƒ id<T>(x: T) → T ! ∅ { x }\nƒ f() ! ∅ { y ≔ id(1u8, 2u8); }",
            "E0301",
        ),
        // pattern sai số trường làm người nhận không có kiểu
        (
            "⊔ E { A(u8) }\nƒ f(e: E) ! ∅ { ⌥ e { E::A(x, y) ↦ { x.len(); } } }",
            "E0304",
        ),
    ] {
        let out = common::one(src);
        assert_eq!(
            common::codes(&out),
            [code],
            "{src}: {:?}",
            common::show(&out)
        );
    }
    // lỗi ở hàm này không được che lỗi "không suy ra được" của hàm khác
    let out = common::one("ƒ f() ! ∅ { 1u8 + true; }\nƒ g() ! ∅ { x ≔ Option::None; }");
    assert_eq!(common::codes(&out).len(), 2, "{:?}", common::show(&out));
}

#[test]
fn hints_name_only_what_is_really_there() {
    // gốc `h` là `&`, chỉ trường của nó là `&!`: không được nói `h` đã là `&!`
    let out = one("▢ H<'a> { r: &!'a [u8] }\nƒ k(b: &![u8]) ! ∅ { }\nƒ f(h: &H) ! ∅ { k(&!h.r); }");
    assert!(
        !out.report
            .diagnostics
            .iter()
            .any(|d| d.message.contains("`h` đã là")),
        "{:?}",
        show(&out)
    );
    let out = one("▢ S { x: u8 }\nƒ g(s: &!S) ! ∅ { }\n⊐ S { ƒ m(&!self) ! ∅ { g(&!self); } }");
    says_nothing_of(&out, "μself");
    // `Vec` của người dùng không duyệt được như `Vec` có sẵn
    let out = one("▢ Vec<T> { a: T }\nƒ g(v: Vec<u8>) ! ∅ { ⟳ x in v { } }");
    says_nothing_of(&out, "duyệt `Vec`");
    says(
        "ƒ g(v: &Vec<u8>) ! ∅ { ⟳ x in v { } }",
        "E0301",
        &["duyệt `Vec`"],
    );
}

fn says_nothing_of(out: &gt_types::TypesOutput, part: &str) {
    assert!(
        !out.report
            .diagnostics
            .iter()
            .any(|d| d.message.contains(part)),
        "thừa `{part}`: {:?}",
        show(out)
    );
}

#[test]
fn a_method_hidden_by_an_impl_bound_names_the_bound() {
    let src = "⊏ Show { ƒ show(&self) → u64 ! ∅; }\n▢ P<T> { v: T }\n⊐ <T: Show> P<T> { ƒ get(&self) → u64 ! ∅ { self.v.show() } }\nƒ f() → u64 ! ∅ { p ≔ P { v: 1u64 }; p.get() }\n";
    says(
        src,
        "E0309",
        &["`u64` không thoả ràng buộc `main::Show`", "`get`"],
    );
}
