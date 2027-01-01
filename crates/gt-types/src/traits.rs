//! Impl, ràng buộc trait, `is_copy`, phân giải phương thức (ADR-018 §2).
use crate::collect::{AdtKind, Env, FnSigInfo, GParam, ImplDef, Lang, TraitDef};
use crate::infer::InferCtx;
use crate::ty::{IntTy, ParamId, SELF_INDEX, Ty};
use gt_ast::SelfKind;
use gt_resolve::DefId;

/// Ràng buộc `T: Trait` đang có hiệu lực trong thân hàm đang kiểm.
#[derive(Clone, Debug)]
pub struct Bound {
    pub ty: Ty,
    pub trait_def: DefId,
}

/// Cách một lời gọi phương thức/hàm kết hợp được phân giải.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MethodRes {
    /// Hàm của một `⊐` (impl_idx = chỉ số trong bảng impl; member = chỉ số thành viên); `args` = tham số kiểu của impl.
    Impl {
        impl_node: gt_ast::NodeId,
        member: usize,
        args: Vec<Ty>,
    },
    /// Gọi qua ràng buộc/trait: chọn impl cụ thể được hoãn tới lúc thu thập instance.
    TraitMethod {
        trait_def: DefId,
        member: usize,
        self_ty: Ty,
    },
}

/// Một ứng viên phương thức đã dò xong.
#[derive(Clone, Debug)]
pub struct Pick {
    pub res: MethodRes,
    pub self_kind: Option<SelfKind>,
    /// Số lần deref người nhận trước khi khớp (autoderef).
    pub derefs: usize,
    /// Người nhận là mảng `[T; N]` nhưng phương thức là của lát `[T]`: mượn mảng rồi ép unsize (ADR-C19).
    pub unsize: bool,
    /// Kiểu `Self` tại bước deref đó (đã hợp nhất với đầu đề impl).
    pub recv_self: Ty,
    pub params: Vec<Ty>,
    pub ret: Ty,
    /// Hiệu ứng khai báo của hàm (đã sắp) — phải đi theo `Ty::Fn` khi `Kiểu::hàm` được dùng làm GIÁ TRỊ (FB-C5), nếu không hiệu ứng bị mất.
    pub effects: Vec<String>,
    pub generics: Vec<Ty>,
    pub bounds: Vec<(Ty, DefId)>,
}

impl Pick {
    pub(crate) fn assoc_params(&self) -> Vec<Ty> {
        let mut ps: Vec<Ty> = Vec::new();
        match self.self_kind {
            Some(SelfKind::Value) => ps.push(self.recv_self.clone()),
            Some(SelfKind::Ref) => ps.push(Ty::Ref(false, Box::new(self.recv_self.clone()))),
            Some(SelfKind::RefMut) => ps.push(Ty::Ref(true, Box::new(self.recv_self.clone()))),
            None => {}
        }
        ps.extend(self.params.iter().cloned());
        ps
    }
}

pub(crate) fn subst_with(ty: &Ty, gens: &[GParam], args: &[Ty]) -> Ty {
    ty.subst(&|p| {
        gens.iter()
            .position(|g| g.id == p)
            .and_then(|i| args.get(i).cloned())
    })
}

pub(crate) fn fresh_args(infer: &mut InferCtx, gens: &[GParam]) -> Vec<Ty> {
    gens.iter().map(|_| infer.fresh_var()).collect()
}

