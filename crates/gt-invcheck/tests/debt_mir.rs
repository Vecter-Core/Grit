//! Nợ kiểm chứng phép dịch MIR → ràng buộc: các dạng MIR mà nguồn Grit không sinh ra được dựng tay.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_invcheck::stable_params;
use gt_mir::{Body, Local, Statement, StatementKind};

fn body(src: &str) -> Body {
    let (_, m) = common::mir(src);
    assert!(m.report.diagnostics.is_empty(), "{src}");
    m.body("main::f").unwrap().clone()
}

/// Chèn câu lệnh vào đầu khối vào.
fn prepend(b: &mut Body, kind: StatementKind) {
    let source = b.blocks[0].statements[0].source;
    b.blocks[0].statements.insert(0, Statement { kind, source });
}

fn place(l: u32) -> gt_mir::Place {
    gt_mir::Place {
        local: Local(l),
        projection: Vec::new(),
    }
}

#[test]
fn wiped_or_dead_parameters_are_not_stable() {
    let base = body("ƒ f(n: u8) → u8 ! ∅ { μm ≔ 0u8; m ← m + 1u8; m }");
    assert_eq!(stable_params(&base), vec![1]);
    for kind in [
        StatementKind::Wipe(place(1)),
        StatementKind::StorageLive(Local(1)),
        StatementKind::StorageDead(Local(1)),
    ] {
        let mut b = base.clone();
        prepend(&mut b, kind.clone());
        assert_eq!(stable_params(&b), Vec::<usize>::new(), "{kind:?}");
    }
}
