//! `TypeDb`: các bảng kết quả của gt-types (ADT, trait, chữ ký, impl, lang item) — chỉ đọc sau M4, dùng chung với các
//! pass sau (bước hạ MIR, M5; ADR-020 §1). Truy vấn `is_copy`/`needs_drop`/`satisfies_bound` nằm ở đây để Env và MIR dùng chung.
use crate::collect::{AdtDef, AdtKind, FnSigInfo, ImplDef, Lang, TraitDef};
use crate::infer::InferCtx;
use crate::traits::{Bound, fresh_args, subst_with};
use crate::ty::Ty;
use gt_ast::NodeId;
use gt_resolve::DefId;
use std::collections::{BTreeMap, HashSet};

/// Số vị trí region của `ty` theo thứ tự duyệt trước: mỗi `&`/`&!`, mỗi tham số lifetime của ADT; không đi vào kiểu hàm;
/// con trỏ thô không có region riêng.
#[must_use]
pub fn region_slots(db: &TypeDb, ty: &Ty) -> usize {
    match ty {
        Ty::Ref(_, inner) => 1 + region_slots(db, inner),
        Ty::Adt(d, args) => {
            db.adts.get(d).map_or(0, |a| a.lt_params)
                + args.iter().map(|a| region_slots(db, a)).sum::<usize>()
        }
        Ty::Tuple(v) => v.iter().map(|a| region_slots(db, a)).sum(),
        Ty::Array(t, _) | Ty::Slice(t) | Ty::RawPtr(_, t) => region_slots(db, t),
        _ => 0,
    }
}

#[derive(Clone, Debug, Default)]
pub struct TypeDb {
    pub adts: BTreeMap<DefId, AdtDef>,
    pub traits: BTreeMap<DefId, TraitDef>,
    /// Chữ ký hàm (không thuộc impl/trait) + module chứa.
    pub fns: BTreeMap<DefId, (FnSigInfo, DefId)>,
    pub consts: BTreeMap<DefId, Ty>,
    pub impls: Vec<ImplDef>,
    pub lang: BTreeMap<Lang, DefId>,
    /// `Drop` NGƯỜI DÙNG đã qua kiểm của M4 (ADR-C18): ADT → thành viên `drop` của impl (thân có MIR, instance không đối số kiểu).
    /// Chỉ các mục ở đây được drop glue GỌI; `⊐ Drop for` của prelude (`Buf`, `Guard`: thân rỗng, không có MIR) không có mặt.
    pub user_drops: BTreeMap<DefId, NodeId>,
    /// Chương trình có tạo `Owned<_>` không (một biểu thức có kiểu nhắc tới `Owned`; giá trị Owned CHỈ sinh từ `Owned::new` của prelude vì
    /// literal bị cấm). Cùng `user_drops` quyết định có cần drop glue: không có cả hai ⇒ mọi glue rỗng (ADR-C18).
    pub owned_used: bool,
    /// Chương trình có biểu thức mang kiểu nhắc tới `Secret` (ADR-P2-03): bật glue xoá + xoá-sau-move.
    pub secret_used: bool,
    /// NodeId của hàm/thành viên → chỗ của nó (`index_nodes`). Chỉ để tra nhanh: kết quả luôn được đối chiếu lại, hụt thì duyệt như cũ.
    node_index: BTreeMap<NodeId, NodeSlot>,
    /// Tên phương thức → các impl có thể cung cấp nó (tự viết hoặc nhờ thân mặc định của trait), theo thứ tự khai báo; lập cùng
    /// `node_index`. `indexed_impls` = số impl lúc lập: khác `impls.len()` thì không dùng bảng.
    by_method: BTreeMap<String, Vec<usize>>,
    indexed_impls: usize,
}

#[derive(Clone, Copy, Debug)]
enum NodeSlot {
    Fn(DefId),
    Impl(usize, usize),
    Trait(DefId, usize),
}

/// `a` là kiểu đầu đề của impl, `b` là kiểu đang tra. Một kiểu có tên không bao giờ hợp nhất được với kiểu có tên khác hay với một tham số
/// kiểu (cứng trong thân generic): loại sớm, khỏi thử từng impl (bậc hai theo số impl).
pub(crate) fn heads_differ(a: &Ty, b: &Ty) -> bool {
    matches!((a, b), (Ty::Adt(x, _), Ty::Adt(y, _)) if x != y)
        || matches!((a, b), (Ty::Adt(..), Ty::Param(_)))
}

/// Các trường cần glue của một struct/tuple/biến thể: (chỉ số trường, kiểu trường, glue), theo thứ tự khai báo.
pub type GlueFields = Vec<(u32, Ty, Glue)>;

/// Drop glue của một kiểu CỤ THỂ (ADR-C18): việc cần làm khi một giá trị kiểu đó hết đời. Một nguồn sự thật cho thông dịch, codegen,
/// M6 (drop có ý nghĩa là một lần dùng) và M8 (cạnh gọi ngầm tới `drop`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Glue {
    /// không có gì để chạy
    Nothing,
    /// gọi `drop` người dùng (thành viên impl `NodeId`, instance không đối số) trên chính chỗ, RỒI glue của các trường
    Call(NodeId, Box<Glue>),
    /// `Owned<T>` (ADR-C18 bước 2): glue của `T` tại khối heap mà chỗ trỏ tới, RỒI trả khối (`gritrt_heap_free(ptr, size_of T, align_of T)`)
    /// `true` (khối nằm trong một `Secret` đang chết; B6 §30): ghi 0 toàn khối (`gritrt_secret_wipe(ptr, size_of T)`) NGAY TRƯỚC khi trả.
    Free(Ty, Box<Glue>, bool),
    /// `Vec<T>` nằm trong một `Secret` đang chết (B6 §30.6): ghi 0 CẢ bộ đệm `[ptr, cap·size_of T)` trong Arena (`cap = 0` ⇒ chưa có bộ đệm, không làm gì).
    /// Ngoài `Secret`, `Vec`/`Text` không có glue.
    Buffer(Ty),
    /// `Secret<T>` (ADR-P2-03): glue của `T` (trường `v`) RỒI xoá toàn bộ byte của `Secret<T>` tại chỗ (`gritrt_secret_wipe`)
    Wipe(Box<Glue>),
    /// struct/tuple: các trường có glue ≠ `Nothing`, theo thứ tự khai báo: (chỉ số trường, kiểu trường, glue)
    Fields(GlueFields),
    /// enum: chỉ biến thể đang có chạy; (chỉ số biến thể, các trường có glue của biến thể đó)
    Variants(Vec<(u32, GlueFields)>),
    /// mảng `[T; n]`: glue của từng phần tử theo chỉ số tăng
    Array(u64, Ty, Box<Glue>),
}

impl Glue {
    #[must_use]
    pub fn is_nothing(&self) -> bool {
        matches!(self, Glue::Nothing)
    }

