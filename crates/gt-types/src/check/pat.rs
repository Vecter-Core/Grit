//! Kiểu hoá pattern và dựng IR cho bộ vét cạn.
use super::*;
use crate::collect::AdtKind;
use crate::traits::{fresh_args, subst_with};

impl<'e, 'a> Checker<'e, 'a> {
    /// Pattern PHÁ CẤU TRÚC (biến thể, struct, tuple; kể cả tên trần phân giải thành biến thể không trường).
    pub(crate) fn destructures(&self, p: &Pattern) -> bool {
        match &p.kind {
            // ADR-P2-18: `m::MAX` có dạng biến thể nhưng là pattern hằng, khớp như literal (không phá cấu trúc)
            PatternKind::Variant { path, .. } => !matches!(
                self.env.res.uses.get(&path.id),
                Some(Res::Def(vd)) if self.env.defs()[vd.index()].kind == DefKind::Const
            ),
            PatternKind::Struct { .. } | PatternKind::Tuple(_) => true,
            // Or phá cấu trúc nếu BẤT KỲ alternative nào phá (khớp qua tham chiếu theo ADR-040 áp cho cả Or)
            PatternKind::Or(alts) => alts.iter().any(|a| self.destructures(a)),
            PatternKind::Binding(ident) => matches!(
                self.env.res.uses.get(&ident.id),
                Some(Res::Def(vd)) if self.env.defs()[vd.index()].kind == DefKind::Variant
            ),
            _ => false,
        }
    }

    /// Khai báo biến của pattern: ở chế độ tham chiếu (ADR-040) biến có kiểu `&V`/`&!V`.
    fn declare_pat(&mut self, ident: &Ident, ty: Ty, mutable: bool) {
        let ty = match self.pat_ref {
            _ if self.pat_poison => Ty::Err,
            Some(m) => Ty::Ref(m, Box::new(ty)),
            None => ty,
        };
        // ADR-P2-16: alternative sau của or-pattern dùng lại biến đã khai báo — kiểu phải trùng
        let seen = self
            .env
            .res
            .decls
            .get(&ident.id)
            .and_then(|l| self.locals.get(l))
            .map(|i| (i.ty.clone(), i.mutable));
        if let Some((first, first_mutable)) = seen {
            if first_mutable != mutable {
                self.err(
                    "E0322",
                    ident.id,
                    ident.span,
                    format!(
                        "`{}` phải cùng có (hoặc cùng không) `μ` ở mọi alternative",
                        ident.name
                    ),
                );
            }
            if !self.infer.unify(&first, &ty) {
                let (want, got) = (self.show(&first), self.show(&ty));
                self.err(
                    "E0301",
                    ident.id,
                    ident.span,
                    format!(
                        "`{}` có kiểu `{got}` ở alternative này nhưng `{want}` ở alternative trước",
                        ident.name
                    ),
                );
            }
            return;
        }
        if self.guard_collect {
            self.guard_deferred.push((ident.id, ident.span, ty.clone()));
        }
        self.declare_local(ident, ty, mutable);
    }

    /// Kiểm pattern `p` với kiểu `ty`; khai báo biến; trả IR vét cạn. ADR-040 (Q87): pattern phá cấu trúc khớp giá trị `&U`/`&!U` thì khớp `U` qua tham chiếu,
    /// biến bind có kiểu tham chiếu tương ứng; chỉ MỘT tầng (tham chiếu lồng trong chế độ tham chiếu ⇒ E0301).
    pub(crate) fn pat(&mut self, p: &Pattern, ty: &Ty) -> XPat {
        if self.destructures(p)
            && let Ty::Ref(m, inner) = self.infer.shallow(ty)
        {
            if self.pat_ref.is_some() {
                self.err(
                    "E0301",
                    p.id,
                    p.span,
                    "pattern phá cấu trúc trên tham chiếu lồng: khớp qua tham chiếu chỉ một tầng; bind tên rồi dùng `⌥` lại".to_string(),
                );
                let saved = self.pat_ref.take();
                self.pat_poison = true;
                let _ = self.pat_inner(p, &Ty::Err);
                self.pat_poison = false;
                self.pat_ref = saved;
                return XPat::Wild;
            }
            self.pat_ref = Some(m);
            self.pat_modes.push((p.id, m));
            let r = self.pat_inner(p, &inner);
            self.pat_ref = None;
            return r;
        }
        self.pat_inner(p, ty)
    }

