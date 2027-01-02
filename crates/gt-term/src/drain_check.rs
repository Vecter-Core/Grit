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
    BinOp, Body, BorrowKind, Callee, Const, Local, LocalKind, Operand, Place, PlaceElem, Rvalue,
    StatementKind, TerminatorKind, UnOp,
};
use gt_types::{AdtKind, Ty, TypesOutput};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

/// Năm hàm của prelude không bao giờ làm `Vec` dài ra (test `prelude_methods_trusted_by_the_drain_checker_never_grow`).
const NEVER_GROWS: [&str; 5] = ["len", "truncate", "reserve", "as_slice", "as_mut_slice"];

pub(crate) struct Check<'a> {
    pub(crate) t: &'a TypesOutput,
    pub(crate) keys: &'a BTreeMap<NodeId, String>,
    pub(crate) bodies: &'a BTreeMap<NodeId, &'a Body>,
    pub(crate) memo: Memo,
}

/// Số thân được đi vào tối đa cho một chứng từ: chốt chặn cho chu trình gọi, nơi kết quả không được nhớ.
const MAX_VISITS: u32 = 2_000;

/// Kết quả đã tính của thân được gọi: không phụ thuộc `v` hay nơi gọi, nên mỗi thân chỉ xét một lần.
#[derive(Default)]
pub(crate) struct Memo {
    effects: RefCell<BTreeMap<(NodeId, Vec<usize>), Effect>>,
    /// giá trị trả về của hàm bọc; có sẵn `None` trong lúc đang đọc (đệ quy)
    returns: RefCell<BTreeMap<NodeId, Option<Val>>>,
    /// số lần gặp lại một thân đang xét: có thì kết quả còn tạm, không nhớ
    cycles: Cell<u32>,
    visits: Cell<u32>,
}

impl Memo {
    fn visit(&self) -> bool {
        self.visits.set(self.visits.get().saturating_add(1));
        self.visits.get() <= MAX_VISITS
    }
}

const MAX_WRAPPERS: u32 = 16;

/// Điều biết chắc về một biến.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Val {
    /// `v.len()` (có thể của lúc trước: không `Vec` nào ở đây dài ra)
    Len,
    /// biến đúng ⇔ (`v` rỗng) == `bool`
    EmptyIs(bool),
}

enum Def<'b> {
    Value(&'b Rvalue),
    Call(&'b Callee, &'b [Operand]),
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
    /// đầu vòng đang soát (chỉ ở thân chứa vòng): độ dài đọc từ trước vòng không được tính
    head: Option<usize>,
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

/// Điều cần đúng cho mọi định nghĩa tới được một chỗ.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Want {
    /// `v.len()`
    Len,
    /// `v.len() − k`, `k ≥ 1`
    Below,
    /// cặp (kết quả, tràn) của `v.len() − k`
    Pair,
}

/// Lần ngược theo luồng điều khiển tới mọi định nghĩa của một biến.
struct Back<'b> {
    b: &'b Body,
    /// biến mà mọi định nghĩa là độ dài (kể cả qua hàm bọc)
    lengths: BTreeSet<Local>,
    lent: BTreeSet<Local>,
    preds: Vec<Vec<usize>>,
    /// khối kết thúc bằng một lời gọi trả độ dài của `v`
    measured: BTreeSet<usize>,
    head: Option<usize>,
}

