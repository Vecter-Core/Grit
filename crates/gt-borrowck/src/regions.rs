//! Biến region và ràng buộc outlives của một thân MIR (ADR-023 §1, §4, §10–11).
//!
//! `a : b` nghĩa là `a` outlives `b`: giá trị(`b`) ⊆ giá trị(`a`). Mỗi vị trí region của một place là một "bó" (`Vec<usize>`)
//! — thường chỉ một biến; vùng của một trường ADT là đúng các vị trí của ADT mà khai báo trường nhắc tới (ADR-023 §15).
use gt_mir::types::{const_ty, region_slots};
use gt_mir::*;
use gt_span::Span;
use gt_types::{AdtDef, AdtKind, GParam, ParamId, RegionRef, SELF_INDEX, Ty, TypeDb, TypesOutput};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// BỘ ĐẾM ĐO ĐẠC cho test (không ảnh hưởng kết quả): số lần đường "bảo thủ" dự phòng được dùng cho lời gọi `Fn`/`TraitMethod`
/// (chữ ký không ánh xạ được) và số lần `relate` gặp số vị trí region không khớp. Với chương trình qua M4 cả hai phải bằng 0 —
/// các nhánh `return false`/kiểm độ dài trong `call_sig`/`walk`/`relate` chỉ là chốt chặn phòng thủ, và khi bị chạm chúng báo ICE E9901
/// (fail-closed, P3) chứ không chấp nhận trong im lặng (xem ADR-023 §10a, ADR-024 §7).
static FALLBACKS: AtomicUsize = AtomicUsize::new(0);
static RELATE_MISMATCHES: AtomicUsize = AtomicUsize::new(0);

/// `(số lần dùng đường dự phòng cho Fn/TraitMethod, số lần relate lệch độ dài)` từ đầu tiến trình.
#[doc(hidden)]
#[must_use]
pub fn defensive_counters() -> (usize, usize) {
    (
        FALLBACKS.load(Ordering::Relaxed),
        RELATE_MISMATCHES.load(Ordering::Relaxed),
    )
}

/// Số nút kiểu tối đa mà `wf_index` duyệt cho một kiểu (trường của ADT lồng nhau có thể nở theo cấp số nhân).
const WF_MAX_NODES: u32 = 4096;

/// Cặp chỉ số vị trí vùng `(sống lâu hơn, ngắn hơn)` mà một kiểu hứa; `None` khi kiểu quá lớn.
type WfPairs = Option<Rc<[(usize, usize)]>>;

pub(crate) type Slots = Vec<Vec<usize>>;

#[derive(Clone, Debug)]
pub(crate) struct Cons {
    pub a: usize,
    pub b: usize,
    pub at: Option<Location>,
    pub span: Span,
}

pub(crate) struct Gen<'a> {
    pub t: &'a TypesOutput,
    pub db: &'a TypeDb,
    pub body: &'a Body,
    pub n: usize,
    pub static_r: usize,
    /// Region phổ quát (chữ ký của chính hàm này): biến → tên. Phần tử 0 là `'static`.
    pub univ: Vec<(usize, RegionRef)>,
    univ_map: BTreeMap<RegionRef, usize>,
    /// ADR-023 §16: `(a, b)` nghĩa là `a : b` được hứa bởi kiểu tham số (`&'b S<'a>`); đã đóng bắc cầu sau `setup_universals`.
    pub implied: BTreeSet<(usize, usize)>,
    wf_cache: BTreeMap<Ty, WfPairs>,
    pub cons: Vec<Cons>,
    adt_inv: BTreeMap<gt_resolve::DefId, bool>,
    /// ADT đang tính `adt_invariant` (chặn vòng) và chỉ số thấp nhất của nút ngăn xếp bị cạnh lùi chạm tới (V3-43)
    adt_stack: Vec<gt_resolve::DefId>,
    adt_low: usize,
    /// Kết quả của `adt_variance`.
    adt_var: BTreeMap<gt_resolve::DefId, Rc<[bool]>>,
    /// Lần đầu một chốt chặn phòng thủ bị chạm tới ⇒ ICE (fail-closed, nguyên tắc P3): `check_body` báo E9901 thay vì kết luận.
    pub ice: Option<String>,
    pub restricted_fn: Option<(Span, &'static str)>,
    cur: (Option<Location>, Span),
    /// đột biến đang chọn (chỉ có khi bật feature `mutant-probe`)
    #[cfg(feature = "mutant-probe")]
    pub mutant: Mutant,
}

/// Một lượt duyệt các trường của `adt` cho `Gen::adt_variance`.
struct VarianceWalk<'x> {
    db: &'x TypeDb,
    adt: &'x AdtDef,
    /// tham số `k` đứng ở một vị trí bất biến
    inv: Vec<bool>,
    /// tham số `k` có được nhắc tới
    seen: Vec<bool>,
    /// các ADT gặp trong trường
    adts: Vec<gt_resolve::DefId>,
    known: &'x BTreeMap<gt_resolve::DefId, Vec<bool>>,
    solved: &'x BTreeMap<gt_resolve::DefId, Rc<[bool]>>,
    /// đột biến M238: không ghi nhận gì ở dưới `&`
    loose_ref: bool,
    muted: bool,
}

impl VarianceWalk<'_> {
    /// `false`: số vùng ghi ở trường không khớp kiểu của nó.
    fn fields(&mut self) -> bool {
        let adt = self.adt;
        let fields: Vec<(&Ty, &[RegionRef])> = match &adt.kind {
            AdtKind::Struct(fs) => fs.iter().map(|f| (&f.ty, &f.regions[..])).collect(),
            AdtKind::Enum(vs) => {
                if vs.iter().any(|v| v.fields.len() != v.regions.len()) {
                    return false;
                }
                let pairs = vs.iter().flat_map(|v| v.fields.iter().zip(&v.regions));
                pairs.map(|(t, r)| (t, &r[..])).collect()
            }
        };
        fields.into_iter().all(|(t, regions)| {
            let mut at = regions.iter();
            self.ty(t, &mut at, false) && at.next().is_none()
        })
    }

    fn mark(&mut self, k: Option<usize>, inv: bool) {
        if let Some(k) = k {
            self.seen[k] = true;
            self.inv[k] |= inv && !self.muted;
        }
    }

    fn region(&mut self, r: Option<&RegionRef>, inv: bool) -> bool {
        match r {
            Some(RegionRef::Named(n)) => {
                let k = self.adt.lt_names.iter().position(|x| x == n);
                self.mark(k, inv);
                k.is_some()
            }
            Some(RegionRef::Static) => true,
            Some(RegionRef::Anon(_)) | None => false,
        }
    }

    fn ty(&mut self, t: &Ty, at: &mut std::slice::Iter<'_, RegionRef>, inv: bool) -> bool {
        match t {
            Ty::Ref(m, i) => {
                let ok = self.region(at.next(), inv);
                let muted = self.muted;
                self.muted |= self.loose_ref && !*m;
                let ok = ok && self.ty(i, at, inv || *m);
                self.muted = muted;
                ok
            }
            // con trỏ thô và kiểu hàm: cả ADT bất biến
            Ty::RawPtr(_, i) => {
                self.inv.fill(true);
                self.ty(i, at, true)
            }
            Ty::Fn(..) => {
                self.inv.fill(true);
                true
            }
            Ty::Array(i, _) | Ty::Slice(i) => self.ty(i, at, inv),
            Ty::Tuple(v) => v.iter().all(|x| self.ty(x, at, inv)),
            Ty::Adt(d, args) => {
                self.adts.push(*d);
                let Some(lts) = self.db.adts.get(d).map(|a| a.lt_names.len()) else {
                    return false;
                };
                // chưa có bảng (lượt đầu) = chưa biết bất biến: điểm bất động đi lên từ đó
                let table = match (self.solved.get(d), self.known.get(d)) {
                    (Some(v), _) => v.to_vec(),
                    (None, Some(v)) => v.clone(),
                    (None, None) => vec![false; lts + args.len()],
                };
                table.len() == lts + args.len()
                    && (0..lts).all(|k| self.region(at.next(), inv || table[k]))
                    && (args.iter().zip(&table[lts..])).all(|(a, i)| self.ty(a, at, inv || *i))
            }
            Ty::Param(p) => {
                let k = self.adt.generics.iter().position(|g| g.id == *p);
                self.mark(k.map(|k| self.adt.lt_names.len() + k), inv);
                k.is_some()
            }
            // không có vùng, tham số hay kiểu con; liệt kê hết để biến thể mới buộc phải được xử lý ở đây
            Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Str => true,
            Ty::Never | Ty::Infer(_) | Ty::Err => true,
        }
    }
}

fn flat(s: &Slots) -> Vec<usize> {
    let mut v: Vec<usize> = s.iter().flatten().copied().collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Đột biến có thể chọn lúc chạy (CHỈ khi bật feature `mutant-probe`; không có feature ⇒ `probe!` luôn là `false`, mã đột biến không tồn tại).
#[cfg(feature = "mutant-probe")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mutant {
    /// bản gốc
    #[default]
    None,
    /// 238: `ty_invariant` và `adt_variance` coi `&T` là hiệp biến (LỎNG hơn: đối chứng dương, phải bị bắt)
    M238,
    /// 361: `Rvalue::Repeat` quan hệ hai chiều (CHẶT hơn)
    M361,
    /// 591: kết quả lời gọi quan hệ hai chiều (CHẶT hơn)
    M591,
    /// 554: `&self` khai báo như `&!self` (CHẶT hơn)
    M554,
    /// G2.1.c: BỎ ràng buộc WF/implied bound của `&'b T` (FB-C9, R6) — LỎNG hơn: đối chứng dương, bộ sinh `shared_arena`/`arena_vec` phải TỰ bắt
    MNoWf,
}

