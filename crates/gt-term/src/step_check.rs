//! ADR-M8-39: soát độc lập các thân do `havoc` (ADR-M8-35), `scaled` (ADR-M8-36) và `saturate` (ADR-M8-37) dựng.
//!
//! Ba bước đó không phải bản chép khối nên `copy_check` không soát được, mà M8 chứng minh dừng ngay trên thân chúng trả về: viết sai là
//! nhận sai. Tệp này KHÔNG gọi hàm nào của ba tệp đó. Nó chỉ nhìn thân trước và thân sau, đòi mọi chỗ khác nhau thuộc đúng một dạng có
//! lý do, còn lại phải giống từng câu lệnh. Không soát được thì bỏ lượt đó (chỉ từ chối thêm).
//!
//! - quên sau lời gọi: mượn `&!` đổi thành `&` chỉ khi tham chiếu đi thẳng vào một lời gọi không cất được nó, và ngay sau lời gọi có
//!   `StorageLive` của gốc;
//! - tích: rẽ nhánh `Unreachable` mới phải thử đúng `x <= y`, với `y = k * x` (`k >= 1`, không dấu) là phép nhân trong thân cũ;
//! - `+^`: đoạn thay thế được TÍNH THỬ trên các giá trị biên (đây là kiểm thử, không phải chứng minh).

use gt_mir::{
    AssertKind, BasicBlock, BinOp, BlockData, Body, BorrowKind, Callee, Const, Local, Operand,
    Place, PlaceElem, Rvalue, Statement, StatementKind, Terminator, TerminatorKind,
};
use gt_types::{AdtKind, Ty, TypesOutput};
use std::collections::{BTreeMap, BTreeSet};

/// Mọi thứ ngoài khối, biến và loại mượn phải giữ nguyên; biến cũ giữ kiểu.
fn same_frame(old: &Body, new: &Body) -> bool {
    let mut rest = new.clone();
    rest.blocks.clone_from(&old.blocks);
    rest.locals.clone_from(&old.locals);
    rest.borrows.clone_from(&old.borrows);
    rest == *old
        && new.blocks.len() >= old.blocks.len()
        && new.locals.len() >= old.locals.len()
        && old
            .locals
            .iter()
            .zip(&new.locals)
            .all(|(a, b)| a.ty == b.ty)
}

fn whole(p: &Place) -> Option<Local> {
    p.projection.is_empty().then_some(p.local)
}

fn read_whole(o: &Operand) -> Option<Local> {
    match o {
        Operand::Copy(p) | Operand::Move(p) => whole(p),
        Operand::Const(_) => None,
    }
}

// ---- quên sau lời gọi ----

/// Không có chỗ nào trong một giá trị kiểu `root` cất được tham chiếu ghi.
fn holds_no_writer(t: &TypesOutput, root: &Ty) -> bool {
    let mut work = vec![root.clone()];
    let mut seen = BTreeSet::new();
    while let Some(ty) = work.pop() {
        match ty {
            Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Str | Ty::Never => {}
            Ty::Tuple(v) => work.extend(v),
            Ty::Array(x, _) | Ty::Slice(x) | Ty::Ref(false, x) => work.push(*x),
            Ty::Adt(def, args) => {
                work.extend(args);
                if !seen.insert(def) {
                    continue;
                }
                let Some(adt) = t.db.adts.get(&def) else {
                    return false;
                };
                let fields: Vec<Ty> = match &adt.kind {
                    AdtKind::Struct(fs) => fs.iter().map(|f| f.ty.clone()).collect(),
                    AdtKind::Enum(vs) => vs.iter().flat_map(|v| v.fields.clone()).collect(),
                };
                // tham số kiểu trong trường chính là `args`, đã xếp vào hàng
                work.extend(fields.into_iter().filter(|f| !matches!(f, Ty::Param(_))));
            }
            Ty::Ref(true, _)
            | Ty::RawPtr(..)
            | Ty::Fn(..)
            | Ty::Param(_)
            | Ty::Infer(_)
            | Ty::Err => return false,
        }
    }
    true
}

/// Số lần mỗi local bị ĐỌC hay GHI (không kể `StorageLive`/`StorageDead`).
fn touches(b: &Body) -> BTreeMap<Local, usize> {
    let mut n: BTreeMap<Local, usize> = BTreeMap::new();
    let mut place = |p: &Place| {
        *n.entry(p.local).or_default() += 1;
        for e in &p.projection {
            if let PlaceElem::Index(i) = e {
                *n.entry(*i).or_default() += 1;
            }
        }
    };
    for bb in &b.blocks {
        for st in &bb.statements {
            match &st.kind {
                StatementKind::Assign(p, rv) => {
                    place(p);
                    match rv {
                        Rvalue::Ref(_, _, q) | Rvalue::Len(q) | Rvalue::Discriminant(q) => place(q),
                        _ => {
                            for o in operands(rv) {
                                if let Operand::Copy(q) | Operand::Move(q) = o {
                                    place(q);
                                }
                            }
                        }
                    }
                }
                StatementKind::FakeRead(_, p) | StatementKind::Wipe(p) => place(p),
                StatementKind::StorageLive(_)
                | StatementKind::StorageDead(_)
                | StatementKind::Nop => {}
            }
        }
        match bb.terminator.as_ref().map(|x| &x.kind) {
            Some(TerminatorKind::Call { args, dest, .. }) => {
                place(dest);
                for o in args {
                    if let Operand::Copy(q) | Operand::Move(q) = o {
                        place(q);
                    }
                }
            }
            Some(
                TerminatorKind::SwitchInt { discr: o, .. } | TerminatorKind::Assert { cond: o, .. },
            ) => {
                if let Operand::Copy(q) | Operand::Move(q) = o {
                    place(q);
                }
            }
            Some(TerminatorKind::Drop { place: p, .. }) => place(p),
            Some(
                TerminatorKind::Goto(_) | TerminatorKind::Return | TerminatorKind::Unreachable,
            )
            | None => {}
        }
    }
    n
}

