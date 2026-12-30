//! ADR-M8-35 (FB-REBORROW-1): một `&!*p` chỉ sống trong MỘT lời gọi không được làm mất theo dõi trường của `p` ở cả hàm.
//!
//! M7 bỏ biến trường của mọi local bị mượn `&!` ở bất kỳ đâu trong thân. Ở đây, cho riêng nghĩa vụ dừng của vòng lặp: nếu MỌI mượn `&!`
//! của `p` là một biến tạm dùng đúng một lần làm đối số lời gọi, và lời gọi không có chỗ nào giữ được tham chiếu đó, thì thay "không theo
//! dõi" bằng "quên mọi điều biết về `p` ngay sau lời gọi" (`StorageLive(p)`). Không giả định gì về hàm được gọi.

use gt_mir::{
    BasicBlock, BlockData, Body, BorrowKind, Callee, Local, LocalKind, Operand, Place, PlaceElem,
    Rvalue, Statement, StatementKind, Terminator, TerminatorKind,
};
use gt_types::{AdtKind, Ty, TypesOutput};
use std::collections::{BTreeMap, BTreeSet};

/// Kiểu không chứa `&!`, con trỏ thô, giá trị hàm hay tham số kiểu chưa biết: không có chỗ nào cất được một tham chiếu ghi.
fn plain(t: &TypesOutput, ty: &Ty, seen: &mut Vec<gt_resolve::DefId>) -> bool {
    match ty {
        Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Str | Ty::Never => true,
        Ty::Tuple(v) => v.iter().all(|x| plain(t, x, seen)),
        Ty::Array(x, _) | Ty::Slice(x) | Ty::Ref(false, x) => plain(t, x, seen),
        Ty::Adt(def, args) => {
            if !args.iter().all(|x| plain(t, x, seen)) {
                return false;
            }
            if seen.contains(def) {
                return true;
            }
            seen.push(*def);
            let Some(adt) = t.db.adts.get(def) else {
                return false;
            };
            // tham số kiểu trong trường được thay bằng `args`, đã kiểm ở trên
            let mut field = |x: &Ty| matches!(x, Ty::Param(_)) || plain(t, x, seen);
            match &adt.kind {
                AdtKind::Struct(fs) => fs.iter().all(|f| field(&f.ty)),
                AdtKind::Enum(vs) => vs.iter().all(|v| v.fields.iter().all(&mut field)),
            }
        }
        Ty::Ref(true, _) | Ty::RawPtr(..) | Ty::Fn(..) | Ty::Param(_) | Ty::Infer(_) | Ty::Err => {
            false
        }
    }
}

fn is_struct(t: &TypesOutput, ty: &Ty) -> bool {
    matches!(ty, Ty::Adt(def, _) if t.db.adts.get(def).is_some_and(|a| matches!(a.kind, AdtKind::Struct(_))))
}

/// Mọi chỗ đọc hay ghi local trong một câu lệnh hay lệnh kết thúc (kể cả chỉ số trong phép chiếu).
fn place_uses(p: &Place, out: &mut Vec<Local>) {
    out.push(p.local);
    for e in &p.projection {
        if let PlaceElem::Index(l) = e {
            out.push(*l);
        }
    }
}

fn operand_uses(o: &Operand, out: &mut Vec<Local>) {
    if let Operand::Copy(p) | Operand::Move(p) = o {
        place_uses(p, out);
    }
}

/// Số lần mỗi local được nhắc, không kể `StorageLive`/`StorageDead`.
fn mentions(b: &Body) -> BTreeMap<Local, usize> {
    let mut all = Vec::new();
    for bb in &b.blocks {
        for st in &bb.statements {
            match &st.kind {
                StatementKind::Assign(p, rv) => {
                    place_uses(p, &mut all);
                    match rv {
                        Rvalue::Use(o)
                        | Rvalue::Repeat(o, _)
                        | Rvalue::Cast(o, _)
                        | Rvalue::CastFits(o, _)
                        | Rvalue::UnaryOp(_, o) => operand_uses(o, &mut all),
                        Rvalue::BinaryOp(_, x, y) | Rvalue::CheckedBinaryOp(_, x, y) => {
                            operand_uses(x, &mut all);
                            operand_uses(y, &mut all);
                        }
                        Rvalue::Aggregate(_, os) => {
                            os.iter().for_each(|o| operand_uses(o, &mut all));
                        }
                        Rvalue::Ref(_, _, q) | Rvalue::Len(q) | Rvalue::Discriminant(q) => {
                            place_uses(q, &mut all);
                        }
                    }
                }
                StatementKind::FakeRead(_, p) | StatementKind::Wipe(p) => place_uses(p, &mut all),
                StatementKind::StorageLive(_)
                | StatementKind::StorageDead(_)
                | StatementKind::Nop => {}
            }
        }
        match bb.terminator.as_ref().map(|x| &x.kind) {
            Some(TerminatorKind::Call { args, dest, .. }) => {
                args.iter().for_each(|o| operand_uses(o, &mut all));
                place_uses(dest, &mut all);
            }
            Some(TerminatorKind::SwitchInt { discr, .. }) => operand_uses(discr, &mut all),
            Some(TerminatorKind::Assert { cond, .. }) => operand_uses(cond, &mut all),
            Some(TerminatorKind::Drop { place, .. }) => place_uses(place, &mut all),
            _ => {}
        }
    }
    let mut n = BTreeMap::new();
    for l in all {
        *n.entry(l).or_insert(0) += 1;
    }
    n
}

