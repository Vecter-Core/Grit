//! ADR-M8-45: soát độc lập luật rút `Vec` (ADR-M8-32). Không gọi hàm nào của `drain.rs` và không dùng sự kiện hay tóm tắt của nó.
//!
//! Luật đã nhận vòng cho `Vec` `v`; ở đây chỉ hỏi hai câu thô hơn, mỗi câu tự trả lời từ MIR:
//! 1. **Không gì làm `v` dài ra.** Mọi biến có thể giữ `&!` tới `v` (theo cả thân, không theo luồng) được đánh dấu. Trong vòng, không được
//!    ghi đè `v`, và lời gọi nhận biến đánh dấu phải là năm hàm prelude không làm dài, hay hàm có thân mà xét tiếp cũng vậy.
//! 2. **Mọi đường quay lại đầu vòng đi qua một lời gọi rút `v`**: `truncate` về 0 hay `len − k` (`k ≥ 1`), hoặc hàm mà mọi đường trả về đều
//!    qua một lời gọi như thế hay qua nhánh đã biết `v` rỗng.
//!
//! Dựa vào bộ kiểm mượn: `Vec` khác không trỏ cùng chỗ với `v`. Soát không được thì bỏ chứng từ (chỉ từ chối thêm).

use gt_ast::NodeId;
use gt_mir::{
    BinOp, Body, BorrowKind, Callee, Const, Local, Operand, Place, PlaceElem, Rvalue,
    StatementKind, TerminatorKind,
};
use gt_types::{AdtKind, Ty, TypesOutput};
use std::collections::{BTreeMap, BTreeSet};

/// Năm hàm của prelude không bao giờ làm `Vec` dài ra (test `prelude_methods_trusted_by_the_drain_checker_never_grow`).
const NEVER_GROWS: [&str; 5] = ["len", "truncate", "reserve", "as_slice", "as_mut_slice"];

pub(crate) struct Check<'a> {
    pub(crate) t: &'a TypesOutput,
    pub(crate) keys: &'a BTreeMap<NodeId, String>,
    pub(crate) bodies: &'a BTreeMap<NodeId, &'a Body>,
}

/// Điều một thân làm với những gì được theo dõi.
#[derive(Clone, Copy, Default)]
struct Effect {
    grows: bool,
    shrinks: bool,
}

/// Chỗ được theo dõi: `v` trong thân chứa vòng, hay các tham số nhận `&!` tới nó trong thân được gọi.
struct Watch<'a> {
    place: Option<(Local, &'a [PlaceElem])>,
    marked: BTreeSet<Local>,
}

impl Watch<'_> {
    /// `p` là `v`, chứa `v` hay nằm trong `v`.
    fn over(&self, p: &Place) -> bool {
        self.place.is_some_and(|(l, path)| {
            p.local == l && p.projection.iter().zip(path).all(|(a, b)| a == b)
        })
    }

    fn sees(&self, p: &Place) -> bool {
        self.marked.contains(&p.local) || self.over(p)
    }
}

fn adt_parts(t: &TypesOutput, ty: &Ty) -> Option<Vec<Ty>> {
    let Ty::Adt(def, args) = ty else {
        return None;
    };
    let adt = t.db.adts.get(def)?;
    let mut parts: Vec<Ty> = match &adt.kind {
        AdtKind::Struct(fs) => fs.iter().map(|f| f.ty.clone()).collect(),
        AdtKind::Enum(vs) => vs.iter().flat_map(|v| v.fields.clone()).collect(),
    };
    // tham số kiểu trong trường chính là `args`
    parts.retain(|p| !matches!(p, Ty::Param(_)));
    parts.extend(args.iter().cloned());
    Some(parts)
}

fn is_vec(t: &TypesOutput, ty: &Ty) -> bool {
    matches!(ty, Ty::Adt(def, _) if t.defs().get(def.index()).is_some_and(|d| d.path == "$prelude::Vec"))
}