    /// Mọi `drop` người dùng mà glue này có thể gọi (cho đồ thị gọi của M8 và bảng instance).
    pub fn calls(&self, out: &mut Vec<NodeId>) {
        match self {
            Glue::Nothing | Glue::Buffer(_) => {}
            Glue::Call(n, g) => {
                if !out.contains(n) {
                    out.push(*n);
                }
                g.calls(out);
            }
            Glue::Free(_, g, _) | Glue::Wipe(g) => g.calls(out),
            Glue::Fields(fs) => fs.iter().for_each(|(_, _, g)| g.calls(out)),
            Glue::Variants(vs) => vs
                .iter()
                .for_each(|(_, fs)| fs.iter().for_each(|(_, _, g)| g.calls(out))),
            Glue::Array(_, _, g) => g.calls(out),
        }
    }
}

/// Trần số nút kiểu hợp phải đi qua để dựng một drop glue. Đặt theo chi phí đo được của backend LLVM (release): 131 nghìn nút (`P^16<D>`)
/// dựng 5 s, 370 MB; 262 nghìn nút dựng 46 s, 1,3 GB. Bản chưa có trần nhận cả hai.
const MAX_GLUE_NODES: u32 = 150_000;

/// Trạng thái một lần dựng glue: kiểu đã biết là không có glue, và số nút đã đi.
#[derive(Default)]
struct GlueWalk {
    nothing: HashSet<(Ty, bool)>,
    nodes: u32,
}

impl TypeDb {
    /// Kiểu có thể chứa MUTABILITY BÊN TRONG (lang `cell`, và sau này Mutex/Atomic*) không? Dùng để loại vị từ khỏi `pure_preds` của M7:
    /// kết quả vị từ trên `&Cell` đổi được sau `cell.set(..)` nên không được coi là sự kiện ổn định. `generics` = tham số kiểu trong tầm
    /// (của hàm và của impl). Tham số kiểu KHÔNG có ràng buộc trait không bị quan sát được nội dung (tính tham số: thân không gọi được gì
    /// trên nó) nên không tính; tham số CÓ ràng buộc (một impl của trait có thể đọc ô) và biến suy luận tính là CÓ THỂ (fail-closed).
    #[must_use]
    pub fn may_have_interior_mut(&self, ty: &Ty, generics: &[&crate::collect::GParam]) -> bool {
        self.imut(ty, Some(generics), &mut Vec::new())
    }

    /// `params`: `Some(generics)` = tra ràng buộc; `None` = đang duyệt trường của ADT (tham số của ADT đã được kiểm qua đối số).
    fn imut(
        &self,
        ty: &Ty,
        params: Option<&[&crate::collect::GParam]>,
        seen: &mut Vec<DefId>,
    ) -> bool {
        match ty {
            Ty::Infer(_) => true,
            Ty::Param(p) => params.is_some_and(|gs| {
                gs.iter()
                    .find(|g| g.id == *p)
                    .is_none_or(|g| !g.bounds.is_empty())
            }),
            Ty::Tuple(v) => v.iter().any(|t| self.imut(t, params, seen)),
            Ty::Array(t, _) | Ty::Slice(t) | Ty::Ref(_, t) | Ty::RawPtr(_, t) => {
                self.imut(t, params, seen)
            }
            Ty::Adt(d, args) => {
                // ADT không có trong db (db không nhất quán): KHÔNG được coi là "không có mutability bên trong" — bảo thủ `true` (vị từ không còn được mô hình hoá thuần)
                let Some(adt) = self.adts.get(d) else {
                    return true;
                };
                if adt.lang.is_some_and(Lang::interior_mutable) {
                    return true;
                }
                if args.iter().any(|t| self.imut(t, params, seen)) {
                    return true;
                }
                if seen.contains(d) {
                    return false;
                }
                seen.push(*d);
                let fields: Vec<&Ty> = match &adt.kind {
                    AdtKind::Struct(fs) => fs.iter().map(|f| &f.ty).collect(),
                    AdtKind::Enum(vs) => vs.iter().flat_map(|v| v.fields.iter()).collect(),
                };
                fields.into_iter().any(|t| self.imut(t, None, seen))
            }
            _ => false,
        }
    }

    /// Tìm impl của `trait_def` cho `ty` (đã giải); `scope` là các ràng buộc có hiệu lực cho tham số kiểu trong `ty`
    /// (FB-C10: ràng buộc inline của impl được kiểm TRONG phạm vi này, không phải phạm vi rỗng). Trả (chỉ số impl, tham số impl) nếu có đúng một.
    pub(crate) fn find_impl(
        &self,
        infer: &mut InferCtx,
        trait_def: DefId,
        ty: &Ty,
        scope: &[Bound],
        depth: u32,
    ) -> Option<(usize, Vec<Ty>)> {
        if depth > 8 {
            return None;
        }
        let mut found = Vec::new();
        for (i, imp) in self.impls.iter().enumerate() {
            // `⊐ … for <tên không phải kiểu>` đã báo lỗi ở đầu đề; `Ty::Err` hợp nhất với mọi thứ nên không được tham gia chọn impl
            if imp.trait_ref.as_ref().map(|t| t.trait_def) != Some(trait_def)
                || matches!(imp.self_ty, Ty::Err)
                || heads_differ(&imp.self_ty, ty)
            {
                continue;
            }
            let ok = infer.probe(|inf| {
                let args = fresh_args(inf, &imp.generics);
                let st = subst_with(&imp.self_ty, &imp.generics, &args);
                if !inf.unify(&st, ty) {
                    return false;
                }
                // ràng buộc inline của impl phải thoả
                imp.generics.iter().zip(&args).all(|(g, a)| {
                    let a = inf.resolve(a);
                    g.bounds
                        .iter()
                        .all(|b| self.satisfies_bound(inf, &a, b.trait_def, scope, depth + 1))
                })
            });
            if ok {
                found.push(i);
            }
        }
        if found.len() != 1 {
            return None;
        }
        let imp = &self.impls[found[0]];
        let args = fresh_args(infer, &imp.generics);
        let st = subst_with(&imp.self_ty, &imp.generics, &args);
        infer.unify(&st, ty);
        Some((found[0], args))
    }

    /// MỘT NGUỒN SỰ THẬT chọn impl (ADR-032 §2): impl duy nhất của `trait_def` cho kiểu CỤ THỂ `ty` (không tham số/biến suy diễn),
    /// trả (chỉ số impl, đối số của impl đã giải). `None` nếu không có hoặc không duy nhất. Mono, codegen và thông dịch dùng hàm này;
    /// KHÔNG nơi nào tự cài khớp kiểu.
    #[must_use]
    pub fn select_impl(&self, trait_def: DefId, ty: &Ty) -> Option<(usize, Vec<Ty>)> {
        if select_impl_fault() || ty.has_param() || ty.has_infer() {
            return None;
        }
        if select_impl_first() {
            // CHỈ ĐỂ KIỂM ĐỘ NHẠY CỦA BỘ SINH (ADR-034): chọn impl ĐẦU của trait, bỏ qua kiểu
            let i = self
                .impls
                .iter()
                .position(|m| m.trait_ref.as_ref().map(|t| t.trait_def) == Some(trait_def))?;
            let mut inf = InferCtx::new();
            let args = fresh_args(&mut inf, &self.impls[i].generics);
            return Some((i, args.iter().map(|a| inf.resolve(a)).collect()));
        }
        let mut inf = InferCtx::new();
        let (i, args) = self.find_impl(&mut inf, trait_def, ty, &[], 0)?;
        Some((i, args.iter().map(|a| inf.resolve(a)).collect()))
    }

