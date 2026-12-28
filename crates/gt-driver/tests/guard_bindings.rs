//! E0323: nhánh có guard chỉ được bind giá trị `Copy` hoặc tham chiếu chung. Guard sai thì giá trị đã bị chuyển đi, hoặc guard sửa được
//! qua `&!`.
use gt_driver::{Options, check};
use gt_resolve::SourceInput;

fn errors(f: &str) -> Vec<String> {
    let text = format!("▢ S {{ n: u32 }}\n⊔ E {{ A(S), B(u32), C }}\n{f}\nƒ main() ! ∅ {{ }}\n");
    let inputs = [SourceInput {
        name: "main.gt".to_string(),
        text,
    }];
    let opts = Options {
        edition: 2,
        ..Options::default()
    };
    let res = check(&inputs, &opts).expect("check");
    res.report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .filter(|c| c.starts_with('E'))
        .collect()
}

#[test]
fn a_guarded_arm_may_not_bind_a_value_that_is_not_copy() {
    for f in [
        "ƒ f(e: E) → u32 ! ∅ { ⌥ e { E::A(s) ⎇ s.n > 1u32 ↦ s.n, _ ↦ 0u32 } }",
        // `&!` không phải `Copy`: guard sửa được qua nó
        "ƒ f(e: &!E) → u32 ! ∅ { ⌥ e { E::A(s) ⎇ s.n > 1u32 ↦ s.n, _ ↦ 0u32 } }",
    ] {
        assert_eq!(errors(f), ["E0323"], "{f}");
    }
}

#[test]
fn a_guarded_arm_may_bind_copy_values_and_shared_references() {
    for f in [
        "ƒ f(e: E) → u32 ! ∅ { ⌥ e { E::B(n) ⎇ n > 1u32 ↦ n, _ ↦ 0u32 } }",
        "ƒ f(e: &E) → u32 ! ∅ { ⌥ e { E::A(s) ⎇ s.n > 1u32 ↦ s.n, _ ↦ 0u32 } }",
        "ƒ f(e: E) → u32 ! ∅ { ⌥ e { E::A(_) ⎇ 1u32 > 0u32 ↦ 1u32, _ ↦ 0u32 } }",
    ] {
        assert_eq!(errors(f), Vec::<String>::new(), "{f}");
    }
}
