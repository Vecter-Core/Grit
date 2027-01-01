//! Bộ soát các phép viết lại chép khối (ADR-M8-14, 25, 28). Nó KHÔNG tin mã viết lại và không gọi hàm nào của mã đó: chỉ nhìn thân trước
//! và thân sau, rồi trả các đầu vòng mà phán quyết đọc trên thân sau dùng được. gt-term chỉ đọc phán quyết của các đầu đó, nên bộ soát chỉ có
//! thể làm từ chối thêm.
//!
//! Hai điều được kiểm.
//! 1. Mô phỏng: đi song song từ khối vào. Mỗi khối mới ứng với đúng một khối cũ, câu lệnh và lệnh kết thúc giống nhau, cạnh đi tới bản chép
//!    của đúng đích cũ. Được phép: tạm đổi sang biến mới cùng khai báo (khi mọi chỗ đọc đều thấy giá trị ghi trên cùng đường đó), và
//!    `SwitchInt` thành `Goto` khi bộ soát tự biết giá trị cờ.
//! 2. Bằng chứng dừng chuyển được về thân cũ. Với mỗi đầu vòng `h`, gọi `R` là các khối mới có gốc trong vòng `h` cũ: (a) bỏ `h`, mọi chu
//!    trình còn lại trong `R` nằm trọn trong một vòng con; (b) mọi cạnh `u → h` mà `h` tới được `u` trong `R` thì `h` thống trị `u`, tức M7
//!    coi nó là cạnh lùi và đòi biến thể giảm ở đó.

use gt_mir::{
    AssertKind, Body, BorrowKind, Callee, Const, Local, LocalKind, Operand, Place, PlaceElem,
    Rvalue, Statement, StatementKind, TerminatorKind, UnOp,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Trần số lần thăm cặp khối, tính trên mỗi khối mới.
const VISITS_PER_BLOCK: usize = 16;

/// Điều biết được tại một điểm của hai lượt chạy song song.
#[derive(Clone, PartialEq, Default)]
struct State {
    /// biến cũ → biến mới đang giữ giá trị của nó; `None` = không còn biến nào chắc chắn giữ. Vắng = chính nó.
    held: BTreeMap<Local, Option<Local>>,
    /// biến `bool` (cũ) đã biết giá trị
    known: BTreeMap<Local, bool>,
}

struct Check<'a> {
    old: &'a Body,
    new: &'a Body,
    /// biến (cũ) từng bị mượn: tham chiếu trỏ thẳng vào nó nên không được đổi tên, và mượn `&!` thì không theo dõi giá trị
    borrowed: BTreeSet<Local>,
    exposed: BTreeSet<Local>,
}

