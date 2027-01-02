#![forbid(unsafe_code)]
//! Điều kiện dừng (M8 nửa 1, ADR-026 §2; semantics §21): E0701 (vòng lặp thiếu/không suy ra được biến thể, vòng vô hạn thiếu `div`),
//! E0702 (`↓` không giảm nghiêm ngặt hoặc không bị chặn dưới), E0703 (đệ quy thiếu `↓`/`div`). KHÔNG có đường hạ runtime (D25):
//! không chứng minh được thì ĐỎ.
//!
//! Cách chứng minh: mỗi vòng `while`/`⟳ { }` có ứng viên biến thể `v` (người dùng viết `↓ v`, hoặc tự suy từ một vế `a < b`/… của điều
//! kiện). Tại đầu vòng, phân tích chụp "biến bóng" `g_x := x` cho mọi biến của `v` (quan hệ zone `x − g_x` được dịch qua thân vòng);
//! tại MỖI cạnh lùi phải chứng minh `v(x) < v(g)` và `0 ≤ v(g)` bằng chính bộ giải của M7 (`Prover`, cùng bộ vét cạn kiểm chứng).
//! `⟳ x in a..b` / `⟳ x in &xs` hữu hạn và tự giảm nên không cần biến thể. Đệ quy: SCC của đồ thị gọi; mỗi hàm trong SCC đệ quy cần
//! `↓` (hoặc `div`) và mỗi lời gọi trong SCC phải thoả `v_callee(đối số) < v_caller(tham số)` và `0 ≤ v_callee(đối số)`.
mod copy_check;
mod flag_exit;
mod havoc;
pub mod rec_check;
mod saturate;
mod scaled;
mod split;
mod step_check;

mod bits;
mod drain;
mod drain_check;
mod exit_guard;
mod explain;
use gt_ast::{
    BinaryOp, ContractKind, Expr, ExprKind, FieldName, FnItem, Item, ItemKind, LitKind, NodeId,
    UnaryOp,
};
use gt_diag::{Code, Diagnostic, Diagnostics, Report};
use gt_mir::{Body, BodyKind, Callee, Local, LocalKind, LoopShape, MirOutput, TerminatorKind};
use gt_oblig::analysis::{
    BodyReport, Judged, LEN_BASE, LoopSpec, ProgInfo, Status, analyze_body, field_len_var,
    field_var,
};
use gt_oblig::ir::{ObKind, Prover, Term, VarId};
use gt_resolve::Res;
use gt_span::Span;
use gt_types::TypesOutput;
use std::collections::{BTreeMap, BTreeSet};

const LIMIT: usize = 200;

/// Đi cùng E0701/E0702 khi thân vượt ngân sách bước: nguyên nhân là cỡ hàm, không phải bản thân vòng lặp.
const BUDGET_HINT: &str = "; lưu ý: hàm này quá lớn nên bộ phân tích hết ngân sách bước và đã bỏ quan hệ giữa các biến (N0605): vòng đúng cũng có thể bị từ chối, tách thành hàm nhỏ hơn";

#[derive(Debug)]
pub struct TermOutput {
    pub report: Report,
    pub per_body: Vec<BodyReport>,
    /// số vòng lặp cần chứng minh / đã chứng minh (để báo cáo)
    pub loops_checked: usize,
    pub loops_proved: usize,
    /// R8: mọi E0701 của vòng lặp trong thân hàm (để đường `--term=ranking` ánh xạ theo KHỐI MIR, không theo span). Không đổi `report`.
    pub e0701_sites: Vec<E0701Site>,
}

/// Một chẩn đoán E0701 của vòng lặp trong thân hàm: thân (`body`), khối đầu vòng MIR (`head`), vị trí chẩn đoán (`file`, `span`).
/// `rankable`: chỉ vòng `⟳ cond { … }` KHÔNG có `↓` của người viết (E0701 do không suy ra/không chứng minh được biến thể tự suy) — R8 chỉ được gỡ loại này.
/// Vòng vô hạn `⟳ { … }` thiếu `div` và mọi E0702 KHÔNG bao giờ gỡ được.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct E0701Site {
    pub body: NodeId,
    pub head: u32,
    pub file: String,
    pub span: Span,
    pub rankable: bool,
}

/// Mỗi lần đọc □ có thể chạy mã. Chỉ thay bằng số khi toàn bộ cây là
/// phép tính nguyên thuần và từng kết quả trung gian nằm trong kiểu M4.
fn loop_constant(t: &TypesOutput, e: &Expr) -> Option<i128> {
    let gt_types::Ty::Int(ty) = t.types.get(&e.id)? else {
        return None;
    };
    let v = match &e.kind {
        ExprKind::Lit(l) => {
            let LitKind::Int(s) = &l.kind else {
                return None;
            };
            let n = i128::try_from(gt_types::int_literal_value(s)?.0).ok()?;
            if l.negative { -n } else { n }
        }
        ExprKind::Binary { op, lhs, rhs } => {
            let a = loop_constant(t, lhs)?;
            let b = loop_constant(t, rhs)?;
            match op {
                BinaryOp::Add => a.checked_add(b)?,
                BinaryOp::Sub => a.checked_sub(b)?,
                BinaryOp::Mul => a.checked_mul(b)?,
                _ => return None,
            }
        }
        _ => return None,
    };
    (v >= ty.min_val() && (v < 0 || v as u128 <= ty.max_val())).then_some(v)
}

fn index_items<'a>(
    items: &'a [Item],
    out: &mut BTreeMap<NodeId, &'a FnItem>,
    constants: &mut BTreeMap<NodeId, &'a Expr>,
) {
    for it in items {
        match &it.kind {
            ItemKind::Fn(f) => {
                out.insert(it.id, f);
            }
            ItemKind::Impl(i) => {
                for m in &i.members {
                    out.insert(m.id, &m.func);
                }
            }
            ItemKind::Trait(t) => {
                for m in &t.members {
                    if let Some(f) = &m.default {
                        out.insert(m.id, f);
                    }
                }
            }
            ItemKind::Const(c) => {
                constants.insert(it.id, &c.value);
            }
            ItemKind::Mod(m) => index_items(&m.items, out, constants),
            _ => {}
        }
    }
}

struct Tx<'a> {
    constants: &'a BTreeMap<NodeId, &'a Expr>,
    used: BTreeMap<NodeId, i128>,
    saw_const: bool,
    /// ADR-M8-10: biểu thức vừa đọc có ép kiểu (dạng bản trước không đọc được).
    saw_cast: bool,
    /// `□` đã được MIR thay bằng số: biểu thức `↓` đọc đúng các số đó
    values: &'a BTreeMap<NodeId, gt_mir::Const>,
    t: &'a TypesOutput,
    body: &'a Body,
    /// tên tham số → local (cho biến thể của hàm, nơi tên không qua `LocalId` của thân)
    params: BTreeMap<String, Local>,
    /// `s.n` là biến trường (chỉ biến thể VÒNG LẶP: biến thể của hàm đánh số theo tham số, không có chỗ cho trường)
    fields: bool,
}

impl Tx<'_> {
    /// `s.n` / `t.0` với gốc là một local (hay tham chiếu một tầng tới nó) và trường kiểu nguyên. Bộ kiểm quên giá trị này ở mọi lần ghi vào gốc.
    fn field_term(&self, base: &Expr, name: &FieldName) -> Option<Term> {
        let (l, deref, k, ty) = self.field_place(base, name)?;
        matches!(ty, gt_types::Ty::Int(_)).then_some(())?;
        field_var(l, deref, k).map(Term::var)
    }

    /// ADR-M8-12. `s.d.len()`: trường là lát/`str` sau `&` (biến độ dài của trường) hoặc mảng (hằng của kiểu).
    fn field_len_term(&self, base: &Expr, name: &FieldName) -> Option<Term> {
        let (l, deref, k, ty) = self.field_place(base, name)?;
        let inner = if let gt_types::Ty::Ref(_, inner) = ty {
            &**inner
        } else {
            ty
        };
        if let gt_types::Ty::Array(_, n) = inner {
            return Some(Term::int(i128::from(*n)));
        }
        matches!(inner, gt_types::Ty::Slice(_) | gt_types::Ty::Str).then_some(())?;
        field_len_var(l, deref, k).map(Term::var)
    }

    /// `(local, qua tham chiếu, chỉ số trường, kiểu trường)` của `base.name`.
    fn field_place(
        &self,
        base: &Expr,
        name: &FieldName,
    ) -> Option<(usize, bool, u32, &gt_types::Ty)> {
        if !self.fields {
            return None;
        }
        let l = self.local_of(base)?;
        let ty = &self.body.locals[l.index()].ty;
        let (deref, inner) = if let gt_types::Ty::Ref(_, inner) = ty {
            (true, &**inner)
        } else {
            (false, ty)
        };
        let (k, fty) = match name {
            FieldName::Index(i) => {
                let gt_types::Ty::Tuple(v) = inner else {
                    return None;
                };
                (i.value, v.get(i.value as usize)?)
            }
            FieldName::Named(n) => {
                let gt_types::Ty::Adt(d, _) = inner else {
                    return None;
                };
                let gt_types::AdtKind::Struct(fs) = &self.t.db.adts.get(d)?.kind else {
                    return None;
                };
                let k = fs.iter().position(|f| f.name == n.name)?;
                (k as u32, &fs[k].ty)
            }
        };
        Some((l.index(), deref, k, fty))
    }

    fn const_hint(&self) -> &'static str {
        if self.saw_const {
            ". Với hằng □, thử đặt `m ≔ N` trước vòng rồi dùng `m`"
        } else {
            ""
        }
    }

    fn local_of(&self, e: &Expr) -> Option<Local> {
        let ExprKind::Path(p) = &e.kind else {
            return None;
        };
        match self.t.resolve.uses.get(&p.id) {
            Some(Res::Local(id)) => self
                .body
                .var_map
                .iter()
                .find(|(i, _)| i == id)
                .map(|(_, l)| *l),
            _ => {
                // tham số của hàm (biến thể ở chữ ký): theo tên đoạn cuối của đường dẫn
                let [seg] = p.segments.as_slice() else {
                    return None;
                };
                match &seg.kind {
                    gt_ast::SegmentKind::Name(name) => self.params.get(name).copied(),
                    gt_ast::SegmentKind::SelfValue => {
                        let this = Local(1);
                        let decl = self.body.locals.get(this.index())?;
                        matches!(decl.kind, LocalKind::Arg(None)).then_some(this)
                    }
                    gt_ast::SegmentKind::SelfType => None,
                }
            }
        }
    }

    fn is_int_local(&self, l: Local) -> bool {
        matches!(self.body.locals[l.index()].ty, gt_types::Ty::Int(_))
            && matches!(
                self.body.locals[l.index()].kind,
                LocalKind::Arg(_) | LocalKind::User { .. }
            )
    }

    /// Dịch biểu thức nguyên tuyến tính thành `Term` theo `Var(local)` / `Var(LEN_BASE + local)`.
    fn term(&mut self, e: &Expr) -> Option<Term> {
        match &e.kind {
            ExprKind::Lit(l) => match &l.kind {
                LitKind::Int(s) => {
                    let (v, _) = gt_types::int_literal_value(s)?;
                    let v = i128::try_from(v).ok()?;
                    Some(Term::int(if l.negative { -v } else { v }))
                }
                _ => None,
            },
            ExprKind::Path(p) => {
                if let Some(Res::Def(d)) = self.t.resolve.uses.get(&p.id) {
                    let node = self.t.defs().get(d.index())?.node;
                    if let Some(gt_mir::Const::Int { bits, ty }) = self.values.get(&node) {
                        // mẫu bit bù hai của `ty`
                        let shift = 128 - ty.bits();
                        let v = if ty.min_val() < 0 {
                            ((*bits << shift) as i128) >> shift
                        } else {
                            i128::try_from(*bits).ok()?
                        };
                        return Some(Term::int(v));
                    }
                    let expr = self.constants.get(&node)?;
                    self.saw_const = true;
                    let v = loop_constant(self.t, expr)?;
                    self.used.insert(node, v);
                    return Some(Term::int(v));
                }
                let l = self.local_of(e)?;
                self.is_int_local(l).then(|| Term::var(l.index() as VarId))
            }
            ExprKind::Unary {
                op: UnaryOp::Neg,
                operand,
            } => Some(Term::Neg(Box::new(self.term(operand)?))),
            // ADR-M8-10: chỉ ép NỚI RỘNG giữ giá trị (cùng dấu và không hẹp đi, hoặc không dấu sang có dấu rộng hơn)
            ExprKind::Cast { expr, .. } => {
                let gt_types::Ty::Int(from) = self.t.types.get(&expr.id)? else {
                    return None;
                };
                let gt_types::Ty::Int(to) = self.t.types.get(&e.id)? else {
                    return None;
                };
                let same_sign = from.signed() == to.signed() && to.bits() >= from.bits();
                let to_wider_signed = !from.signed() && to.signed() && to.bits() > from.bits();
                if !(same_sign || to_wider_signed) {
                    return None;
                }
                self.saw_cast = true;
                self.term(expr)
            }
            ExprKind::Binary { op, lhs, rhs } => {
                let (a, b) = (self.term(lhs)?, self.term(rhs)?);
                match op {
                    BinaryOp::Add => Some(Term::add(a, b)),
                    BinaryOp::Sub => Some(Term::sub(a, b)),
                    BinaryOp::Mul if matches!(a, Term::Int(_)) || matches!(b, Term::Int(_)) => {
                        Some(Term::mul(a, b))
                    }
                    _ => None,
                }
            }
            ExprKind::Field { base, name } => self.field_term(base, name),
            // `xs.len()` với `xs` là tham chiếu lát, `&str`, mảng hoặc tham chiếu mảng
            ExprKind::Call { callee, args } if args.is_empty() => {
                let ExprKind::Field {
                    base,
                    name: FieldName::Named(n),
                } = &callee.kind
                else {
                    return None;
                };
                if n.name != "len" {
                    return None;
                }
                if let ExprKind::Field { base, name } = &base.kind {
                    return self.field_len_term(base, name);
                }
                let l = self.local_of(base)?;
                let ty = &self.body.locals[l.index()].ty;
                let inner = if let gt_types::Ty::Ref(_, inner) = ty {
                    &**inner
                } else {
                    ty
                };
                // độ dài mảng là hằng của KIỂU (ADR-C19): `a.len()` không phải biến
                if let gt_types::Ty::Array(_, n) = inner {
                    return Some(Term::int(i128::from(*n)));
                }
                (matches!(ty, gt_types::Ty::Ref(..))
                    && matches!(inner, gt_types::Ty::Slice(_) | gt_types::Ty::Str))
                .then(|| Term::var(LEN_BASE + l.index() as VarId))
            }
            _ => None,
        }
    }
}

fn conjuncts<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
    if let ExprKind::Binary {
        op: BinaryOp::And,
        lhs,
        rhs,
    } = &e.kind
    {
        conjuncts(lhs, out);
        conjuncts(rhs, out);
    } else {
        out.push(e);
    }
}

/// LENV: chỉ suy cho `i < v.len()` với Vec bất biến, kể cả trường một tầng.
fn vec_counter(tx: &Tx<'_>, lhs: &Expr, rhs: &Expr) -> Option<Term> {
    use gt_types::{CallTarget, IntTy, Ty};
    let i = tx.local_of(lhs)?;
    if tx.body.locals[i.index()].ty != Ty::Int(IntTy::Usize) {
        return None;
    }
    let ExprKind::Call { callee, args } = &rhs.kind else {
        return None;
    };
    let ExprKind::Field { base, .. } = &callee.kind else {
        return None;
    };
    let CallTarget::Fn(node) = tx.t.sites.get(&rhs.id)?.target else {
        return None;
    };
    let key = tx.t.fn_keys.get(&node)?;
    if !args.is_empty() || key != "$prelude::Vec<T0>::len" {
        return None;
    }
    let root = match &base.kind {
        ExprKind::Field { base, name } => {
            let (l, _, _, ty) = tx.field_place(base, name)?;
            if !matches!(ty, Ty::Adt(..)) {
                return None;
            }
            l
        }
        _ => tx.local_of(base)?.index(),
    };
    let decl = &tx.body.locals[root];
    // &! vẫn cho phép sửa qua deref dù gốc bất biến.
    if decl.mutable || matches!(decl.ty, Ty::Ref(true, _)) {
        return None;
    }
    // usize 64 bit: dùng cận trên cố định, không đưa sự kiện Vec vào M7.
    Some(Term::sub(
        Term::int(i128::from(u64::MAX)),
        Term::var(i.index() as VarId),
    ))
}

/// Các ứng viên biến thể tự suy từ điều kiện `while`: một vế `a < b`, `a <= b`, `a > b`, `a >= b`.
fn inferred_candidates(tx: &mut Tx<'_>, cond: &Expr) -> Vec<Term> {
    let mut cs = Vec::new();
    conjuncts(cond, &mut cs);
    let mut out = Vec::new();
    // ADR-M8-08/10: ứng viên chỉ có được nhờ thương hoặc ép kiểu. Mỗi ứng viên chiếm biến bóng (ngân sách `GHOST_MAX_VARS` của cả hàm),
    // nên chỉ dùng khi điều kiện không cho ứng viên nào khác: vòng trước đây đã có ứng viên giữ nguyên chi phí.
    let mut fallback = Vec::new();
    // ADR-M8-36: `k*i + c < m` thêm ứng viên `m − i`; xếp sau cùng nên không đổi ứng viên nào đang dùng
    let mut unscaled = Vec::new();
    for c in cs {
        let ExprKind::Binary { op, lhs, rhs } = &c.kind else {
            continue;
        };
        tx.saw_cast = false;
        let (Some(a), Some(b)) = (tx.term(lhs), tx.term(rhs)) else {
            if *op == BinaryOp::Lt {
                fallback.extend(vec_counter(tx, lhs, rhs));
            }
            fallback.extend(quotient_candidate(tx, lhs, rhs));
            continue;
        };
        let small = (unscale(&a), unscale(&b));
        let sides = (small.0.is_some() || small.1.is_some()).then(|| (a.clone(), b.clone()));
        let m = match op {
            // ADR-M8-15: `x ≠ 0` ⇒ ứng viên `x`, chỉ khi điều kiện không cho ứng viên nào khác
            BinaryOp::Ne if a == Term::int(0) || b == Term::int(0) => {
                fallback.push(if b == Term::int(0) { a } else { b });
                continue;
            }
            BinaryOp::Lt => Term::sub(b, a),
            BinaryOp::Le => Term::add(Term::sub(b, a), Term::int(1)),
            BinaryOp::Gt => Term::sub(a, b),
            BinaryOp::Ge => Term::add(Term::sub(a, b), Term::int(1)),
            _ => continue,
        };
        match (op, small, sides) {
            (BinaryOp::Lt | BinaryOp::Le, (Some(v), _), Some((_, b))) => {
                unscaled.push(Term::sub(b, v));
            }
            (BinaryOp::Gt | BinaryOp::Ge, (_, Some(v)), Some((a, _))) => {
                unscaled.push(Term::sub(a, v));
            }
            _ => {}
        }
        if tx.saw_cast {
            fallback.push(m);
        } else {
            out.push(m);
        }
    }
    // ADR-M8-30: ứng viên chỉ gồm biến bất biến (`n <= s.len()`) không bao giờ giảm được: bỏ khi còn ứng viên khác, để nó không che
    // ứng viên dự phòng của vế tiến thật (`k < n / 2`). Không còn ứng viên nào khác thì giữ nguyên như cũ.
    if out.iter().chain(&fallback).any(|t| can_change(tx.body, t)) {
        out.retain(|t| can_change(tx.body, t));
        fallback.retain(|t| can_change(tx.body, t));
    }
    // ADR-M8-15: vòng trộn. Tổng dùng đúng các biến của hai hiệu nên không tốn thêm biến bóng.
    if let [x, y, ..] = out.as_slice() {
        out.push(Term::add(x.clone(), y.clone()));
    }
    // điều kiện mà gốc là `∨` thì hai danh sách trên chắc chắn rỗng
    fallback.extend(disjunction_sum(tx, cond));
    let mut out = if out.is_empty() { fallback } else { out };
    out.extend(unscaled);
    out
}

