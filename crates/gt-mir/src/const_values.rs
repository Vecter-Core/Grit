//! Giá trị của các `□` số nguyên/`bool`/`char` biết được lúc biên dịch, để tên hằng được hạ thành số viết thẳng và bộ chứng minh thấy nó.
//!
//! Giá trị lấy bằng cách CHẠY chính thân MIR của hằng bằng bộ thông dịch, tức cùng ngữ nghĩa với lúc chạy (`/`, `%` số âm, `as` có kiểm,
//! tràn thì abort). Không có bản tính riêng nào. Không ra giá trị (abort, hết nhiên liệu, thân ngoài tập cho phép) thì hằng giữ nguyên là
//! tham chiếu: KHÔNG đoán.
use crate::MirOutput;
use crate::interp::{Interp, Outcome, V, nodes};
use crate::mir::{
    AggregateKind, BlockData, Body, BodyKind, Const, Local, LocalDecl, LocalKind, Operand, Place,
    Rvalue, SourceInfo, Statement, StatementKind, Terminator, TerminatorKind,
};
use gt_ast::NodeId;
use gt_types::{Ty, TypeDb, TypesOutput};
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
    let mut run = Interp::new(mir, FUEL).without_assert_trace().with_types(t);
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

/// Giá trị gộp nhiều lá hơn mức này không viết thẳng (MIR phình theo số lá).
const MAX_LEAVES: usize = 256;

/// FB-CONSTEXP-1: `□` tuple/mảng/struct/enum dựng từ `□` khác thì thân được thay bằng việc dựng thẳng giá trị từ số, nếu không backend gọi
/// lại cả chuỗi ở mỗi lần dùng (2^n). Chỉ thay khi tính RA giá trị và thân chỉ gồm biến tạm, không rẽ nhánh, gọi hay drop: mọi check trong
/// thân khi đó đã chạy và qua, và không có lỗi nào của mượn/khởi tạo biến người dùng bị che.
pub(crate) fn fold_aggregates(mir: &MirOutput, t: &TypesOutput) -> Vec<(usize, Body)> {
    let consts: BTreeMap<NodeId, &Body> = mir
        .bodies
        .iter()
        .filter(|b| b.kind == BodyKind::Const)
        .map(|b| (b.node, b))
        .collect();
    let mut pure = BTreeMap::new();
    let mut folded = BTreeMap::new();
    let mut run = Interp::new(mir, FUEL).without_assert_trace().with_types(t);
    for (node, b) in &consts {
        if !foldable(b) {
            continue;
        }
        for (dep, body) in pure_in_dependency_order(&consts, *node, &mut pure) {
            // hằng lớn không tính ở đây: nhớ hàng nghìn mảng lớn tốn bộ nhớ, mà viết thẳng cũng không được
            if body.locals.first().is_none_or(|l| large(&l.ty)) {
                run.mark_failed_const(dep);
                continue;
            }
            match run.eval_const(body, FUEL) {
                Outcome::Value(v) if nodes(&v) > MAX_NODES => run.forget_const(dep),
                Outcome::Value(v) => {
                    if foldable(body)
                        && let Some(new) = literal_body(body, &v, &t.db)
                    {
                        folded.insert(dep, new);
                    }
                }
                _ => {
                    run.reset_frames();
                    run.mark_failed_const(dep);
                }
            }
        }
    }
    mir.bodies
        .iter()
        .enumerate()
        .filter(|(_, b)| b.kind == BodyKind::Const)
        .filter_map(|(i, b)| folded.remove(&b.node).map(|new| (i, new)))
        .collect()
}

/// Số nút `V` tối đa được giữ cho một hằng.
const MAX_NODES: u64 = 2 * MAX_LEAVES as u64;

/// Kiểu nhìn đã thấy là quá lớn (mảng dài), khỏi cần tính.
fn large(ty: &Ty) -> bool {
    match ty {
        Ty::Array(elem, n) => *n > MAX_LEAVES as u64 || large(elem),
        Ty::Tuple(ts) | Ty::Adt(_, ts) => ts.iter().any(large),
        _ => false,
    }
}

fn foldable(b: &Body) -> bool {
    mentioned(b).is_some_and(|d| !d.is_empty())
        && b.blocks.iter().flat_map(|bb| &bb.statements).all(plain)
        && b.locals
            .iter()
            .all(|l| matches!(l.kind, LocalKind::Return | LocalKind::Temp))
        && b.blocks.iter().all(|bb| {
            matches!(
                bb.terminator.as_ref().map(|t| &t.kind),
                Some(
                    TerminatorKind::Goto(..)
                        | TerminatorKind::Assert { .. }
                        | TerminatorKind::Return
                        | TerminatorKind::Unreachable
                )
            )
        })
}