fn operands(rv: &Rvalue) -> Vec<&Operand> {
    match rv {
        Rvalue::Use(a)
        | Rvalue::Repeat(a, _)
        | Rvalue::Cast(a, _)
        | Rvalue::CastFits(a, _)
        | Rvalue::UnaryOp(_, a) => vec![a],
        Rvalue::BinaryOp(_, a, b) | Rvalue::CheckedBinaryOp(_, a, b) => vec![a, b],
        Rvalue::Aggregate(_, os) => os.iter().collect(),
        Rvalue::Ref(..) | Rvalue::Len(_) | Rvalue::Discriminant(_) => Vec::new(),
    }
}

/// Tra một lần cho cả thân (quét lại cho mỗi lượt mượn là bậc hai theo số lời gọi).
struct Uses {
    /// mượn → các đích được gán tham chiếu đó (`None`: đích không phải trọn một biến)
    temps: BTreeMap<usize, Vec<Option<Local>>>,
    /// biến → khối đầu tiên có lời gọi nhận nó làm đối số
    calls: BTreeMap<Local, usize>,
    touches: BTreeMap<Local, usize>,
}

impl Uses {
    fn of(b: &Body) -> Uses {
        let mut temps: BTreeMap<usize, Vec<Option<Local>>> = BTreeMap::new();
        let mut calls = BTreeMap::new();
        for (i, bb) in b.blocks.iter().enumerate() {
            for st in &bb.statements {
                if let StatementKind::Assign(dst, Rvalue::Ref(r, ..)) = &st.kind {
                    temps.entry(r.index()).or_default().push(whole(dst));
                }
            }
            if let Some(Terminator {
                kind: TerminatorKind::Call { args, .. },
                ..
            }) = &bb.terminator
            {
                for l in args.iter().filter_map(read_whole) {
                    calls.entry(l).or_insert(i);
                }
            }
        }
        Uses {
            temps,
            calls,
            touches: touches(b),
        }
    }
}

/// Khối của lời gọi tiêu thụ mượn `id` mà sau đó không ai còn giữ được tham chiếu.
fn spent_at(t: &TypesOutput, b: &Body, id: usize, uses: &Uses) -> Option<usize> {
    let temps = uses.temps.get(&id)?;
    let [Some(temp)] = temps.as_slice() else {
        return None;
    };
    let temp = *temp;
    // một lần gán, một lần làm đối số: không đường nào khác tới được tham chiếu
    if uses.touches.get(&temp) != Some(&2) {
        return None;
    }
    let plain = |l: Local| holds_no_writer(t, &b.locals[l.index()].ty);
    let at = *uses.calls.get(&temp)?;
    let Some(TerminatorKind::Call {
        callee: Callee::Fn { generics, .. },
        args,
        dest,
        target: Some(_),
        ..
    }) = b.blocks[at].terminator.as_ref().map(|x| &x.kind)
    else {
        return None;
    };
    (whole(dest).is_some_and(plain)
        && generics.iter().all(|g| holds_no_writer(t, g))
        && args.iter().all(|a| match a {
            Operand::Const(_) => true,
            Operand::Copy(p) | Operand::Move(p) if p.local == temp => {
                matches!(&b.locals[temp.index()].ty, Ty::Ref(true, x) if holds_no_writer(t, x))
            }
            Operand::Copy(p) | Operand::Move(p) => whole(p).is_some_and(plain),
        }))
    .then_some(at)
}

/// `new` là `old` thêm việc quên ngay sau lời gọi (ADR-M8-35).
pub(crate) fn forgets_after_calls(t: &TypesOutput, old: &Body, new: &Body) -> bool {
    if !same_frame(old, new) || old.locals != new.locals || old.borrows.len() != new.borrows.len() {
        return false;
    }
    let uses = Uses::of(old);
    // khối gọi → gốc phải quên
    let mut owed: BTreeMap<usize, BTreeSet<Local>> = BTreeMap::new();
    let mut freed = BTreeSet::new();
    for (id, (a, b)) in old.borrows.iter().zip(&new.borrows).enumerate() {
        if a == b {
            continue;
        }
        let mut shared = a.clone();
        shared.kind = BorrowKind::Shared;
        if a.kind != BorrowKind::Unique || *b != shared {
            return false;
        }
        let Some(call) = spent_at(t, old, id, &uses) else {
            return false;
        };
        owed.entry(call).or_default().insert(a.place.local);
        freed.insert(a.place.local);
    }
    // gốc được theo dõi lại thì MỌI mượn `&!` của nó phải đã được soát ở trên
    if new
        .borrows
        .iter()
        .any(|b| b.kind == BorrowKind::Unique && freed.contains(&b.place.local))
    {
        return false;
    }
    let mut added = BTreeSet::new();
    for (i, (a, b)) in old.blocks.iter().zip(&new.blocks).enumerate() {
        let Some(locals) = owed.get(&i) else {
            if a != b {
                return false;
            }
            continue;
        };
        let (Some(was), Some(is)) = (&a.terminator, &b.terminator) else {
            return false;
        };
        let (
            TerminatorKind::Call {
                target: Some(after),
                ..
            },
            TerminatorKind::Call {
                target: Some(via), ..
            },
        ) = (&was.kind, &is.kind)
        else {
            return false;
        };
        // chỉ đích của lời gọi được đổi
        let mut back = is.clone();
        if let TerminatorKind::Call { target, .. } = &mut back.kind {
            *target = Some(*after);
        }
        let Some(step) = new.blocks.get(via.index()) else {
            return false;
        };
        let forgotten: BTreeSet<Local> = step
            .statements
            .iter()
            .filter_map(|s| match s.kind {
                StatementKind::StorageLive(l) => Some(l),
                _ => None,
            })
            .collect();
        if a.statements != b.statements
            || back != *was
            || via.index() < old.blocks.len()
            || !added.insert(via.index())
            || forgotten != *locals
            || step.statements.len() != locals.len()
            || !matches!(
                &step.terminator,
                Some(Terminator { kind: TerminatorKind::Goto(x), .. }) if x == after
            )
        {
            return false;
        }
    }
    added.len() == new.blocks.len() - old.blocks.len()
}