    /// Mọi thân CÓ THỂ chạy khi gọi phương thức của `trait_def` (tên `name`, hoặc mọi tên): thành viên của mọi impl và thân mặc định
    /// (ADR-P2-19). Cho các tầng xấp xỉ trên khi chưa biết impl; thiếu thân mặc định ở đây là bỏ sót.
    #[must_use]
    pub fn trait_method_nodes(&self, trait_def: DefId, name: Option<&str>) -> Vec<NodeId> {
        let wanted = |m: &FnSigInfo| match name {
            Some(n) => m.name == n,
            None => true,
        };
        let mut out: Vec<NodeId> = Vec::new();
        for i in &self.impls {
            if let Some(r) = &i.trait_ref
                && r.trait_def == trait_def
            {
                out.extend(i.members.iter().filter(|m| wanted(m)).map(|m| m.node));
            }
        }
        if let Some(td) = self.traits.get(&trait_def) {
            for m in &td.members {
                if td.defaults.contains(&m.node) && wanted(m) {
                    out.push(m.node);
                }
            }
        }
        out
    }

    /// Phân giải `trait_def::member` trên `self_ty` cụ thể thành (NodeId thành viên của impl, đối số instance = đối số impl ++ `method_args`).
    #[must_use]
    pub fn resolve_trait_method(
        &self,
        trait_def: DefId,
        member: usize,
        self_ty: &Ty,
        method_args: &[Ty],
    ) -> Option<(NodeId, Vec<Ty>)> {
        let td = self.traits.get(&trait_def)?;
        let decl = td.members.get(member)?;
        let (ii, mut all) = self.select_impl(trait_def, self_ty)?;
        let node = match self.impls[ii].members.iter().find(|m| m.name == decl.name) {
            Some(m) => m.node,
            // ADR-P2-19: impl không viết ⇒ thân mặc định, instance theo `[Self] ++ đối số phương thức`
            None if td.defaults.contains(&decl.node) => {
                all = vec![self_ty.clone()];
                decl.node
            }
            None => return None,
        };
        all.extend(method_args.iter().cloned());
        Some((node, all))
    }

    /// Thứ tự tham số kiểu của instance của hàm/thành viên `node`: generics của impl (nếu có) rồi của hàm.
    #[must_use]
    pub fn fn_params(&self, node: NodeId) -> Vec<crate::ty::ParamId> {
        if let Some(NodeSlot::Fn(d)) = self.node_index.get(&node)
            && let Some((sig, _)) = self.fns.get(d)
            && sig.node == node
        {
            return sig.generics.iter().map(|g| g.id).collect();
        }
        if let Some((imp, m)) = self.impl_member(node) {
            return imp
                .generics
                .iter()
                .chain(m.generics.iter())
                .map(|g| g.id)
                .collect();
        }
        for td in self.traits.values() {
            if let Some(m) = td
                .members
                .iter()
                .find(|m| m.node == node && td.defaults.contains(&node))
            {
                let this = crate::ty::ParamId {
                    owner: td.node,
                    index: crate::ty::SELF_INDEX,
                };
                return std::iter::once(this)
                    .chain(m.generics.iter().map(|g| g.id))
                    .collect();
            }
        }
        for (sig, _) in self.fns.values() {
            if sig.node == node {
                return sig.generics.iter().map(|g| g.id).collect();
            }
        }
        Vec::new()
    }

    /// `ty: trait_def` có thoả không? `scope` là các ràng buộc có hiệu lực (cho tham số kiểu).
    pub(crate) fn satisfies_bound(
        &self,
        infer: &mut InferCtx,
        ty: &Ty,
        trait_def: DefId,
        scope: &[Bound],
        depth: u32,
    ) -> bool {
        let ty = infer.resolve(ty);
        match &ty {
            Ty::Err => true,
            Ty::Infer(_) => true, // chưa biết: hoãn (bộ giải nghĩa vụ chạy lại sau khi mặc định hoá)
            _ => {
                if self.lang.get(&Lang::Copy) == Some(&trait_def) {
                    return self.is_copy(infer, &ty, scope, depth);
                }
                if self.lang.get(&Lang::Eq) == Some(&trait_def) {
                    return self.eq_able(infer, &ty, scope, depth);
                }
                if matches!(ty, Ty::Param(_))
                    && scope
                        .iter()
                        .any(|b| b.trait_def == trait_def && infer.resolve(&b.ty) == ty)
                {
                    return true;
                }
                // tham số kiểu còn có thể thoả qua impl phủ `⊐<T: A> B for T`
                self.find_impl(infer, trait_def, &ty, scope, depth)
                    .is_some()
            }
        }
    }

    /// `is_copy` cho M6 (ADR-018 §2): nguyên thuỷ số/bool/char, `&T`, con trỏ thô, hàm, `!`; tuple/mảng toàn phần tử Copy;
    /// ADT chỉ khi có `⊐ Copy for` hợp lệ; `&!T`, `Secret<_>`, `Cap<_>` không bao giờ.
    pub(crate) fn is_copy(
        &self,
        infer: &mut InferCtx,
        ty: &Ty,
        scope: &[Bound],
        depth: u32,
    ) -> bool {
        let ty = infer.resolve(ty);
        let settled = !ty.has_infer();
        self.is_copy_in(infer, &ty, settled, scope, depth)
    }

    /// Thân của [`Self::is_copy`] trên kiểu ĐÃ giải. `settled` = không còn biến kiểu nào: khi đó thành phần dùng luôn được, không giải
    /// lại (giải lại ở mỗi tầng chép cả cây con một lần nữa: cỡ × độ sâu — FB-CHECKSLOW-1).
    fn is_copy_in(
        &self,
        infer: &mut InferCtx,
        ty: &Ty,
        settled: bool,
        scope: &[Bound],
        depth: u32,
    ) -> bool {
        let part = |infer: &mut InferCtx, t: &Ty| {
            if settled {
                self.is_copy_in(infer, t, true, scope, depth)
            } else {
                self.is_copy(infer, t, scope, depth)
            }
        };
        match ty {
            Ty::Int(_)
            | Ty::Float(_)
            | Ty::Bool
            | Ty::Char
            | Ty::Never
            | Ty::Err
            | Ty::Fn(..)
            | Ty::RawPtr(..) => true,
            Ty::Ref(false, _) => true,
            Ty::Ref(true, _) | Ty::Str | Ty::Slice(_) => false,
            // `depth` là hạn mức của `find_impl` (chuỗi impl), không phải độ lồng kiểu
            Ty::Tuple(v) => v.iter().all(|t| part(infer, t)),
            Ty::Array(t, _) => part(infer, t),
            Ty::Infer(_) => true,
            Ty::Param(_) => {
                let Some(&copy) = self.lang.get(&Lang::Copy) else {
                    return false;
                };
                scope
                    .iter()
                    .any(|b| b.trait_def == copy && infer.resolve(&b.ty) == *ty)
            }
            Ty::Adt(d, _) => {
                if matches!(
                    self.adts.get(d).and_then(|a| a.lang),
                    Some(Lang::Secret | Lang::Cap)
                ) {
                    return false;
                }
                let Some(&copy) = self.lang.get(&Lang::Copy) else {
                    return false;
                };
                self.find_impl(infer, copy, ty, scope, depth).is_some()
            }
        }
    }

