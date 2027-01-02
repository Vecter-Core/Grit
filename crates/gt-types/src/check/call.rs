//! Đường dẫn dạng giá trị, lời gọi hàm, phương thức và hàm kết hợp; nghĩa vụ trait.
use super::*;
use crate::collect::AdtKind;
use crate::traits::{Pick, bounds_of, fresh_args, subst_with};

impl<'e, 'a> Checker<'e, 'a> {
    /// Hiệu ứng của một đối số hàm không có tác dụng phụ khi dò: `Path` tới hàm tự do hoặc biến cục bộ kiểu hàm.
    fn fn_arg_effects(&mut self, a: &Expr) -> Option<Vec<String>> {
        let ExprKind::Path(p) = &a.kind else {
            return None;
        };
        match self.env.res.uses.get(&p.id)?.clone() {
            Res::Def(d) if self.env.defs()[d.index()].kind == DefKind::Fn => {
                self.env.db.fns.get(&d).map(|(s, _)| s.effects.clone())
            }
            Res::Local(l) => {
                let t = self.locals.get(&l)?.ty.clone();
                match self.infer.shallow(&t) {
                    Ty::Fn(_, _, e) => Some(e),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Tham số kiểu hàm có hiệu ứng đa hình (`poly`/`detach`, chỉ ở prelude): lấy hiệu ứng của đối số thay cho marker (ADR-027 §3).
    fn poly_param(&mut self, a: &Expr, p: &Ty) -> Ty {
        let ps = self.infer.shallow(p);
        if let Ty::Fn(params, ret, eff) = &ps
            && eff.len() == 1
            && (eff[0] == "poly" || eff[0] == "detach")
            && let Some(e) = self.fn_arg_effects(a)
        {
            return Ty::Fn(params.clone(), ret.clone(), e);
        }
        ps
    }

    pub(crate) fn push_oblig(&mut self, ty: Ty, trait_def: DefId, node: NodeId, span: Span) {
        self.oblig.push(Oblig {
            ty,
            trait_def,
            node,
            span,
        });
    }

    /// Lời cho ràng buộc `ty: trait_def` không thoả.
    pub(crate) fn unmet_bound(&mut self, ty: &Ty, trait_def: DefId) -> String {
        let s = self.show(ty);
        let path = &self.env.defs()[trait_def.index()].path;
        let tn = path.strip_prefix("$prelude::").unwrap_or(path).to_string();
        let hint = if tn == "Ord" && matches!(ty, Ty::Int(_) | Ty::Char | Ty::Bool) {
            "; impl `Ord` cho kiểu này nằm trong gói `std`: dựng bằng `rig` (`rig new`, rồi `rig run`)"
        } else {
            ""
        };
        format!("kiểu `{s}` không thoả ràng buộc `{tn}` (không có impl){hint}")
    }

    pub(crate) fn path_value(&mut self, e: &Expr, p: &Path, expect: Option<&Ty>) -> Ty {
        let Some(res) = self.env.res.uses.get(&p.id).cloned() else {
            return Ty::Err;
        };
        match res {
            Res::Err => Ty::Err,
            Res::Local(l) => self.locals.get(&l).map_or(Ty::Err, |i| i.ty.clone()),
            Res::SelfValue => self.self_param_ty(),
            Res::Generic(..) | Res::SelfType => {
                self.err(
                    "E0301",
                    e.id,
                    e.span,
                    "tên kiểu không phải giá trị".to_string(),
                );
                Ty::Err
            }
            Res::Def(d) => self.def_value(e, d),
            Res::Assoc { base, member } => self.assoc_value(e, &base, &member, expect),
        }
    }

    /// Thông báo "không có phương thức": gọi tên kiểu của người nhận, và gợi ý ràng buộc khi nó là tham số kiểu.
    fn name_receiver(&mut self, msg: String, recv: &Ty, name: &str) -> String {
        let mut base = self.infer.resolve(recv);
        let behind_ref = matches!(base, Ty::Ref(..));
        while let Ty::Ref(_, t) = base {
            base = *t;
        }
        let s = self.show(&base);
        let hint = if matches!(base, Ty::Param(_)) {
            format!("; phương thức của trait cần ràng buộc, ví dụ `<{s}: Trait>`")
        } else if matches!(name, "length" | "size")
            && matches!(base, Ty::Array(..) | Ty::Slice(_) | Ty::Str)
        {
            "; độ dài là `.len()`".to_string()
        } else if name == "as_slice" && matches!(base, Ty::Array(..)) {
            // `&a` chỉ đúng khi `a` là chính mảng; qua tham chiếu thì `&a` là `&&[T; N]`
            let how = if behind_ref { "&*a" } else { "&a" };
            format!("; mảng thành lát khi viết `{how}` ở chỗ cần lát, vd `x: &[u8] ≔ {how};`")
        } else if name == "as_mut_slice" && matches!(base, Ty::Array(..)) {
            let how = if behind_ref { "&!*a" } else { "&!a" };
            format!(
                "; mảng thành lát ghi được khi viết `{how}` ở chỗ cần lát, vd `x: &![u8] ≔ {how};`"
            )
        } else {
            String::new()
        };
        let named = msg.replace("cho kiểu này", &format!("cho kiểu `{s}`"));
        format!("{named}{hint}")
    }

    fn def_value(&mut self, e: &Expr, d: DefId) -> Ty {
        let kind = self.env.defs()[d.index()].kind;
        match kind {
            DefKind::Fn => {
                let Some((sig, _)) = self.env.db.fns.get(&d).cloned() else {
                    return Ty::Err;
                };
                self.reject_intrinsic_value(e, sig.node);
                let args = fresh_args(&mut self.infer, &sig.generics);
                for (t, tr) in bounds_of(&sig.generics, &args) {
                    self.push_oblig(t, tr, e.id, e.span);
                }
                let sub = |t: &Ty| subst_with(t, &sig.generics, &args);
                self.calls.push(CallRec {
                    caller: self.owner,
                    callee: Some(sig.node),
                    args: args.clone(),
                    trait_method: None,
                    span: e.span,
                });
                self.sites.push((
                    e.id,
                    CallSite {
                        target: CallTarget::Fn(sig.node),
                        generics: args.clone(),
                        self_kind: sig.self_kind,
                        derefs: 0,
                        method_syntax: false,
                        unsize_recv: false,
                    },
                ));
                let ps: Vec<Ty> = sig.params.iter().map(sub).collect();
                let rt = sub(&sig.ret);
                self.cap_uses.push(CapUse {
                    params: ps.clone(),
                    ret: rt.clone(),
                    node: e.id,
                    span: e.span,
                });
                Ty::Fn(ps, Box::new(rt), sig.effects.clone())
            }
            DefKind::Const | DefKind::Static => {
                self.env.db.consts.get(&d).cloned().unwrap_or(Ty::Err)
            }
            DefKind::Variant => {
                let parent = self.env.defs()[d.index()].parent;
                let Some(adt) = parent.and_then(|p| self.env.db.adts.get(&p)).cloned() else {
                    return Ty::Err;
                };
                let AdtKind::Enum(vs) = &adt.kind else {
                    return Ty::Err;
                };
                let Some(v) = vs.iter().find(|v| v.def == d) else {
                    return Ty::Err;
                };
                let args = fresh_args(&mut self.infer, &adt.generics);
                // FB-V4-10 (mở rộng V3-21d): ràng buộc của tham số kiểu enum (`⊔ E<T: Copy>`) phải được thoả ở chỗ dựng biến thể — có trường (`E::A(x)`) hoặc không (`E::B`)
                for (t, tr) in bounds_of(&adt.generics, &args) {
                    self.push_oblig(t, tr, e.id, e.span);
                }
                let aty = Ty::Adt(adt.def, args.clone());
                if v.fields.is_empty() {
                    aty
                } else if self.callee_pos != Some(e.id) {
                    // M5 không hạ được biến thể dùng như giá trị hàm (trước đây là ICE)
                    let (name, n) = (v.name.clone(), v.fields.len());
                    let owner = self.show(&Ty::Adt(adt.def, Vec::new()));
                    let slots = vec!["…"; n].join(", ");
                    // enum tổng quát: `→ Option` trơn chép theo không biên dịch được
                    let dots = if adt.generics.is_empty() { "" } else { "<…>" };
                    let wrap = if n == 1 {
                        format!(
                            "; cần một hàm thì viết hàm bọc `ƒ f(x: T) → {owner}{dots} ! ∅ {{ {owner}::{name}(x) }}`"
                        )
                    } else {
                        String::new()
                    };
                    self.err(
                        "E0301",
                        e.id,
                        e.span,
                        format!("biến thể `{name}` có {n} trường nên phải dựng kèm đối số: `{owner}::{name}({slots})` (chưa dùng được như một giá trị hàm){wrap}"),
                    );
                    Ty::Err
                } else {
                    let fs: Vec<Ty> = v
                        .fields
                        .iter()
                        .map(|f| subst_with(f, &adt.generics, &args))
                        .collect();
                    Ty::Fn(fs, Box::new(aty), Vec::new())
                }
            }
            _ => {
                let name = self.env.defs()[d.index()].path.clone();
                let mut hint = String::new();
                if kind == DefKind::Enum
                    && let Some(short) = name.rsplit("::").next()
                {
                    hint = format!("; biến thể viết `{short}::Tên` (dấu `::`, không phải `.`)");
                }
                if let Some(h) = name.rsplit("::").next().and_then(shadowed_variant_hint) {
                    hint = h;
                }
                self.err(
                    "E0301",
                    e.id,
                    e.span,
                    format!("`{name}` là {}, không phải giá trị{hint}", kind.as_str()),
                );
                Ty::Err
            }
        }
    }

    /// `Kiểu::tên` — hàm kết hợp (có thể có `self`, dạng gọi tường minh).
    fn assoc_value(&mut self, e: &Expr, base: &Res, member: &str, expect: Option<&Ty>) -> Ty {
        if member.contains("::") {
            self.err(
                "E0309",
                e.id,
                e.span,
                format!("không có hàm kết hợp `{member}`"),
            );
            return Ty::Err;
        }
        let base_ty = match base {
            Res::Def(d) if self.env.db.adts.contains_key(d) => {
                let n = self.env.db.adts[d].generics.len();
                let args: Vec<Ty> = (0..n).map(|_| self.fresh()).collect();
                Ty::Adt(*d, args)
            }
            Res::Def(d) if self.env.db.traits.contains_key(d) => {
                // `Trait::hàm(x)`: Self suy ra từ đối số
                let td = self.env.db.traits[d].clone();
                let Some(mi) = td.members.iter().position(|m| m.name == member) else {
                    self.err(
                        "E0309",
                        e.id,
                        e.span,
                        format!(
                            "trait không có hàm `{member}`{}",
                            gt_diag::did_you_mean(
                                member,
                                td.members.iter().map(|m| m.name.as_str())
                            )
                        ),
                    );
                    return Ty::Err;
                };
                if self.callee_pos != Some(e.id) {
                    self.err("E0309", e.id, e.span, format!(
                        "chưa hỗ trợ dùng phương thức trait `{member}` làm giá trị; hãy viết hàm bọc, ví dụ `ƒ g(x: &A) → i32 ! ∅ {{ x.get() }}`, rồi truyền `g`"
                    ));
                }
                let m = td.members[mi].clone();
                let self_ty = self.fresh();
                let targs = fresh_args(&mut self.infer, &m.generics);
                let sub = |t: &Ty| {
                    subst_with(
                        &crate::collect::Env::subst_self(t, td.node, &self_ty),
                        &m.generics,
                        &targs,
                    )
                };
                self.push_oblig(self_ty.clone(), *d, e.id, e.span);
                for (t, tr) in bounds_of(&m.generics, &targs) {
                    self.push_oblig(t, tr, e.id, e.span);
                }
                let mut ps: Vec<Ty> = Vec::new();
                match m.self_kind {
                    Some(SelfKind::Value) => ps.push(self_ty.clone()),
                    Some(SelfKind::Ref) => ps.push(Ty::Ref(false, Box::new(self_ty.clone()))),
                    Some(SelfKind::RefMut) => ps.push(Ty::Ref(true, Box::new(self_ty.clone()))),
                    None => {}
                }
                ps.extend(m.params.iter().map(&sub));
                self.methods.push((
                    e.id,
                    MethodRes::TraitMethod {
                        trait_def: *d,
                        member: mi,
                        self_ty: self_ty.clone(),
                    },
                ));
                self.calls.push(CallRec {
                    caller: self.owner,
                    callee: None,
                    args: targs.clone(),
                    trait_method: Some((*d, mi, self_ty.clone())),
                    span: e.span,
                });
                self.sites.push((
                    e.id,
                    CallSite {
                        target: CallTarget::TraitMethod {
                            trait_def: *d,
                            member: mi,
                            self_ty: self_ty.clone(),
                        },
                        generics: targs.clone(),
                        self_kind: m.self_kind,
                        derefs: 0,
                        method_syntax: false,
                        unsize_recv: false,
                    },
                ));
                let rt = sub(&m.ret);
                self.cap_uses.push(CapUse {
                    params: ps.clone(),
                    ret: rt.clone(),
                    node: e.id,
                    span: e.span,
                });
                return Ty::Fn(ps, Box::new(rt), m.effects.clone());
            }
            Res::Generic(o, i) => Ty::Param(crate::ty::ParamId {
                owner: *o,
                index: *i,
            }),
            Res::SelfType => self.cx.self_ty.clone().unwrap_or(Ty::Err),
            _ => {
                self.err(
                    "E0309",
                    e.id,
                    e.span,
                    format!("không có hàm kết hợp `{member}`"),
                );
                return Ty::Err;
            }
        };
        let scope = self.scope.clone();
        match self
            .env
            .lookup_assoc(&mut self.infer, &base_ty, member, &scope, expect)
        {
            Ok(pick) => self.apply_pick_types(e, &pick),
            Err(msg) => {
                self.err("E0309", e.id, e.span, msg);
                Ty::Err
            }
        }
    }

    /// Kiểu hàm của một ứng viên được gọi dạng `Kiểu::hàm` (có thể có tham số `self` đầu tiên).
    /// Hàm của lib/core (thân prelude KHÔNG có MIR = intrinsic) dùng làm GIÁ TRỊ (không phải người được gọi trực tiếp) ⇒ E0313: mọi nghĩa vụ theo lớp (precondition,
    /// E0310, E0405, E0502…) được sinh ở điểm gọi trực tiếp nên gọi qua con trỏ né kiểm tra của cả lớp (FAIL_OPEN_AUDIT tổng quát hoá S-E). `Atomic` giữ E0503 của gt-conc.
    fn reject_intrinsic_value(&mut self, e: &Expr, callee_node: NodeId) {
        if crate::ALLOW_INTRINSIC_VALUES
            || self.callee_pos == Some(e.id)
            || !self.env.is_prelude(callee_node.file())
        {
            return;
        }
        let atomic = self.env.db.impls.iter().any(|i| {
            i.members.iter().any(|m| m.node == callee_node)
                && matches!(&i.self_ty, Ty::Adt(d, _) if self.env.db.adts.get(d).and_then(|a| a.lang) == Some(crate::collect::Lang::Atomic))
        });
        if atomic {
            return;
        }
        // nguồn capability gốc (`root_*`) ngoài `main`: E0310 ở `check_caps` đã chặn; không báo trùng (giữ nguyên mã E0310 của corpus)
        if !self.entry
            && let Some(sig) = self.env.db.sig_by_node(callee_node)
            && self.has_cap(&sig.ret)
            && !sig.params.iter().any(|p| self.has_cap(p))
        {
            return;
        }
        let name = self
            .env
            .db
            .sig_by_node(callee_node)
            .map_or_else(|| "?".to_string(), |s| s.name.clone());
        self.err(
            "E0313",
            e.id,
            e.span,
            format!("hàm intrinsic `{name}` của lib/core không được dùng làm giá trị hàm (gọi qua con trỏ né kiểm tra theo lớp: precondition, capability, arena, khoá…); gọi trực tiếp"),
        );
    }

    fn apply_pick_types(&mut self, e: &Expr, pick: &Pick) -> Ty {
        if matches!(pick.res, MethodRes::TraitMethod { .. }) && self.callee_pos != Some(e.id) {
            self.err("E0309", e.id, e.span, "không thể lấy phương thức trait của tham số kiểu làm giá trị, hãy gọi trực tiếp, ví dụ `T::get(x)`".to_string());
        }
        if let MethodRes::Impl {
            impl_node, member, ..
        } = &pick.res
            && let Some(node) = self
                .env
                .db
                .impls
                .iter()
                .find(|i| i.node == *impl_node)
                .and_then(|i| i.members.get(*member))
                .map(|m| m.node)
        {
            self.reject_intrinsic_value(e, node);
        }
        for (t, tr) in &pick.bounds {
            self.push_oblig(t.clone(), *tr, e.id, e.span);
        }
        self.record_pick(e.id, e.span, pick);
        let ps = pick.assoc_params();
        self.cap_uses.push(CapUse {
            params: ps.clone(),
            ret: pick.ret.clone(),
            node: e.id,
            span: e.span,
        });
        Ty::Fn(ps, Box::new(pick.ret.clone()), self.pick_effects(pick))
    }

    /// Hiệu ứng KHAI BÁO của thành viên mà `pick` chọn (FB-15: trước đây kiểu hàm của hàm kết hợp dùng làm giá trị mang hiệu ứng RỖNG ⇒ gọi qua biến mất `io`/`mem`…).
    fn pick_effects(&self, pick: &Pick) -> Vec<String> {
        let resolved = match &pick.res {
            MethodRes::Impl {
                impl_node, member, ..
            } => self
                .env
                .db
                .impls
                .iter()
                .find(|i| i.node == *impl_node)
                .and_then(|i| i.members.get(*member))
                .map(|m| m.effects.clone()),
            MethodRes::TraitMethod {
                trait_def, member, ..
            } => self
                .env
                .db
                .traits
                .get(trait_def)
                .and_then(|td| td.members.get(*member))
                .map(|m| m.effects.clone()),
        };
        // Kiểm tra snapshot hiệu ứng đã lưu trong Pick còn khớp DB. Lệch/không tra được ⇒ không đoán là `∅`.
        match resolved {
            Some(effects) if effects == pick.effects => pick.effects.clone(),
            _ => vec!["?unknown".to_string()],
        }
    }

    fn record_pick(&mut self, node: NodeId, span: gt_span::Span, pick: &Pick) {
        self.record_pick_site(node, pick, false);
        self.methods.push((node, pick.res.clone()));
        match &pick.res {
            MethodRes::Impl {
                impl_node,
                member,
                args,
            } => {
                let callee = self
                    .env
                    .db
                    .impls
                    .iter()
                    .find(|i| i.node == *impl_node)
                    .and_then(|i| i.members.get(*member))
                    .map(|m| m.node);
                let mut all = args.clone();
                all.extend(pick.generics.iter().cloned());
                self.calls.push(CallRec {
                    caller: self.owner,
                    callee,
                    args: all,
                    trait_method: None,
                    span,
                });
            }
            MethodRes::TraitMethod {
                trait_def,
                member,
                self_ty,
            } => {
                self.calls.push(CallRec {
                    caller: self.owner,
                    callee: None,
                    args: pick.generics.clone(),
                    trait_method: Some((*trait_def, *member, self_ty.clone())),
                    span,
                });
            }
        }
    }

    /// ADR-C20: `base` là `Vec<T>` ⇒ ghi lời gọi `as_slice` ở nút chỉ số (M5 hạ thành lời gọi rồi đánh chỉ số lát) và trả `T`.
    pub(crate) fn vec_index_elem(&mut self, e: &Expr, bt: &Ty, cur: &Ty) -> Option<Ty> {
        if !self.is_vec(cur) {
            return None;
        }
        let scope = self.scope.clone();
        let pick = match self
            .env
            .lookup_method(&mut self.infer, bt, "as_slice", &scope)
        {
            Ok(p) => p,
            Err(msg) => {
                // `Vec` của prelude luôn có `as_slice`: thiếu là lỗi nội bộ, không được bỏ qua
                self.err("E9901", e.id, e.span, msg);
                return Some(Ty::Err);
            }
        };
        for (t, tr) in &pick.bounds {
            self.push_oblig(t.clone(), *tr, e.id, e.span);
        }
        self.record_pick(e.id, e.span, &pick);
        self.record_pick_site(e.id, &pick, false);
        if let Ty::Ref(_, inner) = &pick.ret
            && let Ty::Slice(t) = &**inner
        {
            return Some((**t).clone());
        }
        self.err(
            "E9901",
            e.id,
            e.span,
            "lỗi nội bộ: `Vec::as_slice` không trả lát".to_string(),
        );
        Some(Ty::Err)
    }

    /// ADR-C20: chỗ `e` sắp bị ghi/mượn `&!` ⇒ mọi `v[i]` của `Vec` trên đường tới gốc đi qua `as_mut_slice` (đòi chính `Vec` ghi
    /// được, `place_mutable` kiểm). Bỏ sót một điểm gọi không mở lỗ: M6 từ chối mượn `&!`/ghi qua lát chia sẻ (FB-REBOR-1).
    pub(crate) fn vec_index_for_write(&mut self, e: &Expr) {
        if let ExprKind::Index { base, .. } = &e.kind {
            if self.indexes_vec(base)
                && let Some(bt) = self.types.get(&base.id).cloned()
            {
                let scope = self.scope.clone();
                if let Ok(pick) =
                    self.env
                        .lookup_method(&mut self.infer, &bt, "as_mut_slice", &scope)
                {
                    self.record_pick(e.id, e.span, &pick);
                    self.record_pick_site(e.id, &pick, false);
                    self.vec_mut.insert(e.id);
                }
            }
            self.vec_index_for_write(base);
        }
        if let ExprKind::Field { base, .. }
        | ExprKind::Unary {
            op: UnaryOp::Deref,
            operand: base,
        } = &e.kind
        {
            self.vec_index_for_write(base);
        }
    }

    pub(crate) fn record_pick_site(&mut self, node: NodeId, pick: &Pick, method_syntax: bool) {
        let (target, generics) = match &pick.res {
            MethodRes::Impl {
                impl_node,
                member,
                args,
            } => {
                let callee = self
                    .env
                    .db
                    .impls
                    .iter()
                    .find(|i| i.node == *impl_node)
                    .and_then(|i| i.members.get(*member))
                    .map(|m| m.node);
                let Some(callee) = callee else {
                    return;
                };
                let mut all = args.clone();
                all.extend(pick.generics.iter().cloned());
                (CallTarget::Fn(callee), all)
            }
            MethodRes::TraitMethod {
                trait_def,
                member,
                self_ty,
            } => (
                CallTarget::TraitMethod {
                    trait_def: *trait_def,
                    member: *member,
                    self_ty: self_ty.clone(),
                },
                pick.generics.clone(),
            ),
        };
        let site = CallSite {
            target,
            generics,
            self_kind: pick.self_kind,
            derefs: pick.derefs,
            method_syntax,
            unsize_recv: pick.unsize,
        };
        if let Some(slot) = self.sites.iter_mut().find(|(n, _)| *n == node) {
            slot.1 = site;
        } else {
            self.sites.push((node, site));
        }
    }

    // ---------------- lời gọi ----------------

    pub(crate) fn call(
        &mut self,
        e: &Expr,
        callee: &Expr,
        args: &[Expr],
        expect: Option<&Ty>,
    ) -> Ty {
        if let ExprKind::Field {
            base,
            name: FieldName::Named(n),
        } = &callee.kind
        {
            return self.method_call(e, base, n, args, expect);
        }
        let prev = self.callee_pos.replace(callee.id);
        let ct = self.expr(callee, None);
        self.callee_pos = prev;
        match self.infer.shallow(&ct) {
            Ty::Fn(params, ret, _) => {
                // gọi QUA GIÁ TRỊ hàm (tham số/biến/biểu thức kiểu `ƒ(…)`): hàm đích không còn thấy được ở đây, nên chữ ký của giá trị là
                // thứ duy nhất để nhận ra nguồn capability gốc (D28/D29). Đường dẫn tới hàm item/`Kiểu::hàm` đã được ghi ở chỗ phân giải đường dẫn.
                let named_item = matches!(&callee.kind, ExprKind::Path(p)
                    if matches!(self.env.res.uses.get(&p.id), Some(Res::Def(_) | Res::Assoc { .. })));
                if !named_item {
                    self.cap_uses.push(CapUse {
                        params: params.clone(),
                        ret: (*ret).clone(),
                        node: e.id,
                        span: e.span,
                    });
                }
                if params.len() != args.len() {
                    // `Vec::new()` kiểu Rust: hàm dựng của std cần Arena
                    // chỉ khi hàm thật sự đòi `&Arena`: người dùng có thể khai `Vec`/`HashMap` riêng
                    let takes_arena = params.iter().any(|p| {
                        matches!(p, Ty::Ref(_, inner) if matches!(&**inner, Ty::Adt(d, _)
                            if self.env.db.adts.get(d).and_then(|a| a.lang) == Some(Lang::Arena)))
                    });
                    let arena = if args.is_empty() && needs_arena(callee) && takes_arena {
                        "; bộ nhớ lấy từ Arena: `μar ≔ Arena::new(); μv ≔ Vec::new(&ar);`"
                    } else {
                        ""
                    };
                    self.err(
                        "E0301",
                        e.id,
                        e.span,
                        format!(
                            "hàm nhận {} đối số, gặp {}{arena}",
                            params.len(),
                            args.len()
                        ),
                    );
                    for a in args {
                        let _ = self.expr(a, None);
                    }
                    return *ret;
                }
                self.infer_from_result(&ret, expect);
                for (a, p) in args.iter().zip(&params) {
                    let p = self.poly_param(a, p);
                    self.expr_expect(a, &p);
                }
                *ret
            }
            Ty::Err => {
                for a in args {
                    let _ = self.expr(a, None);
                }
                Ty::Err
            }
            other => {
                let s = self.show(&other);
                self.err(
                    "E0301",
                    callee.id,
                    callee.span,
                    format!("`{s}` không phải hàm nên không gọi được"),
                );
                for a in args {
                    let _ = self.expr(a, None);
                }
                Ty::Err
            }
        }
    }

    /// `a < b` (và `>`, `≤`, `≥`) trên kiểu KHÔNG phải số/`char` (Kiểm kê GĐ1, ROADMAP 0c): hợp lệ khi kiểu (bỏ mọi lớp `&`) có
    /// `Ord::cmp` — ràng buộc `T: Ord` trong phạm vi hoặc `⊐ Ord for X`. Ghi điểm gọi `Ord::cmp` tại CHÍNH nút so sánh; M5 khai triển
    /// thành `Ord::cmp(&a, &b)` rồi so thẻ `Ordering` (backend không đổi). Phương thức `cmp` chọn được mà KHÔNG phải của `#lang(ord)`
    /// (vd phương thức riêng trùng tên) ⇒ `false` (người gọi báo E0301; không đoán).
    pub(crate) fn ord_compare(&mut self, e: &Expr, lt: &Ty) -> bool {
        let Some(ord) = self.lang(Lang::Ord) else {
            return false;
        };
        let mut base = self.infer.resolve(lt);
        while let Ty::Ref(_, inner) = base {
            base = *inner;
        }
        if base.has_infer() || matches!(base, Ty::Err) {
            return false;
        }
        let scope = self.scope.clone();
        let Ok(pick) = self
            .env
            .lookup_method(&mut self.infer, &base, "cmp", &scope)
        else {
            return false;
        };
        let is_ord = match &pick.res {
            MethodRes::TraitMethod { trait_def, .. } => *trait_def == ord,
            MethodRes::Impl { impl_node, .. } => self
                .env
                .db
                .impls
                .iter()
                .find(|i| i.node == *impl_node)
                .and_then(|i| i.trait_ref.as_ref())
                .is_some_and(|tr| tr.trait_def == ord),
        };
        if !is_ord || pick.derefs != 0 || pick.unsize || pick.self_kind != Some(SelfKind::Ref) {
            return false;
        }
        for (t, tr) in &pick.bounds {
            self.push_oblig(t.clone(), *tr, e.id, e.span);
        }
        self.record_pick(e.id, e.span, &pick);
        true
    }

    fn infer_from_result(&mut self, ret: &Ty, expect: Option<&Ty>) {
        if let Some(x) = expect {
            // gợi ý ngược từ kiểu mong đợi giúp suy ra tham số kiểu của kết quả (không bắt buộc)
            let r = self.infer.shallow(ret);
            if r.has_infer() && self.infer.probe(|inf| inf.unify(&r, x)) {
                self.infer.unify(&r, x);
            }
        }
    }

    fn method_call(
        &mut self,
        e: &Expr,
        base: &Expr,
        name: &Ident,
        args: &[Expr],
        expect: Option<&Ty>,
    ) -> Ty {
        let bt = self.expr(base, None);
        // người nhận đã hỏng vì một lỗi đã báo: không báo thêm "mơ hồ"/"không có phương thức"
        if matches!(self.infer.shallow(&bt), Ty::Err)
            && self
                .env
                .diags
                .iter()
                .any(|d| d.level == gt_diag::Level::Error)
        {
            for a in args {
                let _ = self.expr(a, None);
            }
            return Ty::Err;
        }
        let scope = self.scope.clone();
        let pick = match self
            .env
            .lookup_method(&mut self.infer, &bt, &name.name, &scope)
        {
            Ok(p) => p,
            Err(msg) => {
                let code = if msg.contains("chưa đủ thông tin") {
                    "E0301"
                } else {
                    "E0309"
                };
                let unmet = if code == "E0309" {
                    self.env
                        .unmet_impl_bound(&mut self.infer, &bt, &name.name, &scope)
                } else {
                    None
                };
                let msg = match unmet {
                    Some((ty, tr)) => {
                        let why = self.unmet_bound(&ty, tr);
                        format!("không gọi được `{}`: {why}", name.name)
                    }
                    None => self.name_receiver(msg, &bt, &name.name),
                };
                self.err(code, name.id, name.span, msg);
                for a in args {
                    let _ = self.expr(a, None);
                }
                return Ty::Err;
            }
        };
        // phương thức `&!self` cần người nhận có thể thay đổi (D5)
        if pick.self_kind == Some(SelfKind::RefMut) {
            self.vec_index_for_write(base);
            let recv = self.infer.resolve(&bt);
            let ok = match recv {
                // V4-02. FB-TYXR-1: `derefs == 0` thì chỗ bị mượn là chính `base` (`Self` là kiểu tham chiếu), không phải chỗ nó trỏ tới.
                Ty::Ref(..) if pick.derefs > 0 => {
                    Self::ref_chain_mut(&recv) && self.unique_path(base)
                }
                _ => !self.is_place(base) || self.place_mutable(base),
            };
            if !ok {
                let n = self.place_name(base);
                // qua `&T` thì thêm `μ` không đổi được gì: phải là `&!`
                let shared = match &recv {
                    Ty::Ref(..) if !Self::ref_chain_mut(&recv) => Some(self.show(&recv)),
                    _ => self.shared_ref_on_path(base),
                };
                if let Some(t) = shared {
                    let msg = format!(
                        "phương thức cần mượn duy nhất `&!self` nhưng `{n}` đi qua tham chiếu chỉ đọc `{t}` (D5): tham chiếu đó phải là `&!`"
                    );
                    self.err("E0308", base.id, base.span, msg);
                } else {
                    let msg = format!(
                        "phương thức cần mượn duy nhất `&!self` nhưng `{n}` bất biến (D5): khai báo bằng `μ`"
                    );
                    self.immutable_err(base, msg);
                }
            }
        }
        for (t, tr) in &pick.bounds {
            self.push_oblig(t.clone(), *tr, e.id, e.span);
        }
        self.record_pick(e.id, e.span, &pick);
        self.record_pick_site(e.id, &pick, true);
        let mut cap_ps = vec![pick.recv_self.clone()];
        cap_ps.extend(pick.params.iter().cloned());
        self.cap_uses.push(CapUse {
            params: cap_ps,
            ret: pick.ret.clone(),
            node: e.id,
            span: e.span,
        });
        if pick.params.len() != args.len() {
            self.err(
                "E0301",
                e.id,
                e.span,
                format!(
                    "phương thức `{}` nhận {} đối số, gặp {}",
                    name.name,
                    pick.params.len(),
                    args.len()
                ),
            );
            for a in args {
                let _ = self.expr(a, None);
            }
            return pick.ret;
        }
        self.infer_from_result(&pick.ret, expect);
        for (a, p) in args.iter().zip(&pick.params) {
            let p = self.poly_param(a, p);
            self.expr_expect(a, &p);
        }
        pick.ret
    }
}

/// Item của người dùng tên `Some`/`None`/`Ok`/`Err` che biến thể cùng tên của prelude: nói ra, vì lỗi hiện ở chỗ DÙNG chứ không ở chỗ khai.
pub(super) fn shadowed_variant_hint(name: &str) -> Option<String> {
    let owner = if matches!(name, "Some" | "None") {
        "Option"
    } else if matches!(name, "Ok" | "Err") {
        "Result"
    } else {
        return None;
    };
    Some(format!(
        "; khai báo tên `{name}` của bạn che `{owner}::{name}`: đổi tên nó, hoặc viết `{owner}::{name}`"
    ))
}

/// `Vec::new` / `HashMap::new` (kể cả viết `std::HashMap::new`).
fn needs_arena(callee: &Expr) -> bool {
    let ExprKind::Path(p) = &callee.kind else {
        return false;
    };
    let mut names = p.segments.iter().rev().map(|s| match &s.kind {
        gt_ast::SegmentKind::Name(n) => n.as_str(),
        _ => "",
    });
    names.next() == Some("new") && matches!(names.next(), Some("Vec" | "HashMap"))
}
