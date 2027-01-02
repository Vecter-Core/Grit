//! Kiểu hoá biểu thức.
use super::*;
use crate::collect::AdtKind;
use crate::infer::VarKind;
use crate::traits::subst_with;
use crate::ty::FloatTy;

impl<'e, 'a> Checker<'e, 'a> {
    /// Kiểm `e` và ép sang `target` (điểm ép kiểu).
    pub(crate) fn expr_expect(&mut self, e: &Expr, target: &Ty) {
        let t = self.expr(e, Some(target));
        if self.try_unsize(&t, target, e.id) {
            return;
        }
        self.coerce(&t, target, e.id, e.span, e.span.end);
    }

    pub(crate) fn expr(&mut self, e: &Expr, expect: Option<&Ty>) -> Ty {
        let mut t = self.expr_inner(e, expect);
        // kiểu lưu dạng cây (không chia sẻ nút): `(a, a)` lặp nhiều dòng tăng 2^n và làm compiler cạn bộ nhớ. Chặn ở biểu thức ĐẦU TIÊN
        // vượt trần; trả `Err` nên các dòng sau không báo lại.
        if self
            .infer
            .resolved_nodes_within(&t, crate::mono::MAX_INSTANCE_NODES, &mut self.size_memo)
            .is_none()
        {
            // kiểu `Err` vẫn lớn dần qua `(x, x)`, nên chỉ báo lần đầu; các lỗi không suy ra được kiểu sau đó chỉ là hệ quả
            if !std::mem::replace(&mut self.size_reported, true) {
                self.unresolved_reported = true;
                self.err(
                    "E0312",
                    e.id,
                    e.span,
                    format!(
                        "kiểu của biểu thức này quá {} nút",
                        crate::mono::MAX_INSTANCE_NODES
                    ),
                );
            }
            t = Ty::Err;
        }
        self.types.insert(e.id, t.clone());
        self.expr_spans.insert(e.id, e.span);
        t
    }

    pub(super) fn is_numeric(&self, t: &Ty) -> bool {
        match self.infer.shallow(t) {
            Ty::Int(_) | Ty::Float(_) => true,
            Ty::Infer(i) => matches!(self.infer.kind_of(i), VarKind::Int | VarKind::Float),
            _ => false,
        }
    }

    fn is_int(&self, t: &Ty) -> bool {
        match self.infer.shallow(t) {
            Ty::Int(_) => true,
            Ty::Infer(i) => self.infer.kind_of(i) == VarKind::Int,
            _ => false,
        }
    }

    pub(super) fn is_float(&self, t: &Ty) -> bool {
        match self.infer.shallow(t) {
            Ty::Float(_) => true,
            Ty::Infer(i) => self.infer.kind_of(i) == VarKind::Float,
            _ => false,
        }
    }

    fn expr_inner(&mut self, e: &Expr, expect: Option<&Ty>) -> Ty {
        match &e.kind {
            ExprKind::Lit(l) => self.lit(l),
            ExprKind::Path(p) => self.path_value(e, p, expect),
            ExprKind::Unary { op, operand } => self.unary(e, *op, operand, expect),
            ExprKind::Binary { op, lhs, rhs } => {
                self.binaries.insert((e.span.start, e.span.end));
                self.binary(e, *op, lhs, rhs, expect)
            }
            ExprKind::Cast { expr, ty } => self.cast(e, expr, ty),
            ExprKind::Call { callee, args } => self.call(e, callee, args, expect),
            ExprKind::Field { base, name } => self.field(e, base, name),
            ExprKind::Try(inner) => self.try_expr(e, inner),
            ExprKind::Index { base, index } => self.index(e, base, index),
            ExprKind::Range {
                start,
                end,
                inclusive,
            } => self.range(e, start.as_deref(), end.as_deref(), *inclusive),
            ExprKind::Tuple(v) => {
                let hints: Vec<Option<Ty>> = match expect.map(|t| self.infer.shallow(t)) {
                    Some(Ty::Tuple(h)) if h.len() == v.len() => h.into_iter().map(Some).collect(),
                    _ => vec![None; v.len()],
                };
                Ty::Tuple(
                    v.iter()
                        .zip(hints)
                        .map(|(x, h)| self.expr(x, h.as_ref()))
                        .collect(),
                )
            }
            ExprKind::Array(v) => {
                let elem = match expect.map(|t| self.infer.shallow(t)) {
                    Some(Ty::Array(t, _)) => *t,
                    _ => self.fresh(),
                };
                for x in v {
                    self.expr_expect(x, &elem);
                }
                Ty::Array(Box::new(elem), v.len() as u64)
            }
            ExprKind::ArrayRepeat { value, len } => {
                let hint = match expect.map(|t| self.infer.shallow(t)) {
                    Some(Ty::Array(t, _)) => Some(*t),
                    _ => None,
                };
                let vt = self.expr(value, hint.as_ref());
                match self.env.eval_usize(len) {
                    Some(n) => {
                        if n != 1 {
                            self.repeat_deferred
                                .push((value.id, value.span, vt.clone()));
                        }
                        Ty::Array(Box::new(vt), n)
                    }
                    None => {
                        self.err(
                            "E0301",
                            len.id,
                            len.span,
                            "độ dài mảng phải là hằng `usize` xác định lúc biên dịch".to_string(),
                        );
                        Ty::Err
                    }
                }
            }
            ExprKind::StructLit { path, fields } => self.struct_lit(e, path, fields, expect),
            ExprKind::Block(b) => self.block(b, expect),
            ExprKind::If {
                cond,
                then_block,
                else_branch,
            } => self.if_expr(cond, then_block, else_branch.as_deref(), expect),
            ExprKind::Match { scrutinee, arms } => self.match_expr(e, scrutinee, arms, expect),
            ExprKind::Loop(l) => self.loop_expr(l),
            ExprKind::Unsafe { proofs, body } => {
                for p in proofs {
                    self.expr_expect(p, &Ty::Bool);
                }
                self.in_unsafe += 1;
                let t = self.block(body, expect);
                self.in_unsafe -= 1;
                t
            }
            ExprKind::Quantifier {
                var, domain, body, ..
            } => {
                if self.in_contract == 0 {
                    self.err(
                        "E0316",
                        e.id,
                        e.span,
                        "lượng từ `∀`/`∃` chỉ hợp lệ trong hợp đồng (`⊳ ⊲ ↓ ⋈`), không dùng trong biểu thức thường".to_string(),
                    );
                }
                let dt = self.expr(domain, None);
                let elem = self.range_elem(&dt, domain.id, domain.span);
                self.declare_local(var, elem, false);
                self.expr_expect(body, &Ty::Bool);
                Ty::Bool
            }
        }
    }

