//! Kiểm hợp lệ của `⊐`: khớp trait (E0311), chồng lấn (E0311), `Copy` cho kiểu lang/trường không Copy (E0313/E0311).
use crate::collect::{AdtKind, Env, FnSigInfo, ImplDef, Lang};
use crate::infer::InferCtx;
use crate::traits::{fresh_args, subst_with};
use crate::ty::{ParamId, SELF_INDEX, Ty};
use gt_ast::SelfKind;

impl Env<'_> {
    pub(crate) fn validate_impls(&mut self) {
        let n = self.db.impls.len();
        for i in 0..n {
            self.validate_trait_impl(i);
        }
        for i in 0..n {
            for j in (i + 1)..n {
                self.check_overlap(i, j);
            }
        }
    }

    fn validate_trait_impl(&mut self, idx: usize) {
        let imp = self.db.impls[idx].clone();
        let Some(tr) = imp.trait_ref.clone() else {
            return;
        };
        let Some(td) = self.db.traits.get(&tr.trait_def).cloned() else {
            // db không nhất quán: không được bỏ qua kiểm impl (FAIL_OPEN_AUDIT R3) ⇒ lỗi nội bộ
            self.err(
                "E9901",
                imp.node,
                imp.span,
                "lỗi nội bộ: trait của `⊐ … for` không có trong cơ sở kiểu".to_string(),
            );
            return;
        };
        let node = imp.node;
        let tname = self.defs()[tr.trait_def.index()].path.clone();
        // Drop người dùng (ADR-C18 bước 1; trước đó chỉ lib/core — ADR-020 §9): luật hẹp để mọi drop có sẵn instance và gọi ngầm an toàn
        if self.db.lang.get(&Lang::Drop) == Some(&tr.trait_def) && !self.is_prelude(node.file()) {
            match self.user_drop_violation(&imp) {
                Some(why) => {
                    self.err("E0313", node, imp.span, format!("`⊐ Drop for …`: {why}"));
                    return;
                }
                None => {
                    if let (Ty::Adt(d, _), Some(m)) = (&imp.self_ty, imp.members.first()) {
                        self.db.user_drops.insert(*d, m.node);
                    }
                }
            }
        }
        // Send: trait tự động (M8), suy theo cấu trúc; không cho viết impl
        if td.lang == Some(Lang::Send) || td.lang == Some(Lang::Sync) {
            self.err(
                "E0313",
                node,
                imp.span,
                "`Send`/`Sync` là trait tự động suy theo cấu trúc kiểu: không được viết `⊐ Send for …`/`⊐ Sync for …`"
                    .to_string(),
            );
            return;
        }
        // V3-08: `AtomicInt` đóng dấu — `send.rs` coi `Atomic<T>: Send + Sync` vì `T` chỉ có thể là bool/số nguyên của prelude
        if td.lang == Some(Lang::AtomicInt) && !self.is_prelude(node.file()) {
            self.err(
                "E0313",
                node,
                imp.span,
                "`AtomicInt` là trait lang đóng dấu: chỉ prelude được viết `⊐ AtomicInt for …` (bool/số nguyên); người dùng không được thêm kiểu"
                    .to_string(),
            );
            return;
        }
        // Copy: không cho kiểu lang; mọi trường phải Copy
        if td.lang == Some(Lang::Copy) {
            self.validate_copy_impl(&imp, node);
        }
        if td.lang == Some(Lang::Eq) {
            self.validate_eq_impl(&imp, node);
        }
        for m in &imp.members {
            if !td.members.iter().any(|t| t.name == m.name) {
                self.err(
                    "E0311",
                    m.node,
                    m.span,
                    format!(
                        "`⊐ {tname}`: trait không có hàm `{}`{}",
                        m.name,
                        gt_diag::did_you_mean(&m.name, td.members.iter().map(|t| t.name.as_str()))
                    ),
                );
            }
        }
        for t in &td.members {
            match imp.members.iter().find(|m| m.name == t.name) {
                None if td.defaults.contains(&t.node) => {}
                None => {
                    self.err(
                        "E0311",
                        node,
                        imp.span,
                        format!("`⊐ {tname}` thiếu hàm `{}` của trait", t.name),
                    );
                }
                Some(m) => {
                    if !self.sig_matches(t, m, td.node, &imp.self_ty) {
                        let (want, got) = (self.render_sig(t), self.render_sig(m));
                        // `Self` của trait và kiểu đang cài in khác tên: so sau khi thế
                        let same = want.replace("Self", &imp.self_ty.render(self.defs())) == got;
                        let note = if same {
                            "; hai chữ ký khác nhau ở tham số kiểu hoặc ràng buộc của nó"
                        } else {
                            ""
                        };
                        self.err(
                            "E0311",
                            m.node,
                            m.span,
                            format!("hàm `{}` trong `⊐ {tname}` không khớp chữ ký của trait (trait khai `{want}`, nhận được `{got}`{note})", m.name),
                        );
                    } else if !self.regions_compatible(t.node, m) {
                        self.err(
                            "E0311",
                            m.node,
                            m.span,
                            format!("hàm `{}` trong `⊐ {tname}` hứa về lifetime ít hơn trait: region của kết quả phụ thuộc vào đầu vào khác với chữ ký của trait", m.name),
                        );
                    }
                }
            }
        }
    }

    /// Lý do `⊐ Drop for` của người dùng bị từ chối (ADR-C18), hoặc `None` nếu hợp lệ:
    /// (1) đích là struct/enum khai trong CÙNG tệp (luật mồ côi: không đổi hành vi drop của kiểu thư viện/kiểu lang);
    /// (2) không có tham số KIỂU ở kiểu lẫn impl (tham số vùng được): instance của `drop` luôn là một instance gốc, có sẵn ở bảng instance;
    /// (3) kiểu không `Copy` (chép bit rồi drop hai lần); (4) `drop` là `! ∅` và không có hợp đồng (gọi ngầm: không có điểm gọi để kiểm `⊳`).
    fn user_drop_violation(&self, imp: &ImplDef) -> Option<String> {
        let Ty::Adt(d, args) = &imp.self_ty else {
            return Some("chỉ cho struct/enum khai trong cùng tệp".to_string());
        };
        let Some(adt) = self.db.adts.get(d) else {
            // db không nhất quán: KHÔNG được coi là hợp lệ (fail-closed)
            return Some("lỗi nội bộ: ADT không có trong cơ sở kiểu".to_string());
        };
        let def = &self.defs()[d.index()];
        if adt.lang.is_some() || def.file != imp.node.file() {
            return Some(format!(
                "chỉ cho struct/enum khai trong CÙNG tệp với impl; `{}` thì không (ADR-C18)",
                def.path
            ));
        }
        if !adt.generics.is_empty() || !imp.generics.is_empty() || !args.is_empty() {
            return Some("kiểu có tham số KIỂU chưa được có Drop ở Giai đoạn 1 (tham số vùng `'a` thì được) — ADR-C18".to_string());
        }
        if self.db.is_copy_resolved(&imp.self_ty, &[]) {
            return Some("kiểu `Copy` không được có Drop (chép bit rồi drop hai lần)".to_string());
        }
        for m in &imp.members {
            if !m.effects.is_empty() {
                return Some(format!(
                    "`drop` phải là `! ∅` (được gọi ngầm ở mọi hàm, kể cả hàm `! ∅`); đổi `! {{{}}}` thành `! ∅` và bỏ phần cần hiệu ứng đó khỏi `drop`",
                    m.effects.join(", ")
                ));
            }
            if m.has_contracts {
                return Some("`drop` không được có hợp đồng `⊳`/`⊲` (được gọi ngầm: không có điểm gọi để kiểm)".to_string());
            }
        }
        None
    }

    /// Chữ ký REGION của impl không được hứa ít hơn trait (ADR-023 §4): với mỗi vị trí kết quả, tập đầu vào mà region của nó
    /// ràng buộc theo impl phải là tập con của tập theo trait (người gọi qua trait tin chữ ký trait). Không tính vị trí của `Self`.
    fn regions_compatible(&self, trait_member: gt_ast::NodeId, m: &FnSigInfo) -> bool {
        use crate::region::RegionRef;
        let (Some(ts), Some(is)) = (
            self.region_sigs.get(&trait_member),
            self.region_sigs.get(&m.node),
        ) else {
            // thiếu chữ ký region: KHÔNG coi là tương thích (fail-closed; collect luôn ghi cho mọi hàm/thành viên)
            return false;
        };
        // FB-TRAITLT-4: dưới đây so các vị trí KHÔNG thuộc `Self` theo số thứ tự, nên `Self` phải đứng đúng chỗ như ở trait. `Self` không mang lifetime
        // thì không có gì để lệch: impl được ghi tên kiểu thay cho `Self`.
        if is.self_lts > 0 && ts.self_at != is.self_at {
            return false;
        }
        let flat = |s: &crate::region::RegionSig| -> Vec<RegionRef> {
            s.inputs
                .iter()
                .zip(&s.input_self)
                .flat_map(|(rs, fs)| {
                    rs.iter()
                        .zip(fs)
                        .filter(|(_, f)| !**f)
                        .map(|(r, _)| r.clone())
                })
                .collect()
        };
        let outs = |s: &crate::region::RegionSig| -> Vec<RegionRef> {
            s.output
                .iter()
                .zip(&s.output_self)
                .filter(|(_, f)| !**f)
                .map(|(r, _)| r.clone())
                .collect()
        };
        let (ti, ii, to, io) = (flat(ts), flat(is), outs(ts), outs(is));
        if ti.len() != ii.len() || to.len() != io.len() {
            return false;
        }
        // V3-05 (a): lifetime của `Self` (khai ở impl) không được xuất hiện ở tham số đầu vào KHÁC `Self` — trait hứa các đầu vào độc lập với `Self`.
        let self_regions: Vec<&RegionRef> = is
            .inputs
            .iter()
            .zip(&is.input_self)
            .flat_map(|(rs, fs)| rs.iter().zip(fs).filter(|(_, f)| **f).map(|(r, _)| r))
            .collect();
        // FB-TRAITLT-2: Self có thể chỉ ở kết quả. Chỉ vùng ẩn hoặc khai ở
        // chính phương thức mới độc lập với đầu đề impl.
        for (region, promised) in ii.iter().zip(&ti) {
            let independent = match region {
                RegionRef::Anon(_) => true,
                RegionRef::Named(name) => is.declared.contains(name),
                // bên gọi qua trait đã phải chứng minh 'static ở đúng vị trí này
                RegionRef::Static => *promised == RegionRef::Static,
            };
            if !independent {
                return false;
            }
        }
        // V3-05 (b): impl không được đồng nhất hai vị trí đầu vào mà trait để độc lập, cũng không đòi `'static` ở nơi trait không đòi.
        for i in 0..ii.len() {
            if ii[i] == RegionRef::Static && ti[i] != RegionRef::Static {
                return false;
            }
            for j in (i + 1)..ii.len() {
                if ii[i] == ii[j] && ii[i] != RegionRef::Static && ti[i] != ti[j] {
                    return false;
                }
            }
        }
        let rel = |ins: &[RegionRef], o: &RegionRef| -> Option<Vec<usize>> {
            if *o == RegionRef::Static {
                return None;
            }
            Some(
                ins.iter()
                    .enumerate()
                    .filter(|(_, r)| *r == o)
                    .map(|(i, _)| i)
                    .collect(),
            )
        };
        // V4-01 R2: vị trí kết quả BẤT BIẾN (của trait hoặc impl; thiếu cờ ⇒ coi là bất biến, fail-closed), cùng bộ lọc `Self` như `outs`
        let outs_inv = |s: &crate::region::RegionSig| -> Vec<bool> {
            let all = s.output_inv.len() == s.output.len();
            s.output
                .iter()
                .zip(&s.output_self)
                .enumerate()
                .filter(|(_, (_, f))| !**f)
                .map(|(k, _)| !all || s.output_inv[k])
                .collect()
        };
        let (inv_t, inv_i) = (outs_inv(ts), outs_inv(is));
        // V4-01 R1: các vị trí đầu vào (chỉ số trong `ti`/`ii`) là khoản mượn BAO NGOÀI một chỗ kiểu `Self` (`&self`, `&!self`, `x: &Self`).
        // FB-TRAITLT-3: chỉ các `&` ngoài cùng của tham số mới bao mọi thứ sau nó; `(&'a i32, Self)`, `W<'a, Self>` thì `'a` đứng CẠNH `Self`.
        // Khoản mượn nằm sâu hơn (`(Self, &'a Self)`) bị bỏ qua: từ chối thừa, không nhận nhầm.
        let own = match m.self_kind {
            None => None,
            Some(gt_ast::SelfKind::Value) => Some(0),
            Some(_) => Some(1),
        };
        let outer_refs = |mut t: &Ty| {
            let mut n = 0usize;
            while let Ty::Ref(_, x) = t {
                n += 1;
                t = x;
            }
            n
        };
        let outer: Vec<usize> = own
            .into_iter()
            .chain(m.params.iter().map(outer_refs))
            .collect();
        if outer.len() != is.inputs.len() {
            return false;
        }
        let mut self_borrow: Vec<usize> = Vec::new();
        let mut flat_i = 0usize;
        for ((rs, fs), outer) in is.inputs.iter().zip(&is.input_self).zip(outer) {
            let first_self = fs.iter().position(|f| *f);
            for (k, _) in rs.iter().enumerate().filter(|(k, _)| !fs[*k]) {
                if k < outer && first_self.is_some_and(|f0| k < f0) {
                    self_borrow.push(flat_i);
                }
                flat_i += 1;
            }
        }
        (0..to.len()).all(|j| {
            let (a, b) = (&to[j], &io[j]);
            let inv =
                inv_t.get(j).copied().unwrap_or(true) || inv_i.get(j).copied().unwrap_or(true);
            let ra = rel(&ti, a);
            // V4-01a: region kết quả của impl là region CỦA `Self` (`'s`): chỉ hợp lệ khi trait gắn kết quả với khoản mượn của `Self`
            // (`'s: 'mượn`) và vị trí hiệp biến; `self` theo giá trị / đầu vào độc lập ⇒ `'s` không bảo đảm sống đủ lâu.
            if *b != RegionRef::Static && self_regions.contains(&b) {
                return !inv
                    && ra
                        .as_ref()
                        .is_some_and(|rt| rt.iter().any(|x| self_borrow.contains(x)));
            }
            match (ra, rel(&ii, b)) {
                (None, None) => true,
                // V4-01b: impl nới `'static` ở nơi trait ràng buộc — chỉ an toàn ở vị trí hiệp biến
                (Some(_), None) => !inv,
                (None, Some(_)) => false,
                // Ngoài nhánh Self ở trên, vùng khác static phải có nguồn ở đầu vào.
                // Vùng đầu đề impl có thể vắng mặt ở mọi tham số, khiến all đúng rỗng.
                (Some(_), Some(ri)) if ri.is_empty() => false,
                (Some(rt), Some(ri)) => {
                    if inv {
                        ri == rt
                    } else {
                        ri.iter().all(|x| rt.contains(x))
                    }
                }
            }
        })
    }

    fn render_sig(&self, m: &FnSigInfo) -> String {
        let receiver = m.self_kind.map(|k| match k {
            SelfKind::Value => "self".to_string(),
            SelfKind::Ref => "&self".to_string(),
            SelfKind::RefMut => "&!self".to_string(),
        });
        let ps: Vec<String> = receiver
            .into_iter()
            .chain(m.params.iter().map(|p| p.render(self.defs())))
            .collect();
        format!(
            "ƒ {}({}) → {}",
            m.name,
            ps.join(", "),
            m.ret.render(self.defs())
        )
    }

    /// Chữ ký thành viên impl khớp chữ ký trait (Self := kiểu impl; tham số generics của hàm thế theo thứ tự).
    fn sig_matches(
        &self,
        t: &FnSigInfo,
        m: &FnSigInfo,
        trait_node: gt_ast::NodeId,
        self_ty: &Ty,
    ) -> bool {
        if t.self_kind != m.self_kind
            || t.params.len() != m.params.len()
            || t.generics.len() != m.generics.len()
        {
            return false;
        }
        // V3-04: người gọi qua trait chỉ thoả ràng buộc của TRAIT ⇒ impl không được đòi thêm ràng buộc nào trên tham số kiểu của phương thức
        // (bao gồm `Copy`/`Send`/`Sync`); tập ràng buộc của impl phải là tập con của trait (fail-closed: không xét siêu trait).
        let bounds_ok = t.generics.iter().zip(&m.generics).all(|(tg, mg)| {
            mg.bounds
                .iter()
                .all(|mb| tg.bounds.iter().any(|tb| tb.trait_def == mb.trait_def))
        });
        if !bounds_ok {
            return false;
        }
        let map = |ty: &Ty| -> Ty {
            let s = Self::subst_self(ty, trait_node, self_ty);
            s.subst(&|p| {
                t.generics
                    .iter()
                    .position(|g| g.id == p)
                    .map(|i| Ty::Param(m.generics[i].id))
            })
        };
        t.params.iter().zip(&m.params).all(|(a, b)| map(a) == *b) && map(&t.ret) == m.ret
    }

    fn validate_copy_impl(&mut self, imp: &ImplDef, node: gt_ast::NodeId) {
        let Ty::Adt(d, self_args) = &imp.self_ty else {
            if !matches!(imp.self_ty, Ty::Err) {
                self.err(
                    "E0311",
                    node,
                    imp.span,
                    "`⊐ Copy for` chỉ áp dụng cho struct/enum do người dùng định nghĩa".to_string(),
                );
            }
            return;
        };
        let Some(adt) = self.db.adts.get(d).cloned() else {
            // db không nhất quán: KHÔNG được bỏ qua kiểm trường (FAIL_OPEN_AUDIT R3) ⇒ lỗi nội bộ
            self.err(
                "E9901",
                node,
                imp.span,
                "lỗi nội bộ: ADT của `⊐ Copy for` không có trong cơ sở kiểu".to_string(),
            );
            return;
        };
        if matches!(
            adt.lang,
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
        ) || self.prelude_adt_foreign_impl(*d, node)
            || self.db.has_drop_impl(&imp.self_ty)
        {
            let name = self.defs()[d.index()].path.clone();
            self.err(
                "E0313",
                node,
                imp.span,
                format!("không thể `⊐ Copy for {name}`: kiểu capability/secret không bao giờ Copy (D13, D28)"),
            );
            return;
        }
        let tys: Vec<Ty> = match &adt.kind {
            AdtKind::Struct(fs) => fs.iter().map(|f| f.ty.clone()).collect(),
            AdtKind::Enum(vs) => vs.iter().flat_map(|v| v.fields.clone()).collect(),
        };
        // Thay tham số của ADT bằng đối số thật của `self_ty` và kiểm Copy dưới các ràng buộc của chính impl.
        let scope = crate::traits::scope_bounds(&imp.generics.iter().collect::<Vec<_>>());
        let mut infer = InferCtx::new();
        for t in tys {
            let ft = subst_with(&t, &adt.generics, self_args);
            if !self.is_copy_ignoring_self(&mut infer, &ft, *d, &scope) {
                let s = ft.render(self.defs());
                self.err(
                    "E0311",
                    node,
                    imp.span,
                    format!("`⊐ Copy` không hợp lệ: trường kiểu `{s}` không phải Copy (tham số kiểu cần ràng buộc `T: Copy` trên impl)"),
                );
                return;
            }
        }
    }

    /// V3-13: `⊐ Copy/Eq for X` do NGƯỜI DÙNG viết cho kiểu khai trong prelude (`Buf`, `File`, …): kiểu tài nguyên/đục của thư viện không
    /// được gán Copy/Eq từ ngoài (luật mồ côi, như `Drop`).
    fn prelude_adt_foreign_impl(&self, d: gt_resolve::DefId, node: gt_ast::NodeId) -> bool {
        !self.is_prelude(node.file()) && self.is_prelude(self.defs()[d.index()].file)
    }

    /// `⊐ Eq for X` (Kiểm kê GĐ1 2026-11-30): X là struct/enum không phải kiểu lang capability/secret/bộ nhớ (E0313); MỌI trường của mọi
    /// biến thể so được theo cấu trúc dưới ràng buộc của impl (E0311). Chính X ở trường bị coi là so được (kiểu đệ quy đã bị E0301 chặn).
    fn validate_eq_impl(&mut self, imp: &ImplDef, node: gt_ast::NodeId) {
        let Ty::Adt(d, self_args) = &imp.self_ty else {
            if !matches!(imp.self_ty, Ty::Err) {
                self.err(
                    "E0311",
                    node,
                    imp.span,
                    "`⊐ Eq for` chỉ áp dụng cho struct/enum (tuple, số nguyên, `bool`, `char`, `&str` tự so được)".to_string(),
                );
            }
            return;
        };
        let Some(adt) = self.db.adts.get(d).cloned() else {
            self.err(
                "E9901",
                node,
                imp.span,
                "lỗi nội bộ: ADT của `⊐ Eq for` không có trong cơ sở kiểu".to_string(),
            );
            return;
        };
        if matches!(
            adt.lang,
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
        ) || self.prelude_adt_foreign_impl(*d, node)
        {
            let name = self.defs()[d.index()].path.clone();
            self.err(
                "E0313",
                node,
                imp.span,
                format!("không thể `⊐ Eq for {name}`: kiểu secret/capability/bộ nhớ không so bằng theo cấu trúc (D13, D28)"),
            );
            return;
        }
        let tys: Vec<Ty> = match &adt.kind {
            AdtKind::Struct(fs) => fs.iter().map(|f| f.ty.clone()).collect(),
            AdtKind::Enum(vs) => vs.iter().flat_map(|v| v.fields.clone()).collect(),
        };
        let scope = crate::traits::scope_bounds(&imp.generics.iter().collect::<Vec<_>>());
        let mut infer = InferCtx::new();
        for t in tys {
            let ft = subst_with(&t, &adt.generics, self_args);
            let ok = matches!(&ft, Ty::Adt(x, _) if x == d)
                || self.db.eq_able(&mut infer, &ft, &scope, 0);
            if !ok {
                let s = ft.render(self.defs());
                self.err(
                    "E0311",
                    node,
                    imp.span,
                    format!("`⊐ Eq` không hợp lệ: trường kiểu `{s}` không so bằng được theo cấu trúc (số thực, tham chiếu khác `&str`, lát/mảng, kiểu lang; tham số kiểu cần `T: Eq` trên impl). `Ord` không đòi `Eq`: chỉ để sắp xếp thì bỏ dòng `⊐ Eq`"),
                );
                return;
            }
        }
    }

    /// `is_copy` nhưng coi chính ADT đang xét là Copy (tránh vòng tự tham chiếu).
    fn is_copy_ignoring_self(
        &self,
        infer: &mut InferCtx,
        ty: &Ty,
        own: gt_resolve::DefId,
        scope: &[crate::traits::Bound],
    ) -> bool {
        if matches!(ty, Ty::Adt(d, _) if *d == own) {
            return true;
        }
        self.db.is_copy(infer, ty, scope, 0)
    }

    /// Hai impl chồng lấn: cùng trait mà đầu đề hợp nhất được; hoặc cùng kiểu (inherent) và trùng tên thành viên.
    fn check_overlap(&mut self, i: usize, j: usize) {
        // so trait TRƯỚC khi chép: hàm này chạy cho mọi cặp impl
        let same_trait = match (&self.db.impls[i].trait_ref, &self.db.impls[j].trait_ref) {
            (Some(x), Some(y)) => x.trait_def == y.trait_def,
            (None, None) => true,
            _ => false,
        };
        // đầu đề không phải kiểu đã bị báo; `Ty::Err` hợp nhất với mọi thứ nên sẽ "chồng lấn" cả impl của prelude
        if !same_trait
            || matches!(self.db.impls[i].self_ty, Ty::Err)
            || matches!(self.db.impls[j].self_ty, Ty::Err)
        {
            return;
        }
        // hai ADT khác nhau không bao giờ khớp: khỏi chép và hợp nhất (mọi cặp impl đều đi qua đây)
        if let (Ty::Adt(x, _), Ty::Adt(y, _)) =
            (&self.db.impls[i].self_ty, &self.db.impls[j].self_ty)
            && x != y
        {
            return;
        }
        let (a, b) = (self.db.impls[i].clone(), self.db.impls[j].clone());
        let mut infer = InferCtx::new();
        let (ga, gb) = (
            fresh_args(&mut infer, &a.generics),
            fresh_args(&mut infer, &b.generics),
        );
        let (ta, tb) = (
            subst_with(&a.self_ty, &a.generics, &ga),
            subst_with(&b.self_ty, &b.generics, &gb),
        );
        if !infer.unify(&ta, &tb) {
            return;
        }
        if a.trait_ref.is_none() {
            let shared: Vec<&str> = a
                .members
                .iter()
                .filter(|m| b.members.iter().any(|n| n.name == m.name))
                .map(|m| m.name.as_str())
                .collect();
            if shared.is_empty() {
                return;
            }
            self.err(
                "E0311",
                b.node,
                b.span,
                format!(
                    "hai `⊐` cho cùng một kiểu trùng hàm `{}`",
                    shared.join(", ")
                ),
            );
        } else {
            let tn = self.defs()[a.trait_ref.as_ref().map_or(0, |t| t.trait_def.index())]
                .path
                .clone();
            self.err(
                "E0311",
                b.node,
                b.span,
                format!("hai `⊐ {tn} for …` chồng lấn: cùng một kiểu có thể khớp cả hai"),
            );
        }
    }
}