// ---- tính thử ----

/// Giá trị của các chỗ (`biến`, trường) trong lúc tính thử; `bool` là 0/1.
type Env = BTreeMap<(Local, Option<u32>), u128>;

fn slot(p: &Place) -> Option<(Local, Option<u32>)> {
    match p.projection.as_slice() {
        [] => Some((p.local, None)),
        [PlaceElem::Field(i, _)] => Some((p.local, Some(*i))),
        _ => None,
    }
}

fn get(env: &Env, o: &Operand) -> Option<u128> {
    match o {
        Operand::Const(Const::Int { bits, .. }) => Some(*bits),
        Operand::Copy(p) | Operand::Move(p) => env.get(&slot(p)?).copied(),
        Operand::Const(_) => None,
    }
}

/// Tính một phép gán; `max` là giá trị lớn nhất của kiểu số đang xét. `None` = dạng không nhận, hay phép tính tự nó tràn.
fn assign(env: &mut Env, st: &Statement, max: u128) -> Option<()> {
    let StatementKind::Assign(p, rv) = &st.kind else {
        return None;
    };
    let dst = slot(p)?;
    match rv {
        Rvalue::Use(o) => {
            let v = get(env, o)?;
            env.insert(dst, v);
        }
        Rvalue::BinaryOp(op, a, b) => {
            let (a, b) = (get(env, a)?, get(env, b)?);
            let v = match op {
                BinOp::Add => a.checked_add(b).filter(|v| *v <= max)?,
                BinOp::Sub => a.checked_sub(b)?,
                BinOp::Eq => u128::from(a == b),
                BinOp::Ne => u128::from(a != b),
                BinOp::Lt => u128::from(a < b),
                BinOp::Le => u128::from(a <= b),
                BinOp::Gt => u128::from(a > b),
                BinOp::Ge => u128::from(a >= b),
                _ => return None,
            };
            env.insert(dst, v);
        }
        Rvalue::CheckedBinaryOp(BinOp::Add, a, b) => {
            let sum = get(env, a)?.checked_add(get(env, b)?);
            let over = !matches!(sum, Some(v) if v <= max);
            env.insert((dst.0, Some(0)), sum.unwrap_or(0) & max);
            env.insert((dst.0, Some(1)), u128::from(over));
        }
        _ => return None,
    }
    Some(())
}

fn unsigned_max(t: &Ty) -> Option<u128> {
    match t {
        Ty::Int(i) if !i.signed() => Some(u128::MAX >> (128 - i.bits())),
        _ => None,
    }
}

fn edges(max: u128) -> [u128; 8] {
    [0, 1, 2, max / 2, max / 2 + 1, max - 2, max - 1, max]
}

// ---- tích ----

/// Phép nhân đã kiểm tràn ở cuối khối `i`: `(thừa số biến, hằng, biến tạm chứa cặp)`.
fn checked_product(b: &Body, i: usize) -> Option<(Local, u128, Local)> {
    let bb = &b.blocks[i];
    let TerminatorKind::Assert {
        cond: Operand::Copy(flag) | Operand::Move(flag),
        expected: false,
        kind: AssertKind::Overflow(BinOp::Mul, ..),
        ..
    } = &bb.terminator.as_ref()?.kind
    else {
        return None;
    };
    if !matches!(flag.projection.as_slice(), [PlaceElem::Field(1, _)]) {
        return None;
    }
    // đọc phép nhân THẬT trong khối, không đọc bản ghi trong `Assert`
    let (at, x, k) = bb.statements.iter().enumerate().find_map(|(at, st)| {
        let StatementKind::Assign(p, Rvalue::CheckedBinaryOp(BinOp::Mul, l, r)) = &st.kind else {
            return None;
        };
        if whole(p) != Some(flag.local) {
            return None;
        }
        match (l, r) {
            (Operand::Const(Const::Int { bits, .. }), o)
            | (o, Operand::Const(Const::Int { bits, .. })) => Some((at, read_whole(o)?, *bits)),
            _ => None,
        }
    })?;
    // sau phép nhân, thừa số và cặp không bị ghi nữa
    bb.statements[at + 1..]
        .iter()
        .all(|st| {
            matches!(
                st.kind,
                StatementKind::StorageLive(l) | StatementKind::StorageDead(l) if l != x && l != flag.local
            )
        })
        .then_some((x, k, flag.local))
}

