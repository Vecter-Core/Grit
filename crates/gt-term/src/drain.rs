//! ADR-M8-32 (FB-DRAIN-1): vòng `⟳ c { … }` rút một `Vec` cho tới khi rỗng. Độ dài `Vec` không có biến trong M7/M8, nên luật này là một
//! phân tích riêng trên MIR, chỉ trả lời một câu: MỌI đường từ đầu vòng về đầu vòng có làm độ dài của một `Vec` `v` giảm hẳn không?
//! Có thì `v.len()` (một `usize`) là biến thể của vòng. Không tin tên hàm: phương thức được gọi (kể cả `pop` của std) được kiểm lại từ
//! THÂN của nó bằng đúng phân tích này. Chỉ tin năm hàm của prelude (`len`, `truncate`, `reserve`, `as_slice`, `as_mut_slice`): chúng
//! không bao giờ làm `Vec` dài ra. Mọi thứ không nhận ra ⇒ từ chối.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use gt_ast::NodeId;
use gt_mir::{
    AggregateKind, BasicBlock, BinOp, Body, BorrowKind, Callee, Const, Local, Operand, Place,
    PlaceElem, Rvalue, StatementKind, TerminatorKind, UnOp,
};
use gt_types::{Ty, TypesOutput};

/// Điều biết được về giá trị của một local, tính theo độ dài HIỆN TẠI của `v`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fact {
    /// `= v.len()`
    Len,
    /// `< v.len()` (kết quả `v.len() - k`, `k ≥ 1`, sau check tràn)
    Below,
    /// cặp `(v.len() - k, tràn?)` chưa qua check: nếu tràn thì số trong cặp LỚN hơn `len`
    BelowPair,
    /// cặp đó sau `Assert` không tràn
    BelowChecked,
    /// số biến thể của enum trong local này (kết quả `Discriminant`)
    TagOf(Local),
    /// đúng ⇔ (`v` rỗng) == `bool`
    IsEmpty(bool),
    /// đúng ⇒ `v` không rỗng
    TrueMeansNonEmpty,
    /// sai ⇒ `v` không rỗng
    FalseMeansNonEmpty,
    /// `&v`
    Shared,
    /// `&!v`
    Unique,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct State {
    /// `v` đã ngắn hẳn đi so với điểm bắt đầu
    less: bool,
    nonempty: bool,
    /// đã ngắn hẳn đi, HOẶC lúc bắt đầu đã rỗng. Không `Vec` nào dài ra ở đây nên đúng rồi thì đúng mãi; giao phải theo riêng cờ này
    /// (hai nhánh `None`/`Some` của `pop` gộp trước `Return`)
    done: bool,
    facts: BTreeMap<Local, Fact>,
    /// `l ↦ S`: nếu `v` CHƯA ngắn đi thì biến thể của `l` nằm trong `S`. Tức là thấy `l` mang biến thể ngoài `S` thì `v` đã ngắn (`pop` trả
    /// `Some`). Không có khoá = không biết gì. Vô nghĩa (đúng hiển nhiên) khi `less`
    tags: BTreeMap<Local, BTreeSet<u32>>,
}

impl State {
    fn meet(&mut self, o: &State) -> bool {
        let before = self.clone();
        // bên đã `less` không ràng buộc gì về biến thể
        match (self.less, o.less) {
            (true, false) => self.tags = o.tags.clone(),
            (false, false) => {
                self.tags.retain(|l, set| {
                    o.tags.get(l).is_some_and(|other| {
                        set.extend(other);
                        true
                    })
                });
            }
            (_, true) => {}
        }
        self.less &= o.less;
        self.nonempty &= o.nonempty;
        self.done &= o.done;
        self.facts.retain(|l, f| o.facts.get(l) == Some(f));
        *self != before
    }

    fn changed_len(&mut self) {
        self.nonempty = false;
        // local nào trỏ tới `v` thì không đổi theo độ dài
        self.facts
            .retain(|_, f| matches!(f, Fact::Shared | Fact::Unique));
    }
}

/// Tóm tắt một phương thức nhận `v` làm đối số đầu, suy từ thân của nó.
#[derive(Clone, Debug)]
pub(crate) struct Summary {
    /// mọi đường trả về: `v` ngắn hẳn đi, hoặc `v` rỗng
    shrinks: bool,
    /// có thể đổi độ dài (chỉ có thể làm ngắn)
    changes: bool,
    /// điều biết về giá trị trả về
    result: Option<Fact>,
    /// `Some(S)`: nếu lời gọi không làm `v` ngắn đi thì biến thể trả về nằm trong `S`
    keeps: Option<BTreeSet<u32>>,
}

