//! ADR-M8-28: sau khi đường đi đặt cờ (`done ← true`), lần kiểm điều kiện vòng kế tiếp chắc chắn rời vòng; đường đó không phải một cạnh lùi
//! thật. Ở đây đường ấy được CHÉP ra ngoài vòng, mỗi `SwitchInt` trên giá trị đã biết được thay bằng nhảy thẳng.
//!
//! Đúng đắn do cấu tạo: khối được chép nguyên văn, chỉ rẽ nhánh đã biết chắc bị thay, nên mọi lượt chạy của thân mới là một lượt chạy của
//! thân gốc. Để bản chép không giấu vòng lặp nào: chuỗi bản chép không được có chu trình, và sau khi đã chép đầu vòng thì mọi đường phải ra
//! khỏi vòng mà không quay lại đầu vòng hay khối gốc trong vòng; không thoả thì bỏ cả bản chép (giữ cạnh cũ).
//!
//! Vòng TRONG cũng vậy (FB-FLAGEXIT-2): đã chép đầu một vòng trong thì không được rơi lại vào GIỮA vòng đó, vì chu trình như vậy không chạm
//! đầu vòng gốc và không bị đòi biến thể.

use gt_mir::{
    BasicBlock, BlockData, Body, BorrowKind, Const, Local, LocalKind, Operand, Rvalue,
    StatementKind, TerminatorKind, UnOp,
};
use std::collections::{BTreeMap, BTreeSet};

/// Số khối chép thêm tối đa cho một vòng.
const MAX_BLOCKS: usize = 200;
/// Số khối chép thêm tối đa cho cả thân.
const MAX_TOTAL: usize = 2000;

/// Giá trị `bool` đã biết chắc của các biến.
type Known = BTreeMap<Local, bool>;

fn value(op: &Operand, known: &Known) -> Option<bool> {
    match op {
        Operand::Const(Const::Bool(v)) => Some(*v),
        Operand::Copy(p) | Operand::Move(p) if p.projection.is_empty() => {
            known.get(&p.local).copied()
        }
        _ => None,
    }
}

fn run(data: &BlockData, known: &mut Known, exposed: &BTreeSet<Local>) {
    for st in &data.statements {
        match &st.kind {
            StatementKind::Assign(p, rv) => {
                let v = match rv {
                    Rvalue::Use(o) => value(o, known),
                    Rvalue::UnaryOp(UnOp::Not, o) => value(o, known).map(|v| !v),
                    _ => None,
                };
                match v {
                    Some(v) if p.projection.is_empty() && !exposed.contains(&p.local) => {
                        known.insert(p.local, v);
                    }
                    _ => {
                        known.remove(&p.local);
                    }
                }
            }
            StatementKind::StorageLive(l) | StatementKind::StorageDead(l) => {
                known.remove(l);
            }
            _ => {}
        }
    }
}

/// Đầu các vòng khác (khối gốc) mà chuỗi đã chép đi qua.
type Crossed = BTreeSet<BasicBlock>;

/// Vòng tự nhiên của từng đầu vòng trên thân GỐC, và gốc của mọi khối trong thân đang viết lại.
struct Nests {
    loops: BTreeMap<BasicBlock, BTreeSet<BasicBlock>>,
    origin: Vec<BasicBlock>,
    /// khối chép → đầu vòng đã đi qua để tới nó; khối gốc: rỗng
    crossed: Vec<Crossed>,
}

impl Nests {
    fn new(b: &Body) -> Self {
        Nests {
            loops: b
                .loops
                .iter()
                .map(|l| (l.head, natural_loop(b, l.head)))
                .collect(),
            origin: (0..b.blocks.len()).map(|i| BasicBlock(i as u32)).collect(),
            crossed: vec![Crossed::new(); b.blocks.len()],
        }
    }