/// Điểm vào mới của `Assert` ở khối `i` có giữ đúng nghĩa của đích cũ không. Trả `(biến tích, các khối đã dùng)`.
fn product_guard(
    old: &Body,
    new: &Body,
    i: usize,
    target: BasicBlock,
    guard: BasicBlock,
) -> Option<(Local, [usize; 3])> {
    let (x, k, pair) = checked_product(old, i)?;
    // kiểu không dấu: số âm làm `x <= k * x` sai
    unsigned_max(&old.locals[x.index()].ty)?;
    let was = old.blocks.get(target.index())?;
    let lives = was
        .statements
        .iter()
        .take_while(|s| matches!(s.kind, StatementKind::StorageLive(_)))
        .count();
    let copy = was.statements.get(lives)?;
    let StatementKind::Assign(y, Rvalue::Use(Operand::Copy(from) | Operand::Move(from))) =
        &copy.kind
    else {
        return None;
    };
    let y = whole(y)?;
    if y == x
        || from.local != pair
        || !matches!(from.projection.as_slice(), [PlaceElem::Field(0, _)])
    {
        return None;
    }
    let g = new.blocks.get(guard.index())?;
    let (
        TerminatorKind::SwitchInt {
            discr,
            targets,
            otherwise,
        },
        test,
    ) = (&g.terminator.as_ref()?.kind, g.statements.last()?)
    else {
        return None;
    };
    let [(0, never)] = targets.as_slice() else {
        return None;
    };
    let holds = read_whole(discr)?;
    // đúng hình `x <= y` với `k >= 1` thì luôn đúng (`y == k * x` không tràn); hình khác không được nhận dù đúng ở vài giá trị
    let StatementKind::Assign(p, Rvalue::BinaryOp(BinOp::Le, lhs, rhs)) = &test.kind else {
        return None;
    };
    if k == 0 || read_whole(lhs) != Some(x) || read_whole(rhs) != Some(y) {
        return None;
    }
    // `holds` là biến mới, nên phép thử không đè lên gì
    if whole(p) != Some(holds) || holds.index() < old.locals.len() {
        return None;
    }
    // trước phép thử: đúng các `StorageLive` cũ, rồi quên `y` và `holds` (bỏ bớt điều đã biết)
    let before = &g.statements[..g.statements.len() - 1];
    if before.len() < lives || before[..lives] != was.statements[..lives] {
        return None;
    }
    let extra: Vec<&StatementKind> = before[lives..].iter().map(|s| &s.kind).collect();
    if !matches!(
        extra.as_slice(),
        [StatementKind::StorageLive(a), StatementKind::StorageLive(b)] if *a == y && *b == holds
    ) {
        return None;
    }
    let rest = new.blocks.get(otherwise.index())?;
    let end = new.blocks.get(never.index())?;
    let kept: Vec<&Statement> = was.statements[lives + 1..]
        .iter()
        .filter(|s| s.kind != StatementKind::StorageDead(y))
        .collect();
    (end.statements.is_empty()
        && matches!(end.terminator.as_ref()?.kind, TerminatorKind::Unreachable)
        && rest.statements.iter().collect::<Vec<_>>() == kept
        && rest.terminator == was.terminator)
        .then_some((y, [guard.index(), otherwise.index(), never.index()]))
}

/// `new` là `old` thêm các rẽ nhánh `x ≤ k * x` (ADR-M8-36).
pub(crate) fn only_bounds_products(old: &Body, new: &Body) -> bool {
    if !same_frame(old, new) || old.borrows != new.borrows {
        return false;
    }
    let mut added = BTreeSet::new();
    let mut products = BTreeSet::new();
    let mut redirected = BTreeSet::new();
    for i in 0..old.blocks.len() {
        let (Some(a), Some(b)) = (&old.blocks[i].terminator, &new.blocks[i].terminator) else {
            return false;
        };
        let (TerminatorKind::Assert { target, .. }, TerminatorKind::Assert { target: guard, .. }) =
            (&a.kind, &b.kind)
        else {
            continue;
        };
        if target == guard {
            continue;
        }
        let mut back = b.clone();
        if let TerminatorKind::Assert { target: t, .. } = &mut back.kind {
            *t = *target;
        }
        let Some((y, used)) = product_guard(old, new, i, *target, *guard) else {
            return false;
        };
        if back != *a
            || used
                .iter()
                .any(|u| *u < old.blocks.len() || !added.insert(*u))
        {
            return false;
        }
        products.insert(y);
        redirected.insert(i);
    }
    // phần còn lại giống hệt, chỉ được bớt `StorageDead` của các biến tích
    let unchanged = old
        .blocks
        .iter()
        .zip(&new.blocks)
        .enumerate()
        .all(|(i, (a, b))| {
            let kept: Vec<&Statement> = a
                .statements
                .iter()
                .filter(
                    |s| !matches!(s.kind, StatementKind::StorageDead(l) if products.contains(&l)),
                )
                .collect();
            b.statements.iter().collect::<Vec<_>>() == kept
                && (redirected.contains(&i) || a.terminator == b.terminator)
        });
    unchanged && added.len() == new.blocks.len() - old.blocks.len()
}

// ---- phép bit ----