    // ---------------- literal ----------------

    fn lit(&mut self, l: &Lit) -> Ty {
        match &l.kind {
            LitKind::Bool(_) => Ty::Bool,
            LitKind::Char(_) => Ty::Char,
            LitKind::Str(_) => Ty::Ref(false, Box::new(Ty::Str)),
            LitKind::Float(s) => {
                if s.ends_with("f32") {
                    self.err(
                        "E0319",
                        l.id,
                        l.span,
                        "`f32` chưa hỗ trợ ở Phase 1 (ADR-035 §B): dùng `f64`".to_string(),
                    );
                    Ty::Float(FloatTy::F32)
                } else if s.ends_with("f64") {
                    Ty::Float(FloatTy::F64)
                } else {
                    self.infer.fresh(VarKind::Float)
                }
            }
            LitKind::Int(s) => {
                let is_dec = !(s.starts_with("0x") || s.starts_with("0o") || s.starts_with("0b"));
                if is_dec && s.ends_with("f32") {
                    self.err(
                        "E0319",
                        l.id,
                        l.span,
                        "`f32` chưa hỗ trợ ở Phase 1 (ADR-035 §B): dùng `f64`".to_string(),
                    );
                    return Ty::Float(FloatTy::F32);
                }
                if is_dec && s.ends_with("f64") {
                    return Ty::Float(FloatTy::F64);
                }
                match crate::collect::parse_int_literal(s) {
                    Some((_, suf)) => match suf.as_deref().and_then(IntTy::from_suffix) {
                        Some(it) => Ty::Int(it),
                        None => self.infer.fresh(VarKind::Int),
                    },
                    None => {
                        self.err(
                            "E0301",
                            l.id,
                            l.span,
                            format!("literal số nguyên `{s}` không hợp lệ hoặc quá lớn"),
                        );
                        Ty::Err
                    }
                }
            }
        }
    }

    // ---------------- toán tử ----------------

    fn unary(&mut self, e: &Expr, op: UnaryOp, operand: &Expr, expect: Option<&Ty>) -> Ty {
        match op {
            UnaryOp::Not => {
                self.expr_expect(operand, &Ty::Bool);
                Ty::Bool
            }
            UnaryOp::Neg => {
                let t = self.expr(operand, expect);
                let r = self.infer.shallow(&t);
                match r {
                    Ty::Int(it) if !it.signed() => {
                        self.err(
                            "E0301",
                            e.id,
                            e.span,
                            format!("không thể lấy số âm của kiểu không dấu `{}`", it.name()),
                        );
                    }
                    _ if !self.is_numeric(&t) && r != Ty::Err => {
                        let s = self.show(&t);
                        self.err("E0301", e.id, e.span, format!("`-` cần kiểu số, gặp `{s}`"));
                        // một lỗi là đủ: đừng đem kiểu sai đi so với chỗ dùng kết quả
                        return match r {
                            Ty::Ref(_, x) if matches!(*x, Ty::Int(_) | Ty::Float(_)) => *x,
                            _ => Ty::Err,
                        };
                    }
                    Ty::Infer(_) => self.neg_deferred.push((e.id, e.span, t.clone())),
                    _ => {}
                }
                t
            }
            UnaryOp::Deref => {
                let t = self.expr(operand, None);
                match self.infer.shallow(&t) {
                    Ty::Ref(_, inner) => *inner,
                    Ty::RawPtr(_, inner) => *inner,
                    Ty::Err => Ty::Err,
                    Ty::Infer(_) => {
                        self.err(
                            "E0301",
                            e.id,
                            e.span,
                            "không thể `*` một giá trị có kiểu chưa biết; hãy thêm chú thích"
                                .to_string(),
                        );
                        Ty::Err
                    }
                    other => {
                        let s = self.show(&other);
                        self.err(
                            "E0301",
                            e.id,
                            e.span,
                            format!("không thể giải tham chiếu `*` kiểu `{s}`"),
                        );
                        Ty::Err
                    }
                }
            }
            UnaryOp::Borrow => {
                let t = self.expr(operand, None);
                Ty::Ref(false, Box::new(t))
            }
            UnaryOp::BorrowMut => {
                let t = self.expr(operand, None);
                self.vec_index_for_write(operand);
                if self.is_place(operand) && !self.place_mutable(operand) {
                    let n = self.place_name(operand);
                    // đã là `&!`: thêm `μ` không chữa được gì, chỉ cần bỏ `&!` (không kèm gợi ý sửa tự động)
                    // chỉ khi mượn chính tên đó: với `&!h.r` thì `n` là gốc `h`, gốc ấy chưa chắc là `&!`
                    let named = matches!(operand.kind, ExprKind::Path(_));
                    if named && matches!(self.infer.resolve(&t), Ty::Ref(true, _)) {
                        // `μself` không viết được
                        let own = if n == "self" {
                            String::new()
                        } else {
                            format!("; hàm cần sửa chính `{n}` thì khai `μ{n}`")
                        };
                        self.err(
                            "E0308",
                            operand.id,
                            operand.span,
                            format!("`{n}` đã là `&!`: truyền thẳng `{n}`, không viết `&!{n}` (chỗ chỉ đọc thì viết `&*{n}`{own})"),
                        );
                    } else {
                        self.immutable_err(
                            operand,
                            format!(
                                "mượn duy nhất `&!` một chỗ bất biến `{n}` (D5): khai báo bằng `μ`"
                            ),
                        );
                    }
                }
                Ty::Ref(true, Box::new(t))
            }
        }
    }

