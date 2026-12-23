#![forbid(unsafe_code)]
//! gt-rank — NGHIÊN CỨU R8 (docs/research/R8_RANKING.md): ĐOÁN ứng viên bất biến có biến bóng và hàm xếp hạng tuyến tính cho mọi vòng
//! lặp của một thân MIR. Toàn bộ crate này KHÔNG tin cậy: nó chỉ đưa ứng viên; `gt_invcheck::check_body_term` (Houdini + kernel Farkas)
//! quyết định. Ứng viên sai chỉ làm mất độ chính xác, không bao giờ làm sai.
use gt_invcheck::{LEN_BASE, cong, ghost_var, retreating_edges};
use gt_mir::{BinOp, Body, Const, LocalKind, Operand, Rvalue, StatementKind};
use gt_oblig::I256;
use gt_oblig::Ty as ITy;
use gt_oblig::ir::{Prop, Term};
use gt_types::Ty as GTy;
use std::collections::{BTreeMap, BTreeSet};

/// Ứng viên cho `gt_invcheck::check_body_term`.
#[derive(Clone, Debug, Default)]
pub struct Guess {
    /// ứng viên bất biến THÊM ở đầu mỗi khối (ghép với ứng viên của M7)
    pub cands: Vec<Vec<Prop>>,
    /// ứng viên hàm xếp hạng cho từng đầu vòng
    pub rf: BTreeMap<usize, Vec<Term>>,
}

fn int_ty(body: &Body, l: usize) -> Option<ITy> {
    match &body.locals.get(l)?.ty {
        GTy::Int(it) => Some(ITy::new(it.bits(), it.signed())),
        _ => None,
    }
}

fn decode(bits: u128, ty: ITy) -> Option<I256> {
    let v = I256::from_u128(bits);
    let w = ty.bits;
    if ty.signed && (1..=128).contains(&w) && (bits >> (w - 1)) & 1 == 1 {
        v.checked_sub(I256::pow2(w)?)
    } else {
        Some(v)
    }
}

/// Local tạm gán đúng MỘT lần bằng bản sao một local nguyên/hằng ⇒ thay bằng nguồn (chỉ để đoán, không cần đúng).
fn aliases(body: &Body) -> Vec<Option<Term>> {
    let n = body.locals.len();
    let mut defs: Vec<Vec<&Rvalue>> = vec![Vec::new(); n];
    for bb in &body.blocks {
        for s in &bb.statements {
            if let StatementKind::Assign(p, rv) = &s.kind
                && p.projection.is_empty()
            {
                defs[p.local.index()].push(rv);
            }
        }
    }
    let mut al: Vec<Option<Term>> = vec![None; n];
    for _ in 0..4 {
        for l in 0..n {
            if matches!(
                body.locals[l].kind,
                LocalKind::User { .. } | LocalKind::Arg(_)
            ) {
                continue;
            }
            if let [Rvalue::Use(op)] = defs[l].as_slice() {
                al[l] = op_term(body, op, &al);
            }
        }
    }
    al
}

fn op_term(body: &Body, op: &Operand, al: &[Option<Term>]) -> Option<Term> {
    match op {
        Operand::Const(Const::Int { bits, ty }) => {
            decode(*bits, ITy::new(ty.bits(), ty.signed())).map(Term::Int)
        }
        Operand::Copy(p) | Operand::Move(p) if p.projection.is_empty() => {
            let l = p.local.index();
            if let Some(t) = al.get(l).cloned().flatten() {
                return Some(t);
            }
            int_ty(body, l)?;
            Some(Term::Var(u32::try_from(l).ok()?))
        }
        _ => None,
    }
}

fn ghostify(t: &Term, h: usize) -> Option<Term> {
    Some(match t {
        Term::Int(v) => Term::Int(*v),
        Term::Var(v) if *v < LEN_BASE => Term::Var(ghost_var(h, *v as usize)?),
        Term::Add(a, b) => Term::add(ghostify(a, h)?, ghostify(b, h)?),
        Term::Sub(a, b) => Term::sub(ghostify(a, h)?, ghostify(b, h)?),
        Term::Neg(a) => Term::Neg(Box::new(ghostify(a, h)?)),
        _ => return None,
    })
}

fn push_unique<T: PartialEq>(v: &mut Vec<T>, x: T) {
    if !v.contains(&x) {
        v.push(x);
    }
}