/// `new` là `old` với `shr` theo hằng viết thành phép chia, và sau mỗi `band` có đúng hai rẽ nhánh `d <= a`, `d <= b` (ADR-M8-41).
pub(crate) fn only_expands_bits(t: &TypesOutput, old: &Body, new: &Body) -> bool {
    if !same_frame(old, new) || old.borrows != new.borrows {
        return false;
    }
    let mut used = BTreeSet::new();
    for (i, (a, b)) in old.blocks.iter().zip(&new.blocks).enumerate() {
        if a == b {
            continue;
        }
        let (Some(was), Some(is)) = (&a.terminator, &b.terminator) else {
            return false;
        };
        let TerminatorKind::Call {
            callee: Callee::Fn { node, .. },
            args,
            dest,
            target: Some(after),
            ..
        } = &was.kind
        else {
            return false;
        };
        let (Some(d), [x, y]) = (whole(dest), args.as_slice()) else {
            return false;
        };
        if t.file_name(*node) != "<prelude>" {
            return false;
        }
        let ok = match t.fn_keys.get(node).map(String::as_str) {
            Some("$prelude::shr") => halves(a, b, is, *after, dest, x, y),
            Some("$prelude::band") => {
                // toán hạng phải còn nguyên sau lời gọi
                a.statements == b.statements
                    && [x, y].iter().all(|o| {
                        matches!(o, Operand::Const(_)) || read_whole(o).is_some_and(|l| l != d)
                    })
                    && bounded(t, old, new, i, [x, y], &mut used)
            }
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    used.len() == new.blocks.len() - old.blocks.len()
}

/// Khối mới = khối cũ + `d = a / 2^n` rồi `Goto` đích cũ.
fn halves(
    a: &BlockData,
    b: &BlockData,
    is: &Terminator,
    after: BasicBlock,
    dest: &Place,
    x: &Operand,
    y: &Operand,
) -> bool {
    let Operand::Const(Const::Int { bits: n, .. }) = y else {
        return false;
    };
    let Some((last, before)) = b.statements.split_last() else {
        return false;
    };
    (1..32).contains(n)
        && before == a.statements
        && matches!(&last.kind, StatementKind::Assign(p, Rvalue::BinaryOp(BinOp::Div, l, Operand::Const(Const::Int { bits, .. })))
            if p == dest && l == x && *bits == 1u128 << n)
        && matches!(is.kind, TerminatorKind::Goto(to) if to == after)
}

/// Khối mới `at`: `h = 1 <= v` rồi rẽ nhánh theo `h`; trả `(v, nhánh sai, nhánh đúng)`.
fn at_least_one<'b>(
    old: &Body,
    new: &'b Body,
    at: BasicBlock,
    used: &mut BTreeSet<usize>,
) -> Option<(&'b Operand, BasicBlock, BasicBlock)> {
    if at.index() < old.blocks.len() || !used.insert(at.index()) {
        return None;
    }
    let bb = new.blocks.get(at.index())?;
    let ([test], Some(term)) = (bb.statements.as_slice(), &bb.terminator) else {
        return None;
    };
    let TerminatorKind::SwitchInt {
        discr,
        targets,
        otherwise,
    } = &term.kind
    else {
        return None;
    };
    let [(0, no)] = targets.as_slice() else {
        return None;
    };
    let StatementKind::Assign(
        h,
        Rvalue::BinaryOp(BinOp::Le, Operand::Const(Const::Int { bits: 1, .. }), v),
    ) = &test.kind
    else {
        return None;
    };
    (whole(h)?.index() >= old.locals.len() && read_whole(discr) == whole(h))
        .then_some((v, *no, *otherwise))
}

/// `neg == 0 − a` (mô-đun 2^32) tại lời gọi cuối khối `i`: đi ngược đúng hai khối thẳng hàng, `a` không bị gán ở giữa.
fn complement(t: &TypesOutput, old: &Body, i: usize, neg: &Operand, a: &Operand) -> bool {
    let preds: Vec<usize> = old
        .blocks
        .iter()
        .enumerate()
        .filter(|(_, bb)| {
            bb.terminator
                .as_ref()
                .is_some_and(|x| x.kind.successors().contains(&BasicBlock(i as u32)))
        })
        .map(|(p, _)| p)
        .collect();
    let pred = match preds.as_slice() {
        [p] => Some(*p),
        _ => None,
    };
    let here: Vec<&Statement> = pred
        .into_iter()
        .chain([i])
        .flat_map(|b| &old.blocks[b].statements)
        .collect();
    let def = |l: Local| {
        here.iter().rev().find_map(|st| match &st.kind {
            StatementKind::Assign(p, rv) if whole(p) == Some(l) => Some(rv),
            _ => None,
        })
    };
    // chạy xuôi hai khối và đếm số lần ghi mỗi biến: một biến tạm chỉ còn là bản sao của `s` khi tới lời gọi `band`
    // `s` vẫn ở đúng số lần ghi lúc chép (FB-LOWBIT-3: đối số trước giữ giá trị cũ, đối số sau ghi lại biến)
    let mut count: BTreeMap<Local, u32> = BTreeMap::new();
    let mut copy: BTreeMap<Local, Option<(Local, u32)>> = BTreeMap::new();
    for k in pred.into_iter().chain([i]) {
        for st in &old.blocks[k].statements {
            let StatementKind::Assign(p, rv) = &st.kind else {
                continue;
            };
            let from = match rv {
                Rvalue::Use(o) if whole(p).is_some() => read_whole(o),
                _ => None,
            };
            // bản chép của bản chép tạm giữ nguồn và số lần ghi của bản đầu
            let from = from.map(|s| match copy.get(&s) {
                Some(Some(first))
                    if old.locals.get(s.index()).map(|d| &d.kind)
                        == Some(&gt_mir::LocalKind::Temp) =>
                {
                    *first
                }
                _ => (s, count.get(&s).copied().unwrap_or(0)),
            });
            *count.entry(p.local).or_default() += 1;
            copy.insert(p.local, from);
        }
        if k != i
            && let Some(TerminatorKind::Call { dest, .. }) =
                old.blocks[k].terminator.as_ref().map(|t| &t.kind)
        {
            *count.entry(dest.local).or_default() += 1;
            copy.insert(dest.local, None);
        }
    }
    let origin = |o: &Operand| {
        let l = read_whole(o)?;
        if old.locals.get(l.index())?.kind != gt_mir::LocalKind::Temp {
            return Some(l);
        }
        match copy.get(&l) {
            Some(Some((s, seen))) => (count.get(s).copied().unwrap_or(0) == *seen).then_some(*s),
            _ => Some(l),
        }
    };
    let (Some(x), Some(n)) = (origin(a), origin(neg)) else {
        return false;
    };
    // giá trị đọc qua câu gán chỉ tin được khi không ai mượn biến đó: ghi qua tham chiếu không hiện thành câu gán (FB-LOWBIT-1)
    let borrowed = |l: Local| {
        old.blocks.iter().flat_map(|b| &b.statements).any(
            |st| matches!(&st.kind, StatementKind::Assign(_, Rvalue::Ref(_, _, q)) if q.local == l),
        )
    };
    if def(x).is_some() || borrowed(x) || borrowed(n) {
        return false;
    }
    let made = old.blocks[i]
        .statements
        .iter()
        .rev()
        .find_map(|st| match &st.kind {
            StatementKind::Assign(p, rv) if whole(p) == Some(n) => Some(rv),
            _ => None,
        });
    let Some(Rvalue::BinaryOp(op, l, r)) = made else {
        return false;
    };
    match (op, l, r) {
        (BinOp::SubWrap, Operand::Const(Const::Int { bits: 0, .. }), r) => origin(r) == Some(x),
        (BinOp::AddWrap, l, Operand::Const(Const::Int { bits: 1, .. })) => {
            let Some(Terminator {
                kind:
                    TerminatorKind::Call {
                        callee: Callee::Fn { node, .. },
                        args,
                        dest,
                        ..
                    },
                ..
            }) = pred.and_then(|p| old.blocks[p].terminator.as_ref())
            else {
                return false;
            };
            let [y] = args.as_slice() else {
                return false;
            };
            read_whole(l).is_some()
                && read_whole(l) == whole(dest)
                // kết quả `bnot` phải còn nguyên tới `+% 1`, và lời gọi không ghi đè `a` (FB-LOWBIT-2)
                && whole(dest).is_some_and(|c| c != x && def(c).is_none() && !borrowed(c))
                && t.file_name(*node) == "<prelude>"
                && t.fn_keys.get(node).is_some_and(|k| k == "$prelude::bnot")
                && origin(y) == Some(x)
        }
        _ => false,
    }
}

/// Đích mới của lời gọi là chuỗi hai khối thử `d <= a`, `d <= b` rồi tới đích cũ.
fn bounded(
    t: &TypesOutput,
    old: &Body,
    new: &Body,
    i: usize,
    sides: [&Operand; 2],
    used: &mut BTreeSet<usize>,
) -> bool {
    let (Some(was), Some(is)) = (&old.blocks[i].terminator, &new.blocks[i].terminator) else {
        return false;
    };
    let (
        TerminatorKind::Call {
            target: Some(after),
            dest,
            ..
        },
        TerminatorKind::Call {
            target: Some(first),
            ..
        },
    ) = (&was.kind, &is.kind)
    else {
        return false;
    };
    let mut back = is.clone();
    if let TerminatorKind::Call { target, .. } = &mut back.kind {
        *target = Some(*after);
    }
    if back != *was {
        return false;
    }
    let mut at = *first;
    let mut never = None;
    for side in sides {
        if at.index() < old.blocks.len() || !used.insert(at.index()) {
            return false;
        }
        let Some(bb) = new.blocks.get(at.index()) else {
            return false;
        };
        let (
            [test],
            Some(Terminator {
                kind:
                    TerminatorKind::SwitchInt {
                        discr,
                        targets,
                        otherwise,
                    },
                ..
            }),
        ) = (bb.statements.as_slice(), &bb.terminator)
        else {
            return false;
        };
        let [(0, no)] = targets.as_slice() else {
            return false;
        };
        let StatementKind::Assign(p, Rvalue::BinaryOp(BinOp::Le, l, r)) = &test.kind else {
            return false;
        };
        let same = match (r, side) {
            (Operand::Const(c), Operand::Const(s)) => c == s,
            _ => read_whole(r).is_some() && read_whole(r) == read_whole(side),
        };
        // `p` là biến mới nên phép thử không đè lên gì
        if whole(p).is_none_or(|h| h.index() < old.locals.len())
            || read_whole(discr) != whole(p)
            || read_whole(l) != whole(dest)
            || !same
            || *never.get_or_insert(*no) != *no
        {
            return false;
        }
        at = *otherwise;
    }
    let Some(never) = never else {
        return false;
    };
    // ADR-M8-43: thêm `1 ≤ a ⇒ 1 ≤ d` khi toán hạng kia đúng là `−a`
    if at != *after {
        let Some((a, skip, then)) = at_least_one(old, new, at, used) else {
            return false;
        };
        let other = match (read_whole(sides[0]), read_whole(sides[1]), read_whole(a)) {
            (Some(x), _, Some(g)) if x == g && complement(t, old, i, sides[1], sides[0]) => true,
            (_, Some(y), Some(g)) if y == g && complement(t, old, i, sides[0], sides[1]) => true,
            _ => false,
        };
        let Some((d, no, yes)) = at_least_one(old, new, then, used) else {
            return false;
        };
        if !other || skip != *after || read_whole(d) != whole(dest) || no != never || yes != *after
        {
            return false;
        }
        at = *after;
    }
    at == *after
        && never.index() >= old.blocks.len()
        && used.insert(never.index())
        && new.blocks.get(never.index()).is_some_and(|bb| {
            bb.statements.is_empty()
                && matches!(
                    bb.terminator,
                    Some(Terminator {
                        kind: TerminatorKind::Unreachable,
                        ..
                    })
                )
        })
}

// ---- `+^` ----

/// Đoạn bắt đầu ở `(head, entry)` có gán `dst = min(l + r, max)` rồi tới cùng một khối không. Trả khối đó và các khối đã đi qua.
struct Gadget<'a> {
    new: &'a Body,
    first_new_local: usize,
    first_new_block: usize,
}