macro_rules! probe {
    ($self:ident, $m:ident) => {{
        #[cfg(feature = "mutant-probe")]
        {
            $self.mutant == Mutant::$m
        }
        #[cfg(not(feature = "mutant-probe"))]
        {
            false
        }
    }};
}

impl<'a> Gen<'a> {
    pub fn new(t: &'a TypesOutput, body: &'a Body) -> Gen<'a> {
        let n = body.region_count as usize;
        let mut g = Gen {
            t,
            db: &t.db,
            body,
            n: n + 1,
            static_r: n,
            univ: vec![(n, RegionRef::Static)],
            univ_map: BTreeMap::new(),
            implied: BTreeSet::new(),
            wf_cache: BTreeMap::new(),
            cons: Vec::new(),
            adt_inv: BTreeMap::new(),
            adt_stack: Vec::new(),
            adt_low: usize::MAX,
            adt_var: BTreeMap::new(),
            ice: None,
            restricted_fn: None,
            cur: (None, body.span),
            #[cfg(feature = "mutant-probe")]
            mutant: Mutant::None,
        };
        g.univ_map.insert(RegionRef::Static, n);
        g.setup_universals();
        g.trait_fn_types();
        for l in &body.locals {
            let slots: Vec<usize> = l.regions.iter().map(|r| r.0 as usize).collect();
            g.cur = (None, l.span);
            g.require_wf(&l.ty, &slots);
        }
        g.cur = (None, body.span);
        g
    }

    pub fn fresh(&mut self) -> usize {
        self.n += 1;
        self.n - 1
    }

    fn universal(&mut self, r: &RegionRef) -> usize {
        if let Some(v) = self.univ_map.get(r) {
            return *v;
        }
        let v = self.fresh();
        self.univ_map.insert(r.clone(), v);
        self.univ.push((v, r.clone()));
        v
    }

    /// Chốt chặn phòng thủ bị chạm: ghi ICE (lần đầu), đếm, và trả `false` để đường bảo thủ cũ vẫn chạy tiếp (không bao giờ
    /// chấp nhận trong im lặng: `check_body` thấy `ice` và báo E9901).
    fn defend(&mut self, what: &str) -> bool {
        FALLBACKS.fetch_add(1, Ordering::Relaxed);
        if self.ice.is_none() {
            self.ice = Some(format!("chốt chặn phòng thủ bị chạm tới: {what}"));
        }
        false
    }

    fn alias(&mut self, a: usize, b: usize) {
        self.add(a, b);
        self.add(b, a);
    }

    pub fn add(&mut self, a: usize, b: usize) {
        if a != b {
            self.cons.push(Cons {
                a,
                b,
                at: self.cur.0,
                span: self.cur.1,
            });
        }
    }

    /// `A : B` cho mọi cặp.
    fn outl(&mut self, a: &[usize], b: &[usize]) {
        for x in a {
            for y in b {
                self.add(*x, *y);
            }
        }
    }

    fn setup_universals(&mut self) {
        let rsig = self.t.regions.get(&self.body.sig_node).cloned();
        let body = self.body;
        let mut implied = Vec::new();
        for i in 1..=body.arg_count {
            let regs = &body.locals[i].regions;
            let mut us = Vec::new();
            let refs: &[RegionRef] = rsig
                .as_ref()
                .and_then(|s| s.inputs.get(i - 1))
                .map_or(&[], |v| v.as_slice());
            for (k, r) in regs.iter().enumerate() {
                let u = match refs.get(k) {
                    Some(rr) => self.universal(rr),
                    None => {
                        // không khớp chữ ký (không nên xảy ra): ICE
                        self.defend("tham số không khớp RegionSig của chính hàm");
                        let v = self.fresh();
                        self.univ.push((v, RegionRef::Anon(10_000 + v as u32)));
                        v
                    }
                };
                self.alias(r.0 as usize, u);
                us.push(u);
            }
            implied.extend(self.assume_wf(&body.locals[i].ty, &us));
        }
        let outs: Vec<RegionRef> = rsig.map_or_else(Vec::new, |s| s.output.clone());
        let mut ret = Vec::new();
        for (k, r) in body.locals[0].regions.iter().enumerate() {
            let u = if body.kind == BodyKind::Fn {
                match outs.get(k) {
                    Some(rr) => self.universal(rr),
                    None => {
                        self.defend("giá trị trả về không khớp RegionSig của chính hàm");
                        let v = self.fresh();
                        self.univ.push((v, RegionRef::Anon(20_000 + v as u32)));
                        v
                    }
                }
            } else {
                self.static_r
            };
            self.alias(r.0 as usize, u);
            ret.push(u);
        }
        // Lời hứa của kiểu trả về dùng được vì nơi gọi giữ nó; trừ cặp đòi `'static`: gọi qua giá trị hàm hay qua trait (impl được trả `'static`
        // chỗ trait không ghi) thì nơi gọi không thấy. Mọi khác biệt khác giữa impl và trait đã bị E0311.
        if body.kind == BodyKind::Fn {
            let out = self.assume_wf(&body.locals[0].ty, &ret);
            implied.extend(out.into_iter().filter(|(_, b)| *b != self.static_r));
        }
        self.implied = implied.into_iter().filter(|(a, b)| a != b).collect();
        loop {
            let more: Vec<(usize, usize)> = self
                .implied
                .iter()
                .flat_map(|(a, b)| {
                    self.implied
                        .range((*b, 0)..=(*b, usize::MAX))
                        .map(move |(_, c)| (*a, *c))
                })
                .filter(|p| p.0 != p.1 && !self.implied.contains(p))
                .collect();
            if more.is_empty() {
                break;
            }
            self.implied.extend(more);
        }
    }

    /// FB-FNTRAIT-1. Hàm tổng quát `T: Tr` nhận giá trị hàm qua chữ ký trait (`ƒ(&i32) → Self`) và gọi nó khi `Self` chưa mang vùng nào,
    /// nên quan hệ vùng của giá trị hàm mất hẳn. Chỗ duy nhất thấy cả kiểu hàm lẫn vùng của `Self` là impl: áp luật ADR-023 §14 ở đây.
    fn trait_fn_types(&mut self) {
        let (db, body) = (self.db, self.body);
        if body.kind != BodyKind::Fn {
            return;
        }
        let Some((imp, member)) = db.impls.iter().find_map(|i| {
            let m = i.members.iter().find(|m| m.node == body.node)?;
            Some((i, m))
        }) else {
            return;
        };
        let Some(tr) = &imp.trait_ref else {
            return;
        };
        let Some(td) = db.traits.get(&tr.trait_def) else {
            self.defend("impl của trait không có trong cơ sở kiểu");
            return;
        };
        let Some(decl) = td.members.iter().find(|t| t.name == member.name) else {
            self.defend("hàm của impl không có trong trait");
            return;
        };
        for d in decl.params.iter().chain(std::iter::once(&decl.ret)) {
            let i = d.subst(&|p| {
                (p.owner == td.node && p.index == SELF_INDEX).then(|| imp.self_ty.clone())
            });
            let mut fns = Vec::new();
            fn_types(d, &i, &mut fns);
            for (fd, fi) in fns {
                let mut pvars = BTreeMap::new();
                self.fn_generic_regions(fd, fi, &mut pvars);
                // nhiều vùng trong `Self`: giá trị hàm có thể tráo chúng mà nơi gọi qua `T` không biết
                if self.restricted_fn.is_some() || pvars.values().map(Vec::len).sum::<usize>() > 1 {
                    self.restricted_fn = Some((
                        member.span,
                        "kiểu hàm trong chữ ký trait nhắc tới `Self`, mà `Self` ở impl này mang tham chiếu: gọi qua tham số kiểu sẽ mất ràng buộc vùng",
                    ));
                    return;
                }
            }
        }
    }

    // ---------------- place / operand ----------------

    fn nslots(&self, ty: &Ty) -> usize {
        region_slots(self.db, ty)
    }

    fn local_slots(&self, l: Local) -> Slots {
        self.body.locals[l.index()]
            .regions
            .iter()
            .map(|r| vec![r.0 as usize])
            .collect()
    }

    /// Slots của một chỗ và kiểu của nó. `derefs`: với mỗi `Deref` của một tham chiếu, (bó region của tham chiếu, là `&`?).
    pub fn place_slots(&mut self, p: &Place) -> (Slots, Ty, Vec<(Vec<usize>, bool)>) {
        let mut slots = self.local_slots(p.local);
        let mut ty = self.body.locals[p.local.index()].ty.clone();
        let mut derefs = Vec::new();
        let mut variant = 0;
        for e in &p.projection {
            match (e, ty.clone()) {
                (PlaceElem::Deref, Ty::Ref(m, inner)) => {
                    let Some(first) = slots.first().cloned() else {
                        // tham chiếu mà không còn slot region ⇒ bó rỗng ⇒ thiếu ràng buộc reborrow: KHÔNG được nới lặng lẽ (FAIL_OPEN_AUDIT B2)
                        self.defend("place_slots: Deref tham chiếu không còn slot region");
                        break;
                    };
                    derefs.push((first, !m));
                    slots = slots.into_iter().skip(1).collect();
                    ty = *inner;
                }
                (PlaceElem::Deref, Ty::RawPtr(_, inner)) => ty = *inner,
                (PlaceElem::Field(i, fty), Ty::Tuple(ts)) => {
                    let off: usize = ts.iter().take(*i as usize).map(|t| self.nslots(t)).sum();
                    let n = self.nslots(fty);
                    slots = slots.into_iter().skip(off).take(n).collect();
                    ty = fty.clone();
                }
                (PlaceElem::Field(i, fty), Ty::Adt(d, args)) => {
                    slots = self.field_slots(d, &args, variant, *i as usize, fty, &slots);
                    variant = 0;
                    ty = fty.clone();
                }
                (PlaceElem::Downcast(v), t) => {
                    variant = *v as usize;
                    ty = t;
                }
                (PlaceElem::Index(_), Ty::Array(t, _) | Ty::Slice(t)) => ty = *t,
                (PlaceElem::Subslice { .. }, Ty::Array(t, _) | Ty::Slice(t)) => {
                    ty = Ty::Slice(t);
                }
                (e, t) => {
                    // tổ hợp (phép chiếu, kiểu) lạ: trước đây bỏ qua ⇒ slot sai lặng lẽ (FAIL_OPEN_AUDIT B2)
                    if !matches!(t, Ty::Err) {
                        self.defend(&format!("place_slots: phép chiếu {e:?} trên kiểu {t:?}"));
                    }
                    break;
                }
            }
        }
        (slots, ty, derefs)
    }

    /// ADR-023 §15. Vùng của một trường: mỗi vị trí vùng trong kiểu KHAI BÁO của trường là một lifetime của ADT, `'static`, hay nằm trong một tham số
    /// kiểu; lấy đúng vị trí tương ứng của `parent`. `walk` đi trên biến giả rồi tra ngược, nên cách đếm vị trí chỉ có một nơi.
    fn field_slots(
        &mut self,
        d: gt_resolve::DefId,
        args: &[Ty],
        variant: usize,
        index: usize,
        inst: &Ty,
        parent: &Slots,
    ) -> Slots {
        let db = self.db;
        let Some(adt) = db.adts.get(&d) else {
            self.defend("thiếu khai báo ADT");
            return Vec::new();
        };
        let field = match &adt.kind {
            AdtKind::Struct(fs) if variant == 0 => fs.get(index).map(|f| (&f.ty, &f.regions)),
            AdtKind::Enum(vs) => vs
                .get(variant)
                .and_then(|v| v.fields.get(index).zip(v.regions.get(index))),
            AdtKind::Struct(_) => None,
        };
        let Some((decl, regions)) = field else {
            self.defend("thiếu khai báo trường ADT");
            return Vec::new();
        };
        let mut at = parent.iter();
        let mut back: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        let mut names = BTreeMap::new();
        for l in &adt.lt_names {
            let v = self.fresh();
            names.insert(RegionRef::Named(l.clone()), v);
            back.extend(at.next().map(|s| (v, s.clone())));
        }
        let mut pvars: BTreeMap<ParamId, Vec<usize>> = BTreeMap::new();
        for (g, a) in adt.generics.iter().zip(args) {
            let vs: Vec<usize> = (0..self.nslots(a)).map(|_| self.fresh()).collect();
            for v in &vs {
                back.extend(at.next().map(|s| (*v, s.clone())));
            }
            pvars.insert(g.id, vs);
        }
        back.insert(self.static_r, vec![self.static_r]);
        let mut pos = regions.iter();
        let mut vars = Vec::new();
        if at.next().is_some()
            || !self.walk(decl, inst, &mut pos, &mut names, &mut pvars, &mut vars)
            || pos.next().is_some()
            || vars.len() != self.nslots(inst)
        {
            self.defend("vùng trường ADT không khớp");
            return Vec::new();
        }
        let out: Option<Slots> = vars.iter().map(|v| back.get(v).cloned()).collect();
        out.unwrap_or_else(|| {
            self.defend("trường nhắc vùng không phải của ADT");
            Vec::new()
        })
    }

    /// ADR-023 §14 khi DỰNG ADT: trường kiểu hàm nhắc tham số kiểu buộc bó vùng của ADT thành một (ADT có trường hàm là bất biến).
    fn adt_fn_fields(&mut self, d: gt_resolve::DefId, v: usize, args: &[Ty], dslots: &Slots) {
        let db = self.db;
        let Some(adt) = db.adts.get(&d) else {
            self.defend("dựng ADT: không có trong cơ sở kiểu");
            return;
        };
        let decls: Vec<Ty> = match &adt.kind {
            AdtKind::Struct(fs) => fs.iter().map(|f| f.ty.clone()).collect(),
            AdtKind::Enum(vs) => {
                let Some(v) = vs.get(v) else {
                    self.defend("dựng ADT: thiếu biến thể");
                    return;
                };
                v.fields.clone()
            }
        };
        let insts = gt_mir::types::variant_fields(self.db, d, v as u32, args);
        if decls.len() != insts.len() {
            self.defend("dựng ADT: số trường khai báo và đã thế không khớp");
            return;
        }
        for (decl, inst) in decls.iter().zip(&insts) {
            let mut fns = Vec::new();
            fn_types(decl, inst, &mut fns);
            for (fd, fi) in fns {
                let mut pvars = BTreeMap::new();
                self.fn_generic_regions(fd, fi, &mut pvars);
                if !pvars.is_empty() {
                    let all = flat(dslots);
                    for w in all.windows(2) {
                        self.add(w[0], w[1]);
                        self.add(w[1], w[0]);
                    }
                }
            }
        }
    }

    /// FB-FNFIELD-1. Giá trị ADT có thể được dựng ở nơi chưa biết vùng của tham số kiểu (thân hàm generic) rồi mới gán lại trường hàm, nên ràng buộc
    /// của `adt_fn_fields` phải áp cho KIỂU của mọi biến cục bộ, không chỉ lúc dựng. Mọi giá trị đều đi qua một biến cục bộ.
    fn ty_fn_fields(&mut self, ty: &Ty, slots: &[usize]) {
        if slots.is_empty() {
            return;
        }
        match ty {
            Ty::Ref(_, t) => self.ty_fn_fields(t, &slots[1..]),
            Ty::Array(t, _) | Ty::Slice(t) | Ty::RawPtr(_, t) => self.ty_fn_fields(t, slots),
            Ty::Tuple(ts) => self.args_fn_fields(ts, slots),
            Ty::Adt(d, args) => {
                if self.adt_links(*d, args, &mut Vec::new()) {
                    for w in slots.windows(2) {
                        self.alias(w[0], w[1]);
                    }
                }
                let lt = self.db.adts.get(d).map_or(0, |a| a.lt_params);
                self.args_fn_fields(args, &slots[lt.min(slots.len())..]);
            }
            _ => {}
        }
    }

    fn args_fn_fields(&mut self, ts: &[Ty], mut slots: &[usize]) {
        for t in ts {
            let n = self.nslots(t);
            let Some((now, rest)) = slots.split_at_checked(n) else {
                self.defend("trường kiểu hàm: kiểu vượt số vị trí region");
                return;
            };
            self.ty_fn_fields(t, now);
            slots = rest;
        }
    }

    /// ADT (kể cả qua trường lồng) có trường hàm nối vùng của các tham số kiểu.
    fn adt_links(&mut self, d: gt_resolve::DefId, args: &[Ty], seen: &mut Vec<Ty>) -> bool {
        let me = Ty::Adt(d, args.to_vec());
        if self.nslots(&me) == 0 || seen.contains(&me) {
            return false;
        }
        // kiểu đệ quy không đều có thể lớn mãi, thậm chí gấp đôi mỗi tầng: quá sâu hoặc quá lớn thì coi là có nối (bảo thủ)
        if seen.len() >= 64 || !small_ty(&me, &mut 512) {
            return true;
        }
        seen.push(me);
        let db = self.db;
        let decls: Vec<Vec<Ty>> = match db.adts.get(&d).map(|a| &a.kind) {
            Some(AdtKind::Struct(fs)) => vec![fs.iter().map(|f| f.ty.clone()).collect()],
            Some(AdtKind::Enum(vs)) => vs.iter().map(|v| v.fields.clone()).collect(),
            None => {
                self.defend("trường kiểu hàm: ADT không có trong cơ sở kiểu");
                return true;
            }
        };
        for (v, decls) in decls.iter().enumerate() {
            let insts = gt_mir::types::variant_fields(db, d, v as u32, args);
            for (decl, inst) in decls.iter().zip(&insts) {
                let mut fns = Vec::new();
                fn_types(decl, inst, &mut fns);
                for (fd, fi) in fns {
                    let mut pvars = BTreeMap::new();
                    self.fn_generic_regions(fd, fi, &mut pvars);
                    if !pvars.is_empty() {
                        return true;
                    }
                }
                if self.ty_links(inst, seen) {
                    return true;
                }
            }
        }
        false
    }

    fn ty_links(&mut self, t: &Ty, seen: &mut Vec<Ty>) -> bool {
        match t {
            Ty::Ref(_, t) | Ty::Array(t, _) | Ty::Slice(t) | Ty::RawPtr(_, t) => {
                self.ty_links(t, seen)
            }
            Ty::Tuple(ts) => ts.iter().any(|t| self.ty_links(t, seen)),
            Ty::Adt(d, args) => {
                self.adt_links(*d, args, seen) || args.iter().any(|t| self.ty_links(t, seen))
            }
            _ => false,
        }
    }

    /// ADR-023 §14: hàm generic nhận kiểu hàm nhắc tham số kiểu (`call_it<T>(f: ƒ(&i32) → T)`) mà lấy làm GIÁ TRỊ thì ràng buộc phải áp
    /// lúc gọi, nhưng kiểu giá trị không còn ghi nó ⇒ từ chối ngay tại đây khi tham số kiểu mang vùng.
    fn fn_item_higher_order(&mut self, node: gt_ast::NodeId, generics: &[Ty]) {
        let db = self.db;
        let Some(sig) = db.sig_by_node(node) else {
            self.defend("giá trị hàm thiếu chữ ký");
            return;
        };
        let imp = db
            .impls
            .iter()
            .find(|i| i.members.iter().any(|m| m.node == node));
        let gps: Vec<&GParam> = imp
            .iter()
            .flat_map(|i| i.generics.iter())
            .chain(sig.generics.iter())
            .collect();
        if gps.len() != generics.len() {
            self.defend("giá trị hàm: số đối số kiểu không khớp");
            return;
        }
        let inst: BTreeMap<ParamId, &Ty> = gps.iter().map(|g| g.id).zip(generics).collect();
        for d in sig.params.iter().chain(std::iter::once(&sig.ret)) {
            let i = d.subst(&|p| inst.get(&p).map(|t| (*t).clone()));
            let mut fns = Vec::new();
            fn_types(d, &i, &mut fns);
            for (fd, fi) in fns {
                let mut pvars = BTreeMap::new();
                self.fn_generic_regions(fd, fi, &mut pvars);
                if !pvars.is_empty() {
                    self.restricted_fn.get_or_insert((
                        self.cur.1,
                        "hàm nhận giá trị hàm qua tham số kiểu mang tham chiếu không lấy làm giá trị được, hãy gọi trực tiếp",
                    ));
                }
            }
        }
    }

    fn operand_slots(&mut self, o: &Operand) -> Slots {
        // ADR-023 §12. Mỗi vùng đầu vào độc lập. ADR-042 đã buộc
        // từng đầu ra với mọi đầu vào ở điểm gọi.
        if let Operand::Const(Const::FnItem { node, generics, .. }) = o {
            self.fn_item_higher_order(*node, generics);
            if let (Some(sig), Some(decl)) = (self.t.regions.get(node), self.db.sig_by_node(*node))
            {
                // FnSigInfo tách self khỏi params, RegionSig đặt self ở đầu.
                let offset = usize::from(decl.self_kind.is_some());
                if let Some(kind) = decl.self_kind {
                    let receiver = self
                        .db
                        .impls
                        .iter()
                        .find(|i| i.members.iter().any(|m| m.node == *node))
                        .map(|i| {
                            self.nslots(&i.self_ty) + usize::from(kind != gt_ast::SelfKind::Value)
                        });
                    if receiver.is_none() || receiver != sig.inputs.first().map(Vec::len) {
                        self.defend("giá trị phương thức thiếu vùng self");
                    }
                }
                if sig.inputs.len() != decl.params.len() + offset
                    || sig
                        .inputs
                        .iter()
                        .skip(offset)
                        .zip(&decl.params)
                        .any(|(rs, t)| rs.len() != self.nslots(t))
                    || sig.output.len() != self.nslots(&decl.ret)
                {
                    self.defend("giá trị hàm có RegionSig không khớp");
                }
                let mut inputs = std::collections::BTreeSet::new();
                let independent = sig
                    .inputs
                    .iter()
                    .flatten()
                    .all(|r| *r != RegionRef::Static && inputs.insert(r));
                let mut outputs = std::collections::BTreeSet::new();
                // kết quả 'static ở vị trí HIỆP BIẾN mạnh hơn điều kiểu hàm hứa; thiếu cờ ⇒ coi là bất biến
                let inv_known = sig.output_inv.len() == sig.output.len();
                if !independent
                    || !sig.output.iter().enumerate().all(|(k, r)| {
                        (*r == RegionRef::Static && inv_known && !sig.output_inv[k])
                            || (inputs.contains(r) && outputs.insert(r))
                    })
                {
                    self.restricted_fn.get_or_insert((
                        self.cur.1,
                        "kiểu giá trị hàm không biểu diễn được ràng buộc vùng của chữ ký, hãy gọi trực tiếp",
                    ));
                }
            } else {
                self.defend("giá trị hàm thiếu RegionSig");
            }
        }
        match o {
            Operand::Copy(p) | Operand::Move(p) => self.place_slots(p).0,
            Operand::Const(c) => vec![vec![self.static_r]; self.nslots(&const_ty(c))],
        }
    }

    /// ADT có vị trí có thể NHẬN tham chiếu không (`sink_types`/`fn_use`, FB-C36). Cố ý thô theo cấp ADT; quan hệ kiểu dùng `adt_variance`.
    fn adt_invariant(&mut self, d: gt_resolve::DefId) -> bool {
        // V3-43: cạnh lùi của chu trình ADT coi là `false` (điểm bất động nhỏ nhất) nhưng kết quả của nút nằm TRONG chu trình
        // (phụ thuộc nút ngoài đang tính) KHÔNG được ghi nhớ — nếu không, `B` trong `A → B → A` bị đóng băng `false` dù `A` bất biến.
        if let Some(k) = self.adt_stack.iter().position(|x| *x == d) {
            self.adt_low = self.adt_low.min(k);
            return false;
        }
        if let Some(v) = self.adt_inv.get(&d) {
            return *v;
        }
        // mutability bên trong: ghi được qua `&` nên MỌI vị trí region bên trong bất biến, kể cả khi chỉ có `&` tới nó (điều kiện cứng Giang 2026-10-07)
        if self
            .db
            .adts
            .get(&d)
            .and_then(|a| a.lang)
            .is_some_and(gt_types::Lang::interior_mutable)
        {
            self.adt_inv.insert(d, true);
            return true;
        }
        let depth = self.adt_stack.len();
        self.adt_stack.push(d);
        let tys: Vec<Ty> = match self.db.adts.get(&d).map(|a| &a.kind) {
            Some(AdtKind::Struct(fs)) => fs.iter().map(|f| f.ty.clone()).collect(),
            Some(AdtKind::Enum(vs)) => vs.iter().flat_map(|v| v.fields.clone()).collect(),
            None => {
                // ADT không có định nghĩa ⇒ KHÔNG được coi là "không bất biến" (nới) — FAIL_OPEN_AUDIT B3
                self.defend("adt_invariant: ADT không có trong cơ sở kiểu");
                self.adt_stack.pop();
                return true;
            }
        };
        let inv = tys.iter().any(|t| self.ty_invariant(t));
        self.adt_stack.pop();
        if inv {
            self.adt_inv.insert(d, true); // `true` là kết quả cuối (đơn điệu) dù có chu trình
        } else if self.adt_low >= depth {
            self.adt_low = usize::MAX;
            self.adt_inv.insert(d, false);
        } // else: `false` tạm dựa vào nút ngoài đang tính — không ghi nhớ
        inv
    }

    fn ty_invariant(&mut self, t: &Ty) -> bool {
        match t {
            Ty::Ref(true, _) | Ty::RawPtr(..) | Ty::Fn(..) => true,
            Ty::Ref(false, _) if probe!(self, M238) => false,
            Ty::Ref(false, i) | Ty::Array(i, _) | Ty::Slice(i) => self.ty_invariant(i),
            Ty::Tuple(v) => v.iter().any(|x| self.ty_invariant(x)),
            Ty::Adt(d, args) => self.adt_invariant(*d) || args.iter().any(|x| self.ty_invariant(x)),
            _ => false,
        }
    }

    /// ADR-023 §18. Tham số nào của ADT bất biến: các lifetime rồi các tham số kiểu, theo thứ tự khai báo. `&!'a T` hiệp biến theo `'a` và bất
    /// biến theo mọi vùng trong `T`. Điểm bất động nhỏ nhất trên MỌI ADT chạm tới được từ `d`, nên chu trình không cần xử lý riêng (V3-43).
    fn adt_variance(&mut self, d: gt_resolve::DefId) -> Rc<[bool]> {
        if let Some(v) = self.adt_var.get(&d) {
            return v.clone();
        }
        let db = self.db;
        let mut table: BTreeMap<gt_resolve::DefId, Vec<bool>> = BTreeMap::new();
        let mut todo = vec![d];
        while let Some(x) = todo.pop() {
            if table.contains_key(&x) || self.adt_var.contains_key(&x) {
                continue;
            }
            let Some(adt) = db.adts.get(&x) else {
                // ADT không có định nghĩa ⇒ KHÔNG được coi là hiệp biến (nới) — FAIL_OPEN_AUDIT B3
                self.defend("adt_variance: ADT không có trong cơ sở kiểu");
                return Rc::from([true]);
            };
            // mutability bên trong: ghi được qua `&` nên MỌI vị trí region bên trong bất biến, kể cả khi chỉ có `&` tới nó (điều kiện cứng Giang 2026-10-07)
            let mut v = VarianceWalk {
                db,
                adt,
                inv: vec![
                    adt.lang.is_some_and(gt_types::Lang::interior_mutable);
                    adt.lt_names.len() + adt.generics.len()
                ],
                seen: vec![false; adt.lt_names.len() + adt.generics.len()],
                adts: Vec::new(),
                known: &BTreeMap::new(),
                solved: &self.adt_var,
                loose_ref: probe!(self, M238),
                muted: false,
            };
            let ok = v.fields();
            // tham số không trường nào nhắc tới: không suy ra được gì ⇒ bất biến
            let inv = v.inv.iter().zip(&v.seen).map(|(i, s)| *i || !*s);
            let inv: Vec<bool> = inv.collect();
            todo.extend(v.adts);
            if !ok {
                self.defend("adt_variance: vùng của trường không khớp kiểu khai báo");
                return Rc::from([true]);
            }
            table.insert(x, inv);
        }
        loop {
            let mut next = table.clone();
            for (x, inv) in &mut next {
                let mut v = VarianceWalk {
                    db,
                    adt: &db.adts[x],
                    inv: std::mem::take(inv),
                    seen: vec![false; table[x].len()],
                    adts: Vec::new(),
                    known: &table,
                    solved: &self.adt_var,
                    loose_ref: probe!(self, M238),
                    muted: false,
                };
                v.fields();
                *inv = v.inv;
            }
            if next == table {
                break;
            }
            table = next;
        }
        let solved = table.into_iter().map(|(x, v)| (x, Rc::from(v)));
        self.adt_var.extend(solved);
        self.adt_var[&d].clone()
    }

    /// ADR-023 §16. `&'b T` chỉ tồn tại khi mọi vùng trong `T` sống ít nhất bằng `'b`: các cặp `(vùng trong, 'b)` của một kiểu, kể cả trong
    /// trường của ADT, theo chỉ số vị trí vùng. Con trỏ thô, kiểu hàm và trường đòi `'static` không hứa gì. `None`: kiểu quá lớn để duyệt hết.
    fn wf_index(&mut self, ty: &Ty) -> WfPairs {
        if let Some(p) = self.wf_cache.get(ty) {
            return p.clone();
        }
        // chỉ số vị trí được dời lên cao để không lẫn với biến region thật (`'static`) mà `field_slots` trả về
        const ID: usize = usize::MAX / 2;
        let slots: Slots = (0..self.nslots(ty)).map(|k| vec![ID + k]).collect();
        let (n, cons, restricted) = (self.n, self.cons.len(), self.restricted_fn);
        let mut out = BTreeSet::new();
        let mut left = WF_MAX_NODES;
        self.wf_walk(ty, &slots, &mut Vec::new(), &mut left, &mut out);
        // `field_slots` chỉ được dùng để tra vị trí: biến tạm và ràng buộc của kiểu hàm trong trường không thuộc chỗ này
        self.n = n;
        self.cons.truncate(cons);
        self.restricted_fn = restricted;
        let pairs = (left > 0).then(|| {
            out.into_iter()
                .filter(|(a, b)| a != b && *a >= ID && *b >= ID)
                .map(|(a, b)| (a - ID, b - ID))
                .collect()
        });
        self.wf_cache.insert(ty.clone(), pairs.clone());
        pairs
    }

    fn wf_walk(
        &mut self,
        ty: &Ty,
        slots: &[Vec<usize>],
        open: &mut Vec<gt_resolve::DefId>,
        left: &mut u32,
        out: &mut BTreeSet<(usize, usize)>,
    ) {
        // dưới hai vị trí thì không có cặp nào
        if slots.len() < 2 || *left == 0 {
            return;
        }
        *left -= 1;
        match ty {
            Ty::Ref(_, inner) => {
                for s in slots[1..].iter().flatten() {
                    out.extend(slots[0].iter().map(|r| (*s, *r)));
                }
                self.wf_walk(inner, &slots[1..], open, left, out);
            }
            Ty::Tuple(ts) => self.wf_each(ts, slots, open, left, out),
            Ty::Array(t, _) | Ty::Slice(t) => self.wf_walk(t, slots, open, left, out),
            Ty::Adt(d, args) => {
                let own = slots.len() - args.iter().map(|a| self.nslots(a)).sum::<usize>();
                self.wf_each(args, &slots[own..], open, left, out);
                if open.contains(d) {
                    return;
                }
                open.push(*d);
                let parent = slots.to_vec();
                let variants = match self.db.adts.get(d).map(|a| &a.kind) {
                    Some(AdtKind::Enum(vs)) => vs.len(),
                    Some(AdtKind::Struct(_)) => 1,
                    None => {
                        self.defend("wf_walk: ADT không có trong cơ sở kiểu");
                        return;
                    }
                };
                for v in 0..variants {
                    let fields = gt_mir::types::variant_fields(self.db, *d, v as u32, args);
                    for (i, f) in fields.iter().enumerate() {
                        if self.nslots(f) >= 2 {
                            let fs = self.field_slots(*d, args, v, i, f, &parent);
                            self.wf_walk(f, &fs, open, left, out);
                        }
                    }
                }
                open.pop();
            }
            // không hứa gì về vùng bên trong
            Ty::RawPtr(..) | Ty::Fn(..) => {}
            Ty::Int(_)
            | Ty::Float(_)
            | Ty::Bool
            | Ty::Char
            | Ty::Str
            | Ty::Never
            | Ty::Param(_)
            | Ty::Infer(_)
            | Ty::Err => {
                self.defend("wf_walk: kiểu không có vùng mà có vị trí vùng");
            }
        }
    }

    fn wf_each(
        &mut self,
        ts: &[Ty],
        slots: &[Vec<usize>],
        open: &mut Vec<gt_resolve::DefId>,
        left: &mut u32,
        out: &mut BTreeSet<(usize, usize)>,
    ) {
        let mut o = 0;
        for t in ts {
            let n = self.nslots(t);
            self.wf_walk(t, &slots[o..o + n], open, left, out);
            o += n;
        }
    }

    /// Lời hứa của một kiểu trong chữ ký của chính hàm này. Kiểu quá lớn: không dùng lời hứa nào.
    fn assume_wf(&mut self, ty: &Ty, slots: &[usize]) -> Vec<(usize, usize)> {
        self.wf_index(ty).map_or_else(Vec::new, |p| {
            p.iter().map(|(a, b)| (slots[*a], slots[*b])).collect()
        })
    }

    /// Đòi kiểu của một giá trị giữ mọi lời hứa của nó. Kiểu quá lớn: đồng nhất mọi vùng, tức là chặt hơn mọi lời hứa.
    fn require_wf(&mut self, ty: &Ty, slots: &[usize]) {
        if slots.len() != self.nslots(ty) {
            self.defend("require_wf: số vị trí vùng không khớp kiểu");
            return;
        }
        match self.wf_index(ty) {
            Some(p) => {
                for (a, b) in p.iter() {
                    self.add(slots[*a], slots[*b]);
                }
            }
            None => {
                for w in slots.windows(2) {
                    self.alias(w[0], w[1]);
                }
            }
        }
    }

    /// `src` → `dst` (src outlives dst ở vị trí hiệp biến; hai chiều ở vị trí bất biến).
    fn relate(&mut self, ty: &Ty, src: &[Vec<usize>], dst: &[Vec<usize>], inv: bool) {
        if src.len() != dst.len() {
            RELATE_MISMATCHES.fetch_add(1, Ordering::Relaxed);
            self.defend("relate: số vị trí region của nguồn và đích không khớp");
            let (a, b) = (flat(&src.to_vec()), flat(&dst.to_vec()));
            self.outl(&a, &b);
            return;
        }
        match ty {
            Ty::Ref(m, inner) => {
                if src.is_empty() {
                    self.defend("relate: tham chiếu không có vị trí region");
                    return;
                }
                self.outl(&src[0], &dst[0]);
                if inv {
                    self.outl(&dst[0], &src[0]);
                }
                self.relate(inner, &src[1..], &dst[1..], inv || *m);
            }
            Ty::Tuple(ts) => {
                let mut o = 0;
                for t in ts {
                    let n = self.nslots(t);
                    self.relate(t, &src[o..o + n], &dst[o..o + n], inv);
                    o += n;
                }
            }
            Ty::Array(t, _) | Ty::Slice(t) => self.relate(t, src, dst, inv),
            Ty::RawPtr(_, t) => self.relate(t, src, dst, true),
            Ty::Adt(d, args) => {
                let Some(lt) = self.db.adts.get(d).map(|a| a.lt_params) else {
                    self.defend("relate: ADT không có trong cơ sở kiểu");
                    return;
                };
                let variance = self.adt_variance(*d);
                // thiếu mục (ADT hỏng, đã báo lỗi nội bộ) ⇒ bất biến
                let invariant = |k: usize| inv || variance.get(k) != Some(&false);
                for i in 0..lt.min(src.len()) {
                    self.outl(&src[i], &dst[i]);
                    if invariant(i) {
                        self.outl(&dst[i], &src[i]);
                    }
                }
                let mut o = lt;
                for (k, a) in args.iter().enumerate() {
                    let n = self.nslots(a);
                    if o + n <= src.len() {
                        self.relate(a, &src[o..o + n], &dst[o..o + n], invariant(lt + k));
                    } else {
                        self.defend("relate: đối số kiểu vượt số vị trí region");
                    }
                    o += n;
                }
            }
            _ => {}
        }
    }

    // ---------------- sinh ràng buộc ----------------

    pub fn generate(&mut self) {
        let body = self.body;
        for d in &body.locals {
            let slots: Vec<usize> = d.regions.iter().map(|r| r.0 as usize).collect();
            self.ty_fn_fields(&d.ty, &slots);
        }
        for (bi, bb) in body.blocks.iter().enumerate() {
            for (si, s) in bb.statements.iter().enumerate() {
                self.cur = (
                    Some(Location {
                        block: BasicBlock(bi as u32),
                        statement: si,
                    }),
                    s.source.span,
                );
                if let StatementKind::Assign(dst, rv) = &s.kind {
                    self.assign(dst, rv);
                }
            }
            if let Some(t) = &bb.terminator {
                self.cur = (
                    Some(Location {
                        block: BasicBlock(bi as u32),
                        statement: bb.statements.len(),
                    }),
                    t.source.span,
                );
                if let TerminatorKind::Call {
                    callee, args, dest, ..
                } = &t.kind
                {
                    self.call(callee, args, dest);
                }
            }
        }
    }

    fn assign(&mut self, dst: &Place, rv: &Rvalue) {
        let (dslots, dty, _) = self.place_slots(dst);
        match rv {
            Rvalue::Use(o) => {
                let s = self.operand_slots(o);
                self.relate(&dty, &s, &dslots, false);
            }
            Rvalue::Repeat(o, _) => {
                let s = self.operand_slots(o);
                if let Ty::Array(el, _) = &dty {
                    self.relate(el, &s, &dslots, probe!(self, M361));
                }
            }
            Rvalue::Ref(b, _, place) => {
                let region = self.body.borrows[b.index()].region.0 as usize;
                let (pslots, pty, derefs) = self.place_slots(place);
                // dst: &'b T
                if let Some(d0) = dslots.first() {
                    let d0 = d0.clone();
                    self.outl(&[region], &d0);
                }
                if let Ty::Ref(m, inner) = &dty {
                    let rest: Slots = dslots.iter().skip(1).cloned().collect();
                    self.relate(inner, &pslots, &rest, *m);
                }
                let _ = pty;
                // ràng buộc đúng-đắn (WF/implied bound) của `&'b T`: mọi region BÊN TRONG kiểu được mượn phải sống ít nhất bằng `'b`.
                // Thiếu nó thì `s ≔ v.as_slice()` (v: Vec<'a, T> giữ `&'a Arena`) không giữ khoản vay Arena sống tới lần dùng `s` cuối ⇒ `reset`
                // rồi đọc `s` bị chấp nhận (FB-C9, dùng-sau-reset).
                if !probe!(self, MNoWf) {
                    let inner_regions = flat(&pslots);
                    self.outl(&inner_regions, &[region]);
                }
                // reborrow: từ deref trong cùng ra ngoài; dừng sau tham chiếu CHUNG đầu tiên
                for (r, shared) in derefs.iter().rev() {
                    self.outl(r, &[region]);
                    if *shared {
                        break;
                    }
                }
            }
            Rvalue::Aggregate(kind, ops) => match kind {
                AggregateKind::Tuple => {
                    let Ty::Tuple(ts) = &dty else {
                        // đích của Aggregate::Tuple không phải tuple: không được bỏ qua việc liên hệ region (FAIL_OPEN_AUDIT R3)
                        self.defend("tuple: kiểu đích không phải tuple");
                        return;
                    };
                    let mut o = 0;
                    for (op, t) in ops.iter().zip(ts) {
                        let n = self.nslots(t);
                        let s = self.operand_slots(op);
                        if o + n <= dslots.len() {
                            self.relate(t, &s, &dslots[o..o + n], false);
                        } else {
                            self.defend("tuple: phần tử vượt số vị trí region của đích");
                        }
                        o += n;
                    }
                }
                AggregateKind::Array(el) => {
                    for op in ops {
                        let s = self.operand_slots(op);
                        self.relate(el, &s, &dslots, false);
                    }
                }
                AggregateKind::Adt(d, v, args) => {
                    let fields = gt_mir::types::variant_fields(self.db, *d, *v, args);
                    if fields.len() != ops.len() {
                        self.defend("số trường khi dựng ADT không khớp");
                        return;
                    }
                    self.adt_fn_fields(*d, *v as usize, args, &dslots);
                    for (i, (op, ty)) in ops.iter().zip(fields).enumerate() {
                        let src = self.operand_slots(op);
                        let dst = self.field_slots(*d, args, *v as usize, i, &ty, &dslots);
                        // giá trị mới dựng chưa có bí danh: từng trường là một phép gán, chỗ bất biến BÊN TRONG kiểu của trường vẫn do `relate` đòi hai chiều.
                        // Kiểu của cả ADT bất biến không làm trường `&'a str` bất biến (`I { v: Vec::new(a), key: "" }`)
                        self.relate(&ty, &src, &dst, false);
                    }
                }
            },
            // không sinh/lan truyền tham chiếu
            Rvalue::Len(_)
            | Rvalue::Cast(..)
            | Rvalue::CastFits(..)
            | Rvalue::BinaryOp(..)
            | Rvalue::CheckedBinaryOp(..)
            | Rvalue::UnaryOp(..)
            | Rvalue::Discriminant(_) => {}
        }
    }

    // ---------------- lời gọi ----------------

    /// FB-IMPLREP-1. `t` (vùng đã xoá) đáp ứng trait `td` nhờ một impl có tham số kiểu lặp trong đầu đề (`⊐<T> Sw for (T, T)`), trực tiếp
    /// hoặc qua ràng buộc của impl đó? Impl như vậy đòi các vùng ở hai chỗ là một, và thân của nó được phép tráo chúng.
    fn impl_merges_regions(&self, td: gt_resolve::DefId, t: &Ty) -> bool {
        self.nslots(t) > 1 && self.merges(td, t, &mut Vec::new())
    }

    fn merges(
        &self,
        td: gt_resolve::DefId,
        t: &Ty,
        seen: &mut Vec<(gt_resolve::DefId, Ty)>,
    ) -> bool {
        if self.nslots(t) == 0 || seen.iter().any(|(d, s)| *d == td && s == t) {
            return false;
        }
        seen.push((td, t.clone()));
        let db = self.db;
        db.impls
            .iter()
            .filter(|i| i.trait_ref.as_ref().is_some_and(|r| r.trait_def == td))
            .any(|i| {
                let mut b = BTreeMap::new();
                header_binds(&i.generics, &i.self_ty, t, &mut b)
                    && (b.values().any(|(x, n)| *n > 1 && self.nslots(x) > 0)
                        || i.generics.iter().any(|g| {
                            b.get(&g.id).is_some_and(|(x, _)| {
                                g.bounds.iter().any(|r| self.merges(r.trait_def, x, seen))
                            })
                        }))
            })
    }

    fn call(&mut self, callee: &gt_mir::Callee, args: &[Operand], dest: &Place) {
        let arg_slots: Vec<Slots> = args.iter().map(|o| self.operand_slots(o)).collect();
        let (dslots, _dty, _) = self.place_slots(dest);
        let mut extra: Vec<usize> = Vec::new();
        if let gt_mir::Callee::Value(o) = callee {
            extra = flat(&self.operand_slots(o));
        }
        let mapped = match callee {
            gt_mir::Callee::Fn { node, generics } => {
                self.call_sig(*node, None, generics, &arg_slots, &dslots)
            }
            gt_mir::Callee::TraitMethod {
                trait_def,
                member,
                self_ty,
                generics,
            } => {
                let node = self
                    .db
                    .traits
                    .get(trait_def)
                    .and_then(|t| t.members.get(*member))
                    .map(|m| m.node);
                match node {
                    Some(n) => self.call_sig(
                        n,
                        Some((*trait_def, self_ty.clone())),
                        generics,
                        &arg_slots,
                        &dslots,
                    ),
                    None => self.defend("thành viên trait không có nút khai báo"),
                }
            }
            gt_mir::Callee::Value(_) => false,
        };
        if !mapped {
            if !matches!(callee, gt_mir::Callee::Value(_)) {
                FALLBACKS.fetch_add(1, Ordering::Relaxed);
            }
            // bảo thủ: mọi region đầu vào (và của callee) outlive nhau và outlive mọi region của đích
            let mut all: Vec<usize> = arg_slots.iter().flat_map(flat_ref).collect();
            all.extend(extra);
            all.sort_unstable();
            all.dedup();
            let d = flat(&dslots);
            for a in &all {
                for b in &all {
                    self.add(*a, *b);
                }
                for x in &d {
                    self.add(*a, *x);
                    // FB-C36 (Gemini G-01): callee không biết chữ ký ⇒ vị trí bất biến (`&Cell<&T>`, `&!T`) phải ĐẲNG THỨC, không chỉ `a : x`
                    self.add(*x, *a);
                }
            }
        }
    }

    /// Ánh xạ chữ ký callee (RegionSig) lên region của lời gọi. `false` nếu không khớp (dùng đường bảo thủ).
    fn call_sig(
        &mut self,
        node: gt_ast::NodeId,
        trait_ctx: Option<(gt_resolve::DefId, Ty)>,
        generics: &[Ty],
        arg_slots: &[Slots],
        dslots: &Slots,
    ) -> bool {
        let Some(sig) = self.db.sig_by_node(node).cloned() else {
            return self.defend("call_sig/walk: chữ ký không ánh xạ được");
        };
        let Some(rsig) = self.t.regions.get(&node).cloned() else {
            return self.defend("call_sig/walk: chữ ký không ánh xạ được");
        };
        // tham số kiểu: của impl chứa (nếu có) rồi của chính hàm
        let mut gps: Vec<GParam> = Vec::new();
        let mut self_decl: Option<Ty> = None;
        let mut trait_node = None;
        if let Some(imp) = self
            .db
            .impls
            .iter()
            .find(|i| i.members.iter().any(|m| m.node == node))
        {
            gps.extend(imp.generics.iter().cloned());
            self_decl = Some(imp.self_ty.clone());
        } else if let Some((td, _)) = &trait_ctx {
            trait_node = self.db.traits.get(td).map(|t| t.node);
            self_decl = trait_node.map(|n| {
                Ty::Param(ParamId {
                    owner: n,
                    index: SELF_INDEX,
                })
            });
        }
        gps.extend(sig.generics.iter().cloned());
        if gps.len() != generics.len() {
            return self.defend("call_sig/walk: chữ ký không ánh xạ được");
        }
        let mut inst: BTreeMap<ParamId, Ty> = BTreeMap::new();
        for (g, t) in gps.iter().zip(generics) {
            inst.insert(g.id, t.clone());
        }
        if let (Some(n), Some((_, st))) = (trait_node, &trait_ctx) {
            inst.insert(
                ParamId {
                    owner: n,
                    index: SELF_INDEX,
                },
                st.clone(),
            );
        }
        let sub = |t: &Ty| t.subst(&|p| inst.get(&p).cloned());
        // kiểu khai báo của từng tham số (self trước)
        let mut declared: Vec<Ty> = Vec::new();
        if let Some(k) = sig.self_kind {
            let Some(sd) = &self_decl else {
                return self.defend("walk: thiếu vị trí region");
            };
            declared.push(match k {
                gt_ast::SelfKind::Value => sd.clone(),
                gt_ast::SelfKind::Ref => Ty::Ref(probe!(self, M554), Box::new(sd.clone())),
                gt_ast::SelfKind::RefMut => Ty::Ref(true, Box::new(sd.clone())),
            });
        }
        declared.extend(sig.params.iter().cloned());
        if declared.len() != arg_slots.len() || rsig.inputs.len() != declared.len() {
            return self.defend("call_sig/walk: chữ ký không ánh xạ được");
        }
        let mut names: BTreeMap<RegionRef, usize> = BTreeMap::new();
        let mut pvars: BTreeMap<ParamId, Vec<usize>> = BTreeMap::new();
        let mut inst_params: Vec<Ty> = Vec::new();
        let mut lists: Vec<Vec<usize>> = Vec::new();
        for (d, pos) in declared.iter().zip(&rsig.inputs) {
            let it = sub(d);
            let mut iter = pos.iter();
            let mut out = Vec::new();
            if !self.walk(d, &it, &mut iter, &mut names, &mut pvars, &mut out)
                || iter.next().is_some()
            {
                return self.defend("call_sig/walk: chữ ký không ánh xạ được");
            }
            inst_params.push(it);
            lists.push(out);
        }
        let ret_inst = sub(&sig.ret);
        let mut iter = rsig.output.iter();
        let mut rout = Vec::new();
        if !self.walk(
            &sig.ret, &ret_inst, &mut iter, &mut names, &mut pvars, &mut rout,
        ) || iter.next().is_some()
        {
            return self.defend("call_sig/walk: chữ ký không ánh xạ được");
        }
        // FB-IMPLREP-1: impl đáp ứng ràng buộc có thể đồng nhất hai phần của kiểu, thân tổng quát không thấy điều đó
        let mut bounded: Vec<(ParamId, gt_resolve::DefId, Ty)> = Vec::new();
        for (g, t) in gps.iter().zip(generics) {
            bounded.extend(g.bounds.iter().map(|b| (g.id, b.trait_def, t.clone())));
        }
        if let (Some(n), Some((td, st))) = (trait_node, &trait_ctx) {
            let id = ParamId {
                owner: n,
                index: SELF_INDEX,
            };
            bounded.push((id, *td, st.clone()));
        }
        for (p, td, t) in bounded {
            if self.impl_merges_regions(td, &t)
                && let Some(v) = pvars.get(&p).cloned()
            {
                for w in v.windows(2) {
                    self.add(w[0], w[1]);
                    self.add(w[1], w[0]);
                }
            }
        }
        // ADR-023 §16: thân được dùng lời hứa ngầm của kiểu tham số, nên nơi gọi phải giữ nó, cả với kiểu trả về
        for ((it, l), a) in inst_params.iter().zip(&lists).zip(arg_slots) {
            let ls: Slots = l.iter().map(|v| vec![*v]).collect();
            self.relate(it, a, &ls, false);
            self.require_wf(it, l);
        }
        self.require_wf(&ret_inst, &rout);
        let rl: Slots = rout.into_iter().map(|v| vec![v]).collect();
        self.relate(&ret_inst, &rl, dslots, probe!(self, M591));
        true
    }

    /// Duyệt kiểu KHAI BÁO song song với kiểu đã thế và danh sách vị trí của RegionSig; sinh biến cho từng vị trí của kiểu đã thế.
    #[allow(clippy::too_many_arguments)]
    fn walk(
        &mut self,
        decl: &Ty,
        inst: &Ty,
        pos: &mut std::slice::Iter<'_, RegionRef>,
        names: &mut BTreeMap<RegionRef, usize>,
        pvars: &mut BTreeMap<ParamId, Vec<usize>>,
        out: &mut Vec<usize>,
    ) -> bool {
        match (decl, inst) {
            (Ty::Param(p), i) => {
                let n = self.nslots(i);
                let v = pvars.entry(*p).or_default();
                while v.len() < n {
                    let f = self.n;
                    self.n += 1;
                    v.push(f);
                }
                out.extend(v.iter().take(n).copied());
                true
            }
            (Ty::Ref(_, d), Ty::Ref(_, i)) => {
                let Some(r) = pos.next() else {
                    return self.defend("walk: thiếu vị trí region");
                };
                let v = self.name_var(r, names);
                out.push(v);
                self.walk(d, i, pos, names, pvars, out)
            }
            (Ty::Adt(dd, da), Ty::Adt(di, ia)) if dd == di && da.len() == ia.len() => {
                let Some(lt) = self.db.adts.get(dd).map(|a| a.lt_params) else {
                    return self.defend("walk: ADT không có trong cơ sở kiểu");
                };
                for _ in 0..lt {
                    let Some(r) = pos.next() else {
                        return self.defend("walk: thiếu vị trí region");
                    };
                    let v = self.name_var(r, names);
                    out.push(v);
                }
                da.iter()
                    .zip(ia)
                    .all(|(d, i)| self.walk(d, i, pos, names, pvars, out))
            }
            (Ty::Tuple(d), Ty::Tuple(i)) if d.len() == i.len() => d
                .iter()
                .zip(i)
                .all(|(d, i)| self.walk(d, i, pos, names, pvars, out)),
            (Ty::Array(d, _), Ty::Array(i, _))
            | (Ty::Slice(d), Ty::Slice(i))
            | (Ty::RawPtr(_, d), Ty::RawPtr(_, i)) => self.walk(d, i, pos, names, pvars, out),
            (Ty::Fn(..), _) => self.fn_generic_regions(decl, inst, pvars),
            (_, Ty::Fn(..)) => true,
            (d, i) => {
                // kiểu nguyên thuỷ cùng loại: không vị trí nào
                let ok = self.nslots(i) == 0 && self.nslots(d) == 0;
                if !ok {
                    self.defend("walk: kiểu khai báo và kiểu đã thế không cùng dạng");
                }
                ok
            }
        }
    }

    /// ADR-023 §14 (FB-BCK-STATIC-3). `Ty::Fn` không mang vùng, nên quan hệ vùng mà giá trị hàm tạo ra giữa các tham số KIỂU
    /// (mượn từ tham số sang kết quả, ghi tham số này vào tham số kia) phải áp ngay tại nơi thế tham số kiểu: đồng nhất vùng của
    /// chúng, hoặc từ chối khi quan hệ dính tới tham chiếu của riêng kiểu hàm.
    fn fn_generic_regions(
        &mut self,
        decl: &Ty,
        inst: &Ty,
        pvars: &mut BTreeMap<ParamId, Vec<usize>>,
    ) -> bool {
        let (Ty::Fn(dp, dr, _), Ty::Fn(ip, ir, _)) = (decl, inst) else {
            return self.defend("walk: kiểu hàm khai báo và kiểu đã thế không cùng dạng");
        };
        if dp.len() != ip.len() {
            return self.defend("walk: kiểu hàm khác số tham số");
        }
        let mut f = FnUse::default();
        for (d, i) in dp.iter().zip(ip) {
            if !self.fn_use(d, i, false, &mut f) {
                return false;
            }
        }
        let own_in = !f.owns.is_empty();
        // kết quả có thể mượn từ mọi đầu vào: mọi vị trí ở kết quả là đích của quan hệ
        if !self.fn_use(dr, ir, true, &mut f) {
            return false;
        }
        // chỉ tham số kiểu được thế bằng kiểu có vùng mới có gì để mất
        if f.params.is_empty() || !(f.param_sink || f.own_sink) {
            return true;
        }
        // Một tham chiếu riêng ở đầu vào chỉ rò được sang kết quả, hoặc sang một chỗ nhận CÙNG kiểu (đã xoá vùng) với nó: giá trị hàm
        // buộc hai vùng với nhau chỉ qua tham số kiểu của chính nó, vì §12 đã đòi mọi vùng khai ở đầu vào độc lập.
        let own_flows =
            own_in && (self.nslots(ir) > 0 || f.owns.iter().any(|t| f.sinks.contains(t)));
        if f.nested || f.own_sink || own_flows {
            self.restricted_fn.get_or_insert((
                self.cur.1,
                "kiểu hàm chứa tham số kiểu mang tham chiếu cùng tham chiếu riêng của nó, không theo dõi được vùng; hãy gọi trực tiếp hoặc dùng tham số kiểu cho mọi vị trí",
            ));
        }
        let mut all: Vec<usize> = Vec::new();
        for (p, n) in f.params {
            let v = pvars.entry(p).or_default();
            while v.len() < n {
                let x = self.n;
                self.n += 1;
                v.push(x);
            }
            all.extend(v.iter().take(n));
        }
        for w in all.windows(2) {
            self.add(w[0], w[1]);
            self.add(w[1], w[0]);
        }
        true
    }

    /// Gom kiểu của mọi chỗ mang vùng ở vị trí nhận trong một kiểu đã thế.
    fn sink_types(&mut self, i: &Ty, sink: bool, out: &mut Vec<Ty>) {
        match i {
            Ty::Ref(m, t) => {
                if sink {
                    out.push(i.clone());
                }
                self.sink_types(t, sink || *m, out);
            }
            Ty::RawPtr(_, t) => self.sink_types(t, true, out),
            Ty::Array(t, _) | Ty::Slice(t) => self.sink_types(t, sink, out),
            Ty::Tuple(ts) => {
                for t in ts {
                    self.sink_types(t, sink, out);
                }
            }
            Ty::Adt(d, args) => {
                let sink = sink || self.adt_invariant(*d);
                if sink && self.nslots(i) > 0 {
                    out.push(i.clone());
                }
                for t in args {
                    self.sink_types(t, sink, out);
                }
            }
            Ty::Fn(..) | Ty::Param(_) => {}
            _ => {
                if self.nslots(i) > 0 {
                    self.defend("sink_types: kiểu mang vùng chưa được duyệt");
                }
            }
        }
    }

    /// Duyệt một tham số/kết quả của kiểu hàm khai báo. `sink`: vị trí có thể NHẬN tham chiếu (kết quả, dưới `&!`, chỗ bất biến).
    fn fn_use(&mut self, d: &Ty, i: &Ty, sink: bool, f: &mut FnUse) -> bool {
        match (d, i) {
            (Ty::Param(p), i) => {
                let n = self.nslots(i);
                if n > 0 {
                    f.params.insert(*p, n);
                    let before = f.sinks.len();
                    self.sink_types(i, sink, &mut f.sinks);
                    f.param_sink |= f.sinks.len() > before;
                }
                true
            }
            (Ty::Ref(m, d), Ty::Ref(_, i)) => {
                f.owns.push(Ty::Ref(*m, i.clone()));
                f.own_sink |= sink;
                self.fn_use(d, i, sink || *m, f)
            }
            (Ty::RawPtr(_, d), Ty::RawPtr(_, i)) => self.fn_use(d, i, true, f),
            (Ty::Array(d, _), Ty::Array(i, _)) | (Ty::Slice(d), Ty::Slice(i)) => {
                self.fn_use(d, i, sink, f)
            }
            (Ty::Tuple(d), Ty::Tuple(i)) if d.len() == i.len() => {
                d.iter().zip(i).all(|(d, i)| self.fn_use(d, i, sink, f))
            }
            (Ty::Adt(dd, da), Ty::Adt(di, ia)) if dd == di && da.len() == ia.len() => {
                let Some(lt) = self.db.adts.get(dd).map(|a| a.lt_params) else {
                    return self.defend("walk: ADT không có trong cơ sở kiểu");
                };
                let sink = sink || self.adt_invariant(*dd);
                if lt > 0 {
                    f.owns.push(Ty::Adt(*di, ia.clone()));
                    f.own_sink |= sink;
                }
                da.iter().zip(ia).all(|(d, i)| self.fn_use(d, i, sink, f))
            }
            (Ty::Fn(dp, dr, _), Ty::Fn(ip, ir, _)) if dp.len() == ip.len() => {
                // hàm bậc cao: không theo dõi, chỉ gom tham số kiểu để từ chối
                f.nested = true;
                dp.iter().zip(ip).all(|(d, i)| self.fn_use(d, i, true, f))
                    && self.fn_use(dr, ir, true, f)
            }
            (d, i) => {
                let ok = self.nslots(d) == 0 && self.nslots(i) == 0;
                if !ok {
                    self.defend("walk: kiểu hàm khai báo và kiểu đã thế không cùng dạng");
                }
                ok
            }
        }
    }

    fn name_var(&mut self, r: &RegionRef, names: &mut BTreeMap<RegionRef, usize>) -> usize {
        if *r == RegionRef::Static {
            return self.static_r;
        }
        if let Some(v) = names.get(r) {
            return *v;
        }
        let v = self.n;
        self.n += 1;
        names.insert(r.clone(), v);
        v
    }
}

