//! ADR-M8-14: nhân đôi phần thân vòng lặp theo từng đường vào, để phân tích không trộn mất phép `∨` ở điểm hợp.
//!
//! Đúng đắn do cấu tạo: khối được CHÉP nguyên văn và cạnh chỉ đổi đích sang bản chép của chính đích cũ, nên mọi lượt chạy của thân gốc
//! tương ứng một lượt chạy của thân mới với cùng câu lệnh. Chọn điểm tách sai chỉ làm mất độ chính xác, không nhận sai.

use gt_mir::{
    AssertKind, BasicBlock, BlockData, Body, Callee, Local, LocalKind, Operand, Place, PlaceElem,
    Rvalue, StatementKind, TerminatorKind,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Số đường vào tối đa của một điểm hợp được tách.
const MAX_PATHS: usize = 4;
/// Số khối chép thêm tối đa.
const MAX_BLOCKS: usize = 200;

fn successors(b: &Body, x: BasicBlock) -> Vec<BasicBlock> {
    let Some(t) = &b.blocks[x.index()].terminator else {
        return Vec::new();
    };
    t.kind.successors()
}

pub(crate) fn retarget(kind: &mut TerminatorKind, map: &BTreeMap<BasicBlock, BasicBlock>) {
    let to = |b: &mut BasicBlock| {
        if let Some(n) = map.get(b) {
            *b = *n;
        }
    };
    match kind {
        TerminatorKind::Goto(b) => to(b),
        TerminatorKind::SwitchInt {
            targets, otherwise, ..
        } => {
            targets.iter_mut().for_each(|(_, b)| to(b));
            to(otherwise);
        }
        TerminatorKind::Drop { target, .. } | TerminatorKind::Assert { target, .. } => to(target),
        TerminatorKind::Call { target, .. } => {
            if let Some(b) = target {
                to(b);
            }
        }
        TerminatorKind::Return | TerminatorKind::Unreachable => {}
    }
}

/// Thân mới với điểm hợp ĐẦU TIÊN tính từ `head` được tách theo đường vào; `None` khi không có điểm như vậy hay vượt trần.
/// Với `a ∨ b ∨ c` điểm đó là lối vào phần thân, có một đường cho mỗi vế.
pub(crate) fn split_at_entry(b: &Body, head: BasicBlock) -> Option<Body> {
    let n = b.blocks.len();
    let mut preds: Vec<BTreeSet<BasicBlock>> = vec![BTreeSet::new(); n];
    for i in 0..n {
        let x = BasicBlock(i as u32);
        for s in successors(b, x) {
            preds[s.index()].insert(x);
        }
    }
    // khối của vòng: tới được `head` (đi ngược từ `head`)
    let mut in_loop = BTreeSet::new();
    let mut stack: Vec<BasicBlock> = preds[head.index()].iter().copied().collect();
    while let Some(x) = stack.pop() {
        if x != head && in_loop.insert(x) {
            stack.extend(preds[x.index()].iter().copied());
        }
    }
    // điểm hợp đầu tiên tính từ `head` theo chiều rộng
    let mut queue = VecDeque::from([head]);
    let mut seen = BTreeSet::from([head]);
    let entry = loop {
        let x = queue.pop_front()?;
        if x != head && preds[x.index()].len() >= 2 {
            break x;
        }
        for s in successors(b, x) {
            if in_loop.contains(&s) && seen.insert(s) {
                queue.push_back(s);
            }
        }
    };
    let ways: Vec<BasicBlock> = preds[entry.index()].iter().copied().collect();
    let mut region = BTreeSet::new();
    let mut stack = vec![entry];
    while let Some(x) = stack.pop() {
        if in_loop.contains(&x) && region.insert(x) {
            stack.extend(successors(b, x));
        }
    }
    // vòng lồng: biến thể của nó gắn với khối đầu gốc ⇒ không tách
    if ways.len() > MAX_PATHS
        || region.len() * (ways.len() - 1) > MAX_BLOCKS
        || b.loops.iter().any(|l| region.contains(&l.head))
        || ways.iter().any(|w| region.contains(w))
    {
        return None;
    }
    // FB-ORLEN-1: tạm chỉ sống trong vùng được đặt tên mới ở mỗi bản chép. Giữ tên cũ thì nó bị "gán hai lần", M7 không còn coi bản
    // tái mượn `&*a` là cùng lát với `a` và mỗi lần đọc `a.len()` thành một độ dài riêng.
    let local_temps = temps_only_in(b, &region);
    let mut out = b.clone();
    for way in &ways[1..] {
        let mut names: BTreeMap<Local, Local> = BTreeMap::new();
        for &l in &local_temps {
            names.insert(l, Local(out.locals.len() as u32));
            out.locals.push(b.locals[l.index()].clone());
        }
        let mut map = BTreeMap::new();
        for (k, x) in region.iter().enumerate() {
            map.insert(*x, BasicBlock((out.blocks.len() + k) as u32));
        }
        for x in &region {
            let mut data = b.blocks[x.index()].clone();
            each_local(&mut data, &mut |l| {
                if let Some(n) = names.get(l) {
                    *l = *n;
                }
            });
            if let Some(t) = &mut data.terminator {
                retarget(&mut t.kind, &map);
            }
            out.blocks.push(data);
        }
        let only_entry = BTreeMap::from([(entry, *map.get(&entry)?)]);
        if let Some(t) = &mut out.blocks[way.index()].terminator {
            retarget(&mut t.kind, &only_entry);
        }
    }
    Some(out)
}

/// Tạm (không phải biến người dùng) mà MỌI lần xuất hiện trong thân đều nằm ở khối của `region`.
fn temps_only_in(b: &Body, region: &BTreeSet<BasicBlock>) -> Vec<Local> {
    let mut inside = BTreeSet::new();
    let mut outside = BTreeSet::new();
    for (i, data) in b.blocks.iter().enumerate() {
        let set = if region.contains(&BasicBlock(i as u32)) {
            &mut inside
        } else {
            &mut outside
        };
        each_local(&mut data.clone(), &mut |l| {
            set.insert(*l);
        });
    }
    inside
        .difference(&outside)
        .copied()
        .filter(|l| matches!(b.locals[l.index()].kind, LocalKind::Temp))
        .collect()
}

/// Gọi `f` trên mọi chỗ nhắc local trong khối. Liệt kê đủ từng nhánh (không `_`): thêm loại mới vào MIR thì không biên dịch được.
fn each_local(data: &mut BlockData, f: &mut dyn FnMut(&mut Local)) {
    for st in &mut data.statements {
        match &mut st.kind {
            StatementKind::Assign(p, rv) => {
                place(p, f);
                rvalue(rv, f);
            }
            StatementKind::StorageLive(l) | StatementKind::StorageDead(l) => f(l),
            StatementKind::FakeRead(_, p) | StatementKind::Wipe(p) => place(p, f),
            StatementKind::Nop => {}
        }
    }
    let Some(t) = &mut data.terminator else {
        return;
    };
    match &mut t.kind {
        TerminatorKind::Goto(_) | TerminatorKind::Return | TerminatorKind::Unreachable => {}
        TerminatorKind::SwitchInt { discr, .. } => operand(discr, f),
        TerminatorKind::Drop { place: p, .. } => place(p, f),
        TerminatorKind::Call {
            callee, args, dest, ..
        } => {
            match callee {
                Callee::Value(o) => operand(o, f),
                Callee::Fn { .. } | Callee::TraitMethod { .. } => {}
            }
            args.iter_mut().for_each(|o| operand(o, f));
            place(dest, f);
        }
        TerminatorKind::Assert { cond, kind, .. } => {
            operand(cond, f);
            match kind {
                AssertKind::Overflow(_, a, b) => {
                    operand(a, f);
                    operand(b, f);
                }
                AssertKind::OverflowNeg(a)
                | AssertKind::DivisionByZero(a)
                | AssertKind::RemainderByZero(a)
                | AssertKind::CastLossy { value: a, .. } => operand(a, f),
                AssertKind::IndexOutOfBounds { len, index } => {
                    operand(len, f);
                    operand(index, f);
                }
                AssertKind::SliceRange { from, to, len } => {
                    operand(from, f);
                    operand(to, f);
                    operand(len, f);
                }
                AssertKind::Precondition
                | AssertKind::Postcondition
                | AssertKind::Invariant
                | AssertKind::Fuel => {}
            }
        }
    }
}

fn place(p: &mut Place, f: &mut dyn FnMut(&mut Local)) {
    f(&mut p.local);
    for e in &mut p.projection {
        match e {
            PlaceElem::Index(l) => f(l),
            PlaceElem::Subslice { from, to } => {
                f(from);
                if let Some(to) = to {
                    f(to);
                }
            }
            PlaceElem::Deref | PlaceElem::Field(..) | PlaceElem::Downcast(_) => {}
        }
    }
}

fn operand(o: &mut Operand, f: &mut dyn FnMut(&mut Local)) {
    match o {
        Operand::Copy(p) | Operand::Move(p) => place(p, f),
        Operand::Const(_) => {}
    }
}

fn rvalue(rv: &mut Rvalue, f: &mut dyn FnMut(&mut Local)) {
    match rv {
        Rvalue::Use(o) | Rvalue::Repeat(o, _) | Rvalue::Cast(o, _) | Rvalue::UnaryOp(_, o) => {
            operand(o, f);
        }
        Rvalue::CastFits(o, _) => operand(o, f),
        Rvalue::Ref(_, _, p) | Rvalue::Len(p) | Rvalue::Discriminant(p) => place(p, f),
        Rvalue::BinaryOp(_, a, b) | Rvalue::CheckedBinaryOp(_, a, b) => {
            operand(a, f);
            operand(b, f);
        }
        Rvalue::Aggregate(_, v) => v.iter_mut().for_each(|o| operand(o, f)),
    }
}