    fn pat_inner(&mut self, p: &Pattern, ty: &Ty) -> XPat {
        match &p.kind {
            PatternKind::Wildcard | PatternKind::Rest => XPat::Wild,
            PatternKind::Binding(ident) => match self.env.res.uses.get(&ident.id).cloned() {
                Some(Res::Def(vd)) if self.env.defs()[vd.index()].kind == DefKind::Variant => {
                    if p.mutable {
                        self.err(
                            "E0301",
                            p.id,
                            p.span,
                            format!("`μ` chỉ đặt trước tên biến, `{}` là biến thể", ident.name),
                        );
                    }
                    self.variant_pat(p, vd, &[], ty)
                }
                Some(Res::Def(vd)) if self.env.defs()[vd.index()].kind == DefKind::Const => {
                    if p.mutable {
                        self.err(
                            "E0301",
                            p.id,
                            p.span,
                            format!("`μ` chỉ đặt trước tên biến, `{}` là hằng", ident.name),
                        );
                    }
                    self.const_pat(p, vd, ty)
                }
                _ => {
                    self.declare_pat(ident, ty.clone(), p.mutable);
                    XPat::Wild
                }
            },
            PatternKind::Lit(l) => self.lit_pat(p, l, ty),
            PatternKind::Range {
                start,
                end,
                inclusive,
            } => self.range_pat(p, start.as_ref(), end.as_ref(), *inclusive, ty),
            PatternKind::Variant { path, args } => match self.env.res.uses.get(&path.id).cloned() {
                Some(Res::Def(vd)) if self.env.defs()[vd.index()].kind == DefKind::Variant => {
                    self.variant_pat(p, vd, args, ty)
                }
                // ADR-P2-18: `m::MAX` (đường dẫn không đối số) tới hằng
                Some(Res::Def(vd))
                    if self.env.edition >= 2
                        && args.is_empty()
                        && self.env.defs()[vd.index()].kind == DefKind::Const =>
                {
                    self.const_pat(p, vd, ty)
                }
                Some(Res::Err) | None => {
                    self.bind_all(args);
                    XPat::Wild
                }
                _ => {
                    let msg = self.no_such_variant(path, ty).unwrap_or_else(|| {
                        let hint =
                            path.segments
                                .last()
                                .and_then(|s| match &s.kind {
                                    gt_ast::SegmentKind::Name(n) => {
                                        super::call::shadowed_variant_hint(n)
                                    }
                                    gt_ast::SegmentKind::SelfType
                                    | gt_ast::SegmentKind::SelfValue => None,
                                })
                                .unwrap_or_default();
                        format!("pattern `P(…)` cần tên một biến thể của enum{hint}")
                    });
                    self.err("E0301", p.id, p.span, msg);
                    self.bind_all(args);
                    XPat::Wild
                }
            },
            PatternKind::Struct { path, fields, rest } => {
                self.struct_pat(p, path, fields, *rest, ty)
            }
            PatternKind::Tuple(v) => self.tuple_pat(p, v, ty),
            // ADR-P2-11: mỗi alternative kiểm cùng kiểu của vị trí, vét cạn khai triển hàng (exhaust.rs)
            PatternKind::Or(alts) => {
                // ADR-P2-16: bind được ở nhánh `⌥` (gt-resolve đã kiểm cùng tập tên), chưa được ở `let`
                if self.let_pattern && self.pat_binds(p) {
                    self.err(
                        "E0322",
                        p.id,
                        p.span,
                        "or-pattern có bind biến chưa dùng được ở `let`: dùng `⌥`".to_string(),
                    );
                }
                XPat::Or(alts.iter().map(|a| self.pat_inner(a, ty)).collect())
            }
        }
    }

    /// Số tổ hợp alternative mà M5 phải hạ riêng (or có bind: tổng các vế; pattern khác: tích các pattern con; ADR-P2-16).
    pub(crate) fn or_combinations(&self, p: &Pattern) -> usize {
        if let PatternKind::Or(alts) = &p.kind {
            if !self.pat_binds(p) {
                return 1;
            }
            return alts
                .iter()
                .fold(0usize, |n, a| n.saturating_add(self.or_combinations(a)));
        }
        p.children()
            .into_iter()
            .fold(1usize, |n, s| n.saturating_mul(self.or_combinations(s)))
    }

