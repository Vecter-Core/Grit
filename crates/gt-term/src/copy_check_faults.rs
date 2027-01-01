//! Tiêm lỗi có hệ thống vào bản chép đúng (ADR-M8-39): bộ soát so hai thân theo CẤU TRÚC, nên mọi sai khác ở một câu lệnh hay lệnh kết thúc
//! tới được đều phải làm nó không giữ đầu vòng nào.

use super::common;
use super::faithful_heads;
use crate::flag_exit::leave_by_flag;
use gt_mir::{
    AssertKind, BasicBlock, BinOp, Body, BorrowKind, Const, Local, Operand, Place, Rvalue,
    StatementKind, TerminatorKind, UnOp,
};
use gt_types::Ty;
use std::collections::BTreeSet;

const PROGRAMS: &[&str] = &[
    "ƒ g(a: u64) → u64 ! ∅ { a }\nƒ f(n: u64, s: i64, x: usize) → u64 ! ∅ { μi ≔ 0u64; μk ≔ 0u64; μdone ≔ false; a ≔ [1u64, 2u64, 3u64]; ⟳ i < n ∧ ¬done { ⎇ i == 3u64 { done ← true; } p ≔ (i, k); b ≔ ¬done; c ≔ g(p.0); k ← c -% a[x]; k ← k / (i +% 1u64); m ≔ -s; w ≔ i as u8; q ≔ &k; k ← *q; i ← i + 1u64; } k }\n",
    "ƒ f(n: u64, o: Option<u64>) → u64 ! ∅ { μi ≔ 0u64; μdone ≔ false; ⟳ i < n ∧ ¬done { ⎇ i == 3u64 { done ← true; } ⌥ o { Some(v) ↦ { i ← i +% v; }, None ↦ { i ← i + 1u64; } } } i }\n",
];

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

fn other_place(p: &Place, n: usize) -> Place {
    let mut q = p.clone();
    q.local = Local(((p.local.index() + 1) % n) as u32);
    q
}

fn operand_faults(o: &Operand, n: usize) -> Vec<Operand> {
    match o {
        Operand::Copy(p) => vec![Operand::Copy(other_place(p, n)), Operand::Move(p.clone())],
        Operand::Move(p) => vec![Operand::Move(other_place(p, n)), Operand::Copy(p.clone())],
        Operand::Const(Const::Int { bits, ty }) => vec![Operand::Const(Const::Int {
            bits: bits ^ 1,
            ty: *ty,
        })],
        Operand::Const(Const::Bool(v)) => vec![Operand::Const(Const::Bool(!v))],
        Operand::Const(_) => vec![Operand::Const(Const::Bool(true))],
    }
}

fn other_op(op: BinOp) -> BinOp {
    if op == BinOp::Add {
        BinOp::Sub
    } else {
        BinOp::Add
    }
}

fn other_ty(t: &Ty) -> Ty {
    if *t == Ty::Bool { Ty::unit() } else { Ty::Bool }
}

