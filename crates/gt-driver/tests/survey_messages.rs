//! Thông báo khó hiểu gặp khi khảo sát trait, generic và hàm làm giá trị trên chương trình nhiều tệp (2026-12-28).
use gt_driver::{Options, check};
use gt_resolve::SourceInput;

/// (mã, thông báo) của các lỗi.
fn errors(src: &str) -> Vec<(String, String)> {
    let inputs = [SourceInput {
        name: "main.gt".to_string(),
        text: src.to_string(),
    }];
    let opts = Options {
        edition: 2,
        ..Options::default()
    };
    let res = check(&inputs, &opts).expect("check");
    res.report
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str().starts_with('E'))
        .map(|d| (d.code.as_str().to_string(), d.message.clone()))
        .collect()
}

fn only(src: &str) -> (String, String) {
    let mut found = errors(src);
    assert_eq!(found.len(), 1, "{found:?}");
    found.remove(0)
}

#[test]
fn an_unsatisfied_prelude_bound_is_named_without_the_internal_module() {
    let (code, msg) =
        only("ƒ big<T: Ord + Copy>(a: T) → T ! ∅ { a }\nƒ main() → u64 ! ∅ { big(3u64) }\n");
    assert_eq!(code, "E0309");
    assert!(msg.contains("`Ord`"), "{msg}");
    assert!(!msg.contains("$prelude"), "{msg}");
}

#[test]
fn an_uninferable_type_parameter_is_not_told_to_write_type_arguments() {
    let (code, msg) = only(
        "⊏ B { ƒ hi() → u64 ! ∅; }\n▢ P { }\n⊐ B for P { ƒ hi() → u64 ! ∅ { 100u64 } }\nƒ cap<T: B>(x: u64) → u64 ! ∅ { x }\nƒ main() → u64 ! ∅ { cap(250u64) }\n",
    );
    assert_eq!(code, "E0301");
    assert!(msg.contains("không có `::<T>`"), "{msg}");
    assert!(!msg.contains("đối số kiểu tường minh"), "{msg}");
}

#[test]
fn calling_a_function_typed_field_says_how_to_call_it() {
    let program = |call: &str| {
        format!(
            "▢ C {{ lt: ƒ(u64, u64) → bool ! ∅ }}\nƒ asc(a: u64, b: u64) → bool ! ∅ {{ a < b }}\nƒ main() → bool ! ∅ {{ c ≔ C {{ lt: asc }}; {call} }}\n"
        )
    };
    // ngoặc quanh `c.lt` không tạo nút: vẫn là lời gọi phương thức
    for call in ["c.lt(1u64, 2u64)", "(c.lt)(1u64, 2u64)"] {
        let (code, msg) = only(&program(call));
        assert_eq!(code, "E0309");
        assert!(msg.contains("g ≔ x.lt"), "{msg}");
    }
    // cách được gợi ý phải qua
    assert!(errors(&program("g ≔ c.lt; g(1u64, 2u64)")).is_empty());
    // trường không phải hàm: không gợi ý
    let (_, msg) = only("▢ C { n: u64 }\nƒ main() → u64 ! ∅ { c ≔ C { n: 1u64 }; c.n() }\n");
    assert!(!msg.contains("g ≔"), "{msg}");
}

#[test]
fn a_method_call_in_a_loop_variant_says_to_use_a_variable() {
    let program = |name: &str| {
        format!(
            "▢ S {{ n: u64 }}\n⊐ S {{ ƒ {name}(&self) → u64 ! ∅ {{ self.n }} ƒ pop(&!self) ! ∅ {{ self.n ← self.n -^ 1u64; }} }}\nƒ main() → u64 ! ∅ {{ μs ≔ S {{ n: 3u64 }}; ⟳ s.{name}() > 0u64 ↓ s.{name}() {{ s.pop(); }} 0u64 }}\n"
        )
    };
    for name in ["left", "len"] {
        let (code, msg) = only(&program(name));
        assert_eq!(code, "E0702");
        assert!(msg.contains("đếm bằng một biến riêng"), "{msg}");
        assert!(
            msg.contains("không gọi được phương thức") || msg.contains("tự viết"),
            "{msg}"
        );
    }
}