    fn binary(
        &mut self,
        e: &Expr,
        op: BinaryOp,
        lhs: &Expr,
        rhs: &Expr,
        expect: Option<&Ty>,
    ) -> Ty {
        use BinaryOp::*;
        match op {
            And | Or | Implies => {
                self.expr_expect(lhs, &Ty::Bool);
                self.expr_expect(rhs, &Ty::Bool);
                Ty::Bool
            }
            InSet => {
                let lt = self.expr(lhs, None);
                let rt = self.expr(rhs, None);
                let elem = self.range_elem(&rt, rhs.id, rhs.span);
                self.coerce(&lt, &elem, lhs.id, lhs.span, lhs.span.end);
                Ty::Bool
            }
            Eq | Ne | Lt | Gt | Le | Ge => {
                let lt = self.expr(lhs, None);
                // `&u8 < 1u8`: tham chiếu tới giá trị vô hướng không so được, chỉ báo điều đó (không kéo theo "cần `&u8`" ở vế phải)
                // thứ tự: `bool` và mọi tham chiếu cũng không so được
                let left = self.infer.shallow(&lt);
                let ordering = !matches!(op, Eq | Ne);
                if matches!(&left, Ty::Ref(_, x) if matches!(**x, Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char))
                    || (ordering && matches!(left, Ty::Bool | Ty::Ref(..)))
                {
                    let _ = self.expr(rhs, None);
                } else {
                    let rt = self.expr(rhs, Some(&lt));
                    self.same_operand(&lt, &rt, rhs);
                }
                let r = self.infer.shallow(&lt);
                let float = self.is_float(&lt);
                if matches!(op, Eq | Ne) {
                    if (matches!(r, Ty::Infer(_)) || self.infer.resolve(&lt).has_infer()) && !float
                    {
                        // kiểu chưa biết (vd. `Some(v)` của `None` ban đầu): kiểm lại SAU khi giải (FB-C19). Kể cả biến suy diễn LỒNG
                        // (`Option<_>`, `(_, u8)`): `eq_able(Infer) = true` nên kiểm ngay sẽ lọt khi `_` sau đó thành `Secret`/`f64`/`&T` (FB-P2-05)
                        self.eq_deferred.push((e.id, e.span, lt.clone()));
                    } else {
                        self.check_eq_operand(e.id, e.span, &lt);
                    }
                } else {
                    let ok = self.is_numeric(&lt) || matches!(r, Ty::Char | Ty::Err);
                    if !ok && !self.ord_compare(e, &lt) {
                        let s = self.show(&lt);
                        let hint = if matches!(r, Ty::Param(_)) {
                            format!(
                                "; thêm ràng buộc `{s}: Ord` (gọi với kiểu số thì cần gói `std`)"
                            )
                        } else if matches!(r, Ty::Ref(..)) {
                            "; so sánh giá trị bằng `*`, ví dụ `*a < *b`".to_string()
                        } else {
                            String::new()
                        };
                        self.err(
                            "E0301",
                            e.id,
                            e.span,
                            format!("so sánh thứ tự cần kiểu số hoặc `char`, gặp `{s}`{hint}"),
                        );
                    }
                }
                Ty::Bool
            }
            Add | Sub | Mul | Div | Rem | AddWrap | SubWrap | MulWrap | AddSat | SubSat
            | MulSat | AddChecked | SubChecked | MulChecked => {
                let checked = matches!(op, AddChecked | SubChecked | MulChecked);
                let operand = if checked {
                    expect.and_then(|t| {
                        let Ty::Adt(d, args) = self.infer.shallow(t) else {
                            return None;
                        };
                        if Some(d) == self.lang(Lang::Option) {
                            args.into_iter().next()
                        } else {
                            None
                        }
                    })
                } else {
                    expect.cloned()
                };
                let lt = self.expr(lhs, operand.as_ref());
                let intonly = !matches!(op, Add | Sub | Mul | Div | Rem);
                // vế trái đã biết chắc không dùng được: báo một lỗi ở đây, đừng đem kiểu đó đi so với vế phải và chỗ dùng kết quả
                let left = self.infer.shallow(&lt);
                if !matches!(left, Ty::Infer(_) | Ty::Err | Ty::Never)
                    && !self.arith_ok(&lt, intonly)
                {
                    self.not_arithmetic(e, &lt, intonly);
                    let _ = self.expr(rhs, None);
                    // qua một lớp tham chiếu tới số: coi như đã viết `*`, để phần sau được kiểm như thường
                    let out = match left {
                        Ty::Ref(_, x) if matches!(*x, Ty::Int(_) | Ty::Float(_)) => *x,
                        _ => Ty::Err,
                    };
                    return if checked {
                        self.option_of(out, e.id, e.span)
                    } else {
                        out
                    };
                }
                let rt = self.expr(rhs, Some(&lt));
                self.same_operand(&lt, &rt, rhs);
                let r = self.infer.shallow(&lt);
                if matches!(op, Rem) && self.is_float(&lt) {
                    self.err(
                        "E0319",
                        e.id,
                        e.span,
                        "`%` trên số thực chưa hỗ trợ ở Phase 1 (cần `fmod` ngoài bảng runtime của IR Guard; ADR-035 §B)".to_string(),
                    );
                }
                if r != Ty::Err && !self.arith_ok(&lt, intonly) {
                    self.not_arithmetic(e, &lt, intonly);
                }
                if checked {
                    self.option_of(lt, e.id, e.span)
                } else {
                    lt
                }
            }
        }
    }