impl Check<'_> {
    fn held(&self, s: &State, l: Local) -> Option<Local> {
        s.held.get(&l).copied().unwrap_or(Some(l))
    }

    fn read_local(&self, s: &State, old: Local, new: Local) -> bool {
        self.held(s, old) == Some(new)
    }

    fn read(&self, s: &State, old: &Place, new: &Place) -> bool {
        self.read_local(s, old.local, new.local)
            && old.projection.len() == new.projection.len()
            && old
                .projection
                .iter()
                .zip(&new.projection)
                .all(|(a, b)| match (a, b) {
                    (PlaceElem::Index(x), PlaceElem::Index(y)) => self.read_local(s, *x, *y),
                    (
                        PlaceElem::Subslice { from: a, to: b },
                        PlaceElem::Subslice { from: c, to: d },
                    ) => {
                        self.read_local(s, *a, *c)
                            && match (b, d) {
                                (Some(b), Some(d)) => self.read_local(s, *b, *d),
                                (None, None) => true,
                                _ => false,
                            }
                    }
                    _ => a == b,
                })
    }

    /// `new` thay được `old`: cùng biến, hoặc một tạm mới khai báo y như tạm cũ và không tạm nào bị mượn.
    fn may_stand_for(&self, old: Local, new: Local) -> bool {
        if old == new {
            return true;
        }
        let decl = &self.old.locals[old.index()];
        new.index() >= self.old.locals.len()
            && matches!(decl.kind, LocalKind::Temp)
            && !self.borrowed.contains(&old)
            && self.new.locals.get(new.index()) == Some(decl)
    }

    fn write_local(&self, s: &mut State, old: Local, new: Local) -> bool {
        if !self.may_stand_for(old, new) {
            return false;
        }
        // biến mới vừa bị ghi: ai khác đang trông vào nó thì mất
        for i in 0..self.old.locals.len() {
            let l = Local(i as u32);
            if l != old && self.held(s, l) == Some(new) {
                s.held.insert(l, None);
            }
        }
        if old == new {
            s.held.remove(&old);
        } else {
            s.held.insert(old, Some(new));
        }
        s.known.remove(&old);
        true
    }

    fn write(&self, s: &mut State, old: &Place, new: &Place) -> bool {
        if old.projection.is_empty() && new.projection.is_empty() {
            return self.write_local(s, old.local, new.local);
        }
        // ghi một phần: phần còn lại được giữ nguyên, nên trước đó hai bên phải đang giữ cùng giá trị
        let same = self.read(s, old, new);
        s.known.remove(&old.local);
        same
    }

    fn operand(&self, s: &State, old: &Operand, new: &Operand) -> bool {
        match (old, new) {
            (Operand::Copy(a), Operand::Copy(b)) | (Operand::Move(a), Operand::Move(b)) => {
                self.read(s, a, b)
            }
            (Operand::Const(a), Operand::Const(b)) => a == b,
            _ => false,
        }
    }

    fn operands(&self, s: &State, old: &[Operand], new: &[Operand]) -> bool {
        old.len() == new.len() && old.iter().zip(new).all(|(a, b)| self.operand(s, a, b))
    }

    fn rvalue(&self, s: &State, old: &Rvalue, new: &Rvalue) -> bool {
        use Rvalue as R;
        match (old, new) {
            (R::Use(a), R::Use(b)) => self.operand(s, a, b),
            (R::Repeat(a, n), R::Repeat(b, m)) => n == m && self.operand(s, a, b),
            (R::Cast(a, t), R::Cast(b, u)) => t == u && self.operand(s, a, b),
            (R::CastFits(a, t), R::CastFits(b, u)) => t == u && self.operand(s, a, b),
            (R::UnaryOp(o, a), R::UnaryOp(p, b)) => o == p && self.operand(s, a, b),
            (R::BinaryOp(o, a, c), R::BinaryOp(p, b, d))
            | (R::CheckedBinaryOp(o, a, c), R::CheckedBinaryOp(p, b, d)) => {
                o == p && self.operand(s, a, b) && self.operand(s, c, d)
            }
            (R::Ref(i, k, a), R::Ref(j, l, b)) => i == j && k == l && self.read(s, a, b),
            (R::Len(a), R::Len(b)) | (R::Discriminant(a), R::Discriminant(b)) => self.read(s, a, b),
            (R::Aggregate(k, a), R::Aggregate(l, b)) => k == l && self.operands(s, a, b),
            _ => false,
        }
    }

    fn value(&self, s: &State, o: &Operand) -> Option<bool> {
        match o {
            Operand::Const(Const::Bool(v)) => Some(*v),
            Operand::Copy(p) | Operand::Move(p) if p.projection.is_empty() => {
                s.known.get(&p.local).copied()
            }
            _ => None,
        }
    }

    fn statement(&self, s: &mut State, old: &Statement, new: &Statement) -> bool {
        use StatementKind as K;
        match (&old.kind, &new.kind) {
            (K::Assign(p, a), K::Assign(q, b)) => {
                if !self.rvalue(s, a, b) {
                    return false;
                }
                let value = match a {
                    Rvalue::Use(o) => self.value(s, o),
                    Rvalue::UnaryOp(UnOp::Not, o) => self.value(s, o).map(|v| !v),
                    _ => None,
                };
                if !self.write(s, p, q) {
                    return false;
                }
                if let Some(v) = value
                    && p.projection.is_empty()
                    && !self.exposed.contains(&p.local)
                {
                    s.known.insert(p.local, v);
                }
                true
            }
            (K::StorageLive(a), K::StorageLive(b)) | (K::StorageDead(a), K::StorageDead(b)) => {
                self.write_local(s, *a, *b)
            }
            (K::FakeRead(c, a), K::FakeRead(d, b)) => c == d && self.read(s, a, b),
            (K::Wipe(a), K::Wipe(b)) => self.write(s, a, b),
            (K::Nop, K::Nop) => true,
            _ => false,
        }
    }

    /// Lệnh kết thúc khớp ⇒ các cặp (đích mới, đích cũ) cần soát tiếp.
    fn terminator(
        &self,
        s: &mut State,
        old: &TerminatorKind,
        new: &TerminatorKind,
    ) -> Option<Vec<(usize, usize)>> {
        use TerminatorKind as T;
        let pair = |n: &gt_mir::BasicBlock, o: &gt_mir::BasicBlock| (n.index(), o.index());
        match (old, new) {
            (T::Goto(a), T::Goto(b)) => Some(vec![pair(b, a)]),
            (T::Return, T::Return) => self.read_local(s, Local(0), Local(0)).then(Vec::new),
            (T::Unreachable, T::Unreachable) => Some(Vec::new()),
            (
                T::SwitchInt {
                    discr: a,
                    targets: x,
                    otherwise: y,
                },
                T::SwitchInt {
                    discr: b,
                    targets: z,
                    otherwise: w,
                },
            ) => {
                if !self.operand(s, a, b)
                    || x.len() != z.len()
                    || x.iter().zip(z).any(|(i, j)| i.0 != j.0)
                {
                    return None;
                }
                let mut next: Vec<_> = x.iter().zip(z).map(|(i, j)| pair(&j.1, &i.1)).collect();
                next.push(pair(w, y));
                Some(next)
            }
            // cờ đã biết: thân mới nhảy thẳng tới nhánh đó
            (
                T::SwitchInt {
                    discr,
                    targets,
                    otherwise,
                },
                T::Goto(b),
            ) => {
                let v = u128::from(self.value(s, discr)?);
                let to = targets
                    .iter()
                    .find(|(k, _)| *k == v)
                    .map_or(otherwise, |(_, to)| to);
                Some(vec![pair(b, to)])
            }
            (
                T::Drop {
                    place: a,
                    target: x,
                    ..
                },
                T::Drop {
                    place: b,
                    target: y,
                    ..
                },
            ) => self.read(s, a, b).then(|| vec![pair(y, x)]),
            (
                T::Call {
                    callee: c,
                    args: a,
                    dest: p,
                    target: x,
                    ..
                },
                T::Call {
                    callee: d,
                    args: b,
                    dest: q,
                    target: y,
                    ..
                },
            ) => {
                let same = match (c, d) {
                    (Callee::Value(a), Callee::Value(b)) => self.operand(s, a, b),
                    _ => c == d,
                };
                if !same || !self.operands(s, a, b) || !self.write(s, p, q) {
                    return None;
                }
                match (x, y) {
                    (Some(x), Some(y)) => Some(vec![pair(y, x)]),
                    (None, None) => Some(Vec::new()),
                    _ => None,
                }
            }
            (
                T::Assert {
                    cond: a,
                    expected: e,
                    kind: k,
                    target: x,
                },
                T::Assert {
                    cond: b,
                    expected: f,
                    kind: l,
                    target: y,
                },
            ) => (e == f && self.operand(s, a, b) && self.assert_kind(s, k, l))
                .then(|| vec![pair(y, x)]),
            _ => None,
        }
    }

    fn assert_kind(&self, s: &State, old: &AssertKind, new: &AssertKind) -> bool {
        use AssertKind as A;
        match (old, new) {
            (A::Overflow(o, a, c), A::Overflow(p, b, d)) => {
                o == p && self.operand(s, a, b) && self.operand(s, c, d)
            }
            (A::OverflowNeg(a), A::OverflowNeg(b))
            | (A::DivisionByZero(a), A::DivisionByZero(b))
            | (A::RemainderByZero(a), A::RemainderByZero(b)) => self.operand(s, a, b),
            (A::CastLossy { value: a, to: t }, A::CastLossy { value: b, to: u }) => {
                t == u && self.operand(s, a, b)
            }
            (
                A::IndexOutOfBounds { len: a, index: c },
                A::IndexOutOfBounds { len: b, index: d },
            ) => self.operand(s, a, b) && self.operand(s, c, d),
            (
                A::SliceRange {
                    from: a,
                    to: c,
                    len: e,
                },
                A::SliceRange {
                    from: b,
                    to: d,
                    len: f,
                },
            ) => self.operand(s, a, b) && self.operand(s, c, d) && self.operand(s, e, f),
            (A::Precondition, A::Precondition)
            | (A::Postcondition, A::Postcondition)
            | (A::Invariant, A::Invariant)
            | (A::Fuel, A::Fuel) => true,
            _ => false,
        }
    }

    /// Phần 1: khối gốc của mỗi khối mới tới được; `None` khi thân mới không mô phỏng thân cũ.
    fn simulate(&self) -> Option<Vec<Option<usize>>> {
        let n = self.new.blocks.len();
        if n == 0 || self.old.blocks.is_empty() {
            return None;
        }
        let mut origin: Vec<Option<usize>> = vec![None; n];
        let mut entry: Vec<Option<State>> = vec![None; n];
        origin[0] = Some(0);
        entry[0] = Some(State::default());
        let mut queue = VecDeque::from([0usize]);
        let mut budget = n.saturating_mul(VISITS_PER_BLOCK);
        while let Some(x) = queue.pop_front() {
            budget = budget.checked_sub(1)?;
            let mut s = entry[x].clone()?;
            let (new, old) = (self.new.blocks.get(x)?, self.old.blocks.get(origin[x]?)?);
            if new.statements.len() != old.statements.len()
                || !old
                    .statements
                    .iter()
                    .zip(&new.statements)
                    .all(|(a, b)| self.statement(&mut s, a, b))
            {
                return None;
            }
            let (a, b) = (old.terminator.as_ref()?, new.terminator.as_ref()?);
            for (to, from) in self.terminator(&mut s, &a.kind, &b.kind)? {
                if to >= n || *origin[to].get_or_insert(from) != from {
                    return None;
                }
                let joined = match &entry[to] {
                    None => s.clone(),
                    Some(have) => self.join(have, &s),
                };
                if entry[to].as_ref() != Some(&joined) {
                    entry[to] = Some(joined);
                    queue.push_back(to);
                }
            }
        }
        Some(origin)
    }

    /// Điểm hợp: chỉ giữ điều đúng trên cả hai đường.
    fn join(&self, a: &State, b: &State) -> State {
        let mut out = State::default();
        for l in a.held.keys().chain(b.held.keys()) {
            let v = self.held(a, *l);
            out.held
                .insert(*l, if v == self.held(b, *l) { v } else { None });
        }
        out.known = a
            .known
            .iter()
            .filter(|(l, v)| b.known.get(l) == Some(v))
            .map(|(l, v)| (*l, *v))
            .collect();
        out
    }
}