impl Gadget<'_> {
    /// Chỉ được ghi vào đích và các biến mới.
    fn step(&self, env: &mut Env, st: &Statement, dst: Local, max: u128) -> Option<()> {
        let StatementKind::Assign(p, _) = &st.kind else {
            return None;
        };
        if p.local != dst && p.local.index() < self.first_new_local {
            return None;
        }
        assign(env, st, max)
    }

    /// Chạy từ `head` (rồi khối `at`) tới khi gặp `stop`, hoặc khi `stop` chưa biết: tới khi `Goto` khỏi khối đầu tiên sau rẽ nhánh.
    #[allow(clippy::too_many_arguments)]
    fn run(
        &self,
        head: &[Statement],
        first: &Terminator,
        env: &mut Env,
        dst: Local,
        max: u128,
        stop: BasicBlock,
        seen: &mut BTreeSet<usize>,
    ) -> Option<()> {
        for st in head {
            self.step(env, st, dst, max)?;
        }
        let mut term = first;
        for _ in 0..8 {
            let next = match &term.kind {
                TerminatorKind::Goto(x) => *x,
                TerminatorKind::SwitchInt {
                    discr,
                    targets,
                    otherwise,
                } => {
                    let v = get(env, discr)?;
                    targets
                        .iter()
                        .find(|(x, _)| *x == v)
                        .map_or(*otherwise, |(_, b)| *b)
                }
                TerminatorKind::Assert {
                    cond,
                    expected,
                    target,
                    ..
                } => {
                    if get(env, cond)? != u128::from(*expected) {
                        return None;
                    }
                    *target
                }
                _ => return None,
            };
            if next == stop {
                return Some(());
            }
            if next.index() < self.first_new_block {
                return None;
            }
            seen.insert(next.index());
            let bb: &BlockData = self.new.blocks.get(next.index())?;
            for st in &bb.statements {
                self.step(env, st, dst, max)?;
            }
            term = bb.terminator.as_ref()?;
        }
        None
    }
}