    /// Nhảy về `x` (khối đã có) có đi vào giữa một vòng mà chuỗi đã chép đầu vòng không.
    fn enters_mid_loop(&self, x: BasicBlock, crossed: &Crossed) -> bool {
        let o = self.origin[x.index()];
        crossed
            .iter()
            .any(|h| o != *h && self.loops.get(h).is_none_or(|l| l.contains(&o)))
    }
}

struct Loop<'a> {
    b: &'a Body,
    head: BasicBlock,
    inside: BTreeSet<BasicBlock>,
    exposed: &'a BTreeSet<Local>,
    nests: &'a Nests,
    added: Vec<BlockData>,
    /// (gốc, đầu vòng đã đi qua) của từng khối trong `added`
    added_from: Vec<(BasicBlock, Crossed)>,
    first: usize,
    memo: BTreeMap<(BasicBlock, bool, Known, Crossed), BasicBlock>,
    open: BTreeSet<(BasicBlock, bool, Known, Crossed)>,
}

impl Loop<'_> {
    fn knows_a_flag(&self, known: &Known) -> bool {
        known
            .keys()
            .any(|l| matches!(self.b.locals[l.index()].kind, LocalKind::User { .. }))
    }

    /// Đích mới cho cạnh tới `x` khi biết `known`; `None` = không chép được.
    fn copy(
        &mut self,
        x: BasicBlock,
        mut passed: bool,
        known: &Known,
        crossed: &Crossed,
    ) -> Option<BasicBlock> {
        if !self.inside.contains(&x) {
            return (!self.nests.enters_mid_loop(x, crossed)).then_some(x);
        }
        if x == self.head {
            if passed {
                return None;
            }
            passed = true;
        }
        if !self.knows_a_flag(known) {
            return (!passed && !self.nests.enters_mid_loop(x, crossed)).then_some(x);
        }
        let key = (x, passed, known.clone(), crossed.clone());
        if let Some(&done) = self.memo.get(&key) {
            return Some(done);
        }
        // `open` là độ sâu đệ quy: khối chỉ vào `added` khi quay về, nên phải chặn cả chuỗi đang đi (chuỗi trạng thái cờ có thể dài 2^k)
        if self.added.len() >= MAX_BLOCKS
            || self.open.len() >= MAX_BLOCKS
            || !self.open.insert(key.clone())
        {
            return None;
        }
        let b = self.b;
        let origin = self.nests.origin[x.index()];
        let mut here = crossed.clone();
        if x != self.head && self.nests.loops.contains_key(&origin) {
            here.insert(origin);
        }
        let mut data = b.blocks[x.index()].clone();
        let mut known = known.clone();
        run(&data, &mut known, self.exposed);
        if let Some(t) = &mut data.terminator {
            if let TerminatorKind::SwitchInt {
                discr,
                targets,
                otherwise,
            } = &t.kind
                && let Some(v) = value(discr, &known)
            {
                let to = targets
                    .iter()
                    .find(|(k, _)| *k == u128::from(v))
                    .map_or(*otherwise, |(_, to)| *to);
                t.kind = TerminatorKind::Goto(to);
            }
            if let TerminatorKind::Call { dest, .. } = &t.kind {
                known.remove(&dest.local);
            }
            let mut map = BTreeMap::new();
            for s in t.kind.successors() {
                map.insert(s, self.copy(s, passed, &known, &here)?);
            }
            crate::split::retarget(&mut t.kind, &map);
        }
        self.open.remove(&key);
        let id = BasicBlock((self.first + self.added.len()) as u32);
        self.added.push(data);
        self.added_from.push((origin, here));
        self.memo.insert(key, id);
        Some(id)
    }
}

/// Các khối tới được từ khối vào mà không đi qua `cut`.
fn reachable(b: &Body, cut: BasicBlock) -> BTreeSet<BasicBlock> {
    let mut seen = BTreeSet::new();
    let mut stack = vec![BasicBlock(0)];
    while let Some(x) = stack.pop() {
        if x != cut
            && seen.insert(x)
            && let Some(t) = &b.blocks[x.index()].terminator
        {
            stack.extend(t.kind.successors());
        }
    }
    seen
}