    /// So bằng THEO CẤU TRÚC được không (`Eq`, Kiểm kê GĐ1 2026-11-30): số nguyên, `bool`, `char`, `&str` (so byte); tuple toàn thành phần
    /// so được; ADT có `⊐ Eq for` hợp lệ (thoả ràng buộc của impl); tham số kiểu chỉ khi có ràng buộc `T: Eq` trong `scope`. KHÔNG BAO GIỜ:
    /// số thực (D4), `&T` (T ≠ str), `&!T`, con trỏ thô, hàm, lát/mảng (chưa khai triển được không vòng lặp), kiểu lang (Secret/Cap/…).
    pub(crate) fn eq_able(
        &self,
        infer: &mut InferCtx,
        ty: &Ty,
        scope: &[Bound],
        depth: u32,
    ) -> bool {
        let ty = infer.resolve(ty);
        if ty.depth() > 64 {
            return false;
        }
        match &ty {
            Ty::Int(_) | Ty::Bool | Ty::Char | Ty::Err | Ty::Infer(_) => true,
            Ty::Ref(false, inner) => matches!(**inner, Ty::Str),
            Ty::Tuple(v) => v.iter().all(|t| self.eq_able(infer, t, scope, depth)),
            Ty::Param(_) => {
                let Some(&eq) = self.lang.get(&Lang::Eq) else {
                    return false;
                };
                scope
                    .iter()
                    .any(|b| b.trait_def == eq && infer.resolve(&b.ty) == ty)
            }
            Ty::Adt(d, _) => {
                if self.adts.get(d).is_some_and(|a| {
                    matches!(
                        a.lang,
                        Some(
                            Lang::Secret
                                | Lang::Cap
                                | Lang::Vec
                                | Lang::Owned
                                | Lang::Text
                                | Lang::Arena
                                | Lang::Mutex
                                | Lang::Atomic
                                | Lang::Cell
                        )
                    )
                }) {
                    return false;
                }
                let Some(&eq) = self.lang.get(&Lang::Eq) else {
                    return false;
                };
                self.find_impl(infer, eq, &ty, scope, depth).is_some()
            }
            _ => false,
        }
    }

    /// `==`/`≠` dùng được tại chỗ này: [`Self::eq_able`] VÀ kiểu không chứa tham số kiểu (M5 khai triển theo kiểu CỤ THỂ, MIR không đơn hình hoá).
    #[must_use]
    pub fn eq_usable(&self, ty: &Ty) -> bool {
        fn has_param(t: &Ty) -> bool {
            match t {
                Ty::Param(_) => true,
                Ty::Tuple(v) | Ty::Adt(_, v) => v.iter().any(has_param),
                Ty::Ref(_, i) | Ty::RawPtr(_, i) | Ty::Array(i, _) | Ty::Slice(i) => has_param(i),
                Ty::Fn(ps, r, _) => ps.iter().any(has_param) || has_param(r),
                _ => false,
            }
        }
        let mut inf = InferCtx::new();
        !has_param(ty) && self.eq_able(&mut inf, ty, &[], 0)
    }

    /// Giá trị kiểu này có cần `Drop` tường minh không (ADR-020 §9, Q26): ADT có `⊐ Drop for` (chỉ lib/core), `Arena` (luôn),
    /// tuple/mảng/ADT chứa thành phần cần drop; tham số kiểu: coi là cần (MIR đa hình). `Copy`, tham chiếu, nguyên thuỷ: không.
    /// ADT không có trong db (db không nhất quán) ⇒ coi là CẦN drop (bảo thủ, không bao giờ "không cần"); dùng [`TypeDb::needs_drop_checked`] khi cần BÁO lỗi nội bộ.
    #[must_use]
    pub fn needs_drop(&self, ty: &Ty) -> bool {
        self.needs_drop_inner(ty, 0, &mut None, &mut BTreeMap::new(), &mut 0)
    }

    /// Như [`TypeDb::needs_drop`] nhưng `Err` (lý do) nếu gặp ADT không có trong db — người gọi báo ICE E9901 (FAIL_OPEN_AUDIT).
    pub fn needs_drop_checked(&self, ty: &Ty) -> Result<bool, String> {
        let mut fault = None;
        let r = self.needs_drop_inner(ty, 0, &mut fault, &mut BTreeMap::new(), &mut 0);
        match fault {
            Some(f) => Err(f),
            None => Ok(r),
        }
    }

    /// V4-39: `memo` nhớ kết quả theo kiểu (kiểu "cây" `L(n) = {a: L(n-1), b: L(n-1)}` có 2^n lá nhưng n kiểu phân biệt); `cuts` đếm số lần chạm trần độ sâu —
    /// chỉ nhớ kiểu mà việc tính KHÔNG chạm trần (kết quả bị trần cắt phụ thuộc độ sâu nơi gặp, không được tái dùng ở nơi nông hơn).
    fn needs_drop_inner(
        &self,
        ty: &Ty,
        depth: u32,
        fault: &mut Option<String>,
        memo: &mut BTreeMap<Ty, bool>,
        cuts: &mut u32,
    ) -> bool {
        if depth > 32 {
            *cuts += 1;
            return true; // kiểu đệ quy sâu bất thường: an toàn là coi như cần drop
        }
        let memoable = matches!(ty, Ty::Tuple(_) | Ty::Array(..) | Ty::Adt(..));
        if memoable && let Some(r) = memo.get(ty) {
            return *r;
        }
        let (cuts0, fault0) = (*cuts, fault.is_some());
        let r = self.needs_drop_walk(ty, depth, fault, memo, cuts);
        // một lỗi db (`fault`) mới xuất hiện trong lần tính này cũng không được nhớ: lần gặp sau phải báo lại đúng chỗ
        if memoable && *cuts == cuts0 && fault.is_some() == fault0 {
            memo.insert(ty.clone(), r);
        }
        r
    }

    fn needs_drop_walk(
        &self,
        ty: &Ty,
        depth: u32,
        fault: &mut Option<String>,
        memo: &mut BTreeMap<Ty, bool>,
        cuts: &mut u32,
    ) -> bool {
        match ty {
            Ty::Int(_)
            | Ty::Float(_)
            | Ty::Bool
            | Ty::Char
            | Ty::Str
            | Ty::Never
            | Ty::Err
            | Ty::Fn(..)
            | Ty::RawPtr(..)
            | Ty::Ref(..)
            | Ty::Infer(_) => false,
            Ty::Param(_) => true,
            Ty::Tuple(v) => v
                .iter()
                .any(|t| self.needs_drop_inner(t, depth + 1, fault, memo, cuts)),
            Ty::Array(t, n) => *n > 0 && self.needs_drop_inner(t, depth + 1, fault, memo, cuts),
            Ty::Slice(t) => self.needs_drop_inner(t, depth + 1, fault, memo, cuts),
            Ty::Adt(d, args) => {
                let Some(adt) = self.adts.get(d) else {
                    fault.get_or_insert_with(|| {
                        format!("ADT {d:?} không có trong cơ sở kiểu (needs_drop)")
                    });
                    return true;
                };
                if adt.lang == Some(Lang::Arena) {
                    return true;
                }
                if self.has_drop_impl(ty) {
                    return true;
                }
                match &adt.kind {
                    AdtKind::Struct(fs) => fs.iter().any(|f| {
                        self.needs_drop_inner(
                            &subst_with(&f.ty, &adt.generics, args),
                            depth + 1,
                            fault,
                            memo,
                            cuts,
                        )
                    }),
                    AdtKind::Enum(vs) => vs.iter().any(|v| {
                        v.fields.iter().any(|f| {
                            self.needs_drop_inner(
                                &subst_with(f, &adt.generics, args),
                                depth + 1,
                                fault,
                                memo,
                                cuts,
                            )
                        })
                    }),
                }
            }
        }
    }

