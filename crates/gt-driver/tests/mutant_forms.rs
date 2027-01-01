//! Test giết đột biến còn sống của phần chọn phương thức, vét cạn và hạ mẫu xuống MIR (đợt 2026-12-31).
use gt_driver::{CheckResult, Options, check};
use gt_resolve::SourceInput;

fn checked(src: &str, edition: u32) -> CheckResult {
    let opts = Options {
        edition,
        ..Options::default()
    };
    check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &opts,
    )
    .expect("đầu vào hợp lệ")
}

fn errors(src: &str, edition: u32) -> Vec<String> {
    let mut v: Vec<String> = checked(src, edition)
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .filter(|c| c.starts_with('E'))
        .collect();
    v.sort();
    v.dedup();
    v
}

/// giá trị `main` trả về trên thông dịch MIR
fn value(src: &str) -> String {
    assert!(errors(src, 2).is_empty(), "{:?}\n{src}", errors(src, 2));
    let mut res = checked(src, 2);
    let r = gt_driver::runner::run_main(res.take_gated().expect("cổng mở"));
    format!("{:?} {}", r.end, r.value.unwrap_or_default())
}

const TWO_TRAITS: &str = r#"▢ S { x: u64 }
⊏ A { ƒ f(&self) → u64 ! ∅; }
⊏ B { ƒ f(&self) → u64 ! ∅ { 2u64 } }
⊐ A for S { ƒ f(&self) → u64 ! ∅ { 1u64 } }
⊐ B for S { }
ƒ main() → u64 ! ∅ { s ≔ S { x: 0u64 }; s.f() }
"#;

const BOTH_DEFAULT: &str = r#"▢ S { x: u64 }
⊏ A { ƒ f(&self) → u64 ! ∅ { 7u64 } }
⊏ B { ƒ f(&self) → u64 ! ∅ { 2u64 } }
⊐ A for S { ƒ f(&self) → u64 ! ∅ { 1u64 } }
⊐ B for S { }
ƒ main() → u64 ! ∅ { s ≔ S { x: 0u64 }; s.f() }
"#;

const OTHER_TYPE: &str = r#"▢ S { x: u64 }
▢ T { x: u64 }
⊏ B { ƒ f(&self) → u64 ! ∅ { 2u64 } }
⊐ T { ƒ f(&self) → u64 ! ∅ { 1u64 } }
⊐ B for S { }
ƒ main() → u64 ! ∅ { s ≔ S { x: 0u64 }; t ≔ T { x: 0u64 }; s.f() + t.f() }
"#;

const BARE_SLICE: &str = r#"⊏ Sum { ƒ first(&self) → u8 ! ∅; }
⊐ Sum for [u8] { ƒ first(&self) → u8 ! ∅ { ⎇ self.len() > 0usize { self[0usize] } ⇝ { 0u8 } } }
ƒ g(s: &[u8]) → u8 ! ∅ { (*s).first() }
ƒ main() → u64 ! ∅ { a ≔ [5u8]; g(&a[..]) as u64 }
"#;

const PATTERN_SHORTHAND: &str = r#"▢ P { a: u64, b: u64 }
ƒ f(p: P) → u64 ! ∅ { ⌥ p { P { a, b: 0u64 } | P { b: a, a: 0u64 } ↦ a, P { a, b } ⎇ a < b ↦ b - a, _ ↦ 9u64 } }
ƒ g(p: P) → u64 ! ∅ { ⌥ p { P { a, b: 0u64 } | P { a, b: 1u64 } ↦ a, _ ↦ 2u64 } }
ƒ main() → u64 ! ∅ { g(P { a: 4u64, b: 1u64 }) * 1000u64 + f(P { a: 7u64, b: 0u64 }) * 100u64 + f(P { a: 0u64, b: 5u64 }) * 10u64 + f(P { a: 2u64, b: 5u64 }) }
"#;

const MATCH_AFTER_TYPE_ERROR: &str = r#"ƒ f(b: bool) → u64 ! ∅ {
  x ≔ true + 1u64;
  ⌥ b { true ↦ 1u64 }
}
ƒ main() ! ∅ { }
"#;

const OLD_ELEMENT_DROPPED: &str = r#"▢ D { n: u64 }
⊐ Drop for D { ƒ drop(&!self) ! ∅ { x ≔ self.n - 1u64; } }
ƒ i() → usize ! ∅ { 0usize }
ƒ main() → u64 ! ∅ {
  μa ≔ [D { n: 0u64 }];
  a[i()] ← D { n: 5u64 };
  a[0usize].n
}
"#;