/// `k * v` hay `k * v + c` ⇒ `v`. Chỉ là ĐOÁN: ứng viên `m − v` vẫn phải qua đủ kiểm tra của biến thể.
fn unscale(t: &Term) -> Option<Term> {
    match t {
        Term::Mul(a, b) => match (&**a, &**b) {
            (Term::Int(_), v @ Term::Var(_)) | (v @ Term::Var(_), Term::Int(_)) => Some(v.clone()),
            _ => None,
        },
        Term::Add(a, b) => match (&**a, &**b) {
            (x, Term::Int(_)) | (Term::Int(_), x) => unscale(x),
            _ => None,
        },
        _ => None,
    }
}

/// Có biến nào của `t` đổi giá trị được không: local `μ`, hay biến không quy về một local (trường…), coi là được.
fn can_change(body: &Body, t: &Term) -> bool {
    let mutable = |l: u32| body.locals.get(l as usize).is_none_or(|d| d.mutable);
    match t {
        Term::Int(_) => false,
        Term::Var(v) if *v < LEN_BASE => mutable(*v),
        Term::Var(v) if *v < gt_oblig::analysis::BOOL_BASE => mutable(*v - LEN_BASE),
        Term::Add(a, b) | Term::Sub(a, b) | Term::Mul(a, b) => {
            can_change(body, a) || can_change(body, b)
        }
        Term::Neg(a) => can_change(body, a),
        _ => true,
    }
}

/// ADR-M8-15: `a < n ∨ b < m` ⇒ ứng viên `(n − a) + (m − b)`. Mọi vế phải là phép so sánh, thiếu một vế thì không đoán. Chỉ hai vế: zone không
/// chứng được tổng ba hiệu.
fn disjunction_sum(tx: &mut Tx<'_>, cond: &Expr) -> Option<Term> {
    let ExprKind::Binary {
        op: BinaryOp::Or,
        lhs,
        rhs,
    } = &cond.kind
    else {
        return None;
    };
    let mut side = |e: &Expr| -> Option<Term> {
        let ExprKind::Binary { op, lhs, rhs } = &e.kind else {
            return None;
        };
        let (a, b) = (tx.term(lhs)?, tx.term(rhs)?);
        if *op == BinaryOp::Lt {
            return Some(Term::sub(b, a));
        }
        if *op == BinaryOp::Le {
            return Some(Term::add(Term::sub(b, a), Term::int(1)));
        }
        if *op == BinaryOp::Gt {
            return Some(Term::sub(a, b));
        }
        (*op == BinaryOp::Ge).then(|| Term::add(Term::sub(a, b), Term::int(1)))
    };
    let (x, y) = (side(lhs)?, side(rhs)?);
    Some(Term::add(x, y))
}

fn is_order(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge
    )
}

/// Có vế nào của một phép so sánh thứ tự (trong các vế nối bằng `∧`) là phép tính thỏa `shape` không.
fn compared_side(cond: Option<&Expr>, shape: fn(BinaryOp, &Expr, &Expr) -> bool) -> bool {
    let mut cs = Vec::new();
    let Some(cond) = cond else {
        return false;
    };
    conjuncts(cond, &mut cs);
    cs.iter().any(|c| {
        let ExprKind::Binary { op, lhs, rhs } = &c.kind else {
            return false;
        };
        is_order(*op)
            && [lhs, rhs].into_iter().any(|side| {
                matches!(&side.kind, ExprKind::Binary { op, lhs, rhs } if shape(*op, lhs, rhs))
            })
    })
}

/// Một vế so sánh là tích hai biểu thức không phải hằng số (`d * d <= n`): bộ kiểm không lấy được cận của `d` từ vế đó.
fn has_product_bound(cond: Option<&Expr>) -> bool {
    compared_side(cond, |op, lhs, rhs| {
        op == BinaryOp::Mul
            && !matches!(lhs.kind, ExprKind::Lit(_))
            && !matches!(rhs.kind, ExprKind::Lit(_))
    })
}

/// Một vế so sánh là phép tính trên biến (`n + k`, `2u32 * n`; không tính `x ± hằng`): miền trừu tượng không giữ được cận từ vế đó qua vòng.
fn has_computed_bound(cond: Option<&Expr>) -> bool {
    compared_side(cond, |op, lhs, rhs| {
        let lits = usize::from(matches!(lhs.kind, ExprKind::Lit(_)))
            + usize::from(matches!(rhs.kind, ExprKind::Lit(_)));
        (matches!(op, BinaryOp::Add | BinaryOp::Sub) && lits == 0)
            || (op == BinaryOp::Mul && lits < 2)
    })
}

/// Lời nhắc theo hình dạng cận của điều kiện vòng; rỗng nếu không có.
fn bound_shape_hint(cond: Option<&Expr>) -> &'static str {
    if has_product_bound(cond) {
        PRODUCT_HINT
    } else if is_difference_bound(cond) {
        DIFFERENCE_HINT
    } else if has_computed_bound(cond) {
        COMPUTED_HINT
    } else {
        ""
    }
}

/// `a - b > k`, `a - b >= k`: hiệu hai biến ở vế trái.
fn is_difference_bound(cond: Option<&Expr>) -> bool {
    let Some(cond) = cond else {
        return false;
    };
    let ExprKind::Binary { op, lhs, .. } = &cond.kind else {
        return false;
    };
    let path = |e: &Expr| matches!(e.kind, ExprKind::Path(_));
    matches!(op, BinaryOp::Gt | BinaryOp::Ge)
        && matches!(&lhs.kind, ExprKind::Binary { op: BinaryOp::Sub, lhs, rhs } if path(lhs) && path(rhs))
}

const DIFFERENCE_HINT: &str =
    "; điều kiện là một hiệu (`a - b > k`): viết chính hiệu đó làm biến thể, `↓ a - b`";

/// Hai dạng hay gặp mà điều kiện không tự cho biến thể đúng: theo chỉ số đọc từ mảng (`p[r] < r`) và hai vế cùng đổi (`head < tail`).
/// CHỈ đổi thông báo.
fn pair_hint(tx: &Tx<'_>, cond: &Expr) -> &'static str {
    let mut cs = Vec::new();
    conjuncts(cond, &mut cs);
    for c in &cs {
        let ExprKind::Binary {
            op: BinaryOp::Lt,
            lhs,
            rhs,
        } = &c.kind
        else {
            continue;
        };
        if let ExprKind::Index { index, .. } = &lhs.kind
            && tx.local_of(index).is_some()
            && tx.local_of(index) == tx.local_of(rhs)
        {
            return "; đi theo chỉ số đọc từ mảng (`r ← p[r]`): đọc ra biến rồi canh, `q ≔ p[r]; ⎇ q >= r { ⊠; } r ← q;`, và viết `↓ r`";
        }
    }
    let mutable = |e: &Expr| {
        tx.local_of(e)
            .is_some_and(|l| tx.body.locals[l.index()].mutable)
    };
    match cs.as_slice() {
        [c] if matches!(&c.kind, ExprKind::Binary { op: BinaryOp::Lt, lhs, rhs } if mutable(lhs) && mutable(rhs)) => {
            "; cả hai vế đều là biến đổi được: nếu thân tăng cả hai thì hiệu của chúng không giảm, thêm vào điều kiện một cận đứng yên cho vế trái (hàng đợi: `n ≔ q.len();` rồi `head < tail ∧ head < n`)"
        }
        _ => "",
    }
}

/// Các lời gọi phương thức không đối số trong điều kiện, từ trái qua phải: `(người nhận, tên phương thức)`.
fn method_calls(cond: &Expr) -> Vec<(&Expr, &str)> {
    let mut found = Vec::new();
    let mut work = vec![cond];
    while let Some(e) = work.pop() {
        match &e.kind {
            ExprKind::Binary { lhs, rhs, .. } => work.extend([&**rhs, &**lhs]),
            ExprKind::Unary { operand, .. } => work.push(operand),
            ExprKind::Call { callee, args } if args.is_empty() => {
                if let ExprKind::Field {
                    base,
                    name: FieldName::Named(n),
                } = &callee.kind
                {
                    found.push((&**base, n.name.as_str()));
                }
            }
            _ => {}
        }
    }
    found
}

/// Tên do người viết đặt cho một local; biến tạm thì không có.
fn user_name(kind: &LocalKind) -> Option<&str> {
    match kind {
        LocalKind::User { name, .. } | LocalKind::Arg(Some(name)) => Some(name),
        LocalKind::Arg(None) | LocalKind::Temp | LocalKind::Return => None,
    }
}

/// Người nhận các lời gọi phương thức trong điều kiện vòng: `(local gốc, tên phương thức, tên biến nếu người nhận là chính một `Vec`)`.
fn method_receivers(tx: &Tx<'_>, cond: &Expr) -> Vec<(Local, String, Option<String>)> {
    let receiver = |(base, method): (&Expr, &str)| {
        let mut root = base;
        while let ExprKind::Field { base, .. } = &root.kind {
            root = base;
        }
        let l = tx.local_of(root)?;
        let decl = &tx.body.locals[l.index()];
        let ty = match &decl.ty {
            gt_types::Ty::Ref(_, inner) => &**inner,
            other => other,
        };
        let vec = matches!(ty, gt_types::Ty::Adt(def, _)
            if tx.t.defs().get(def.index()).is_some_and(|d| d.path == "$prelude::Vec"));
        let name = user_name(&decl.kind)
            .filter(|_| vec && std::ptr::eq(root, base))
            .map(str::to_string);
        Some((l, method.to_string(), name))
    };
    method_calls(cond)
        .into_iter()
        .filter_map(receiver)
        .collect()
}

/// Điều kiện `v.len() < n` (hay `n > v.len()`): `Vec` được NẠP thêm, không phải rút. CHỈ dùng để chọn lời nhắc.
fn filled_vec(tx: &Tx<'_>, cond: &Expr) -> Option<String> {
    let mut cs = Vec::new();
    conjuncts(cond, &mut cs);
    // còn vế khác thì lối viết `⟳ k in …` làm rơi vế đó: không gợi ý
    let [c] = cs.as_slice() else {
        return None;
    };
    (|| {
        let ExprKind::Binary { op, lhs, rhs } = &c.kind else {
            return None;
        };
        let smaller = match op {
            BinaryOp::Lt | BinaryOp::Le => lhs,
            BinaryOp::Gt | BinaryOp::Ge => rhs,
            _ => return None,
        };
        if !matches!(smaller.kind, ExprKind::Call { .. }) {
            return None;
        }
        method_receivers(tx, smaller)
            .into_iter()
            .filter(|(_, method, _)| method == "len")
            .find_map(|(_, _, name)| name)
    })()
}

/// Điều kiện đọc `v.len()`/`v.is_empty()` của một `Vec`: bộ kiểm không có biến cho độ dài `Vec`, chỉ cách đếm riêng. CHỈ đổi thông báo.
fn vec_drain_hint(tx: &Tx<'_>, cond: &Expr) -> String {
    if let Some(name) = filled_vec(tx, cond) {
        return format!(
            "; vòng nạp `{name}` tới đủ số phần tử: độ dài `Vec` không dùng làm biến thể được, nếu thân `push` vào `{name}` thì viết `⟳ k in {name}.len()..n {{ … }}` (`n` là cận ở vế kia, `..=n` khi điều kiện là `≤`; `k` là tên chưa dùng)"
        );
    }
    method_receivers(tx, cond)
        .into_iter()
        .filter(|(_, method, _)| matches!(method.as_str(), "len" | "is_empty"))
        .find_map(|(_, _, name)| name)
        .map_or_else(String::new, |name| {
            format!(
                "; vòng rút `Vec` chỉ được nhận khi MỌI đường quay lại đầu vòng chắc chắn làm `{name}` ngắn đi (không `push`, không đưa `&!{name}` cho hàm không kiểm được); nhánh không rút được phần tử (vd `None ↦` của `pop`/`remove`) thì thoát: `None ↦ {{ ⊠; }}`; không được thì đếm riêng `μn ≔ {name}.len(); ⟳ n > 0usize ↓ n {{ …; n ← n - 1usize; }}` (thân không `push`)"
            )
        })
}

/// Biến đếm của một vế so sánh tiến bằng bước KHÔNG phải hằng (`rest ← rest - d`): bộ kiểm cần thấy `d > 0`. CHỈ đổi thông báo.
fn variable_step_hint(tx: &Tx<'_>, cond: &Expr) -> String {
    use gt_mir::{BinOp, Operand, Rvalue, StatementKind};
    let mut cs = Vec::new();
    conjuncts(cond, &mut cs);
    let statements = || tx.body.blocks.iter().flat_map(|bb| &bb.statements);
    for c in &cs {
        let ExprKind::Binary { op, lhs, rhs } = &c.kind else {
            continue;
        };
        // vế lớn đi xuống bằng phép trừ, vế nhỏ đi lên bằng phép cộng
        let (big, small) = if matches!(op, BinaryOp::Gt | BinaryOp::Ge) {
            (lhs, rhs)
        } else if matches!(op, BinaryOp::Lt | BinaryOp::Le) {
            (rhs, lhs)
        } else {
            continue;
        };
        let sides = [(big, BinOp::Sub), (small, BinOp::Add)];
        for (side, want) in sides {
            let Some(counter) = tx.local_of(side) else {
                continue;
            };
            // `tạm = counter ∓ d` (d không phải hằng) rồi `counter = tạm`
            let step = statements().find_map(|st| {
                let StatementKind::Assign(t, Rvalue::CheckedBinaryOp(bin, a, d) | Rvalue::BinaryOp(bin, a, d)) =
                    &st.kind
                else {
                    return None;
                };
                let (Operand::Copy(a) | Operand::Move(a)) = a else {
                    return None;
                };
                let (Operand::Copy(d) | Operand::Move(d)) = d else {
                    return None;
                };
                // lọc theo biến đếm TRƯỚC khi quét tìm phép chép ngược: quét cho mọi phép tính là bậc ba theo số vòng
                if *bin != want || a.local != counter || !a.projection.is_empty() {
                    return None;
                }
                let back = statements().any(|st| {
                    matches!(&st.kind, StatementKind::Assign(p, Rvalue::Use(Operand::Copy(v) | Operand::Move(v)))
                        if p.local == counter && p.projection.is_empty() && v.local == t.local)
                });
                back.then_some((d.local, d.projection.is_empty()))
            });
            let Some((step, whole)) = step else {
                continue;
            };
            // `nums[k]`, `self.left`: bước không phải cả một biến nên không có tên để viết vào điều kiện
            let name = user_name(&tx.body.locals[step.index()].kind).filter(|_| whole);
            // điều kiện đã so bước với một hằng (`d > 0`) thì không nhắc lại
            if cs.iter().any(|c| {
                matches!(&c.kind, ExprKind::Binary { lhs, rhs, .. }
                    if (tx.local_of(lhs) == Some(step) && matches!(rhs.kind, ExprKind::Lit(_)))
                        || (tx.local_of(rhs) == Some(step) && matches!(lhs.kind, ExprKind::Lit(_))))
            }) {
                continue;
            }
            let (d, bind) = match name {
                Some(n) => (n, ""),
                None => ("d", "đặt bước vào một biến `d ≔ …;` rồi "),
            };
            return format!(
                "; biến đếm tiến bằng một bước không phải hằng, bộ kiểm cần thấy bước ấy lớn hơn 0: {bind}thêm `∧ {d} > 0` vào điều kiện, hoặc `⎇ {d} <= 0 {{ ⊠; }}` trước phép cộng/trừ"
            );
        }
    }
    String::new()
}

/// Điều kiện đọc biến qua `*p`: bộ kiểm không theo dõi được, chỉ cách chép ra biến cục bộ. CHỈ đổi thông báo.
fn deref_counter_hint(cond: &Expr) -> &'static str {
    let mut work = vec![cond];
    while let Some(e) = work.pop() {
        match &e.kind {
            ExprKind::Binary { lhs, rhs, .. } => work.extend([&**rhs, &**lhs]),
            ExprKind::Unary {
                op: UnaryOp::Deref, ..
            } => {
                return "; bộ kiểm chưa theo dõi biến đọc qua `*p`: nếu `*p` là biến đếm thì chép ra biến `μi ≔ *p;`, lặp trên `i`, rồi ghi `*p ← i;`; nếu chỉ là cận thì chép `m ≔ *p;` trước vòng";
            }
            ExprKind::Unary { operand, .. } => work.push(operand),
            _ => {}
        }
    }
    ""
}

