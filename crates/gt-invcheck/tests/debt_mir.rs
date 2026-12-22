//! Nợ kiểm chứng phép dịch MIR → ràng buộc: các dạng MIR mà nguồn Grit không sinh ra được dựng tay.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_invcheck::{Options, check_body, stable_params};
use gt_mir::{Body, Local, Place, PlaceElem, Statement, StatementKind, TerminatorKind};
use gt_types::{IntTy, Ty};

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

/// Chèn câu lệnh vào cuối khối `bb`.
fn append(b: &mut Body, bb: usize, kind: StatementKind) {
    let source = b.blocks[0].statements[0].source;
    b.blocks[bb].statements.push(Statement { kind, source });
}

/// `l.0` với phần tử kiểu `ty`: MIR hợp lệ không bao giờ chiếu vào local nguyên/logic.
fn field(l: u32, ty: Ty) -> Place {
    Place {
        local: Local(l),
        projection: vec![PlaceElem::Field(0, ty)],
    }
}

/// Mọi `Assert` của thân: (loại, đã chứng minh?) theo thứ tự khối.
fn verdicts(b: &Body) -> Vec<(&'static str, bool)> {
    let out = check_body(b, &[], &Options::default());
    assert!(out.gave_up.is_none());
    let mut v = out.asserts;
    v.sort_unstable_by_key(|a| a.0);
    v.into_iter().map(|a| (a.1, a.2)).collect()
}

fn all_proven(b: &Body) -> bool {
    let v = verdicts(b);
    assert!(!v.is_empty(), "có Assert");
    v.iter().all(|a| a.1)
}

/// `x` (`_1`) là 1 nên `x + 1i8` không tràn.
const INT: &str = "ƒ g() → i8 ! ∅ { 3i8 } ƒ f() → i8 ! ∅ { μx ≔ 1i8; y ≔ g(); x + 1i8 }";
/// `b` (`_1`) đúng nên nhánh chia cho 0 không tới được.
const BOOL: &str =
    "ƒ g() → i8 ! ∅ { 3i8 } ƒ f() → i32 ! ∅ { μb ≔ true; y ≔ g(); ⎇ b { 0 } ⇝ { 1 / 0 } }";

fn set_call_dest(b: &mut Body, p: Place) {
    let dest = b
        .blocks
        .iter_mut()
        .find_map(|bb| match &mut bb.terminator.as_mut()?.kind {
            TerminatorKind::Call { dest, .. } => Some(dest),
            _ => None,
        })
        .expect("có Call");
    *dest = p;
}

#[test]
fn projected_call_destination_forgets_int_and_bool_locals() {
    for (src, ty) in [(INT, Ty::Int(IntTy::I8)), (BOOL, Ty::Bool)] {
        let mut b = body(src);
        assert!(all_proven(&b), "{src}");
        set_call_dest(&mut b, field(1, ty));
        assert!(!all_proven(&b), "Call ghi vào `_1.0` phải quên `_1`: {src}");
    }
}

#[test]
fn projected_wipe_forgets_int_and_bool_locals() {
    for (src, ty) in [(INT, Ty::Int(IntTy::I8)), (BOOL, Ty::Bool)] {
        let mut b = body(src);
        append(&mut b, 0, StatementKind::Wipe(field(1, ty)));
        assert!(!all_proven(&b), "Wipe `_1.0` phải quên `_1`: {src}");
    }
}

fn place(l: u32) -> Place {
    Place {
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