fn rvalue_faults(rv: &Rvalue, n: usize) -> Vec<Rvalue> {
    use Rvalue as R;
    let mut out = vec![R::Use(Operand::Const(Const::Unit))];
    let ops = |o: &Operand| operand_faults(o, n);
    match rv {
        R::Use(a) => out.extend(ops(a).into_iter().map(R::Use)),
        R::Repeat(a, k) => {
            out.extend(ops(a).into_iter().map(|a| R::Repeat(a, *k)));
            out.push(R::Repeat(a.clone(), k + 1));
        }
        R::Cast(a, t) => {
            out.extend(ops(a).into_iter().map(|a| R::Cast(a, t.clone())));
            out.push(R::Cast(a.clone(), other_ty(t)));
        }
        R::CastFits(a, t) => {
            out.extend(ops(a).into_iter().map(|a| R::CastFits(a, t.clone())));
            out.push(R::CastFits(a.clone(), other_ty(t)));
        }
        R::UnaryOp(o, a) => {
            out.extend(ops(a).into_iter().map(|a| R::UnaryOp(*o, a)));
            let flipped = if *o == UnOp::Not {
                UnOp::Neg
            } else {
                UnOp::Not
            };
            out.push(R::UnaryOp(flipped, a.clone()));
        }
        R::BinaryOp(o, a, b) => {
            out.push(R::BinaryOp(other_op(*o), a.clone(), b.clone()));
            out.extend(ops(a).into_iter().map(|a| R::BinaryOp(*o, a, b.clone())));
            out.extend(ops(b).into_iter().map(|b| R::BinaryOp(*o, a.clone(), b)));
        }
        R::CheckedBinaryOp(o, a, b) => {
            out.push(R::CheckedBinaryOp(other_op(*o), a.clone(), b.clone()));
            out.extend(
                ops(a)
                    .into_iter()
                    .map(|a| R::CheckedBinaryOp(*o, a, b.clone())),
            );
            out.extend(
                ops(b)
                    .into_iter()
                    .map(|b| R::CheckedBinaryOp(*o, a.clone(), b)),
            );
        }
        R::Ref(id, k, p) => {
            let flipped = if *k == BorrowKind::Shared {
                BorrowKind::Unique
            } else {
                BorrowKind::Shared
            };
            out.push(R::Ref(*id, flipped, p.clone()));
            out.push(R::Ref(*id, *k, other_place(p, n)));
        }
        R::Len(p) => {
            out.push(R::Len(other_place(p, n)));
            out.push(R::Discriminant(p.clone()));
        }
        R::Discriminant(p) => {
            out.push(R::Discriminant(other_place(p, n)));
            out.push(R::Len(p.clone()));
        }
        R::Aggregate(kind, list) => {
            for i in 0..list.len() {
                for o in ops(&list[i]) {
                    let mut l = list.clone();
                    l[i] = o;
                    out.push(R::Aggregate(kind.clone(), l));
                }
            }
            let mut short = list.clone();
            short.pop();
            out.push(R::Aggregate(kind.clone(), short));
        }
    }
    out
}

fn assert_faults(k: &AssertKind, n: usize) -> Vec<AssertKind> {
    use AssertKind as A;
    let ops = |o: &Operand| operand_faults(o, n);
    let mut out = vec![if *k == A::Fuel { A::Invariant } else { A::Fuel }];
    match k {
        A::Overflow(o, a, b) => {
            out.push(A::Overflow(other_op(*o), a.clone(), b.clone()));
            out.extend(ops(a).into_iter().map(|a| A::Overflow(*o, a, b.clone())));
            out.extend(ops(b).into_iter().map(|b| A::Overflow(*o, a.clone(), b)));
        }
        A::OverflowNeg(a) => out.extend(ops(a).into_iter().map(A::OverflowNeg)),
        A::DivisionByZero(a) => out.extend(ops(a).into_iter().map(A::DivisionByZero)),
        A::RemainderByZero(a) => out.extend(ops(a).into_iter().map(A::RemainderByZero)),
        A::CastLossy { value, to } => {
            out.extend(ops(value).into_iter().map(|value| A::CastLossy {
                value,
                to: to.clone(),
            }));
            out.push(A::CastLossy {
                value: value.clone(),
                to: other_ty(to),
            });
        }
        A::IndexOutOfBounds { len, index } => {
            out.extend(ops(len).into_iter().map(|len| A::IndexOutOfBounds {
                len,
                index: index.clone(),
            }));
            out.extend(ops(index).into_iter().map(|index| A::IndexOutOfBounds {
                len: len.clone(),
                index,
            }));
        }
        A::SliceRange { .. } | A::Precondition | A::Postcondition | A::Invariant | A::Fuel => {}
    }
    out
}

