#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_invcheck::{check_body_term, retreating_edges};
use gt_mir::Body;

fn body() -> Body {
    common::mir("ƒ f() → i32 ! ∅ { 1 }")
        .1
        .body("main::f")
        .unwrap()
        .clone()
}
fn refuses(b: &Body) {
    let (out, term) = check_body_term(b, &[], &Default::default(), &Default::default());
    assert!(out.gave_up.is_some());
    assert!(term.heads.iter().all(|h| h.rank.is_none()));
}
#[test]
fn empty_body() {
    let mut b = body();
    b.blocks.clear();
    assert!(retreating_edges(&b).is_empty());
    refuses(&b);
}
#[test]
fn invalid_target() {
    let mut b = body();
    b.blocks[0].terminator.as_mut().unwrap().kind =
        gt_mir::TerminatorKind::Goto(gt_mir::BasicBlock(u32::MAX));
    refuses(&b);
}
#[test]
fn missing_terminator() {
    let mut b = body();
    b.blocks[0].terminator = None;
    refuses(&b);
}
#[test]
fn no_rank_evidence() {
    let (out, term) = check_body_term(&body(), &[], &Default::default(), &Default::default());
    assert!(out.gave_up.is_none());
    assert!(!term.all_proven());
}
#[test]
fn boolean_growth() {
    let src = format!(
        "ƒ f(x: i32) → bool ! ∅ {{ μb ≔ x < 0; {} b }}",
        "b ← b == b; ".repeat(7)
    );
    let (_, m) = common::mir(&src);
    assert!(m.report.diagnostics.is_empty());
    refuses(m.body("main::f").unwrap());
}
