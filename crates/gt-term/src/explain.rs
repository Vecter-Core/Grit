//! Lời giải thích thêm vào E0701 tự suy: CHỈ đổi thông báo. Mỗi câu là một sự kiện đọc thẳng từ MIR (đường nào không gán biến nào, giá trị gán lấy
//! từ đâu); không đoán điều bộ chứng minh nghĩ. Không nói được gì chắc thì trả chuỗi rỗng.

use crate::drain::natural_loop;
use gt_mir::{
    BasicBlock, BinOp, Body, BorrowKind, Const, Local, LocalKind, Operand, PlaceElem, Rvalue,
    StatementKind, TerminatorKind,
};
use gt_oblig::analysis::LEN_BASE;
use gt_oblig::ir::{Term, VarId};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Source {
    Call,
    Read,
    Step,
}

fn name(b: &Body, l: Local) -> Option<&str> {
    match &b.locals.get(l.index())?.kind {
        LocalKind::Arg(Some(n)) | LocalKind::User { name: n, .. } => Some(n),
        _ => None,
    }
}

/// Biến (cả chỗ, hoặc trường của nó) mà khối `i` gán, hay cho mượn `&!`. Ghi phần tử hay ghi qua tham chiếu không đổi giá trị/độ dài của biến.
fn written(b: &Body, i: usize) -> BTreeSet<Local> {
    let direct = |p: &gt_mir::Place| {
        p.projection
            .iter()
            .all(|e| matches!(e, PlaceElem::Field(..) | PlaceElem::Downcast(_)))
    };
    let mut out = BTreeSet::new();
    let Some(bb) = b.blocks.get(i) else {
        return out;
    };
    for st in &bb.statements {
        if let StatementKind::Assign(p, rv) = &st.kind {
            if direct(p) {
                out.insert(p.local);
            }
            // cho mượn `&!` ở bất kỳ tầng nào (vd `(*v).push(x)`) cũng tính là có thể đổi
            if let Rvalue::Ref(_, BorrowKind::Unique, q) = rv {
                out.insert(q.local);
            }
        }
    }
    if let Some(TerminatorKind::Call { dest, .. }) = bb.terminator.as_ref().map(|t| &t.kind)
        && direct(dest)
    {
        out.insert(dest.local);
    }
    out
}

/// Nơi duy nhất gán biến tạm `t` (câu lệnh hay lời gọi).
fn definition(b: &Body, t: Local) -> Option<Option<&Rvalue>> {
    for bb in &b.blocks {
        for st in &bb.statements {
            if let StatementKind::Assign(p, rv) = &st.kind
                && p.local == t
                && p.projection.is_empty()
            {
                return Some(Some(rv));
            }
        }
        if let Some(TerminatorKind::Call { dest, .. }) = bb.terminator.as_ref().map(|t| &t.kind)
            && dest.local == t
        {
            return Some(None);
        }
    }
    None
}

fn is_temp(b: &Body, l: Local) -> bool {
    b.locals
        .get(l.index())
        .is_some_and(|d| d.kind == LocalKind::Temp)
}

fn source_of(b: &Body, rv: &Rvalue, depth: u32) -> Option<Source> {
    let through = |o: &Operand| match o {
        Operand::Copy(p) | Operand::Move(p)
            if p.projection
                .iter()
                .any(|e| matches!(e, PlaceElem::Index(_) | PlaceElem::Deref)) =>
        {
            Some(Source::Read)
        }
        // biến tạm, biến bất biến, và trường của chúng: lần về nơi gán
        Operand::Copy(p) | Operand::Move(p)
            if depth < 4
                && b.locals
                    .get(p.local.index())
                    .is_some_and(|d| d.kind == LocalKind::Temp || !d.mutable) =>
        {
            match definition(b, p.local)? {
                None => Some(Source::Call),
                Some(rv) => source_of(b, rv, depth + 1),
            }
        }
        _ => None,
    };
    match rv {
        Rvalue::Use(o) | Rvalue::Cast(o, _) => through(o),
        Rvalue::BinaryOp(
            BinOp::Add
            | BinOp::AddWrap
            | BinOp::AddSat
            | BinOp::Sub
            | BinOp::SubWrap
            | BinOp::SubSat,
            x,
            y,
        )
        | Rvalue::CheckedBinaryOp(
            BinOp::Add
            | BinOp::AddWrap
            | BinOp::AddSat
            | BinOp::Sub
            | BinOp::SubWrap
            | BinOp::SubSat,
            x,
            y,
        ) if !matches!(x, Operand::Const(_)) && !matches!(y, Operand::Const(_)) => {
            Some(Source::Step)
        }
        _ => None,
    }
}

