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
use std::collections::{BTreeMap, BTreeSet};

const FUEL: u64 = 100_000;

/// Nút của `□` → giá trị.
///
/// Hằng được tính theo thứ tự PHỤ THUỘC (cái được nhắc trước), nên bộ thông dịch không đệ quy theo độ dài chuỗi và kết quả không phụ thuộc
/// thứ tự khai báo.
#[must_use]
pub fn const_values(mir: &MirOutput, t: &TypesOutput) -> BTreeMap<NodeId, Const> {
    let consts: BTreeMap<NodeId, &Body> = mir
        .bodies
        .iter()
        .filter(|b| b.kind == BodyKind::Const)
        .map(|b| (b.node, b))
        .collect();
    let mut pure = BTreeMap::new();
    let mut out = BTreeMap::new();
    let mut run = Interp::new(mir, FUEL).with_types(t);
    for (node, b) in &consts {
        let scalar = matches!(
            b.locals.first().map(|l| &l.ty),
            Some(Ty::Int(_) | Ty::Bool | Ty::Char)
        );
        if !scalar {
            continue;
        }
        for (dep, body) in pure_in_dependency_order(&consts, *node, &mut pure) {
            let value = match run.eval_const(body, FUEL) {
                Outcome::Value(V::Int(v, ty)) => Some(crate::build::expr::int_const(v, ty)),
                Outcome::Value(V::Bool(x)) => Some(Const::Bool(x)),
                Outcome::Value(V::Char(c)) => Some(Const::Char(c)),
                Outcome::Value(_) => None,
                // abort giữa chừng để lại khung dở dang: bỏ khung, giữ bộ nhớ đệm các hằng đã tính
                _ => {
                    run.reset_frames();
                    run.mark_failed_const(dep);
                    None
                }
            };
            if let Some(c) = value {
                out.insert(dep, c);
            }
        }
    }
    out
}

/// Chuỗi `□` sâu hơn mức này thì bộ thông dịch tính trước theo thứ tự phụ thuộc (giới hạn khung của nó là 200).
const PRIME_DEPTH: usize = 100;

/// Các thân `□` phải tính trước khi chạy để bộ thông dịch không đệ quy theo độ dài chuỗi: các mắt sâu hơn [`PRIME_DEPTH`] và mọi thứ chúng
/// nhắc, cái được nhắc đứng trước. Rỗng với chương trình thường.
pub(crate) fn deep_consts(mir: &MirOutput) -> Vec<&Body> {
    let consts: BTreeMap<NodeId, &Body> = mir
        .bodies
        .iter()
        .filter(|b| b.kind == BodyKind::Const)
        .map(|b| (b.node, b))
        .collect();
    let mut pure = BTreeMap::new();
    let order: Vec<_> = consts
        .keys()
        .flat_map(|n| pure_in_dependency_order(&consts, *n, &mut pure))
        .collect();
    let mut depth: BTreeMap<NodeId, usize> = BTreeMap::new();
    for (node, b) in &order {
        let below = mentioned(b).into_iter().flatten();
        let d = below.filter_map(|d| depth.get(&d)).max();
        depth.insert(*node, d.map_or(1, |d| d + 1));
    }
    let mut needed = BTreeSet::new();
    for (node, b) in order.iter().rev() {
        if needed.contains(node) || depth.get(node).is_some_and(|&d| d > PRIME_DEPTH) {
            needed.insert(*node);
            needed.extend(mentioned(b).into_iter().flatten());
        }
    }
    order
        .into_iter()
        .filter(|(n, _)| needed.contains(n))
        .map(|(_, b)| b)
        .collect()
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

/// `root` và các hằng nó nhắc (bắc cầu) chưa xét, cái được nhắc đứng TRƯỚC; chỉ gồm thân thuần. Duyệt bằng ngăn xếp riêng, không đệ quy.
/// `pure` nhớ phán quyết; một nút đang xét mang `false`, nên vòng phụ thuộc không bao giờ thành thuần.
fn pure_in_dependency_order<'a>(
    consts: &BTreeMap<NodeId, &'a Body>,
    root: NodeId,
    pure: &mut BTreeMap<NodeId, bool>,
) -> Vec<(NodeId, &'a Body)> {
    let mut order = Vec::new();
    let mut stack = vec![(root, false)];
    while let Some((node, deps_done)) = stack.pop() {
        let Some(&b) = consts.get(&node) else {
            continue;
        };
        if !deps_done {
            if pure.contains_key(&node) {
                continue;
            }
            pure.insert(node, false);
            stack.push((node, true));
            if let Some(deps) = mentioned(b) {
                stack.extend(deps.into_iter().map(|d| (d, false)));
            }
        } else if let Some(deps) = mentioned(b)
            && deps.iter().all(|d| pure.get(d) == Some(&true))
        {
            pure.insert(node, true);
            order.push((node, b));
        }
    }
    order
}

/// Các `□` mà thân nhắc tới; `None` nếu thân không chỉ tính toán: gọi hàm (có thể có hiệu ứng), drop, hoặc dùng hàm làm giá trị.
fn mentioned(b: &Body) -> Option<Vec<NodeId>> {
    let mut deps = Vec::new();
    let mut ok = true;
    let mut operand = |o: &Operand| match o {
        Operand::Const(Const::Item { node, .. }) => deps.push(*node),
        Operand::Const(Const::FnItem { .. }) => ok = false,
        Operand::Const(_) | Operand::Copy(_) | Operand::Move(_) => {}
    };
    let mut called = false;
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
                | Rvalue::UnaryOp(_, o) => operand(o),
                Rvalue::BinaryOp(_, a, c) | Rvalue::CheckedBinaryOp(_, a, c) => {
                    operand(a);
                    operand(c);
                }
                Rvalue::Aggregate(_, v) => v.iter().for_each(&mut operand),
                Rvalue::Ref(..) | Rvalue::Len(_) | Rvalue::Discriminant(_) => {}
            }
        }
        match block.terminator.as_ref().map(|t| &t.kind) {
            Some(
                TerminatorKind::SwitchInt { discr: o, .. } | TerminatorKind::Assert { cond: o, .. },
            ) => operand(o),
            Some(
                TerminatorKind::Goto(..) | TerminatorKind::Return | TerminatorKind::Unreachable,
            ) => {}
            Some(TerminatorKind::Call { .. } | TerminatorKind::Drop { .. }) | None => called = true,
        }
    }
    (ok && !called).then_some(deps)
}