    /// Drop glue của kiểu `ty` (ADR-C18). Kiểu phải CỤ THỂ (không tham số/biến suy diễn) — người gọi thế tham số của instance trước.
    /// `Err` (lý do): kiểu còn tham số, ADT không có trong db, kiểu quá sâu, hoặc kiểu lang ĐỤC (Vec/Text/Arena/Mutex/Atomic/Cell/Secret/Cap)
    /// chứa giá trị có Drop người dùng — biểu diễn của chúng không phải trường thường nên glue không đi vào được (fail-closed).
    pub fn drop_glue(&self, ty: &Ty) -> Result<Glue, String> {
        if !self.glue_possible() {
            // glue chỉ làm việc khi có `drop` người dùng hoặc `Owned`: không có cả hai ⇒ mọi glue rỗng (chương trình cũ không đổi gì)
            return Ok(Glue::Nothing);
        }
        GLUE_BUILDS.with(|c| c.set(c.get() + 1));
        self.glue_inner(ty, 0, false, &mut GlueWalk::default())
    }

    /// Glue của kiểu có thể CÒN tham số: tham số kiểu coi là "có thể có glue" (`true`). Dùng ở MIR đa hình (M6: drop là một lần dùng).
    #[must_use]
    pub fn may_have_glue(&self, ty: &Ty) -> bool {
        if !self.glue_possible() {
            return false;
        }
        if ty.has_param() || ty.has_infer() {
            return self.needs_drop(ty);
        }
        !matches!(self.drop_glue(ty), Ok(Glue::Nothing))
    }

    fn glue_fields(
        &self,
        tys: impl Iterator<Item = Ty>,
        depth: u32,
        secret: bool,
        walk: &mut GlueWalk,
    ) -> Result<GlueFields, String> {
        let mut out = Vec::new();
        for (i, t) in tys.enumerate() {
            let g = self.glue_inner(&t, depth + 1, secret, walk)?;
            if !g.is_nothing() {
                out.push((u32::try_from(i).unwrap_or(u32::MAX), t, g));
            }
        }
        Ok(out)
    }

    /// `secret`: đang ở trong một `Secret` ⇒ khối heap (`Free`) và bộ đệm (`Buffer`) phải được ghi 0 (B6 §30).
    fn glue_inner(
        &self,
        ty: &Ty,
        depth: u32,
        secret: bool,
        walk: &mut GlueWalk,
    ) -> Result<Glue, String> {
        if !matches!(ty, Ty::Tuple(_) | Ty::Array(..) | Ty::Adt(..)) {
            return self.glue_walk(ty, depth, secret, walk);
        }
        if walk.nothing.contains(&(ty.clone(), secret)) {
            return Ok(Glue::Nothing);
        }
        // glue là CÂY (không chia sẻ nút): `P<P<…>>` với `P<T> { a: T, b: T }` có 2^n nút
        walk.nodes += 1;
        if walk.nodes > MAX_GLUE_NODES {
            return Err("kiểu có quá nhiều chỗ phải drop".to_string());
        }
        let g = self.glue_walk(ty, depth, secret, walk)?;
        if g.is_nothing() {
            walk.nothing.insert((ty.clone(), secret));
        }
        Ok(g)
    }

    fn glue_walk(
        &self,
        ty: &Ty,
        depth: u32,
        secret: bool,
        walk: &mut GlueWalk,
    ) -> Result<Glue, String> {
        if depth > 1024 {
            // độ sâu bất thường ⇒ lỗi (không bao giờ coi là "không có glue")
            return Err("kiểu lồng quá sâu cho drop glue".to_string());
        }
        match ty {
            Ty::Int(_)
            | Ty::Float(_)
            | Ty::Bool
            | Ty::Char
            | Ty::Str
            | Ty::Never
            | Ty::Err
            | Ty::Fn(..)
            | Ty::RawPtr(..)
            | Ty::Ref(..)
            | Ty::Slice(_) => Ok(Glue::Nothing),
            Ty::Param(_) | Ty::Infer(_) => Err(format!("drop glue của kiểu chưa cụ thể `{ty:?}`")),
            Ty::Tuple(v) => {
                let fs = self.glue_fields(v.iter().cloned(), depth, secret, walk)?;
                Ok(if fs.is_empty() {
                    Glue::Nothing
                } else {
                    Glue::Fields(fs)
                })
            }
            Ty::Array(t, n) => {
                let g = self.glue_inner(t, depth + 1, secret, walk)?;
                Ok(if g.is_nothing() || *n == 0 {
                    Glue::Nothing
                } else {
                    Glue::Array(*n, (**t).clone(), Box::new(g))
                })
            }
            Ty::Adt(d, args) => {
                let Some(adt) = self.adts.get(d) else {
                    return Err(format!("ADT {d:?} không có trong cơ sở kiểu (drop_glue)"));
                };
                if adt.lang == Some(Lang::Owned) {
                    // M4 cấm đệ quy qua `Owned` (E0301) ⇒ đệ quy ở đây dừng
                    let Some(t) = args.first() else {
                        return Err("`Owned` thiếu đối số kiểu".to_string());
                    };
                    let inner = self.glue_inner(t, depth + 1, secret, walk)?;
                    return Ok(Glue::Free(t.clone(), Box::new(inner), secret));
                }
                if adt.lang == Some(Lang::Secret) {
                    let Some(t) = args.first() else {
                        return Err("`Secret` thiếu đối số kiểu".to_string());
                    };
                    if let Some(why) = self.secret_unproven(t) {
                        return Err(format!("`Secret` chứa {why}: chưa chứng minh xoá hết được"));
                    }
                    let inner = self.glue_inner(t, depth + 1, true, walk)?;
                    return Ok(Glue::Wipe(Box::new(inner)));
                }
                if secret && adt.lang == Some(Lang::Vec) {
                    let Some(t) = args.first() else {
                        return Err("`Vec` thiếu đối số kiểu".to_string());
                    };
                    if !self.glue_inner(t, depth + 1, true, walk)?.is_nothing() {
                        return Err("`Vec` trong `Secret` có phần tử giữ bộ nhớ riêng".to_string());
                    }
                    return Ok(Glue::Buffer(t.clone()));
                }
                // `Text` trong `Secret` đi theo trường `bytes: Vec<u8>` như struct thường
                if let Some(l) = adt.lang
                    && !(secret && l == Lang::Text)
                    && matches!(
                        l,
                        Lang::Vec
                            | Lang::Text
                            | Lang::Arena
                            | Lang::Mutex
                            | Lang::Atomic
                            | Lang::Cell
                            | Lang::Cap
                    )
                {
                    for a in args {
                        if !self.glue_inner(a, depth + 1, secret, walk)?.is_nothing() {
                            return Err(format!(
                                "kiểu lang đục `{l:?}` chứa giá trị có Drop người dùng: chưa hỗ trợ (ADR-C18)"
                            ));
                        }
                    }
                    return Ok(Glue::Nothing);
                }
                let inner = match &adt.kind {
                    AdtKind::Struct(fs) => {
                        let fs = self.glue_fields(
                            fs.iter().map(|f| subst_with(&f.ty, &adt.generics, args)),
                            depth,
                            secret,
                            walk,
                        )?;
                        if fs.is_empty() {
                            Glue::Nothing
                        } else {
                            Glue::Fields(fs)
                        }
                    }
                    AdtKind::Enum(vs) => {
                        let mut out = Vec::new();
                        for (vi, v) in vs.iter().enumerate() {
                            let fs = self.glue_fields(
                                v.fields.iter().map(|f| subst_with(f, &adt.generics, args)),
                                depth,
                                secret,
                                walk,
                            )?;
                            if !fs.is_empty() {
                                out.push((u32::try_from(vi).unwrap_or(u32::MAX), fs));
                            }
                        }
                        if out.is_empty() {
                            Glue::Nothing
                        } else {
                            Glue::Variants(out)
                        }
                    }
                };
                Ok(match self.user_drops.get(d) {
                    Some(n) => Glue::Call(*n, Box::new(inner)),
                    None => inner,
                })
            }
        }
    }