fn terminator_faults(t: &TerminatorKind, n: usize) -> Vec<TerminatorKind> {
    use TerminatorKind as T;
    let ops = |o: &Operand| operand_faults(o, n);
    let mut out = vec![if *t == T::Unreachable {
        T::Return
    } else {
        T::Unreachable
    }];
    match t {
        T::Goto(_) => out.push(T::Return),
        T::SwitchInt {
            discr,
            targets,
            otherwise,
        } => {
            let with = |discr: Operand, targets: Vec<(u128, BasicBlock)>| T::SwitchInt {
                discr,
                targets,
                otherwise: *otherwise,
            };
            out.extend(ops(discr).into_iter().map(|d| with(d, targets.clone())));
            let mut moved = targets.clone();
            if let Some(first) = moved.first_mut() {
                first.0 += 1;
            }
            out.push(with(discr.clone(), moved));
            let mut short = targets.clone();
            short.pop();
            out.push(with(discr.clone(), short));
        }
        T::Drop { place, target } => out.push(T::Drop {
            place: other_place(place, n),
            target: *target,
        }),
        T::Call {
            callee,
            args,
            dest,
            target,
            ..
        } => {
            let mut call = |args: Vec<Operand>, target: Option<BasicBlock>| {
                let mut c = t.clone();
                if let T::Call {
                    args: a, target: x, ..
                } = &mut c
                {
                    *a = args;
                    *x = target;
                }
                out.push(c);
            };
            for i in 0..args.len() {
                for o in ops(&args[i]) {
                    let mut a = args.clone();
                    a[i] = o;
                    call(a, *target);
                }
            }
            if target.is_some() {
                call(args.clone(), None);
            }
            let _ = (callee, dest);
        }
        T::Assert {
            cond,
            expected,
            kind,
            target,
        } => {
            let with = |cond: Operand, expected: bool, kind: AssertKind| T::Assert {
                cond,
                expected,
                kind,
                target: *target,
            };
            out.push(with(cond.clone(), !expected, kind.clone()));
            out.extend(
                ops(cond)
                    .into_iter()
                    .map(|c| with(c, *expected, kind.clone())),
            );
            out.extend(
                assert_faults(kind, n)
                    .into_iter()
                    .map(|k| with(cond.clone(), *expected, k)),
            );
        }
        T::Return | T::Unreachable => {}
    }
    out
}

fn reachable(b: &Body) -> BTreeSet<usize> {
    let mut seen = BTreeSet::new();
    let mut stack = vec![0];
    while let Some(x) = stack.pop() {
        if seen.insert(x)
            && let Some(t) = &b.blocks[x].terminator
        {
            stack.extend(t.kind.successors().iter().map(|s| s.index()));
        }
    }
    seen
}

fn faults(new: &Body) -> Vec<(String, Body)> {
    let n = new.locals.len();
    let mut out = Vec::new();
    for b in reachable(new) {
        for (i, st) in new.blocks[b].statements.iter().enumerate() {
            let mut put = |name: &str, f: &dyn Fn(&mut Body)| {
                let mut c = new.clone();
                f(&mut c);
                out.push((format!("bb{b} câu {i} {name}: {:?}", st.kind), c));
            };
            put("xoá", &|c| {
                c.blocks[b].statements.remove(i);
            });
            put("lặp", &|c| {
                let s = c.blocks[b].statements[i].clone();
                c.blocks[b].statements.insert(i, s);
            });
            if st.kind != StatementKind::Nop {
                put("thành Nop", &|c| {
                    c.blocks[b].statements[i].kind = StatementKind::Nop;
                });
            }
            let kinds: Vec<StatementKind> = match &st.kind {
                StatementKind::Assign(p, rv) => rvalue_faults(rv, n)
                    .into_iter()
                    .filter(|r| r != rv)
                    .map(|r| StatementKind::Assign(p.clone(), r))
                    .collect(),
                StatementKind::StorageLive(l) => vec![StatementKind::StorageDead(*l)],
                StatementKind::StorageDead(l) => vec![StatementKind::StorageLive(*l)],
                StatementKind::FakeRead(c, p) => {
                    vec![StatementKind::FakeRead(*c, other_place(p, n))]
                }
                StatementKind::Wipe(p) => vec![StatementKind::Wipe(other_place(p, n))],
                StatementKind::Nop => Vec::new(),
            };
            for kind in kinds {
                put("đổi", &|c| c.blocks[b].statements[i].kind = kind.clone());
            }
        }
        let Some(term) = &new.blocks[b].terminator else {
            continue;
        };
        for kind in terminator_faults(&term.kind, n) {
            if kind == term.kind {
                continue;
            }
            let mut c = new.clone();
            if let Some(t) = &mut c.blocks[b].terminator {
                t.kind = kind.clone();
            }
            out.push((format!("bb{b} {:?} → {kind:?}", term.kind), c));
        }
    }
    out
}

#[test]
fn every_structural_fault_in_a_reachable_block_keeps_no_head() {
    let mut missed = Vec::new();
    for src in PROGRAMS {
        let old = body(src);
        let (new, _) = leave_by_flag(&old).expect("vòng cờ được viết lại");
        assert!(!faithful_heads(&old, &new).is_empty(), "{src}");
        let list = faults(&new);
        assert!(list.len() > 100, "{}", list.len());
        for (name, bad) in list {
            if !faithful_heads(&old, &bad).is_empty() {
                missed.push(name);
            }
        }
    }
    assert!(
        missed.is_empty(),
        "{} lỗi lọt:\n{}",
        missed.len(),
        missed.join("\n")
    );
}

