//! Giá trị của các `□` số nguyên/`bool`/`char` biết được lúc biên dịch, để tên hằng được hạ thành số viết thẳng và bộ chứng minh thấy nó.
//!
//! Giá trị lấy bằng cách CHẠY chính thân MIR của hằng bằng bộ thông dịch, tức cùng ngữ nghĩa với lúc chạy (`/`, `%` số âm, `as` có kiểm,
//! tràn thì abort). Không có bản tính riêng nào. Không ra giá trị (abort, hết nhiên liệu, thân ngoài tập cho phép) thì hằng giữ nguyên là
//! tham chiếu: KHÔNG đoán.
use crate::MirOutput;
use crate::interp::{Interp, Outcome, V};
use crate::mir::{Body, BodyKind, Const, Operand, Rvalue, StatementKind, TerminatorKind};
use gt_ast::NodeId;
use gt_types::{Ty, TypesOutput};
use std::collections::BTreeMap;

const FUEL: u64 = 100_000;
/// Chuỗi hằng dùng hằng sâu hơn mức này thì không tính (bộ thông dịch cũng giới hạn độ sâu khung).
const MAX_CHAIN: usize = 128;

/// Nút của `□` → giá trị.
#[must_use]
pub fn const_values(mir: &MirOutput, t: &TypesOutput) -> BTreeMap<NodeId, Const> {
    let consts: BTreeMap<NodeId, &Body> = mir
        .bodies
        .iter()
        .filter(|b| b.kind == BodyKind::Const)
        .map(|b| (b.node, b))
        .collect();
    let mut eligible = BTreeMap::new();
    let mut out = BTreeMap::new();
    let mut run = Interp::new(mir, FUEL).with_types(t);
    for (node, b) in &consts {
        let scalar = matches!(
            b.locals.first().map(|l| &l.ty),
            Some(Ty::Int(_) | Ty::Bool | Ty::Char)
        );
        if !scalar || !is_pure(&consts, *node, 0, &mut eligible) {
            continue;
        }
        let value = match run.call_key(&b.key, Vec::new()) {
            Outcome::Value(V::Int(v, ty)) => Some(crate::build::expr::int_const(v, ty)),
            Outcome::Value(V::Bool(x)) => Some(Const::Bool(x)),
            Outcome::Value(V::Char(c)) => Some(Const::Char(c)),
            // abort giữa chừng để lại khung dở dang: dùng máy mới cho hằng sau
            _ => {
                run = Interp::new(mir, FUEL).with_types(t);
                None
            }
        };
        if let Some(c) = value {
            out.insert(*node, c);
        }
    }
    out
}

/// Thay mọi tham chiếu tới hằng đã tính được bằng chính số đó, trong mọi thân (kể cả thân hằng khác và hợp đồng).
pub(crate) fn inline(bodies: &mut [Body], values: &BTreeMap<NodeId, Const>) {
    let put = |o: &mut Operand| {
        if let Operand::Const(Const::Item { node, .. }) = o
            && let Some(c) = values.get(node)
        {
            *o = Operand::Const(c.clone());
        }
    };
    for block in bodies.iter_mut().flat_map(|b| &mut b.blocks) {
        for s in &mut block.statements {
            if let StatementKind::Assign(_, rv) = &mut s.kind {
                match rv {
                    Rvalue::Use(o)
                    | Rvalue::Repeat(o, _)
                    | Rvalue::Cast(o, _)
                    | Rvalue::CastFits(o, _)
                    | Rvalue::UnaryOp(_, o) => put(o),
                    Rvalue::BinaryOp(_, a, c) | Rvalue::CheckedBinaryOp(_, a, c) => {
                        put(a);
                        put(c);
                    }
                    Rvalue::Aggregate(_, v) => v.iter_mut().for_each(put),
                    Rvalue::Ref(..) | Rvalue::Len(_) | Rvalue::Discriminant(_) => {}
                }
            }
        }
        match block.terminator.as_mut().map(|t| &mut t.kind) {
            Some(TerminatorKind::SwitchInt { discr, .. }) => put(discr),
            Some(TerminatorKind::Assert { cond, .. }) => put(cond),
            Some(TerminatorKind::Call { args, .. }) => args.iter_mut().for_each(put),
            Some(
                TerminatorKind::Goto(..)
                | TerminatorKind::Return
                | TerminatorKind::Unreachable
                | TerminatorKind::Drop { .. },
            )
            | None => {}
        }
    }
}

/// Thân chỉ tính toán: không gọi hàm, không drop, và chỉ nhắc `□` cũng như vậy. Gọi hàm bị loại vì có thể có hiệu ứng.
fn is_pure(
    consts: &BTreeMap<NodeId, &Body>,
    node: NodeId,
    depth: usize,
    memo: &mut BTreeMap<NodeId, bool>,
) -> bool {
    if let Some(&known) = memo.get(&node) {
        return known;
    }
    let Some(b) = consts.get(&node) else {
        return false;
    };
    if depth >= MAX_CHAIN {
        return false;
    }
    // đang xét: gặp lại nghĩa là vòng phụ thuộc
    memo.insert(node, false);
    let mut pure = true;
    let operand = |o: &Operand, memo: &mut BTreeMap<NodeId, bool>| match o {
        Operand::Const(Const::Item { node, .. }) => is_pure(consts, *node, depth + 1, memo),
        Operand::Const(Const::FnItem { .. }) => false,
        _ => true,
    };
    for block in &b.blocks {
        for s in &block.statements {
            let StatementKind::Assign(_, rv) = &s.kind else {
                continue;
            };
            match rv {
                Rvalue::Use(o)
                | Rvalue::Repeat(o, _)
                | Rvalue::Cast(o, _)
                | Rvalue::CastFits(o, _)
                | Rvalue::UnaryOp(_, o) => pure &= operand(o, memo),
                Rvalue::BinaryOp(_, a, c) | Rvalue::CheckedBinaryOp(_, a, c) => {
                    pure &= operand(a, memo);
                    pure &= operand(c, memo);
                }
                Rvalue::Aggregate(_, v) => {
                    for o in v {
                        pure &= operand(o, memo);
                    }
                }
                Rvalue::Ref(..) | Rvalue::Len(_) | Rvalue::Discriminant(_) => {}
            }
        }
        match block.terminator.as_ref().map(|t| &t.kind) {
            Some(
                TerminatorKind::SwitchInt { discr: o, .. } | TerminatorKind::Assert { cond: o, .. },
            ) => {
                pure &= operand(o, memo);
            }
            Some(
                TerminatorKind::Goto(..) | TerminatorKind::Return | TerminatorKind::Unreachable,
            ) => {}
            Some(TerminatorKind::Call { .. } | TerminatorKind::Drop { .. }) | None => pure = false,
        }
    }
    memo.insert(node, pure);
    pure
}