impl Back<'_> {
    /// Trước câu lệnh `upto` của khối `at`, `l` chắc chắn thoả `want`. Dùng danh sách việc chứ không đệ quy: thân dài không làm tràn ngăn xếp.
    fn holds(&self, at: usize, upto: usize, l: Local, want: Want) -> bool {
        let mut todo = vec![(at, upto, l, want)];
        // mọi việc đều phải đúng, nên gặp lại (vòng) thì bỏ qua: các đường vào nó đã nằm trong danh sách
        let mut seen = BTreeSet::new();
        while let Some((at, upto, l, want)) = todo.pop() {
            if self.lent.contains(&l) || is_arg(self.b, l) {
                return false;
            }
            if want == Want::Len && self.lengths.contains(&l) {
                continue;
            }
            let Some(bb) = self.b.blocks.get(at) else {
                return false;
            };
            let last = bb
                .statements
                .iter()
                .enumerate()
                .take(upto)
                .rev()
                .find_map(|(i, st)| match &st.kind {
                    StatementKind::Assign(p, rv) if p.local == l => Some((i, p, rv)),
                    _ => None,
                });
            if let Some((i, p, rv)) = last {
                if !p.projection.is_empty() {
                    return false;
                }
                let next = match rv {
                    Rvalue::Use(o) => {
                        place_of(o).and_then(|q| match (q.projection.as_slice(), want) {
                            ([], _) => Some((q.local, want)),
                            ([PlaceElem::Field(0, _)], Want::Below) => Some((q.local, Want::Pair)),
                            _ => None,
                        })
                    }
                    Rvalue::CheckedBinaryOp(
                        BinOp::Sub,
                        a,
                        Operand::Const(Const::Int { bits: 1.., .. }),
                    ) if want == Want::Pair => place_of(a)
                        .filter(|a| a.projection.is_empty())
                        .map(|a| (a.local, Want::Len)),
                    _ => None,
                };
                let Some((l, want)) = next else {
                    return false;
                };
                todo.push((at, i, l, want));
                continue;
            }
            // không gán trong khối: mọi khối đi trước; đi ngược qua đầu vòng là ra khỏi lượt đang xét
            if at == 0 || self.head == Some(at) {
                return false;
            }
            for &from in self.preds.get(at).map_or(&[][..], Vec::as_slice) {
                if !seen.insert((from, l, want)) {
                    continue;
                }
                let Some(before) = self.b.blocks.get(from) else {
                    return false;
                };
                // lời gọi ghi `l`: chỉ lời gọi trả độ dài là chấp nhận được
                if let Some(TerminatorKind::Call { dest, .. }) =
                    before.terminator.as_ref().map(|t| &t.kind)
                    && dest.local == l
                {
                    if want != Want::Len
                        || !dest.projection.is_empty()
                        || !self.measured.contains(&from)
                    {
                        return false;
                    }
                    continue;
                }
                todo.push((from, before.statements.len(), l, want));
            }
        }
        true
    }
}

/// Giá trị của phép so khi `v` rỗng; chỉ nhận phép so đúng/sai RIÊNG cho trường hợp rỗng.
fn empty_truth(
    op: BinOp,
    len_x: bool,
    y: Option<u128>,
    len_y: bool,
    x: Option<u128>,
) -> Option<bool> {
    match (op, len_x, y, len_y, x) {
        (BinOp::Eq, true, Some(0), ..) | (BinOp::Eq, .., true, Some(0)) => Some(true),
        (BinOp::Le, true, Some(0), ..) | (BinOp::Lt, true, Some(1), ..) => Some(true),
        (BinOp::Ne, true, Some(0), ..) | (BinOp::Ne, .., true, Some(0)) => Some(false),
        (BinOp::Gt, true, Some(0), ..) | (BinOp::Ge, true, Some(1), ..) => Some(false),
        (BinOp::Lt, _, _, true, Some(0)) | (BinOp::Le, _, _, true, Some(1)) => Some(false),
        _ => None,
    }
}