    /// B6 (§30): `Secret<ty>` có xoá được HẾT dữ liệu không? `None` = đã chứng minh; `Some(lý do)` = phải từ chối (E0318). DANH SÁCH TRẮNG: mọi byte nằm
    /// ngay trong giá trị, trong khối heap của `Owned` (glue ghi 0 trước khi trả), hoặc trong bộ đệm của `Vec`/`Text` (glue `Buffer`). Kiểu không có tên ở đây ⇒ chưa chứng minh.
    #[must_use]
    pub fn secret_unproven(&self, ty: &Ty) -> Option<String> {
        self.secret_unproven_at(ty, 0, &mut HashSet::new())
    }

    /// `proven`: các `(kiểu, độ sâu)` đã chứng minh xong (như `clean` của `holds_glue_inner`).
    fn secret_unproven_at(
        &self,
        ty: &Ty,
        depth: u32,
        proven: &mut HashSet<(Ty, u32)>,
    ) -> Option<String> {
        if matches!(ty, Ty::Adt(..)) && proven.contains(&(ty.clone(), depth)) {
            return None;
        }
        let why = self.secret_unproven_walk(ty, depth, proven);
        if why.is_none() && matches!(ty, Ty::Adt(..)) {
            proven.insert((ty.clone(), depth));
        }
        why
    }

    fn secret_unproven_walk(
        &self,
        ty: &Ty,
        depth: u32,
        proven: &mut HashSet<(Ty, u32)>,
    ) -> Option<String> {
        if depth > 64 {
            return Some("kiểu lồng quá sâu".to_string());
        }
        let mut all = |ts: &[Ty]| {
            ts.iter()
                .find_map(|t| self.secret_unproven_at(t, depth + 1, proven))
        };
        match ty {
            Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Never | Ty::Fn(..) => None,
            // kiểu lỗi: M4 đã báo lỗi khác cho chính biểu thức này
            Ty::Err => None,
            Ty::Tuple(v) => all(v),
            Ty::Array(t, _) => self.secret_unproven_at(t, depth + 1, proven),
            Ty::Ref(..) | Ty::RawPtr(..) | Ty::Str | Ty::Slice(_) => {
                Some("tham chiếu (dữ liệu thuộc nơi khác, không bị xoá cùng Secret)".to_string())
            }
            Ty::Param(_) | Ty::Infer(_) => Some("kiểu chưa cụ thể".to_string()),
            Ty::Adt(d, args) => {
                let Some(adt) = self.adts.get(d) else {
                    return Some("kiểu không có trong cơ sở kiểu".to_string());
                };
                // `drop` tự viết chạy TRƯỚC khi xoá, thấy dữ liệu không còn vỏ `Secret`: gán đè một trường `Owned` là trả khối cũ mà chưa ghi 0
                if adt.lang.is_none() && self.user_drops.contains_key(d) {
                    return Some("kiểu có `Drop` tự viết (chạy trước khi xoá)".to_string());
                }
                let fields: Vec<Ty> = match (&adt.lang, &adt.kind) {
                    (Some(Lang::Arena), _) => {
                        return Some("`Arena` (nội dung nằm trong Arena)".to_string());
                    }
                    // glue `Buffer` ghi 0 cả bộ đệm, không đi vào từng phần tử; kiểu đục không có glue ⇒ phần tử/nội dung phải nằm trọn trong giá trị
                    (Some(l @ (Lang::Vec | Lang::Cell | Lang::Mutex | Lang::Atomic)), _) => {
                        if let Some(why) = all(args) {
                            return Some(why);
                        }
                        let flat = args.iter().all(|t| {
                            matches!(
                                self.glue_inner(t, depth + 1, true, &mut GlueWalk::default()),
                                Ok(Glue::Nothing)
                            )
                        });
                        return (!flat).then(|| {
                            format!("`{l:?}` của kiểu giữ bộ nhớ riêng (`Vec`/`Text`/`Owned`)")
                        });
                    }
                    // `Owned<T>`: khối heap giữ đúng một `T`; glue `Free` ghi 0 khối trước khi trả
                    (Some(Lang::Owned), _) => args.clone(),
                    // tay cầm tài nguyên của lib/core (`File`, …): nội dung ở ngoài giá trị
                    (None, AdtKind::Struct(_)) if self.in_prelude(adt.module) => {
                        return Some("tay cầm tài nguyên của lib/core".to_string());
                    }
                    (_, AdtKind::Struct(fs)) => fs
                        .iter()
                        .map(|f| subst_with(&f.ty, &adt.generics, args))
                        .collect(),
                    (_, AdtKind::Enum(vs)) => vs
                        .iter()
                        .flat_map(|v| v.fields.iter().map(|f| subst_with(f, &adt.generics, args)))
                        .collect(),
                };
                all(&fields)
            }
        }
    }

    /// Kiểu khai trong lib/core (cùng module với `Secret`)?
    fn in_prelude(&self, module: DefId) -> bool {
        self.lang
            .get(&Lang::Secret)
            .and_then(|d| self.adts.get(d))
            // thiếu `Secret` trong cơ sở kiểu: coi là của prelude ⇒ người gọi từ chối (fail-closed)
            .is_none_or(|s| s.module == module)
    }

    /// Có nguồn drop glue nào trong chương trình không (`drop` người dùng hoặc `Owned`). Không ⇒ mọi glue rỗng.
    #[must_use]
    pub fn glue_possible(&self) -> bool {
        !self.user_drops.is_empty() || self.owned_used || self.secret_used
    }