fn successors(b: &Body) -> Vec<Vec<usize>> {
    b.blocks
        .iter()
        .map(|x| {
            x.terminator.as_ref().map_or_else(Vec::new, |t| {
                t.kind.successors().iter().map(|s| s.index()).collect()
            })
        })
        .collect()
}

/// Các khối tới được từ `from` mà chỉ đi qua khối thoả `keep` (kể cả `from`).
fn reach(succ: &[Vec<usize>], from: usize, keep: &dyn Fn(usize) -> bool) -> BTreeSet<usize> {
    let mut seen = BTreeSet::new();
    let mut stack = vec![from];
    while let Some(x) = stack.pop() {
        if keep(x) && seen.insert(x) {
            stack.extend(succ[x].iter().copied());
        }
    }
    seen
}

/// Vòng tự nhiên của `h` trong thân cũ; khối không tới được thì không tính.
fn loop_of(succ: &[Vec<usize>], h: usize) -> BTreeSet<usize> {
    let all = reach(succ, 0, &|_| true);
    let without = reach(succ, 0, &|x| x != h);
    // chỉ cạnh từ khối bị `h` thống trị mới là cạnh lùi
    let mut body = BTreeSet::from([h]);
    let mut stack: Vec<usize> = all
        .iter()
        .copied()
        .filter(|x| succ[*x].contains(&h) && !without.contains(x))
        .collect();
    while let Some(x) = stack.pop() {
        if all.contains(&x) && body.insert(x) {
            stack.extend((0..succ.len()).filter(|p| succ[*p].contains(&x)));
        }
    }
    body
}