/// Giá trị gán cho `v` trong vòng lấy từ đâu (chỉ ba loại nói được chắc).
fn sources(b: &Body, region: &BTreeSet<usize>, v: Local) -> BTreeSet<Source> {
    let mut out = BTreeSet::new();
    for &i in region {
        let Some(bb) = b.blocks.get(i) else { continue };
        for st in &bb.statements {
            if let StatementKind::Assign(p, rv) = &st.kind
                && p.local == v
                && p.projection.is_empty()
            {
                out.extend(source_of(b, rv, 0));
            }
        }
        if let Some(TerminatorKind::Call { dest, .. }) = bb.terminator.as_ref().map(|t| &t.kind)
            && dest.local == v
            && dest.projection.is_empty()
        {
            out.insert(Source::Call);
        }
    }
    out
}

fn describe(v: &str, s: Source) -> String {
    match s {
        Source::Call => format!("`{v}` nhận kết quả của một lời gọi"),
        Source::Read => format!("`{v}` nhận giá trị đọc từ phần tử hay qua tham chiếu"),
        Source::Step => format!("`{v}` nhận một tổng hay hiệu có số hạng không phải hằng"),
    }
}

/// Trong vòng `v` có được cộng (`.0`), bị trừ (`.1`) một hằng khác 0 không.
fn steps(b: &Body, region: &BTreeSet<usize>, v: Local) -> (bool, bool) {
    // phép `v ± hằng` đứng sau `rv`, đi qua các biến tạm
    fn op(b: &Body, rv: &Rvalue, v: Local, depth: u32) -> Option<BinOp> {
        match rv {
            Rvalue::Use(Operand::Copy(p) | Operand::Move(p))
                if depth < 4 && is_temp(b, p.local) =>
            {
                op(b, definition(b, p.local)??, v, depth + 1)
            }
            Rvalue::BinaryOp(
                o @ (BinOp::Add
                | BinOp::AddWrap
                | BinOp::AddSat
                | BinOp::Sub
                | BinOp::SubWrap
                | BinOp::SubSat),
                x,
                Operand::Const(c),
            )
            | Rvalue::CheckedBinaryOp(
                o @ (BinOp::Add
                | BinOp::AddWrap
                | BinOp::AddSat
                | BinOp::Sub
                | BinOp::SubWrap
                | BinOp::SubSat),
                x,
                Operand::Const(c),
            ) => {
                let same = matches!(x, Operand::Copy(p) | Operand::Move(p) if p.local == v && p.projection.is_empty());
                let zero = matches!(c, Const::Int { bits: 0, .. });
                (same && !zero).then_some(*o)
            }
            // `1 + i` cũng là cộng một hằng vào `i`
            Rvalue::BinaryOp(
                o @ (BinOp::Add | BinOp::AddWrap | BinOp::AddSat),
                Operand::Const(c),
                x,
            )
            | Rvalue::CheckedBinaryOp(
                o @ (BinOp::Add | BinOp::AddWrap | BinOp::AddSat),
                Operand::Const(c),
                x,
            ) => {
                let same = matches!(x, Operand::Copy(p) | Operand::Move(p) if p.local == v && p.projection.is_empty());
                let zero = matches!(c, Const::Int { bits: 0, .. });
                (same && !zero).then_some(*o)
            }
            _ => None,
        }
    }
    let mut out = (false, false);
    for &i in region {
        let Some(bb) = b.blocks.get(i) else { continue };
        for st in &bb.statements {
            if let StatementKind::Assign(p, rv) = &st.kind
                && p.local == v
                && p.projection.is_empty()
            {
                match op(b, rv, v, 0) {
                    Some(BinOp::Add | BinOp::AddWrap | BinOp::AddSat) => out.0 = true,
                    Some(BinOp::Sub | BinOp::SubWrap | BinOp::SubSat) => out.1 = true,
                    _ => {}
                }
            }
        }
    }
    out
}

/// Dấu của biến `v` trong biểu thức (`+1`, `-1`, hay `0` khi không có hoặc không rõ).
fn sign(t: &Term, v: VarId) -> i32 {
    match t {
        Term::Var(x) => i32::from(*x == v),
        Term::Add(a, b) => (sign(a, v) + sign(b, v)).signum(),
        Term::Sub(a, b) => (sign(a, v) - sign(b, v)).signum(),
        Term::Neg(a) => -sign(a, v),
        _ => 0,
    }
}