    /// Kiểu có THỂ chứa `Secret` (ADR-P2-03: chỗ như vậy bị xoá sau khi move ra). Tham số kiểu ⇒ có thể (nếu chương trình dùng Secret).
    #[must_use]
    pub fn may_contain_secret(&self, ty: &Ty) -> bool {
        if !self.secret_used {
            return false;
        }
        self.contains_lang(ty, Lang::Secret, true, 0, &mut HashSet::new())
    }

    /// `ty` (đã CỤ THỂ) có chứa `Secret` không — để backend quyết định xoá theo kiểu đã thế.
    #[must_use]
    pub fn contains_secret(&self, ty: &Ty) -> bool {
        self.contains_lang(ty, Lang::Secret, false, 0, &mut HashSet::new())
    }

    /// `clean`: các `(ADT, độ sâu)` đã xét xong và không chứa `l`. Không nhớ thì `P<P<…>>` với hai trường `T` tốn 2^n.
    fn contains_lang(
        &self,
        ty: &Ty,
        l: Lang,
        params: bool,
        depth: u32,
        clean: &mut HashSet<(Ty, u32)>,
    ) -> bool {
        if depth > 64 {
            return true;
        }
        match ty {
            Ty::Param(_) | Ty::Infer(_) => params,
            Ty::Tuple(v) => v
                .iter()
                .any(|t| self.contains_lang(t, l, params, depth + 1, clean)),
            Ty::Array(t, n) => *n > 0 && self.contains_lang(t, l, params, depth + 1, clean),
            Ty::Adt(d, args) => {
                if clean.contains(&(ty.clone(), depth)) {
                    return false;
                }
                let Some(adt) = self.adts.get(d) else {
                    return true;
                };
                if adt.lang == Some(l) {
                    return true;
                }
                if adt.lang == Some(Lang::Owned) {
                    // nội dung nằm ở khối heap, không ở chỗ này: xoá chỗ không xoá được khối (Owned<Secret> tự xoá khi drop qua glue)
                    return false;
                }
                let fields: Vec<Ty> = match &adt.kind {
                    AdtKind::Struct(fs) => fs
                        .iter()
                        .map(|f| subst_with(&f.ty, &adt.generics, args))
                        .collect(),
                    AdtKind::Enum(vs) => vs
                        .iter()
                        .flat_map(|v| v.fields.iter().map(|f| subst_with(f, &adt.generics, args)))
                        .collect(),
                };
                let found = fields
                    .iter()
                    .any(|t| self.contains_lang(t, l, params, depth + 1, clean));
                if !found {
                    clean.insert((ty.clone(), depth));
                }
                found
            }
            _ => false,
        }
    }

    /// Kiểu (đã cụ thể hoặc còn tham số) có CHỨA theo cấu trúc một nguồn drop glue không: ADT có `drop` người dùng đã đăng ký, hoặc `Owned`.
    /// Không phụ thuộc `owned_used` (dùng được trong lúc M4 kiểm thân). Tham số kiểu ⇒ `false` (chưa biết; xem KNOWN_LIMITATIONS).
    #[must_use]
    pub fn holds_glue_source(&self, ty: &Ty) -> bool {
        self.holds_glue_inner(ty, 0, &mut HashSet::new())
    }

    /// `clean`: các `(ADT, độ sâu)` đã xét xong và không chứa nguồn nào. Đối số kiểu được duyệt cả trực tiếp lẫn qua
    /// trường, nên không nhớ thì `Option<Option<…>>` tốn 2^n. Khoá có độ sâu vì ngưỡng 64 phụ thuộc nó.
    fn holds_glue_inner(&self, ty: &Ty, depth: u32, clean: &mut HashSet<(Ty, u32)>) -> bool {
        if depth > 64 {
            return true;
        }
        match ty {
            Ty::Tuple(v) => v.iter().any(|t| self.holds_glue_inner(t, depth + 1, clean)),
            Ty::Array(t, n) => *n > 0 && self.holds_glue_inner(t, depth + 1, clean),
            Ty::Adt(d, args) => {
                if clean.contains(&(ty.clone(), depth)) {
                    return false;
                }
                let Some(adt) = self.adts.get(d) else {
                    return true;
                };
                if matches!(adt.lang, Some(Lang::Owned | Lang::Secret))
                    || self.user_drops.contains_key(d)
                {
                    return true;
                }
                if args
                    .iter()
                    .any(|a| self.holds_glue_inner(a, depth + 1, clean))
                {
                    return true;
                }
                let fields: Vec<Ty> = match &adt.kind {
                    AdtKind::Struct(fs) => fs
                        .iter()
                        .map(|f| subst_with(&f.ty, &adt.generics, args))
                        .collect(),
                    AdtKind::Enum(vs) => vs
                        .iter()
                        .flat_map(|v| v.fields.iter().map(|f| subst_with(f, &adt.generics, args)))
                        .collect(),
                };
                let found = fields
                    .iter()
                    .any(|t| self.holds_glue_inner(t, depth + 1, clean));
                if !found {
                    clean.insert((ty.clone(), depth));
                }
                found
            }
            _ => false,
        }
    }

    /// Có `⊐ Drop for` khớp kiểu này không (impl của lang item `drop`).
    #[must_use]
    pub fn has_drop_impl(&self, ty: &Ty) -> bool {
        let Some(&drop) = self.lang.get(&Lang::Drop) else {
            return false;
        };
        let mut inf = InferCtx::new();
        self.find_impl(&mut inf, drop, ty, &[], 0).is_some()
    }

    /// `is_copy` với các ràng buộc `scope` của hàm đang xét (kiểu đã giải hết — dùng sau M4).
    #[must_use]
    pub fn is_copy_resolved(&self, ty: &Ty, scope: &[Bound]) -> bool {
        let mut inf = InferCtx::new();
        self.is_copy(&mut inf, ty, scope, 0)
    }