/// Kiểu có không quá `left` nút (dừng ngay khi vượt).
fn small_ty(t: &Ty, left: &mut u32) -> bool {
    if *left == 0 {
        return false;
    }
    *left -= 1;
    match t {
        Ty::Ref(_, t) | Ty::Array(t, _) | Ty::Slice(t) | Ty::RawPtr(_, t) => small_ty(t, left),
        Ty::Tuple(ts) | Ty::Adt(_, ts) => ts.iter().all(|t| small_ty(t, left)),
        Ty::Fn(ps, r, _) => ps.iter().all(|t| small_ty(t, left)) && small_ty(r, left),
        _ => true,
    }
}

/// Các cặp kiểu hàm (khai báo, đã thế) nằm trong một kiểu trường.
fn fn_types<'t>(d: &'t Ty, i: &'t Ty, out: &mut Vec<(&'t Ty, &'t Ty)>) {
    match (d, i) {
        (Ty::Fn(..), _) => out.push((d, i)),
        (Ty::Ref(_, d), Ty::Ref(_, i))
        | (Ty::RawPtr(_, d), Ty::RawPtr(_, i))
        | (Ty::Array(d, _), Ty::Array(i, _))
        | (Ty::Slice(d), Ty::Slice(i)) => fn_types(d, i, out),
        (Ty::Tuple(d), Ty::Tuple(i)) | (Ty::Adt(_, d), Ty::Adt(_, i)) => {
            for (d, i) in d.iter().zip(i) {
                fn_types(d, i, out);
            }
        }
        _ => {}
    }
}