/// Câu lệnh mà bộ kiểm mượn không thể bác: chỉ CHUYỂN cả một biến tạm, không chuyển ra khỏi trường/chỉ số (E0407), không mượn.
fn plain(s: &Statement) -> bool {
    let ok = |o: &Operand| !matches!(o, Operand::Move(p) if !p.projection.is_empty());
    let StatementKind::Assign(_, rv) = &s.kind else {
        return true;
    };
    match rv {
        Rvalue::Use(o) | Rvalue::Cast(o, _) | Rvalue::CastFits(o, _) | Rvalue::UnaryOp(_, o) => {
            ok(o)
        }
        Rvalue::BinaryOp(_, a, b) | Rvalue::CheckedBinaryOp(_, a, b) => ok(a) && ok(b),
        Rvalue::Aggregate(_, v) => v.iter().all(ok),
        Rvalue::Repeat(o, _) => matches!(o, Operand::Const(_) | Operand::Copy(_)),
        Rvalue::Ref(..) => false,
        Rvalue::Len(_) | Rvalue::Discriminant(_) => true,
    }
}

fn literal_body(b: &Body, v: &V, db: &TypeDb) -> Option<Body> {
    let ret = b.locals.first()?;
    let source = b
        .blocks
        .iter()
        .find_map(|bb| bb.terminator.as_ref())?
        .source;
    let mut build = Build {
        db,
        locals: vec![ret.clone()],
        statements: Vec::new(),
        leaves: 0,
        source,
    };
    let (kind, fields) = build.parts(&ret.ty, v)?;
    build.assign(Local(0), Rvalue::Aggregate(kind, fields));
    for i in 1..build.locals.len() {
        build.push(StatementKind::StorageDead(Local(u32::try_from(i).ok()?)));
    }
    let mut new = b.clone();
    new.locals = build.locals;
    new.blocks = vec![BlockData {
        statements: build.statements,
        terminator: Some(Terminator {
            kind: TerminatorKind::Return,
            source,
        }),
    }];
    new.borrows = Vec::new();
    Some(new)
}

struct Build<'a> {
    db: &'a TypeDb,
    locals: Vec<LocalDecl>,
    statements: Vec<Statement>,
    leaves: usize,
    source: SourceInfo,
}

impl Build<'_> {
    fn push(&mut self, kind: StatementKind) {
        self.statements.push(Statement {
            kind,
            source: self.source,
        });
    }

    fn assign(&mut self, to: Local, rv: Rvalue) {
        self.push(StatementKind::Assign(Place::local(to), rv));
    }

    /// Cách dựng một giá trị gộp: loại và toán hạng từng thành phần. `None`: lá ngoài số nguyên/`bool`/`char`, hoặc quá lớn.
    fn parts(&mut self, ty: &Ty, v: &V) -> Option<(AggregateKind, Vec<Operand>)> {
        let (kind, tys, values): (AggregateKind, Vec<Ty>, &[V]) = match (ty, v) {
            (Ty::Tuple(ts), V::Tuple(vs)) => (AggregateKind::Tuple, ts.clone(), vs),
            (Ty::Array(elem, _), V::Array(vs)) if vs.len() <= MAX_LEAVES => (
                AggregateKind::Array((**elem).clone()),
                vec![(**elem).clone(); vs.len()],
                vs,
            ),
            (Ty::Adt(def, args), V::Adt(variant, vs)) => (
                AggregateKind::Adt(*def, *variant, args.clone()),
                crate::types::variant_fields(self.db, *def, *variant, args),
                vs,
            ),
            _ => return None,
        };
        if tys.len() != values.len() {
            return None;
        }
        let mut fields = Vec::with_capacity(values.len());
        for (ty, v) in tys.iter().zip(values) {
            fields.push(self.operand(ty, v)?);
        }
        Some((kind, fields))
    }

    fn operand(&mut self, ty: &Ty, v: &V) -> Option<Operand> {
        self.leaves += 1;
        if self.leaves > MAX_LEAVES {
            return None;
        }
        let c = match (ty, v) {
            (Ty::Int(_), V::Int(v, t)) => crate::build::expr::int_const(*v, *t),
            (Ty::Bool, V::Bool(x)) => Const::Bool(*x),
            (Ty::Char, V::Char(c)) => Const::Char(*c),
            _ => {
                let (kind, fields) = self.parts(ty, v)?;
                let tmp = Local(u32::try_from(self.locals.len()).ok()?);
                self.locals.push(LocalDecl {
                    ty: ty.clone(),
                    regions: Vec::new(),
                    kind: LocalKind::Temp,
                    mutable: true,
                    span: self.source.span,
                });
                self.push(StatementKind::StorageLive(tmp));
                self.assign(tmp, Rvalue::Aggregate(kind, fields));
                return Some(Operand::Move(Place::local(tmp)));
            }
        };
        Some(Operand::Const(c))
    }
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