fn is_arg(b: &Body, l: Local) -> bool {
    b.locals
        .get(l.index())
        .is_some_and(|d| matches!(d.kind, LocalKind::Arg(_)))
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
        let site = (*node, given.clone());
        if let Some(known) = self.memo.effects.borrow().get(&site) {
            return *known;
        }
        if !seen.insert(site.clone()) {
            self.memo
                .cycles
                .set(self.memo.cycles.get().saturating_add(1));
            return Effect::default();
        }
        if !self.memo.visit() {
            seen.remove(&site);
            return unknown;
        }
        let cycles = self.memo.cycles.get();
        let mut sub = Watch {
            place: None,
            head: None,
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
        seen.remove(&site);
        if cycles == self.memo.cycles.get() {
            self.memo.effects.borrow_mut().insert(site, out);
        }
        out
    }

    /// Biến chắc chắn giữ `v.len()` hay câu trả lời "`v` có rỗng không": MỌI định nghĩa của nó cùng một dạng, và nó không bị mượn `&!`.
    fn values(&self, b: &Body, w: &Watch<'_>, depth: u32) -> BTreeMap<Local, Val> {
        let mut defs: BTreeMap<Local, Vec<Def<'_>>> = BTreeMap::new();
        let mut refs = BTreeSet::new();
        let mut written = BTreeSet::new();
        for bb in &b.blocks {
            for st in &bb.statements {
                if let StatementKind::Assign(dst, rv) = &st.kind {
                    if let Rvalue::Ref(_, kind, p) = rv {
                        if w.sees(p) {
                            refs.insert(dst.local);
                        }
                        if *kind == BorrowKind::Unique {
                            written.insert(p.local);
                        }
                    }
                    if dst.projection.is_empty() {
                        defs.entry(dst.local).or_default().push(Def::Value(rv));
                    } else {
                        written.insert(dst.local);
                    }
                }
            }
            if let Some(TerminatorKind::Call {
                callee, args, dest, ..
            }) = bb.terminator.as_ref().map(|x| &x.kind)
                && dest.projection.is_empty()
            {
                defs.entry(dest.local)
                    .or_default()
                    .push(Def::Call(callee, args));
            }
        }
        let mut out: BTreeMap<Local, Val> = BTreeMap::new();
        loop {
            let before = out.len();
            for (l, all) in &defs {
                // tham số còn có giá trị lúc vào, không nằm trong `defs`
                if out.contains_key(l) || written.contains(l) || is_arg(b, *l) {
                    continue;
                }
                let mut vals = all.iter().map(|d| self.value(d, &out, &refs, w, depth));
                if let Some(Some(first)) = vals.next()
                    && vals.all(|v| v == Some(first))
                {
                    out.insert(*l, first);
                }
            }
            if out.len() == before {
                return out;
            }
        }
    }

    fn value(
        &self,
        d: &Def<'_>,
        known: &BTreeMap<Local, Val>,
        refs: &BTreeSet<Local>,
        w: &Watch<'_>,
        depth: u32,
    ) -> Option<Val> {
        let of = |o: &Operand| {
            place_of(o)
                .filter(|p| p.projection.is_empty())
                .and_then(|p| known.get(&p.local).copied())
        };
        let int = |o: &Operand| match o {
            Operand::Const(Const::Int { bits, .. }) => Some(*bits),
            _ => None,
        };
        match d {
            Def::Value(Rvalue::Use(o)) => of(o),
            Def::Value(Rvalue::UnaryOp(UnOp::Not, o)) => match of(o)? {
                Val::EmptyIs(x) => Some(Val::EmptyIs(!x)),
                Val::Len => None,
            },
            Def::Value(Rvalue::BinaryOp(op, x, y)) => {
                let len = |o: &Operand| of(o) == Some(Val::Len);
                let truth = empty_truth(*op, len(x), int(y), len(y), int(x))?;
                Some(Val::EmptyIs(truth))
            }
            Def::Value(_) => None,
            Def::Call(callee, args) => {
                let Callee::Fn { node, .. } = callee else {
                    return None;
                };
                // đối số duy nhất là `v` (hay tham chiếu tới nó)
                let [arg] = args else {
                    return None;
                };
                place_of(arg).filter(|p| refs.contains(&p.local) || w.sees(p))?;
                let key = self.keys.get(node)?;
                if self.t.file_name(*node) == "<prelude>" && key.starts_with("$prelude::Vec<") {
                    return key.ends_with("::len").then_some(Val::Len);
                }
                // hàm bọc: đọc giá trị trả về từ thân nó
                let inner = self.bodies.get(node)?;
                if let Some(known) = self.memo.returns.borrow().get(node) {
                    return *known;
                }
                if depth >= MAX_WRAPPERS || !self.memo.visit() {
                    return None;
                }
                self.memo.returns.borrow_mut().insert(*node, None);
                let param = Watch {
                    place: None,
                    head: None,
                    marked: BTreeSet::from([Local(1)]),
                };
                let out = self
                    .values(inner, &param, depth + 1)
                    .get(&Local(0))
                    .copied();
                self.memo.returns.borrow_mut().insert(*node, out);
                out
            }
        }
    }

    /// Các cạnh chỉ đi khi `v` rỗng.
    fn empty_edges(&self, b: &Body, w: &Watch<'_>) -> BTreeSet<(usize, usize)> {
        let values = self.values(b, w, 0);
        let back = self.back(b, w);
        // phép so trong chính khối rẽ, với biến được gán nhiều lần: lần ngược từ chỗ so
        let here = |i: usize, d: Local| {
            let (at, st) =
                b.blocks[i].statements.iter().enumerate().rev().find(
                    |(_, st)| matches!(&st.kind, StatementKind::Assign(p, _) if p.local == d),
                )?;
            let StatementKind::Assign(_, Rvalue::BinaryOp(op, x, y)) = &st.kind else {
                return None;
            };
            let len = |o: &Operand| {
                place_of(o).is_some_and(|p| {
                    p.projection.is_empty() && back.holds(i, at, p.local, Want::Len)
                })
            };
            let int = |o: &Operand| match o {
                Operand::Const(Const::Int { bits, .. }) => Some(*bits),
                _ => None,
            };
            empty_truth(*op, len(x), int(y), len(y), int(x))
        };
        b.blocks
            .iter()
            .enumerate()
            .filter_map(|(i, bb)| {
                let TerminatorKind::SwitchInt {
                    discr,
                    targets,
                    otherwise,
                } = &bb.terminator.as_ref()?.kind
                else {
                    return None;
                };
                let [(0, no)] = targets.as_slice() else {
                    return None;
                };
                let p = place_of(discr).filter(|p| p.projection.is_empty())?;
                let truth = match values.get(&p.local) {
                    Some(Val::EmptyIs(truth)) => *truth,
                    _ => here(i, p.local)?,
                };
                Some((i, if truth { otherwise } else { no }.index()))
            })
            .collect()
    }

    /// Bộ lần ngược của một thân.
    fn back<'b>(&self, b: &'b Body, w: &Watch<'_>) -> Back<'b> {
        // ở thân chứa vòng phải lần tới nơi đọc độ dài, để biết nó nằm trong vòng
        let lengths = match w.head {
            Some(_) => BTreeSet::new(),
            None => self
                .values(b, w, 0)
                .into_iter()
                .filter_map(|(l, v)| (v == Val::Len).then_some(l))
                .collect(),
        };
        let lent = b
            .blocks
            .iter()
            .flat_map(|bb| &bb.statements)
            .filter_map(|st| match &st.kind {
                StatementKind::Assign(_, Rvalue::Ref(_, BorrowKind::Unique, p)) => Some(p.local),
                _ => None,
            })
            .collect();
        let mut preds = vec![Vec::new(); b.blocks.len()];
        for (i, bb) in b.blocks.iter().enumerate() {
            for s in bb.terminator.iter().flat_map(|t| t.kind.successors()) {
                if let Some(into) = preds.get_mut(s.index()) {
                    into.push(i);
                }
            }
        }
        let refs = b
            .blocks
            .iter()
            .flat_map(|bb| &bb.statements)
            .filter_map(|st| match &st.kind {
                StatementKind::Assign(dst, Rvalue::Ref(_, _, p)) if w.sees(p) => Some(dst.local),
                _ => None,
            })
            .collect();
        let none = BTreeMap::new();
        let measured = (0..b.blocks.len())
            .filter(|&i| {
                matches!(
                    b.blocks[i].terminator.as_ref().map(|t| &t.kind),
                    Some(TerminatorKind::Call { callee, args, .. })
                        if self.value(&Def::Call(callee, args), &none, &refs, w, 0) == Some(Val::Len)
                )
            })
            .collect();
        Back {
            head: w.head,
            measured,
            b,
            lengths,
            lent,
            preds,
        }
    }

    /// `truncate(0)` hay `truncate(len − k)` với `k ≥ 1`: mọi phép gán vào đối số đều có dạng đó.
    fn cuts(&self, b: &Body, arg: &Operand, w: &Watch<'_>) -> bool {
        if matches!(arg, Operand::Const(Const::Int { bits: 0, .. })) {
            return true;
        }
        let Some(l) = place_of(arg)
            .filter(|p| p.projection.is_empty())
            .map(|p| p.local)
        else {
            return false;
        };
        let back = self.back(b, w);
        // khối chứa lời gọi: mọi khối kết thúc bằng `truncate` với đúng đối số này
        (0..b.blocks.len())
            .filter(|&i| {
                matches!(
                    b.blocks[i].terminator.as_ref().map(|t| &t.kind),
                    Some(TerminatorKind::Call { args, .. }) if args.get(1) == Some(arg)
                )
            })
            .all(|i| back.holds(i, b.blocks[i].statements.len(), l, Want::Below))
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
        self.memo.visits.set(0);
        let mut w = Watch {
            place: Some((v, path)),
            head: Some(head),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::copy_check::common;

    /// Gọi thẳng bộ soát (luật rút `Vec` đã bác các chương trình này, nên không test được qua `check_termination`).
    fn confirmed(body: &str) -> bool {
        let src = format!("ƒ f<'a>(v: &!Vec<'a, u64>) ! ∅ {{ {body} }}\nƒ main() ! ∅ {{ }}\n");
        let (t, m) = common::mir(&src);
        let info = gt_oblig::driver::build_prog_info(&t, &m);
        let bodies = m.bodies.iter().map(|b| (b.node, b)).collect();
        let check = Check {
            t: &t,
            keys: &info.keys,
            bodies: &bodies,
            memo: Memo::default(),
        };
        let f = m
            .bodies
            .iter()
            .find(|b| b.key == "main::f")
            .expect("thân f");
        let head = f.loops.last().expect("một vòng").head.index();
        check.confirms(f, head, Local(1), &[PlaceElem::Deref])
    }

    #[test]
    fn a_length_read_before_the_loop_is_not_a_cut_adr_m8_45() {
        assert!(confirmed(
            "⟳ v.len() > 0usize { n ≔ v.len(); v.truncate(n - 1usize); }"
        ));
        assert!(!confirmed(
            "n ≔ v.len(); ⎇ n == 0usize { ⏎; } ⟳ v.len() > 0usize { v.truncate(n - 1usize); }"
        ));
        assert!(!confirmed(
            "μn ≔ v.len(); ⟳ v.len() > 0usize { ⎇ n > 0usize { n ← n - 1usize; } v.truncate(n); }"
        ));
    }
}