/// Điều kiện đọc `a.len()` của một `&![T]` mà thân hàm ghi phần tử: bộ kiểm hiện quên độ dài sau phép ghi (cờ R9 §2), chỉ cách lưu nó
/// vào một biến trước vòng. CHỈ đổi thông báo.
fn written_len_hint(tx: &Tx<'_>, cond: &Expr) -> String {
    use gt_mir::StatementKind;
    let written_name = |base: &Expr| {
        let l = tx.local_of(base)?;
        let decl = &tx.body.locals[l.index()];
        let name = user_name(&decl.kind)?;
        let written = matches!(decl.ty, gt_types::Ty::Ref(true, _))
            && tx.body.blocks.iter().flat_map(|bb| &bb.statements).any(|st| {
                matches!(&st.kind, StatementKind::Assign(p, _) if p.local == l && !p.projection.is_empty())
            });
        written.then_some(name)
    };
    method_calls(cond)
        .into_iter()
        .filter(|(_, method)| *method == "len")
        .find_map(|(base, _)| written_name(base))
        .map_or_else(String::new, |name| {
            format!(
                "; ghi phần tử qua `&!` hiện có thể làm bộ kiểm quên độ dài: đặt `n ≔ {name}.len();` trước vòng rồi so với `n`"
            )
        })
}

/// Tham số `&!` tới struct của thân: tên của nó.
fn mut_struct_params<'a>(t: &TypesOutput, b: &'a Body) -> impl Iterator<Item = (Local, &'a str)> {
    let adts = &t.db.adts;
    // `Vec`, `Text`… của prelude không phải "struct giữ vị trí" của người viết
    let own = |def: gt_resolve::DefId| match t.defs().get(def.index()) {
        Some(d) => !d.path.starts_with("$prelude::"),
        None => false,
    };
    (1..=b.arg_count).filter_map(move |i| {
        let d = &b.locals[i];
        let gt_types::Ty::Ref(true, inner) = &d.ty else {
            return None;
        };
        let gt_types::Ty::Adt(def, _) = &**inner else {
            return None;
        };
        let is_struct = own(*def) && matches!(adts.get(def)?.kind, gt_types::AdtKind::Struct(_));
        match &d.kind {
            LocalKind::Arg(Some(n)) if is_struct => Some((Local(i as u32), n.as_str())),
            _ => None,
        }
    })
}

/// Lời nhắc cho vị trí giữ trong `p: &!Parser` (AI_GUIDE §5). CHỈ đổi thông báo.
fn position_hint(name: &str) -> String {
    format!(
        "; `{name}` là `&!` struct: sau khi đưa `{name}` cho một lời gọi, bộ kiểm không biết các trường của nó nữa. Truyền vị trí vào và trả vị trí ra (`ƒ f(src: &[u8], from: usize) → R`), rồi `μq ≔ r.pos; ⎇ q <= pos {{ ⊠; }} pos ← q;` (AI_GUIDE §5, bộ phân tích đệ quy xuống)"
    )
}

/// Lời nhắc theo hình dạng biến thể `↓` ở lời gọi đệ quy bị bác (ADR-M8-46). CHỈ đổi thông báo.
fn variant_hint(caller: &Body, variant: &Term) -> String {
    let mut vars = Vec::new();
    variant.vars(&mut vars);
    // `a.len()` với `a: &![T]` mà thân mượn `&!` chính `a` (ghi phần tử, hoặc đưa cho lời gọi): độ dài bị quên
    let lost = vars.iter().filter(|v| **v >= LEN_BASE).find_map(|v| {
        let i = (*v - LEN_BASE) as usize;
        let l = caller.locals.get(i)?;
        let LocalKind::Arg(Some(name)) = &l.kind else {
            return None;
        };
        let lent = caller
            .borrows
            .iter()
            .any(|b| b.kind == gt_mir::BorrowKind::Unique && b.place.local.index() == i);
        (matches!(l.ty, gt_types::Ty::Ref(true, _)) && lent).then_some(name)
    });
    if let Some(a) = lost {
        return format!(
            "; `↓` dùng `{a}.len()` mà hàm ghi qua `{a}` (hoặc đưa `{a}` cho lời gọi): sau đó bộ kiểm không còn biết độ dài `{a}`. Nhận độ dài làm tham số `n: usize`, rồi dùng `n` trong `↓`, điều kiện dừng và điều kiện chặn chỉ số"
        );
    }
    if has_difference(variant) {
        return "; ở lời gọi phải chứng minh được cả hai: biến thể nhỏ đi, và ≥ 0 kể cả khi hàm được gọi thoát ngay. Đặt điều kiện đó ngay trước lời gọi, ví dụ `⎇ j < a.len() { f(a, j) }`".to_string();
    }
    String::new()
}

fn has_difference(t: &Term) -> bool {
    if matches!(t, Term::Sub(..) | Term::Neg(_)) {
        return true;
    }
    matches!(t, Term::Add(a, b) | Term::Mul(a, b) if has_difference(a) || has_difference(b))
}

/// Điều kiện đọc một trường của tham số `&!` struct mà thân còn mượn lại `&!` chính nó (đưa cho lời gọi).
fn loop_position_hint(tx: &Tx<'_>, cond: &Expr) -> String {
    let mut work = vec![cond];
    while let Some(e) = work.pop() {
        match &e.kind {
            ExprKind::Binary { lhs, rhs, .. } => work.extend([&**rhs, &**lhs]),
            ExprKind::Unary { operand, .. } => work.push(operand),
            ExprKind::Index { base, .. } => work.push(base),
            ExprKind::Field { base, .. } => {
                let Some(l) = tx.local_of(base) else {
                    work.push(base);
                    continue;
                };
                let lent = tx
                    .body
                    .borrows
                    .iter()
                    .any(|b| b.kind == gt_mir::BorrowKind::Unique && b.place.local == l);
                if let Some((_, name)) = mut_struct_params(tx.t, tx.body).find(|(p, _)| *p == l)
                    && lent
                {
                    return position_hint(name) + COUNT_HINT;
                }
            }
            ExprKind::Call { callee, .. } => work.push(callee),
            _ => {}
        }
    }
    String::new()
}

/// Lời nhắc của một vòng `⟳` tự suy: hình dạng cận, `⊡` quanh vòng con, rồi nhiên liệu (trừ cận tích).
fn inferred_hint(shape: &str, around_inner: bool) -> String {
    let mut s = shape.to_string();
    if around_inner {
        s.push_str(CONTINUE_HINT);
    }
    if !shape.starts_with(PRODUCT_HINT) {
        s.push_str(FUEL_HINT);
    }
    s
}

/// Số vòng tối đa của một thân còn được chứng minh lại trên bản viết lại (ADR-M8-35/36/37): mỗi lượt là một lần phân tích cả thân, ở hàm 60 vòng làm
/// check chậm gần gấp đôi.
const MAX_RETRY_LOOPS: usize = 32;

/// Thân "quên sau lời gọi" đã qua bộ soát độc lập (ADR-M8-39).
fn checked_forget(t: &TypesOutput, b: &Body) -> Option<Body> {
    havoc::forget_at_calls(t, b).filter(|h| step_check::forgets_after_calls(t, b, h))
}

const COUNT_HINT: &str = ". Vòng lặp còn đếm lượt được bằng một cận thật: `μleft ≔ <cận>;` trước vòng (số phần tử còn lại, hay độ dài nguồn), điều kiện thêm `∧ left > 0usize`, viết `↓ left`, và trên mọi đường qua thân `left ← left - 1usize;`";

const COMPUTED_HINT: &str = "; một vế của điều kiện là phép tính trên biến (vd `n + k`, `2u32 * n`), bộ kiểm không giữ được cận từ vế đó qua vòng lặp: nếu nó không đổi trong thân, đặt `m ≔ <vế đó>;` trước vòng rồi so với `m`. Nếu vế đó chứa chính biến đếm (`i + k <= n`), chuyển phần còn lại sang vế kia: kiểm `k <= n`, đặt `m ≔ n - k;` trước vòng rồi viết `i <= m`";

const PRODUCT_HINT: &str = "; điều kiện so một tích, bộ kiểm không suy được cận từ tích đó: thêm một cận tuyến tính vào điều kiện (vd `d <= n ∧ d * d <= n`)";

/// Vòng không có đại lượng giảm (đi theo liên kết, hàng đợi còn được thêm, chờ bên ngoài) chỉ qua được bằng bộ đếm.
const FUEL_HINT: &str = ". Nếu không có số nào giảm ở mọi lượt, dùng nhiên liệu: `μfuel ≔ 100000u64; ⟳ (…) ∧ fuel > 0u64 ↓ fuel { …; fuel ← fuel - 1u64; }` rồi `core::fuel_left(fuel);` (cạn thì abort)";

const EXIT_GUARD_HINT: &str = ". Thân đã có lối thoát bằng một phép so sánh: đưa điều ngược lại của nó lên đầu vòng (vd `⎇ n >= m { ⊠; }` thành `⟳ n < m { … }`) để bộ kiểm thử chứng minh";

const INFINITE_NEEDS_DIV: &str = "vòng lặp vô hạn `⟳ { … }` cần hiệu ứng `div` (hàm khai báo thiếu `div`). Muốn giữ hàm không có `div`: đưa điều kiện lên đầu vòng (`⟳ i < n { … }`), hoặc dùng nhiên liệu: `μfuel ≔ 100000u64; ⟳ fuel > 0u64 ↓ fuel { …; fuel ← fuel - 1u64; }` rồi `core::fuel_left(fuel);` (`⊠;` vẫn dùng được trong thân; cạn nhiên liệu thì abort)";