    fn arith_ok(&mut self, t: &Ty, intonly: bool) -> bool {
        if intonly {
            self.is_int(t)
        } else {
            self.is_numeric(t)
        }
    }

    fn not_arithmetic(&mut self, e: &Expr, t: &Ty, intonly: bool) {
        let r = self.infer.shallow(t);
        let s = self.show(t);
        let need = if intonly {
            "số nguyên"
        } else {
            "kiểu số"
        };
        let hint = if matches!(&r, Ty::Ref(_, x) if matches!(**x, Ty::Int(_) | Ty::Float(_))) {
            "; đọc giá trị qua tham chiếu bằng `*`, ví dụ `*x`"
        } else if matches!(r, Ty::Param(_)) {
            "; tham số kiểu không có toán tử số học (không có trait cho `+`): dùng kiểu số cụ thể"
        } else {
            ""
        };
        self.err(
            "E0301",
            e.id,
            e.span,
            format!("toán tử số học cần {need}, gặp `{s}`{hint}"),
        );
    }

    /// Hai toán hạng phải cùng kiểu (D1): hợp nhất, không được thì E0302/E0301.
    fn same_operand(&mut self, lt: &Ty, rt: &Ty, rhs: &Expr) {
        let (a, b) = (self.infer.shallow(lt), self.infer.shallow(rt));
        if a == Ty::Never || b == Ty::Never {
            // `!` chỉ ép được tại điểm ép kiểu (ADR-018 §3.1); toán hạng của toán tử không phải điểm ép
            if !(a == Ty::Never && b == Ty::Never) {
                self.err("E0301", rhs.id, rhs.span, "kiểu `!` không dùng được làm toán hạng của toán tử (chỉ ép được tại điểm gán/đối số/trả về/nhánh)".to_string());
            }
            return;
        }
        if !self.infer.unify(&a, &b) {
            // báo ở vế phải: cần kiểu của vế trái
            self.no_ref_hint = matches!(a, Ty::Ref(..));
            self.mismatch(&b, &a, rhs.id, rhs.span, rhs.span.end);
            self.no_ref_hint = false;
        }
    }

    /// cấm D4 (`E0303`) và tập kiểu so bằng được (`E0301`) cho `==`/`≠`
    pub(crate) fn check_eq_operand(&mut self, node: NodeId, span: Span, lt: &Ty) {
        let r = self.infer.shallow(lt);
        if self.is_float(lt) {
            self.err(
                "E0303",
                node,
                span,
                "`==`/`≠` trên số thực bị cấm (D4): so sánh theo ngưỡng, ví dụ `a - b < eps ∧ b - a < eps`".to_string(),
            );
        } else if !self.eq_ok(lt) && r != Ty::Err {
            let s = self.show(lt);
            let resolved = self.infer.resolve(lt);
            let hint = if matches!(resolved, Ty::Ref(..)) {
                "; so sánh giá trị bằng `*`, ví dụ `*a == *b`".to_string()
            } else if matches!(resolved, Ty::Adt(..)) {
                format!("; so theo cấu trúc cần `⊐ Eq for {s} {{ }}` và mọi trường so bằng được")
            } else if matches!(resolved, Ty::Param(_)) {
                "; tham số kiểu chưa so bằng được, kể cả khi có `Eq`: thêm ràng buộc `Ord` rồi viết `a ≤ b ∧ b ≤ a` (gọi với kiểu số thì cần gói `std`)".to_string()
            } else {
                String::new()
            };
            self.err(
                "E0301",
                node,
                span,
                format!("`==`/`≠` chưa hỗ trợ cho kiểu `{s}`{hint}"),
            );
        }
    }

    fn eq_ok(&self, t: &Ty) -> bool {
        match self.infer.resolve(t) {
            Ty::Int(_) | Ty::Bool | Ty::Char | Ty::Err | Ty::Infer(_) => true,
            // `&str` so theo BYTE (`gritrt_bytes_eq`). `&T` (T ≠ str) KHÔNG (FB-C13: so địa chỉ hay nội dung là mơ hồ); dùng `*a == *b`
            Ty::Ref(false, inner) => matches!(*inner, Ty::Str),
            // Kiểm kê GĐ1 (2026-11-30): tuple / ADT có `⊐ Eq` — so theo cấu trúc, M5 khai triển (không chứa tham số kiểu)
            r @ (Ty::Tuple(_) | Ty::Adt(..)) => {
                !self.has_float_leaf(&r) && self.env.db.eq_usable(&r)
            }
            _ => false,
        }
    }

    /// có thành phần số thực (kể cả biến suy diễn số thực chưa mặc định hoá, như literal `1.5`) ở đâu đó trong kiểu (D4 cho so cấu trúc)
    fn has_float_leaf(&self, t: &Ty) -> bool {
        match t {
            Ty::Tuple(v) | Ty::Adt(_, v) => v.iter().any(|x| self.has_float_leaf(x)),
            Ty::Ref(_, i) | Ty::Array(i, _) | Ty::Slice(i) => self.has_float_leaf(i),
            other => self.is_float(other),
        }
    }