/// (loại kiểu nhận, tên phương thức, cách viết trong Grit)
const WRITTEN_OUT: &[(&str, &str, &str)] = &[
    (
        "seq",
        "first",
        "phần tử đầu: kiểm `xs.len() > 0usize` rồi đọc `xs[0usize]`",
    ),
    (
        "seq",
        "last",
        "phần tử cuối: kiểm `xs.len() > 0usize` rồi đọc `xs[xs.len() - 1usize]`",
    ),
    ("seq", "get", "kiểm `i < xs.len()` rồi đọc `xs[i]`"),
    ("seq", "is_empty", "viết `xs.len() == 0usize`"),
    ("seq", "swap", "viết `t ≔ xs[i]; xs[i] ← xs[j]; xs[j] ← t;`"),
    (
        "seq",
        "reverse sum max min windows binary_search position map filter fold any all enumerate",
        "chưa có; viết vòng `⟳ i in 0usize..xs.len() { … xs[i] … }`",
    ),
    (
        "str",
        "split split_whitespace split_once lines chars strip_prefix strip_suffix",
        "`str` chưa tách hay cắt theo mẫu được; làm trên byte: duyệt `b ≔ s.as_bytes();` theo chỉ số",
    ),
    (
        "int",
        "checked_add checked_sub checked_mul",
        "viết `a +? b` (`-?`, `*?`): kết quả là `Option`",
    ),
    (
        "int",
        "wrapping_add wrapping_sub wrapping_mul",
        "viết `a +% b` (`-%`, `*%`)",
    ),
    (
        "int",
        "saturating_add saturating_sub saturating_mul",
        "viết `a +^ b` (`-^`, `*^`)",
    ),
    ("int", "max min", "viết `⎇ a > b { a } ⇝ { b }`"),
    ("int", "pow", "nhân trong vòng `⟳ k in 0..n { r ← r * a; }`"),
    ("int", "abs", "viết `⎇ x < 0 { -x } ⇝ { x }`"),
    (
        "opt",
        "expect filter",
        "xét bằng cách viết `⌥ o { Some(v) ↦ …, None ↦ … }`",
    ),
];