    /// Pattern có bind biến không? (biến thể/hằng không tính; `P { x }` viết tắt có bind)
    fn pat_binds(&self, p: &Pattern) -> bool {
        match &p.kind {
            PatternKind::Wildcard
            | PatternKind::Rest
            | PatternKind::Lit(_)
            | PatternKind::Range { .. } => false,
            PatternKind::Binding(ident) => !matches!(
                self.env.res.uses.get(&ident.id),
                Some(Res::Def(vd))
                    if matches!(self.env.defs()[vd.index()].kind, DefKind::Variant | DefKind::Const)
            ),
            PatternKind::Variant { args, .. } => args.iter().any(|a| self.pat_binds(a)),
            PatternKind::Struct { fields, .. } => fields
                .iter()
                .any(|f| f.pattern.as_ref().is_none_or(|s| self.pat_binds(s))),
            PatternKind::Tuple(v) | PatternKind::Or(v) => v.iter().any(|a| self.pat_binds(a)),
        }
    }

    /// Khai báo biến trong các pattern con khi pattern cha đã lỗi (tránh lỗi dây chuyền "chưa có kiểu").
    fn bind_all(&mut self, args: &[Pattern]) {
        for a in args {
            let _ = self.pat(a, &Ty::Err);
        }
    }

    fn pat_mismatch(&mut self, p: &Pattern, want: &Ty, got: &Ty) {
        let (sw, sg) = (self.show(want), self.show(got));
        self.err(
            "E0301",
            p.id,
            p.span,
            format!("pattern có kiểu `{sg}` không khớp kiểu cần `{sw}`"),
        );
    }

    /// Pattern biến thể KHÔNG qualify khớp một enum người dùng nhưng kiểu cần là enum khác CÓ biến thể cùng tên (vd người dùng định nghĩa
    /// `Ok`/`Err` làm `Result` của prelude bị che, D7/Q17): báo E0301 kèm gợi ý viết đầy đủ `Enum::Biến`. `true` nếu đã báo.
    fn shadow_hint(&mut self, p: &Pattern, vd: DefId, want: &Ty, got: &Ty) -> bool {
        let (path_span, unqualified) = match &p.kind {
            PatternKind::Variant { path, .. } => (path.span, path.segments.len() == 1),
            PatternKind::Binding(ident) => (ident.span, true),
            _ => return false,
        };
        if !unqualified {
            return false;
        }
        let short = |d: DefId| -> String {
            let p = &self.env.defs()[d.index()].path;
            p.rsplit("::").next().unwrap_or(p).to_string()
        };
        let name = short(vd);
        let Ty::Adt(wd, _) = self.infer.resolve(want) else {
            return false;
        };
        let has_same = self.env.db.adts.get(&wd).is_some_and(
            |a| matches!(&a.kind, AdtKind::Enum(vs) if vs.iter().any(|v| v.name == name)),
        );
        if !has_same {
            return false;
        }
        let want_enum = short(wd);
        let user_enum = self.env.defs()[vd.index()]
            .parent
            .map_or_else(String::new, short);
        let (sw, sg) = (self.show(want), self.show(got));
        let full = format!("{want_enum}::{name}");
        self.err_sugg(
            "E0301",
            p.id,
            p.span,
            format!(
                "pattern có kiểu `{sg}` không khớp kiểu cần `{sw}`: tên biến thể `{name}` của enum `{user_enum}` che `{name}` của `{want_enum}` (D7); viết `{full}` hoặc đổi tên biến thể của `{user_enum}`"
            ),
            Suggestion::new(
                format!("viết đầy đủ tên enum: `{full}`"),
                Applicability::MaybeIncorrect,
                vec![gt_diag::Edit::new(path_span, full.clone())],
            ),
        );
        true
    }