/// `new` là `old` với mỗi `t = l +^ r` không dấu thay bằng một đoạn tính đúng như vậy (ADR-M8-37).
pub(crate) fn only_expands_saturating(old: &Body, new: &Body) -> bool {
    if !same_frame(old, new) || old.borrows != new.borrows {
        return false;
    }
    let g = Gadget {
        new,
        first_new_local: old.locals.len(),
        first_new_block: old.blocks.len(),
    };
    let mut used = BTreeSet::new();
    for (i, was) in old.blocks.iter().enumerate() {
        let mut statements = was.statements.as_slice();
        let mut at = &new.blocks[i];
        loop {
            let sat = statements.iter().enumerate().find_map(|(k, st)| {
                let StatementKind::Assign(p, Rvalue::BinaryOp(BinOp::AddSat, l, r)) = &st.kind
                else {
                    return None;
                };
                let dst = whole(p)?;
                let max = unsigned_max(&old.locals[dst.index()].ty)?;
                Some((k, dst, l, r, max))
            });
            let Some((k, dst, l, r, max)) = sat else {
                if at.statements != statements || at.terminator != was.terminator {
                    return false;
                }
                break;
            };
            if at.statements.len() < k || at.statements[..k] != statements[..k] {
                return false;
            }
            let (Some(entry), preamble) = (&at.terminator, &at.statements[k..]) else {
                return false;
            };
            // khối nối tiếp: đích `Goto` của nhánh 0 của rẽ nhánh đầu đoạn
            let TerminatorKind::SwitchInt { targets, .. } = &entry.kind else {
                return false;
            };
            let Some((_, side_at)) = targets.first() else {
                return false;
            };
            let Some(side) = new.blocks.get(side_at.index()) else {
                return false;
            };
            let Some(Terminator {
                kind: TerminatorKind::Goto(rest),
                ..
            }) = &side.terminator
            else {
                return false;
            };
            // nhánh này có thể không giá trị nào đi tới (`+^ 0`): nó vẫn chỉ được gán đích và biến mới
            if side_at.index() < old.blocks.len()
                || side.statements.iter().any(|s| {
                    !matches!(&s.kind, StatementKind::Assign(p, _) if p.local == dst || p.local.index() >= old.locals.len())
                })
            {
                return false;
            }
            used.insert(side_at.index());
            let choices = |o: &Operand| match get(&Env::new(), o) {
                Some(v) => vec![v],
                None => edges(max).to_vec(),
            };
            for a in choices(l) {
                for b in choices(r) {
                    let mut env = Env::new();
                    let mut want = [0u128; 2];
                    for (n, (o, v)) in [(l, a), (r, b)].into_iter().enumerate() {
                        if let Operand::Copy(p) | Operand::Move(p) = o {
                            let Some(s) = slot(p) else {
                                return false;
                            };
                            // `x +^ x`: một biến thì một giá trị
                            want[n] = *env.entry(s).or_insert(v);
                        } else {
                            want[n] = v;
                        }
                    }
                    let sum = want[0].saturating_add(want[1]).min(max);
                    if g.run(preamble, entry, &mut env, dst, max, *rest, &mut used)
                        .is_none()
                        || env.get(&(dst, None)) != Some(&sum)
                    {
                        return false;
                    }
                }
            }
            if rest.index() < old.blocks.len() || !used.insert(rest.index()) {
                return false;
            }
            statements = &statements[k + 1..];
            at = &new.blocks[rest.index()];
        }
    }
    used.len() == new.blocks.len() - old.blocks.len()
}

#[cfg(test)]
#[path = "step_check_bit_faults.rs"]
mod bit_faults;

#[cfg(test)]
mod tests {
    use super::{forgets_after_calls, only_bounds_products, only_expands_saturating};
    use crate::copy_check::common;
    use crate::{havoc, saturate, scaled};
    use gt_mir::{BinOp, Body, BorrowKind, Const, Operand, Rvalue, StatementKind, TerminatorKind};
    use gt_types::{IntTy, TypesOutput};

    fn body(src: &str) -> (TypesOutput, Body) {
        let (t, m) = common::mir(src);
        assert!(
            m.report.diagnostics.is_empty(),
            "{:?}",
            common::mir_codes(&m)
        );
        let f = m
            .bodies
            .into_iter()
            .find(|b| b.key.ends_with("::f"))
            .expect("thân f");
        (t, f)
    }