/// Phần 2.
fn proofs_carry_over(old: &Body, new: &Body, origin: &[Option<usize>]) -> BTreeSet<u32> {
    let old_succ = successors(old);
    let succ = successors(new);
    let mut pred = vec![Vec::new(); succ.len()];
    for (x, next) in succ.iter().enumerate() {
        for &y in next {
            pred[y].push(x);
        }
    }
    let loops: BTreeMap<usize, BTreeSet<usize>> = old
        .loops
        .iter()
        .map(|l| (l.head.index(), loop_of(&old_succ, l.head.index())))
        .collect();
    let holds = |h: usize, body: &BTreeSet<usize>| {
        let inside = |x: usize| origin[x].is_some_and(|o| body.contains(&o));
        // (a) chu trình không qua `h` phải nằm trọn trong một vòng con
        if origin.get(h).copied().flatten().is_some_and(|o| o != h) {
            return false;
        }
        // mỗi thành phần liên thông mạnh của `R − h` chỉ tính một lần
        let keep = |y: usize| y != h && inside(y);
        let mut done = BTreeSet::new();
        let cycles_ok = (0..succ.len()).filter(|&x| keep(x)).all(|x| {
            if done.contains(&x) {
                return true;
            }
            let ahead: BTreeSet<usize> = succ[x]
                .iter()
                .flat_map(|&s| reach(&succ, s, &keep))
                .collect();
            if !ahead.contains(&x) {
                return true;
            }
            let behind = reach(&pred, x, &|y| y == x || ahead.contains(&y));
            let ring: BTreeSet<usize> = behind.iter().filter_map(|&y| origin[y]).collect();
            done.extend(behind);
            loops
                .iter()
                .any(|(&h2, sub)| h2 != h && sub.len() < body.len() && ring.is_subset(sub))
        });
        // (b) cạnh quay về `h` từ chỗ `h` tới được phải bị `h` thống trị
        let from_head = if inside(h) {
            reach(&succ, h, &inside)
        } else {
            BTreeSet::new()
        };
        let around = reach(&succ, 0, &|x| x != h);
        let edges_ok = from_head
            .iter()
            .filter(|&&u| succ[u].contains(&h))
            .all(|u| !around.contains(u));
        cycles_ok && edges_ok
    };
    loops
        .iter()
        .filter(|&(&h, body)| holds(h, body))
        .map(|(&h, _)| h as u32)
        .collect()
}

