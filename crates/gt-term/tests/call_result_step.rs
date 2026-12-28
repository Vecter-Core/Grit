//! FB-CALLTEMP-1 / ADR-M8-21: kết quả lời gọi dùng NGAY trong biểu thức (`i ← adv(i) + 1`) nằm ở biến TẠM, mà miền quan hệ chỉ theo dõi
//! biến có tên, nên `⊲ result >= at` mất trước phép cộng. Viết `e ≔ adv(i); i ← e + 1` thì được nhận. Nay hai cách như nhau.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

fn codes(src: &str) -> Vec<String> {
    let (t, m) = common::mir(src);
    assert!(
        m.report.diagnostics.is_empty(),
        "{:?}\n{src}",
        common::mir_codes(&m)
    );
    let info = build_prog_info(&t, &m);
    check_termination(&t, &m, &info, &mut ZoneProver::new(24))
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect()
}

const GE: &str = "ƒ adv(at: usize) → usize ! ∅ ⊲ result >= at { at }\n";
const GT: &str = "ƒ adv(at: usize) → usize ! ∅ ⊲ result > at { at + 1usize }\n";

fn looped(head: &str, step: &str) -> String {
    format!("{head}ƒ f(n: usize) ! ∅ {{ μi ≔ 0usize; ⟳ i < n ↓ n - i {{ {step} }} }}")
}

#[test]
fn a_call_result_used_in_an_expression_keeps_its_postcondition() {
    for src in [
        looped(GE, "i ← adv(i) + 1usize;"),
        looped(GE, "e ≔ adv(i) + 1usize; i ← e;"),
        looped(GE, "j ≔ i; i ← adv(j) + 1usize;"),
        looped(GE, "i ← adv(i); i ← i + 1usize;"),
        looped(GT, "i ← adv(i);"),
        // vòng tự suy (không `↓`)
        format!("{GE}ƒ f(n: usize) ! ∅ {{ μi ≔ 0usize; ⟳ i < n {{ i ← adv(i) + 1usize; }} }}"),
    ] {
        assert_eq!(codes(&src), Vec::<String>::new(), "{src}");
    }
}

#[test]
fn a_recursive_call_may_use_a_call_result_in_an_expression() {
    let src = format!(
        "{GE}ƒ g(i: usize, n: usize) ! ∅ ↓ n - i {{ ⎇ i < n {{ e ≔ adv(i); ⎇ e < n {{ g(adv(i) + 1usize, n); }} }} }}"
    );
    let ok = format!(
        "{GE}ƒ g(i: usize, n: usize) ! ∅ ↓ n - i {{ ⎇ i < n {{ e ≔ adv(i) + 1usize; ⎇ e <= n {{ g(e, n); }} }} }}"
    );
    assert_eq!(codes(&ok), Vec::<String>::new(), "{ok}");
    // đích có thể vượt `n` ⇒ biến thể âm ⇒ vẫn bác
    assert!(!codes(&src).is_empty(), "{src}");
}

#[test]
fn a_call_result_that_need_not_advance_is_still_rejected() {
    const ANY: &str = "ƒ adv(at: usize) → usize ! ∅ { at }\n";
    for src in [
        looped(ANY, "i ← adv(i) + 1usize;"),
        looped(GE, "i ← adv(i);"),
        looped(GE, "i ← adv(0usize) + 1usize;"),
        // hậu điều kiện nói về `i` CŨ; sau khi `i` lùi thì không còn giúp được
        looped(GE, "e ≔ adv(i); i ← 0usize; i ← e;"),
        looped(GE, "μk ≔ i; k ← 0usize; i ← adv(k) + 1usize;"),
        looped(
            "ƒ back(at: usize) → usize ! ∅ ⊲ result <= at { at }\n",
            "i ← back(i) + 0usize;",
        ),
    ] {
        assert!(!codes(&src).is_empty(), "phải bác: {src}");
    }
}
