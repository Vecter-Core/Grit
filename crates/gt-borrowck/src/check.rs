//! Khoản vay hiệu lực, kiểm truy cập (E0402/E0403/E0404/E0405/E0406), dùng sau move và move bất hợp lệ (E0401/E0407).
use crate::solve::Points;
use gt_dataflow::{Analysis, BitSet, Direction, MaybeUninit, MovePaths, solve};
use gt_diag::{Code, Diagnostic};
use gt_mir::types::place_ty;
use gt_mir::*;
use gt_span::Span;
use gt_types::{Lang, Ty, TypeDb, TypesOutput};
use std::collections::BTreeSet;

// ======================= khoản vay trong phạm vi =======================

/// Tập khoản vay còn hiệu lực (tiến, hợp): sinh ở `Ref`; chết khi điểm hiện tại ngoài region của nó, khi gán đè local gốc
/// (các khoản vay đi QUA `*` của chỗ đó), hoặc `StorageDead` của local gốc.
pub(crate) struct LoanScope<'a> {
    pub body: &'a Body,
    pub pts: &'a Points,
    /// `live(khoản vay, điểm)`: NLL = điểm thuộc giá trị region của khoản vay; R2 = quan hệ theo vị trí (Polonius).
    pub live: &'a dyn Fn(usize, usize) -> bool,
}

impl LoanScope<'_> {
    fn filter(&self, s: &mut BitSet, loc: Location) {
        let p = self.pts.idx(loc);
        let dead: Vec<usize> = s.iter().filter(|b| !(self.live)(*b, p)).collect();
        for b in dead {
            s.remove(b);
        }
    }

    fn kill_overwritten(&self, s: &mut BitSet, dst: &Place) {
        let dead: Vec<usize> = s
            .iter()
            .filter(|b| overwritten(&self.body.borrows[*b].place, dst))
            .collect();
        for b in dead {
            s.remove(b);
        }
    }

    fn kill_all(&self, s: &mut BitSet, l: Local) {
        let dead: Vec<usize> = s
            .iter()
            .filter(|b| self.body.borrows[*b].place.local == l)
            .collect();
        for b in dead {
            s.remove(b);
        }
    }
}

impl Analysis for LoanScope<'_> {
    type Domain = BitSet;
    const DIRECTION: Direction = Direction::Forward;
    fn bottom(&self, body: &Body) -> BitSet {
        BitSet::empty(body.borrows.len())
    }
    fn initialize_start(&self, _: &Body, _: &mut BitSet) {}
    fn statement_effect(&self, s: &mut BitSet, st: &Statement, loc: Location) {
        self.filter(s, loc);
        match &st.kind {
            StatementKind::Assign(dst, rv) => {
                // vế phải trước, vế trái sau (FB-FNTRAIT-3): `r ← &!*r` ghi đè `r` nên chính khoản mượn qua `*r` cũ cũng hết hiệu lực
                if let Rvalue::Ref(b, ..) = rv {
                    s.insert(b.index());
                }
                self.kill_overwritten(s, dst);
            }
            StatementKind::StorageDead(l) => self.kill_all(s, *l),
            _ => {}
        }
    }
    fn terminator_effect(&self, s: &mut BitSet, _: &Terminator, loc: Location) {
        self.filter(s, loc);
    }
    fn call_return_effect(&self, s: &mut BitSet, dest: &Place) {
        self.kill_overwritten(s, dest);
    }
}

// ======================= truy cập =======================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Read,
    Move,
    Write,
    SharedBorrow,
    UniqueBorrow,
    StorageDead,
    Drop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Depth {
    Deep,
    Shallow,
}

#[derive(Clone, Debug)]
struct Access {
    place: Place,
    kind: Kind,
    depth: Depth,
}

fn op_access(o: &Operand, out: &mut Vec<Access>) {
    match o {
        Operand::Copy(p) => out.push(Access {
            place: p.clone(),
            kind: Kind::Read,
            depth: Depth::Deep,
        }),
        Operand::Move(p) => out.push(Access {
            place: p.clone(),
            kind: Kind::Move,
            depth: Depth::Deep,
        }),
        Operand::Const(_) => {}
    }
}

fn stmt_accesses(body: &Body, s: &Statement) -> Vec<Access> {
    let mut v = Vec::new();
    match &s.kind {
        StatementKind::Assign(dst, rv) => {
            match rv {
                Rvalue::Use(o)
                | Rvalue::Repeat(o, _)
                | Rvalue::Cast(o, _)
                | Rvalue::CastFits(o, _)
                | Rvalue::UnaryOp(_, o) => op_access(o, &mut v),
                Rvalue::BinaryOp(_, a, b) | Rvalue::CheckedBinaryOp(_, a, b) => {
                    op_access(a, &mut v);
                    op_access(b, &mut v);
                }
                Rvalue::Aggregate(_, ops) => {
                    for o in ops {
                        op_access(o, &mut v);
                    }
                }
                Rvalue::Ref(_, k, p) => v.push(Access {
                    place: p.clone(),
                    kind: if *k == BorrowKind::Unique {
                        Kind::UniqueBorrow
                    } else {
                        Kind::SharedBorrow
                    },
                    depth: Depth::Deep,
                }),
                // độ dài mảng cố định là hằng theo kiểu: không đọc chỗ (như Rust)
                Rvalue::Len(p) if matches!(place_ty(body, p), Some(Ty::Array(..))) => {}
                Rvalue::Len(p) => v.push(Access {
                    place: p.clone(),
                    kind: Kind::Read,
                    depth: Depth::Deep,
                }),
                // đọc THẺ biến thể là đọc NÔNG (ADR-C18): move một trường ra khỏi biến thể hay `&!` vào một trường không đổi thẻ. Drop mở của
                // enum bị move một phần đọc thẻ để chỉ drop trường còn lại; `⌥` của người dùng vẫn có `FakeRead` SÂU nên vẫn E0401.
                Rvalue::Discriminant(p) => v.push(Access {
                    place: p.clone(),
                    kind: Kind::Read,
                    depth: Depth::Shallow,
                }),
            }
            v.push(Access {
                place: dst.clone(),
                kind: Kind::Write,
                depth: Depth::Shallow,
            });
        }
        StatementKind::StorageDead(l) => v.push(Access {
            place: Place::local(*l),
            kind: Kind::StorageDead,
            depth: Depth::Shallow,
        }),
        StatementKind::FakeRead(_, p) => v.push(Access {
            place: p.clone(),
            kind: Kind::Read,
            depth: Depth::Deep,
        }),
        // Wipe (ADR-P2-03): ghi 0 vào chỗ vừa bị move ra — chỗ đã chưa khởi tạo, không có khoản mượn nào hợp lệ trỏ vào ⇒ không phải truy cập
        StatementKind::StorageLive(_) | StatementKind::Wipe(_) | StatementKind::Nop => {}
    }
    v
}