/// Ứng viên phải GIẢM: biến dấu dương phải bị trừ, biến dấu âm phải được cộng. Trả câu mô tả chỉ khi không biến nào đi đúng chiều.
fn wrong_way(b: &Body, region: &BTreeSet<usize>, cands: &[Term]) -> Vec<String> {
    let mut out = BTreeSet::new();
    for term in cands {
        let mut vars = Vec::new();
        term.vars(&mut vars);
        for v in vars {
            if v >= LEN_BASE {
                continue;
            }
            let (up, down) = steps(b, region, Local(v));
            let s = sign(term, v);
            let (right, wrong) = match s {
                1 => (down, up),
                -1 => (up, down),
                _ => (false, false),
            };
            let assigned = region.iter().any(|&i| written(b, i).contains(&Local(v)));
            // gán kiểu khác (không phải bước hằng) có thể là bước đúng chiều: không kết luận
            if right || (assigned && !wrong) {
                return Vec::new();
            }
            if wrong && let Some(n) = name(b, Local(v)) {
                let (does, needs) = if s == 1 {
                    ("cộng", "giảm")
                } else {
                    ("trừ", "tăng")
                };
                out.insert(format!(
                    "`{n}` chỉ được {does} trong thân, mà điều kiện cần nó {needs} mới tới lúc dừng"
                ));
            }
        }
    }
    out.into_iter().collect()
}

/// `v` có bước `+^`/`-^` trong vòng không.
fn saturates(b: &Body, region: &BTreeSet<usize>, v: Local) -> bool {
    region.iter().any(|&i| {
        b.blocks.get(i).is_some_and(|bb| {
            bb.statements.iter().any(|st| {
                matches!(&st.kind, StatementKind::Assign(_, Rvalue::BinaryOp(BinOp::AddSat | BinOp::SubSat, Operand::Copy(p) | Operand::Move(p), _)) if p.local == v)
            })
        })
    })
}

/// Một đường trong vòng từ đầu vòng quay lại đầu vòng mà không khối nào gán biến trong `vars`.
fn idle_path(
    b: &Body,
    head: usize,
    region: &BTreeSet<usize>,
    vars: &BTreeSet<Local>,
) -> Option<Vec<usize>> {
    let idle = |i: usize| written(b, i).is_disjoint(vars);
    if !idle(head) {
        return None;
    }
    let mut from = BTreeMap::new();
    let mut work = vec![head];
    while let Some(x) = work.pop() {
        for s in b.blocks.get(x)?.terminator.as_ref()?.kind.successors() {
            let s = s.index();
            if s == head {
                let mut path = vec![x];
                let mut at = x;
                while let Some(&p) = from.get(&at) {
                    path.push(p);
                    at = p;
                }
                return Some(path);
            }
            if region.contains(&s) && !from.contains_key(&s) && idle(s) {
                from.insert(s, x);
                work.push(s);
            }
        }
    }
    None
}