    fn cast(&mut self, e: &Expr, inner: &Expr, ty: &Type) -> Ty {
        let cx = self.cx.clone();
        let target = self.env.lower_ty(ty, &cx);
        let from = self.expr(inner, None);
        let (f, t) = (self.infer.shallow(&from), self.infer.shallow(&target));
        // `is_float` thấy cả biến suy diễn số thực (literal `1.5` chưa chú thích): trước đây chỉ `Ty::Float` nên `x ≔ 1.5; x as i32` lọt (FB-C14)
        if self.is_float(&f) && matches!(t, Ty::Int(_) | Ty::Char | Ty::Bool) {
            self.err(
                "E0319",
                e.id,
                e.span,
                "`as` từ số thực sang số nguyên/ký tự/bool bị cấm (ADR-035 Q70): gọi phương thức của giá trị, `x.to_i64()` (trả `Option`: NaN, ±∞, ngoài miền ⇒ `None`)".to_string(),
            );
            return target;
        }
        if matches!(t, Ty::Float(FloatTy::F32)) || matches!(f, Ty::Float(FloatTy::F32)) {
            self.err(
                "E0319",
                e.id,
                e.span,
                "`f32` chưa hỗ trợ ở Phase 1 (ADR-035 §B): dùng `f64`".to_string(),
            );
            return target;
        }
        let ok = match (&f, &t) {
            (Ty::Err, _) | (_, Ty::Err) => true,
            _ if self.is_numeric(&f) && matches!(t, Ty::Int(_) | Ty::Float(_)) => true,
            (Ty::Bool, Ty::Int(_)) | (Ty::Char, Ty::Int(_)) => true,
            (Ty::Int(IntTy::U8), Ty::Char) => true,
            (a, b) if a == b => true,
            _ => false,
        };
        if !ok {
            let (sf, st) = (self.show(&f), self.show(&t));
            self.err(
                "E0301",
                e.id,
                e.span,
                format!("không thể ép kiểu `{sf}` sang `{st}` bằng `as`"),
            );
        }
        target
    }

    // ---------------- trường, chỉ số, range ----------------

    /// `e?` (ADR-P2-09, edition 2): `e` là `Option<T>` hoặc `Result<T, E>` và hàm bao trả cùng họ (`Result` thì CÙNG `E` — không chuyển đổi lỗi); kiểu của `e?` là `T`.
    /// Toán hạng không phải Option/Result (hoặc chưa biết kiểu tại điểm này) ⇒ E0321; hàm bao trả khác họ/khác `E` ⇒ E0320. Hạ thành `match` + `return` ở M5.
    fn try_expr(&mut self, e: &Expr, inner: &Expr) -> Ty {
        if self.in_contract > 0 || self.in_const {
            self.err(
                "E0320",
                e.id,
                e.span,
                "`?` chỉ dùng trong thân hàm: hợp đồng (`⊳ ⊲ ⋈ ↓`, lượng từ) và `□`/`■` không có chỗ để thoát sớm".to_string(),
            );
            let _ = self.expr(inner, None);
            return Ty::Err;
        }
        let it = self.expr(inner, None);
        let it = self.infer.shallow(&it);
        if it == Ty::Err {
            return Ty::Err;
        }
        let (opt, res) = (self.lang(Lang::Option), self.lang(Lang::Result));
        let Ty::Adt(d, args) = &it else {
            let s = self.show(&it);
            let bind = if matches!(it, Ty::Int(_)) {
                "; `?` gắn vào toán hạng đứng ngay trước nó, muốn áp cho cả phép `a +? b` thì viết `(a +? b)?`"
            } else {
                ""
            };
            self.err(
                "E0321",
                e.id,
                e.span,
                format!("toán hạng của `?` phải là `Option<T>` hoặc `Result<T, E>` đã biết kiểu, không phải `{s}`{bind}"),
            );
            return Ty::Err;
        };
        let is_opt = Some(*d) == opt;
        if !is_opt && Some(*d) != res {
            let s = self.show(&it);
            self.err(
                "E0321",
                e.id,
                e.span,
                format!(
                    "toán hạng của `?` phải là `Option<T>` hoặc `Result<T, E>`, không phải `{s}`"
                ),
            );
            return Ty::Err;
        }
        let ret = self.infer.shallow(&self.ret.clone());
        match &ret {
            Ty::Err => Ty::Err,
            Ty::Adt(rd, rargs) if rd == d => {
                if !is_opt && !self.infer.unify(&args[1], &rargs[1]) {
                    let (a, b) = (self.show(&args[1]), self.show(&rargs[1]));
                    self.err(
                        "E0320",
                        e.id,
                        e.span,
                        format!("`?` không chuyển đổi lỗi: toán hạng có kiểu lỗi `{a}`, hàm trả kiểu lỗi `{b}`"),
                    );
                    return Ty::Err;
                }
                args[0].clone()
            }
            _ => {
                let (a, b) = (self.show(&it), self.show(&ret));
                self.err(
                    "E0320",
                    e.id,
                    e.span,
                    format!("`?` trên `{a}` cần hàm bao trả cùng họ (`Option`/`Result`), nhưng hàm trả `{b}`"),
                );
                Ty::Err
            }
        }
    }

    fn field(&mut self, e: &Expr, base: &Expr, name: &FieldName) -> Ty {
        let bt = self.expr(base, None);
        let mut cur = self.infer.shallow(&bt);
        while let Ty::Ref(_, inner) = cur.clone() {
            cur = self.infer.shallow(&inner);
        }
        match (&cur, name) {
            (Ty::Err, _) => Ty::Err,
            (Ty::Tuple(v), FieldName::Index(i)) => match v.get(i.value as usize) {
                Some(t) => t.clone(),
                None => {
                    self.err(
                        "E0304",
                        e.id,
                        e.span,
                        format!("tuple có {} phần tử, không có `.{}`", v.len(), i.value),
                    );
                    Ty::Err
                }
            },
            (Ty::Adt(d, args), FieldName::Named(n)) => {
                let Some(adt) = self.env.db.adts.get(d).cloned() else {
                    return Ty::Err;
                };
                match &adt.kind {
                    AdtKind::Struct(fields) => match fields.iter().find(|f| f.name == n.name) {
                        Some(f) => {
                            if crate::region_slots(&self.env.db, &f.ty) > f.regions.len() {
                                self.err("E0315", n.id, n.span, "bí danh của trường che lifetime chưa được hỗ trợ; hãy viết kiểu đầy đủ trong khai báo trường".to_string());
                            }
                            if !f.public && !self.is_within(self.module, adt.module) {
                                self.err(
                                    "E0203",
                                    n.id,
                                    n.span,
                                    format!("trường `{}` là private (thiếu `◈`)", n.name),
                                );
                            }
                            subst_with(&f.ty, &adt.generics, args)
                        }
                        None => {
                            let have: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
                            self.err(
                                "E0304",
                                n.id,
                                n.span,
                                format!(
                                    "không có trường `{}`; các trường: {}{}",
                                    n.name,
                                    have.join(", "),
                                    gt_diag::did_you_mean(&n.name, have.iter().copied())
                                ),
                            );
                            Ty::Err
                        }
                    },
                    AdtKind::Enum(_) => {
                        self.err(
                            "E0304",
                            n.id,
                            n.span,
                            "enum không có trường; dùng `⌥` để lấy dữ liệu của biến thể"
                                .to_string(),
                        );
                        Ty::Err
                    }
                }
            }
            (Ty::Infer(_), _) => {
                self.err(
                    "E0301",
                    e.id,
                    e.span,
                    "kiểu của vế trái chưa đủ thông tin để truy cập trường; hãy thêm chú thích"
                        .to_string(),
                );
                Ty::Err
            }
            _ => {
                let s = self.show(&cur);
                self.err(
                    "E0304",
                    e.id,
                    e.span,
                    format!("kiểu `{s}` không có trường này"),
                );
                Ty::Err
            }
        }
    }