fn term_accesses(t: &Terminator) -> Vec<Access> {
    let mut v = Vec::new();
    match &t.kind {
        TerminatorKind::SwitchInt { discr, .. } => op_access(discr, &mut v),
        TerminatorKind::Assert { cond, .. } => op_access(cond, &mut v),
        TerminatorKind::Call {
            callee, args, dest, ..
        } => {
            if let Callee::Value(o) = callee {
                op_access(o, &mut v);
            }
            for a in args {
                op_access(a, &mut v);
            }
            v.push(Access {
                place: dest.clone(),
                kind: Kind::Write,
                depth: Depth::Shallow,
            });
        }
        TerminatorKind::Drop { place, .. } => v.push(Access {
            place: place.clone(),
            kind: Kind::Drop,
            depth: Depth::Shallow,
        }),
        TerminatorKind::Goto(_) | TerminatorKind::Return | TerminatorKind::Unreachable => {}
    }
    v
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Rel {
    Disjoint,
    Equal,
    /// chỗ truy cập là tiền tố (ngắn hơn) của chỗ bị mượn: khoản vay nằm TRONG chỗ truy cập
    LoanInside,
    /// chỗ bị mượn là tiền tố của chỗ truy cập: truy cập nằm TRONG khoản vay
    AccessInside,
}

fn rel(acc: &Place, loan: &Place) -> Rel {
    if acc.local != loan.local {
        return Rel::Disjoint;
    }
    let (a, l) = (steps(acc), steps(loan));
    for (x, y) in a.iter().zip(&l) {
        match (x, y) {
            (PlaceElem::Field(x, _), PlaceElem::Field(y, _)) if x != y => return Rel::Disjoint,
            (PlaceElem::Downcast(x), PlaceElem::Downcast(y)) if x != y => return Rel::Disjoint,
            (PlaceElem::Field(..), PlaceElem::Field(..))
            | (PlaceElem::Downcast(_), PlaceElem::Downcast(_))
            | (PlaceElem::Deref, PlaceElem::Deref)
            | (PlaceElem::Index(_), PlaceElem::Index(_)) => {}
            // hai nấc khác loại: không còn biết hai đường có rời nhau không ⇒ coi là cùng chỗ (fail-closed)
            _ => return Rel::Equal,
        }
    }
    match a.len().cmp(&l.len()) {
        std::cmp::Ordering::Equal => Rel::Equal,
        std::cmp::Ordering::Less => Rel::LoanInside,
        std::cmp::Ordering::Greater => Rel::AccessInside,
    }
}

/// Các nấc của một chỗ, BỎ `Subslice` (FB-SLICE-1): `x[a..b]` là vùng con của chính `x`, không đi sâu thêm nấc nào. Để nguyên thì `x[0..2][0].f` lệch
/// một nấc so với `x[0].f` và hai trường không cùng tầng bị đem ra so.
fn steps(p: &Place) -> Vec<&PlaceElem> {
    p.projection
        .iter()
        .filter(|e| !matches!(e, PlaceElem::Subslice { .. }))
        .collect()
}

/// Ghi đè `dst` làm khoản vay ở `loan` hết hiệu lực: `loan` đi qua một `*` nằm SAU đúng chỗ `dst`, nên con trỏ mà nó đi qua không còn ở đó nữa
/// (`self.rest ← &self.rest[1..]`). Chỉ khi mọi nấc của `dst` chắc chắn cùng chỗ: có chỉ số hay lát thì không.
pub(crate) fn overwritten(loan: &Place, dst: &Place) -> bool {
    let (l, d) = (&loan.projection, &dst.projection);
    loan.local == dst.local
        && l.len() > d.len()
        && d.iter().zip(l).all(|(x, y)| match x {
            PlaceElem::Deref => matches!(y, PlaceElem::Deref),
            PlaceElem::Field(i, _) => matches!(y, PlaceElem::Field(j, _) if i == j),
            PlaceElem::Downcast(i) => matches!(y, PlaceElem::Downcast(j) if i == j),
            PlaceElem::Index(_) | PlaceElem::Subslice { .. } => false,
        })
        && l[d.len()..].contains(&PlaceElem::Deref)
}

fn conflicts(acc: &Access, loan: &BorrowData) -> bool {
    let r = rel(&acc.place, &loan.place);
    if r == Rel::Disjoint {
        return false;
    }
    let weak = matches!(acc.kind, Kind::Read | Kind::SharedBorrow);
    if weak && loan.kind != BorrowKind::Unique {
        return false;
    }
    if acc.depth == Depth::Shallow && r == Rel::LoanInside {
        // truy cập nông vào `p` không đụng dữ liệu SAU một `*` của `p`
        let depth = steps(&acc.place).len();
        if steps(&loan.place)
            .iter()
            .skip(depth)
            .any(|e| matches!(e, PlaceElem::Deref))
        {
            return false;
        }
    }
    true
}

// ======================= bộ kiểm =======================

/// Mã chẩn đoán từ chuỗi. Chuỗi sai định dạng KHÔNG được làm chẩn đoán biến mất (fail-open): lùi về `E9901` (lỗi nội bộ ⇒ cổng từ chối). FAIL_OPEN_AUDIT B1.
fn diag_code(code: &str) -> Code {
    Code::parse(code).unwrap_or_else(|_| Code::parse("E9901").expect("E9901 hợp lệ"))
}

pub(crate) struct Checker<'a> {
    pub body: &'a Body,
    pub db: &'a TypeDb,
    types: &'a TypesOutput,
    /// Nút của mọi `■` (để phân biệt với `□`: cả hai là `Const::Item` trong MIR).
    statics: BTreeSet<gt_ast::NodeId>,
    /// Ô tạm LÀ vùng nhớ của một `■` (`static_places`): sống suốt tiến trình.
    static_places: BTreeSet<Local>,
    pub file: String,
    pub diags: Vec<Diagnostic>,
    seen: BTreeSet<(String, usize, u32)>,
    /// db không nhất quán gặp giữa chừng (vd ADT không có trong db): `run` trả `Err` ⇒ ICE, không kết luận.
    fault: std::cell::RefCell<Option<String>>,
}