fn list(b: &Body, vars: &BTreeSet<Local>) -> String {
    let names: BTreeSet<&str> = vars.iter().filter_map(|&l| name(b, l)).collect();
    names
        .iter()
        .map(|n| format!("`{n}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Vòng có rẽ nhánh rời vòng theo một phép so sánh `< <= > >=`.
pub(crate) fn has_comparison_exit(b: &Body, head: BasicBlock) -> bool {
    let Some((region, _)) = natural_loop(b, head) else {
        return false;
    };
    region.iter().any(|&i| {
        let Some(bb) = b.blocks.get(i) else {
            return false;
        };
        let Some(kind @ TerminatorKind::SwitchInt { discr, .. }) =
            bb.terminator.as_ref().map(|t| &t.kind)
        else {
            return false;
        };
        let (Operand::Copy(d) | Operand::Move(d)) = discr else {
            return false;
        };
        kind.successors().iter().any(|s| !region.contains(&s.index()))
            && bb.statements.iter().any(|st| {
                matches!(&st.kind, StatementKind::Assign(p, Rvalue::BinaryOp(BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge, ..)) if p.local == d.local)
            })
    })
}

/// `cands`: biến của từng ứng viên biến thể của vòng có đầu `head`.
pub(crate) fn cause(b: &Body, head: BasicBlock, cands: &[Term]) -> String {
    let Some((region, _)) = natural_loop(b, head) else {
        return String::new();
    };
    let assigned: BTreeSet<Local> = region.iter().flat_map(|&i| written(b, i)).collect();
    // mượn `&!` lấy ngoài vòng (`r ≔ &!i` rồi ghi `*r`) đổi biến mà ta không thấy: không nói gì
    let lent: BTreeSet<Local> = b
        .blocks
        .iter()
        .enumerate()
        .filter(|(i, _)| !region.contains(i))
        .flat_map(|(_, bb)| &bb.statements)
        .filter_map(|st| match &st.kind {
            StatementKind::Assign(_, Rvalue::Ref(_, BorrowKind::Unique, q)) => Some(q.local),
            _ => None,
        })
        .collect();
    let mut sets = Vec::new();
    for term in cands {
        let mut vars = Vec::new();
        term.vars(&mut vars);
        let mut locals = BTreeSet::new();
        for v in vars {
            let l = Local(if v >= LEN_BASE { v - LEN_BASE } else { v });
            // trường struct hay biến không tên: không nói gì, để khỏi nhắc sai
            if name(b, l).is_none() || lent.contains(&l) {
                return String::new();
            }
            locals.insert(l);
        }
        sets.push(locals);
    }
    if sets.is_empty() || sets.iter().any(BTreeSet::is_empty) {
        return String::new();
    }
    let all: BTreeSet<Local> = sets.iter().flatten().copied().collect();
    if all.is_disjoint(&assigned) {
        return format!(
            ". Nguyên nhân: thân vòng không gán {} (biến của điều kiện), nên không có gì tiến tới lúc dừng",
            list(b, &all)
        );
    }
    // mỗi ứng viên: một đường không đụng tới biến đổi được của nó
    let mut idle: Vec<(BTreeSet<Local>, BTreeSet<Local>)> = Vec::new();
    let mut every = true;
    for locals in &sets {
        let moving: BTreeSet<Local> = locals.intersection(&assigned).copied().collect();
        if moving.is_empty() {
            continue;
        }
        match idle_path(b, head.index(), &region, &moving) {
            Some(path) => {
                let other = path
                    .iter()
                    .flat_map(|&i| written(b, i))
                    .filter(|&l| name(b, l).is_some())
                    .collect();
                if !idle.iter().any(|(m, _)| *m == moving) {
                    idle.push((moving, other));
                }
            }
            None => every = false,
        }
    }
    let mut seen = BTreeSet::new();
    if every && !idle.is_empty() {
        let paths: Vec<String> = idle
            .iter()
            .map(|(moving, other)| {
                let mut s = format!(
                    "có đường qua thân quay lại đầu vòng mà không gán {}",
                    list(b, moving)
                );
                if !other.is_empty() {
                    s.push_str(&format!(" (đường đó chỉ gán biến {}", list(b, other)));
                    for &l in other {
                        for src in sources(b, &region, l) {
                            if src != Source::Step
                                && let Some(n) = name(b, l)
                            {
                                seen.insert(src);
                                s.push_str(&format!("; {}", describe(n, src)));
                            }
                        }
                    }
                    s.push(')');
                }
                s
            })
            .collect();
        let mut s = format!(
            ". Nguyên nhân: {}, nên đại lượng lấy từ điều kiện đứng yên trên đường đó",
            paths.join("; ")
        );
        if !seen.is_empty() {
            s.push_str(GUARD_NEW);
        }
        return s;
    }
    // mọi biến đổi được của mọi ứng viên chỉ bước ngược chiều cần thiết
    let wrong = wrong_way(b, &region, cands);
    if !wrong.is_empty() {
        return format!(". Nguyên nhân: {}", wrong.join("; "));
    }
    let saturating: Vec<&str> = all
        .iter()
        .filter(|&&l| saturates(b, &region, l))
        .filter_map(|&l| name(b, l))
        .collect();
    let mut said = BTreeSet::new();
    let mut moved = Vec::new();
    for &l in &all {
        let (up, down) = steps(b, &region, l);
        if up
            && down
            && let Some(n) = name(b, l)
        {
            moved.push(format!(
                ". Trong thân `{n}` vừa được cộng vừa bị trừ, nên sau một lượt nó có thể không giảm (hay tăng) thật"
            ));
        }
    }
    for &l in &all {
        for src in sources(b, &region, l) {
            if let Some(n) = name(b, l) {
                seen.insert(src);
                said.insert(describe(n, src));
            }
        }
    }
    let mut s = moved.concat();
    for n in saturating {
        s.push_str(&format!(
            ". `{n}` được cộng hay trừ kiểu bão hoà (`+^`, `-^`): chạm giá trị biên của kiểu thì đứng yên, nên nếu cận có thể bằng giá trị biên thì vòng không dừng (dùng `+`/`-`, hoặc `<`/`>`)"
        ));
    }
    if said.is_empty() {
        return s;
    }
    s.push_str(&format!(
        ". Chỗ bộ kiểm có thể không thấy được: {}. Về giá trị đó nó chỉ biết điều `⊳`, `⊲` hay `⎇` nói",
        said.into_iter().collect::<Vec<_>>().join("; ")
    ));
    if seen.contains(&Source::Step) {
        s.push_str(
            "; bước cộng hay trừ phải thấy được là ≥ 1 (vd `⎇ step == 0 { ⊠; }` ngay trước đó)",
        );
    }
    if seen.contains(&Source::Call) || seen.contains(&Source::Read) {
        s.push_str(GUARD_NEW);
    }
    s
}

const GUARD_NEW: &str = ". Giá trị mới như vậy cần được chặn ngay trong thân (vd `j ≔ …; ⎇ j >= k { ⊠; } k ← j;` cho một biến phải giảm, `⎇ j <= k` cho biến phải tăng)";