/// Ghi vào một chỗ kiểu `ty` có thể đổi độ dài một `Vec` nằm TRONG giá trị đó (không tính sau tham chiếu).
fn holds_vec(t: &TypesOutput, ty: &Ty, seen: &mut Vec<Ty>) -> bool {
    match ty {
        Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Str | Ty::Never | Ty::Ref(..) => {
            false
        }
        Ty::Tuple(v) => v.iter().any(|x| holds_vec(t, x, seen)),
        Ty::Array(x, _) | Ty::Slice(x) => holds_vec(t, x, seen),
        Ty::Adt(..) if is_vec(t, ty) => true,
        Ty::Adt(..) if seen.contains(ty) => false,
        Ty::Adt(..) => {
            seen.push(ty.clone());
            adt_parts(t, ty).is_none_or(|p| p.iter().any(|x| holds_vec(t, x, seen)))
        }
        Ty::RawPtr(..) | Ty::Fn(..) | Ty::Param(_) | Ty::Infer(_) | Ty::Err => true,
    }
}

/// Giá trị kiểu `ty` mở được đường GHI tới một `Vec`.
fn reaches_vec(t: &TypesOutput, ty: &Ty, seen: &mut Vec<Ty>) -> bool {
    match ty {
        Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Str | Ty::Never => false,
        Ty::Ref(false, _) => false,
        Ty::Ref(true, x) => holds_vec(t, x, &mut Vec::new()) || reaches_vec(t, x, seen),
        Ty::Tuple(v) => v.iter().any(|x| reaches_vec(t, x, seen)),
        Ty::Array(x, _) | Ty::Slice(x) => reaches_vec(t, x, seen),
        Ty::Adt(..) if seen.contains(ty) => false,
        Ty::Adt(..) => {
            seen.push(ty.clone());
            adt_parts(t, ty).is_none_or(|p| p.iter().any(|x| reaches_vec(t, x, seen)))
        }
        Ty::RawPtr(..) | Ty::Fn(..) | Ty::Param(_) | Ty::Infer(_) | Ty::Err => true,
    }
}

/// Kiểu của một chỗ; `None` khi không đọc được.
fn type_of(b: &Body, p: &Place) -> Option<Ty> {
    let mut ty = b.locals.get(p.local.index())?.ty.clone();
    for e in &p.projection {
        ty = match (e, ty) {
            (PlaceElem::Deref, Ty::Ref(_, x)) => *x,
            (PlaceElem::Field(_, f), _) => f.clone(),
            (PlaceElem::Index(_), Ty::Array(x, _) | Ty::Slice(x)) => *x,
            _ => return None,
        };
    }
    Some(ty)
}

fn operands(rv: &Rvalue) -> Vec<&Operand> {
    match rv {
        Rvalue::Use(o)
        | Rvalue::Repeat(o, _)
        | Rvalue::Cast(o, _)
        | Rvalue::CastFits(o, _)
        | Rvalue::UnaryOp(_, o) => vec![o],
        Rvalue::BinaryOp(_, a, b) | Rvalue::CheckedBinaryOp(_, a, b) => vec![a, b],
        Rvalue::Aggregate(_, os) => os.iter().collect(),
        Rvalue::Len(_) | Rvalue::Discriminant(_) | Rvalue::Ref(..) => Vec::new(),
    }
}

fn place_of(o: &Operand) -> Option<&Place> {
    match o {
        Operand::Copy(p) | Operand::Move(p) => Some(p),
        Operand::Const(_) => None,
    }
}