    /// Mọi bản hỏng một chỗ mà `edit` làm được, mỗi bản đúng một chỗ.
    fn broken(new: &Body, edit: impl Fn(&mut Body, usize) -> bool) -> Vec<Body> {
        (0..new.blocks.len())
            .filter_map(|i| {
                let mut b = new.clone();
                edit(&mut b, i).then_some(b)
            })
            .collect()
    }

    #[test]
    fn a_forget_that_is_missing_is_refused_adr_m8_39() {
        let (t, old) = body(
            "▢ P { pos: usize, len: usize }\nƒ g(p: &!P) ! ∅ { p.pos ← 0usize; }\nƒ f(p: &!P) ! ∅ { ⟳ p.pos < p.len ↓ p.len - p.pos { g(&!*p); p.pos ← p.pos + 1usize; } }\nƒ main() ! ∅ { }\n",
        );
        let new = havoc::forget_at_calls(&t, &old).expect("có quên sau lời gọi");
        assert!(forgets_after_calls(&t, &old, &new));
        let bad = broken(&new, |b, i| {
            let n = b.blocks[i].statements.len();
            b.blocks[i]
                .statements
                .retain(|s| !matches!(s.kind, StatementKind::StorageLive(_)));
            i >= old.blocks.len() && b.blocks[i].statements.len() != n
        });
        assert!(!bad.is_empty());
        assert!(bad.iter().all(|b| !forgets_after_calls(&t, &old, b)));
        // mượn đổi thành `&` mà không có lời gọi nào tiêu thụ nó
        let mut bare = old.clone();
        for b in &mut bare.borrows {
            b.kind = BorrowKind::Shared;
        }
        assert!(!forgets_after_calls(&t, &old, &bare));
    }

    #[test]
    fn a_product_bound_that_can_be_false_is_refused_adr_m8_39() {
        let (_, old) = body(
            "ƒ f(m: usize) ! ∅ { μi ≔ 0usize; ⟳ 2usize * i + 1usize < m ↓ m - i { i ← 2usize * i + 1usize; } }\nƒ main() ! ∅ { }\n",
        );
        let new = scaled::bound_products(&old).expect("có tích");
        assert!(only_bounds_products(&old, &new));
        for wrong in [BinOp::Lt, BinOp::Ge] {
            let bad = broken(&new, |b, i| {
                let mut hit = false;
                for s in &mut b.blocks[i].statements {
                    if let StatementKind::Assign(_, Rvalue::BinaryOp(op @ BinOp::Le, ..)) =
                        &mut s.kind
                        && i >= old.blocks.len()
                    {
                        *op = wrong;
                        hit = true;
                    }
                }
                hit
            });
            assert!(!bad.is_empty());
            assert!(
                bad.iter().all(|b| !only_bounds_products(&old, b)),
                "{wrong:?}"
            );
        }
    }

    /// Phép thử đúng ở vài giá trị mẫu mà sai ở giá trị khác (`x != 3`) phải bị bác: thử mẫu không đủ.
    #[test]
    fn a_product_guard_that_only_holds_on_some_values_is_refused_adr_m8_39() {
        let (_, old) = body(
            "ƒ f(m: usize) ! ∅ { μi ≔ 0usize; ⟳ 2usize * i + 1usize < m ↓ m - i { i ← 2usize * i + 1usize; } }\nƒ main() ! ∅ { }\n",
        );
        let new = scaled::bound_products(&old).expect("có tích");
        let bad = broken(&new, |b, i| {
            let mut hit = false;
            for s in &mut b.blocks[i].statements {
                if let StatementKind::Assign(_, Rvalue::BinaryOp(op @ BinOp::Le, _, r)) =
                    &mut s.kind
                    && i >= old.blocks.len()
                {
                    *op = BinOp::Ne;
                    *r = Operand::Const(Const::Int {
                        bits: 3,
                        ty: IntTy::Usize,
                    });
                    hit = true;
                }
            }
            hit
        });
        assert!(!bad.is_empty());
        assert!(bad.iter().all(|b| !only_bounds_products(&old, b)));
    }

    #[test]
    fn a_saturating_sum_written_wrong_is_refused_adr_m8_39() {
        let (_, old) = body(
            "ƒ f(n: usize, p: usize) ! ∅ { μm ≔ 0usize; ⟳ m < n ↓ n - m { m ← m +^ p; m ← m +^ 0usize; } }\nƒ main() ! ∅ { }\n",
        );
        let new = saturate::expand_saturating_add(&old).expect("có +^");
        assert!(only_expands_saturating(&old, &new));
        // cộng 1 thay vì cộng bước
        let bad = broken(&new, |b, i| {
            let mut hit = false;
            for s in &mut b.blocks[i].statements {
                if let StatementKind::Assign(_, Rvalue::CheckedBinaryOp(_, _, r)) = &mut s.kind
                    && i >= old.blocks.len()
                    && let Operand::Copy(_) = r
                {
                    *r = Operand::Const(Const::Int {
                        bits: 1,
                        ty: IntTy::Usize,
                    });
                    hit = true;
                }
            }
            hit
        });
        assert!(!bad.is_empty());
        assert!(bad.iter().all(|b| !only_expands_saturating(&old, b)));
        // hai nhánh đổi chỗ
        let swapped = broken(&new, |b, i| match &mut b.blocks[i].terminator {
            Some(t) => match &mut t.kind {
                TerminatorKind::SwitchInt {
                    targets, otherwise, ..
                } if targets.len() == 1 => {
                    let was = old.blocks.get(i).and_then(|x| x.terminator.as_ref());
                    let changed = !matches!(was, Some(w) if matches!(w.kind, TerminatorKind::SwitchInt { .. }));
                    if changed {
                        std::mem::swap(&mut targets[0].1, otherwise);
                    }
                    changed
                }
                _ => false,
            },
            None => false,
        });
        assert!(!swapped.is_empty());
        assert!(swapped.iter().all(|b| !only_expands_saturating(&old, b)));
    }
}