impl Env<'_> {
    pub(crate) fn validate_contracts(&mut self) {
        // ADR-P2-19: thân mặc định chưa được mang `⊳`/`⊲` (gọi qua trait không có điểm gọi để kiểm)
        let bad: Vec<_> = self
            .db
            .traits
            .values()
            .flat_map(|td| {
                td.members
                    .iter()
                    .filter(|m| m.has_contracts && td.defaults.contains(&m.node))
                    .map(|m| (m.node, m.span, m.name.clone()))
            })
            .collect();
        for (node, span, name) in bad {
            self.err(
                "E0311",
                node,
                span,
                format!("hàm mặc định `{name}` của trait chưa được có hợp đồng `⊳`/`⊲`"),
            );
        }
        // FB-FNTRAIT-1 được kiểm trên thân của IMPL; impl thừa kế thân mặc định không có thân để kiểm ⇒ cấm từ phía trait (fail-closed)
        let fn_self: Vec<_> = self
            .db
            .traits
            .values()
            .flat_map(|td| {
                let me = ParamId {
                    owner: td.node,
                    index: SELF_INDEX,
                };
                td.members
                    .iter()
                    .filter(move |m| {
                        td.defaults.contains(&m.node)
                            && (m.params.iter().any(|t| t.fn_type_mentions(me))
                                || m.ret.fn_type_mentions(me))
                    })
                    .map(|m| (m.node, m.span, m.name.clone()))
            })
            .collect();
        for (node, span, name) in fn_self {
            self.err(
                "E0311",
                node,
                span,
                format!("hàm mặc định `{name}` chưa được nhận kiểu hàm nhắc tới `Self` (bỏ thân mặc định, viết trong từng `⊐`)"),
            );
        }
        for idx in 0..self.db.impls.len() {
            let imp = &self.db.impls[idx];
            let Some(tr) = &imp.trait_ref else { continue };
            let Some(td) = self.db.traits.get(&tr.trait_def) else {
                continue;
            };
            let mut errors = Vec::new();
            for t in td.members.iter().filter(|t| t.has_contracts) {
                let Some(m) = imp.members.iter().find(|m| m.name == t.name) else {
                    continue;
                };
                let unsupported = std::cell::Cell::new(None);
                if self.sig_matches(t, m, td.node, &imp.self_ty)
                    && !self.contracts_match(imp, &unsupported, t.node, m.node)
                {
                    let why = match unsupported.get() {
                        Some(form) => format!("chưa đối chiếu được dạng {form}"),
                        None => "điều kiện ⊳, ⊲ phải trùng thứ tự, cấu trúc và đích phân giải"
                            .to_string(),
                    };
                    errors.push((m.node, m.span, format!("hợp đồng của `{}`: {why}", t.name)));
                }
            }
            for (node, span, msg) in errors {
                self.err("E0901", node, span, msg);
            }
        }
    }

    fn contracts_match(
        &self,
        imp: &ImplDef,
        unsupported: &std::cell::Cell<Option<&'static str>>,
        left: gt_ast::NodeId,
        right: gt_ast::NodeId,
    ) -> bool {
        use gt_ast::{ContractKind, ParamKind};
        let (Some(a), Some(b)) = (self.signatures.get(&left), self.signatures.get(&right)) else {
            return false;
        };
        let mut locals = std::collections::BTreeMap::new();
        for (x, y) in a.params.iter().zip(&b.params) {
            match (&x.kind, &y.kind) {
                (ParamKind::SelfParam(_), ParamKind::SelfParam(_)) => (),
                (ParamKind::Named { name: x, .. }, ParamKind::Named { name: y, .. }) => {
                    let (Some(&u), Some(&v)) =
                        (self.res.decls.get(&x.id), self.res.decls.get(&y.id))
                    else {
                        return false;
                    };
                    locals.insert(u, v);
                }
                _ => return false,
            }
        }
        let relevant = |c: &&gt_ast::Contract| c.kind != ContractKind::Variant;
        let mut actual = b.contracts.iter().filter(relevant);
        let mut seen = false;
        for x in a.contracts.iter().filter(relevant) {
            let Some(y) = actual.next() else { return false };
            if x.kind != y.kind {
                return false;
            }
            if x.kind == ContractKind::Post {
                let (Some(&u), Some(&v)) = (self.res.decls.get(&x.id), self.res.decls.get(&y.id))
                else {
                    return false;
                };
                locals.insert(u, v);
            }
            if !self.same_contract_expr(imp, unsupported, &x.expr, &y.expr, &locals) {
                return false;
            }
            seen = true;
        }
        seen && actual.next().is_none()
    }

    // Chỉ nhận các dạng chứng minh được cùng cấu trúc và đích phân giải.
    fn same_contract_expr(
        &self,
        imp: &ImplDef,
        unsupported: &std::cell::Cell<Option<&'static str>>,
        a: &gt_ast::Expr,
        b: &gt_ast::Expr,
        locals: &std::collections::BTreeMap<gt_resolve::LocalId, gt_resolve::LocalId>,
    ) -> bool {
        use gt_ast::{ExprKind::*, FieldName};
        use gt_resolve::Res;
        let same = |x: &gt_ast::Expr, y: &gt_ast::Expr| {
            self.same_contract_expr(imp, unsupported, x, y, locals)
        };
        match (&a.kind, &b.kind) {
            (Lit(x), Lit(y)) => x.negative == y.negative && x.kind == y.kind,
            (Path(x), Path(y)) => match (self.res.uses.get(&x.id), self.res.uses.get(&y.id)) {
                (Some(Res::Local(u)), Some(Res::Local(v))) => locals.get(u) == Some(v),
                (Some(Res::SelfValue), Some(Res::SelfValue)) => true,
                (Some(Res::Def(u)), Some(Res::Def(v))) => u == v,
                _ => false,
            },
            (Unary { op, operand }, Unary { op: o, operand: e }) => op == o && same(operand, e),
            (
                Binary { op, lhs, rhs },
                Binary {
                    op: o,
                    lhs: x,
                    rhs: y,
                },
            ) => op == o && same(lhs, x) && same(rhs, y),
            (Index { base, index }, Index { base: x, index: y }) => same(base, x) && same(index, y),
            (Field { base, name }, Field { base: x, name: y }) => {
                same(base, x)
                    && match (name, y) {
                        (FieldName::Named(i), FieldName::Named(j)) => i.name == j.name,
                        (FieldName::Index(i), FieldName::Index(j)) => i.value == j.value,
                        _ => false,
                    }
            }
            (Call { callee, args }, Call { callee: x, args: y }) => {
                // Chữ ký trait không có thân. Với self, đích phải là thành viên
                // của chính trait ấy, được chọn trong chính impl đang kiểm.
                if let Field {
                    base,
                    name: FieldName::Named(id),
                } = &callee.kind
                {
                    if !matches!(&base.kind, Path(p) if matches!(self.res.uses.get(&p.id),Some(Res::SelfValue)))
                    {
                        unsupported.set(Some("phương thức trên biểu thức khác self"));
                        return false;
                    }
                    let Some(crate::traits::MethodRes::Impl {
                        impl_node, member, ..
                    }) = self.out_methods.get(&b.id)
                    else {
                        return false;
                    };
                    if *impl_node != imp.node
                        || !imp.members.get(*member).is_some_and(|m| m.name == id.name)
                        || !imp
                            .trait_ref
                            .as_ref()
                            .and_then(|tr| self.db.traits.get(&tr.trait_def))
                            .is_some_and(|td| {
                                td.members
                                    .iter()
                                    .any(|m| m.name == id.name && m.self_kind.is_some())
                            })
                    {
                        return false;
                    }
                }
                same(callee, x)
                    && args.len() == y.len()
                    && args.iter().zip(y).all(|(u, v)| same(u, v))
            }
            (Cast { expr, ty }, Cast { expr: x, ty: y }) => match (&ty.kind, &y.kind) {
                (gt_ast::TypeKind::Prim(u), gt_ast::TypeKind::Prim(v)) => u == v && same(expr, x),
                _ => {
                    unsupported.set(Some("Cast ngoài kiểu nguyên thủy"));
                    false
                }
            },
            (
                Range {
                    start,
                    end,
                    inclusive,
                },
                Range {
                    start: l,
                    end: r,
                    inclusive: i,
                },
            ) => {
                let endpoint =
                    |u: &Option<Box<gt_ast::Expr>>, v: &Option<Box<gt_ast::Expr>>| match (u, v) {
                        (Some(x), Some(y)) => same(x, y),
                        (None, None) => true,
                        _ => false,
                    };
                inclusive == i && endpoint(start, l) && endpoint(end, r)
            }
            (
                Quantifier {
                    kind,
                    var,
                    domain,
                    body,
                },
                Quantifier {
                    kind: k,
                    var: v,
                    domain: d,
                    body: e,
                },
            ) => {
                if kind != k || !same(domain, d) {
                    return false;
                }
                let (Some(&u), Some(&w)) = (self.res.decls.get(&var.id), self.res.decls.get(&v.id))
                else {
                    return false;
                };
                let mut nested = locals.clone();
                nested.insert(u, w);
                self.same_contract_expr(imp, unsupported, body, e, &nested)
            }
            (
                Lit(_)
                | Path(_)
                | Unary { .. }
                | Binary { .. }
                | Index { .. }
                | Field { .. }
                | Call { .. }
                | Cast { .. }
                | Range { .. }
                | Quantifier { .. },
                _,
            ) => false,
            (Try(_), _) => {
                unsupported.set(Some("Try"));
                false
            }
            (Tuple(_), _) => {
                unsupported.set(Some("Tuple"));
                false
            }
            (Array(_), _) => {
                unsupported.set(Some("Array"));
                false
            }
            (ArrayRepeat { .. }, _) => {
                unsupported.set(Some("ArrayRepeat"));
                false
            }
            (StructLit { .. }, _) => {
                unsupported.set(Some("StructLit"));
                false
            }
            (Block(_), _) => {
                unsupported.set(Some("Block"));
                false
            }
            (If { .. }, _) => {
                unsupported.set(Some("If"));
                false
            }
            (Match { .. }, _) => {
                unsupported.set(Some("Match"));
                false
            }
            (Loop(_), _) => {
                unsupported.set(Some("Loop"));
                false
            }
            (Unsafe { .. }, _) => {
                unsupported.set(Some("Unsafe"));
                false
            }
        }
    }
}