impl Env<'_> {
    /// `Self` của trait `t` được thay bằng `self_ty`.
    pub(crate) fn subst_self(ty: &Ty, trait_node: gt_ast::NodeId, self_ty: &Ty) -> Ty {
        ty.subst(&|p| (p.owner == trait_node && p.index == SELF_INDEX).then(|| self_ty.clone()))
    }

    /// Chuỗi autoderef của người nhận: `[T, *T, **T, …]`.
    fn deref_chain(&self, infer: &InferCtx, recv: &Ty) -> Vec<Ty> {
        let mut out = vec![infer.resolve(recv)];
        loop {
            let last = out.last().cloned().unwrap_or(Ty::Err);
            match last {
                Ty::Ref(_, inner) => out.push(infer.resolve(&inner)),
                _ => break,
            }
            if out.len() > 8 {
                break;
            }
        }
        // ADR-C19: mảng nhận thêm phương thức của lát, SAU mọi phương thức của chính mảng.
        if let Some(Ty::Array(elem, _)) = out.last() {
            let slice = Ty::Slice(elem.clone());
            out.push(slice);
        }
        out
    }

    /// Dò phương thức `name` cho người nhận `recv` (autoderef; inherent trước, rồi trait, rồi ràng buộc của tham số kiểu).
    /// `Err(msg)` nếu không có hoặc mơ hồ.
    pub(crate) fn lookup_method(
        &self,
        infer: &mut InferCtx,
        recv: &Ty,
        name: &str,
        scope: &[Bound],
    ) -> Result<Pick, String> {
        let chain = self.deref_chain(infer, recv);
        self.lookup_chain(infer, &chain, name, scope, None)
            .map_err(|msg| self.with_near_name(msg, &chain, name, scope, false))
    }

    /// Vì sao phương thức "không có": một impl đúng đầu đề có `name` nhưng một ràng buộc của nó không thoả.
    /// Chỉ dùng để viết thông báo sau khi dò đã thất bại.
    pub(crate) fn unmet_impl_bound(
        &self,
        infer: &mut InferCtx,
        recv: &Ty,
        name: &str,
        scope: &[Bound],
    ) -> Option<(Ty, DefId)> {
        let named = self.db.impls_with_method(name);
        for u in &self.deref_chain(infer, recv) {
            for &imp in &named {
                if crate::db::heads_differ(&imp.self_ty, u) {
                    continue;
                }
                let mut unmet = None;
                infer.probe(|inf| {
                    let Some(args) = self.match_header(inf, imp, u) else {
                        return false;
                    };
                    for (ty, tr) in bounds_of(&imp.generics, &args) {
                        let ty = inf.resolve(&ty);
                        if !ty.has_infer() && !self.db.satisfies_bound(inf, &ty, tr, scope, 0) {
                            unmet = Some((ty, tr));
                            break;
                        }
                    }
                    false
                });
                if unmet.is_some() {
                    return unmet;
                }
            }
        }
        None
    }

    /// Dò hàm kết hợp `Kiểu::tên` (không autoderef).
    pub(crate) fn lookup_assoc(
        &self,
        infer: &mut InferCtx,
        base: &Ty,
        name: &str,
        scope: &[Bound],
        expect: Option<&Ty>,
    ) -> Result<Pick, String> {
        let chain = vec![infer.resolve(base)];
        self.lookup_chain(infer, &chain, name, scope, expect)
            .map_err(|msg| self.with_near_name(msg, &chain, name, scope, true))
    }

    /// Thêm "ý bạn là …?" cho lỗi "không có phương thức" chưa có lời khuyên riêng.
    fn with_near_name(
        &self,
        msg: String,
        chain: &[Ty],
        name: &str,
        scope: &[Bound],
        assoc: bool,
    ) -> String {
        if !msg.starts_with("không có phương thức")
            || !self.missing_method_hint(chain, name).is_empty()
        {
            return msg;
        }
        let near = gt_diag::did_you_mean(name, self.method_names(chain, scope, assoc));
        format!("{msg}{near}")
    }

    /// Phương thức quen của Rust: nằm ở gói `std`, hoặc có cách viết khác.
    fn missing_method_hint(&self, chain: &[Ty], name: &str) -> String {
        const VEC: &[&str] = &[
            "is_empty",
            "get",
            "first",
            "last",
            "pop",
            "clear",
            "extend_from_slice",
            "insert",
            "remove",
            "contains",
            "push_str",
            "push_u64",
            "push_i64",
            "push_f64",
        ];
        const OPTION: &[&str] = &["is_none", "unwrap_or", "map", "and_then", "or", "ok_or"];
        const STD: &str =
            "; phương thức này ở gói `std`: thêm `std` vào `[dependencies]` của `rig.toml`";
        // phương thức của `std` trên lát byte và `&str` (`equals`, `starts_with`, …)
        const BYTES: &[&str] = &[
            "starts_with",
            "ends_with",
            "equals",
            "contains_byte",
            "contains",
            "find_byte",
            "find",
            "trim_ascii",
            "parse_u64",
            "parse_i64",
            "parse_f64",
        ];
        let text = chain.iter().any(|t| {
            matches!(t, Ty::Str) || matches!(t, Ty::Slice(e) if matches!(**e, Ty::Int(IntTy::U8)))
        });
        let present = self.db.impls.iter().any(|i| {
            matches!(i.self_ty, Ty::Str | Ty::Slice(_)) && i.members.iter().any(|m| m.name == name)
        });
        if text && !present && BYTES.contains(&name) {
            return STD.to_string();
        }
        for t in chain {
            let Ty::Adt(d, _) = t else { continue };
            let fn_field = self.db.adts.get(d).is_some_and(|a| {
                matches!(&a.kind, AdtKind::Struct(fields)
                    if fields.iter().any(|f| f.name == name && matches!(f.ty, Ty::Fn(..))))
            });
            if fn_field {
                return format!(
                    "; `{name}` là trường kiểu hàm, không phải phương thức: gán ra biến rồi gọi, `g ≔ x.{name}; g(…)`"
                );
            }
            let lang = self.db.adts.get(d).and_then(|a| a.lang);
            let in_std = lang == Some(Lang::Vec) && VEC.contains(&name)
                || lang == Some(Lang::Option) && OPTION.contains(&name);
            // đã có `std` (hoặc impl khác) mà vẫn không hợp ⇒ lý do khác, ví dụ phần tử không `Copy`
            let present = self.db.impls.iter().any(|i| {
                matches!(&i.self_ty, Ty::Adt(x, _) if x == d)
                    && i.members.iter().any(|m| m.name == name)
            });
            if in_std && !present {
                return STD.to_string();
            }
        }
        let hint = if ["iter", "iter_mut", "into_iter"].contains(&name) {
            "; duyệt bằng `⟳ x in xs { … }`"
        } else if ["to_string", "to_owned"].contains(&name) {
            "; số in thẳng bằng `out.write_u64(n)`/`write_i64`, hoặc ghép vào `Vec<'a, u8>` bằng `push_u64`/`push_str` của gói `std`"
        } else {
            ""
        };
        if hint.is_empty() {
            return self.written_out(chain, name);
        }
        hint.to_string()
    }

    /// Phương thức Rust mà Grit (kể cả `std`) không có: nói cách viết thay.
    fn written_out(&self, chain: &[Ty], name: &str) -> String {
        for t in chain {
            let kind = match t {
                Ty::Slice(_) | Ty::Array(..) => "seq",
                Ty::Str => "str",
                Ty::Int(i) if i.signed() => "int",
                Ty::Int(_) => "uint",
                Ty::Adt(d, _) => match self.db.adts.get(d).and_then(|a| a.lang) {
                    Some(Lang::Vec) => "seq",
                    Some(Lang::Option) => "opt",
                    Some(_) | None => continue,
                },
                Ty::Float(_)
                | Ty::Bool
                | Ty::Char
                | Ty::Never
                | Ty::Tuple(_)
                | Ty::Ref(..)
                | Ty::RawPtr(..)
                | Ty::Fn(..)
                | Ty::Param(_)
                | Ty::Infer(_)
                | Ty::Err => continue,
            };
            if kind == "uint" && name == "abs" {
                return "; kiểu không dấu không cần `abs`: dùng thẳng giá trị".to_string();
            }
            for (on, names, how) in WRITTEN_OUT {
                // phương thức của số dùng chung cho số có dấu và không dấu, trừ `abs`
                let kind = if kind == "uint" { "int" } else { kind };
                if *on == kind && names.split(' ').any(|n| n == name) {
                    return format!("; {how}");
                }
            }
        }
        String::new()
    }

    /// Đầu đề của `imp` khớp `u` và ràng buộc của nó thoả (chạy trong `probe`).
    fn header_holds(&self, inf: &mut InferCtx, imp: &ImplDef, u: &Ty, scope: &[Bound]) -> bool {
        let Some(args) = self.match_header(inf, imp, u) else {
            return false;
        };
        for (ty, tr) in bounds_of(&imp.generics, &args) {
            let ty = inf.resolve(&ty);
            // Nghĩa vụ chưa rõ vẫn được kiểm lại trong finish.
            if !ty.has_infer() && !self.db.satisfies_bound(inf, &ty, tr, scope, 0) {
                return false;
            }
        }
        true
    }

    /// Ứng viên "gọi qua trait": chọn impl (hoặc thân mặc định) hoãn tới lúc thu thập instance.
    fn trait_pick(
        &self,
        infer: &mut InferCtx,
        trait_def: DefId,
        member: usize,
        td: &TraitDef,
        u: &Ty,
    ) -> Pick {
        let m = &td.members[member];
        let targs = fresh_args(infer, &m.generics);
        let sub = |t: &Ty| subst_with(&Self::subst_self(t, td.node, u), &m.generics, &targs);
        Pick {
            res: MethodRes::TraitMethod {
                trait_def,
                member,
                self_ty: u.clone(),
            },
            self_kind: m.self_kind,
            derefs: 0,
            unsize: false,
            recv_self: u.clone(),
            params: m.params.iter().map(&sub).collect(),
            ret: sub(&m.ret),
            effects: m.effects.clone(),
            bounds: bounds_of(&m.generics, &targs),
            generics: targs,
        }
    }

    fn lookup_chain(
        &self,
        infer: &mut InferCtx,
        chain: &[Ty],
        name: &str,
        scope: &[Bound],
        expect: Option<&Ty>,
    ) -> Result<Pick, String> {
        for (derefs, u) in chain.iter().enumerate() {
            if matches!(u, Ty::Infer(_)) {
                return Err("kiểu của người nhận chưa đủ thông tin để chọn phương thức; hãy thêm chú thích kiểu".to_string());
            }
            let mut picks: Vec<Pick> = Vec::new();
            let mut candidates = Vec::new();
            // A + B: impl (inherent và trait) có thành viên `name` cho kiểu u
            let named = self.db.impls_with_method(name);
            for &imp in &named {
                if crate::db::heads_differ(&imp.self_ty, u) {
                    continue;
                }
                let Some(mi) = imp.members.iter().position(|m| m.name == name) else {
                    continue;
                };
                if infer.probe(|inf| self.header_holds(inf, imp, u, scope)) {
                    candidates.push((imp, mi));
                }
            }
            // C': thân mặc định của trait mà impl khớp không tự viết (ADR-P2-19): phân giải như gọi qua trait
            // impl đứng sau từng ứng viên của C' (cùng chỉ số trong `picks`, C' chạy trước C)
            let mut default_impls = Vec::new();
            for &imp in &named {
                let Some(tr) = &imp.trait_ref else { continue };
                if crate::db::heads_differ(&imp.self_ty, u) {
                    continue;
                }
                let Some(td) = self.db.traits.get(&tr.trait_def) else {
                    continue;
                };
                let Some(mi) = td
                    .members
                    .iter()
                    .position(|m| m.name == name && td.defaults.contains(&m.node))
                else {
                    continue;
                };
                if imp.members.iter().any(|m| m.name == name)
                    || scope
                        .iter()
                        .any(|b| b.trait_def == tr.trait_def && infer.resolve(&b.ty) == *u)
                    || !infer.probe(|inf| self.header_holds(inf, imp, u, scope))
                {
                    continue;
                }
                picks.push(self.trait_pick(infer, tr.trait_def, mi, td, u));
                default_impls.push(imp);
            }
            // C: ràng buộc trên tham số kiểu
            if let Ty::Param(_) = u {
                for b in scope {
                    if infer.resolve(&b.ty) != *u {
                        continue;
                    }
                    if let Some(td) = self.db.traits.get(&b.trait_def)
                        && let Some(mi) = td.members.iter().position(|m| m.name == name)
                    {
                        // Cả hai đường đã chọn cùng tên thành viên. Thứ tự trong impl có thể khác trait.
                        candidates.retain(|(imp, _)| {
                            imp.trait_ref
                                .as_ref()
                                .is_none_or(|tr| tr.trait_def != b.trait_def)
                        });
                        picks.push(self.trait_pick(infer, b.trait_def, mi, td, u));
                    }
                }
            }
            // ADR-018: chỉ so các ứng viên cùng mức ưu tiên.
            if candidates.iter().any(|(imp, _)| imp.trait_ref.is_none()) {
                candidates.retain(|(imp, _)| imp.trait_ref.is_none());
                picks.clear();
            }
            // Với Kiểu::hàm, chú thích kiểu hàm có thể xác định đối số
            // của kiểu đầu đề (ví dụ &Cap<Out> trong chữ ký write_u64).
            if candidates.len() > 1
                && let Some(sig @ Ty::Fn(..)) = expect
            {
                candidates.retain(|(imp, mi)| {
                    infer.probe(|inf| {
                        self.try_impl_member(inf, imp, *mi, u).is_some_and(|p| {
                            let ty = Ty::Fn(p.assoc_params(), Box::new(p.ret), p.effects);
                            inf.unify(&ty, sig)
                        })
                    })
                });
            }
            let mut pick = match (candidates.as_slice(), picks.len()) {
                ([], 0) => continue,
                ([], 1) => {
                    let mut pick = picks.remove(0);
                    // như phương thức viết tay: chọn rồi thì ép đầu đề impl (giải biến suy luận) và ghi ràng buộc của impl
                    if let Some(imp) = default_impls.first() {
                        let args = self
                            .match_header(infer, imp, u)
                            .ok_or_else(|| format!("không thể xác nhận impl cho `{name}`"))?;
                        pick.bounds.extend(bounds_of(&imp.generics, &args));
                    }
                    pick
                }
                ([(imp, mi)], 0) => self
                    .try_impl_member(infer, imp, *mi, u)
                    .ok_or_else(|| format!("không thể xác nhận impl cho `{name}`"))?,
                _ => {
                    return Err(format!(
                        "phương thức `{name}` mơ hồ: có nhiều ứng viên; hãy thêm chú thích kiểu"
                    ));
                }
            };
            // lát ở cuối chuỗi sau một mảng là bước ép unsize, không phải một lần deref
            pick.unsize = derefs > 0
                && matches!(u, Ty::Slice(_))
                && matches!(chain[derefs - 1], Ty::Array(..));
            pick.derefs = derefs - usize::from(pick.unsize);
            return Ok(pick);
        }
        let hint = self.missing_method_hint(chain, name);
        Err(format!("không có phương thức `{name}` cho kiểu này{hint}"))
    }

    /// Ứng viên cho "ý bạn là …?": phương thức gọi được bằng `x.tên()` trên một kiểu trong chuỗi deref,
    /// hoặc (`assoc`) mọi hàm kết hợp và biến thể viết được sau `Kiểu::`.
    fn method_names<'a>(&'a self, chain: &[Ty], scope: &[Bound], assoc: bool) -> Vec<&'a str> {
        let mut names = Vec::new();
        for t in chain {
            // đối số kiểu cụ thể khác nhau ⇒ phương thức của impl đó không gọi được ở đây
            let fits = |s: &Ty| {
                matches!((s, t), (Ty::Adt(a, x), Ty::Adt(b, y)) if a == b
                    && x.iter().zip(y).all(|(i, r)| matches!(i, Ty::Param(_)) || i == r))
                    || matches!((s, t), (Ty::Slice(_), Ty::Slice(_)) | (Ty::Str, Ty::Str))
            };
            for imp in self.db.impls.iter().filter(|i| fits(&i.self_ty)) {
                names.extend(
                    (imp.members.iter())
                        .filter(|m| assoc || m.self_kind.is_some())
                        .map(|m| m.name.as_str()),
                );
            }
            if matches!(t, Ty::Param(_)) {
                for b in scope.iter().filter(|b| b.ty == *t) {
                    if let Some(td) = self.db.traits.get(&b.trait_def) {
                        names.extend(td.members.iter().map(|m| m.name.as_str()));
                    }
                }
            }
            if assoc
                && let Ty::Adt(d, _) = t
                && let Some(adt) = self.db.adts.get(d)
                && let AdtKind::Enum(variants) = &adt.kind
            {
                names.extend(variants.iter().map(|v| v.name.as_str()));
            }
            if !assoc && matches!(t, Ty::Slice(_) | Ty::Array(..) | Ty::Str) {
                names.push("len");
            }
        }
        names
    }

    fn match_header(&self, infer: &mut InferCtx, imp: &ImplDef, u: &Ty) -> Option<Vec<Ty>> {
        let args = fresh_args(infer, &imp.generics);
        let st = subst_with(&imp.self_ty, &imp.generics, &args);
        infer.unify(&st, u).then_some(args)
    }

    fn try_impl_member(
        &self,
        infer: &mut InferCtx,
        imp: &ImplDef,
        mi: usize,
        u: &Ty,
    ) -> Option<Pick> {
        let m: &FnSigInfo = &imp.members[mi];
        let args = self.match_header(infer, imp, u)?;
        let margs = fresh_args(infer, &m.generics);
        let sub = |t: &Ty| subst_with(&subst_with(t, &imp.generics, &args), &m.generics, &margs);
        let params: Vec<Ty> = m.params.iter().map(&sub).collect();
        let ret = sub(&m.ret);
        let mut bounds = bounds_of(&imp.generics, &args);
        bounds.extend(bounds_of(&m.generics, &margs));
        Some(Pick {
            res: MethodRes::Impl {
                impl_node: imp.node,
                member: mi,
                args,
            },
            self_kind: m.self_kind,
            derefs: 0,
            unsize: false,
            recv_self: u.clone(),
            params,
            ret,
            effects: m.effects.clone(),
            generics: margs,
            bounds,
        })
    }
}

pub(crate) fn bounds_of(gens: &[GParam], args: &[Ty]) -> Vec<(Ty, DefId)> {
    let mut out = Vec::new();
    for (g, a) in gens.iter().zip(args) {
        for b in &g.bounds {
            out.push((a.clone(), b.trait_def));
        }
    }
    out
}

/// Ràng buộc có hiệu lực từ danh sách generics (kiểu `Param`).
pub(crate) fn scope_bounds(gens: &[&GParam]) -> Vec<Bound> {
    let mut out = Vec::new();
    for g in gens {
        for b in &g.bounds {
            out.push(Bound {
                ty: Ty::Param(g.id),
                trait_def: b.trait_def,
            });
        }
    }
    out
}

#[allow(dead_code)]
pub(crate) fn param_ty(owner: gt_ast::NodeId, index: u32) -> Ty {
    Ty::Param(ParamId { owner, index })
}