    /// Lập bảng tra theo NodeId; gọi một lần sau khi đã thu hết hàm và impl (FB-QUAD-2: mỗi lần tra duyệt cả bảng là bậc hai theo số hàm).
    pub(crate) fn index_nodes(&mut self) {
        let mut by_method: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, imp) in self.impls.iter().enumerate() {
            let defaults = (imp.trait_ref.as_ref())
                .and_then(|tr| self.traits.get(&tr.trait_def))
                .into_iter()
                .flat_map(|td| td.members.iter().filter(|m| td.defaults.contains(&m.node)));
            for m in imp.members.iter().chain(defaults) {
                let v = by_method.entry(m.name.clone()).or_default();
                if v.last() != Some(&i) {
                    v.push(i);
                }
            }
        }
        self.by_method = by_method;
        self.indexed_impls = self.impls.len();
        self.node_index = self
            .fns
            .iter()
            .map(|(d, (s, _))| (s.node, NodeSlot::Fn(*d)))
            .chain(self.traits.iter().flat_map(|(d, t)| {
                (t.members.iter().enumerate()).map(move |(j, m)| (m.node, NodeSlot::Trait(*d, j)))
            }))
            .chain(self.impls.iter().enumerate().flat_map(|(i, imp)| {
                imp.members
                    .iter()
                    .enumerate()
                    .map(move |(j, m)| (m.node, NodeSlot::Impl(i, j)))
            }))
            .collect();
    }

    /// Các impl có thể có phương thức `name` (tra mỗi lời gọi trên cả bảng là bậc hai theo số impl).
    pub(crate) fn impls_with_method<'a>(&'a self, name: &str) -> Vec<&'a ImplDef> {
        if self.indexed_impls != self.impls.len() {
            return self.impls.iter().collect();
        }
        let found = self.by_method.get(name).into_iter().flatten();
        found.filter_map(|&i| self.impls.get(i)).collect()
    }

    /// Impl chứa thành viên `node`, kèm chữ ký thành viên đó.
    #[must_use]
    pub fn impl_member(&self, node: NodeId) -> Option<(&ImplDef, &FnSigInfo)> {
        let slot = self.node_index.get(&node);
        if let Some(NodeSlot::Impl(i, j)) = slot
            && let Some(imp) = self.impls.get(*i)
            && let Some(m) = imp.members.get(*j)
            && m.node == node
        {
            return Some((imp, m));
        }
        // hàm tự do đã lập bảng: chắc chắn không phải thành viên impl
        if let Some(NodeSlot::Fn(d)) = slot
            && let Some((s, _)) = self.fns.get(d)
            && s.node == node
        {
            return None;
        }
        // thành viên trait đã lập bảng: cũng không phải thành viên impl
        if let Some(NodeSlot::Trait(d, j)) = slot
            && let Some(m) = self.traits.get(d).and_then(|t| t.members.get(*j))
            && m.node == node
        {
            return None;
        }
        NODE_SCANS.with(|c| c.set(c.get() + 1));
        self.impls
            .iter()
            .find_map(|imp| Some((imp, imp.members.iter().find(|m| m.node == node)?)))
    }

    /// Chữ ký của hàm/thành viên theo NodeId (hàm tự do, thành viên impl, thành viên trait).
    #[must_use]
    pub fn sig_by_node(&self, node: NodeId) -> Option<&FnSigInfo> {
        if let Some(NodeSlot::Fn(d)) = self.node_index.get(&node)
            && let Some((s, _)) = self.fns.get(d)
            && s.node == node
        {
            return Some(s);
        }
        if let Some(NodeSlot::Trait(d, j)) = self.node_index.get(&node)
            && let Some(m) = self.traits.get(d).and_then(|t| t.members.get(*j))
            && m.node == node
        {
            return Some(m);
        }
        if let Some((_, m)) = self.impl_member(node) {
            return Some(m);
        }
        if let Some((s, _)) = self.fns.values().find(|(s, _)| s.node == node) {
            return Some(s);
        }
        for t in self.traits.values() {
            if let Some(m) = t.members.iter().find(|m| m.node == node) {
                return Some(m);
            }
        }
        None
    }
}

thread_local! {
    static GLUE_BUILDS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static NODE_SCANS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static SELECT_FAULT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SELECT_FIRST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Cho test chống lùi (FB-QUAD-2): số lần `drop_glue` dựng cây trên luồng hiện tại.
#[must_use]
pub fn glue_builds_for_test() -> u64 {
    GLUE_BUILDS.with(std::cell::Cell::get)
}

/// Cho test chống lùi (FB-QUAD-2): số lần tra theo NodeId phải duyệt cả bảng trên luồng hiện tại.
#[must_use]
pub fn node_scans_for_test() -> u64 {
    NODE_SCANS.with(std::cell::Cell::get)
}

/// Chốt kiểm thử độ nhạy (ADR-034): `select_impl` luôn chọn impl ĐẦU của trait trên luồng hiện tại. KHÔNG dùng ngoài test.
pub fn set_select_impl_first_for_test(on: bool) {
    SELECT_FIRST.with(|c| c.set(on));
}

fn select_impl_first() -> bool {
    SELECT_FIRST.with(std::cell::Cell::get)
}

/// Chốt kiểm thử (ADR-032 phụ lục A, 5b): làm `select_impl` luôn trả `None` trên luồng hiện tại để chứng minh đường ICE E9901 của
/// codegen/thông dịch. KHÔNG dùng ngoài test.
pub fn set_select_impl_fault_for_test(on: bool) {
    SELECT_FAULT.with(|c| c.set(on));
}

fn select_impl_fault() -> bool {
    SELECT_FAULT.with(std::cell::Cell::get)
}

#[cfg(test)]
mod drop_tests {
    use crate::collect::Lang;
    use crate::testkit::with_env;
    use crate::ty::Ty;
    use gt_resolve::DefId;

    /// FAIL_OPEN_AUDIT: ADT không có trong db KHÔNG được coi là "không cần drop" (nuôi E0318 và các quyết định drop của MIR): phải bảo thủ.
    #[test]
    fn unknown_adt_is_never_assumed_not_to_need_drop() {
        with_env("ƒ f() → u32 ! ∅ { 1 }", |env| {
            let unknown = Ty::Adt(DefId::from_index(1_000_000), Vec::new());
            assert!(
                env.db.needs_drop(&unknown),
                "ADT lạ bị coi là không cần drop"
            );
            // lồng trong tuple/mảng cũng vậy
            assert!(
                env.db
                    .needs_drop(&Ty::Tuple(vec![Ty::Bool, unknown.clone()]))
            );
            // API có kiểm: báo lỗi nội bộ (người gọi ICE E9901), kể cả khi ADT lạ nằm lồng bên trong
            assert!(env.db.needs_drop_checked(&unknown).is_err());
            assert!(
                env.db
                    .needs_drop_checked(&Ty::Tuple(vec![Ty::Bool, unknown.clone()]))
                    .is_err()
            );
            assert_eq!(env.db.needs_drop_checked(&Ty::Bool), Ok(false));
            // R3 (FAIL_OPEN_AUDIT db.rs `imut`): ADT không có trong db KHÔNG được coi là "không có mutability bên trong" (M7 sẽ coi vị từ là thuần)
            assert!(
                env.db.may_have_interior_mut(&unknown, &[]),
                "ADT lạ bị coi là không có mutability bên trong"
            );
            let arena = *env.db.lang.get(&Lang::Arena).expect("Arena");
            assert!(
                env.db.needs_drop(&Ty::Adt(arena, Vec::new())),
                "đối chứng: Arena cần drop"
            );
        });
    }
}

#[cfg(test)]
mod imut_tests {
    use crate::testkit::with_env;
    use crate::ty::Ty;
    use gt_resolve::DefId;

    /// FB-C24 (đọc mã đối kháng nhóm M7/M8): ADT không có trong db KHÔNG được coi là "không có mutability bên trong" (vị từ trên nó sẽ bị coi là sự kiện ổn định).
    #[test]
    fn unknown_adt_is_assumed_to_have_interior_mutability_fb_c24() {
        with_env("ƒ f() → u32 ! ∅ { 1 }", |env| {
            let unknown = Ty::Adt(DefId::from_index(1_000_000), Vec::new());
            assert!(env.db.may_have_interior_mut(&unknown, &[]));
            assert!(
                env.db
                    .may_have_interior_mut(&Ty::Tuple(vec![Ty::Bool, unknown.clone()]), &[])
            );
            assert!(!env.db.may_have_interior_mut(&Ty::Bool, &[]));
        });
    }
}