// Ngoài khối và biến thêm vào cuối, hai thân phải y hệt.
#[test]
fn a_change_outside_the_blocks_keeps_no_head() {
    let old = body(PROGRAMS[0]);
    let (new, _) = leave_by_flag(&old).expect("vòng cờ được viết lại");
    let mut retyped = new.clone();
    retyped.locals[1].mutable = !retyped.locals[1].mutable;
    assert!(faithful_heads(&old, &retyped).is_empty());
    let mut unlooped = new.clone();
    unlooped.loops.clear();
    assert!(faithful_heads(&old, &unlooped).is_empty());
    let mut shorter = new.clone();
    shorter.locals.truncate(old.locals.len() - 1);
    assert!(faithful_heads(&old, &shorter).is_empty());
}

// ---- phần 2: bản chép ĐÚNG ngữ nghĩa nhưng không được dùng làm bằng chứng dừng ----

fn succ(b: &Body, x: usize) -> Vec<usize> {
    b.blocks[x].terminator.as_ref().map_or_else(Vec::new, |t| {
        t.kind.successors().iter().map(|s| s.index()).collect()
    })
}

fn reaches(b: &Body, from: usize, to: usize) -> bool {
    let mut seen = BTreeSet::new();
    let mut stack = succ(b, from);
    while let Some(x) = stack.pop() {
        if x == to {
            return true;
        }
        if seen.insert(x) {
            stack.extend(succ(b, x));
        }
    }
    false
}

/// Các khối của vòng ngoài cùng và đầu vòng đó.
fn outer_loop(b: &Body) -> (usize, Vec<usize>) {
    let h = b
        .loops
        .iter()
        .map(|l| l.head.index())
        .min()
        .expect("có vòng");
    let blocks = (0..b.blocks.len())
        .filter(|&x| x == h || (reaches(b, h, x) && reaches(b, x, h)))
        .collect();
    (h, blocks)
}

fn retarget(b: &mut Body, x: usize, from: usize, to: usize) {
    let mut map = std::collections::BTreeMap::new();
    map.insert(BasicBlock(from as u32), BasicBlock(to as u32));
    if let Some(t) = &mut b.blocks[x].terminator {
        crate::split::retarget(&mut t.kind, &map);
    }
}

/// Chép mọi khối của vòng ra cuối thân, cạnh giữa các khối chép trỏ tới bản chép; trả (khối gốc → bản chép).
fn clone_loop(new: &mut Body, blocks: &[usize]) -> std::collections::BTreeMap<usize, usize> {
    let mut map = std::collections::BTreeMap::new();
    for &x in blocks {
        map.insert(x, new.blocks.len());
        let data = new.blocks[x].clone();
        new.blocks.push(data);
    }
    let edges: std::collections::BTreeMap<_, _> = map
        .iter()
        .map(|(&a, &b)| (BasicBlock(a as u32), BasicBlock(b as u32)))
        .collect();
    for &copy in map.values() {
        if let Some(t) = &mut new.blocks[copy].terminator {
            crate::split::retarget(&mut t.kind, &edges);
        }
    }
    map
}

const ONE: &str = "ƒ f(n: u64) → u64 ! ∅ { μi ≔ 0u64; ⟳ i < n { i ← i + 1u64; } i }\n";
const TWO: &str = "ƒ f(n: u64) → u64 ! ∅ { μi ≔ 0u64; ⟳ i < n { μk ≔ 0u64; ⟳ k < n { k ← k + 1u64; } i ← i + 1u64; } i }\n";

// Vòng chạy hoàn toàn trên bản chép, không qua đầu vòng gốc: phán quyết của đầu vòng đó không nói gì về chu trình này.
#[test]
fn a_cycle_that_avoids_the_original_head_keeps_no_head() {
    for src in [ONE, TWO] {
        let old = body(src);
        let (h, blocks) = outer_loop(&old);
        let mut new = old.clone();
        let map = clone_loop(&mut new, &blocks);
        for &x in &blocks {
            if succ(&old, x).contains(&h) {
                retarget(&mut new, x, h, map[&h]);
            }
        }
        let good = faithful_heads(&old, &new);
        assert!(good.is_empty(), "{src}{good:?}");
    }
}