/// Điều kiện không cho ứng viên nào mà lại gọi hàm (`⟳ on_board(r, f)`): cận nằm trong thân hàm kia, bộ kiểm không đọc. CHỈ đổi thông báo.
fn call_in_cond_hint(cond: &Expr) -> String {
    let mut cs = Vec::new();
    conjuncts(cond, &mut cs);
    let name = cs.iter().find_map(|c| {
        let c = match &c.kind {
            ExprKind::Unary { operand, .. } => operand,
            _ => *c,
        };
        match &c.kind {
            ExprKind::Call { callee, .. } => match &callee.kind {
                ExprKind::Path(p) => match p.segments.last().map(|s| &s.kind) {
                    Some(gt_ast::SegmentKind::Name(n)) => Some(n.clone()),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        }
    });
    name.map_or_else(String::new, |n| {
        format!("; điều kiện gọi `{n}`, mà bộ kiểm không đọc cận từ thân hàm được gọi: viết thẳng phép so sánh vào điều kiện, hoặc thêm một cận đếm lượt (`μleft ≔ <cận>; ⟳ left > 0u32 ∧ {n}(…) ↓ left {{ left ← left - 1u32; … }}`)")
    })
}

/// Lời nhắc thêm vào E0701/E0702 khi dạng điều kiện là nguyên nhân hay gặp. CHỈ đổi thông báo, không đổi nhận hay bác.
fn cond_hint(cond: &Expr) -> &'static str {
    let mut cs = Vec::new();
    conjuncts(cond, &mut cs);
    let has = |want: BinaryOp| {
        cs.iter()
            .any(|c| matches!(&c.kind, ExprKind::Binary { op, .. } if *op == want))
    };
    if has(BinaryOp::Or) {
        "; điều kiện dùng `∨`, bộ kiểm chỉ tự suy cho `∨` của đúng hai phép so sánh: viết `↓ (n - i) + (m - j)`, hoặc tách thành hai vòng nối tiếp (`⟳ i < n { … } ⟳ j < m { … }`)"
    } else if has(BinaryOp::Ne) {
        "; `≠` không cho cận: đổi `i ≠ n` thành `i < n`, hoặc thêm `↓ n - i`"
    } else {
        ""
    }
}

/// ADR-M8-19: điều kiện `y < x` (hay `x > y`) và trong hàm có `x ← y` (lặp kiểu Newton) ⇒ thêm ứng viên `x`: phía lớn nhận phía nhỏ hơn hẳn.
/// Chỉ là ứng viên: M7 vẫn phải chứng minh `x` giảm nghiêm ngặt qua mỗi vòng và không âm. Lọc theo `x ← y` để hàm khác không tốn thêm biến bóng.
fn next_value_candidate(tx: &Tx<'_>, cond: &Expr) -> Option<Term> {
    use gt_mir::{Operand, Rvalue, StatementKind};
    let mut cs = Vec::new();
    conjuncts(cond, &mut cs);
    cs.into_iter().find_map(|c| {
        let ExprKind::Binary { op, lhs, rhs } = &c.kind else {
            return None;
        };
        let (small, big) = match op {
            BinaryOp::Lt => (lhs, rhs),
            BinaryOp::Gt => (rhs, lhs),
            _ => return None,
        };
        let (small, big) = (tx.local_of(small)?, tx.local_of(big)?);
        if !tx.is_int_local(small) || !tx.is_int_local(big) {
            return None;
        }
        let takes = tx.body.blocks.iter().flat_map(|bb| &bb.statements).any(|st| {
            matches!(&st.kind, StatementKind::Assign(p, Rvalue::Use(Operand::Copy(o) | Operand::Move(o)))
                if p.local == big && p.projection.is_empty() && o.local == small && o.projection.is_empty())
        });
        takes.then(|| Term::var(big.index() as VarId))
    })
}

/// ADR-M8-08: `a < x / c`, `a <= x / c` ⇒ ứng viên `x − a` (thương không lớn hơn số bị chia không âm).
/// Chỉ là ứng viên: M7 phải chứng minh giảm và không âm, nên không cần kiểm toán tử hay số chia ở đây.
fn quotient_candidate(tx: &mut Tx<'_>, lhs: &Expr, rhs: &Expr) -> Option<Term> {
    let ExprKind::Binary {
        op: BinaryOp::Div,
        lhs: dividend,
        ..
    } = &rhs.kind
    else {
        return None;
    };
    Some(Term::sub(tx.term(dividend)?, tx.term(lhs)?))
}

/// Một vế so sánh đọc được, vế kia không (tích hai biến, lời gọi, trường của trường…): chỉ cách đặt cận vào một biến.
fn bound_hint(tx: &mut Tx<'_>, cond: Option<&Expr>) -> &'static str {
    let const_hint = tx.const_hint();
    if !const_hint.is_empty() {
        return const_hint;
    }
    let mut cs = Vec::new();
    if let Some(c) = cond {
        conjuncts(c, &mut cs);
    }
    let one_side = cs.iter().any(|c| {
        matches!(&c.kind, ExprKind::Binary {
            op,
            lhs,
            rhs,
        } if is_order(*op) && tx.term(lhs).is_some() != tx.term(rhs).is_some())
    });
    if one_side {
        ". Một vế của phép so sánh quá phức tạp để theo dõi; nếu nó không đổi trong thân, đặt `m ≔ <vế đó>;` trước vòng rồi so với `m`"
    } else {
        ""
    }
}

/// Điều kiện `while` là MỘT cờ bool (`⟳ go`, `⟳ ¬done`) ⇒ suy ứng viên từ các
/// phép so sánh được GÁN vào cờ (`go ← i < n`, kể cả qua biến tạm của lối tắt `a ∧ b`). Chỉ là ứng viên: M7 vẫn phải chứng minh như mọi ứng viên khác.
fn flag_candidates(tx: &Tx<'_>, cond: &Expr) -> Vec<Term> {
    use gt_mir::{BinOp, Const, Operand, Rvalue, StatementKind, UnOp};
    let (e, neg0) = match &cond.kind {
        ExprKind::Unary {
            op: UnaryOp::Not,
            operand,
        } => (&**operand, true),
        _ => (cond, false),
    };
    let Some(flag) = tx.local_of(e) else {
        return Vec::new();
    };
    if !matches!(tx.body.locals[flag.index()].ty, gt_types::Ty::Bool) {
        return Vec::new();
    }
    let op_term = |o: &Operand| -> Option<Term> {
        match o {
            Operand::Copy(p) | Operand::Move(p) if p.projection.is_empty() => tx
                .is_int_local(p.local)
                .then(|| Term::var(p.local.index() as VarId)),
            Operand::Const(Const::Int { bits, .. }) => i128::try_from(*bits)
                .ok()
                .filter(|v| *v <= i128::from(i64::MAX))
                .map(Term::int),
            _ => None,
        }
    };
    let mut out: Vec<Term> = Vec::new();
    let mut work: Vec<(Local, bool)> = vec![(flag, neg0)];
    let mut seen: BTreeSet<(u32, bool)> = BTreeSet::new();
    while let Some((l, neg)) = work.pop() {
        if !seen.insert((l.index() as u32, neg)) || seen.len() > 64 {
            continue;
        }
        for bb in &tx.body.blocks {
            for st in &bb.statements {
                let StatementKind::Assign(pl, rv) = &st.kind else {
                    continue;
                };
                if pl.local != l || !pl.projection.is_empty() {
                    continue;
                }
                match rv {
                    Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) if p.projection.is_empty() => {
                        work.push((p.local, neg));
                    }
                    Rvalue::UnaryOp(UnOp::Not, Operand::Copy(p) | Operand::Move(p))
                        if p.projection.is_empty() =>
                    {
                        work.push((p.local, !neg));
                    }
                    Rvalue::BinaryOp(op, a, b) => {
                        let (Some(a), Some(b)) = (op_term(a), op_term(b)) else {
                            continue;
                        };
                        // cờ đúng ⇔ so sánh (neg = false) hoặc ⇔ phủ định của nó (neg = true)
                        let op = match (op, neg) {
                            (BinOp::Lt, false) | (BinOp::Ge, true) => BinOp::Lt,
                            (BinOp::Le, false) | (BinOp::Gt, true) => BinOp::Le,
                            (BinOp::Gt, false) | (BinOp::Le, true) => BinOp::Gt,
                            (BinOp::Ge, false) | (BinOp::Lt, true) => BinOp::Ge,
                            _ => continue,
                        };
                        let m = match op {
                            BinOp::Lt => Term::sub(b, a),
                            BinOp::Le => Term::add(Term::sub(b, a), Term::int(1)),
                            BinOp::Gt => Term::sub(a, b),
                            _ => Term::add(Term::sub(a, b), Term::int(1)),
                        };
                        if !out.contains(&m) {
                            out.push(m);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    out.truncate(4);
    out
}

fn mk(t: &TypesOutput, code: &str, node: NodeId, span: Span, msg: String) -> Diagnostic {
    let c = Code::parse(code).unwrap_or_else(|_| Code::parse("E9901").expect("E9901 hợp lệ"));
    Diagnostic::new(c, &t.file_name(node), span, msg)
}

/// FB-G2-01 (Gemini R2): chu trình KHỞI TẠO/ĐỌC qua `□`/`■`. Thân `□` chạy lại MỖI lần đọc (được hạ thành lời gọi), thân `■` chạy một lần lúc khởi tạo:
/// nếu từ thân của nó tới được chính nó (qua lời gọi hàm, đọc `□`/`■` khác, hàm dùng như giá trị) thì đệ quy vô hạn / vòng khởi tạo — không có biến thể để
/// chứng minh dừng. Đồ thị mức NÚT (bảo thủ: phương thức trait chưa cụ thể ⇒ cạnh tới mọi impl cùng tên). Mọi SCC có chu trình chứa một nút `□`/`■` ⇒ E0703.
fn const_cycles(t: &TypesOutput, m: &MirOutput, bag: &mut Diagnostics) {
    let bodies: Vec<&Body> = m
        .bodies
        .iter()
        .filter(|b| matches!(b.kind, BodyKind::Fn | BodyKind::Const | BodyKind::Static))
        .collect();
    let by_node: BTreeMap<NodeId, usize> = bodies
        .iter()
        .enumerate()
        .map(|(i, b)| (b.node, i))
        .collect();
    // FB-P2-07: kiểm `⊳`/`⊲` lúc chạy (chèn sau M8) chạy thân hợp đồng mỗi lần gọi hàm ⇒ cạnh của thân hợp đồng gộp vào nút hàm sở hữu (như FB-C35)
    let mut contracts: BTreeMap<NodeId, Vec<&Body>> = BTreeMap::new();
    for b in &m.bodies {
        if matches!(b.kind, BodyKind::Pre | BodyKind::Post) {
            contracts.entry(b.sig_node).or_default().push(b);
        }
    }
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); bodies.len()];
    let mut self_loop = vec![false; bodies.len()];
    // V3-12b: đích gọi nằm TRONG thân hợp đồng của hàm i (không có nghĩa vụ biến thể trên các cạnh này)
    let mut contract_targets: Vec<BTreeSet<NodeId>> = vec![BTreeSet::new(); bodies.len()];
    for (i, owner) in bodies.iter().enumerate() {
        let mut targets: BTreeSet<NodeId> = BTreeSet::new();
        let mut srcs: Vec<&Body> = vec![*owner];
        if matches!(owner.kind, BodyKind::Fn)
            && let Some(cs) = contracts.get(&owner.node)
        {
            srcs.extend(cs.iter().copied());
        }
        for (si, b) in srcs.into_iter().enumerate() {
            let mut visit = |o: &gt_mir::Operand| match o {
                gt_mir::Operand::Const(gt_mir::Const::Item { node, .. })
                | gt_mir::Operand::Const(gt_mir::Const::FnItem { node, .. }) => {
                    targets.insert(*node);
                    if si > 0 {
                        contract_targets[i].insert(*node);
                    }
                }
                _ => {}
            };
            let mut calls: Vec<&Callee> = Vec::new();
            let mut drop_targets: Vec<NodeId> = Vec::new();
            for bb in &b.blocks {
                for st in &bb.statements {
                    if let gt_mir::StatementKind::Assign(_, rv) = &st.kind {
                        use gt_mir::Rvalue as R;
                        match rv {
                            R::Use(o)
                            | R::Repeat(o, _)
                            | R::Cast(o, _)
                            | R::CastFits(o, _)
                            | R::UnaryOp(_, o) => visit(o),
                            R::BinaryOp(_, a, c) | R::CheckedBinaryOp(_, a, c) => {
                                visit(a);
                                visit(c);
                            }
                            R::Aggregate(_, v) => v.iter().for_each(&mut visit),
                            R::Ref(..) | R::Len(_) | R::Discriminant(_) => {}
                        }
                    }
                }
                if let Some(tm) = &bb.terminator {
                    match &tm.kind {
                        TerminatorKind::Call { callee, args, .. } => {
                            args.iter().for_each(&mut visit);
                            calls.push(callee);
                        }
                        TerminatorKind::SwitchInt { discr, .. } => visit(discr),
                        TerminatorKind::Assert { cond, .. } => visit(cond),
                        // V4-03: `Drop` gọi NGẦM `drop` người dùng của mọi phần của giá trị ⇒ cạnh tới các `drop` đó (cùng luật với đồ thị gọi của M8:
                        // kiểu cụ thể ⇒ đúng các `drop` của glue; kiểu còn tham số/glue lỗi/không biết kiểu ⇒ MỌI `drop` người dùng, fail-closed)
                        TerminatorKind::Drop { place, .. } if !t.db.user_drops.is_empty() => {
                            let glue = gt_mir::types::place_ty(b, place)
                                .filter(|ty| !ty.has_param() && !ty.has_infer())
                                .and_then(|ty| t.db.drop_glue(&ty).ok());
                            match glue {
                                Some(g) => g.calls(&mut drop_targets),
                                None => drop_targets.extend(t.db.user_drops.values().copied()),
                            }
                        }
                        _ => {}
                    }
                }
            }
            for n in drop_targets {
                targets.insert(n);
                if si > 0 {
                    contract_targets[i].insert(n);
                }
            }
            for c in calls {
                match c {
                    Callee::Fn { node, .. } => {
                        targets.insert(*node);
                        if si > 0 {
                            contract_targets[i].insert(*node);
                        }
                    }
                    Callee::TraitMethod {
                        trait_def,
                        member,
                        self_ty,
                        generics,
                    } => {
                        let resolved = (!self_ty.has_param() && !self_ty.has_infer())
                            .then(|| {
                                t.db.resolve_trait_method(*trait_def, *member, self_ty, generics)
                            })
                            .flatten();
                        if let Some((n2, _)) = resolved {
                            targets.insert(n2);
                            if si > 0 {
                                contract_targets[i].insert(n2);
                            }
                        } else {
                            let name =
                                t.db.traits
                                    .get(trait_def)
                                    .and_then(|td| td.members.get(*member))
                                    .map(|mm| mm.name.clone());
                            if let Some(name) = &name {
                                for n2 in t.db.trait_method_nodes(*trait_def, Some(name)) {
                                    targets.insert(n2);
                                    if si > 0 {
                                        contract_targets[i].insert(n2);
                                    }
                                }
                            }
                        }
                    }
                    Callee::Value(_) => {}
                }
            }
        }
        for n in targets {
            if let Some(&j) = by_node.get(&n) {
                if j == i {
                    self_loop[i] = true;
                }
                adj[i].push(j);
            }
        }
    }
    let comp = sccs(bodies.len(), &adj);
    let mut size: BTreeMap<usize, usize> = BTreeMap::new();
    for c in &comp {
        *size.entry(*c).or_insert(0) += 1;
    }
    for (i, b) in bodies.iter().enumerate() {
        if matches!(b.kind, BodyKind::Fn) {
            // V3-12b: hàm đệ quy QUA thân `⊳`/`⊲` của chính nó: cạnh hợp đồng không có nghĩa vụ giảm biến thể ⇒ từ chối (fail-closed)
            let via_contract = contract_targets[i]
                .iter()
                .filter_map(|n| by_node.get(n))
                .any(|&j| comp[j] == comp[i] && (j == i || size[&comp[i]] > 1));
            if via_contract {
                bag.push(mk(
                    t,
                    "E0703",
                    b.node,
                    b.span,
                    format!(
                        "`{}` đệ quy qua thân hợp đồng `⊳`/`⊲` của chính nó (hoặc của một hàm cùng chu trình): cạnh hợp đồng không có nghĩa vụ giảm biến thể `↓`",
                        b.key
                    ),
                ));
            }
            continue;
        }
        if size[&comp[i]] > 1 || self_loop[i] {
            bag.push(mk(
                t,
                "E0703",
                b.node,
                b.span,
                format!(
                    "`{}` thuộc một chu trình khởi tạo/đọc (từ thân của nó tới được chính nó qua hàm hoặc `□`/`■` khác): không có biến thể để chứng minh dừng",
                    b.key
                ),
            ));
        }
    }
}

/// ADR-M8-44: thay ứng viên của vòng `head` bằng ứng viên từ lối thoát trong thân rồi phân tích lại.
fn retry_with_exit_guard(
    b: &Body,
    head: u32,
    info: &ProgInfo,
    prover: &mut (dyn Prover + Send),
) -> bool {
    let at = gt_mir::BasicBlock(head);
    let Some((region, _)) = drain::natural_loop(b, at) else {
        return false;
    };
    let Some(old) = info.loops.get(&b.key) else {
        return false;
    };
    let Some(first) = old.iter().find(|sp| sp.head == head) else {
        return false;
    };
    let new: Vec<LoopSpec> = exit_guard::candidates(b, |i| region.contains(&i))
        .into_iter()
        .filter(|c| old.iter().all(|sp| sp.head != head || sp.term != *c))
        .zip(0u32..)
        .map(|(term, cand)| {
            let mut vars = Vec::new();
            term.vars(&mut vars);
            vars.sort_unstable();
            vars.dedup();
            LoopSpec {
                cand,
                term,
                vars,
                ..first.clone()
            }
        })
        .collect();
    if new.is_empty() {
        return false;
    }
    let mut specs: Vec<LoopSpec> = old.iter().filter(|sp| sp.head != head).cloned().collect();
    specs.extend(new);
    let mut with = info.clone();
    with.loops.insert(b.key.clone(), specs);
    let mut rep = analyze_body(b, &with, prover);
    retry_with_named_call_results(b, &with, prover, &mut rep);
    all_discharged(&rep, head, true)
}

/// Số biến bóng thân `key` cần: M7 cấp MỘT biến cho mỗi (đầu vòng, biến), các ứng viên của cùng vòng dùng chung.
fn ghost_need(info: &ProgInfo, key: &str) -> usize {
    info.loops
        .get(key)
        .into_iter()
        .flatten()
        .flat_map(|sp| sp.vars.iter().map(|v| (sp.head, *v)))
        .collect::<BTreeSet<_>>()
        .len()
}

/// ADR-M8-14: phân tích lại thân với mọi vòng `∨` của nó đã tách. `None` khi không tách được vòng nào. Không bỏ lượt này theo tổng số biến
/// bóng của thân: vòng đứng trước vẫn đủ biến khi vòng đứng sau thiếu, và vòng thiếu biến vẫn có thể qua bằng ứng viên khác.
/// Báo cáo của thân đã tách: (báo cáo, đầu vòng đã tách, đầu vòng mà phán quyết dùng được).
type SplitReport = (BodyReport, BTreeSet<u32>, BTreeSet<u32>);

fn split_report(
    b: &Body,
    or_loops: &BTreeSet<(String, u32)>,
    info: &ProgInfo,
    prover: &mut dyn Prover,
) -> Option<SplitReport> {
    let mut body = b.clone();
    let mut heads = BTreeSet::new();
    for (_, head) in or_loops.iter().filter(|(k, _)| k == &b.key) {
        if let Some(next) = split::split_at_entry(&body, gt_mir::BasicBlock(*head)) {
            body = next;
            heads.insert(*head);
        }
    }
    if heads.is_empty() {
        return None;
    }
    let good = copy_check::faithful_heads(b, &body);
    Some((analyze_body(&body, info, prover), heads, good))
}

/// Nghĩa vụ của M8: biến thể vòng lặp hoặc lời gọi đệ quy.
fn is_open_termination(j: &Judged) -> bool {
    (j.tag.is_some() || is_recursive_call(j)) && !matches!(j.status, Status::Discharged { .. })
}

/// ADR-M8-21 (FB-CALLTEMP-1): miền quan hệ chỉ theo dõi biến có tên, nên `i ← adv(i) + 1` mất `⊲ result >= at` còn
/// `e ≔ adv(i); i ← e + 1` thì giữ. Khi còn nghĩa vụ dừng chưa được giải, phân tích thêm một lượt với biến tạm nhận kết quả lời gọi
/// được coi là biến bất biến có tên (đúng chương trình người dùng viết được). Chỉ LẤY THÊM phán quyết đã giải của cùng nghĩa vụ, nên
/// không nghĩa vụ nào đang qua bị mất (kể cả khi lượt sau đầy `ZONE_MAX_VARS`).
fn retry_with_named_call_results(
    b: &Body,
    info: &ProgInfo,
    prover: &mut dyn Prover,
    rep: &mut BodyReport,
) {
    if !rep.judged.iter().any(is_open_termination) {
        return;
    }
    let temps: BTreeSet<Local> = b
        .blocks
        .iter()
        .filter_map(|bb| match bb.terminator.as_ref().map(|x| &x.kind) {
            Some(TerminatorKind::Call { dest, .. }) if dest.projection.is_empty() => {
                Some(dest.local)
            }
            _ => None,
        })
        .filter(|&l| {
            let d = &b.locals[l.index()];
            matches!(d.kind, LocalKind::Temp) && matches!(d.ty, gt_types::Ty::Int(_))
        })
        .collect();
    if temps.is_empty() {
        return;
    }
    let mut body = b.clone();
    for &l in &temps {
        let d = &mut body.locals[l.index()];
        d.mutable = false;
        d.kind = LocalKind::User {
            name: format!("_{}", l.0),
            id: gt_resolve::LocalId {
                owner: b.node,
                index: u32::MAX - l.0,
            },
        };
    }
    let named = analyze_body(&body, info, prover);
    if named.judged.len() != rep.judged.len() {
        return;
    }
    for (old, new) in rep.judged.iter_mut().zip(named.judged) {
        if is_open_termination(old)
            && matches!(new.status, Status::Discharged { .. })
            && old.node == new.node
            && old.tag == new.tag
        {
            old.status = new.status;
        }
    }
}

/// Chỉ đọc phán quyết biến thể của vòng `head`. Tập nghĩa vụ rỗng KHÔNG phải bằng chứng. Ứng viên tự suy: chỉ cần MỘT ứng viên
/// được giải trên mọi cạnh lùi; `↓` người viết: mọi nghĩa vụ.
fn all_discharged(rep: &BodyReport, head: u32, inferred: bool) -> bool {
    let mut cands: BTreeMap<u32, bool> = BTreeMap::new();
    for j in &rep.judged {
        if let Some((h, c)) = j.tag
            && h == head
        {
            let e = cands.entry(c).or_insert(true);
            *e &= matches!(j.status, Status::Discharged { .. });
        }
    }
    if inferred {
        cands.values().any(|v| *v)
    } else {
        !cands.is_empty() && cands.values().all(|v| *v)
    }
}

/// Tarjan lặp: trả về số hiệu thành phần liên thông mạnh của từng đỉnh.
fn sccs(n: usize, adj: &[Vec<usize>]) -> Vec<usize> {
    let mut index = vec![usize::MAX; n];
    let mut low = vec![0usize; n];
    let mut on = vec![false; n];
    let mut comp = vec![usize::MAX; n];
    let mut stack: Vec<usize> = Vec::new();
    let mut next = 0usize;
    let mut ncomp = 0usize;
    for root in 0..n {
        if index[root] != usize::MAX {
            continue;
        }
        let mut work: Vec<(usize, usize)> = vec![(root, 0)];
        index[root] = next;
        low[root] = next;
        next += 1;
        stack.push(root);
        on[root] = true;
        while let Some((v, i)) = work.pop() {
            if i < adj[v].len() {
                work.push((v, i + 1));
                let w = adj[v][i];
                if index[w] == usize::MAX {
                    index[w] = next;
                    low[w] = next;
                    next += 1;
                    stack.push(w);
                    on[w] = true;
                    work.push((w, 0));
                } else if on[w] {
                    low[v] = low[v].min(index[w]);
                }
            } else {
                if low[v] == index[v] {
                    while let Some(w) = stack.pop() {
                        on[w] = false;
                        comp[w] = ncomp;
                        if w == v {
                            break;
                        }
                    }
                    ncomp += 1;
                }
                if let Some(&(p, _)) = work.last() {
                    low[p] = low[p].min(low[v]);
                }
            }
        }
    }
    comp
}

/// Các đích của một lời gọi trait, gom trên mọi instance của thân gọi. `unknown`: có instance không giải được.
#[derive(Default)]
struct TraitSite {
    targets: Vec<Target>,
    unknown: bool,
}

impl TraitSite {
    fn unique(&self) -> Option<&Target> {
        match self.targets.as_slice() {
            [one] if !self.unknown => Some(one),
            _ => None,
        }
    }
}

/// Lời gọi trait mà đồ thị instance đã xét: theo vị trí `(hàm gọi, khối)`, và theo `(hàm gọi, instance)` để biết mỗi instance chọn đích nào.
#[derive(Default)]
struct TraitSites {
    by_block: BTreeMap<(NodeId, usize), TraitSite>,
    by_instance: BTreeMap<(NodeId, usize), Vec<(usize, Target)>>,
}

type Target = (NodeId, Vec<gt_types::Ty>);

/// ADR-M8-34: số bộ đích khác nhau tối đa của một hàm mà M8 kiểm từng bộ một.
const MAX_TARGET_SETS: usize = 16;

/// ADR-M8-33/34: kết quả đổi lời gọi trait trên bản sao của M8.
#[derive(Default)]
struct TraitPlan {
    /// thân thay thân gốc (lời gọi có một đích đã thành gọi thẳng)
    bodies: BTreeMap<NodeId, Body>,
    /// hàm có nhiều bộ đích: một bản thân cho mỗi bộ, chỉ dùng để kiểm biến thể của lời gọi đệ quy
    copies: Vec<Body>,
    /// lời gọi trait đã có bản sao kiểm thay: cạnh của nó được tính là trực tiếp
    covered: BTreeSet<(NodeId, usize)>,
    /// hàm vượt trần: số bộ đích
    over: BTreeMap<NodeId, usize>,
}

/// ADR-M8-33/34: phần thêm cho E0703 khi một lời gọi trait trên vòng có hơn một đích mà M8 không tách được. Tên đích được sắp theo chữ để lời
/// báo không phụ thuộc thứ tự tệp. Chuỗi rỗng khi lý do E0703 không phải thế.
fn several_targets_note(
    bodies: &[&Body],
    by_node: &BTreeMap<NodeId, usize>,
    graph: &NodeGraph,
    sites: &TraitSites,
    plan: &TraitPlan,
    i: usize,
) -> String {
    let node = bodies[i].node;
    for (at, site) in sites.by_block.range((node, 0)..=(node, usize::MAX)) {
        let on_cycle = site.targets.iter().any(|(n, _)| {
            by_node
                .get(n)
                .is_some_and(|&j| graph.recursive[j] && graph.comp[j] == graph.comp[i])
        });
        if !on_cycle || site.targets.len() < 2 || plan.covered.contains(at) {
            continue;
        }
        let names: BTreeSet<String> = site
            .targets
            .iter()
            .filter_map(|(n, _)| by_node.get(n).map(|&j| format!("`{}`", bodies[j].key)))
            .collect();
        let many = if names.len() == 1 {
            " (với nhiều đối số kiểu)"
        } else {
            ""
        };
        let rest = names.len().saturating_sub(4);
        let mut shown = names.into_iter().take(4).collect::<Vec<_>>().join(", ");
        if rest > 0 {
            shown.push_str(&format!(" và {rest} đích khác"));
        }
        let why = match plan.over.get(&node) {
            Some(n) => format!(
                "hàm có {n} bộ đích khác nhau, quá trần {MAX_TARGET_SETS} bộ mà `↓` được kiểm từng bộ"
            ),
            None => "có instance chưa biết kiểu nên không kiểm được từng đích".to_string(),
        };
        return format!(". Một lời gọi trait trên vòng có nhiều đích: {shown}{many}; {why}");
    }
    String::new()
}

/// Đổi lời gọi trait ở khối `block` thành gọi thẳng `target`.
fn call_directly(body: &mut Body, block: usize, target: &Target) {
    if let Some(TerminatorKind::Call { callee, .. }) = body
        .blocks
        .get_mut(block)
        .and_then(|bb| bb.terminator.as_mut())
        .map(|x| &mut x.kind)
        && matches!(callee, Callee::TraitMethod { .. })
    {
        *callee = Callee::Fn {
            node: target.0,
            generics: target.1.clone(),
        };
    }
}

/// ADR-M8-33/34: với mỗi hàm có lời gọi trait trên chu trình mà mọi đích đã biết: một bộ đích thì đổi ngay trên thân; nhiều bộ (≤ trần) thì
/// thêm một bản thân cho mỗi bộ, đúng như thân đã đơn hình hoá của instance đó.
fn plan_trait_calls(
    bodies: &[&Body],
    by_node: &BTreeMap<NodeId, usize>,
    graph: &NodeGraph,
    sites: &TraitSites,
) -> TraitPlan {
    let mut eligible: BTreeMap<NodeId, BTreeSet<usize>> = BTreeMap::new();
    for ((node, block), site) in &sites.by_block {
        let Some(&i) = by_node.get(node) else {
            continue;
        };
        let known = !site.unknown && site.targets.iter().all(|(n, _)| by_node.contains_key(n));
        let on_cycle = site.targets.iter().any(|(n, _)| {
            by_node.get(n).is_some_and(|&j| {
                graph.recursive[i] && graph.recursive[j] && graph.comp[i] == graph.comp[j]
            })
        });
        if known && on_cycle {
            eligible.entry(*node).or_default().insert(*block);
        }
    }
    let mut plan = TraitPlan::default();
    for (node, blocks) in eligible {
        let Some(&i) = by_node.get(&node) else {
            continue;
        };
        let mut body = bodies[i].clone();
        for &block in &blocks {
            if let Some(target) = sites
                .by_block
                .get(&(node, block))
                .and_then(TraitSite::unique)
            {
                call_directly(&mut body, block, target);
            }
        }
        let multi: Vec<usize> = blocks
            .iter()
            .copied()
            .filter(|b| {
                sites
                    .by_block
                    .get(&(node, *b))
                    .is_some_and(|s| s.unique().is_none())
            })
            .collect();
        if !multi.is_empty() {
            let mut sets: Vec<Vec<(usize, Target)>> = Vec::new();
            for (_, choice) in sites.by_instance.range((node, 0)..=(node, usize::MAX)) {
                let set: Vec<(usize, Target)> = choice
                    .iter()
                    .filter(|(b, _)| multi.contains(b))
                    .cloned()
                    .collect();
                if !set.is_empty() && !sets.contains(&set) {
                    sets.push(set);
                }
            }
            if sets.len() > MAX_TARGET_SETS {
                plan.over.insert(node, sets.len());
            } else if !sets.is_empty() {
                for set in &sets {
                    let mut copy = body.clone();
                    for (block, target) in set {
                        call_directly(&mut copy, *block, target);
                    }
                    plan.copies.push(copy);
                }
                plan.covered.extend(multi.iter().map(|b| (node, *b)));
            }
        }
        plan.bodies.insert(node, body);
    }
    plan
}

/// Đồ thị gọi ở mức NÚT HÀM sau khi gộp instance: `recursive[i]` nút `i` có instance nằm trong chu trình; `comp[i]` số hiệu thành phần
/// (các nút cùng một SCC đệ quy chung số hiệu); `bad_indirect[i]` có cạnh gián tiếp (giá trị hàm/phương thức trait) nằm trong SCC của nó.
struct NodeGraph {
    comp: Vec<usize>,
    recursive: Vec<bool>,
    bad_indirect: Vec<bool>,
}

type Inst = (NodeId, Vec<gt_types::Ty>);

/// số lần phải lùi về đồ thị theo nút bảo thủ từ đầu tiến trình (đo đạc cho test: bộ sinh `term_graph` đòi 0)
static CONSERVATIVE_FALLBACKS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

#[must_use]
pub fn conservative_fallbacks() -> usize {
    CONSERVATIVE_FALLBACKS.load(std::sync::atomic::Ordering::SeqCst)
}

static DROP_TRAIT_EDGES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Chốt kiểm thử độ nhạy (ADR-033 phụ lục): bỏ MỌI cạnh phương thức trait của đồ thị instance (toàn tiến trình: M8 chạy ở luồng khác luồng
/// gọi; FAIL-OPEN cố ý, để chứng minh bộ sinh `term_graph` tự bắt được). KHÔNG dùng ngoài test.
pub fn set_drop_trait_edges_for_test(on: bool) {
    DROP_TRAIT_EDGES.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// Chốt phòng thủ: quá số nút này ⇒ không dựng đồ thị instance (lùi về bảo thủ).
const MAX_GRAPH_NODES: usize = 2 * gt_types::MAX_PROGRAM_INSTANCES;

static GRAPH_LIMIT_OVERRIDE: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
static FORCE_CONSERVATIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Chốt kiểm thử: đặt cận số nút của đồ thị instance (0 = mặc định). KHÔNG dùng ngoài test.
pub fn set_graph_limit_for_test(n: usize) {
    GRAPH_LIMIT_OVERRIDE.store(n, std::sync::atomic::Ordering::SeqCst);
}

/// Chốt kiểm thử: buộc lùi về đồ thị theo nút bảo thủ (để kiểm đường dự phòng). KHÔNG dùng ngoài test.
pub fn set_force_conservative_for_test(on: bool) {
    FORCE_CONSERVATIVE.store(on, std::sync::atomic::Ordering::SeqCst);
}

fn graph_limit() -> usize {
    match GRAPH_LIMIT_OVERRIDE.load(std::sync::atomic::Ordering::SeqCst) {
        0 => MAX_GRAPH_NODES,
        n => n,
    }
}

/// Đích của lời gọi trait khi `self_ty` (còn tham số) đúng bằng đầu đề của một impl của trait đó, hoặc là `Self` của trait chưa có impl.
fn own_head_target(
    t: &gt_types::TypesOutput,
    trait_def: gt_resolve::DefId,
    member: usize,
    self_ty: &gt_types::Ty,
    method_args: Vec<gt_types::Ty>,
) -> Option<(NodeId, Vec<gt_types::Ty>)> {
    let td = t.db.traits.get(&trait_def)?;
    let decl = td.members.get(member)?;
    // trait CHƯA có impl nào: thân mặc định chỉ được kiểm ở dạng mẫu, nên `self.m()` trong đó phải thành cạnh (như hàm generic chưa gọi)
    let own_self = gt_types::Ty::Param(gt_types::ParamId {
        owner: td.node,
        index: gt_types::SELF_INDEX,
    });
    let no_impl = !t
        .db
        .impls
        .iter()
        .any(|i| matches!(&i.trait_ref, Some(r) if r.trait_def == trait_def));
    if no_impl && *self_ty == own_self && td.defaults.contains(&decl.node) {
        let mut args = vec![own_self];
        args.extend(method_args);
        return Some((decl.node, args));
    }
    let imp = t.db.impls.iter().find(|i| {
        matches!(&i.trait_ref, Some(r) if r.trait_def == trait_def) && i.self_ty == *self_ty
    })?;
    let (node, mut args) = match imp.members.iter().find(|m| m.name == decl.name) {
        Some(m) => (
            m.node,
            imp.generics
                .iter()
                .map(|g| gt_types::Ty::Param(g.id))
                .collect(),
        ),
        None if td.defaults.contains(&decl.node) => (decl.node, vec![self_ty.clone()]),
        None => return None,
    };
    args.extend(method_args);
    Some((node, args))
}

/// Đồ thị gọi theo INSTANCE. `None` ⇒ không dựng được trọn vẹn (kiểu chưa cụ thể, không tìm được impl, quá lớn): người gọi dùng đồ thị
/// bảo thủ. KHÔNG BAO GIỜ bỏ cạnh vì thiếu thông tin.
fn instance_graph(
    t: &TypesOutput,
    bodies: &[&Body],
    by_node: &BTreeMap<NodeId, usize>,
    escaped: &BTreeSet<NodeId>,
    contracts: &BTreeMap<NodeId, Vec<&Body>>,
    sites: &mut TraitSites,
    covered: &BTreeSet<(NodeId, usize)>,
) -> Option<NodeGraph> {
    use gt_types::Ty;
    if FORCE_CONSERVATIVE.load(std::sync::atomic::Ordering::SeqCst) {
        return None;
    }
    let mut idx: BTreeMap<Inst, usize> = BTreeMap::new();
    let mut list: Vec<Inst> = Vec::new();
    // instance gieo từ thân mặc định (impl × thân) không tính vào cận: chúng không phải instance do chương trình sinh (`mono` đã chặn
    // số đó), có chặn trên riêng để không phình vô hạn
    let seeds = std::cell::Cell::new(0usize);
    let add = |i: Inst, idx: &mut BTreeMap<Inst, usize>, list: &mut Vec<Inst>| -> Option<usize> {
        if let Some(&k) = idx.get(&i) {
            return Some(k);
        }
        // V4-08: đệ quy đa hình (`f<T>` gọi `f<Option<T>>`) nở kiểu lồng vô hạn; `mono` cắt ở `MAX_INSTANCE_DEPTH`, đồ thị này cũng phải cắt
        // (lùi về đồ thị bảo thủ, KHÔNG bỏ cạnh) trước khi tới `graph_limit()` nút với kiểu cỡ O(độ sâu).
        if list.len() >= graph_limit() + seeds.get().min(10 * graph_limit())
            || i.1.iter().any(|a| a.depth() > gt_types::MAX_INSTANCE_DEPTH)
        {
            return None;
        }
        let k = list.len();
        idx.insert(i.clone(), k);
        list.push(i);
        Some(k)
    };
    for b in bodies {
        if t.db.fn_params(b.node).is_empty() {
            add((b.node, Vec::new()), &mut idx, &mut list)?;
        }
    }
    for i in &t.instances {
        if by_node.contains_key(&i.node) {
            add((i.node, i.args.clone()), &mut idx, &mut list)?;
        }
    }
    // ADR-P2-19: thân mặc định của trait là một phương thức THẬT của mỗi impl không tự viết nó. Gieo instance cho impl cụ thể để được kiểm
    // như phương thức viết tay (kể cả khi chưa ai gọi).
    let mut seeded: BTreeSet<NodeId> = BTreeSet::new();
    for imp in &t.db.impls {
        let Some(td) = imp
            .trait_ref
            .as_ref()
            .and_then(|r| t.db.traits.get(&r.trait_def))
        else {
            continue;
        };
        // impl generic cũng được gieo (tham số của nó đứng làm đối số, như "mẫu" V3-35): bản cụ thể của impl khác không che được nó
        for m in &td.members {
            if td.defaults.contains(&m.node)
                && by_node.contains_key(&m.node)
                && !imp.members.iter().any(|x| x.name == m.name)
            {
                let mut args = vec![imp.self_ty.clone()];
                args.extend(m.generics.iter().map(|g| Ty::Param(g.id)));
                seeds.set(seeds.get() + 1);
                add((m.node, args), &mut idx, &mut list)?;
                seeded.insert(m.node);
            }
        }
    }
    // V3-35: hàm generic KHÔNG có instance nào (chưa được gọi) vẫn phải vào đồ thị, với đối số = chính các tham số kiểu ("mẫu"):
    // đệ quy vô hạn trong hàm generic chưa gọi không được lọt E0703/E0702.
    let with_inst: BTreeSet<NodeId> = t.instances.iter().map(|i| i.node).collect();
    for b in bodies {
        let ps = t.db.fn_params(b.node);
        if !ps.is_empty() && !with_inst.contains(&b.node) && !seeded.contains(&b.node) {
            add(
                (b.node, ps.into_iter().map(Ty::Param).collect()),
                &mut idx,
                &mut list,
            )?;
        }
    }
    // cạnh: (đích, gián tiếp?); `value_call[k]`: instance k có lời gọi giá trị hàm
    let mut edges: Vec<Vec<(usize, bool)>> = Vec::new();
    let mut value_call: Vec<bool> = Vec::new();
    let mut done = 0usize;
    while done < list.len() {
        let k = done;
        done += 1;
        let (node, args) = list[k].clone();
        // instance "mẫu" (V3-35): đối số còn tham số kiểu; chỉ tìm được cạnh trực tiếp, phần phụ thuộc kiểu chưa biết bị bỏ (hàm chưa được gọi không chạy được)
        let template = args.iter().any(|a| a.has_param());
        while edges.len() <= k {
            edges.push(Vec::new());
            value_call.push(false);
        }
        let Some(&bi) = by_node.get(&node) else {
            continue;
        };
        // GÓI 11 FB-C35: kiểm tra hợp đồng `⊳`/`⊲` chạy lúc chạy (chèn sau M8) và gọi hàm người dùng trong thân hợp đồng; gộp cạnh gọi của thân hợp đồng
        // vào nút của hàm sở hữu (mọi chu trình thật qua hợp đồng đều là chu trình trong đồ thị gộp).
        let mut srcs: Vec<&Body> = vec![bodies[bi]];
        if let Some(cs) = contracts.get(&node) {
            srcs.extend(cs.iter().copied());
        }
        let params = t.db.fn_params(node);
        let sub = |ty: &Ty| -> Ty {
            ty.subst(&|p| {
                params
                    .iter()
                    .position(|q| *q == p)
                    .and_then(|i| args.get(i).cloned())
            })
        };
        for (s, body) in srcs.into_iter().enumerate() {
            for (block, bb) in body.blocks.iter().enumerate() {
                // ADR-M8-33: chỉ lời gọi trong THÂN HÀM (không phải trong hợp đồng) mới được đổi
                let site = (s == 0).then_some((node, block));
                // hàm dùng như giá trị: chỉ PHÁT HIỆN instance (không có cạnh)
                let mut ops: Vec<&gt_mir::Operand> = Vec::new();
                for st in &bb.statements {
                    if let gt_mir::StatementKind::Assign(_, rv) = &st.kind {
                        match rv {
                            gt_mir::Rvalue::Use(o)
                            | gt_mir::Rvalue::Cast(o, _)
                            | gt_mir::Rvalue::Repeat(o, _) => {
                                ops.push(o);
                            }
                            gt_mir::Rvalue::Aggregate(_, v) => ops.extend(v.iter()),
                            _ => {}
                        }
                    }
                }
                let Some(term) = bb.terminator.as_ref() else {
                    for o in ops {
                        discover(o, &sub, by_node, &mut |i| add(i, &mut idx, &mut list))?;
                    }
                    continue;
                };
                // ADR-C18: `Drop` gọi NGẦM `drop` người dùng của mọi phần của giá trị ⇒ cạnh GIÁN TIẾP (không có đối số để giảm). Kiểu chưa
                // cụ thể/glue lỗi ⇒ lùi về đồ thị bảo thủ, không bao giờ bỏ cạnh.
                if let TerminatorKind::Drop { place, .. } = &term.kind
                    && !t.db.user_drops.is_empty()
                {
                    let ty = sub(&gt_mir::types::place_ty(body, place)?);
                    if (ty.has_param() || ty.has_infer()) && template {
                        for o in ops {
                            discover(o, &sub, by_node, &mut |i| add(i, &mut idx, &mut list))?;
                        }
                        continue;
                    }
                    if ty.has_param() || ty.has_infer() {
                        return None;
                    }
                    let mut calls = Vec::new();
                    t.db.drop_glue(&ty).ok()?.calls(&mut calls);
                    for n2 in calls {
                        if by_node.contains_key(&n2) {
                            let j = add((n2, Vec::new()), &mut idx, &mut list)?;
                            edges[k].push((j, true));
                        } else {
                            return None;
                        }
                    }
                }
                let TerminatorKind::Call {
                    callee,
                    args: cargs,
                    ..
                } = &term.kind
                else {
                    for o in ops {
                        discover(o, &sub, by_node, &mut |i| add(i, &mut idx, &mut list))?;
                    }
                    continue;
                };
                ops.extend(cargs.iter());
                for o in ops {
                    discover(o, &sub, by_node, &mut |i| add(i, &mut idx, &mut list))?;
                }
                match callee {
                    Callee::Fn { node: n2, generics } => {
                        if by_node.contains_key(n2) {
                            let a2: Vec<Ty> = generics.iter().map(&sub).collect();
                            let j = add((*n2, a2), &mut idx, &mut list)?;
                            edges[k].push((j, false));
                        } else {
                            // GÓI 7 FB-C33: callee KHÔNG có thân (intrinsic như `spawn`, `Mutex::with`) có thể gọi hàm được truyền làm đối số
                            // (`spawn(f, n)` chạy `f` ở luồng mới): cạnh GIÁN TIẾP tới mọi hàm `FnItem` trong đối số. Thiếu cạnh này, đệ quy qua spawn
                            // không bị kiểm biến thể (không dừng được chấp nhận).
                            for o in cargs {
                                if let gt_mir::Operand::Const(gt_mir::Const::FnItem {
                                    node: fnode,
                                    generics: fg,
                                    ..
                                }) = o
                                    && by_node.contains_key(fnode)
                                {
                                    let a3: Vec<Ty> = fg.iter().map(&sub).collect();
                                    let j = add((*fnode, a3), &mut idx, &mut list)?;
                                    edges[k].push((j, true));
                                }
                            }
                            // GÓI 8 S1b (FB-C34): đối số KHÔNG phải hằng hàm (vd kết quả `id(f)` qua generic) ⇒ không biết callee chạy hàm nào:
                            // lùi về đồ thị bảo thủ (cạnh gián tiếp tới mọi hàm bị thoát). Không bao giờ bỏ cạnh vì thiếu thông tin.
                            if dyn_fn_arg(&body.locals, cargs) && takes_fn_param(t, *n2) {
                                return None;
                            }
                        }
                    }
                    Callee::TraitMethod {
                        trait_def,
                        member,
                        self_ty,
                        generics,
                    } => {
                        let st = sub(self_ty);
                        if (st.has_param() || st.has_infer()) && template {
                            // ADR-P2-19: thân mặc định trên impl generic gọi `self.m()` với `Self` đúng bằng đầu đề của impl đó: đích đã biết,
                            // bản viết tay của cùng lời gọi là lời gọi thẳng nên cạnh này không được thiếu
                            let ga: Vec<Ty> = generics.iter().map(&sub).collect();
                            if let Some((n2, a2)) = own_head_target(t, *trait_def, *member, &st, ga)
                                && by_node.contains_key(&n2)
                            {
                                let j = add((n2, a2), &mut idx, &mut list)?;
                                // lời gọi qua trait không sinh nghĩa vụ giảm biến thể (M7 chỉ kiểm `Callee::Fn`): nằm trên chu trình ⇒ E0703
                                edges[k].push((j, true));
                            }
                            // đích phụ thuộc kiểu chưa biết: không đổi lời gọi này
                            if let Some(site) = site {
                                sites.by_block.entry(site).or_default().unknown = true;
                            }
                            continue;
                        }
                        if st.has_param() || st.has_infer() {
                            return None;
                        }
                        let ga: Vec<Ty> = generics.iter().map(&sub).collect();
                        let (n2, a2) = t.db.resolve_trait_method(*trait_def, *member, &st, &ga)?;
                        if let Some(site) = site {
                            let targets = &mut sites.by_block.entry(site).or_default().targets;
                            let one = (n2, a2.clone());
                            if !targets.contains(&one) {
                                targets.push(one.clone());
                            }
                            sites
                                .by_instance
                                .entry((node, k))
                                .or_default()
                                .push((block, one));
                        }
                        if by_node.contains_key(&n2) {
                            let j = add((n2, a2), &mut idx, &mut list)?;
                            if !DROP_TRAIT_EDGES.load(std::sync::atomic::Ordering::SeqCst) {
                                edges[k].push((j, !site.is_some_and(|s| covered.contains(&s))));
                            }
                        }
                    }
                    Callee::Value(_) => value_call[k] = true,
                }
            }
        }
    }
    let n = list.len();
    while edges.len() < n {
        edges.push(Vec::new());
        value_call.push(false);
    }
    // lời gọi giá trị hàm ⇒ cạnh gián tiếp tới mọi instance của hàm bị thoát
    for k in 0..n {
        if value_call[k] {
            for (j, (nj, _)) in list.iter().enumerate() {
                if escaped.contains(nj) {
                    edges[k].push((j, true));
                }
            }
        }
    }
    let adj: Vec<Vec<usize>> = edges
        .iter()
        .map(|e| {
            let mut v: Vec<usize> = e.iter().map(|(j, _)| *j).collect();
            v.sort_unstable();
            v.dedup();
            v
        })
        .collect();
    let comp = sccs(n, &adj);
    let mut size: BTreeMap<usize, usize> = BTreeMap::new();
    for c in &comp {
        *size.entry(*c).or_default() += 1;
    }
    let inst_rec: Vec<bool> = (0..n)
        .map(|k| size[&comp[k]] > 1 || adj[k].contains(&k))
        .collect();
    // gộp theo nút
    let nb = bodies.len();
    let mut parent: Vec<usize> = (0..nb).collect();
    fn find(p: &mut [usize], x: usize) -> usize {
        let mut r = x;
        while p[r] != r {
            r = p[r];
        }
        let mut y = x;
        while p[y] != r {
            let nx = p[y];
            p[y] = r;
            y = nx;
        }
        r
    }
    let mut recursive = vec![false; nb];
    let mut bad = vec![false; nb];
    let mut first_of_comp: BTreeMap<usize, usize> = BTreeMap::new();
    for k in 0..n {
        let Some(&bi) = by_node.get(&list[k].0) else {
            continue;
        };
        if !inst_rec[k] {
            continue;
        }
        recursive[bi] = true;
        if edges[k].iter().any(|(j, ind)| *ind && comp[*j] == comp[k]) {
            bad[bi] = true;
        }
        match first_of_comp.get(&comp[k]) {
            Some(&f) => {
                let (ra, rb) = (find(&mut parent, f), find(&mut parent, bi));
                if ra != rb {
                    parent[rb] = ra;
                }
            }
            None => {
                first_of_comp.insert(comp[k], bi);
            }
        }
    }
    let comps: Vec<usize> = (0..nb).map(|i| find(&mut parent, i)).collect();
    Some(NodeGraph {
        comp: comps,
        recursive,
        bad_indirect: bad,
    })
}

/// ADR-M8-17: trong thân mặc định của `m`, `x.m()` với `x: Self` luôn chạy lại chính thân đó (thân này chỉ được dùng cho kiểu KHÔNG viết
/// `m`). Đổi lời gọi đó thành lời gọi thẳng để đồ thị và M7 kiểm `↓` như đệ quy thường. Lời gọi khác (phương thức khác, kiểu khác `Self`)
/// giữ nguyên, vẫn bị E0703 nếu nằm trên chu trình. Chỉ bản sao dùng cho M8; MIR đem sinh mã không đổi.
fn direct_self_calls(t: &gt_types::TypesOutput, b: &Body) -> Option<Body> {
    let (trait_def, member, own_self) = t.db.traits.iter().find_map(|(id, td)| {
        if !td.defaults.contains(&b.node) {
            return None;
        }
        let member = td.members.iter().position(|m| m.node == b.node)?;
        let own_self = gt_types::Ty::Param(gt_types::ParamId {
            owner: td.node,
            index: gt_types::SELF_INDEX,
        });
        Some((*id, member, own_self))
    })?;
    let mut body = b.clone();
    let mut changed = false;
    for bb in &mut body.blocks {
        let Some(TerminatorKind::Call { callee, .. }) = bb.terminator.as_mut().map(|x| &mut x.kind)
        else {
            continue;
        };
        if let Callee::TraitMethod {
            trait_def: d,
            member: i,
            self_ty,
            generics,
        } = callee
            && *d == trait_def
            && *i == member
            && *self_ty == own_self
        {
            let mut args = vec![own_self.clone()];
            args.append(generics);
            *callee = Callee::Fn {
                node: b.node,
                generics: args,
            };
            changed = true;
        }
    }
    changed.then_some(body)
}

/// nếu `o` là hàm dùng như giá trị thì phát hiện instance của nó (đối số đã thế)
fn discover(
    o: &gt_mir::Operand,
    sub: &dyn Fn(&gt_types::Ty) -> gt_types::Ty,
    by_node: &BTreeMap<NodeId, usize>,
    add: &mut dyn FnMut(Inst) -> Option<usize>,
) -> Option<()> {
    if let gt_mir::Operand::Const(gt_mir::Const::FnItem { node, generics, .. }) = o
        && by_node.contains_key(node)
    {
        add((*node, generics.iter().map(sub).collect()))?;
    }
    Some(())
}

/// GÓI 8 S1b (FB-C34): kiểu có THỂ mang một giá trị hàm: hàm, tham số kiểu chưa biết, suy kiểu chưa xong (và tham chiếu/con trỏ tới chúng).
/// Hằng hàm (`Const`) xử lý riêng (cạnh trực tiếp). Place có phép chiếu (trường/chỉ số) ⇒ coi là có thể (bảo thủ).
/// Giới hạn đã biết: intrinsic không thân nhận hàm nằm TRONG cấu trúc (tuple/struct) không được phát hiện qua chữ ký.
fn may_hold_fn(ty: &gt_types::Ty) -> bool {
    use gt_types::Ty;
    // KHÔNG tính `Param`/`Infer`: giá trị kiểu tham số không thể là đối số `spawn` mà chưa khớp kiểu hàm; tính chúng làm mã generic của `std`
    // (vd `Ord::cmp` của `Option<T>`) bị E0703 oan (cổng GÓI 8 lần 1: std_lib, std2_lib, hashmap_collide, release_policy, rig).
    if let Ty::Ref(_, inner) | Ty::RawPtr(_, inner) = ty {
        return may_hold_fn(inner);
    }
    matches!(ty, Ty::Fn(..))
}

fn dyn_fn_arg(locals: &[gt_mir::LocalDecl], args: &[gt_mir::Operand]) -> bool {
    args.iter().any(|o| match o {
        gt_mir::Operand::Const(_) => false,
        gt_mir::Operand::Copy(p) | gt_mir::Operand::Move(p) => {
            !p.projection.is_empty()
                || match locals.get(p.local.index()) {
                    Some(d) => may_hold_fn(&d.ty),
                    None => true,
                }
        }
    })
}

/// GÓI 8 S1b (FB-C34): hàm (không có thân trong chương trình) có tham số kiểu hàm trong chữ ký: có thể chạy một hàm do người gọi đưa vào
/// (vd `spawn`). Không tìm được chữ ký ⇒ `true` (bảo thủ).
fn takes_fn_param(t: &TypesOutput, node: NodeId) -> bool {
    let sig =
        t.db.fns
            .values()
            .map(|(sig, _)| sig)
            .chain(t.db.impls.iter().flat_map(|imp| imp.members.iter()))
            .chain(t.db.traits.values().flat_map(|td| td.members.iter()))
            .find(|sig| sig.node == node);
    match sig {
        Some(sig) => sig.params.iter().any(may_hold_fn),
        None => true,
    }
}

/// Đồ thị theo NÚT bảo thủ (hành vi cũ): mọi `TraitMethod` nối tới mọi thành viên của mọi impl của trait; mọi lời gọi giá trị nối tới
/// mọi hàm bị thoát.
fn conservative_graph(
    t: &TypesOutput,
    bodies: &[&Body],
    by_node: &BTreeMap<NodeId, usize>,
    escaped: &BTreeSet<NodeId>,
    contracts: &BTreeMap<NodeId, Vec<&Body>>,
) -> NodeGraph {
    let trait_impl_members =
        |trait_def: gt_resolve::DefId| t.db.trait_method_nodes(trait_def, None);
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); bodies.len()];
    let mut indirect: Vec<Vec<usize>> = vec![Vec::new(); bodies.len()];
    for (i, b) in bodies.iter().enumerate() {
        // GÓI 11 FB-C35: thân hợp đồng của hàm này là một phần của nút (xem `instance_graph`)
        let mut srcs: Vec<&Body> = vec![*b];
        if let Some(cs) = contracts.get(&b.node) {
            srcs.extend(cs.iter().copied());
        }
        for b in srcs {
            for bb in &b.blocks {
                // ADR-C18: drop có thể có glue ⇒ cạnh gián tiếp tới MỌI `drop` người dùng (bảo thủ)
                if let Some(TerminatorKind::Drop { place, .. }) =
                    bb.terminator.as_ref().map(|t| &t.kind)
                    && gt_mir::types::place_ty(b, place).is_none_or(|ty| t.db.may_have_glue(&ty))
                {
                    for n in t.db.user_drops.values() {
                        if let Some(&j) = by_node.get(n) {
                            adj[i].push(j);
                            indirect[i].push(j);
                        }
                    }
                }
                let Some(TerminatorKind::Call { callee, args, .. }) =
                    bb.terminator.as_ref().map(|t| &t.kind)
                else {
                    continue;
                };
                match callee {
                    Callee::Fn { node, .. } => {
                        if let Some(&j) = by_node.get(node) {
                            adj[i].push(j);
                        } else {
                            // V3-12c: đối số là hằng hàm (`spawn(f, ..)`) ⇒ cạnh GIÁN TIẾP tới đúng hàm đó (như `instance_graph`)
                            for o in args {
                                if let gt_mir::Operand::Const(gt_mir::Const::FnItem {
                                    node: fnode,
                                    ..
                                }) = o
                                    && let Some(&j) = by_node.get(fnode)
                                {
                                    adj[i].push(j);
                                    indirect[i].push(j);
                                }
                            }
                            // GÓI 7 FB-C33 + GÓI 8 S1b (FB-C34): callee không có thân nhận đối số không phải hằng hàm ⇒ gọi được mọi hàm bị thoát
                            let dyn_arg = dyn_fn_arg(&b.locals, args);
                            if dyn_arg && takes_fn_param(t, *node) {
                                for n in escaped {
                                    if let Some(&j) = by_node.get(n) {
                                        adj[i].push(j);
                                        indirect[i].push(j);
                                    }
                                }
                            }
                        }
                    }
                    Callee::Value(_) => {
                        for n in escaped {
                            if let Some(&j) = by_node.get(n) {
                                adj[i].push(j);
                                indirect[i].push(j);
                            }
                        }
                    }
                    Callee::TraitMethod { trait_def, .. } => {
                        for n in trait_impl_members(*trait_def) {
                            if let Some(&j) = by_node.get(&n) {
                                adj[i].push(j);
                                indirect[i].push(j);
                            }
                        }
                    }
                }
            }
        }
        adj[i].sort_unstable();
        adj[i].dedup();
        indirect[i].sort_unstable();
        indirect[i].dedup();
    }
    let comp = sccs(bodies.len(), &adj);
    let mut size: BTreeMap<usize, usize> = BTreeMap::new();
    for c in &comp {
        *size.entry(*c).or_default() += 1;
    }
    let recursive: Vec<bool> = (0..bodies.len())
        .map(|i| size[&comp[i]] > 1 || adj[i].contains(&i))
        .collect();
    let bad: Vec<bool> = (0..bodies.len())
        .map(|i| indirect[i].iter().any(|j| comp[*j] == comp[i]))
        .collect();
    NodeGraph {
        comp,
        recursive,
        bad_indirect: bad,
    }
}

/// Có đường đi từ đầu vòng quay lại chính nó không (cạnh lùi). Không có ⇒ vòng lặp lặp tối đa một lần.
/// Vòng có vòng con VÀ hơn một cạnh lùi (`⊡`): đường qua `⊡` hay làm người viết tưởng vòng con đã đủ tiến, trong khi nó có thể chạy 0 lượt.
/// CHỈ để chọn lời nhắc, không đổi phán quyết.
fn continues_around_inner_loop(b: &Body, li: &gt_mir::LoopInfo) -> bool {
    let nested = b
        .loops
        .iter()
        .any(|o| o.head != li.head && o.span.start >= li.span.start && o.span.end <= li.span.end);
    let into_head = b
        .blocks
        .iter()
        .filter_map(|bl| bl.terminator.as_ref())
        .filter(|t| t.kind.successors().contains(&li.head))
        .count();
    // một cạnh vào, một cạnh lùi ở cuối thân; thêm nữa là `⊡`
    nested && into_head > 2
}

/// `↓` có lời gọi phương thức không đối số mà tên thoả `name` (bộ dịch không đọc được). CHỈ để chọn lời nhắc.
fn calls_method(e: &Expr, name: &dyn Fn(&str) -> bool) -> bool {
    if let ExprKind::Binary { lhs, rhs, .. } = &e.kind {
        return calls_method(lhs, name) || calls_method(rhs, name);
    }
    let ExprKind::Call { callee, args } = &e.kind else {
        return false;
    };
    args.is_empty()
        && matches!(&callee.kind, ExprKind::Field { name: FieldName::Named(n), .. } if name(&n.name))
}

const CONTINUE_HINT: &str = "; vòng này có `⊡` và vòng con: đường nào cũng phải tiến, kể cả khi vòng con chạy 0 lượt (vd tăng chỉ số một bước trước vòng con)";

const VEC_LEN_HINT: &str = "; `len()` trong `↓` chỉ đọc được của lát, mảng và `&str`, không đọc được của `Vec` hay `len()` tự viết: đếm bằng một biến riêng, vd `μn ≔ v.len(); ⟳ n > 0usize ↓ n { …; n ← n - 1usize; }`";

const METHOD_HINT: &str = "; không gọi được phương thức trong `↓`: đếm bằng một biến riêng, vd `μn ≔ s.left(); ⟳ n > 0u64 ↓ n { …; n ← n - 1u64; }`";

fn has_back_edge(b: &Body, head: gt_mir::BasicBlock) -> bool {
    let mut seen = vec![false; b.blocks.len()];
    // khối không có terminator ⇒ MIR hỏng ⇒ KHÔNG biết có cạnh lùi hay không ⇒ coi như CÓ (bảo thủ: vòng lặp phải được chứng minh dừng)
    let Some(ht) = &b.blocks[head.index()].terminator else {
        return true;
    };
    let mut stack: Vec<gt_mir::BasicBlock> = ht.kind.successors();
    while let Some(x) = stack.pop() {
        if x == head {
            return true;
        }
        if std::mem::replace(&mut seen[x.index()], true) {
            continue;
        }
        match &b.blocks[x.index()].terminator {
            Some(t) => stack.extend(t.kind.successors()),
            None => return true,
        }
    }
    false
}

fn is_recursive_call(j: &Judged) -> bool {
    j.tag.is_none() && j.ob.kind == ObKind::Variant
}

/// ADR-M8-01: mỗi lời gọi đệ quy phải GIẢM biến thể, hoặc GIỮ (`≤`) mà không nằm trên chu trình nào chỉ gồm lời gọi giữ. Trả các lời gọi
/// vi phạm (nút, span). Đồ thị cạnh giữ ở mức HÀM (gộp mọi instance ⇒ bảo thủ). Phán quyết `≤` được ghi đè vào `per_body` cho lời gọi được nhận.
fn check_recursive_calls(
    bodies: &[&Body],
    info: &mut ProgInfo,
    per_body: &mut [BodyReport],
    prover: &mut (dyn Prover + Send),
) -> Vec<(NodeId, (u32, u32))> {
    // đỉnh của một hàm là thân ĐẦU TIÊN của nó (bản sao ADR-M8-34 dùng chung đỉnh)
    let mut index: BTreeMap<NodeId, usize> = BTreeMap::new();
    for (i, b) in bodies.iter().enumerate() {
        index.entry(b.node).or_insert(i);
    }
    let mut failed: Vec<(NodeId, (u32, u32))> = Vec::new();
    // (thân gọi, vị trí trong `judged`, phán quyết `≤`, các đích)
    let mut kept: Vec<(usize, usize, Judged, Vec<usize>)> = Vec::new();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); bodies.len()];
    for (i, b) in bodies.iter().enumerate() {
        let open: Vec<usize> = per_body[i]
            .judged
            .iter()
            .enumerate()
            .filter(|(_, j)| is_recursive_call(j) && !matches!(j.status, Status::Discharged { .. }))
            .map(|(k, _)| k)
            .collect();
        if open.is_empty() {
            continue;
        }
        info.variant_weak = true;
        let weak = analyze_body(b, info, prover);
        info.variant_weak = false;
        for k in open {
            let strict = &per_body[i].judged[k];
            let targets: Vec<usize> = b
                .blocks
                .iter()
                .filter_map(|bb| bb.terminator.as_ref())
                .filter(|term| term.source.node == strict.node)
                .filter_map(|term| match &term.kind {
                    TerminatorKind::Call {
                        callee: Callee::Fn { node, .. },
                        ..
                    } if info.scc.contains_key(node)
                        && info.scc.get(node) == info.scc.get(&b.node) =>
                    {
                        index.get(node).copied()
                    }
                    _ => None,
                })
                .collect();
            // lượt hai sinh cùng dãy nghĩa vụ (chỉ khác mục tiêu); lệch hoặc không tìm ra đích ⇒ từ chối
            match weak.judged.get(k) {
                Some(w)
                    if w.node == strict.node
                        && is_recursive_call(w)
                        && matches!(w.status, Status::Discharged { .. })
                        && !targets.is_empty() =>
                {
                    let from = index.get(&b.node).copied().unwrap_or(i);
                    adj[from].extend(targets.iter().copied());
                    kept.push((i, k, w.clone(), targets));
                }
                _ => failed.push((strict.node, strict.ob.span)),
            }
        }
    }
    let comp = sccs(bodies.len(), &adj);
    for (i, k, weak, targets) in kept {
        // cạnh i → j nằm trên chu trình cạnh giữ ⇔ i, j cùng thành phần liên thông mạnh của đồ thị cạnh giữ (gồm i = j)
        let from = index.get(&bodies[i].node).copied().unwrap_or(i);
        if targets.iter().any(|&j| comp[from] == comp[j]) {
            failed.push((weak.node, weak.ob.span));
        } else {
            per_body[i].judged[k] = weak;
        }
    }
    failed
}

/// Dưới số thân này thì chạy tuần tự (tạo luồng không đáng).
// Ngưỡng thấp hơn các pass khác (64): thân vào đây đều có vòng lặp hay đệ quy nên mỗi thân đắt; `std` có ít hơn 64 thân như vậy và chạy tuần tự
// chiếm phần lớn thời gian `check` của chương trình nhỏ.
const PARALLEL_MIN_BODIES: usize = 16;

pub use gt_oblig::driver::ProverFactory;

/// Kiểm điều kiện dừng toàn chương trình. `base` từ `driver::build_prog_info` (hợp đồng, vị từ…).
pub fn check_termination(
    t: &TypesOutput,
    m: &MirOutput,
    base: &ProgInfo,
    prover: &mut (dyn Prover + Send),
) -> TermOutput {
    check_termination_with(t, m, base, prover, None)
}

/// Như [`check_termination`], phân tích các thân trên nhiều luồng khi có `provers` và chương trình đủ lớn. Kết quả giống hệt bản tuần tự.
pub fn check_termination_with(
    t: &TypesOutput,
    m: &MirOutput,
    base: &ProgInfo,
    prover: &mut (dyn Prover + Send),
    provers: Option<&ProverFactory>,
) -> TermOutput {
    let mut bag = Diagnostics::new(LIMIT);
    let mut fns: BTreeMap<NodeId, &FnItem> = BTreeMap::new();
    let mut constants = BTreeMap::new();
    for p in &t.resolve.programs {
        index_items(&p.items, &mut fns, &mut constants);
    }
    let direct: BTreeMap<NodeId, Body> = m
        .bodies
        .iter()
        .filter(|b| b.kind == BodyKind::Fn)
        .filter_map(|b| Some((b.node, direct_self_calls(t, b)?)))
        .collect();
    let bodies: Vec<&Body> = m
        .bodies
        .iter()
        .filter(|b| b.kind == BodyKind::Fn)
        .map(|b| direct.get(&b.node).map_or(b, |d| d))
        .collect();
    let by_node: BTreeMap<NodeId, usize> = bodies
        .iter()
        .enumerate()
        .map(|(i, b)| (b.node, i))
        .collect();
    let values = gt_mir::const_values(m, t);
    let has_div = |b: &Body| {
        t.db.sig_by_node(b.node)
            .is_some_and(|s| s.effects.iter().any(|e| e == "div"))
    };
    let mut info = base.clone();
    info.loops.clear();
    info.loop_constants.clear();
    info.fn_variant.clear();
    info.scc.clear();

    // ---- biến thể của hàm (đệ quy) ----
    for b in &bodies {
        let Some(f) = fns.get(&b.node) else { continue };
        let Some(c) = f
            .sig
            .contracts
            .iter()
            .find(|c| c.kind == ContractKind::Variant)
        else {
            continue;
        };
        let mut params = BTreeMap::new();
        for i in 1..=b.arg_count {
            if let LocalKind::Arg(Some(n)) = &b.locals[i].kind {
                params.insert(n.clone(), Local(i as u32));
            }
        }
        let mut tx = Tx {
            t,
            body: b,
            params,
            fields: false,
            used: BTreeMap::new(),
            saw_const: false,
            saw_cast: false,
            constants: &BTreeMap::new(),
            values: &values,
        };
        match tx.term(&c.expr) {
            Some(term) => {
                info.fn_variant.insert(b.node, term);
            }
            None => bag.push(mk(
                t,
                "E0702",
                c.id,
                c.expr.span,
                format!("biểu thức `↓` của `{}` không thuộc dạng tuyến tính theo tham số nguyên (và `xs.len()`) mà bộ kiểm hỗ trợ", b.key),
            )),
        }
    }

    // ---- đồ thị gọi và SCC ----
    let escaped: BTreeSet<NodeId> = {
        let mut s = BTreeSet::new();
        for b in &m.bodies {
            for bb in &b.blocks {
                for st in &bb.statements {
                    if let gt_mir::StatementKind::Assign(_, rv) = &st.kind {
                        let mut ops: Vec<&gt_mir::Operand> = Vec::new();
                        match rv {
                            gt_mir::Rvalue::Use(o)
                            | gt_mir::Rvalue::Cast(o, _)
                            | gt_mir::Rvalue::Repeat(o, _) => {
                                ops.push(o);
                            }
                            gt_mir::Rvalue::Aggregate(_, v) => ops.extend(v.iter()),
                            _ => {}
                        }
                        for o in ops {
                            if let gt_mir::Operand::Const(gt_mir::Const::FnItem { node, .. }) = o {
                                s.insert(*node);
                            }
                        }
                    }
                }
                if let Some(TerminatorKind::Call { args, .. }) =
                    bb.terminator.as_ref().map(|t| &t.kind)
                {
                    for o in args {
                        if let gt_mir::Operand::Const(gt_mir::Const::FnItem { node, .. }) = o {
                            s.insert(*node);
                        }
                    }
                }
            }
        }
        s
    };
    // Đồ thị gọi theo INSTANCE (ADR-033 phụ lục); không dựng được ⇒ lùi về đồ thị theo nút bảo thủ (mọi `TraitMethod` nối tới mọi impl).
    let mut contracts: BTreeMap<NodeId, Vec<&Body>> = BTreeMap::new();
    for b in &m.bodies {
        if matches!(b.kind, BodyKind::Pre | BodyKind::Post) {
            contracts.entry(b.sig_node).or_default().push(b);
        }
    }
    let mut sites = TraitSites::default();
    let none = BTreeSet::new();
    let first = instance_graph(
        t, &bodies, &by_node, &escaped, &contracts, &mut sites, &none,
    );
    // ADR-M8-33/34: lời gọi trait trên chu trình mà mọi đích đã biết được đổi thành gọi thẳng trên bản sao (chỉ của M8) để M7 sinh nghĩa vụ
    // giảm biến thể, rồi dựng lại đồ thị.
    let plan = first
        .as_ref()
        .map(|g| plan_trait_calls(&bodies, &by_node, g, &sites))
        .unwrap_or_default();
    let bodies: Vec<&Body> = bodies
        .iter()
        .map(|b| plan.bodies.get(&b.node).unwrap_or(*b))
        .collect();
    let graph = if plan.bodies.is_empty() {
        first
    } else {
        // gom lại trên đồ thị cuối: lời gọi đã đổi không còn là lời gọi trait, phần còn lại dùng cho lời báo E0703
        sites = TraitSites::default();
        instance_graph(
            t,
            &bodies,
            &by_node,
            &escaped,
            &contracts,
            &mut sites,
            &plan.covered,
        )
    };
    let graph = graph.unwrap_or_else(|| {
        CONSERVATIVE_FALLBACKS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        conservative_graph(t, &bodies, &by_node, &escaped, &contracts)
    });
    for (i, b) in bodies.iter().enumerate() {
        if !graph.recursive[i] {
            continue;
        }
        info.scc.insert(b.node, graph.comp[i]);
        if has_div(b) {
            continue;
        }
        if !info.fn_variant.contains_key(&b.node) {
            // `↓` đã viết nhưng không dịch được thì E0702 ở trên đã báo: không báo thêm "thiếu `↓`"
            let written = fns.get(&b.node).is_some_and(|f| {
                f.sig
                    .contracts
                    .iter()
                    .any(|c| c.kind == ContractKind::Variant)
            });
            if written {
                continue;
            }
            bag.push(mk(
                t,
                "E0703",
                b.node,
                b.span,
                format!(
                    "`{}` thuộc một chu trình đệ quy mà thiếu biến thể `↓` (hoặc hiệu ứng `div`): viết `↓` ngay sau hiệu ứng, ví dụ `ƒ f(n: u64) ! ∅ ↓ n {{ … }}`{}",
                    b.key,
                    mut_struct_params(t, b)
                        .next()
                        .map_or_else(String::new, |(_, n)| position_hint(n))
                ),
            ));
        } else if graph.bad_indirect[i] {
            bag.push(mk(
                t,
                "E0703",
                b.node,
                b.span,
                format!("`{}` đệ quy qua giá trị hàm hoặc phương thức trait: không kiểm được biến thể giảm; khai báo hiệu ứng `div` nếu cố ý{}", b.key, several_targets_note(&bodies, &by_node, &graph, &sites, &plan, i)),
            ));
        }
    }

    const_cycles(t, m, &mut bag);

    // ---- thân KHÔNG phải hàm (`■`, `□`, `⊳`, `⊲`) ----
    // FB-C38 (Gemini G-03a): các thân này cũng được chạy thật. Chúng không có biến thể/`div` để chứng minh, nên chỉ chấp nhận vòng lặp
    // hữu hạn tự giảm (for-in) hoặc không có cạnh lùi; mọi vòng khác ⇒ E0701 (fail-closed). Lời gọi hàm `div` đã bị gt-effects chặn (khai báo ∅).
    for b in m.bodies.iter().filter(|b| b.kind != BodyKind::Fn) {
        for li in &b.loops {
            if matches!(li.shape, LoopShape::ForRange | LoopShape::ForSlice)
                || !has_back_edge(b, li.head)
            {
                continue;
            }
            bag.push(mk(
                t,
                "E0701",
                li.node,
                li.span,
                "vòng lặp trong `■`/`□`/hợp đồng phải là vòng for-in hữu hạn: không có chỗ để chứng minh dừng hay khai báo `div`".to_string(),
            ));
        }
    }

    // ---- vòng lặp ----
    let mut loop_nodes: Vec<(String, u32, NodeId, Span, bool)> = Vec::new(); // (thân, đầu, nút, span, tự suy)
    let drains = drain::Drains {
        t,
        keys: &base.keys,
        bodies: m
            .bodies
            .iter()
            .filter(|b| b.kind == BodyKind::Fn)
            .map(|b| (b.node, b))
            .collect(),
        memo: std::cell::RefCell::default(),
    };
    // ADR-M8-45: chứng từ rút `Vec` chỉ dùng được khi bộ soát độc lập cũng thấy
    let drain_checker = drain_check::Check {
        t,
        keys: &base.keys,
        bodies: &drains.bodies,
        memo: drain_check::Memo::default(),
    };
    let drained_by = |b, head: gt_mir::BasicBlock, named: Option<&[Local]>| {
        drains
            .loop_drains(b, head, named)
            .iter()
            .any(|(v, path)| drain_checker.confirms(b, head.index(), *v, path))
    };
    let mut drained = 0usize;
    let mut or_loops: BTreeSet<(String, u32)> = BTreeSet::new(); // vòng mà điều kiện dùng `∨`
    let mut shape_hints: BTreeMap<(String, u32), String> = BTreeMap::new(); // theo hình dạng cận
    let mut cand_vars: BTreeMap<(String, u32), Vec<Term>> = BTreeMap::new();
    let mut continue_loops: BTreeSet<(String, u32)> = BTreeSet::new();
    let mut e0701_sites: Vec<E0701Site> = Vec::new();
    for b in &bodies {
        if !fns.contains_key(&b.node) {
            // thân KHÔNG có chữ ký hàm nhưng có vòng lặp ⇒ KHÔNG kiểm được dừng ⇒ ICE (trước đây bị bỏ qua trong im lặng)
            if !b.loops.is_empty() {
                bag.push(mk(
                    t,
                    "E9901",
                    b.node,
                    b.span,
                    format!(
                        "thân `{}` có vòng lặp nhưng không có chữ ký hàm: không kiểm được dừng",
                        b.key
                    ),
                ));
            }
            continue;
        }
        let mut params = BTreeMap::new();
        for i in 1..=b.arg_count {
            if let LocalKind::Arg(Some(n)) = &b.locals[i].kind {
                params.insert(n.clone(), Local(i as u32));
            }
        }
        let mut tx = Tx {
            t,
            body: b,
            params,
            fields: true,
            used: BTreeMap::new(),
            saw_const: false,
            saw_cast: false,
            constants: &constants,
            values: &values,
        };
        let mut specs: Vec<LoopSpec> = Vec::new();
        for li in &b.loops {
            tx.saw_const = false;
            let head = li.head.index() as u32;
            let span = (li.span.start, li.span.end);
            let mut push = |term: Term, cand: u32, given: bool| {
                let mut vars = Vec::new();
                term.vars(&mut vars);
                vars.sort_unstable();
                vars.dedup();
                specs.push(LoopSpec {
                    head,
                    cand,
                    term,
                    vars,
                    given,
                    node: li.node,
                    span,
                });
            };
            // vòng for-in hữu hạn và tự giảm: `↓` người dùng ghi (nếu có) là thừa; vòng không có cạnh lùi (thân luôn thoát) lặp tối đa một lần
            if matches!(li.shape, LoopShape::ForRange | LoopShape::ForSlice)
                || !has_back_edge(b, li.head)
            {
                continue;
            }
            if continues_around_inner_loop(b, li) {
                continue_loops.insert((b.key.clone(), head));
            }
            match (li.shape, &li.variant) {
                (LoopShape::ForRange | LoopShape::ForSlice, _) => continue,
                (_, Some(v)) => match tx.term(v) {
                    Some(term) => {
                        push(term, 0, true);
                        loop_nodes.push((b.key.clone(), head, li.node, li.span, false));
                        let mut hint = bound_shape_hint(li.cond.as_ref()).to_string();
                        if let Some(c) = li.cond.as_ref() {
                            hint.push_str(&written_len_hint(&tx, c));
                            hint.push_str(deref_counter_hint(c));
                            hint.push_str(&vec_drain_hint(&tx, c));
                            hint.push_str(&variable_step_hint(&tx, c));
                            hint.push_str(&loop_position_hint(&tx, c));
                            hint.push_str(pair_hint(&tx, c));
                        }
                        shape_hints.insert((b.key.clone(), head), hint);
                        if let Some(c) = li.cond.as_ref()
                            && cond_hint(c).contains('∨')
                        {
                            or_loops.insert((b.key.clone(), head));
                        }
                    }
                    None => bag.push(mk(
                        t,
                        "E0702",
                        li.node,
                        v.span,
                        "biểu thức `↓` không thuộc dạng tuyến tính theo biến nguyên (và `xs.len()`) mà bộ kiểm hỗ trợ".to_string()
                            + tx.const_hint()
                            + if calls_method(v, &|n| n == "len") {
                                VEC_LEN_HINT
                            } else if calls_method(v, &|_| true) {
                                METHOD_HINT
                            } else {
                                ""
                            },
                    )),
                },
                (LoopShape::Infinite, None) => {
                    if !has_div(b) && drained_by(b, li.head, None) {
                        drained += 1;
                    } else if !has_div(b) {
                        e0701_sites.push(E0701Site {
                            body: b.node,
                            head,
                            file: t.file_name(li.node),
                            span: li.span,
                            rankable: false,
                        });
                        bag.push(mk(
                            t,
                            "E0701",
                            li.node,
                            li.span,
                            INFINITE_NEEDS_DIV.to_string()
                                + if explain::has_comparison_exit(b, li.head) {
                                    EXIT_GUARD_HINT
                                } else {
                                    ""
                                },
                        ));
                    }
                }
                (LoopShape::While, None) => {
                    // ADR-M8-32: vòng rút `Vec`, chứng từ thân hàm; không cần ứng viên nào
                    let named: Vec<Local> = li.cond.as_ref().map_or_else(Vec::new, |c| {
                        method_receivers(&tx, c).into_iter().map(|r| r.0).collect()
                    });
                    if drained_by(b, li.head, Some(&named)) {
                        drained += 1;
                        continue;
                    }
                    let mut cands = li.cond.as_ref().map(|c| inferred_candidates(&mut tx, c)).unwrap_or_default();
                    if cands.is_empty()
                        && let Some(c) = li.cond.as_ref()
                    {
                        cands = flag_candidates(&tx, c);
                    }
                    if let Some(c) = li.cond.as_ref()
                        && let Some(x) = next_value_candidate(&tx, c)
                        && !cands.contains(&x)
                    {
                        cands.push(x);
                    }
                    // ADR-M8-40: điều kiện không cho gì thì lấy từ rẽ nhánh thoát trong thân
                    if cands.is_empty()
                        && let Some((region, _)) = drain::natural_loop(b, li.head)
                    {
                        cands = exit_guard::candidates(b, |i| region.contains(&i));
                    }
                    if cands.is_empty() {
                        e0701_sites.push(E0701Site {
                            body: b.node,
                            head,
                            file: t.file_name(li.node),
                            span: li.span,
                            rankable: true,
                        });
                        bag.push(mk(
                            t,
                            "E0701",
                            li.node,
                            li.span,
                            "vòng lặp không có `↓` và không suy ra được biến thể từ điều kiện (cần một vế `a < b`, `a <= b`, `a > b` hoặc `a >= b` theo biến nguyên)".to_string()
                                + li.cond.as_ref().map_or("", cond_hint)
                                + &li.cond.as_ref().map_or_else(String::new, call_in_cond_hint)
                                + bound_hint(&mut tx, li.cond.as_ref())
                                + &inferred_hint(bound_shape_hint(li.cond.as_ref()), false)
                                + li.cond.as_ref().map_or("", deref_counter_hint)
                                + &li.cond.as_ref().map_or_else(String::new, |c| vec_drain_hint(&tx, c))
                                + &li.cond.as_ref().map_or_else(String::new, |c| variable_step_hint(&tx, c))
                                + &li.cond.as_ref().map_or_else(String::new, |c| loop_position_hint(&tx, c))
                                + li.cond.as_ref().map_or("", |c| pair_hint(&tx, c)),
                        ));
                    } else {
                        cand_vars.insert((b.key.clone(), head), cands.clone());
                        for (k, c) in cands.into_iter().enumerate() {
                            push(c, k as u32, false);
                        }
                        loop_nodes.push((b.key.clone(), head, li.node, li.span, true));
                        let mut hint = bound_shape_hint(li.cond.as_ref()).to_string();
                        if let Some(c) = li.cond.as_ref() {
                            hint.push_str(&written_len_hint(&tx, c));
                            hint.push_str(deref_counter_hint(c));
                            hint.push_str(&vec_drain_hint(&tx, c));
                            hint.push_str(&variable_step_hint(&tx, c));
                            hint.push_str(&loop_position_hint(&tx, c));
                            hint.push_str(pair_hint(&tx, c));
                        }
                        shape_hints.insert((b.key.clone(), head), hint);
                        if let Some(c) = li.cond.as_ref()
                            && cond_hint(c).contains('∨')
                        {
                            or_loops.insert((b.key.clone(), head));
                        }
                    }
                }
            }
            if li.shape == LoopShape::Infinite && li.variant.is_some() && !has_div(b) {
                e0701_sites.push(E0701Site {
                    body: b.node,
                    head,
                    file: t.file_name(li.node),
                    span: li.span,
                    rankable: false,
                });
                bag.push(mk(
                    t,
                    "E0701",
                    li.node,
                    li.span,
                    INFINITE_NEEDS_DIV.to_string(),
                ));
            }
        }
        // Với m ≔ N, cung cấp cùng sự kiện cho toán hạng N khi m là
        // biến của ứng viên. M7 vẫn xử lý phép gán và mọi luồng tới m.
        for st in b.blocks.iter().flat_map(|bb| &bb.statements) {
            use gt_mir::{Const, Operand, Rvalue, StatementKind};
            if let StatementKind::Assign(dst, Rvalue::Use(Operand::Const(Const::Item { node, .. }))) =
                &st.kind
                && dst.projection.is_empty()
                && !b.locals[dst.local.index()].mutable
                && specs
                    .iter()
                    .any(|sp| sp.vars.contains(&(dst.local.index() as VarId)))
                && let Some(expr) = constants.get(node)
                && let Some(v) = loop_constant(t, expr)
            {
                tx.used.insert(*node, v);
            }
        }
        if !tx.used.is_empty() {
            info.loop_constants.insert(b.key.clone(), tx.used);
        }
        if !specs.is_empty() {
            info.loops.insert(b.key.clone(), specs);
        }
    }

    // ---- phân tích + gom kết quả ----
    // M8 chỉ đọc nghĩa vụ biến thể: của vòng lặp (`info.loops`) và của lời gọi đệ quy (`info.scc`). Thân không có cả hai thì không
    // phân tích lại (M7 đã phân tích rồi); vẫn giữ một mục rỗng vì `check_recursive_calls` đánh chỉ số song song với `bodies`.
    let mut per_body: Vec<BodyReport> = bodies
        .iter()
        .map(|b| BodyReport {
            key: b.key.clone(),
            ..BodyReport::default()
        })
        .collect();
    let jobs: Vec<usize> = (0..bodies.len())
        .filter(|&i| {
            info.loops.contains_key(&bodies[i].key) || info.scc.contains_key(&bodies[i].node)
        })
        .collect();
    let analyze = |b: &Body, prover: &mut (dyn Prover + Send)| {
        let mut rep = analyze_body(b, &info, prover);
        retry_with_named_call_results(b, &info, prover, &mut rep);
        rep
    };
    if let Some(make) =
        provers.filter(|_| jobs.len() >= PARALLEL_MIN_BODIES && gt_stack::parallel_allowed())
    {
        let reps = gt_stack::map_parallel(jobs.len(), make, |k, prover| {
            analyze(bodies[jobs[k]], &mut **prover)
        });
        for (&i, rep) in jobs.iter().zip(reps) {
            per_body[i] = rep;
        }
    } else {
        for &i in &jobs {
            per_body[i] = analyze(bodies[i], prover);
        }
    }
    let mut proved = drained;
    let mut split_reports: BTreeMap<String, Option<SplitReport>> = BTreeMap::new();
    let mut flag_reports: BTreeMap<String, Option<SplitReport>> = BTreeMap::new();
    let mut havoc_reports: BTreeMap<String, Option<BodyReport>> = BTreeMap::new();
    let mut scaled_reports: BTreeMap<String, Option<BodyReport>> = BTreeMap::new();
    let mut saturate_reports: BTreeMap<String, Option<BodyReport>> = BTreeMap::new();
    let mut bit_reports: BTreeMap<String, Option<BodyReport>> = BTreeMap::new();
    for (key, head, node, span, inferred) in &loop_nodes {
        let rep = per_body.iter().find(|r| &r.key == key);
        let judged: Vec<_> = rep
            .map(|r| {
                r.judged
                    .iter()
                    .filter(|j| j.tag.is_some_and(|(h, _)| h == *head))
                    .collect()
            })
            .unwrap_or_default();
        // Tập nghĩa vụ RỖNG KHÔNG tự nó là bằng chứng dừng (lệnh Giang 2026-10-15, B.3). Chỉ chấp nhận khi M7 KHẲNG ĐỊNH TƯỜNG MINH rằng KHÔNG có cạnh lùi khả thi
        // tới đầu vòng (`BodyReport::no_back_edge_heads`: vòng lặp chạy tối đa một lượt, ví dụ thân không bao giờ vào được); nghĩa vụ bị mất/cắt/không sinh ⇒ từ chối.
        let mut ok = if judged.is_empty() {
            rep.is_some_and(|r| r.no_back_edge_heads.contains(head))
        } else if *inferred {
            let mut cands: BTreeMap<u32, bool> = BTreeMap::new();
            for j in &judged {
                let (_, c) = j.tag.unwrap_or((0, 0));
                let e = cands.entry(c).or_insert(true);
                *e &= matches!(j.status, Status::Discharged { .. });
            }
            cands.values().any(|v| *v)
        } else {
            judged
                .iter()
                .all(|j| matches!(j.status, Status::Discharged { .. }))
        };
        // ADR-M8-14: CHỈ khi cách thường thất bại và điều kiện dùng `∨`: chứng minh lại với thân tách theo đường vào
        // Một lượt cho cả thân (tách mọi vòng `∨` cùng lúc): chi phí không nhân theo số vòng.
        if !ok
            && or_loops.contains(&(key.clone(), *head))
            && let Some(b) = bodies.iter().find(|b| &b.key == key)
        {
            let rep = split_reports
                .entry(key.clone())
                .or_insert_with(|| split_report(b, &or_loops, &info, prover));
            ok = matches!(rep, Some((r, _, good)) if good.contains(head) && all_discharged(r, *head, *inferred));
        }
        // ADR-M8-28: CHỈ khi vẫn thất bại: chứng minh lại với các đường đặt cờ đã rời vòng. Một lượt cho cả thân.
        if !ok && let Some(b) = bodies.iter().find(|b| &b.key == key) {
            let rep = flag_reports.entry(key.clone()).or_insert_with(|| {
                let (body, heads) = flag_exit::leave_by_flag(b)?;
                let good = copy_check::faithful_heads(b, &body);
                Some((analyze_body(&body, &info, prover), heads, good))
            });
            ok = matches!(rep, Some((r, heads, good)) if heads.contains(head) && good.contains(head) && all_discharged(r, *head, *inferred));
        }
        // ADR-M8-35: CHỈ khi vẫn thất bại: mượn `&!` chỉ sống trong một lời gọi thì quên tại chỗ gọi thay vì bỏ theo dõi cả hàm.
        if !ok
            && let Some(b) = bodies.iter().find(|b| &b.key == key)
            && b.loops.len() <= MAX_RETRY_LOOPS
        {
            let rep = havoc_reports.entry(key.clone()).or_insert_with(|| {
                let body = checked_forget(t, b)?;
                let mut rep = analyze_body(&body, &info, prover);
                retry_with_named_call_results(&body, &info, prover, &mut rep);
                Some(rep)
            });
            ok = matches!(rep, Some(r) if all_discharged(r, *head, *inferred));
        }
        // ADR-M8-36: CHỈ khi vẫn thất bại: thêm `x ≤ k * x` sau phép nhân đã kiểm tràn (kèm cách quên của ADR-M8-35 nếu áp được).
        if !ok
            && let Some(b) = bodies.iter().find(|b| &b.key == key)
            && b.loops.len() <= MAX_RETRY_LOOPS
        {
            let rep = scaled_reports.entry(key.clone()).or_insert_with(|| {
                let from = checked_forget(t, b);
                let from = from.as_ref().unwrap_or(b);
                let body = scaled::bound_products(from)
                    .filter(|s| step_check::only_bounds_products(from, s))?;
                let mut rep = analyze_body(&body, &info, prover);
                retry_with_named_call_results(&body, &info, prover, &mut rep);
                Some(rep)
            });
            ok = matches!(rep, Some(r) if all_discharged(r, *head, *inferred));
        }
        // ADR-M8-37: CHỈ khi vẫn thất bại: viết `a +^ b` không dấu thành đúng định nghĩa của nó (kèm cách quên của ADR-M8-35 nếu áp được).
        if !ok
            && let Some(b) = bodies.iter().find(|b| &b.key == key)
            && b.loops.len() <= MAX_RETRY_LOOPS
        {
            let rep = saturate_reports.entry(key.clone()).or_insert_with(|| {
                let from = checked_forget(t, b);
                let from = from.as_ref().unwrap_or(b);
                let body = saturate::expand_saturating_add(from)
                    .filter(|s| step_check::only_expands_saturating(from, s))?;
                let mut rep = analyze_body(&body, &info, prover);
                retry_with_named_call_results(&body, &info, prover, &mut rep);
                Some(rep)
            });
            ok = matches!(rep, Some(r) if all_discharged(r, *head, *inferred));
        }
        // ADR-M8-41: CHỈ khi vẫn thất bại: `shr` theo hằng thành phép chia, `band` không lớn hơn toán hạng.
        if !ok
            && let Some(b) = bodies.iter().find(|b| &b.key == key)
            && b.loops.len() <= MAX_RETRY_LOOPS
        {
            let rep = bit_reports.entry(key.clone()).or_insert_with(|| {
                let from = checked_forget(t, b);
                let from = from.as_ref().unwrap_or(b);
                let body = bits::expand_bit_ops(t, from)
                    .filter(|s| step_check::only_expands_bits(t, from, s))?;
                let mut rep = analyze_body(&body, &info, prover);
                retry_with_named_call_results(&body, &info, prover, &mut rep);
                Some(rep)
            });
            ok = matches!(rep, Some(r) if all_discharged(r, *head, *inferred));
        }
        // ADR-M8-44: ứng viên của điều kiện đều trượt: thử ứng viên từ lối thoát trong thân (ADR-M8-40), vẫn đủ nghĩa vụ
        if !ok
            && *inferred
            && let Some(b) = bodies.iter().find(|b| &b.key == key)
            && b.loops.len() <= MAX_RETRY_LOOPS
        {
            ok = retry_with_exit_guard(b, *head, &info, prover);
        }
        if ok {
            proved += 1;
        } else if *inferred {
            if let Some(b) = bodies.iter().find(|b| &b.key == key) {
                e0701_sites.push(E0701Site {
                    body: b.node,
                    head: *head,
                    file: t.file_name(*node),
                    span: Span::new(span.start, span.end),
                    rankable: true,
                });
            }
            let mut msg =
                "không chứng minh được biến thể tự suy từ điều kiện giảm nghiêm ngặt qua mỗi vòng (thêm `↓` hoặc đổi thân vòng lặp: mọi đường đi qua thân, kể cả đường `⊡`, phải làm hai vế của điều kiện tiến lại gần nhau)".to_string()
                    + &cand_vars
                        .get(&(key.clone(), *head))
                        .zip(bodies.iter().find(|b| &b.key == key))
                        .map_or_else(String::new, |(v, b)| {
                            explain::cause(b, gt_mir::BasicBlock(*head), v)
                        })
                    + &inferred_hint(
                        match shape_hints.get(&(key.clone(), *head)) {
                            Some(h) => h,
                            None => "",
                        },
                        continue_loops.contains(&(key.clone(), *head)),
                    );
            if rep.is_some_and(|r| r.budget_exhausted) {
                msg.push_str(BUDGET_HINT);
            }
            bag.push(mk(t, "E0701", *node, Span::new(span.start, span.end), msg));
        } else {
            // GÓI 6 S2/S3: hàm vượt giới hạn của bộ chứng minh (biến biến-thể-vòng-lặp hoặc biến theo dõi > 24) bỏ quan hệ giữa các biến nên vòng ĐÚNG cũng bị từ chối (fail-closed):
            // nói rõ nguyên nhân thay vì để người dùng tưởng chương trình sai.
            let need = ghost_need(&info, key);
            // chỉ để quyết định lời nhắc (không ảnh hưởng phán quyết): thiếu báo cáo thân ⇒ không nhắc
            let dropped = match rep {
                Some(r) => !r.zone_dropped.is_empty(),
                None => false,
            };
            let mut msg =
                "không chứng minh được biến thể `↓` luôn ≥ 0 và giảm ít nhất 1 qua mỗi vòng; bước giảm cần cận dưới ≥ 1 thấy được ở đây: hằng, `⊳ d > 0`, `⊲ result > 0` của hàm được gọi, hoặc nhánh `⎇ d > 0`"
                    .to_string();
            if or_loops.contains(&(key.clone(), *head)) {
                if matches!(split_reports.get(key), Some(Some((_, heads, _))) if heads.contains(head))
                {
                    msg.push_str("; điều kiện dùng `∨`, đã thử chứng minh riêng cho từng đường vào thân: mọi đường đều phải làm `↓` giảm, hoặc tách thành hai vòng nối tiếp");
                } else {
                    msg.push_str("; điều kiện dùng `∨` mà vòng này không tách được theo đường vào (vòng lồng, thân quá lớn hoặc quá nhiều biến): tách thành hai vòng nối tiếp, hoặc viết hàm riêng cho vòng");
                }
            }
            if let Some(h) = shape_hints.get(&(key.clone(), *head)) {
                msg.push_str(h);
            }
            if continue_loops.contains(&(key.clone(), *head)) {
                msg.push_str(CONTINUE_HINT);
            }
            if need > gt_oblig::analysis::GHOST_MAX_VARS || dropped {
                msg.push_str(&format!(
                    "; lưu ý: hàm này vượt giới hạn của bộ chứng minh (tối đa {} biến theo dõi và {} biến biến-thể vòng lặp mỗi hàm) nên quan hệ giữa các biến bị bỏ và vòng đúng cũng có thể bị từ chối — tách các vòng lặp/phần thân thành hàm nhỏ hơn (docs/LIMITS_AUDIT.md)",
                    gt_oblig::analysis::ZONE_MAX_VARS,
                    gt_oblig::analysis::GHOST_MAX_VARS
                ));
            }
            if rep.is_some_and(|r| r.budget_exhausted) {
                msg.push_str(BUDGET_HINT);
            }
            bag.push(mk(t, "E0702", *node, Span::new(span.start, span.end), msg));
        }
    }
    // lời gọi đệ quy
    // ADR-M8-34: hàm có nhiều bộ đích: nghĩa vụ của lời gọi đệ quy lấy từ các bản sao (mỗi bộ một bản), không lấy từ thân gốc còn lời gọi
    // trait. Kiểm chung một đồ thị cạnh giữ theo HÀM nên vòng đi chéo giữa các bản cũng bị thấy.
    let base = bodies.len();
    let mut checked = bodies.clone();
    let mut copy_info = info.clone();
    // bản sao chỉ để lấy nghĩa vụ của lời gọi: vòng lặp của nó đã được kiểm trên thân gốc, không sinh lại nghĩa vụ vòng
    for copy in &plan.copies {
        copy_info.loops.remove(&copy.key);
        let Some(&i) = by_node.get(&copy.node) else {
            continue;
        };
        per_body[i].judged.retain(|j| !is_recursive_call(j));
        if info.scc.contains_key(&copy.node) {
            let mut rep = analyze_body(copy, &copy_info, prover);
            retry_with_named_call_results(copy, &copy_info, prover, &mut rep);
            checked.push(copy);
            per_body.push(rep);
        }
    }
    let failed = check_recursive_calls(&checked, &mut info, &mut per_body, prover);
    per_body.truncate(base);
    for (node, span) in failed {
        let caller = m.bodies.iter().find(|b| {
            b.blocks.iter().any(|bb| {
                bb.terminator
                    .as_ref()
                    .is_some_and(|x| x.source.node == node)
            })
        });
        let hint = caller.map_or_else(String::new, |b| {
            let position = mut_struct_params(t, b)
                .next()
                .map_or_else(String::new, |(_, n)| position_hint(n));
            position
                + &info
                    .fn_variant
                    .get(&b.node)
                    .map_or_else(String::new, |v| variant_hint(b, v))
        });
        bag.push(mk(
            t,
            "E0702",
            node,
            Span::new(span.0, span.1.max(span.0)),
            format!("không chứng minh được lời gọi đệ quy làm biến thể `↓` giảm nghiêm ngặt và vẫn ≥ 0; trong đệ quy tương hỗ, lời gọi giữ nguyên biến thể chỉ được khi không tạo thành chu trình toàn lời gọi giữ nguyên{hint}"),
        ));
    }
    // ADR-M8-47: bộ soát độc lập của đệ quy. Chỉ chạy khi luật đã nhận cả chương trình, nên chỉ có thể từ chối thêm.
    let mut report = bag.finish();
    if report.diagnostics.is_empty() {
        let mut more = Diagnostics::new(LIMIT);
        for u in rec_check::unconfirmed(t, m, &info) {
            more.push(mk(
                t,
                "E0702",
                u.node,
                Span::new(u.span.0, u.span.1.max(u.span.0)),
                format!(
                    "bộ soát đệ quy độc lập (ADR-M8-47) không xác nhận được lời gọi này dừng: {}",
                    u.why
                ),
            ));
        }
        report = more.finish();
    }
    TermOutput {
        report,
        per_body,
        loops_checked: loop_nodes.len(),
        loops_proved: proved,
        e0701_sites,
    }
}