/// NGHIÊN CỨU §9: bật ứng viên đồng dư (cần `gt_invcheck::Options::int_cuts`). Mặc định TẮT.
pub static CONG_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Đoán ứng viên cho mọi vòng (đầu vòng = đích cạnh lùi theo RPO, thân vòng = khối tới được NGƯỢC từ nguồn cạnh lùi mà không qua đầu vòng).
///
/// - nguyên tử: mọi phép so sánh `a ⋈ b` (sau khi thay bản sao tạm) trong thân vòng;
/// - bất biến ở đầu vòng và trong thân: `a ≤ b`, `b ≤ a`;
/// - hàm xếp hạng: `b − a`, `a − b` cho mỗi nguyên tử, `x − min(T)` và `max(T) − x` cho mỗi biến người viết bị gán trong vòng;
/// - ở khối trong thân (≠ đầu vòng): quan hệ với biến bóng `x ≤ g_x`, `g_x ≤ x`, `f(x) ≤ f(g)`, `f(x) ≤ f(g) − 1`.
#[must_use]
pub fn guess(body: &Body) -> Guess {
    let n = body.blocks.len();
    let mut g = Guess {
        cands: vec![Vec::new(); n],
        rf: BTreeMap::new(),
    };
    let al = aliases(body);
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (b, bd) in body.blocks.iter().enumerate() {
        if let Some(t) = &bd.terminator {
            for s in t.kind.successors() {
                if s.index() < n {
                    preds[s.index()].push(b);
                }
            }
        }
    }
    let mut srcs: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (u, h) in retreating_edges(body) {
        srcs.entry(h).or_default().push(u);
    }
    let one = Term::Int(I256::from_i128(1));
    for (&h, us) in &srcs {
        let mut lp: BTreeSet<usize> = BTreeSet::new();
        lp.insert(h);
        let mut stack: Vec<usize> = us.clone();
        while let Some(b) = stack.pop() {
            if lp.insert(b) {
                stack.extend(preds[b].iter().copied());
            }
        }
        let mut atoms: Vec<(Term, Term)> = Vec::new();
        let mut modified: BTreeSet<usize> = BTreeSet::new();
        // NGHIÊN CỨU §9: mô-đun đồng dư = |hằng| của phép cộng/trừ trong thân vòng, trong [2, 8]
        let mut moduli: BTreeSet<i128> = BTreeSet::new();
        for &b in &lp {
            for s in &body.blocks[b].statements {
                let StatementKind::Assign(p, rv) = &s.kind else {
                    continue;
                };
                if p.projection.is_empty()
                    && matches!(
                        body.locals[p.local.index()].kind,
                        LocalKind::User { .. } | LocalKind::Arg(_)
                    )
                    && int_ty(body, p.local.index()).is_some()
                {
                    modified.insert(p.local.index());
                }
                if let Rvalue::BinaryOp(BinOp::Add | BinOp::Sub, _, c)
                | Rvalue::CheckedBinaryOp(BinOp::Add | BinOp::Sub, _, c) = rv
                    && let Some(Term::Int(k)) = op_term(body, c, &al)
                    && let Some(k) = k.to_i128()
                    && (2..=8).contains(&k.unsigned_abs())
                {
                    moduli.insert(k.abs());
                }
                if let Rvalue::BinaryOp(bo, a, c) = rv
                    && matches!(
                        bo,
                        BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Ne | BinOp::Eq
                    )
                    && let (Some(ta), Some(tc)) = (op_term(body, a, &al), op_term(body, c, &al))
                    && ta != tc
                {
                    push_unique(&mut atoms, (ta, tc));
                }
            }
        }
        let mut inv: Vec<Prop> = Vec::new();
        let mut rf: Vec<Term> = Vec::new();
        for (a, c) in &atoms {
            push_unique(&mut inv, Prop::Le(a.clone(), c.clone()));
            push_unique(&mut inv, Prop::Le(c.clone(), a.clone()));
            push_unique(&mut rf, Term::sub(c.clone(), a.clone()));
            push_unique(&mut rf, Term::sub(a.clone(), c.clone()));
        }
        for &x in &modified {
            let Some(ty) = int_ty(body, x) else { continue };
            let Ok(xv) = u32::try_from(x) else { continue };
            push_unique(&mut rf, Term::sub(Term::Var(xv), Term::Int(ty.min())));
            push_unique(&mut rf, Term::sub(Term::Int(ty.max()), Term::Var(xv)));
        }
        let mut congs: Vec<Prop> = Vec::new();
        if CONG_ON.load(std::sync::atomic::Ordering::Relaxed) {
            for &x in &modified {
                let Ok(xv) = u32::try_from(x) else { continue };
                for &m in &moduli {
                    for r in 0..m {
                        congs.push(cong(Term::Var(xv), m, r));
                    }
                }
            }
        }
        for &b in &lp {
            for p in &inv {
                push_unique(&mut g.cands[b], p.clone());
            }
            for p in &congs {
                push_unique(&mut g.cands[b], p.clone());
            }
            if b == h {
                continue;
            }
            for &x in &modified {
                let (Ok(xv), Some(gx)) = (u32::try_from(x), ghost_var(h, x)) else {
                    continue;
                };
                push_unique(&mut g.cands[b], Prop::Le(Term::Var(xv), Term::Var(gx)));
                push_unique(&mut g.cands[b], Prop::Le(Term::Var(gx), Term::Var(xv)));
            }
            for f in &rf {
                if let Some(fg) = ghostify(f, h) {
                    push_unique(&mut g.cands[b], Prop::Le(f.clone(), fg.clone()));
                    push_unique(
                        &mut g.cands[b],
                        Prop::Le(f.clone(), Term::sub(fg, one.clone())),
                    );
                }
            }
        }
        g.rf.insert(h, rf);
    }
    g
}