    /// ADR-P2-18: pattern hằng ≡ pattern literal mang giá trị của hằng (tính tĩnh); ghi literal đó cho M5.
    fn const_pat(&mut self, p: &Pattern, d: DefId, ty: &Ty) -> XPat {
        let Some(declared) = self.env.db.consts.get(&d).cloned() else {
            self.err(
                "E0324",
                p.id,
                p.span,
                "hằng này không dùng làm pattern được".to_string(),
            );
            return XPat::Wild;
        };
        if !self.infer.unify(&declared, ty) {
            self.pat_mismatch(p, ty, &declared);
            return XPat::Wild;
        }
        let Some((negative, kind)) = self.env.const_pattern_value(d) else {
            self.err(
                "E0324",
                p.id,
                p.span,
                "hằng này không dùng làm pattern được: cần kiểu số nguyên, `bool` hoặc `char`, giá trị là literal, hằng khác, `-` một ngôi hoặc `+ - *`, không tràn kiểu (đường thoát: bind một tên rồi so trong guard `⎇ x == HẰNG`)".to_string(),
            );
            return XPat::Wild;
        };
        let l = Lit {
            id: p.id,
            span: p.span,
            negative,
            kind,
        };
        self.const_pats.push((p.id, l.clone()));
        self.lit_pat(p, &l, ty)
    }

    fn lit_pat(&mut self, p: &Pattern, l: &Lit, ty: &Ty) -> XPat {
        let lt = self.expr_lit_type(l);
        if !self.infer.unify(&lt, ty) {
            self.pat_mismatch(p, ty, &lt);
            return XPat::Wild;
        }
        match &l.kind {
            LitKind::Bool(b) => XPat::Bool(*b),
            LitKind::Int(s) => match crate::collect::parse_int_literal(s) {
                // KHÔNG BAO GIỜ kẹp (FAIL_OPEN_AUDIT S-B): giá trị không biểu diễn chính xác bằng `i128` ⇒ `Opaque` (không phủ gì, bảo thủ)
                Some((v, _)) => match signed_value(v, l.negative) {
                    Some(v) => XPat::Range(v, v),
                    None => XPat::Opaque,
                },
                None => XPat::Opaque,
            },
            LitKind::Char(c) => match decode_char(c) {
                Some(cp) => XPat::Range(i128::from(cp), i128::from(cp)),
                None => XPat::Opaque,
            },
            LitKind::Float(_) => {
                // V3-21a: pattern literal số thực = so bằng `f64` ngầm ⇒ D4 cấm
                self.err(
                    "E0303",
                    p.id,
                    p.span,
                    "pattern literal số thực là so bằng `f64` ngầm, bị cấm (D4): đường thoát: so bit chính xác bằng `⌥ x.to_bits() { 0x3FF8000000000000u64 ↦ …, _ ↦ … }` (tường minh: `0.0` và `-0.0` khác bit, NaN theo bit), hoặc so theo khoảng bằng `<`/`≤` trong `⎇`".to_string(),
                );
                XPat::Opaque
            }
            LitKind::Str(_) => XPat::Opaque,
        }
    }

    fn lit_value(l: &Lit) -> Option<i128> {
        match &l.kind {
            LitKind::Int(s) => {
                let (v, _) = crate::collect::parse_int_literal(s)?;
                signed_value(v, l.negative)
            }
            LitKind::Char(c) => decode_char(c).map(i128::from),
            _ => None,
        }
    }

    fn range_pat(
        &mut self,
        p: &Pattern,
        start: Option<&Lit>,
        end: Option<&Lit>,
        inclusive: bool,
        ty: &Ty,
    ) -> XPat {
        let mut lo = i128::MIN;
        let mut hi = i128::MAX;
        // cận không biểu diễn chính xác (hoặc `v - 1` tràn) ⇒ KHÔNG coi là "không giới hạn": cả pattern thành `Opaque` (FAIL_OPEN_AUDIT S-B),
        // nhưng cận còn lại vẫn phải được kiểm kiểu
        let mut opaque = false;
        for (l, is_start) in [(start, true), (end, false)] {
            let Some(l) = l else { continue };
            let lt = self.expr_lit_type(l);
            if !self.infer.unify(&lt, ty) {
                self.pat_mismatch(p, ty, &lt);
                return XPat::Wild;
            }
            let rt = self.infer.shallow(ty);
            let okty = matches!(rt, Ty::Int(_) | Ty::Char | Ty::Err)
                || matches!(rt, Ty::Infer(i) if self.infer.kind_of(i) == crate::infer::VarKind::Int);
            if !okty {
                let s = self.show(ty);
                self.err(
                    "E0301",
                    p.id,
                    p.span,
                    format!("pattern khoảng chỉ dùng cho số nguyên và `char`, gặp `{s}`"),
                );
                return XPat::Wild;
            }
            match Self::lit_value(l) {
                Some(v) if is_start => lo = v,
                Some(v) if inclusive => hi = v,
                Some(v) if v > i128::MIN => hi = v - 1,
                _ => opaque = true,
            }
        }
        if opaque {
            XPat::Opaque
        } else {
            XPat::Range(lo, hi)
        }
    }