// Hai cạnh quay về, chỉ một cạnh còn bị đầu vòng thống trị: cạnh kia không được M7 coi là cạnh lùi.
#[test]
fn one_back_edge_the_head_does_not_dominate_is_enough_to_drop_it() {
    let old = body(
        "ƒ f(n: u64) → u64 ! ∅ { μk ≔ 0u64; ⟳ k < n { k ← k + 1u64; ⎇ k == 3u64 { ⊡; } k ← k + 2u64; } k }\n",
    );
    let (h, blocks) = outer_loop(&old);
    let latches: Vec<usize> = blocks
        .iter()
        .copied()
        .filter(|&x| succ(&old, x).contains(&h))
        .collect();
    assert_eq!(latches.len(), 2, "{latches:?}");
    // khối rẽ nhánh trong thân: khối cuối cùng trong vòng tới được cả hai cạnh quay về mà không qua đầu vòng
    let last = *latches.iter().max().expect("hai cạnh");
    let branch = blocks
        .iter()
        .copied()
        .filter(|&x| x != h && succ(&old, x).len() == 2)
        .max()
        .expect("rẽ nhánh trong thân");
    let mut new = old.clone();
    let map = clone_loop(&mut new, &blocks);
    for &x in &blocks {
        retarget(&mut new, map[&x], map[&h], h);
    }
    // vào vòng qua bản chép, rồi từ bản chép của khối rẽ nhánh nhảy thẳng sang phần sau GỐC
    let onward = succ(&old, branch)
        .into_iter()
        .find(|&s| s == last || reaches_without(&old, s, last, h))
        .expect("nhánh tới cạnh quay về cuối");
    retarget(&mut new, map[&branch], map[&onward], onward);
    for x in 0..old.blocks.len() {
        if !blocks.contains(&x) && succ(&old, x).contains(&h) {
            retarget(&mut new, x, h, map[&h]);
        }
    }
    let good = faithful_heads(&old, &new);
    assert!(good.is_empty(), "{good:?}");
}

fn reaches_without(b: &Body, from: usize, to: usize, avoid: usize) -> bool {
    let mut seen = BTreeSet::new();
    let mut stack = vec![from];
    while let Some(x) = stack.pop() {
        if x == to {
            return true;
        }
        if x != avoid && seen.insert(x) {
            stack.extend(succ(b, x));
        }
    }
    false
}

/// Đường đặt cờ nhảy tới một bản chép đầu vòng rẽ thẳng ra ngoài (giả định cờ vẫn `true`).
fn assume_flag_at_head(src: &str) -> (Body, Body) {
    let old = body(src);
    let (h, blocks) = outer_loop(&old);
    let set = blocks
        .iter()
        .copied()
        .find(|&x| {
            old.blocks[x].statements.iter().any(|s| {
                matches!(
                    &s.kind,
                    StatementKind::Assign(_, Rvalue::Use(Operand::Const(Const::Bool(true))))
                )
            })
        })
        .expect("khối đặt cờ");
    let mut latch = set;
    while !succ(&old, latch).contains(&h) {
        latch = succ(&old, latch)[0];
    }
    let out = succ(&old, h)
        .into_iter()
        .find(|s| !blocks.contains(s))
        .expect("cạnh ra");
    let mut new = old.clone();
    let copy = new.blocks.len();
    new.blocks.push(old.blocks[h].clone());
    if let Some(t) = &mut new.blocks[copy].terminator {
        t.kind = TerminatorKind::Goto(BasicBlock(out as u32));
    }
    retarget(&mut new, latch, h, copy);
    (old, new)
}

// Cờ bị sửa qua `&!` sau khi đặt: bộ soát không được tin giá trị vừa gán.
#[test]
fn a_flag_borrowed_for_writing_is_never_assumed() {
    let (old, new) = assume_flag_at_head(
        "ƒ f(n: u64) → u64 ! ∅ { μi ≔ 0u64; μdone ≔ false; ⟳ ¬done { ⎇ i == n { done ← true; ⊡; } i ← i + 1u64; } i }\n",
    );
    assert!(
        !faithful_heads(&old, &new).is_empty(),
        "đối chứng: cờ trơn thì bản chép này đúng"
    );
    let (old, new) = assume_flag_at_head(
        "ƒ f(n: u64) → u64 ! ∅ { μi ≔ 0u64; μdone ≔ false; ⟳ ¬done { ⎇ i == n { done ← true; q ≔ &!done; *q ← false; ⊡; } i ← i + 1u64; } i }\n",
    );
    assert!(faithful_heads(&old, &new).is_empty());
}