// Phương thức tự viết của trait A không được che thân mặc định của trait B: gọi vẫn mơ hồ.
#[test]
fn a_written_method_does_not_hide_a_default_from_another_trait() {
    assert_eq!(errors(TWO_TRAITS, 2), ["E0309"]);
    assert_eq!(errors(BOTH_DEFAULT, 2), ["E0309"]);
}

#[test]
fn a_method_of_another_type_does_not_hide_a_trait_default() {
    assert!(
        value(OTHER_TYPE).starts_with("Normal Int(3,"),
        "{}",
        value(OTHER_TYPE)
    );
}

#[test]
fn a_method_on_a_dereferenced_slice_is_found() {
    assert!(
        value(BARE_SLICE).starts_with("Normal Int(5,"),
        "{}",
        value(BARE_SLICE)
    );
}

#[test]
fn shorthand_fields_bind_in_guards_and_or_patterns() {
    let v = value(PATTERN_SHORTHAND);
    assert!(v.starts_with("Normal Int(4753,"), "{v}");
}

#[test]
fn a_type_error_elsewhere_keeps_the_exhaustiveness_error() {
    assert_eq!(errors(MATCH_AFTER_TYPE_ERROR, 2), ["E0301", "E0305"]);
}

// Ghi vào phần tử `a[i()]` phải drop giá trị cũ: `drop` của `n: 0` tràn số nên chương trình abort.
#[test]
fn assigning_through_a_computed_index_drops_the_old_element() {
    let v = value(OLD_ELEMENT_DROPPED);
    assert!(v.starts_with("Aborted"), "{v}");
}

#[test]
fn a_long_chain_of_array_constants_evaluates() {
    let mut src = String::from("□ C0: [u64; 300] ≔ [1u64; 300];\n");
    src.push_str("□ K: [u64; 300] ≔ [0u64; 300];\n");
    for i in 1..300 {
        src.push_str(&format!(
            "□ C{i}: [u64; 300] ≔ [C{}[0usize] + 1u64 + K[0usize]; 300];\n",
            i - 1
        ));
    }
    src.push_str("ƒ main() → u64 ! ∅ { C299[0usize] }\n");
    let v = value(&src);
    assert!(v.starts_with("Normal Int(300,"), "{v}");
}

const DROP_NAMED_TWICE: &str = r#"▢ S { x: u64 }
⊏ B { ƒ drop(&!self) ! ∅ { } }
⊐ Drop for S { ƒ drop(&!self) ! ∅ { } }
⊐ B for S { }
ƒ main() → u64 ! ∅ { μs ≔ S { x: 1u64 }; s.drop(); s.x }
"#;

const UNKNOWN_SCRUTINEE: &str = r#"ƒ main() ! ∅ { ⌥ 1u64.nope() { true ↦ () } }
"#;

const NESTED_SHORTHAND: &str = r#"▢ P { a: u64 }
▢ W { l: P, r: P }
ƒ f(w: W) → u64 ! ∅ { ⌥ w { W { l: P { a }, r: _ } | W { r: P { a }, l: _ } ⎇ a > 5u64 ↦ a, _ ↦ 0u64 } }
ƒ main() → u64 ! ∅ { f(W { l: P { a: 1u64 }, r: P { a: 9u64 } }) }
"#;

// `drop` của `Drop` và thân mặc định cùng tên của trait khác: gọi phải mơ hồ.
#[test]
fn a_builtin_trait_impl_does_not_hide_a_default_of_the_same_name() {
    assert_eq!(errors(DROP_NAMED_TWICE, 2), ["E0309"]);
}

#[test]
fn an_unknown_scrutinee_reports_no_cascading_exhaustiveness_error() {
    assert_eq!(errors(UNKNOWN_SCRUTINEE, 2), ["E0309"]);
}

// Guard sai ở alternative thứ nhất thì phải thử alternative thứ hai, kể cả khi tên được bind bằng trường viết tắt.
#[test]
fn a_guard_is_retried_for_each_alternative_that_binds_by_shorthand() {
    let v = value(NESTED_SHORTHAND);
    assert!(v.starts_with("Normal Int(9,"), "{v}");
}

const ARM_ON_NEVER: &str = r#"ƒ die() → ! ! ∅ { die() }
ƒ f() → u64 ! ∅ { ⌥ die() { _ ↦ "s" } }
ƒ main() ! ∅ { }
"#;

// `⌥` trên `!` CÓ nhánh vẫn phải kiểm kiểu của nhánh.
#[test]
fn an_arm_of_a_match_on_never_is_still_type_checked() {
    assert_eq!(errors(ARM_ON_NEVER, 2), ["E0301"]);
}
