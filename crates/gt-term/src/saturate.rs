//! ADR-M8-37 (FB-SATSTEP-1): `t = a +^ b` (không dấu) viết thành đúng định nghĩa của nó, chỉ cho nghĩa vụ dừng:
//! `⎇ a ≤ MAX − b { t ← a + b } ⇝ { t ← MAX }`. Nhờ vậy M7 thấy `t > a` khi `b ≥ 1` và `a < MAX`. Thân mới tương đương thân gốc,
//! không thêm giả định nào.

use gt_mir::{
    AssertKind, BasicBlock, BinOp, BlockData, Body, Const, Local, LocalDecl, LocalKind, Operand,
    Place, PlaceElem, Rvalue, Statement, StatementKind, Terminator, TerminatorKind,
};
use gt_resolve::LocalId;
use gt_types::{IntTy, Ty};

/// Kiểu và giá trị lớn nhất, chỉ cho kiểu không dấu.
fn unsigned_max(t: &Ty) -> Option<(IntTy, u128)> {
    let Ty::Int(i) = t else {
        return None;
    };
    let max = u128::MAX >> (128 - i.bits());
    (!i.signed()).then_some((*i, max))
}

/// Thân cho riêng M8; `None` khi không có phép cộng bão hoà không dấu nào.
pub(crate) fn expand_saturating_add(b: &Body) -> Option<Body> {
    let mut body = b.clone();
    let mut changed = false;
    let mut x = 0;
    while x < body.blocks.len() {
        let found = body.blocks[x]
            .statements
            .iter()
            .enumerate()
            .find_map(|(i, st)| {
                let StatementKind::Assign(dst, Rvalue::BinaryOp(BinOp::AddSat, l, r)) = &st.kind
                else {
                    return None;
                };
                if !dst.projection.is_empty() {
                    return None;
                }
                let decl = &body.locals[dst.local.index()];
                let (ty, max) = unsigned_max(&decl.ty)?;
                Some((i, dst.clone(), l.clone(), r.clone(), ty, max, st.source))
            });
        let Some((i, dst, l, r, ty, max, source)) = found else {
            x += 1;
            continue;
        };
        let span = body.locals[dst.local.index()].span;
        let number = body.locals[dst.local.index()].ty.clone();
        let mut temp = |ty: Ty| {
            let local = Local(body.locals.len() as u32);
            body.locals.push(LocalDecl {
                ty,
                regions: Vec::new(),
                kind: LocalKind::Temp,
                mutable: false,
                span,
            });
            Place {
                local,
                projection: Vec::new(),
            }
        };
        let room = temp(number.clone());
        let fits = temp(Ty::Bool);
        let pair = temp(Ty::Tuple(vec![number.clone(), Ty::Bool]));
        let top = Operand::Const(Const::Int { bits: max, ty });
        let stmt = |kind| Statement { kind, source };
        let goto = |to| {
            Some(Terminator {
                kind: TerminatorKind::Goto(to),
                source,
            })
        };
        let saturated = BasicBlock(body.blocks.len() as u32);
        let adds = BasicBlock(saturated.0 + 1);
        let checked = BasicBlock(saturated.0 + 2);
        let rest = BasicBlock(saturated.0 + 3);
        // M7 chỉ cấp biến miền cho tham số và biến người dùng: coi đích là một biến có tên trong bản thân này
        if body.locals[dst.local.index()].kind == LocalKind::Temp {
            body.locals[dst.local.index()].kind = LocalKind::User {
                name: format!("tong{}", dst.local.0),
                id: LocalId {
                    owner: b.node,
                    index: u32::MAX - dst.local.0,
                },
            };
        }
        let tail = body.blocks[x].statements.split_off(i + 1);
        body.blocks[x].statements.truncate(i);
        body.blocks[x].statements.push(stmt(StatementKind::Assign(
            room.clone(),
            Rvalue::BinaryOp(BinOp::Sub, top.clone(), r.clone()),
        )));
        body.blocks[x].statements.push(stmt(StatementKind::Assign(
            fits.clone(),
            Rvalue::BinaryOp(BinOp::Le, l.clone(), Operand::Copy(room)),
        )));
        let after = body.blocks[x].terminator.take();
        body.blocks[x].terminator = Some(Terminator {
            kind: TerminatorKind::SwitchInt {
                discr: Operand::Copy(fits),
                targets: vec![(0, saturated)],
                otherwise: adds,
            },
            source,
        });
        let field = |index, ty| pair.clone().project(PlaceElem::Field(index, ty));
        // nhánh bão hoà
        body.blocks.push(BlockData {
            statements: vec![stmt(StatementKind::Assign(dst.clone(), Rvalue::Use(top)))],
            terminator: goto(rest),
        });
        // nhánh cộng: đúng hình mà bước hạ MIR sinh cho `a + b` (kiểm tràn rồi chép), để M7 biết tổng không quấn
        body.blocks.push(BlockData {
            statements: vec![stmt(StatementKind::Assign(
                pair.clone(),
                Rvalue::CheckedBinaryOp(BinOp::Add, l.clone(), r.clone()),
            ))],
            terminator: Some(Terminator {
                kind: TerminatorKind::Assert {
                    cond: Operand::Copy(field(1, Ty::Bool)),
                    expected: false,
                    kind: AssertKind::Overflow(BinOp::Add, l, r),
                    target: checked,
                },
                source,
            }),
        });
        body.blocks.push(BlockData {
            statements: vec![stmt(StatementKind::Assign(
                dst.clone(),
                Rvalue::Use(Operand::Copy(field(0, number.clone()))),
            ))],
            terminator: goto(rest),
        });
        body.blocks.push(BlockData {
            statements: tail,
            terminator: after,
        });
        changed = true;
        x += 1;
    }
    changed.then_some(body)
}