#[derive(Default)]
struct Flow {
    /// trạng thái trên mỗi cạnh lùi (theo khối nguồn), giao qua các lượt
    back: BTreeMap<usize, State>,
    /// trạng thái tại `Return`, theo khối, ghi đè bằng lượt sau (yếu hơn)
    returns: BTreeMap<usize, State>,
    changes: bool,
}

pub(crate) struct Drains<'a> {
    pub(crate) t: &'a TypesOutput,
    pub(crate) keys: &'a BTreeMap<NodeId, String>,
    pub(crate) bodies: BTreeMap<NodeId, &'a Body>,
    /// tóm tắt đã suy; `None` trong lúc đang suy (đệ quy ⇒ không có tóm tắt)
    pub(crate) memo: RefCell<BTreeMap<NodeId, Option<Summary>>>,
}

/// Số tầng phương thức gọi nhau tối đa được suy tóm tắt (chặn đệ quy sâu trên ngăn xếp).
const MAX_SUMMARY_DEPTH: u32 = 16;

/// `v`: một chỗ kiểu `Vec` đi từ local gốc chỉ qua `*` và trường (không chỉ số: chỉ số đổi giữa hai lượt thì là `Vec` khác).
#[derive(Clone, PartialEq, Eq)]
struct Vector {
    local: Local,
    path: Vec<PlaceElem>,
}

impl Vector {
    fn is(&self, p: &Place) -> bool {
        p.local == self.local && p.projection == self.path
    }

    /// `p` chứa `v` hoặc nằm trong `v` (trường khác của cùng struct thì không).
    fn overlaps(&self, p: &Place) -> bool {
        p.local == self.local && p.projection.iter().zip(&self.path).all(|(a, b)| a == b)
    }
}

fn is_vec(t: &TypesOutput, ty: &Ty) -> bool {
    matches!(ty, Ty::Adt(def, _) if t.defs().get(def.index()).is_some_and(|d| d.path == "$prelude::Vec"))
}

fn vector_of(t: &TypesOutput, b: &Body, p: &Place) -> Option<Vector> {
    let mut ty = &b.locals.get(p.local.index())?.ty;
    for elem in &p.projection {
        ty = match (elem, ty) {
            (PlaceElem::Deref, Ty::Ref(true, inner)) => inner,
            (PlaceElem::Field(_, field), _) => field,
            _ => return None,
        };
    }
    is_vec(t, ty).then(|| Vector {
        local: p.local,
        path: p.projection.clone(),
    })
}

/// `*self` của một phương thức.
fn pointee(local: Local) -> Vector {
    Vector {
        local,
        path: vec![PlaceElem::Deref],
    }
}

fn whole(o: &Operand) -> Option<Local> {
    match o {
        Operand::Copy(p) | Operand::Move(p) if p.projection.is_empty() => Some(p.local),
        _ => None,
    }
}

fn rvalue_operands(rv: &Rvalue) -> Vec<&Operand> {
    match rv {
        Rvalue::Use(o)
        | Rvalue::Repeat(o, _)
        | Rvalue::Cast(o, _)
        | Rvalue::CastFits(o, _)
        | Rvalue::UnaryOp(_, o) => vec![o],
        Rvalue::BinaryOp(_, a, b) | Rvalue::CheckedBinaryOp(_, a, b) => vec![a, b],
        Rvalue::Aggregate(_, os) => os.iter().collect(),
        // `Len`/`Discriminant` chỉ đọc; `Ref` xử lý riêng
        Rvalue::Len(_) | Rvalue::Discriminant(_) | Rvalue::Ref(..) => Vec::new(),
    }
}