#[test]
fn a_trait_signature_mismatch_shows_both_signatures_with_the_receiver() {
    let program = |member: &str| {
        format!(
            "⊏ T {{ ƒ get(&self, o: &Self) → u64 ! ∅; }}\n▢ S {{ n: u64 }}\n⊐ T for S {{ {member} }}\nƒ main() ! ∅ {{ }}\n"
        )
    };
    for (member, got) in [
        (
            "ƒ get(&!self, o: &Self) → u64 ! ∅ { 1u64 }",
            "nhận được `ƒ get(&!self, &S) → u64`",
        ),
        (
            "ƒ get(&self, o: &Self) → u32 ! ∅ { 1u32 }",
            "nhận được `ƒ get(&self, &S) → u32`",
        ),
    ] {
        let (code, msg) = only(&program(member));
        assert_eq!(code, "E0311");
        assert!(
            msg.contains("trait khai `ƒ get(&self, &Self) → u64`"),
            "{msg}"
        );
        assert!(msg.contains(got), "{msg}");
    }
}

#[test]
fn comparing_type_parameters_for_equality_says_what_works() {
    let program = |body: &str| {
        format!(
            "ƒ same<X: Copy + Eq + Ord>(a: X, b: X) → bool ! ∅ {{ {body} }}\nƒ main() ! ∅ {{ }}\n"
        )
    };
    let (code, msg) = only(&program("a == b"));
    assert_eq!(code, "E0301");
    assert!(msg.contains("a ≤ b ∧ b ≤ a"), "{msg}");
    assert!(errors(&program("a ≤ b ∧ b ≤ a")).is_empty());
}

#[test]
fn a_bound_difference_in_an_impl_method_is_named_when_the_signatures_print_alike() {
    let (code, msg) = only(
        "⊏ B { }\n⊏ T { ƒ get<X>(&self, x: &X) ! ∅; }\n▢ S { }\n⊐ T for S { ƒ get<X: B>(&self, x: &X) ! ∅ { } }\nƒ main() ! ∅ { }\n",
    );
    assert_eq!(code, "E0311");
    assert!(
        msg.contains("khác nhau ở tham số kiểu hoặc ràng buộc"),
        "{msg}"
    );
}

#[test]
fn rust_type_syntax_gets_the_grit_spelling() {
    for (src, want) in [
        ("ƒ a<X>(x: X) → X ! ∅ where X: Copy { x }", "`<T: A>`"),
        ("ƒ a(x: &dyn T) ! ∅ { }", "không có `dyn`"),
        ("ƒ a(x: &impl T) ! ∅ { }", "không có `impl Trait`"),
        ("ƒ a(f: fn(u64) → u64) ! ∅ { }", "`ƒ(A) → B ! ∅`"),
        ("⊏ T { type U; }", "kiểu kết hợp"),
    ] {
        let found = errors(&format!("{src}\nƒ main() ! ∅ {{ }}\n"));
        let (code, msg) = &found[0];
        assert_eq!(code, "E0101");
        assert!(msg.contains(want), "{src}: {msg}");
    }
}

#[test]
fn two_types_with_the_same_name_are_told_apart_in_a_mismatch() {
    let (code, msg) = only(
        "▦ a { ◈ ▢ S { } ◈ ƒ f(s: S) ! ∅ { } }\n▦ b { ◈ ▢ S { } }\nƒ main() ! ∅ { a::f(b::S { }); }\n",
    );
    assert_eq!(code, "E0301");
    assert!(msg.contains("cần `main::a::S`, gặp `main::b::S`"), "{msg}");
}