/// Ô tạm mà cả ba đường chạy coi là chính vùng nhớ của một `■` chứ không phải bản sao: gán đúng một lần, từ `■`, không bị ghi hay mượn `&!`.
/// Phải không rộng hơn `prescan` (`gt-codegen-llvm`) và `scan_alias` (`gt-glirgen`): rộng hơn là tham chiếu treo.
fn static_places(body: &Body, statics: &BTreeSet<gt_ast::NodeId>) -> BTreeSet<Local> {
    let (mut once, mut other) = (BTreeSet::new(), BTreeSet::new());
    for bb in &body.blocks {
        for s in &bb.statements {
            let StatementKind::Assign(dst, rv) = &s.kind else {
                continue;
            };
            if let Rvalue::Ref(_, BorrowKind::Unique, p) = rv {
                other.insert(p.local);
            }
            let is_static = matches!(rv, Rvalue::Use(Operand::Const(Const::Item { node, .. })) if statics.contains(node));
            let temp = body.locals[dst.local.index()].kind == LocalKind::Temp;
            if !(is_static && temp && dst.projection.is_empty() && once.insert(dst.local)) {
                other.insert(dst.local);
            }
        }
        if let Some(t) = &bb.terminator
            && let TerminatorKind::Call { dest, .. } = &t.kind
        {
            other.insert(dest.local);
        }
    }
    &once - &other
}

impl<'a> Checker<'a> {
    pub fn new(t: &'a TypesOutput, body: &'a Body) -> Self {
        let statics = t
            .defs()
            .iter()
            .filter(|d| d.kind == gt_resolve::DefKind::Static)
            .map(|d| d.node)
            .collect();
        Checker {
            body,
            db: &t.db,
            types: t,
            static_places: static_places(body, &statics),
            statics,
            file: t.file_name(body.node),
            diags: Vec::new(),
            seen: BTreeSet::new(),
            fault: std::cell::RefCell::new(None),
        }
    }

    pub fn push(
        &mut self,
        code: &str,
        span: Span,
        msg: String,
        key: (usize, u32),
    ) -> Option<usize> {
        if !self.seen.insert((code.to_string(), key.0, key.1)) {
            return None;
        }
        let c = diag_code(code);
        self.diags.push(Diagnostic::new(c, &self.file, span, msg));
        Some(self.diags.len() - 1)
    }

    pub fn label(&mut self, idx: Option<usize>, span: Span, text: &str) {
        if let Some(i) = idx {
            let f = self.file.clone();
            let d = self.diags.remove(i);
            self.diags.insert(i, d.with_label(&f, span, text));
        }
    }

    fn lname(&self, l: Local) -> String {
        match &self.body.locals[l.index()].kind {
            LocalKind::User { name, .. } => format!("`{name}`"),
            LocalKind::Arg(Some(n)) => format!("`{n}`"),
            LocalKind::Arg(None) => "`self`".to_string(),
            LocalKind::Temp => "một giá trị tạm".to_string(),
            LocalKind::Return => "giá trị trả về".to_string(),
        }
    }

    /// Lời nhắc của E0401: struct/enum người dùng mà mọi trường đều `Copy` thì khai `Copy` là hết move. Chỉ đổi thông báo.
    fn copy_hint(&self, l: Local) -> String {
        let ty = &self.body.locals[l.index()].ty;
        let Ty::Adt(def, args) = ty else {
            return String::new();
        };
        let Some(adt) = self.db.adts.get(def) else {
            return String::new();
        };
        let copy = |t: &Ty| self.db.is_copy_resolved(t, &[]);
        let fields_copy = match &adt.kind {
            gt_types::AdtKind::Struct(fs) => fs.iter().all(|f| copy(&f.ty)),
            gt_types::AdtKind::Enum(vs) => vs.iter().all(|v| v.fields.iter().all(copy)),
        };
        let path = &self.types.defs()[def.index()].path;
        let library = adt.lang.is_some() || path.starts_with('$') || path.starts_with("std::");
        if library
            || !args.is_empty()
            || !adt.generics.is_empty()
            || !fields_copy
            || copy(ty)
            || self.db.has_drop_impl(ty)
        {
            return String::new();
        }
        let name = match path.rsplit_once("::") {
            Some((_, last)) => last,
            None => path.as_str(),
        };
        format!(
            "; mọi trường của `{name}` đều `Copy`: thêm `⊐ Copy for {name} {{ }}` nếu muốn chép thay vì move"
        )
    }

    fn is_arena(&self, p: &Place) -> bool {
        let Some(&ad) = self.db.lang.get(&Lang::Arena) else {
            return false;
        };
        matches!(place_ty(self.body, p), Some(Ty::Adt(d, _)) if d == ad)
    }

