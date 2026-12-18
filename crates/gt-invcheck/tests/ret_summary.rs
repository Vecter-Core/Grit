//! R9 §8 (nghiên cứu, cờ `set_ret_summary`, MẶC ĐỊNH TẮT): bộ kiểm độc lập tự xác nhận tóm tắt khoảng trả về của M7 (mục tiêu ở mọi
//! `Return`) trước khi giả định nó ở lời gọi. `pick` trả 3 hoặc 15 ⇒ `[3, 15]` được xác nhận; mục tiêu bị thu hẹp `[3, 14]` thì không.
//! Ở `main`, check tràn của `v * 268435456u32` chỉ được xác nhận khi có tóm tắt đã xác nhận của `pick`.
//! Một `#[test]` duy nhất vì cờ là biến tĩnh dùng chung trong tiến trình.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_oblig::analysis::DomainQuery;
use gt_oblig::driver::build_prog_info;
use gt_oblig::ir::{Prop, Term};
use std::collections::BTreeMap;

const SRC: &str = "ƒ pick(c: u8) → u32 ! ∅ { ⎇ c < 10u8 { 3u32 } ⇝ { 15u32 } }
ƒ main() → i32 ! ∅ {
  v ≔ pick(7u8);
  r ≔ v * 268435456u32;
  0
}
";

#[test]
fn return_summary_is_certified_before_it_is_assumed() {
    gt_oblig::analysis::set_ret_summary(true);
    let t = common::run(&[("main.gt", SRC)]);
    let m = gt_mir::lower_program(&t);
    let info = build_prog_info(&t, &m);
    gt_oblig::analysis::set_ret_summary(false);
    let body = |k: &str| {
        m.bodies
            .iter()
            .find(|b| b.key.ends_with(k))
            .expect("có thân")
    };
    let cands = |b: &gt_mir::mir::Body| -> Vec<Vec<Prop>> {
        match DomainQuery::new(b, &info) {
            Some(q) => (0..b.blocks.len()).map(|i| q.block_candidates(i)).collect(),
            None => vec![Vec::new(); b.blocks.len()],
        }
    };
    let (pick, main) = (body("::pick"), body("::main"));

    let opts = gt_invcheck::options_for(pick, &info);
    let goal = opts.ret_goal.clone().expect("M7 có tóm tắt cho pick");
    let out = gt_invcheck::check_body(pick, &cands(pick), &opts);
    assert_eq!(
        out.ret_ok,
        Some(true),
        "[3, 15] phải được xác nhận: {goal:?}"
    );

    let (lo, _) = goal.clone();
    let narrow = gt_invcheck::Options {
        ret_goal: Some((lo, Term::Int(gt_oblig::I256::from_i128(14)))),
        ..opts.clone()
    };
    let out = gt_invcheck::check_body(pick, &cands(pick), &narrow);
    assert_eq!(out.ret_ok, Some(false), "[3, 14] sai, không được xác nhận");

    let all_ok = |ret_iv: BTreeMap<gt_ast::NodeId, (Term, Term)>| {
        let o = gt_invcheck::Options {
            ret_iv,
            ..gt_invcheck::options_for(main, &info)
        };
        let out = gt_invcheck::check_body(main, &cands(main), &o);
        assert!(!out.asserts.is_empty(), "main có check tràn");
        out.asserts.iter().all(|a| a.2)
    };
    assert!(
        !all_ok(BTreeMap::new()),
        "không có tóm tắt: check tràn không xác nhận được"
    );
    assert!(
        all_ok(BTreeMap::from([(pick.node, goal)])),
        "có tóm tắt đã xác nhận: check tràn được xác nhận"
    );
}