/// Điều biết về giá trị `rv` trong trạng thái `s`.
fn value(rv: &Rvalue, s: &State) -> Option<Fact> {
    let fact = |o: &Operand| whole(o).and_then(|l| s.facts.get(&l).copied());
    let int = |o: &Operand| match o {
        Operand::Const(Const::Int { bits, .. }) => Some(*bits),
        _ => None,
    };
    match rv {
        Rvalue::Discriminant(p) if p.projection.is_empty() => Some(Fact::TagOf(p.local)),
        Rvalue::Use(o @ (Operand::Copy(p) | Operand::Move(p))) => match p.projection.as_slice() {
            [] => fact(o),
            [PlaceElem::Field(0, _)] => {
                (s.facts.get(&p.local) == Some(&Fact::BelowChecked)).then_some(Fact::Below)
            }
            _ => None,
        },
        Rvalue::CheckedBinaryOp(BinOp::Sub, a, k) => (fact(a) == Some(Fact::Len)
            && int(k).is_some_and(|k| k >= 1))
        .then_some(Fact::BelowPair),
        Rvalue::UnaryOp(UnOp::Not, o) => match fact(o)? {
            Fact::IsEmpty(p) => Some(Fact::IsEmpty(!p)),
            Fact::TrueMeansNonEmpty => Some(Fact::FalseMeansNonEmpty),
            Fact::FalseMeansNonEmpty => Some(Fact::TrueMeansNonEmpty),
            Fact::Len
            | Fact::Below
            | Fact::BelowPair
            | Fact::BelowChecked
            | Fact::TagOf(_)
            | Fact::Shared
            | Fact::Unique => None,
        },
        Rvalue::BinaryOp(op, a, b) => {
            // đưa về `len ⊙ c`
            let (op, c) = match (fact(a), fact(b)) {
                (Some(Fact::Len), None) => (*op, int(b)?),
                (None, Some(Fact::Len)) => (
                    match op {
                        BinOp::Lt => BinOp::Gt,
                        BinOp::Le => BinOp::Ge,
                        BinOp::Gt => BinOp::Lt,
                        BinOp::Ge => BinOp::Le,
                        o => *o,
                    },
                    int(a)?,
                ),
                _ => return None,
            };
            match op {
                BinOp::Eq | BinOp::Le if c == 0 => Some(Fact::IsEmpty(true)),
                BinOp::Ne | BinOp::Gt if c == 0 => Some(Fact::IsEmpty(false)),
                BinOp::Lt if c == 1 => Some(Fact::IsEmpty(true)),
                BinOp::Ge if c == 1 => Some(Fact::IsEmpty(false)),
                BinOp::Eq if c > 0 => Some(Fact::TrueMeansNonEmpty),
                BinOp::Gt => Some(Fact::TrueMeansNonEmpty),
                BinOp::Ge if c >= 1 => Some(Fact::TrueMeansNonEmpty),
                BinOp::Lt if c >= 1 => Some(Fact::FalseMeansNonEmpty),
                BinOp::Le => Some(Fact::FalseMeansNonEmpty),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Vòng tự nhiên của `head`. Trả `(khối trong vòng, nguồn cạnh lùi)`.
pub(crate) fn natural_loop(
    b: &Body,
    head: BasicBlock,
) -> Option<(BTreeSet<usize>, BTreeSet<usize>)> {
    let succ = |i: usize| -> Option<Vec<usize>> {
        let term = b.blocks.get(i)?.terminator.as_ref()?;
        Some(term.kind.successors().iter().map(|s| s.index()).collect())
    };
    // tới được từ lối vào mà không qua `head` = không bị `head` chủ quản
    let mut outside = BTreeSet::new();
    let mut stack = vec![0usize];
    while let Some(x) = stack.pop() {
        if x != head.index() && outside.insert(x) {
            stack.extend(succ(x)?);
        }
    }
    let mut pred = vec![Vec::new(); b.blocks.len()];
    for i in 0..b.blocks.len() {
        for t in succ(i)? {
            pred.get_mut(t)?.push(i);
        }
    }
    let latches: BTreeSet<usize> = pred
        .get(head.index())?
        .iter()
        .copied()
        .filter(|u| !outside.contains(u))
        .collect();
    let mut region = BTreeSet::from([head.index()]);
    let mut stack: Vec<usize> = latches.iter().copied().collect();
    while let Some(x) = stack.pop() {
        if region.insert(x) {
            stack.extend(pred[x].iter().copied().filter(|p| !outside.contains(p)));
        }
    }
    (!latches.is_empty()).then_some((region, latches))
}

impl<'a> Drains<'a> {
    /// Vòng tại `head` của `b` có rút một trong các `Vec` của `named` (tên trong điều kiện vòng) ở mọi đường quay lại đầu vòng không.
    /// Chỉ xét các `Vec` đó: xét mọi `Vec` bị mượn ghi thì một hàm có nhiều `Vec` và nhiều vòng tốn thời gian bậc hai.
    /// `named = None` (vòng `⟳ { … }`, không có điều kiện): xét các `Vec` bị mượn ghi trong vòng.
    pub(crate) fn loop_drains(
        &self,
        b: &'a Body,
        head: BasicBlock,
        named: Option<&[Local]>,
    ) -> Vec<(Local, Vec<PlaceElem>)> {
        if named.is_some_and(<[Local]>::is_empty) {
            return Vec::new();
        }
        let Some((region, latches)) = natural_loop(b, head) else {
            return Vec::new();
        };
        // mọi `Vec` bị mượn ghi trong vòng; có `named` thì chỉ những chỗ có gốc trong đó
        let mut vectors: Vec<Vector> = Vec::new();
        for st in region
            .iter()
            .filter_map(|i| b.blocks.get(*i))
            .flat_map(|bb| &bb.statements)
        {
            if let StatementKind::Assign(_, Rvalue::Ref(_, BorrowKind::Unique, p)) = &st.kind
                && named.is_none_or(|n| n.contains(&p.local))
                && let Some(v) = vector_of(self.t, b, p)
                && !vectors.contains(&v)
            {
                vectors.push(v);
            }
        }
        vectors
            .into_iter()
            .filter(|v| {
                self.run(b, v, head, Some(&region), 0).is_some_and(|flow| {
                    latches
                        .iter()
                        .all(|u| flow.back.get(u).is_some_and(|s| s.less))
                })
            })
            .map(|v| (v.local, v.path))
            .collect()
    }

    fn summary(&self, node: NodeId, depth: u32) -> Option<Summary> {
        if let Some(known) = self.memo.borrow().get(&node) {
            return known.clone();
        }
        let b = *self.bodies.get(&node)?;
        if b.arg_count < 1 || depth >= MAX_SUMMARY_DEPTH {
            return None;
        }
        self.memo.borrow_mut().insert(node, None);
        // `&self` (`is_empty`) hay `&!self` (`pop`): cả hai đều là `*self`
        let out = b
            .locals
            .get(1)
            .filter(|d| matches!(&d.ty, Ty::Ref(_, inner) if is_vec(self.t, inner)))
            .map(|_| pointee(Local(1)))
            .and_then(|v| {
                let flow = self.run(b, &v, BasicBlock(0), None, depth + 1)?;
                let mut returns = flow.returns.values();
                let first = returns.next();
                let mut result = first.and_then(|s| s.facts.get(&Local(0)).copied());
                let mut shrinks = first.is_none_or(|s| s.done);
                let keeps = flow.returns.values().filter(|s| !s.less).try_fold(
                    BTreeSet::new(),
                    |mut all, s| {
                        all.extend(s.tags.get(&Local(0))?);
                        Some(all)
                    },
                );
                for s in returns {
                    shrinks &= s.done;
                    result = result.filter(|f| s.facts.get(&Local(0)) == Some(f));
                }
                Some(Summary {
                    shrinks,
                    changes: flow.changes,
                    result,
                    keeps,
                })
            });
        self.memo.borrow_mut().insert(node, out.clone());
        out
    }

    /// Phân tích xuôi từ `entry`, chỉ trong `region` nếu có. `None` = gặp chỗ dùng `v` không nhận ra.
    fn run(
        &self,
        b: &'a Body,
        v: &Vector,
        entry: BasicBlock,
        region: Option<&BTreeSet<usize>>,
        depth: u32,
    ) -> Option<Flow> {
        let inside = |i: usize| region.is_none_or(|r| r.contains(&i));
        // temp giữ `&!v`: chỉ được làm đối số đầu của lời gọi đã kiểm
        let mut refs = BTreeSet::new();
        for (i, bb) in b.blocks.iter().enumerate() {
            for st in &bb.statements {
                if inside(i)
                    && let StatementKind::Assign(dst, Rvalue::Ref(_, BorrowKind::Unique, p)) =
                        &st.kind
                    && v.is(p)
                {
                    if !dst.projection.is_empty() {
                        return None;
                    }
                    refs.insert(dst.local);
                }
            }
        }
        let touches = |p: &Place| v.overlaps(p) || refs.contains(&p.local);
        let uses = |o: &Operand| matches!(o, Operand::Copy(p) | Operand::Move(p) if touches(p));

        let mut at: Vec<Option<State>> = vec![None; b.blocks.len()];
        *at.get_mut(entry.index())? = Some(State::default());
        let mut work = vec![entry];
        let mut flow = Flow::default();
        while let Some(x) = work.pop() {
            let mut s = at[x.index()].clone()?;
            let bb = &b.blocks[x.index()];
            for st in &bb.statements {
                match &st.kind {
                    StatementKind::Assign(dst, rv) => {
                        if let Rvalue::Ref(_, kind, p) = rv {
                            if matches!(kind, BorrowKind::Unique) {
                                if v.is(p) {
                                    s.facts.insert(dst.local, Fact::Unique);
                                    s.tags.remove(&dst.local);
                                    continue;
                                }
                                if touches(p) {
                                    return None;
                                }
                                // `&!n` của một số đang nhớ: quên nó đi
                                s.facts.remove(&p.local);
                                // ghi được qua tham chiếu: biến thể có thể đổi
                                s.tags.remove(&p.local);
                            }
                            // mượn chia sẻ không đổi được độ dài
                            if touches(dst) {
                                return None;
                            }
                            s.facts.remove(&dst.local);
                            s.tags.remove(&dst.local);
                            if matches!(kind, BorrowKind::Shared)
                                && dst.projection.is_empty()
                                && v.is(p)
                            {
                                s.facts.insert(dst.local, Fact::Shared);
                            }
                            continue;
                        }
                        if touches(dst) || rvalue_operands(rv).into_iter().any(uses) {
                            return None;
                        }
                        let fact = if dst.projection.is_empty() {
                            value(rv, &s)
                        } else {
                            None
                        };
                        let tag = if !dst.projection.is_empty() {
                            None
                        } else {
                            match rv {
                                Rvalue::Aggregate(AggregateKind::Adt(_, variant, _), _) => {
                                    Some(BTreeSet::from([*variant]))
                                }
                                Rvalue::Use(o) => whole(o).and_then(|l| s.tags.get(&l).cloned()),
                                _ => None,
                            }
                        };
                        s.facts.remove(&dst.local);
                        s.tags.remove(&dst.local);
                        if let Some(f) = fact {
                            s.facts.insert(dst.local, f);
                        }
                        if let Some(set) = tag {
                            s.tags.insert(dst.local, set);
                        }
                    }
                    StatementKind::Wipe(p) => {
                        if touches(p) {
                            return None;
                        }
                        s.facts.remove(&p.local);
                        s.tags.remove(&p.local);
                    }
                    StatementKind::StorageLive(l) | StatementKind::StorageDead(l) => {
                        s.facts.remove(l);
                        s.tags.remove(l);
                    }
                    StatementKind::FakeRead(..) | StatementKind::Nop => {}
                }
            }
            let term = bb.terminator.as_ref()?;
            let mut next: Vec<(BasicBlock, State)> = Vec::new();
            match &term.kind {
                TerminatorKind::Goto(t) => next.push((*t, s)),
                TerminatorKind::Return => {
                    flow.returns.insert(x.index(), s);
                }
                TerminatorKind::Unreachable => {}
                TerminatorKind::Drop { place, target } => {
                    // thả `v` (hay `*self`) là chỗ dùng không nhận ra
                    if place.local == v.local {
                        return None;
                    }
                    next.push((*target, s));
                }
                TerminatorKind::Assert {
                    cond,
                    expected,
                    target,
                    ..
                } => {
                    if uses(cond) {
                        return None;
                    }
                    if let Operand::Copy(p) | Operand::Move(p) = cond
                        && !expected
                        && matches!(p.projection.as_slice(), [PlaceElem::Field(1, _)])
                        && s.facts.get(&p.local) == Some(&Fact::BelowPair)
                    {
                        s.facts.insert(p.local, Fact::BelowChecked);
                    }
                    next.push((*target, s));
                }
                TerminatorKind::SwitchInt {
                    discr,
                    targets,
                    otherwise,
                } => {
                    if uses(discr) {
                        return None;
                    }
                    let fact = whole(discr).and_then(|l| s.facts.get(&l).copied());
                    let zero = targets.iter().any(|(v, _)| *v == 0);
                    let one = targets.iter().any(|(v, _)| *v == 1);
                    for (val, t) in targets
                        .iter()
                        .map(|(val, t)| (Some(*val), *t))
                        .chain([(None, *otherwise)])
                    {
                        let mut s = s.clone();
                        let truth = match val {
                            Some(0) => Some(false),
                            Some(1) => Some(true),
                            None if zero && !one => Some(true),
                            None if one && !zero => Some(false),
                            _ => None,
                        };
                        if let Some(Fact::TagOf(l)) = fact
                            && let Some(keep) = s.tags.get(&l)
                        {
                            // cạnh này chỉ đi khi biến thể nằm ngoài `keep` ⇒ `v` đã ngắn
                            let outside = match val {
                                Some(x) => !keep.iter().any(|k| u128::from(*k) == x),
                                None => keep
                                    .iter()
                                    .all(|k| targets.iter().any(|(x, _)| *x == u128::from(*k))),
                            };
                            s.less |= outside;
                            s.done |= outside;
                        }
                        match (fact, truth) {
                            (Some(Fact::IsEmpty(pol)), Some(tr)) => {
                                s.done |= tr == pol;
                                s.nonempty |= tr != pol;
                            }
                            (Some(Fact::TrueMeansNonEmpty), Some(true))
                            | (Some(Fact::FalseMeansNonEmpty), Some(false)) => s.nonempty = true,
                            _ => {}
                        }
                        next.push((t, s));
                    }
                }
                TerminatorKind::Call {
                    callee,
                    args,
                    dest,
                    target,
                    ..
                } => {
                    if touches(dest) {
                        return None;
                    }
                    let first = args.first().and_then(whole);
                    // theo luồng, không theo phép gán: `r` có thể được ghi từ đích lời gọi hay qua `&!r` (FB-DRAIN-2)
                    let held = first.and_then(|l| s.facts.get(&l).copied());
                    let mutable = held == Some(Fact::Unique);
                    let shared = held == Some(Fact::Shared);
                    if args.iter().skip(usize::from(mutable)).any(uses) {
                        return None;
                    }
                    let mut result = None;
                    let mut keeps = None;
                    if mutable || shared {
                        let Callee::Fn { node, .. } = callee else {
                            return None;
                        };
                        let key = self.keys.get(node)?;
                        let prelude = key.starts_with("$prelude::Vec<")
                            && self.t.file_name(*node) == "<prelude>";
                        if prelude {
                            match key.rsplit("::").next()? {
                                "len" => result = Some(Fact::Len),
                                "as_slice" | "as_mut_slice" | "reserve" => {}
                                "truncate" => {
                                    let arg = args.get(1)?;
                                    let below = whole(arg)
                                        .is_some_and(|l| s.facts.get(&l) == Some(&Fact::Below))
                                        || (matches!(
                                            arg,
                                            Operand::Const(Const::Int { bits: 0, .. })
                                        ) && s.nonempty);
                                    s.less |= below;
                                    s.done |= below;
                                    s.changed_len();
                                    flow.changes = true;
                                }
                                _ => return None,
                            }
                        } else if let Some(sum) = self.summary(*node, depth) {
                            result = sum.result;
                            keeps = sum.keeps.filter(|_| mutable);
                            if mutable && sum.changes {
                                // tóm tắt nói: sau lời gọi ngắn hơn, hoặc trước lời gọi đã rỗng
                                s.less |= sum.shrinks && s.nonempty;
                                s.done |= sum.shrinks;
                                s.changed_len();
                                flow.changes = true;
                                result = None;
                            }
                        } else if mutable {
                            return None;
                        }
                        // mượn chia sẻ tới hàm không kiểm được: không đổi độ dài, chỉ không biết gì về kết quả
                    }
                    if let Some(t) = target {
                        s.tags.remove(&dest.local);
                        if dest.projection.is_empty()
                            && let Some(keep) = keeps
                        {
                            s.tags.insert(dest.local, keep);
                        }
                        s.facts.remove(&dest.local);
                        if dest.projection.is_empty()
                            && let Some(f) = result
                        {
                            s.facts.insert(dest.local, f);
                        }
                        next.push((*t, s));
                    }
                }
            }
            for (t, s) in next {
                if !inside(t.index()) {
                    continue;
                }
                if region.is_some() && t == entry {
                    flow.back
                        .entry(x.index())
                        .and_modify(|old| {
                            old.meet(&s);
                        })
                        .or_insert(s);
                    continue;
                }
                let slot = at.get_mut(t.index())?;
                let changed = match slot {
                    Some(old) => old.meet(&s),
                    None => {
                        *slot = Some(s);
                        true
                    }
                };
                if changed {
                    work.push(t);
                }
            }
        }
        Some(flow)
    }
}