    /// Khoản `&!` này chỉ để truyền cho một hàm khác `Arena::reset`: nói rằng cấp phát chỉ cần `&Arena` (`Vec::new` nhận `&Arena`).
    fn shared_arena_hint(&self, arena: &Place, src: SourceInfo) -> &'static str {
        let passed_on = self.body.blocks.iter().any(|bb| {
            let Some(TerminatorKind::Call {
                callee: Callee::Fn { node, .. },
                args,
                ..
            }) = bb.terminator.as_ref().map(|t| &t.kind)
            else {
                return false;
            };
            !self.is_arena_reset(*node)
                && bb.statements.iter().any(|st| {
                    matches!(&st.kind, StatementKind::Assign(dst, Rvalue::Ref(_, BorrowKind::Unique, p))
                        if st.source.span == src.span && p == arena
                            && args.iter().any(|o| matches!(o, Operand::Move(a) | Operand::Copy(a) if a == dst)))
                })
        });
        if passed_on {
            "; nếu hàm nhận không gọi `reset`, khai tham số của nó là `&Arena` và truyền `&…` (cấp phát như `Vec::new` chỉ cần `&Arena`)"
        } else {
            ""
        }
    }

    fn is_arena_reset(&self, node: gt_ast::NodeId) -> bool {
        let arena = self.db.lang.get(&Lang::Arena);
        self.db.impls.iter().any(|i| {
            matches!(&i.self_ty, Ty::Adt(d, _) if Some(d) == arena)
                && i.members
                    .iter()
                    .any(|m| m.node == node && m.name == "reset")
        })
    }

    /// Drop của kiểu này có thể chạy mã người dùng/giải phóng bộ nhớ chạm dữ liệu sau `*` của trường không?
    /// Tham số kiểu (chưa biết) ⇒ bảo thủ `true`.
    fn drop_reaches_code(&self, ty: &Ty) -> bool {
        fn has_param(ty: &Ty) -> bool {
            match ty {
                Ty::Param(_) => true,
                Ty::Tuple(v) => v.iter().any(has_param),
                Ty::Array(t, _) | Ty::Slice(t) | Ty::Ref(_, t) => has_param(t),
                Ty::Adt(_, a) => a.iter().any(has_param),
                _ => false,
            }
        }
        self.db.holds_glue_source(ty) || has_param(ty)
    }

    fn has_own_drop(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Adt(d, _) => {
                let Some(adt) = self.db.adts.get(d) else {
                    // ADT không có trong db: KHÔNG được coi là "không có Drop" (E0407 sẽ bị bỏ qua) ⇒ bảo thủ + ICE ở cuối `run`
                    self.fault.borrow_mut().get_or_insert_with(|| {
                        format!("ADT {d:?} không có trong cơ sở kiểu (has_own_drop)")
                    });
                    return true;
                };
                adt.lang == Some(Lang::Arena) || self.db.has_drop_impl(ty)
            }
            _ => false,
        }
    }

    // ---------------- E0401 / E0407 ----------------

    /// (nút move path, có khớp đúng chỗ?) — `exact` nếu chỗ không sâu hơn nút tìm được.
    fn resolve_path(mp: &MovePaths, p: &Place) -> (usize, bool) {
        let mut cur = mp.roots[p.local.index()];
        let mut used = 0;
        for e in &p.projection {
            if !matches!(e, PlaceElem::Field(..) | PlaceElem::Downcast(_)) {
                break;
            }
            match mp.child(cur, e) {
                Some(c) => {
                    cur = c;
                    used += 1;
                }
                None => break,
            }
        }
        (cur, used == p.projection.len())
    }

    fn maybe_uninit(mp: &MovePaths, us: &BitSet, p: &Place) -> bool {
        let (node, exact) = Self::resolve_path(mp, p);
        if exact {
            mp.subtree(node).iter().any(|n| us.contains(*n))
        } else {
            us.contains(node)
        }
    }

    fn check_uses(&mut self, mp: &MovePaths, us: &BitSet, accs: &[Access], src: SourceInfo) {
        // `us` là trạng thái ĐẦU câu lệnh; nhiều toán hạng của CÙNG một câu lệnh (tuple/mảng/struct literal, đối số lời gọi) phải thấy move của
        // toán hạng đứng trước ⇒ giữ bản sao cục bộ và áp move ngay sau mỗi truy cập `Kind::Move` (tests/same_stmt.rs).
        let mut us = us.clone();
        let us = &mut us;
        for a in accs {
            let is_use = !matches!(a.kind, Kind::StorageDead | Kind::Drop);
            if !is_use {
                continue;
            }
            if a.kind == Kind::Write {
                // ghi QUA một tham chiếu/chỉ số: bản thân con trỏ/mảng phải còn nguyên (`*a ← v` sau `b ≔ a` là dùng-sau-move;
                // lỗ hổng tìm thấy khi săn soundness: hai `&!` cùng ghi được vào một chỗ)
                let last_indirection = a.place.projection.iter().rposition(|e| {
                    matches!(
                        e,
                        PlaceElem::Deref | PlaceElem::Index(_) | PlaceElem::Subslice { .. }
                    )
                });
                if let Some(k) = last_indirection {
                    let mut base = a.place.clone();
                    base.projection.truncate(k);
                    if Self::maybe_uninit(mp, &*us, &base) {
                        self.report_use_after_move(&a.place, src, "ghi qua");
                        continue;
                    }
                }
                // ghi vào trường: phần cha phải còn nguyên (không bị move cả khối)
                if let Some(PlaceElem::Field(..) | PlaceElem::Downcast(_)) =
                    a.place.projection.last()
                    && !a.place.has_deref()
                {
                    let mut parent = a.place.clone();
                    parent.projection.pop();
                    let (node, exact) = Self::resolve_path(mp, &parent);
                    if exact && us.contains(node) {
                        self.report_use_after_move(&a.place, src, "ghi vào một phần của");
                    }
                }
                continue;
            }
            let uninit = if a.kind == Kind::Read && a.depth == Depth::Shallow {
                // đọc nông (thẻ biến thể): chỉ chính chỗ phải còn, các trường con có thể đã move
                let (node, exact) = Self::resolve_path(mp, &a.place);
                us.contains(node) || !exact && Self::maybe_uninit(mp, &*us, &a.place)
            } else {
                Self::maybe_uninit(mp, &*us, &a.place)
            };
            if uninit {
                self.report_use_after_move(&a.place, src, "dùng");
            }
            if a.kind == Kind::Move && !a.place.has_deref() {
                for k in mp.subtree(mp.find(&a.place)) {
                    us.insert(k);
                }
            }
        }
    }

    fn report_use_after_move(&mut self, p: &Place, src: SourceInfo, what: &str) {
        let name = self.lname(p.local);
        let site = self.find_move_site(p.local);
        let hint = self.copy_hint(p.local);
        let idx = self.push(
            "E0401",
            src.span,
            format!(
                "{what} {name} sau khi giá trị đã bị move (có thể chưa khởi tạo trên một số đường){hint}"
            ),
            (p.local.index(), src.span.start),
        );
        if let Some(s) = site {
            self.label(idx, s, "giá trị bị move ở đây");
        }
    }

    /// Chỗ move đầu tiên (theo thứ tự khối) của local `l`, để đặt nhãn.
    fn find_move_site(&self, l: Local) -> Option<Span> {
        for bb in &self.body.blocks {
            for s in &bb.statements {
                let mut v = Vec::new();
                if let StatementKind::Assign(_, rv) = &s.kind {
                    match rv {
                        Rvalue::Use(o) | Rvalue::Cast(o, _) | Rvalue::UnaryOp(_, o) => {
                            op_access(o, &mut v);
                        }
                        Rvalue::Aggregate(_, ops) => ops.iter().for_each(|o| op_access(o, &mut v)),
                        _ => {}
                    }
                }
                if v.iter().any(|a| a.kind == Kind::Move && a.place.local == l) {
                    return Some(s.source.span);
                }
            }
            if let Some(Terminator {
                kind:
                    TerminatorKind::Call {
                        args, arg_spans, ..
                    },
                source,
            }) = &bb.terminator
            {
                for (i, a) in args.iter().enumerate() {
                    if matches!(a, Operand::Move(p) if p.local == l) {
                        return Some(arg_spans.get(i).copied().unwrap_or(source.span));
                    }
                }
            }
        }
        None
    }

    fn check_moves_out(&mut self, accs: &[Access], src: SourceInfo) {
        for a in accs {
            if a.kind != Kind::Move || a.place.projection.is_empty() {
                continue;
            }
            let name = self.lname(a.place.local);
            // qua `*`, chỉ số, lát
            if a.place.projection.iter().any(|e| {
                matches!(
                    e,
                    PlaceElem::Deref | PlaceElem::Index(_) | PlaceElem::Subslice { .. }
                )
            }) {
                let how = if matches!(place_ty(self.body, &a.place), Some(Ty::Ref(true, _))) {
                    "; muốn mượn lại thì viết `&!*<chỗ đó>`"
                } else {
                    ""
                };
                self.push(
                    "E0407",
                    src.span,
                    format!("không thể move ra khỏi {name}: chỗ này nằm sau một tham chiếu/chỉ số/lát (chỉ được copy hoặc mượn){how}"),
                    (a.place.local.index(), src.span.start),
                );
                continue;
            }
            // trường của giá trị có Drop / Arena
            for k in 0..a.place.projection.len() {
                let prefix = Place {
                    local: a.place.local,
                    projection: a.place.projection[..k].to_vec(),
                };
                if let Some(ty) = place_ty(self.body, &prefix)
                    && self.has_own_drop(&ty)
                {
                    self.push(
                        "E0407",
                        src.span,
                        format!("không thể move một trường ra khỏi {name}: kiểu của nó có `Drop` (hoặc là `Arena`), cần drop nguyên giá trị"),
                        (a.place.local.index(), src.span.start),
                    );
                    break;
                }
            }
        }
    }

    // ---------------- move ra khỏi `■` (FB-STM-1) ----------------

    /// Toán hạng là giá trị một `■` có kiểu không `Copy`. `■` chỉ có MỘT giá trị nên đọc nó theo giá trị là move; `□` thì mỗi lần dùng một giá trị mới.
    fn is_affine_static(&self, o: &Operand) -> bool {
        let Operand::Const(Const::Item { node, ty }) = o else {
            return false;
        };
        self.statics.contains(node) && !self.db.is_copy_resolved(ty, &[])
    }

    fn push_static_move(&mut self, key: usize, span: Span) {
        self.push(
            "E0407",
            span,
            "không thể move ra khỏi biến tĩnh `■`: kiểu của nó không `Copy` và nó chỉ có một giá trị (chỉ được mượn, hoặc đọc phần `Copy`)".to_string(),
            (key, span.start),
        );
    }

    /// Bộ hạ bậc đọc `■` vào một ô TẠM rồi mượn/chiếu trên ô đó. Chỉ dạng này (ô tạm, gán đúng một lần, không move gì ra) là "chỗ" của `■`;
    /// mọi cách dùng theo giá trị khác là move.
    fn check_static_moves(&mut self) {
        let body = self.body;
        let mut writes = vec![0usize; body.locals.len()];
        let mut alias = vec![false; body.locals.len()];
        let mut direct: Vec<Span> = Vec::new();
        for bb in &body.blocks {
            for s in &bb.statements {
                let StatementKind::Assign(dst, rv) = &s.kind else {
                    continue;
                };
                writes[dst.local.index()] += 1;
                let whole_temp = dst.projection.is_empty()
                    && body.locals[dst.local.index()].kind == LocalKind::Temp;
                match rv {
                    Rvalue::Use(o) if whole_temp && self.is_affine_static(o) => {
                        alias[dst.local.index()] = true;
                    }
                    Rvalue::Use(o)
                    | Rvalue::Repeat(o, _)
                    | Rvalue::Cast(o, _)
                    | Rvalue::CastFits(o, _)
                    | Rvalue::UnaryOp(_, o) => {
                        if self.is_affine_static(o) {
                            direct.push(s.source.span);
                        }
                    }
                    Rvalue::BinaryOp(_, x, y) | Rvalue::CheckedBinaryOp(_, x, y) => {
                        if self.is_affine_static(x) || self.is_affine_static(y) {
                            direct.push(s.source.span);
                        }
                    }
                    Rvalue::Aggregate(_, ops) => {
                        if ops.iter().any(|o| self.is_affine_static(o)) {
                            direct.push(s.source.span);
                        }
                    }
                    Rvalue::Ref(..) | Rvalue::Len(_) | Rvalue::Discriminant(_) => {}
                }
            }
            if let Some(Terminator {
                kind:
                    TerminatorKind::Call {
                        args,
                        arg_spans,
                        dest,
                        ..
                    },
                source,
            }) = &bb.terminator
            {
                writes[dest.local.index()] += 1;
                for (i, o) in args.iter().enumerate() {
                    if self.is_affine_static(o) {
                        direct.push(arg_spans.get(i).copied().unwrap_or(source.span));
                    }
                }
            }
        }
        for sp in direct {
            self.push_static_move(0, sp);
        }
        for bb in &body.blocks {
            for s in &bb.statements {
                if let StatementKind::Assign(dst, Rvalue::Use(o)) = &s.kind
                    && alias[dst.local.index()]
                    && writes[dst.local.index()] > 1
                    && self.is_affine_static(o)
                {
                    self.push_static_move(dst.local.index(), s.source.span);
                }
            }
        }
        // ô tạm gán nhiều lần đã bị báo ở chỗ gán: move nó tiếp theo là cùng một lỗi
        for (l, w) in writes.iter().enumerate() {
            alias[l] &= *w == 1;
        }
        for bb in &body.blocks {
            let moved = bb
                .statements
                .iter()
                .map(|s| (stmt_accesses(body, s), s.source.span))
                .chain(
                    bb.terminator
                        .iter()
                        .map(|t| (term_accesses(t), t.source.span)),
                );
            for (accs, span) in moved {
                for a in accs {
                    if a.kind == Kind::Move && alias[a.place.local.index()] && !a.place.has_deref()
                    {
                        self.push_static_move(a.place.local.index(), span);
                    }
                }
            }
        }
    }

    // ---------------- xung đột với khoản vay ----------------

    fn check_conflicts(&mut self, ls: &BitSet, accs: &[Access], src: SourceInfo) {
        for a in accs {
            for bi in ls.iter() {
                let loan = &self.body.borrows[bi];
                if self.static_places.contains(&loan.place.local) || !conflicts(a, loan) {
                    continue;
                }
                // ADR-023 §17: dữ liệu sau `*` của một `&T` không ai ghi được, và khoản vay đã bị buộc theo vùng của `&T` đó (`regions.rs`,
                // reborrow dừng ở tham chiếu chung đầu tiên), nên move hay gán đè biến dẫn tới nó không đụng tới nó.
                if loan.kind == BorrowKind::Shared {
                    match self.through_shared(&loan.place) {
                        Some(true) => continue,
                        Some(false) => {}
                        None => {
                            *self.fault.borrow_mut() =
                                Some("kiểm xung đột: không suy được kiểu của chỗ".to_string());
                        }
                    }
                }
                self.report_conflict(a, bi, src);
            }
        }
    }

    fn report_conflict(&mut self, a: &Access, bi: usize, src: SourceInfo) {
        let loan = self.body.borrows[bi].clone();
        let arena = self.is_arena(&loan.place);
        let lname = self.lname(loan.place.local);
        let lk = if loan.kind == BorrowKind::Unique {
            "mượn duy nhất `&!`"
        } else {
            "mượn chung `&`"
        };
        let (code, msg): (&str, String) = match a.kind {
            Kind::UniqueBorrow if arena && loan.kind == BorrowKind::Shared => (
                "E0405",
                format!(
                    "tạo `&!` trên Arena {lname} (reset/clear) trong khi còn tham chiếu cấp từ phiên bản hiện tại: các tham chiếu đó sẽ bị vô hiệu{}",
                    self.shared_arena_hint(&a.place, src)
                ),
            ),
            Kind::UniqueBorrow if loan.kind == BorrowKind::Unique => (
                "E0402",
                format!(
                    "hai khoản mượn duy nhất `&!` chồng nhau trên {lname}: khoản mượn trước còn được dùng về sau"
                ),
            ),
            Kind::UniqueBorrow => (
                "E0403",
                format!(
                    "mượn duy nhất `&!` {lname} trong khi còn khoản mượn chung `&` đang được dùng về sau"
                ),
            ),
            Kind::SharedBorrow | Kind::Read => (
                "E0403",
                format!("dùng/mượn chung {lname} trong khi còn khoản {lk} đang được dùng về sau"),
            ),
            Kind::Write | Kind::Move if arena => (
                "E0405",
                format!(
                    "gán/move Arena {lname} làm vô hiệu các tham chiếu đã cấp từ nó, mà chúng còn được dùng về sau"
                ),
            ),
            Kind::Write => (
                "E0406",
                format!(
                    "gán vào {lname} trong khi nó đang bị mượn ({lk}) và khoản mượn còn được dùng về sau"
                ),
            ),
            Kind::Move => (
                "E0406",
                format!(
                    "move {lname} ra trong khi nó đang bị mượn ({lk}) và khoản mượn còn được dùng về sau"
                ),
            ),
            Kind::StorageDead | Kind::Drop => {
                if arena {
                    (
                        "E0405",
                        format!(
                            "tham chiếu thoát khỏi Arena {lname}: Arena bị drop/hết phạm vi trong khi tham chiếu cấp từ nó còn được dùng"
                        ),
                    )
                } else {
                    (
                        "E0404",
                        format!(
                            "{lname} không sống đủ lâu: bị drop/hết phạm vi trong khi còn khoản {lk} được dùng về sau"
                        ),
                    )
                }
            }
        };
        let loan_span = loan.source.span;
        let key = if matches!(a.kind, Kind::StorageDead | Kind::Drop) {
            (bi, 0)
        } else {
            (bi, src.span.start)
        };
        // FB-E0404SPAN-1: biến chết sớm thì chỗ cần sửa là chỗ MƯỢN; `src.span` là lệnh mà tại đó biến bị huỷ (có khi là vòng lặp đứng giữa)
        let dies = code == "E0404" && matches!(a.kind, Kind::StorageDead | Kind::Drop);
        let at = if dies { loan_span } else { src.span };
        let idx = self.push(code, at, msg, key);
        if let Some(i) = idx {
            let decl = &self.body.locals[loan.place.local.index()];
            if matches!(decl.ty, Ty::Array(..))
                && loan.place.local == a.place.local
                && matches!(loan.place.projection.as_slice(), [PlaceElem::Index(_)])
                && a.kind == Kind::UniqueBorrow
            {
                if matches!(a.place.projection.as_slice(), [PlaceElem::Index(_)]) {
                    self.diags[i].notes.push(format!("Các chỉ số cùng mảng {lname} được coi là có thể chồng nhau. Dùng xong khoản mượn trước rồi mới mượn tiếp."));
                } else if a.place.projection.is_empty() {
                    self.diags[i].notes.push(format!(
                        "Dùng xong tham chiếu phần tử trước khi mượn duy nhất cả mảng {lname}."
                    ));
                }
            }
            if arena
                && matches!(a.kind, Kind::StorageDead | Kind::Drop)
                && self
                    .body
                    .loops
                    .iter()
                    .any(|l| l.span.start <= decl.span.start && decl.span.end <= l.span.end)
            {
                self.diags[i].notes.push(format!("Arena {lname} hết phạm vi cuối lượt. Đưa Arena ra ngoài vòng nếu cần giữ tham chiếu."));
            }
        }
        if dies {
            let decl = self.body.locals[loan.place.local.index()].span;
            self.label(
                idx,
                decl,
                "biến bị mượn khai báo ở đây và hết sống khi khoản mượn còn được dùng",
            );
        } else {
            self.label(idx, loan_span, "khoản mượn bắt đầu ở đây");
        }
    }

    /// `Return`: khoản vay còn hiệu lực trên một chỗ THUỘC KHUNG (không qua `*`) sống lâu hơn khung.
    fn check_return(&mut self, ls: &BitSet, src: SourceInfo) {
        for bi in ls.iter() {
            let loan = self.body.borrows[bi].clone();
            if loan.place.has_deref()
                || loan.place.local == RETURN_PLACE
                || self.static_places.contains(&loan.place.local)
            {
                continue;
            }
            let arena = self.is_arena(&loan.place);
            let name = self.lname(loan.place.local);
            let (code, msg) = if arena {
                (
                    "E0405",
                    format!(
                        "tham chiếu thoát khỏi Arena {name}: được trả về/lưu ra ngoài nhưng Arena chết cùng khung hàm"
                    ),
                )
            } else {
                (
                    "E0404",
                    format!(
                        "trả về (hoặc lưu ra ngoài) tham chiếu tới {name}, thuộc khung hàm và chết khi hàm kết thúc"
                    ),
                )
            };
            let idx = self.push(code, src.span, msg, (bi, 0));
            self.label(idx, loan.source.span, "khoản mượn bắt đầu ở đây");
        }
    }

    /// Chỗ đi qua một tham chiếu CHIA SẺ (con trỏ thô cắt đường: chỗ sau nó không thuộc chuỗi mượn). `None`: không suy được kiểu.
    fn through_shared(&self, place: &Place) -> Option<bool> {
        let mut prefix = Place::local(place.local);
        let mut shared = false;
        for elem in &place.projection {
            if *elem == PlaceElem::Deref {
                let ty = place_ty(self.body, &prefix)?;
                if matches!(ty, Ty::Ref(false, _)) {
                    shared = true;
                } else if matches!(ty, Ty::RawPtr(..)) {
                    shared = false;
                }
            }
            prefix = prefix.project(elem.clone());
        }
        Some(shared)
    }

    /// FB-REBOR-1: không `&!` và không ghi qua `&`, kể cả ở phép tái mượn NGẦM mà M4 không thấy (ép kiểu ở đối số, `⏎`, trường…).
    /// Kiểm trên MIR nên mọi đường hạ đều đi qua đây.
    fn check_unique_through_shared(&mut self, s: &Statement, at: (usize, u32)) {
        let StatementKind::Assign(dst, rv) = &s.kind else {
            return;
        };
        let borrowed = if let Rvalue::Ref(_, BorrowKind::Unique, p) = rv {
            Some(p)
        } else {
            None
        };
        for (p, what) in borrowed
            .map(|p| (p, "mượn duy nhất `&!`"))
            .into_iter()
            .chain(std::iter::once((dst, "ghi")))
        {
            match self.through_shared(p) {
                Some(false) => {}
                Some(true) => {
                    self.push(
                        "E0308",
                        s.source.span,
                        format!("không thể {what} qua một tham chiếu chia sẻ `&` (D5): `&!T` sau `&` chỉ đọc hoặc mượn chung được"),
                        at,
                    );
                }
                None => {
                    *self.fault.borrow_mut() =
                        Some("kiểm quyền ghi: không suy được kiểu của chỗ".to_string());
                }
            }
        }
    }

    // ---------------- vòng chính ----------------

    pub fn run(&mut self, pts: &Points, live: &dyn Fn(usize, usize) -> bool) -> Result<(), String> {
        let body = self.body;
        let loans = LoanScope { body, pts, live };
        let lres = solve(&loans, body)?;
        self.check_static_moves();
        let mp = MovePaths::build(body);
        let un = MaybeUninit { paths: &mp };
        let ures = solve(&un, body)?;
        for (bi, bb) in body.blocks.iter().enumerate() {
            let b = BasicBlock(bi as u32);
            let mut ls = lres.state[bi].clone();
            let mut us = ures.state[bi].clone();
            for (si, s) in bb.statements.iter().enumerate() {
                let loc = Location {
                    block: b,
                    statement: si,
                };
                // lọc theo điểm hiện tại trước khi kiểm
                let p = pts.idx(loc);
                let dead: Vec<usize> = ls.iter().filter(|x| !live(*x, p)).collect();
                for x in dead {
                    ls.remove(x);
                }
                let accs = stmt_accesses(body, s);
                // drop mở: lần đọc thẻ nằm sau phép thử cờ drop, mà MaybeUninit không thấy cờ ⇒ không tính là dùng-sau-move
                if !body.drop_switches.contains(&b) {
                    self.check_uses(&mp, &us, &accs, s.source);
                }
                self.check_moves_out(&accs, s.source);
                self.check_conflicts(&ls, &accs, s.source);
                self.check_unique_through_shared(s, (bi, si as u32));
                // RHS tạo khoản vay trước khi LHS ghi, kể cả trong cùng Assign.
                if let StatementKind::Assign(dst, Rvalue::Ref(id, ..)) = &s.kind {
                    let write = Access {
                        place: dst.clone(),
                        kind: Kind::Write,
                        depth: Depth::Shallow,
                    };
                    if conflicts(&write, &body.borrows[id.index()]) {
                        self.report_conflict(&write, id.index(), s.source);
                    }
                }
                loans.statement_effect(&mut ls, s, loc);
                un.statement_effect(&mut us, s, loc);
            }
            let Some(t) = &bb.terminator else { continue };
            let loc = Location {
                block: b,
                statement: bb.statements.len(),
            };
            let p = pts.idx(loc);
            let dead: Vec<usize> = ls.iter().filter(|x| !live(*x, p)).collect();
            for x in dead {
                ls.remove(x);
            }
            let mut accs = term_accesses(t);
            // V3-06: `Drop` có thể chạy thân `⊐ Drop` tuỳ biến / giải phóng `Owned` ⇒ chạm cả dữ liệu SAU `*` của các trường
            // (`*g.o`, `*m.r`): truy cập SÂU. Kiểu không có nguồn glue (không `Drop` người dùng/`Owned`) thì drop nông là đủ.
            for a in &mut accs {
                if a.kind == Kind::Drop {
                    let deep = match place_ty(body, &a.place) {
                        Some(ty) => self.drop_reaches_code(&ty),
                        None => true,
                    };
                    if deep {
                        a.depth = Depth::Deep;
                    }
                }
            }
            self.check_uses(&mp, &us, &accs, t.source);
            self.check_moves_out(&accs, t.source);
            self.check_conflicts(&ls, &accs, t.source);
            if t.kind == TerminatorKind::Return {
                self.check_return(&ls, t.source);
            }
        }
        match self.fault.borrow_mut().take() {
            Some(f) => Err(f),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
#[path = "../../gt-types/tests/common/mod.rs"]
mod tc;

#[cfg(test)]
mod tests {
    use super::{Checker, diag_code, tc};

    #[test]
    fn malformed_diagnostic_code_falls_back_to_the_internal_error_instead_of_vanishing() {
        assert_eq!(diag_code("E0401").as_str(), "E0401");
        for bad in ["", "E04", "X0401", "E04O1", "e0401", "E04011"] {
            assert_eq!(diag_code(bad).as_str(), "E9901", "{bad:?}");
        }
    }

    /// FAIL_OPEN_AUDIT (needs_drop/has_own_drop): ADT không có trong db (db không nhất quán) từng được coi là "không có Drop" ⇒ E0407 (move trường ra khỏi kiểu có Drop) bị bỏ qua
    /// lặng lẽ. Phải bảo thủ (coi là CÓ Drop) và báo lỗi nội bộ.
    #[test]
    fn unknown_adt_is_never_assumed_to_be_free_of_drop() {
        let t = tc::run(&[("main.gt", "ƒ f() → u32 ! ∅ { 1 }")]);
        let m = gt_mir::lower_program(&t);
        let ck = Checker::new(&t, &m.bodies[0]);
        let unknown = gt_types::Ty::Adt(gt_resolve::DefId::from_index(1_000_000), Vec::new());
        assert!(ck.has_own_drop(&unknown), "ADT lạ bị coi là không có Drop");
        assert!(
            ck.fault.borrow().is_some(),
            "db không nhất quán phải để lại lỗi nội bộ cho `run`"
        );
    }

    /// Đường thật `Checker::push`: mã sai định dạng PHẢI để lại một chẩn đoán (E9901), không được biến mất (FAIL_OPEN_AUDIT B1).
    #[test]
    fn push_with_a_malformed_code_still_records_a_diagnostic() {
        let t = tc::run(&[("main.gt", "ƒ f() → u32 ! ∅ { 1 }")]);
        let m = gt_mir::lower_program(&t);
        let body = &m.bodies[0];
        let mut ck = Checker::new(&t, body);
        let idx = ck.push("E04", body.span, "thử".to_string(), (0, 0));
        assert!(idx.is_some(), "push trả None ⇒ chẩn đoán bị nuốt");
        assert_eq!(ck.diags.len(), 1);
        assert_eq!(ck.diags[0].code.as_str(), "E9901");
    }
}