/// Các đầu vòng của `old` mà phán quyết đọc trên `new` dùng được: rỗng khi `new` không phải bản chép đúng của `old`.
pub(crate) fn faithful_heads(old: &Body, new: &Body) -> BTreeSet<u32> {
    // ngoài khối và biến thêm vào cuối, hai thân phải y hệt
    let mut rest = new.clone();
    rest.blocks.clone_from(&old.blocks);
    rest.locals.clone_from(&old.locals);
    if rest != *old || !new.locals.starts_with(&old.locals) {
        return BTreeSet::new();
    }
    let mut borrowed = BTreeSet::new();
    let mut exposed = BTreeSet::new();
    for borrow in &old.borrows {
        if !borrow.place.has_deref() {
            borrowed.insert(borrow.place.local);
        }
        if borrow.kind == BorrowKind::Unique {
            exposed.insert(borrow.place.local);
        }
    }
    let check = Check {
        old,
        new,
        borrowed,
        exposed,
    };
    check
        .simulate()
        .map(|origin| proofs_carry_over(old, new, &origin))
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "../../gt-mir/tests/common/mod.rs"]
pub(crate) mod common;

#[cfg(test)]
#[path = "copy_check_faults.rs"]
mod faults;

#[cfg(test)]
mod tests {
    use super::faithful_heads;
    use crate::flag_exit::leave_by_flag;
    use gt_mir::{BasicBlock, Body, Local, StatementKind, TerminatorKind};
    use std::collections::BTreeSet;

    use super::common;

    fn body(src: &str) -> Body {
        let (_, m) = common::mir(src);
        assert!(
            m.report.diagnostics.is_empty(),
            "{:?}",
            common::mir_codes(&m)
        );
        m.bodies
            .into_iter()
            .find(|b| b.key.ends_with("::f"))
            .expect("thân f")
    }

    fn heads(b: &Body) -> BTreeSet<u32> {
        b.loops.iter().map(|l| l.head.index() as u32).collect()
    }

    const FLAG: &str = "ƒ f(n: u64) → u64 ! ∅ { μi ≔ 0u64; μdone ≔ false; ⟳ i < n ∧ ¬done { ⎇ i == 3u64 { done ← true; } ⇝ { i ← i + 1u64; } } i }\n";