    fn expr_lit_type(&mut self, l: &Lit) -> Ty {
        // dùng đúng luật kiểu của literal biểu thức (kể cả ghi nhận kiểm phạm vi)
        let e = Expr {
            id: l.id,
            span: l.span,
            kind: ExprKind::Lit(l.clone()),
        };
        self.expr(&e, None)
    }

    fn pat_db_fault(&mut self, p: &Pattern, args: &[Pattern], what: &str) -> XPat {
        self.err("E9901", p.id, p.span, format!("pattern biến thể: {what}"));
        self.bind_all(args);
        XPat::Wild
    }

    /// Tên trong mẫu không phải biến thể nào của enum đang khớp: kể tên các biến thể.
    fn no_such_variant(&mut self, path: &Path, ty: &Ty) -> Option<String> {
        let mut t = self.infer.resolve(ty);
        while let Ty::Ref(_, inner) = t {
            t = *inner;
        }
        let Ty::Adt(d, _) = t else { return None };
        let AdtKind::Enum(vs) = &self.env.db.adts.get(&d)?.kind else {
            return None;
        };
        let gt_ast::SegmentKind::Name(wanted) = &path.segments.last()?.kind else {
            return None;
        };
        let names: Vec<&str> = vs.iter().map(|v| v.name.as_str()).collect();
        if names.contains(&wanted.as_str()) {
            return None;
        }
        let list = names.join(", ");
        let owner = self.env.defs()[d.index()]
            .path
            .rsplit("::")
            .next()?
            .to_string();
        Some(format!(
            "`{owner}` không có biến thể `{wanted}`; các biến thể: {list}{}",
            gt_diag::did_you_mean(wanted, names.iter().copied())
        ))
    }

    fn variant_pat(&mut self, p: &Pattern, vd: DefId, args: &[Pattern], ty: &Ty) -> XPat {
        let parent = self.env.defs()[vd.index()].parent;
        // db không nhất quán (biến thể mà ADT cha/enum/chỉ số không tra được): KHÔNG được coi pattern là `Wild` (phủ mọi giá trị) ⇒ ICE (R3)
        let Some(adt) = parent.and_then(|x| self.env.db.adts.get(&x)).cloned() else {
            return self.pat_db_fault(p, args, "ADT cha của biến thể không có trong cơ sở kiểu");
        };
        let AdtKind::Enum(vs) = &adt.kind else {
            return self.pat_db_fault(p, args, "cha của biến thể không phải enum");
        };
        let Some(vi) = vs.iter().position(|v| v.def == vd) else {
            return self.pat_db_fault(p, args, "biến thể không có trong enum cha");
        };
        let targs = fresh_args(&mut self.infer, &adt.generics);
        let aty = Ty::Adt(adt.def, targs.clone());
        if !self.infer.unify(&aty, ty) {
            if !self.shadow_hint(p, vd, ty, &aty) {
                self.pat_mismatch(p, ty, &aty);
            }
            self.bind_all(args);
            return XPat::Wild;
        }
        let fields: Vec<Ty> = vs[vi]
            .fields
            .iter()
            .map(|f| subst_with(f, &adt.generics, &targs))
            .collect();
        let subs = self.sub_patterns(p, args, &fields, &vs[vi].name);
        XPat::Variant(vi, subs)
    }

