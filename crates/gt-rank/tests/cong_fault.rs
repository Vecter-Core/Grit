//! Đối chứng nghiên cứu: lỗi cố ý `Options::break_cong` (bộ đo `rankbench GT_BREAK_CONG=1` dùng) phải vẫn làm bộ kiểm nhận sai,
//! nếu không bộ đo mất răng.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_invcheck::{Options, check_body, cong};
use gt_oblig::ir::Term;

#[test]
fn deliberate_congruence_fault_is_still_injectable() {
    let src = "ƒ f() → i32 ! ∅ { μx ≔ 2; μi ≔ 0u8; ⟳ i < 1u8 { i ← i + 1u8; } x }";
    let (_, mir) = common::mir(src);
    let b = mir.body("main::f").unwrap();
    let cands = vec![vec![cong(Term::Var(1), 3, 0)]; b.blocks.len()];
    let kept = |break_cong| {
        let opts = Options {
            int_cuts: true,
            break_cong,
            ..Options::default()
        };
        check_body(b, &cands, &opts).kept
    };
    assert_eq!(kept(false), 0);
    assert_eq!(kept(true), 1, "bản cố ý hỏng phải nhận ứng viên sai");
}