    fn index(&mut self, e: &Expr, base: &Expr, index: &Expr) -> Ty {
        let bt = self.expr(base, None);
        let mut cur = self.infer.shallow(&bt);
        while let Ty::Ref(_, inner) = cur.clone() {
            cur = self.infer.shallow(&inner);
        }
        // ADR-C20: `v[i]` trên `Vec` là `(*v.as_slice())[i]`: chỉ ĐỌC/mượn chung
        let vec_elem = self.vec_index_elem(e, &bt, &cur);
        let elem = if let Some(t) = vec_elem {
            t
        } else {
            match &cur {
                Ty::Array(t, _) | Ty::Slice(t) => (**t).clone(),
                Ty::Err => {
                    let _ = self.expr(index, None);
                    return Ty::Err;
                }
                other => {
                    let s = self.show(other);
                    self.err(
                        "E0301",
                        e.id,
                        e.span,
                        format!("không thể đánh chỉ số kiểu `{s}`"),
                    );
                    let _ = self.expr(index, None);
                    return Ty::Err;
                }
            }
        };
        // chỉ số khoảng: `a..b`, `a..=b`, `a..`, `..b`, `..` cho phần tử kiểu slice
        if let ExprKind::Range { start, end, .. } = &index.kind {
            let usz = Ty::Int(IntTy::Usize);
            for x in [start, end].into_iter().flatten() {
                self.expr_expect(x, &usz);
            }
            self.types.insert(index.id, Ty::Err);
            return Ty::Slice(Box::new(elem));
        }
        self.expr_expect(index, &Ty::Int(IntTy::Usize));
        elem
    }

    fn range(&mut self, e: &Expr, start: Option<&Expr>, end: Option<&Expr>, inclusive: bool) -> Ty {
        match (start, end) {
            (Some(a), Some(b)) => {
                let at = self.expr(a, None);
                let bt = self.expr(b, Some(&at));
                let (x, y) = (self.infer.shallow(&at), self.infer.shallow(&bt));
                if !self.infer.unify(&x, &y) {
                    self.mismatch(&y, &x, b.id, b.span, b.span.end);
                }
                let ok = self.is_int(&at) || matches!(self.infer.shallow(&at), Ty::Char | Ty::Err);
                if !ok {
                    let s = self.show(&at);
                    self.err(
                        "E0301",
                        e.id,
                        e.span,
                        format!("range cần số nguyên hoặc `char`, gặp `{s}`"),
                    );
                }
                self.range_of(at, inclusive, e.id, e.span)
            }
            _ => {
                self.err(
                    "E0301",
                    e.id,
                    e.span,
                    "range mở (`a..`, `..b`, `..`) chỉ có nghĩa làm chỉ số slice, không dùng độc lập (Q14)".to_string(),
                );
                Ty::Err
            }
        }
    }

    /// Phần tử của một miền lặp/lượng từ: `Range<T>` → `T`.
    pub(crate) fn range_elem(&mut self, t: &Ty, node: NodeId, span: Span) -> Ty {
        match self.infer.shallow(t) {
            Ty::Adt(d, args) if self.is_range_def(d) => args.first().cloned().unwrap_or(Ty::Err),
            Ty::Err => Ty::Err,
            other => {
                let s = self.show(&other);
                self.err(
                    "E0301",
                    node,
                    span,
                    format!("cần một range (`a..b`), gặp `{s}`"),
                );
                Ty::Err
            }
        }
    }

    // ---------------- struct literal ----------------