/// Khối kết thúc bằng lời gọi dùng `temp` (`&!` tới `target`) mà không chỗ nào giữ được tham chiếu sau khi lời gọi xong.
fn consuming_call(t: &TypesOutput, b: &Body, temp: Local) -> Option<usize> {
    b.blocks.iter().position(|bb| {
        let Some(TerminatorKind::Call {
            callee: Callee::Fn { generics, .. },
            args,
            dest,
            target: Some(_),
            ..
        }) = bb.terminator.as_ref().map(|x| &x.kind)
        else {
            return false;
        };
        let whole = |o: &Operand| match o {
            Operand::Copy(p) | Operand::Move(p) if p.projection.is_empty() => Some(p.local),
            _ => None,
        };
        args.iter().any(|a| whole(a) == Some(temp))
            && dest.projection.is_empty()
            && plain(t, &b.locals[dest.local.index()].ty, &mut Vec::new())
            && generics.iter().all(|g| plain(t, g, &mut Vec::new()))
            && args.iter().all(|a| match a {
                Operand::Copy(p) | Operand::Move(p) => {
                    let ty = &b.locals[p.local.index()].ty;
                    match (p.local == temp, ty) {
                        (true, Ty::Ref(true, pointee)) => plain(t, pointee, &mut Vec::new()),
                        _ => p.projection.is_empty() && plain(t, ty, &mut Vec::new()),
                    }
                }
                // hằng (số, chuỗi, mục hàm) không cất được tham chiếu
                Operand::Const(_) => true,
            })
    })
}

/// Thân cho riêng M8; `None` khi không local nào đủ điều kiện.
pub(crate) fn forget_at_calls(t: &TypesOutput, b: &Body) -> Option<Body> {
    let n = mentions(b);
    // local gốc → (chỉ số mượn, khối gọi); `None` = có một mượn `&!` không hợp điều kiện
    let mut roots: BTreeMap<Local, Option<Vec<(usize, usize)>>> = BTreeMap::new();
    for (id, borrow) in b.borrows.iter().enumerate() {
        if borrow.kind != BorrowKind::Unique {
            continue;
        }
        let root = borrow.place.local;
        let shape = match &b.locals[root.index()].ty {
            // qua tham chiếu: chỉ tái mượn phần ĐƯỢC TRỎ, không bao giờ `&!p` (đổi đích của `p`)
            Ty::Ref(true, inner) => {
                is_struct(t, inner) && borrow.place.projection.first() == Some(&PlaceElem::Deref)
            }
            ty => is_struct(t, ty),
        };
        let temps: Vec<Local> = b
            .blocks
            .iter()
            .flat_map(|bb| &bb.statements)
            .filter_map(|st| match &st.kind {
                StatementKind::Assign(dst, Rvalue::Ref(r, _, _)) if r.index() == id => {
                    dst.projection.is_empty().then_some(dst.local)
                }
                _ => None,
            })
            .collect();
        let call = match temps.as_slice() {
            [temp]
                if shape
                    && matches!(b.locals[temp.index()].kind, LocalKind::Temp)
                    // đúng hai lần nhắc: được gán, rồi làm đối số
                    && n.get(temp) == Some(&2) =>
            {
                consuming_call(t, b, *temp)
            }
            _ => None,
        };
        let entry = roots.entry(root).or_insert_with(|| Some(Vec::new()));
        match (entry.as_mut(), call) {
            (Some(v), Some(c)) => v.push((id, c)),
            _ => *entry = None,
        }
    }
    let mut body = b.clone();
    let mut forget: BTreeMap<usize, BTreeSet<Local>> = BTreeMap::new();
    for (root, uses) in roots {
        for (id, call) in uses.into_iter().flatten() {
            body.borrows[id].kind = BorrowKind::Shared;
            forget.entry(call).or_default().insert(root);
        }
    }
    if forget.is_empty() {
        return None;
    }
    for (call, locals) in forget {
        let next = BasicBlock(body.blocks.len() as u32);
        let term = body.blocks[call].terminator.as_mut()?;
        let source = term.source;
        let TerminatorKind::Call {
            target: Some(target),
            ..
        } = &mut term.kind
        else {
            return None;
        };
        let after = std::mem::replace(target, next);
        body.blocks.push(BlockData {
            statements: locals
                .into_iter()
                .map(|l| Statement {
                    kind: StatementKind::StorageLive(l),
                    source,
                })
                .collect(),
            terminator: Some(Terminator {
                kind: TerminatorKind::Goto(after),
                source,
            }),
        });
    }
    Some(body)
}