/// Vòng tự nhiên của `head`: đầu vòng và mọi khối tới được cạnh lùi mà không qua đầu vòng.
fn natural_loop(b: &Body, head: BasicBlock) -> BTreeSet<BasicBlock> {
    let mut preds: Vec<Vec<BasicBlock>> = vec![Vec::new(); b.blocks.len()];
    for (i, data) in b.blocks.iter().enumerate() {
        if let Some(t) = &data.terminator {
            for s in t.kind.successors() {
                preds[s.index()].push(BasicBlock(i as u32));
            }
        }
    }
    let outside = reachable(b, head);
    let mut inside = BTreeSet::from([head]);
    let mut stack: Vec<BasicBlock> = preds[head.index()]
        .iter()
        .copied()
        .filter(|p| !outside.contains(p))
        .collect();
    while let Some(x) = stack.pop() {
        if inside.insert(x) {
            stack.extend(preds[x.index()].iter().copied());
        }
    }
    inside
}

/// Biến bị mượn `&!`: giá trị có thể đổi mà không qua phép gán tên nó.
fn exposed(b: &Body) -> BTreeSet<Local> {
    b.blocks
        .iter()
        .flat_map(|bb| &bb.statements)
        .filter_map(|st| match &st.kind {
            StatementKind::Assign(_, Rvalue::Ref(_, BorrowKind::Unique, p)) => Some(p.local),
            _ => None,
        })
        .collect()
}

/// Thân mới với mọi đường đặt cờ rời vòng được chép ra ngoài vòng, và các đầu vòng đã đổi; `None` khi không đổi gì.
pub(crate) fn leave_by_flag(b: &Body) -> Option<(Body, BTreeSet<u32>)> {
    let exposed = exposed(b);
    let mut out = b.clone();
    let mut heads = BTreeSet::new();
    let mut nests = Nests::new(b);
    for head in b.loops.iter().map(|l| l.head) {
        // đọc `out`: bản chép của vòng trước đã nằm trong đó
        let base = out.clone();
        let inside = natural_loop(&base, head);
        let mut used = 0;
        for &from in &inside {
            let data = &base.blocks[from.index()];
            let Some(t) = &data.terminator else { continue };
            let mut known = Known::new();
            run(data, &mut known, &exposed);
            if let TerminatorKind::Call { dest, .. } = &t.kind {
                known.remove(&dest.local);
            }
            let mut map = BTreeMap::new();
            for s in t.kind.successors() {
                let mut l = Loop {
                    b: &base,
                    head,
                    inside: inside.clone(),
                    exposed: &exposed,
                    nests: &nests,
                    added: Vec::new(),
                    added_from: Vec::new(),
                    first: out.blocks.len(),
                    memo: BTreeMap::new(),
                    open: BTreeSet::new(),
                };
                if !l.inside.contains(&s) || !l.knows_a_flag(&known) {
                    continue;
                }
                let before = nests.crossed[from.index()].clone();
                let Some(to) = l.copy(s, false, &known, &before) else {
                    continue;
                };
                // chỉ giữ khi bản chép đi qua được đầu vòng
                if !l.memo.keys().any(|k| k.1) || used + l.added.len() > MAX_TOTAL {
                    continue;
                }
                used += l.added.len();
                out.blocks.append(&mut l.added);
                let added_from = std::mem::take(&mut l.added_from);
                map.insert(s, to);
                heads.insert(head.0);
                for (origin, crossed) in added_from {
                    nests.origin.push(origin);
                    nests.crossed.push(crossed);
                }
            }
            if let Some(t) = &mut out.blocks[from.index()].terminator {
                crate::split::retarget(&mut t.kind, &map);
            }
        }
    }
    (!heads.is_empty()).then_some((out, heads))
}