    fn struct_lit(
        &mut self,
        e: &Expr,
        path: &Path,
        fields: &[FieldInit],
        expect: Option<&Ty>,
    ) -> Ty {
        let adt_ty = match self.env.res.uses.get(&path.id).cloned() {
            Some(Res::Def(d)) if self.env.db.adts.contains_key(&d) => {
                let n = self.env.db.adts[&d].generics.len();
                let args: Vec<Ty> = (0..n).map(|_| self.fresh()).collect();
                Ty::Adt(d, args)
            }
            Some(Res::SelfType) => self.cx.self_ty.clone().unwrap_or(Ty::Err),
            Some(Res::Err) | None => return Ty::Err,
            _ => {
                self.err(
                    "E0301",
                    path.id,
                    path.span,
                    "literal `P { … }` cần tên một struct".to_string(),
                );
                return Ty::Err;
            }
        };
        if let Some(x) = expect {
            let probe = self.infer.probe(|inf| inf.unify(&adt_ty, x));
            if probe {
                self.infer.unify(&adt_ty, x);
            }
        }
        let Ty::Adt(d, args) = self.infer.resolve(&adt_ty) else {
            self.err(
                "E0301",
                path.id,
                path.span,
                "literal `Self { … }` cần kiểu struct".to_string(),
            );
            return Ty::Err;
        };
        let Some(adt) = self.env.db.adts.get(&d).cloned() else {
            return Ty::Err;
        };
        let AdtKind::Struct(def_fields) = &adt.kind else {
            self.err(
                "E0301",
                path.id,
                path.span,
                "literal `P { … }` cần struct, không phải enum".to_string(),
            );
            return Ty::Err;
        };
        // V3-21d: ràng buộc của tham số kiểu struct (`▢ W<T: Copy>`) phải được thoả ở chỗ dựng literal
        for (g, a) in adt.generics.iter().zip(&args) {
            for b in &g.bounds {
                self.push_oblig(a.clone(), b.trait_def, e.id, e.span);
            }
        }
        let forged = matches!(
            adt.lang,
            Some(Lang::Secret | Lang::Cap | Lang::Vec | Lang::Text | Lang::Owned)
        ) && !self.env.is_prelude(e.id.file());
        if forged {
            let name = self.env.defs()[d.index()].path.clone();
            self.err(
                "E0313",
                e.id,
                e.span,
                format!("không thể tạo `{name}` bằng literal: kiểu capability/secret/Vec phải do `lib/core` cấp (D29, ADR-032)"),
            );
        }
        let mut seen: Vec<&str> = Vec::new();
        for f in fields {
            if seen.contains(&f.name.name.as_str()) {
                self.err(
                    "E0304",
                    f.name.id,
                    f.name.span,
                    format!("trường `{}` được khởi tạo nhiều lần", f.name.name),
                );
                continue;
            }
            seen.push(&f.name.name);
            match def_fields.iter().find(|x| x.name == f.name.name) {
                Some(df) => {
                    if crate::region_slots(&self.env.db, &df.ty) > df.regions.len() {
                        self.err("E0315", f.name.id, f.name.span, "bí danh của trường che lifetime chưa được hỗ trợ; hãy viết kiểu đầy đủ trong khai báo trường".to_string());
                    }
                    if !forged && !df.public && !self.is_within(self.module, adt.module) {
                        self.err(
                            "E0203",
                            f.name.id,
                            f.name.span,
                            format!("trường `{}` là private (thiếu `◈`)", f.name.name),
                        );
                    }
                    let ft = subst_with(&df.ty, &adt.generics, &args);
                    self.expr_expect(&f.value, &ft);
                }
                None => {
                    let have: Vec<&str> = def_fields.iter().map(|x| x.name.as_str()).collect();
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
                    let _ = self.expr(&f.value, None);
                }
            }
        }
        let missing: Vec<&str> = def_fields
            .iter()
            .map(|x| x.name.as_str())
            .filter(|n| !seen.contains(n))
            .collect();
        if !missing.is_empty() {
            let fname = self.env.fname(e.id.file());
            let ins = e.span.end.saturating_sub(1);
            let text = missing
                .iter()
                .map(|m| format!(", {m}: …"))
                .collect::<String>();
            let sugg = Suggestion::new(
                "thêm các trường còn thiếu",
                Applicability::MaybeIncorrect,
                vec![gt_diag::Edit {
                    file: fname,
                    span: Span::new(ins, ins),
                    replacement: text,
                }],
            );
            self.err_sugg(
                "E0304",
                e.id,
                e.span,
                format!("thiếu trường: {}", missing.join(", ")),
                sugg,
            );
        }
        Ty::Adt(d, args)
    }

    // ---------------- if / match / loop ----------------

    /// Kiểu chung của các nhánh (ADR-018 §3.2): nhánh `!` bị bỏ qua; mọi nhánh `!` thì cả biểu thức là `!`.
    fn join(&mut self, arms: &[(Ty, NodeId, Span)], expect: Option<&Ty>) -> Ty {
        let mut cur: Option<Ty> = expect
            .map(|t| self.infer.shallow(t))
            .filter(|t| !matches!(t, Ty::Infer(_)));
        // mọi nhánh `!` ⇒ `!`, kể cả khi ngữ cảnh gợi ý kiểu: gợi ý không được biến `!` thành giá trị
        if !arms.is_empty()
            && arms
                .iter()
                .all(|(t, ..)| self.infer.shallow(t) == Ty::Never)
        {
            return Ty::Never;
        }
        for (t, n, sp) in arms {
            if self.infer.shallow(t) == Ty::Never {
                continue;
            }
            match &cur {
                None => cur = Some(t.clone()),
                Some(c) => {
                    let c = c.clone();
                    if !self.try_unsize(t, &c, *n) {
                        self.coerce(t, &c, *n, *sp, sp.end);
                    }
                }
            }
        }
        cur.unwrap_or_else(Ty::unit)
    }

    fn if_expr(
        &mut self,
        cond: &Expr,
        then_b: &Block,
        els: Option<&Expr>,
        expect: Option<&Ty>,
    ) -> Ty {
        self.expr_expect(cond, &Ty::Bool);
        let tt = self.block(then_b, expect);
        match els {
            None => {
                let unit = Ty::unit();
                let found = self.infer.shallow(&tt);
                if found != Ty::Never && !self.infer.unify(&found, &unit) {
                    let s = self.show(&found);
                    self.err(
                        "E0301",
                        then_b.id,
                        then_b.span,
                        format!("sai kiểu: cần `()`, gặp `{s}`; `⎇` không có `⇝` có kiểu `()`: thêm `⇝ {{ … }}`, hoặc kết thúc câu lệnh trong khối bằng `;`"),
                    );
                }
                unit
            }
            Some(x) => {
                let et = self.expr(x, expect);
                // MIR hạ đuôi nhánh then qua expr_into, không hạ trực tiếp nút khối.
                let tail = then_b.tail.as_ref().map_or(then_b.id, |t| t.id);
                self.join(&[(tt, tail, then_b.span), (et, x.id, x.span)], expect)
            }
        }
    }