    /// Khớp danh sách pattern con (có thể có `..`) với các kiểu trường.
    fn sub_patterns(
        &mut self,
        p: &Pattern,
        args: &[Pattern],
        fields: &[Ty],
        what: &str,
    ) -> Vec<XPat> {
        let rest_at = args
            .iter()
            .position(|a| matches!(a.kind, PatternKind::Rest));
        let fixed = args.len() - usize::from(rest_at.is_some());
        let bad = if rest_at.is_some() {
            fixed > fields.len()
        } else {
            fixed != fields.len()
        };
        if bad {
            self.err(
                "E0304",
                p.id,
                p.span,
                format!("`{what}` có {} trường, pattern có {fixed}", fields.len()),
            );
            self.bind_all(args);
            return vec![XPat::Wild; fields.len()];
        }
        let mut out = vec![XPat::Wild; fields.len()];
        match rest_at {
            None => {
                for (i, a) in args.iter().enumerate() {
                    out[i] = self.pat(a, &fields[i]);
                }
            }
            Some(r) => {
                for (i, a) in args[..r].iter().enumerate() {
                    out[i] = self.pat(a, &fields[i]);
                }
                let tail = args.len() - r - 1;
                for (j, a) in args[r + 1..].iter().enumerate() {
                    let idx = fields.len() - tail + j;
                    out[idx] = self.pat(a, &fields[idx]);
                }
            }
        }
        out
    }

    fn tuple_pat(&mut self, p: &Pattern, v: &[Pattern], ty: &Ty) -> XPat {
        let has_rest = v.iter().any(|a| matches!(a.kind, PatternKind::Rest));
        let elems: Vec<Ty> = match self.infer.shallow(ty) {
            Ty::Tuple(e) => e,
            Ty::Infer(_) if !has_rest => {
                let e: Vec<Ty> = v.iter().map(|_| self.fresh()).collect();
                if !self.infer.unify(ty, &Ty::Tuple(e.clone())) {
                    let s = self.show(ty);
                    self.err(
                        "E0301",
                        p.id,
                        p.span,
                        format!("pattern tuple không khớp kiểu `{s}`"),
                    );
                    self.bind_all(v);
                    return XPat::Wild;
                }
                e
            }
            Ty::Err => {
                self.bind_all(v);
                return XPat::Wild;
            }
            other => {
                let want = Ty::Tuple(v.iter().map(|_| Ty::Err).collect());
                let _ = want;
                let s = self.show(&other);
                self.err(
                    "E0301",
                    p.id,
                    p.span,
                    format!("pattern tuple không khớp kiểu `{s}`"),
                );
                self.bind_all(v);
                return XPat::Wild;
            }
        };
        let subs = self.sub_patterns(p, v, &elems, "tuple");
        XPat::Single(subs)
    }