impl Check<'_> {
    /// Đánh dấu mọi biến có thể giữ đường ghi tới chỗ đang theo dõi, tới khi không thêm được nữa.
    fn mark(&self, b: &Body, w: &mut Watch<'_>) {
        let carries = |l: Local| {
            b.locals
                .get(l.index())
                .is_none_or(|d| reaches_vec(self.t, &d.ty, &mut Vec::new()))
        };
        loop {
            let before = w.marked.len();
            for bb in &b.blocks {
                for st in &bb.statements {
                    let StatementKind::Assign(dst, rv) = &st.kind else {
                        continue;
                    };
                    let from = match rv {
                        Rvalue::Ref(_, BorrowKind::Unique, p) => w.sees(p),
                        _ => operands(rv)
                            .into_iter()
                            .filter_map(place_of)
                            .any(|p| w.sees(p)),
                    };
                    if from && carries(dst.local) {
                        w.marked.insert(dst.local);
                    }
                }
                if let Some(TerminatorKind::Call { args, dest, .. }) =
                    bb.terminator.as_ref().map(|x| &x.kind)
                    && args.iter().filter_map(place_of).any(|p| w.sees(p))
                    && carries(dest.local)
                {
                    w.marked.insert(dest.local);
                }
            }
            if w.marked.len() == before {
                return;
            }
        }
    }

    /// Một lời gọi làm gì với chỗ đang theo dõi.
    fn call(
        &self,
        b: &Body,
        callee: &Callee,
        args: &[Operand],
        w: &Watch<'_>,
        seen: &mut BTreeSet<(NodeId, Vec<usize>)>,
    ) -> Effect {
        let given: Vec<usize> = args
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                place_of(a).is_some_and(|p| {
                    w.sees(p)
                        && type_of(b, p).is_none_or(|ty| reaches_vec(self.t, &ty, &mut Vec::new()))
                })
            })
            .map(|(i, _)| i)
            .collect();
        if given.is_empty() {
            return Effect::default();
        }
        let unknown = Effect {
            grows: true,
            shrinks: true,
        };
        let Callee::Fn { node, .. } = callee else {
            return unknown;
        };
        let Some(key) = self.keys.get(node) else {
            return unknown;
        };
        if self.t.file_name(*node) == "<prelude>" && key.starts_with("$prelude::Vec<") {
            let name = key.rsplit("::").next().unwrap_or_default();
            return Effect {
                grows: !NEVER_GROWS.contains(&name),
                shrinks: name == "truncate" && args.get(1).is_some_and(|a| self.cuts(b, a, w)),
            };
        }
        let Some(inner) = self.bodies.get(node) else {
            return unknown;
        };
        // đệ quy: lượt đang xét tự trả lời (không tính là rút); lớn lên chỉ đến từ một lời gọi hay phép ghi thật ở đâu đó
        if !seen.insert((*node, given.clone())) {
            return Effect::default();
        }
        let mut sub = Watch {
            place: None,
            marked: given
                .iter()
                .map(|i| Local(u32::try_from(*i + 1).unwrap_or(u32::MAX)))
                .collect(),
        };
        self.mark(inner, &mut sub);
        let effects: Vec<Effect> = (0..inner.blocks.len())
            .map(|i| self.block(inner, i, &sub, seen))
            .collect();
        // đường từ khối vào tới `Return` không rút và không qua nhánh "`v` rỗng"
        let empty = self.empty_edges(inner, &sub);
        let mut done = BTreeSet::new();
        let mut stack = vec![0usize];
        let mut dry = false;
        while let Some(x) = stack.pop() {
            if effects.get(x).is_some_and(|e| e.shrinks) || !done.insert(x) {
                continue;
            }
            let Some(term) = inner.blocks.get(x).and_then(|b| b.terminator.as_ref()) else {
                return unknown;
            };
            dry |= matches!(term.kind, TerminatorKind::Return);
            stack.extend(
                term.kind
                    .successors()
                    .iter()
                    .map(|s| s.index())
                    .filter(|&y| !empty.contains(&(x, y))),
            );
        }
        let out = Effect {
            grows: effects.iter().any(|e| e.grows),
            shrinks: !dry,
        };
        // gỡ khỏi chồng: cùng hàm được gọi ở chỗ khác phải được xét lại đầy đủ
        seen.remove(&(*node, given));
        out
    }

    /// Biến giữ `v.len()` (mượn `v` rồi gọi `len` của prelude, hay chép từ biến như thế).
    fn lengths(&self, b: &Body, w: &Watch<'_>) -> BTreeSet<Local> {
        let assigns = || {
            b.blocks
                .iter()
                .flat_map(|bb| &bb.statements)
                .filter_map(|st| match &st.kind {
                    StatementKind::Assign(dst, rv) if dst.projection.is_empty() => {
                        Some((dst.local, rv))
                    }
                    _ => None,
                })
        };
        let refs: BTreeSet<Local> = assigns()
            .filter(|(_, rv)| matches!(rv, Rvalue::Ref(_, _, p) if w.sees(p)))
            .map(|(l, _)| l)
            .collect();
        let mut out: BTreeSet<Local> = b
            .blocks
            .iter()
            .filter_map(|bb| match bb.terminator.as_ref().map(|x| &x.kind) {
                Some(TerminatorKind::Call {
                    callee: Callee::Fn { node, .. },
                    args,
                    dest,
                    ..
                }) if dest.projection.is_empty()
                    && self.t.file_name(*node) == "<prelude>"
                    && self.keys.get(node).is_some_and(|k| {
                        k.starts_with("$prelude::Vec<") && k.ends_with("::len")
                    })
                    && args.first().and_then(place_of).is_some_and(|p| {
                        refs.contains(&p.local) || w.marked.contains(&p.local)
                    }) =>
                {
                    Some(dest.local)
                }
                _ => None,
            })
            .collect();
        loop {
            let before = out.len();
            for (l, rv) in assigns() {
                if let Rvalue::Use(o) = rv
                    && place_of(o)
                        .is_some_and(|p| p.projection.is_empty() && out.contains(&p.local))
                {
                    out.insert(l);
                }
            }
            if out.len() == before {
                return out;
            }
        }
    }

    /// Các cạnh chỉ đi khi `v` rỗng: rẽ theo phép so `v.len()` với 0 hay 1.
    fn empty_edges(&self, b: &Body, w: &Watch<'_>) -> BTreeSet<(usize, usize)> {
        let lengths = self.lengths(b, w);
        let len = |o: &Operand| {
            place_of(o).is_some_and(|p| p.projection.is_empty() && lengths.contains(&p.local))
        };
        let int = |o: &Operand| match o {
            Operand::Const(Const::Int { bits, .. }) => Some(*bits),
            _ => None,
        };
        let mut out = BTreeSet::new();
        for (i, bb) in b.blocks.iter().enumerate() {
            let Some(TerminatorKind::SwitchInt {
                discr,
                targets,
                otherwise,
            }) = bb.terminator.as_ref().map(|x| &x.kind)
            else {
                continue;
            };
            let [(0, no)] = targets.as_slice() else {
                continue;
            };
            let test = bb.statements.iter().rev().find_map(|st| match &st.kind {
                StatementKind::Assign(p, Rvalue::BinaryOp(op, x, y))
                    if place_of(discr) == Some(p) =>
                {
                    Some((*op, x, y))
                }
                _ => None,
            });
            let Some((op, x, y)) = test else {
                continue;
            };
            // giá trị của phép so khi `v` rỗng, và nó có CHỈ đúng/sai khi rỗng không
            let empty_is = match (op, len(x), int(y), len(y), int(x)) {
                (BinOp::Eq, true, Some(0), ..) | (BinOp::Eq, .., true, Some(0)) => Some(true),
                (BinOp::Le, true, Some(0), ..) | (BinOp::Lt, true, Some(1), ..) => Some(true),
                (BinOp::Ne, true, Some(0), ..) | (BinOp::Ne, .., true, Some(0)) => Some(false),
                (BinOp::Gt, true, Some(0), ..) | (BinOp::Ge, true, Some(1), ..) => Some(false),
                (BinOp::Lt, _, _, true, Some(0)) | (BinOp::Le, _, _, true, Some(1)) => Some(false),
                _ => None,
            };
            if let Some(truth) = empty_is {
                let to = if truth { otherwise } else { no };
                out.insert((i, to.index()));
            }
        }
        out
    }

    /// `truncate(0)` hay `truncate(len − k)` với `k ≥ 1`: mọi phép gán vào đối số đều có dạng đó.
    fn cuts(&self, b: &Body, arg: &Operand, w: &Watch<'_>) -> bool {
        if matches!(arg, Operand::Const(Const::Int { bits: 0, .. })) {
            return true;
        }
        let lengths = self.lengths(b, w);
        let Some(mut l) = place_of(arg)
            .filter(|p| p.projection.is_empty())
            .map(|p| p.local)
        else {
            return false;
        };
        let only = |l: Local| {
            let mut all = b
                .blocks
                .iter()
                .flat_map(|bb| &bb.statements)
                .filter_map(|st| match &st.kind {
                    StatementKind::Assign(p, rv) if p.local == l && p.projection.is_empty() => {
                        Some(rv)
                    }
                    _ => None,
                });
            let first = all.next();
            first.filter(|_| all.next().is_none())
        };
        for _ in 0..8 {
            match only(l) {
                Some(Rvalue::Use(o)) => {
                    let Some(p) = place_of(o) else {
                        return false;
                    };
                    match p.projection.as_slice() {
                        [] => l = p.local,
                        [PlaceElem::Field(0, _)] => {
                            return matches!(
                                only(p.local),
                                Some(Rvalue::CheckedBinaryOp(BinOp::Sub, a, Operand::Const(Const::Int { bits: 1.., .. })))
                                    if place_of(a).is_some_and(|a| a.projection.is_empty() && lengths.contains(&a.local))
                            );
                        }
                        _ => return false,
                    }
                }
                _ => return false,
            }
        }
        false
    }

    /// Một khối làm gì với chỗ đang theo dõi.
    fn block(
        &self,
        b: &Body,
        i: usize,
        w: &Watch<'_>,
        seen: &mut BTreeSet<(NodeId, Vec<usize>)>,
    ) -> Effect {
        let mut out = Effect::default();
        let Some(bb) = b.blocks.get(i) else {
            return out;
        };
        let overwrites = |p: &Place| {
            (w.over(p) || (w.marked.contains(&p.local) && p.has_deref()))
                && type_of(b, p).is_none_or(|ty| holds_vec(self.t, &ty, &mut Vec::new()))
        };
        for st in &bb.statements {
            match &st.kind {
                StatementKind::Assign(dst, _) => out.grows |= overwrites(dst),
                StatementKind::Wipe(p) => out.grows |= overwrites(p),
                StatementKind::FakeRead(..)
                | StatementKind::StorageLive(_)
                | StatementKind::StorageDead(_)
                | StatementKind::Nop => {}
            }
        }
        if let Some(TerminatorKind::Call {
            callee, args, dest, ..
        }) = bb.terminator.as_ref().map(|x| &x.kind)
        {
            let e = self.call(b, callee, args, w, seen);
            out.grows |= e.grows || overwrites(dest);
            out.shrinks |= e.shrinks;
        }
        out
    }

    /// Chứng từ "vòng tại `head` rút `v`" có đứng được không.
    pub(crate) fn confirms(&self, b: &Body, head: usize, v: Local, path: &[PlaceElem]) -> bool {
        let succ = |i: usize| -> Vec<usize> {
            b.blocks
                .get(i)
                .and_then(|x| x.terminator.as_ref())
                .map_or_else(Vec::new, |t| {
                    t.kind.successors().iter().map(|s| s.index()).collect()
                })
        };
        // vòng tự nhiên: cạnh lùi xuất phát từ khối chỉ tới được qua `head`
        let reach = |from: usize, cut: &dyn Fn(usize) -> bool| {
            let mut seen = BTreeSet::new();
            let mut stack = vec![from];
            while let Some(x) = stack.pop() {
                if !cut(x) && seen.insert(x) {
                    stack.extend(succ(x));
                }
            }
            seen
        };
        let outside = reach(0, &|x| x == head);
        let latches: Vec<usize> = (0..b.blocks.len())
            .filter(|&u| succ(u).contains(&head) && !outside.contains(&u))
            .collect();
        let mut region = BTreeSet::from([head]);
        let mut stack = latches.clone();
        while let Some(x) = stack.pop() {
            if region.insert(x) {
                stack.extend(
                    (0..b.blocks.len()).filter(|&p| !outside.contains(&p) && succ(p).contains(&x)),
                );
            }
        }
        let mut w = Watch {
            place: Some((v, path)),
            marked: BTreeSet::new(),
        };
        self.mark(b, &mut w);
        let effects: BTreeMap<usize, Effect> = region
            .iter()
            .map(|&i| (i, self.block(b, i, &w, &mut BTreeSet::new())))
            .collect();
        if latches.is_empty() || effects.values().any(|e| e.grows) {
            return false;
        }
        // đi từ đầu vòng mà không qua khối rút nào: tới được cạnh lùi nghĩa là có một lượt không rút
        let dry = reach(head, &|x| {
            !region.contains(&x) || effects.get(&x).is_some_and(|e| e.shrinks)
        });
        !latches.iter().any(|u| dry.contains(u))
    }
}