/// Khớp đầu đề impl với một kiểu đã xoá vùng; ghi kiểu và số lần xuất hiện của từng tham số kiểu của impl.
fn header_binds<'t>(
    gps: &[GParam],
    h: &Ty,
    t: &'t Ty,
    b: &mut BTreeMap<ParamId, (&'t Ty, u32)>,
) -> bool {
    match (h, t) {
        (Ty::Param(p), _) if gps.iter().any(|g| g.id == *p) => {
            let e = b.entry(*p).or_insert((t, 0));
            e.1 += 1;
            e.0 == t
        }
        (Ty::Ref(m, h), Ty::Ref(n, t)) | (Ty::RawPtr(m, h), Ty::RawPtr(n, t)) => {
            m == n && header_binds(gps, h, t, b)
        }
        (Ty::Array(h, _), Ty::Array(t, _)) | (Ty::Slice(h), Ty::Slice(t)) => {
            header_binds(gps, h, t, b)
        }
        (Ty::Adt(d, h), Ty::Adt(e, t)) => {
            d == e && h.len() == t.len() && h.iter().zip(t).all(|(h, t)| header_binds(gps, h, t, b))
        }
        (Ty::Tuple(h), Ty::Tuple(t)) => {
            h.len() == t.len() && h.iter().zip(t).all(|(h, t)| header_binds(gps, h, t, b))
        }
        (Ty::Fn(hp, hr, _), Ty::Fn(tp, tr, _)) => {
            hp.len() == tp.len()
                && hp.iter().zip(tp).all(|(h, t)| header_binds(gps, h, t, b))
                && header_binds(gps, hr, tr, b)
        }
        _ => h == t,
    }
}

/// Kết quả duyệt một kiểu hàm khai báo (ADR-023 §14).
#[derive(Default)]
struct FnUse {
    /// tham số kiểu được thế bằng kiểu có vùng, kèm số vị trí
    params: BTreeMap<ParamId, usize>,
    /// có tham số kiểu như vậy ở vị trí nhận tham chiếu
    param_sink: bool,
    /// kiểu (đã thế) của từng tham chiếu/ADT có lifetime của riêng kiểu hàm
    owns: Vec<Ty>,
    /// kiểu (đã thế) của từng chỗ mang vùng nằm ở vị trí nhận bên trong tham số kiểu
    sinks: Vec<Ty>,
    /// tham chiếu riêng đó nằm ở vị trí nhận
    own_sink: bool,
    nested: bool,
}

fn flat_ref(s: &Slots) -> Vec<usize> {
    flat(s)
}
