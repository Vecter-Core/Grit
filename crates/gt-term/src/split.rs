//! ADR-M8-14: nhân đôi phần thân vòng lặp theo từng đường vào, để phân tích không trộn mất phép `∨` ở điểm hợp.
//!
//! Đúng đắn do cấu tạo: khối được CHÉP nguyên văn và cạnh chỉ đổi đích sang bản chép của chính đích cũ, nên mọi lượt chạy của thân gốc
//! tương ứng một lượt chạy của thân mới với cùng câu lệnh. Chọn điểm tách sai chỉ làm mất độ chính xác, không nhận sai.

use gt_mir::{BasicBlock, Body, TerminatorKind};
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
    let mut out = b.clone();
    for way in &ways[1..] {
        let mut map = BTreeMap::new();
        for (k, x) in region.iter().enumerate() {
            map.insert(*x, BasicBlock((out.blocks.len() + k) as u32));
        }
        for x in &region {
            let mut data = b.blocks[x.index()].clone();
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