    #[test]
    fn a_faithful_copy_keeps_every_loop_head() {
        let old = body(FLAG);
        let (new, _) = leave_by_flag(&old).expect("vòng cờ được viết lại");
        assert!(new.blocks.len() > old.blocks.len());
        assert_eq!(faithful_heads(&old, &new), heads(&old));
    }

    #[test]
    fn a_copy_that_drops_a_statement_or_changes_an_edge_keeps_no_head() {
        let old = body(FLAG);
        let (new, _) = leave_by_flag(&old).expect("vòng cờ được viết lại");
        let copied = old.blocks.len()..new.blocks.len();

        let mut dropped = new.clone();
        let target = copied
            .clone()
            .find(|&b| {
                new.blocks[b]
                    .statements
                    .iter()
                    .any(|s| matches!(s.kind, StatementKind::Assign(..)))
            })
            .expect("khối chép có phép gán");
        dropped.blocks[target]
            .statements
            .retain(|s| !matches!(s.kind, StatementKind::Assign(..)));
        assert!(faithful_heads(&old, &dropped).is_empty());

        let mut bent = new.clone();
        let target = copied
            .clone()
            .find(|&b| {
                matches!(
                    new.blocks[b].terminator.as_ref().map(|t| &t.kind),
                    Some(TerminatorKind::Goto(_))
                )
            })
            .expect("khối chép kết thúc bằng goto");
        if let Some(t) = &mut bent.blocks[target].terminator {
            t.kind = TerminatorKind::Return;
        }
        assert!(faithful_heads(&old, &bent).is_empty());
    }

    const NESTED: &str = "ƒ f(n: u64) → u64 ! ∅ { μi ≔ 0u64; ⟳ i < n { μk ≔ 0u64; ⟳ k < n { k ← k + 1u64; } i ← i + 1u64; } i }\n";

    // Chép đầu vòng trong ra trước vòng: đúng ngữ nghĩa, nhưng đầu vòng gốc thôi thống trị thân nên phán quyết của nó không dùng được.
    #[test]
    fn a_head_that_stops_dominating_its_back_edge_is_dropped() {
        let old = body(NESTED);
        let inner = old.loops.iter().map(|l| l.head).max().expect("hai vòng");
        let mut new = old.clone();
        let copy = BasicBlock(new.blocks.len() as u32);
        new.blocks.push(old.blocks[inner.index()].clone());
        let entry = (0..inner.index())
            .find(|&b| {
                matches!(
                    old.blocks[b].terminator.as_ref().map(|t| &t.kind),
                    Some(TerminatorKind::Goto(to)) if *to == inner
                )
            })
            .expect("khối trước vòng trong");
        if let Some(t) = &mut new.blocks[entry].terminator {
            t.kind = TerminatorKind::Goto(copy);
        }
        let good = faithful_heads(&old, &new);
        assert_eq!(good.len(), 1, "{good:?}");
        assert!(!good.contains(&inner.0));
    }

    #[test]
    fn a_copy_that_guesses_a_branch_or_renames_only_the_write_keeps_no_head() {
        let old = body(FLAG);
        let (new, _) = leave_by_flag(&old).expect("vòng cờ được viết lại");
        let copied = old.blocks.len()..new.blocks.len();

        let (switch, to) = copied
            .clone()
            .find_map(
                |b| match new.blocks[b].terminator.as_ref().map(|t| &t.kind) {
                    Some(TerminatorKind::SwitchInt { otherwise, .. }) => Some((b, *otherwise)),
                    _ => None,
                },
            )
            .expect("khối chép còn rẽ nhánh");
        let mut guessed = new.clone();
        if let Some(t) = &mut guessed.blocks[switch].terminator {
            t.kind = TerminatorKind::Goto(to);
        }
        assert!(faithful_heads(&old, &guessed).is_empty());

        let mut renamed = new.clone();
        let fresh = Local(renamed.locals.len() as u32);
        let written = renamed.blocks[switch]
            .statements
            .iter_mut()
            .find_map(|s| match &mut s.kind {
                StatementKind::Assign(p, _) if p.projection.is_empty() => Some(p),
                _ => None,
            })
            .expect("khối rẽ nhánh có phép gán điều kiện");
        let decl = renamed.locals[written.local.index()].clone();
        written.local = fresh;
        renamed.locals.push(decl);
        assert!(faithful_heads(&old, &renamed).is_empty());
    }
}