    fn struct_pat(
        &mut self,
        p: &Pattern,
        path: &Path,
        fields: &[FieldPat],
        rest: bool,
        ty: &Ty,
    ) -> XPat {
        let aty = match self.env.res.uses.get(&path.id).cloned() {
            Some(Res::Def(d)) if self.env.db.adts.contains_key(&d) => {
                let n = self.env.db.adts[&d].generics.len();
                let args: Vec<Ty> = (0..n).map(|_| self.fresh()).collect();
                Ty::Adt(d, args)
            }
            Some(Res::SelfType) => self.cx.self_ty.clone().unwrap_or(Ty::Err),
            Some(Res::Err) | None => {
                self.bind_fields(fields);
                return XPat::Wild;
            }
            _ => {
                self.err(
                    "E0301",
                    path.id,
                    path.span,
                    "pattern `P { … }` cần tên một struct".to_string(),
                );
                self.bind_fields(fields);
                return XPat::Wild;
            }
        };
        if !self.infer.unify(&aty, ty) {
            self.pat_mismatch(p, ty, &aty);
            self.bind_fields(fields);
            return XPat::Wild;
        }
        // `Self { … }` mà `Self` không phải struct/enum (vd `⊐ T for u32`): TRƯỚC ĐÂY trả `Wild` lặng lẽ (rồi ICE ở M5) — nay là lỗi kiểu rõ ràng (R3)
        let Ty::Adt(d, targs) = self.infer.resolve(&aty) else {
            self.err(
                "E0301",
                p.id,
                p.span,
                "pattern `P { … }` cần một struct, nhưng kiểu này không phải struct".to_string(),
            );
            self.bind_fields(fields);
            return XPat::Wild;
        };
        // ADT không có trong db (db không nhất quán): KHÔNG được coi pattern là `Wild` (phủ mọi giá trị) ⇒ ICE
        let Some(adt) = self.env.db.adts.get(&d).cloned() else {
            self.err(
                "E9901",
                p.id,
                p.span,
                "ADT của pattern không có trong cơ sở kiểu".to_string(),
            );
            self.bind_fields(fields);
            return XPat::Wild;
        };
        let AdtKind::Struct(defs) = &adt.kind else {
            self.err(
                "E0301",
                p.id,
                p.span,
                "pattern `P { … }` cần struct, không phải enum".to_string(),
            );
            self.bind_fields(fields);
            return XPat::Wild;
        };
        let mut out = vec![XPat::Wild; defs.len()];
        let mut seen: Vec<&str> = Vec::new();
        for f in fields {
            let Some(i) = defs.iter().position(|x| x.name == f.name.name) else {
                let have: Vec<&str> = defs.iter().map(|x| x.name.as_str()).collect();
                self.err(
                    "E0304",
                    f.name.id,
                    f.name.span,
                    format!(
                        "struct không có trường `{}`; các trường: {}{}",
                        f.name.name,
                        have.join(", "),
                        gt_diag::did_you_mean(&f.name.name, have.iter().copied())
                    ),
                );
                if let Some(sub) = &f.pattern {
                    let _ = self.pat(sub, &Ty::Err);
                } else {
                    self.declare_pat(&f.name, Ty::Err, false);
                }
                continue;
            };
            if seen.contains(&f.name.name.as_str()) {
                self.err(
                    "E0304",
                    f.name.id,
                    f.name.span,
                    format!("trường `{}` xuất hiện nhiều lần trong pattern", f.name.name),
                );
                continue;
            }
            seen.push(&f.name.name);
            if !defs[i].public && !self.is_within(self.module, adt.module) {
                self.err(
                    "E0203",
                    f.name.id,
                    f.name.span,
                    format!("trường `{}` là private (thiếu `◈`)", f.name.name),
                );
            }
            let ft = subst_with(&defs[i].ty, &adt.generics, &targs);
            out[i] = match &f.pattern {
                Some(sub) => self.pat(sub, &ft),
                None => {
                    self.declare_pat(&f.name, ft, false);
                    XPat::Wild
                }
            };
        }
        if !rest {
            let missing: Vec<&str> = defs
                .iter()
                .map(|x| x.name.as_str())
                .filter(|n| !seen.contains(n))
                .collect();
            if !missing.is_empty() {
                self.err(
                    "E0304",
                    p.id,
                    p.span,
                    format!(
                        "pattern thiếu trường: {} (thêm `..` để bỏ qua)",
                        missing.join(", ")
                    ),
                );
            }
        }
        XPat::Single(out)
    }

    fn bind_fields(&mut self, fields: &[FieldPat]) {
        for f in fields {
            match &f.pattern {
                Some(sub) => {
                    let _ = self.pat(sub, &Ty::Err);
                }
                None => self.declare_pat(&f.name, Ty::Err, false),
            }
        }
    }
}

/// Giải mã literal ký tự (văn bản nguồn giữa hai dấu nháy, có thể có escape đơn giản) thành điểm mã.
/// Giá trị có dấu CHÍNH XÁC của một literal số nguyên (độ lớn `v`, dấu `negative`) trong `i128`; `None` nếu không biểu diễn được (vd độ lớn > `i128::MAX`,
/// chỉ có ở `u128`). Biên dưới `-2^127` biểu diễn được dù độ lớn `2^127` vượt `i128::MAX`.
fn signed_value(v: u128, negative: bool) -> Option<i128> {
    if negative {
        if v == 1u128 << 127 {
            return Some(i128::MIN);
        }
        i128::try_from(v).ok().map(|x| -x)
    } else {
        i128::try_from(v).ok()
    }
}

pub(crate) fn decode_char(s: &str) -> Option<u32> {
    let inner = s
        .strip_prefix('\'')
        .and_then(|x| x.strip_suffix('\''))
        .unwrap_or(s);
    let mut it = inner.chars();
    let first = it.next()?;
    if first != '\\' {
        return if it.next().is_none() {
            Some(first as u32)
        } else {
            None
        };
    }
    match it.next()? {
        'n' => Some(10),
        't' => Some(9),
        'r' => Some(13),
        '0' => Some(0),
        '\\' => Some(92),
        '\'' => Some(39),
        '"' => Some(34),
        'u' => {
            let hex: String = it.filter(|c| c.is_ascii_hexdigit()).collect();
            u32::from_str_radix(&hex, 16).ok()
        }
        _ => None,
    }
}