    fn match_expr(&mut self, e: &Expr, scrut: &Expr, arms: &[Arm], expect: Option<&Ty>) -> Ty {
        let st = self.expr(scrut, None);
        let mut tys = Vec::new();
        let mut irs = Vec::new();
        let guarded = arms.iter().any(|a| a.guard.is_some());
        for a in arms {
            self.guard_collect = a.guard.is_some();
            let ir = self.pat(&a.pattern, &st);
            if self.or_combinations(&a.pattern) > 64 {
                self.err(
                    "E0322",
                    a.pattern.id,
                    a.pattern.span,
                    "or-pattern có bind sinh quá 64 tổ hợp: tách thành nhiều nhánh".to_string(),
                );
            }
            self.guard_collect = false;
            match &a.guard {
                // ADR-P2-15: nhánh có guard không được tính là phủ
                Some(g) => self.expr_expect(g, &Ty::Bool),
                None => irs.push(ir),
            }
            let bt = self.expr(&a.body, expect);
            tys.push((bt, a.body.id, a.body.span));
        }
        let never_scrut = self.infer.shallow(&st) == Ty::Never;
        // ADR-040: pattern phá cấu trúc trên `&U`/`&!U` khớp `U` ⇒ vét cạn xét trên `U` (nhánh `_`/tên trần phủ mọi giá trị nên không phụ thuộc kiểu)
        let st = match self.infer.shallow(&st) {
            Ty::Ref(_, inner) if arms.iter().any(|a| self.destructures(&a.pattern)) => *inner,
            _ => st,
        };
        self.matches.push(MatchCheck {
            node: e.id,
            span: e.span,
            scrut: st,
            arms: irs,
            guarded,
            insert_at: arms
                .last()
                .map_or(e.span.end.saturating_sub(1), |a| a.span.end),
        });
        // `⌥ x { }` trên `!` không có nhánh nào: cả biểu thức có kiểu `!`
        if self.env.edition >= 2 && tys.is_empty() && never_scrut {
            return Ty::Never;
        }
        self.join(&tys, expect)
    }

    fn loop_expr(&mut self, l: &Loop) -> Ty {
        match &l.kind {
            LoopKind::Infinite => {}
            LoopKind::While(c) => self.expr_expect(c, &Ty::Bool),
            LoopKind::ForIn { var, iter } => {
                let it = self.expr(iter, None);
                let elem = self.iter_elem(&it, iter);
                self.declare_local(var, elem, false);
            }
        }
        // V3-24: `⊠`/`⊡` trong `↓`/`⋈` không được nhắm vào vòng ngoài (thoát khỏi hợp đồng)
        let outer = std::mem::take(&mut self.loops);
        self.in_contract += 1;
        if let Some(v) = &l.variant {
            let t = self.expr(v, None);
            let ok = self.is_int(&t) || matches!(self.infer.shallow(&t), Ty::Err);
            if !ok {
                let s = self.show(&t);
                self.err(
                    "E0301",
                    v.id,
                    v.span,
                    format!("biến thể `↓` phải có kiểu số nguyên, gặp `{s}`"),
                );
            }
        }
        for i in &l.invariants {
            self.expr_expect(i, &Ty::Bool);
        }
        self.in_contract -= 1;
        self.loops = outer;
        self.loops.push(false);
        let bt = self.block(&l.body, None);
        let broke = self.loops.pop().unwrap_or(false);
        let unit = Ty::unit();
        self.coerce(&bt, &unit, l.body.id, l.body.span, l.body.span.end);
        match &l.kind {
            LoopKind::Infinite if !broke => Ty::Never,
            _ => unit,
        }
    }

    /// Phần tử khi lặp: `Range<T>` → `T`; `&[T]`/`&[T; N]` → `&T` (`semantics.md` §21); `[T; N]` với `T: Copy` → `T` (ADR-C23).
    fn iter_elem(&mut self, t: &Ty, iter: &Expr) -> Ty {
        match self.infer.shallow(t) {
            Ty::Adt(d, args) if self.is_range_def(d) => args.first().cloned().unwrap_or(Ty::Err),
            Ty::Ref(m, inner) => match self.infer.shallow(&inner) {
                Ty::Slice(e) | Ty::Array(e, _) => Ty::Ref(m, e),
                _ => self.not_iterable(t, iter),
            },
            // `Copy` kiểm sau khi suy diễn xong (kiểu phần tử có thể còn là biến suy diễn)
            Ty::Array(e, _) => {
                self.for_value_deferred
                    .push((iter.id, iter.span, (*e).clone()));
                *e
            }
            Ty::Err => Ty::Err,
            _ => self.not_iterable(t, iter),
        }
    }

    /// `Range<T>` hoặc `RangeInclusive<T>`.
    fn is_range_def(&self, d: DefId) -> bool {
        Some(d) == self.lang(Lang::Range) || Some(d) == self.lang(Lang::RangeInclusive)
    }

    /// `Vec` có sẵn (sau mọi lớp tham chiếu), không phải struct người dùng đặt tên `Vec`.
    fn is_builtin_vec(&mut self, t: &Ty) -> bool {
        let mut t = self.infer.resolve(t);
        while let Ty::Ref(_, inner) = t {
            t = *inner;
        }
        matches!(t, Ty::Adt(d, _) if self.env.db.adts.get(&d).and_then(|a| a.lang) == Some(Lang::Vec))
    }

    fn not_iterable(&mut self, t: &Ty, iter: &Expr) -> Ty {
        let s = self.show(t);
        let hint = if s.starts_with("&&") {
            " (giá trị sau `&` đã là tham chiếu: bỏ `&`)"
        } else if self.is_builtin_vec(t) {
            " (duyệt `Vec` theo chỉ số: `⟳ i in 0usize..v.len() { … v[i] … }`)"
        } else {
            ""
        };
        self.err(
            "E0301",
            iter.id,
            iter.span,
            format!("`⟳ x in …` cần range, mảng phần tử `Copy`, hoặc tham chiếu tới slice/mảng, gặp `{s}`{hint}"),
        );
        Ty::Err
    }
}
