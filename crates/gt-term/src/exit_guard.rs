//! ADR-M8-40: ứng viên biến thể từ rẽ nhánh THOÁT trong thân vòng, chỉ khi điều kiện vòng không cho ứng viên nào:
//! `⟳ keys[i] ≠ k { …; tries ← tries + 1usize; ⎇ tries >= n { ⊠; } }` giảm `n − tries`.
//!
//! Đây chỉ là ĐOÁN: ứng viên vẫn phải qua đủ nghĩa vụ "không âm và giảm nghiêm ngặt trên mọi đường quay lại", nên đoán sai chỉ bị bác.

use gt_mir::{
    BasicBlock, BinOp, Body, Const, Local, LocalKind, Operand, Rvalue, StatementKind,
    TerminatorKind,
};
use gt_oblig::ir::{Term, VarId};
use gt_types::Ty;

/// Số ứng viên tối đa của một vòng: mỗi cái là thêm nghĩa vụ phải chứng minh.
const MAX_CANDIDATES: usize = 2;

/// Toán hạng của phép so sánh, dạng hằng nguyên hay biến có tên kiểu nguyên (đi qua một bản chép tạm trong cùng khối).
fn side(b: &Body, block: usize, o: &Operand) -> Option<Term> {
    match o {
        Operand::Const(Const::Int { bits, .. }) => i128::try_from(*bits).ok().map(Term::int),
        Operand::Const(_) => None,
        Operand::Copy(p) | Operand::Move(p) => {
            let mut l = p.projection.is_empty().then_some(p.local)?;
            if b.locals[l.index()].kind == LocalKind::Temp {
                l = copied_from(b, block, l)?;
            }
            let decl = &b.locals[l.index()];
            let named = matches!(decl.kind, LocalKind::Arg(_) | LocalKind::User { .. });
            (named && matches!(decl.ty, Ty::Int(_))).then(|| Term::var(l.index() as VarId))
        }
    }
}

fn value_of(b: &Body, block: usize, l: Local) -> Option<&Rvalue> {
    b.blocks[block]
        .statements
        .iter()
        .rev()
        .find_map(|st| match &st.kind {
            StatementKind::Assign(p, rv) if p.local == l && p.projection.is_empty() => Some(rv),
            _ => None,
        })
}

fn copied_from(b: &Body, block: usize, temp: Local) -> Option<Local> {
    let Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) = value_of(b, block, temp)? else {
        return None;
    };
    p.projection.is_empty().then_some(p.local)
}

/// `region`: các khối của vòng.
pub(crate) fn candidates(b: &Body, region: impl Fn(usize) -> bool) -> Vec<Term> {
    let mut out = Vec::new();
    for (i, bb) in b.blocks.iter().enumerate() {
        if !region(i) {
            continue;
        }
        let Some(TerminatorKind::SwitchInt {
            discr: Operand::Copy(d) | Operand::Move(d),
            targets,
            otherwise,
        }) = bb.terminator.as_ref().map(|t| &t.kind)
        else {
            continue;
        };
        let [(0, no)] = targets.as_slice() else {
            continue;
        };
        let leaves = |x: &BasicBlock| !region(x.index());
        let exit_when = match (leaves(otherwise), leaves(no)) {
            (true, false) => true,
            (false, true) => false,
            _ => continue,
        };
        let Some(Rvalue::BinaryOp(op, x, y)) = value_of(b, i, d.local) else {
            continue;
        };
        // phép so sánh đúng khi Ở LẠI vòng
        let stay = match (op, exit_when) {
            (BinOp::Lt, false) | (BinOp::Ge, true) => BinOp::Lt,
            (BinOp::Le, false) | (BinOp::Gt, true) => BinOp::Le,
            (BinOp::Gt, false) | (BinOp::Le, true) => BinOp::Gt,
            (BinOp::Ge, false) | (BinOp::Lt, true) => BinOp::Ge,
            _ => continue,
        };
        let (Some(x), Some(y)) = (side(b, i, x), side(b, i, y)) else {
            continue;
        };
        let m = match stay {
            BinOp::Lt => Term::sub(y, x),
            BinOp::Le => Term::add(Term::sub(y, x), Term::int(1)),
            BinOp::Gt => Term::sub(x, y),
            _ => Term::add(Term::sub(x, y), Term::int(1)),
        };
        if !out.contains(&m) {
            out.push(m);
        }
        if out.len() == MAX_CANDIDATES {
            break;
        }
    }
    out
}
