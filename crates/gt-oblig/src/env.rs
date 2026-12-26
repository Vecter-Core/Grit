//! Môi trường trừu tượng: khoảng cho mỗi biến nguyên + zone trên tập con biến + nguyên tử logic đã biết (ADR-025 §2). Dùng chung
//! cho bộ giải chính (dựng lại từ `hyps`) và cho bộ phân tích luồng (trạng thái tại mỗi điểm).
//! Soundness: mọi `assume` chỉ THU HẸP bằng suy luận hợp lệ; `assign` chỉ ghi quan hệ zone khi phép gán là tuyến tính đơn vị đã
//! chứng minh/được bảo đảm không tràn (điều kiện (a) của Giang); số học hằng zone có kiểm tràn (tràn ⇒ bỏ ràng buộc).
use crate::int::I256;
use crate::interval::{B, Interval, Tri, Ty};
use crate::ir::{Prop, Term, VarId};
use crate::zone::Zone;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Dạng tuyến tính đơn vị: `Σ s_k · x_k + c` (tối đa 2 biến, hệ số ±1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lin {
    pub vars: Vec<(i8, VarId)>,
    pub c: I256,
}

/// Gộp hệ số cùng biến; tích luỹ bằng `i64` (V3-12e: `i8` quấn vòng khi ≥ 128/256 lần cùng một biến ⇒ hệ số `256·x ≡ 0` làm biến biến mất);
/// hệ số `|k| > 1` hoặc quá 4 biến ⇒ `None` (không biểu diễn).
fn merge_coeffs(it: impl Iterator<Item = (i8, VarId)>) -> Option<Vec<(i8, VarId)>> {
    let mut acc: Vec<(i64, VarId)> = Vec::new();
    for (s, v) in it {
        if let Some(e) = acc.iter_mut().find(|(_, w)| *w == v) {
            e.0 += i64::from(s);
        } else {
            acc.push((i64::from(s), v));
        }
    }
    acc.retain(|(s, _)| *s != 0);
    if acc.iter().any(|(s, _)| s.abs() > 1) || acc.len() > 4 {
        return None;
    }
    Some(acc.into_iter().map(|(s, v)| (s as i8, v)).collect())
}

#[must_use]
pub fn lin(t: &Term) -> Option<Lin> {
    fn go(t: &Term, sign: i8, out: &mut Lin) -> Option<()> {
        match t {
            Term::Int(c) => {
                out.c = if sign > 0 {
                    out.c.checked_add(*c)?
                } else {
                    out.c.checked_sub(*c)?
                };
                Some(())
            }
            Term::Var(v) => {
                out.vars.push((sign, *v));
                Some(())
            }
            Term::Add(a, b) => {
                go(a, sign, out)?;
                go(b, sign, out)
            }
            Term::Sub(a, b) => {
                go(a, sign, out)?;
                go(b, -sign, out)
            }
            Term::Neg(a) => go(a, -sign, out),
            Term::Mul(..) | Term::Uf(..) => None,
        }
    }
    let mut l = Lin {
        vars: vec![],
        c: I256::ZERO,
    };
    go(t, 1, &mut l)?;
    l.vars = merge_coeffs(l.vars.iter().copied())?;
    Some(l)
}

/// `a − b` dạng tuyến tính (gộp biến, bỏ hệ số 0); `None` nếu quá 2 biến hoặc tràn.
#[must_use]
pub fn lin_diff(a: &Lin, b: &Lin) -> Option<Lin> {
    let mut vars = a.vars.clone();
    for (s, v) in &b.vars {
        vars.push((-s, *v));
    }
    let merged = merge_coeffs(vars.into_iter())?;
    Some(Lin {
        vars: merged,
        c: a.c.checked_sub(b.c)?,
    })
}

/// `t = k·v + c` với `t` chỉ nhắc biến `v` (hằng, `+`, `−`, đổi dấu, nhân với HẰNG); `None` nếu nhắc biến khác, nhân hai biểu thức chứa biến,
/// hàm không diễn giải hoặc tràn `i128` (Kiểm kê GĐ1 2026-11-30: `x ← x * 2`).
fn self_affine(t: &Term, v: VarId) -> Option<(i128, i128)> {
    match t {
        Term::Int(c) => Some((0, c.to_i128()?)),
        Term::Var(w) if *w == v => Some((1, 0)),
        Term::Var(_) | Term::Uf(..) => None,
        Term::Add(a, b) => {
            let (ka, ca) = self_affine(a, v)?;
            let (kb, cb) = self_affine(b, v)?;
            Some((ka.checked_add(kb)?, ca.checked_add(cb)?))
        }
        Term::Sub(a, b) => {
            let (ka, ca) = self_affine(a, v)?;
            let (kb, cb) = self_affine(b, v)?;
            Some((ka.checked_sub(kb)?, ca.checked_sub(cb)?))
        }
        Term::Neg(a) => {
            let (k, c) = self_affine(a, v)?;
            Some((k.checked_neg()?, c.checked_neg()?))
        }
        Term::Mul(a, b) => {
            let (ka, ca) = self_affine(a, v)?;
            let (kb, cb) = self_affine(b, v)?;
            match (ka, kb) {
                (0, _) => Some((kb.checked_mul(ca)?, cb.checked_mul(ca)?)),
                (_, 0) => Some((ka.checked_mul(cb)?, ca.checked_mul(cb)?)),
                _ => None,
            }
        }
    }
}

fn i128_of(v: I256) -> Option<i128> {
    v.to_i128()
}

const CHUNK: usize = 32;
type Chunk = [Option<(Ty, Interval)>; CHUNK];

/// Khoảng của mỗi biến, chia mảnh theo id. Bộ phân tích giữ một `Env` cho mỗi khối, mà hai khối kề nhau chỉ khác vài biến: các bản chép dùng
/// chung mảnh không đổi và chỉ chép mảnh nào bị GHI KHÁC giá trị cũ (thân dài từng tốn 3,7 GB). Thứ tự duyệt = id tăng dần.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct IvMap(BTreeMap<u32, Arc<Chunk>>);

fn split(v: VarId) -> (u32, usize) {
    let n = CHUNK as u32;
    (v / n, (v % n) as usize)
}

impl IvMap {
    fn get(&self, v: VarId) -> Option<(Ty, Interval)> {
        let (c, i) = split(v);
        self.0.get(&c)?[i]
    }

    fn insert(&mut self, v: VarId, x: (Ty, Interval)) {
        let (c, i) = split(v);
        let chunk = self.0.entry(c).or_insert_with(|| Arc::new([None; CHUNK]));
        if chunk[i] != Some(x) {
            Arc::make_mut(chunk)[i] = Some(x);
        }
    }

    /// Đặt khoảng của biến ĐÃ khai báo; biến lạ ⇒ không làm gì.
    fn set(&mut self, v: VarId, iv: Interval) {
        if let Some((ty, _)) = self.get(v) {
            self.insert(v, (ty, iv));
        }
    }

    fn iter(&self) -> impl Iterator<Item = (VarId, Ty, Interval)> + '_ {
        self.0.iter().flat_map(|(c, chunk)| {
            let base = *c * CHUNK as u32;
            (base..)
                .zip(chunk.iter())
                .filter_map(|(v, x)| x.map(|(ty, iv)| (v, ty, iv)))
        })
    }

    /// `f(kiểu, khoảng ở đây, khoảng ở `o`)` cho mọi biến ở đây. Mảnh dùng chung được bỏ qua, nên `f(_, x, Some(x))` phải bằng `x`.
    fn merge(&self, o: &IvMap, f: impl Fn(Ty, Interval, Option<Interval>) -> Interval) -> IvMap {
        let mut r = self.clone();
        for (c, chunk) in &mut r.0 {
            let other = o.0.get(c);
            if other.is_some_and(|x| Arc::ptr_eq(x, chunk)) {
                continue;
            }
            for i in 0..CHUNK {
                let Some((ty, iv)) = chunk[i] else { continue };
                let new = f(ty, iv, other.and_then(|x| x[i]).map(|x| x.1));
                if new != iv {
                    Arc::make_mut(chunk)[i] = Some((ty, new));
                }
            }
        }
        r
    }

    /// Mọi biến có ở cả hai bên: khoảng ở đây ⊆ khoảng ở `o`.
    fn subset_of(&self, o: &IvMap) -> bool {
        self.0.iter().all(|(c, chunk)| {
            o.0.get(c).is_none_or(|x| {
                Arc::ptr_eq(x, chunk)
                    || chunk.iter().zip(x.iter()).all(|(a, b)| match (a, b) {
                        (Some((_, a)), Some((_, b))) => a.subset_of(*b),
                        _ => true,
                    })
            })
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Env {
    iv: IvMap,
    /// không đổi sau `new`: mọi bản chép dùng chung
    zv: Arc<BTreeMap<VarId, usize>>,
    zone: Zone,
    atoms: BTreeMap<VarId, bool>,
    dead: bool,
}

impl Env {
    /// `zone_vars`: biến được cấp chỗ trong zone (theo thứ tự cho trước, tất định).
    #[must_use]
    pub fn new(zone_vars: &[VarId]) -> Env {
        let zv: BTreeMap<VarId, usize> = zone_vars
            .iter()
            .copied()
            .enumerate()
            .map(|(i, v)| (v, i))
            .collect();
        Env {
            iv: IvMap::default(),
            zone: Zone::new(zv.len()),
            zv: Arc::new(zv),
            atoms: BTreeMap::new(),
            dead: false,
        }
    }

    pub fn declare(&mut self, v: VarId, ty: Ty) {
        self.iv.insert(v, (ty, ty.range()));
    }

    #[must_use]
    pub fn is_dead(&self) -> bool {
        self.dead
    }

    pub fn kill(&mut self) {
        self.dead = true;
    }

    #[must_use]
    pub fn ty(&self, v: VarId) -> Option<Ty> {
        self.iv.get(v).map(|x| x.0)
    }

    #[must_use]
    pub fn interval(&self, v: VarId) -> Interval {
        self.iv.get(v).map_or_else(Interval::top, |x| x.1)
    }

    #[must_use]
    pub fn atom(&self, a: VarId) -> Option<bool> {
        self.atoms.get(&a).copied()
    }

    pub fn set_atom(&mut self, a: VarId, val: bool) {
        self.atoms.insert(a, val);
    }

    pub fn forget_atom(&mut self, a: VarId) {
        self.atoms.remove(&a);
    }

    /// Giữ lại chỉ các nguyên tử thoả `keep`.
    pub fn retain_atoms(&mut self, keep: impl Fn(VarId) -> bool) {
        self.atoms.retain(|a, _| keep(*a));
    }

    #[must_use]
    pub fn zone_bound(&self, x: VarId, y: VarId) -> Option<i128> {
        let (i, j) = (*self.zv.get(&x)?, *self.zv.get(&y)?);
        self.zone.get(i, j)
    }

    #[must_use]
    pub fn in_zone(&self, v: VarId) -> bool {
        self.zv.contains_key(&v)
    }

    pub fn vars(&self) -> impl Iterator<Item = VarId> + '_ {
        self.iv.iter().map(|(v, _, _)| v)
    }

    pub fn atom_ids(&self) -> impl Iterator<Item = (VarId, bool)> + '_ {
        self.atoms.iter().map(|(k, v)| (*k, *v))
    }

    /// Quên mọi thứ về `v` (gán đè không biết): về khoảng của kiểu, xoá quan hệ zone.
    pub fn forget(&mut self, v: VarId) {
        if let Some(ty) = self.ty(v) {
            self.iv.set(v, ty.range());
        }
        if let Some(i) = self.zv.get(&v).copied() {
            self.zone.forget(i);
        }
    }

    /// Bỏ mọi quan hệ zone (hết ngân sách, D20): còn khoảng.
    pub fn drop_relations(&mut self) {
        self.zone.drop_all();
    }

    // ------------------------------------------------------------ lượng giá

    #[must_use]
    pub fn eval_term(&self, t: &Term) -> Interval {
        match t {
            Term::Int(c) => Interval::point(*c),
            Term::Var(v) => self.interval(*v),
            Term::Add(a, b) => self.eval_term(a).add(self.eval_term(b)),
            Term::Sub(a, b) => self.eval_term(a).sub(self.eval_term(b)),
            Term::Mul(a, b) => self.eval_term(a).mul(self.eval_term(b)),
            Term::Neg(a) => self.eval_term(a).neg(),
            // hàm không diễn giải: không biết gì về giá trị ⇒ khoảng tuỳ ý (sound)
            Term::Uf(..) => Interval::top(),
        }
    }

    /// Khoảng của `t` giao với cận zone của chính `t` (dạng tuyến tính `c + Σ ±x`): đọc được `i − n ≤ −1` mà khoảng đơn lẻ không thấy.
    /// Cả hai là biên ngoài ĐÚNG nên giao cũng đúng; nếu giao rỗng (chỉ khi trạng thái chết) trả khoảng thuần để không tạo khoảng sai.
    #[must_use]
    pub fn eval_term_zone(&self, t: &Term) -> Interval {
        let iv = self.eval_term(t);
        let Some(p) = lin(t) else { return iv };
        let (up, lo) = self.zone_diff(&p);
        let (mut l, mut h) = (iv.lo, iv.hi);
        if let Some(u) = up
            && B::Fin(u) < h
        {
            h = B::Fin(u);
        }
        if let Some(v) = lo
            && B::Fin(v) > l
        {
            l = B::Fin(v);
        }
        if l > h { iv } else { Interval { lo: l, hi: h } }
    }

    /// Cận trên/dưới của `P = a − b` dùng zone (hai biến ngược dấu cùng trong zone).
    fn zone_diff(&self, p: &Lin) -> (Option<I256>, Option<I256>) {
        // hai vế cùng biểu thức (các biến triệt tiêu): P = c CHÍNH XÁC (vd `x == x`, `x + 1 > x`)
        if p.vars.is_empty() {
            return (Some(p.c), Some(p.c));
        }
        // P = c + Σ (x_i − y_i) (mỗi biến dương ghép một biến âm; hệ số ±1 do `lin`):
        //   x_i − y_i ≤ m[x_i][y_i]  nên  P ≤ c + Σ m[x_i][y_i];   y_i − x_i ≤ m[y_i][x_i]  nên  P ≥ c − Σ m[y_i][x_i].
        // Hai cận độc lập nên mỗi cận chọn phép ghép TỐT NHẤT riêng (≤ 4 cặp ⇒ ≤ 24 hoán vị); ghép nào cũng cho cận ĐÚNG.
        let pos: Vec<VarId> = p
            .vars
            .iter()
            .filter(|(s, _)| *s > 0)
            .map(|(_, v)| *v)
            .collect();
        let neg: Vec<VarId> = p
            .vars
            .iter()
            .filter(|(s, _)| *s < 0)
            .map(|(_, v)| *v)
            .collect();
        if pos.len() != neg.len() || pos.len() > 4 || p.vars.iter().any(|(s, _)| s.abs() != 1) {
            return (None, None);
        }
        let n = pos.len();
        let mut idx: Vec<usize> = (0..n).collect();
        let (mut best_up, mut best_lo): (Option<I256>, Option<I256>) = (None, None);
        let mut consider = |perm: &[usize]| {
            let mut up = Some(p.c);
            let mut lo = Some(p.c);
            for (i, &j) in perm.iter().enumerate() {
                up = match (up, self.zone_bound(pos[i], neg[j])) {
                    (Some(u), Some(m)) => u.checked_add(I256::from_i128(m)),
                    _ => None,
                };
                lo = match (lo, self.zone_bound(neg[j], pos[i])) {
                    (Some(l), Some(m)) => l.checked_sub(I256::from_i128(m)),
                    _ => None,
                };
            }
            if let Some(u) = up
                && best_up.is_none_or(|b| u < b)
            {
                best_up = Some(u);
            }
            if let Some(l) = lo
                && best_lo.is_none_or(|b| l > b)
            {
                best_lo = Some(l);
            }
        };
        // Heap: duyệt mọi hoán vị
        fn heap(k: usize, a: &mut Vec<usize>, f: &mut impl FnMut(&[usize])) {
            if k <= 1 {
                f(a);
                return;
            }
            for i in 0..k {
                heap(k - 1, a, f);
                if k.is_multiple_of(2) {
                    a.swap(i, k - 1);
                } else {
                    a.swap(0, k - 1);
                }
            }
        }
        heap(n, &mut idx, &mut consider);
        (best_up, best_lo)
    }

    fn tri_le(&self, a: &Term, b: &Term, strict: bool) -> Tri {
        // a ≤ b  (hoặc a < b)
        let (ia, ib) = (self.eval_term(a), self.eval_term(b));
        let one = I256::from_i128(1);
        // chắc chắn đúng: hi(a) + strict ≤ lo(b)
        if let (B::Fin(ha), B::Fin(lb)) = (ia.hi, ib.lo) {
            let lhs = if strict {
                ha.checked_add(one)
            } else {
                Some(ha)
            };
            if lhs.is_some_and(|v| v <= lb) {
                return Tri::Yes;
            }
        }
        // chắc chắn sai: a ≤ b sai ⇔ a ≥ b + 1 ; a < b sai ⇔ a ≥ b
        if let (B::Fin(la), B::Fin(hb)) = (ia.lo, ib.hi) {
            let need = if strict {
                Some(hb)
            } else {
                hb.checked_add(one)
            };
            if need.is_some_and(|n| la >= n) {
                return Tri::No;
            }
        }
        // zone: P = a − b
        if let (Some(la), Some(lb)) = (lin(a), lin(b))
            && let Some(p) = lin_diff(&la, &lb)
        {
            let (up, lo) = self.zone_diff(&p);
            // a ≤ b ⇔ P ≤ 0 ; a < b ⇔ P ≤ −1
            if let Some(u) = up
                && u <= I256::from_i128(-i128::from(strict))
            {
                return Tri::Yes;
            }
            // sai: a ≤ b sai ⇔ P ≥ 1 ; a < b sai ⇔ P ≥ 0
            if let Some(l) = lo
                && l >= I256::from_i128(i128::from(!strict))
            {
                return Tri::No;
            }
        }
        Tri::Maybe
    }

    #[must_use]
    pub fn eval_prop(&self, p: &Prop) -> Tri {
        fn not(t: Tri) -> Tri {
            match t {
                Tri::Yes => Tri::No,
                Tri::No => Tri::Yes,
                Tri::Maybe => Tri::Maybe,
            }
        }
        match p {
            Prop::True => Tri::Yes,
            Prop::False => Tri::No,
            Prop::Le(a, b) => self.tri_le(a, b, false),
            Prop::Lt(a, b) => self.tri_le(a, b, true),
            Prop::Eq(a, b) => {
                let (l, r) = (self.tri_le(a, b, false), self.tri_le(b, a, false));
                match (l, r) {
                    (Tri::Yes, Tri::Yes) => Tri::Yes,
                    (Tri::No, _) | (_, Tri::No) => Tri::No,
                    _ => Tri::Maybe,
                }
            }
            Prop::Ne(a, b) => not(self.eval_prop(&Prop::Eq(a.clone(), b.clone()))),
            Prop::And(v) => {
                let mut r = Tri::Yes;
                for q in v {
                    match self.eval_prop(q) {
                        Tri::No => return Tri::No,
                        Tri::Maybe => r = Tri::Maybe,
                        Tri::Yes => {}
                    }
                }
                r
            }
            Prop::Or(v) => {
                let mut r = Tri::No;
                for q in v {
                    match self.eval_prop(q) {
                        Tri::Yes => return Tri::Yes,
                        Tri::Maybe => r = Tri::Maybe,
                        Tri::No => {}
                    }
                }
                r
            }
            Prop::Not(q) => not(self.eval_prop(q)),
            // nút của Phase 2: không đánh giá được ⇒ Maybe (không bao giờ Yes)
            Prop::Forall(..) | Prop::Exists(..) | Prop::Pred(..) => Tri::Maybe,
            Prop::Atom(a) => match self.atoms.get(a) {
                Some(true) => Tri::Yes,
                Some(false) => Tri::No,
                None => Tri::Maybe,
            },
        }
    }

    // ------------------------------------------------------------ thu hẹp

    fn refine_hi(&mut self, v: VarId, hi: B) {
        if let Some((_, iv)) = self.iv.get(v) {
            if hi < iv.lo {
                self.dead = true;
            } else if hi < iv.hi {
                self.iv.set(v, Interval { hi, ..iv });
            }
        }
    }

    fn refine_lo(&mut self, v: VarId, lo: B) {
        if let Some((_, iv)) = self.iv.get(v) {
            if lo > iv.hi {
                self.dead = true;
            } else if lo > iv.lo {
                self.iv.set(v, Interval { lo, ..iv });
            }
        }
    }

    /// Lan truyền zone → khoảng (và kiểm rỗng). Lặp tới ổn định (tối đa số biến + 1 lượt).
    pub fn reduce(&mut self) {
        if self.zone.is_empty_set() {
            self.dead = true;
        }
        if self.dead {
            return;
        }
        let zvars: Vec<(VarId, usize)> = self.zv.iter().map(|(v, i)| (*v, *i)).collect();
        // bản chép khoảng theo thứ tự `zvars` (đọc lại sau mỗi lần siết): khỏi tra bảng hai lần cho MỖI cặp biến.
        let mut ivs: Vec<Interval> = zvars.iter().map(|&(v, _)| self.interval(v)).collect();
        for _ in 0..=zvars.len() {
            let mut changed = false;
            for (a, &(x, i)) in zvars.iter().enumerate() {
                for (b, &(y, j)) in zvars.iter().enumerate() {
                    if x == y {
                        continue;
                    }
                    let Some(c) = self.zone.get(i, j) else {
                        continue;
                    };
                    let cc = I256::from_i128(c);
                    let (ix, iy) = (ivs[a], ivs[b]);
                    // x ≤ y + c ⇒ hi(x) ≤ hi(y) + c ; lo(y) ≥ lo(x) − c
                    if let B::Fin(hy) = iy.hi
                        && let Some(h) = hy.checked_add(cc)
                        && B::Fin(h) < ix.hi
                    {
                        self.refine_hi(x, B::Fin(h));
                        ivs[a] = self.interval(x);
                        changed = true;
                    }
                    if let B::Fin(lx) = ix.lo
                        && let Some(l) = lx.checked_sub(cc)
                        && B::Fin(l) > iy.lo
                    {
                        self.refine_lo(y, B::Fin(l));
                        ivs[b] = self.interval(y);
                        changed = true;
                    }
                }
            }
            if self.dead || !changed {
                break;
            }
        }
    }

    /// Giả thiết `a ≤ b` (hoặc `a < b`).
    fn assume_le(&mut self, a: &Term, b: &Term, strict: bool) {
        let (ia, ib) = (self.eval_term(a), self.eval_term(b));
        // rỗng nếu chắc chắn sai
        if self.tri_le(a, b, strict) == Tri::No {
            self.dead = true;
            return;
        }
        let (Some(la), Some(lb)) = (lin(a), lin(b)) else {
            // phi tuyến: chỉ dùng khoảng trên biến trần
            if let Term::Var(x) = a
                && let B::Fin(hb) = ib.hi
            {
                let h = if strict {
                    hb.checked_sub(I256::from_i128(1))
                } else {
                    Some(hb)
                };
                if let Some(h) = h {
                    self.refine_hi(*x, B::Fin(h));
                }
            }
            if let Term::Var(y) = b
                && let B::Fin(la2) = ia.lo
            {
                let l = if strict {
                    la2.checked_add(I256::from_i128(1))
                } else {
                    Some(la2)
                };
                if let Some(l) = l {
                    self.refine_lo(*y, B::Fin(l));
                }
            }
            self.reduce();
            return;
        };
        // P = a − b ≤ −strict ⇒ Σ s_k x_k + c ≤ 0 với c = P.c (+ 1 nếu strict)
        let Some(p) = lin_diff(&la, &lb) else { return };
        let merged = p.vars;
        let mut c = p.c;
        if strict {
            let Some(c2) = c.checked_add(I256::from_i128(1)) else {
                return;
            };
            c = c2;
        }
        // Σ s_k x_k + c ≤ 0
        match merged.as_slice() {
            [] => {
                if c > I256::ZERO {
                    self.dead = true;
                }
            }
            [(s, x)] => {
                // s·x ≤ −c
                let Some(nc) = Some(c.negate()) else { return };
                if *s > 0 {
                    self.refine_hi(*x, B::Fin(nc));
                } else {
                    // −x ≤ −c ⇒ x ≥ c
                    self.refine_lo(*x, B::Fin(c));
                }
            }
            [(s1, x), (s2, y)] => {
                let (x, y) = (*x, *y);
                if *s1 > 0 && *s2 < 0 {
                    self.assume_diff(x, y, c.negate());
                } else if *s1 < 0 && *s2 > 0 {
                    self.assume_diff(y, x, c.negate());
                } else if *s1 > 0 {
                    // x + y ≤ −c ⇒ hi(x) ≤ −c − lo(y), hi(y) ≤ −c − lo(x)
                    let nc = c.negate();
                    let (ix, iy) = (self.interval(x), self.interval(y));
                    if let B::Fin(ly) = iy.lo
                        && let Some(h) = nc.checked_sub(ly)
                    {
                        self.refine_hi(x, B::Fin(h));
                    }
                    if let B::Fin(lx) = ix.lo
                        && let Some(h) = nc.checked_sub(lx)
                    {
                        self.refine_hi(y, B::Fin(h));
                    }
                } else {
                    // −x − y ≤ −c ⇒ x + y ≥ c ⇒ lo(x) ≥ c − hi(y), lo(y) ≥ c − hi(x)
                    let (ix, iy) = (self.interval(x), self.interval(y));
                    if let B::Fin(hy) = iy.hi
                        && let Some(l) = c.checked_sub(hy)
                    {
                        self.refine_lo(x, B::Fin(l));
                    }
                    if let B::Fin(hx) = ix.hi
                        && let Some(l) = c.checked_sub(hx)
                    {
                        self.refine_lo(y, B::Fin(l));
                    }
                }
            }
            _ => {}
        }
        self.reduce();
    }

    /// `x − y ≤ k` (zone nếu cả hai ở zone; luôn lan truyền sang khoảng qua `reduce`).
    fn assume_diff(&mut self, x: VarId, y: VarId, k: I256) {
        let Some(kk) = i128_of(k) else { return };
        if let (Some(i), Some(j)) = (self.zv.get(&x).copied(), self.zv.get(&y).copied()) {
            self.zone.add_le(i, j, kk);
        } else {
            // chỉ khoảng: hi(x) ≤ hi(y) + k ; lo(y) ≥ lo(x) − k
            let (ix, iy) = (self.interval(x), self.interval(y));
            if let B::Fin(hy) = iy.hi
                && let Some(h) = hy.checked_add(k)
            {
                self.refine_hi(x, B::Fin(h));
            }
            if let B::Fin(lx) = ix.lo
                && let Some(l) = lx.checked_sub(k)
            {
                self.refine_lo(y, B::Fin(l));
            }
        }
    }

    /// Giả thiết `p` đúng (`positive`) hay sai.
    pub fn assume(&mut self, p: &Prop, positive: bool) {
        if self.dead {
            return;
        }
        match (p, positive) {
            (Prop::True, true) | (Prop::False, false) => {}
            (Prop::True, false) | (Prop::False, true) => self.dead = true,
            (Prop::Not(q), pos) => self.assume(q, !pos),
            (Prop::And(v), true) => {
                for q in v {
                    self.assume(q, true);
                }
            }
            (Prop::Or(v), false) => {
                for q in v {
                    self.assume(q, false);
                }
            }
            (Prop::And(v), false) => {
                self.assume_disjunction(v.iter().map(|q| (q, false)).collect())
            }
            (Prop::Or(v), true) => self.assume_disjunction(v.iter().map(|q| (q, true)).collect()),
            (Prop::Le(a, b), true) => self.assume_le(a, b, false),
            (Prop::Lt(a, b), true) => self.assume_le(a, b, true),
            (Prop::Le(a, b), false) => self.assume_le(b, a, true),
            (Prop::Lt(a, b), false) => self.assume_le(b, a, false),
            (Prop::Eq(a, b), true) => {
                self.assume_le(a, b, false);
                self.assume_le(b, a, false);
            }
            (Prop::Ne(a, b), false) => {
                self.assume_le(a, b, false);
                self.assume_le(b, a, false);
            }
            (Prop::Ne(a, b), true) | (Prop::Eq(a, b), false) => self.assume_ne(a, b),
            // nút của Phase 2: giả thiết không học được gì (mất chính xác, vẫn sound)
            (Prop::Forall(..) | Prop::Exists(..) | Prop::Pred(..), _) => {}
            (Prop::Atom(a), pos) => {
                if self.atoms.get(a).is_some_and(|old| *old != pos) {
                    self.dead = true;
                } else {
                    self.atoms.insert(*a, pos);
                }
            }
        }
    }

    /// Phép tuyển: tính trạng thái cho từng nhánh rồi hợp (chỉ giữ thông tin chung).
    fn assume_disjunction(&mut self, alts: Vec<(&Prop, bool)>) {
        let mut acc: Option<Env> = None;
        for (q, pos) in alts {
            if self.eval_prop(q) == if pos { Tri::No } else { Tri::Yes } {
                continue; // nhánh chắc chắn sai
            }
            let mut e = self.clone();
            e.assume(q, pos);
            if e.dead {
                continue;
            }
            acc = Some(match acc {
                None => e,
                Some(a) => a.join(&e),
            });
        }
        match acc {
            Some(e) => *self = e,
            None => self.dead = true,
        }
    }

    /// `a ≠ b`: chỉ cắt biên khi một vế là hằng sát biên của vế kia.
    fn assume_ne(&mut self, a: &Term, b: &Term) {
        if self.tri_le(a, b, false) == Tri::Yes && self.tri_le(b, a, false) == Tri::Yes {
            self.dead = true;
            return;
        }
        // ADR-M8-06: `a ≠ b` và đã biết `a ≤ b` ⇒ `a < b` (đối xứng cho `b ≤ a`)
        if self.tri_le(a, b, false) == Tri::Yes {
            self.assume(&Prop::Lt(a.clone(), b.clone()), true);
        } else if self.tri_le(b, a, false) == Tri::Yes {
            self.assume(&Prop::Lt(b.clone(), a.clone()), true);
        }
        let one = I256::from_i128(1);
        let (Some(la), Some(lb)) = (lin(a), lin(b)) else {
            return;
        };
        // hiệu hằng bằng 0 (cùng biểu thức hai vế) ⇒ `a ≠ a` là mâu thuẫn
        if lin_diff(&la, &lb).is_some_and(|d| d.vars.is_empty() && d.c == I256::from_i128(0)) {
            self.dead = true;
            return;
        }
        // dạng  s·x + c ≠ k  với một biến và một hằng
        let (var_side, other) = match (la.vars.as_slice(), lb.vars.as_slice()) {
            ([(s, x)], []) => ((*s, *x, la.c), lb.c),
            ([], [(s, x)]) => ((*s, *x, lb.c), la.c),
            _ => return,
        };
        let (s, x, c) = var_side;
        // s·x + c ≠ other ⇒ x ≠ s·(other − c)
        let Some(d) = other.checked_sub(c) else {
            return;
        };
        let val = if s > 0 { d } else { d.negate() };
        let iv = self.interval(x);
        if iv.lo == B::Fin(val) {
            if let Some(n) = val.checked_add(one) {
                self.refine_lo(x, B::Fin(n));
            }
        } else if iv.hi == B::Fin(val)
            && let Some(n) = val.checked_sub(one)
        {
            self.refine_hi(x, B::Fin(n));
        }
        self.reduce();
    }

    // ------------------------------------------------------------ gán

    /// `v := t` (kết quả TOÁN HỌC của `t`; đường tràn đã abort nên giá trị tiếp tục nằm trong kiểu của `v`).
    pub fn assign(&mut self, v: VarId, t: &Term) {
        let Some(ty) = self.ty(v) else { return };
        let val = self.eval_term_zone(t);
        let l = lin(t);
        // quan hệ zone chỉ khi tuyến tính đơn vị MỘT biến (+ hằng) — điều kiện (a): đã chứng minh/bảo đảm không tràn
        let relation = match l.as_ref().map(|l| l.vars.as_slice()) {
            Some([(1, y)]) => l.as_ref().and_then(|l| i128_of(l.c)).map(|c| (*y, c)),
            _ => None,
        };
        // Kiểm kê GĐ1 (2026-11-30): `v := k·v + c`, k ≥ 2 (vòng nhân đôi `x ← x * 2`): KHÔNG tuyến tính đơn vị nhưng với khoảng CŨ
        // `v ∈ [L, H]` thì `v_mới − v_cũ = (k−1)·v_cũ + c ∈ [(k−1)L + c, (k−1)H + c]` (k − 1 > 0) ⇒ dịch quan hệ zone của `v` trong khoảng đó.
        // Giá trị là số học TOÁN HỌC (đường tràn đã abort) nên đẳng thức đúng chính xác.
        let scaled = if relation.is_none() {
            self_affine(t, v).filter(|(k, _)| *k >= 2)
        } else {
            None
        };
        // ADR-M8-20: `v := k·y + c`, k ≥ 2, `y ≠ v`: cùng phép biến đổi, `v − y = (k−1)·y + c` trong khoảng hiện tại của `y`.
        let from_other = if relation.is_none() && scaled.is_none() {
            self.scaled_other(v, t)
        } else {
            None
        };
        let self_step = match relation {
            None => l.as_ref().and_then(|l| self.self_step(v, l)),
            Some(_) => None,
        };
        // tính zone TRƯỚC khi ghi khoảng mới (cần khoảng cũ của y khi y == v)
        let zi = self.zv.get(&v).copied();
        if let (Some(i), Some((k, c))) = (zi, scaled) {
            let old = self.interval(v);
            let edge = |b: B| -> Option<i128> {
                match b {
                    B::Fin(x) => i128_of(x)?.checked_mul(k - 1)?.checked_add(c),
                    _ => None,
                }
            };
            self.zone.shift_range(i, edge(old.lo), edge(old.hi));
        }
        match (zi, relation) {
            (Some(i), Some((y, c))) if y == v => self.zone.shift(i, c),
            (Some(i), Some((y, c))) => match self.zv.get(&y).copied() {
                Some(j) => self.zone.assign_copy(i, j, c),
                None => self.zone.forget(i),
            },
            (Some(_), None) if scaled.is_some() => {}
            (Some(i), None) if from_other.is_some() => {
                if let Some((j, lo, hi)) = from_other {
                    self.zone.assign_copy(i, j, 0);
                    self.zone.shift_range(i, lo, hi);
                }
            }
            (Some(i), None) if crate::analysis::sum_rel_on() && self_step.is_some() => {
                // ADR-M8-03: `v := v + r` ⇒ mọi quan hệ zone của `v` dịch trong khoảng của `r` (đọc TRƯỚC khi ghi khoảng mới).
                if let Some((lo, hi)) = self_step {
                    self.zone.shift_range(i, lo, hi);
                }
            }
            (Some(i), None) => {
                self.zone.forget(i);
                if crate::analysis::sum_rel_on()
                    && let Some(l) = l.as_ref()
                {
                    self.sum_relations(i, v, l);
                }
            }
            _ => {}
        }
        match val.meet(ty.range()) {
            Some(iv) => self.iv.set(v, iv),
            None => {
                self.dead = true;
                return;
            }
        }
        self.reduce();
    }

    /// `t = k·y + c` với đúng một biến `y ≠ v` nằm trong zone và k ≥ 2: trả chỉ số zone của `y` và cận của `t − y`. Phía không tính được
    /// (không hữu hạn hoặc tràn `i128`) là `None`, tức bỏ cận phía đó.
    fn scaled_other(&self, v: VarId, t: &Term) -> Option<(usize, Option<i128>, Option<i128>)> {
        let mut vars = Vec::new();
        t.vars(&mut vars);
        vars.sort_unstable();
        vars.dedup();
        let [y] = vars.as_slice() else {
            return None;
        };
        let y = *y;
        let (k, c) = self_affine(t, y).filter(|(k, _)| *k >= 2)?;
        let j = *self.zv.get(&y)?;
        if y == v {
            return None;
        }
        let old = self.interval(y);
        let edge = |b: B| -> Option<i128> {
            if let B::Fin(x) = b {
                i128_of(x)?.checked_mul(k - 1)?.checked_add(c)
            } else {
                None
            }
        };
        Some((j, edge(old.lo), edge(old.hi)))
    }

    /// ADR-M8-03: vế phải là `v + r` (`v` hệ số đúng +1, `r` = hằng và `±x` khác `v`) thì trả cận của `r`: giao của khoảng và quan hệ zone
    /// (`i ← i + b - a` khi biết `a < b`). Phía không hữu hạn hoặc ngoài `i128` là `None` (bỏ cận phía đó). `None` ngoài cùng: không phải dạng này.
    fn self_step(&self, v: VarId, l: &Lin) -> Option<(Option<i128>, Option<i128>)> {
        if !l.vars.contains(&(1, v)) {
            return None;
        }
        let rest = Lin {
            vars: l.vars.iter().copied().filter(|(_, x)| *x != v).collect(),
            c: l.c,
        };
        let mut iv = Interval::point(l.c);
        for (s, x) in &rest.vars {
            let ix = self.interval(*x);
            iv = iv.add(if *s > 0 { ix } else { ix.neg() });
        }
        let fin = |b: B| if let B::Fin(x) = b { Some(x) } else { None };
        let (up, lo) = self.zone_diff(&rest);
        let hi = fin(iv.hi).into_iter().chain(up).min();
        let lo = fin(iv.lo).into_iter().chain(lo).max();
        Some((lo.and_then(i128_of), hi.and_then(i128_of)))
    }

    /// R9 §3: sau `v := c + Σ ±x` (zone của `v` đã quên), với mỗi `y` hệ số +1 thêm `v − y ∈ c + Σ_{x≠y} ±khoảng(x)`.
    /// Bỏ qua khi `v` có mặt ở vế phải (khoảng cũ của `v` không còn là giá trị của nó sau phép gán).
    fn sum_relations(&mut self, i: usize, v: VarId, l: &Lin) {
        if l.vars.len() < 2 || l.vars.iter().any(|(_, x)| *x == v) {
            return;
        }
        for (s, y) in &l.vars {
            if *s != 1 {
                continue;
            }
            let Some(j) = self.zv.get(y).copied() else {
                continue;
            };
            let mut rest = Interval::point(l.c);
            for (s2, x) in &l.vars {
                if x == y {
                    continue;
                }
                let ix = self.interval(*x);
                rest = rest.add(if *s2 > 0 { ix } else { ix.neg() });
            }
            if let B::Fin(h) = rest.hi
                && let Some(h) = i128_of(h)
            {
                self.zone.add_le(i, j, h);
            }
            if let B::Fin(lo) = rest.lo
                && let Some(nl) = i128_of(lo).and_then(i128::checked_neg)
            {
                self.zone.add_le(j, i, nl);
            }
        }
    }

    /// `v := khoảng` với thêm sự thật `v_mới ≤ v_cũ + c` (GÓI 12: `x ← x / k`, `x ← a % x`): giữ quan hệ cận trên của `v` dịch `c`.
    pub fn assign_interval_upper_shift(&mut self, v: VarId, iv: Interval, c: i128) {
        let Some(ty) = self.ty(v) else { return };
        if let Some(i) = self.zv.get(&v).copied() {
            self.zone.shift_upper(i, c);
        }
        match iv.meet(ty.range()) {
            Some(x) => self.iv.set(v, x),
            None => {
                self.dead = true;
                return;
            }
        }
        self.reduce();
    }

    /// `v := khoảng` (không quan hệ): kết quả của phép quấn/bão hoà/gọi hàm.
    pub fn assign_interval(&mut self, v: VarId, iv: Interval) {
        let Some(ty) = self.ty(v) else { return };
        if let Some(i) = self.zv.get(&v).copied() {
            self.zone.forget(i);
        }
        match iv.meet(ty.range()) {
            Some(x) => self.iv.set(v, x),
            None => self.dead = true,
        }
    }

    // ------------------------------------------------------------ dàn

    #[must_use]
    pub fn join(&self, o: &Env) -> Env {
        self.join_with(o, true)
    }

    /// Như `join`; `tighten = false` giữ nguyên zone của `self` nên kết quả luôn ⊒ `self` theo TỪNG ô (chuỗi trong điểm cố định đơn điệu).
    #[must_use]
    pub fn join_with(&self, o: &Env, tighten: bool) -> Env {
        if self.dead {
            return o.clone();
        }
        if o.dead {
            return self.clone();
        }
        let mut r = self.clone();
        // biến thiếu ở phía kia = KHÔNG BIẾT (như `leq` coi `None` là đỉnh): khoảng đủ của kiểu, không giữ khoảng hẹp của một phía
        r.iv = self
            .iv
            .merge(&o.iv, |ty, a, b| b.map_or(ty.range(), |b| a.join(b)));
        r.zone = if crate::analysis::join_iv_on() {
            // R9 §6b: hai biến cùng bằng 0 (khoảng) ở một phía và cùng bằng 1 ở phía kia KHÔNG có quan hệ zone nào, nên phép hợp mất `x = y`.
            // Đưa cận suy từ khoảng của MỖI phía vào zone của phía đó trước khi hợp: chỉ thêm sự thật đúng ⇒ hợp vẫn là xấp xỉ trên đúng.
            let own = if tighten {
                self.tightened_zone()
            } else {
                self.zone.clone()
            };
            own.join(&o.tightened_zone())
        } else {
            self.zone.join(&o.zone)
        };
        r.atoms = self
            .atoms
            .iter()
            .filter(|(k, v)| o.atoms.get(k) == Some(v))
            .map(|(k, v)| (*k, *v))
            .collect();
        r
    }

    fn tightened_zone(&self) -> Zone {
        let n = self.zone.len();
        let mut lo = vec![None; n];
        let mut hi = vec![None; n];
        for (v, i) in self.zv.iter() {
            let iv = self.interval(*v);
            if let B::Fin(x) = iv.lo {
                lo[*i] = i128_of(x);
            }
            if let B::Fin(x) = iv.hi {
                hi[*i] = i128_of(x);
            }
        }
        let mut z = self.zone.clone();
        z.tighten_unary(&lo, &hi);
        z
    }

    #[must_use]
    pub fn widen(&self, new: &Env, thresholds: &[I256]) -> Env {
        self.widen_with(new, thresholds, true)
    }

    /// Như `widen`; `tighten = false` là widening thuần: mỗi ràng buộc zone giữ nguyên hoặc rụng hẳn nên chuỗi chắc chắn dừng.
    #[must_use]
    pub fn widen_with(&self, new: &Env, thresholds: &[I256], tighten: bool) -> Env {
        if self.dead {
            return new.clone();
        }
        if new.dead {
            return self.clone();
        }
        let mut r = self.clone();
        r.iv = self.iv.merge(&new.iv, |ty, a, b| match b {
            // không vượt kiểu
            Some(b) => a.widen(b, thresholds).meet(ty.range()).unwrap_or(a),
            None => ty.range(), // thiếu ở phía mới = không biết
        });
        r.zone = if tighten && crate::analysis::join_iv_on() {
            // R9 §6b: trạng thái đầu vòng lần đầu (chưa qua phép hợp) chưa có cận suy từ khoảng; không làm chặt thì widening bỏ quan hệ mà
            // phép hợp vừa giữ. Làm chặt vế trái ở MỌI lượt thì chuỗi KHÔNG chắc dừng (FB-WIDEN-1), nên nơi gọi tắt `tighten` sau vài lượt.
            self.tightened_zone().widen(&new.zone)
        } else {
            self.zone.widen(&new.zone)
        };
        r.atoms = self
            .atoms
            .iter()
            .filter(|(k, v)| new.atoms.get(k) == Some(v))
            .map(|(k, v)| (*k, *v))
            .collect();
        r
    }

    /// `self ⊑ o` (self mạnh hơn hoặc bằng).
    #[must_use]
    pub fn leq(&self, o: &Env) -> bool {
        if self.dead {
            return true;
        }
        if o.dead {
            return false;
        }
        self.iv.subset_of(&o.iv)
            && (self.zone.leq(&o.zone)
                // R9 §6b: phép hợp đã đưa cận suy từ khoảng vào zone; so sánh với zone của `self` được làm chặt CÙNG CÁCH (cùng tập trạng thái cụ thể)
                || crate::analysis::join_iv_on() && self.tightened_zone().leq(&o.zone))
            && o.atoms.iter().all(|(k, v)| self.atoms.get(k) == Some(v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(bits: u32) -> Ty {
        Ty::new(bits, false)
    }

    /// Bộ nhớ của thân dài: mỗi khối giữ một `Env`. 300 trạng thái nối tiếp, mỗi cái gán MỘT trong 3200 biến ⇒ chỉ thêm một mảnh mỗi trạng thái,
    /// và hợp/mở rộng hai trạng thái kề nhau không chép mảnh không đổi.
    #[test]
    fn consecutive_states_share_unchanged_intervals() {
        let mut e = Env::new(&[]);
        for v in 0..3200 {
            e.declare(v, u(64));
        }
        let mut states = vec![e];
        for k in 0..300u32 {
            let last = states.last().unwrap();
            let mut e = last.clone();
            e.assign(k * 7, &Term::int(5));
            let (j, w) = (last.join(&e), last.widen(&e, &[]));
            states.extend([j, w, e]);
        }
        let distinct: std::collections::BTreeSet<_> = states
            .iter()
            .flat_map(|e| e.iv.0.values().map(Arc::as_ptr))
            .collect();
        assert!(distinct.len() <= 100 + 300, "{} mảnh", distinct.len());
        // ghi lại đúng giá trị cũ không tách mảnh
        let mut same = states[0].clone();
        same.forget(9);
        assert!(Arc::ptr_eq(&same.iv.0[&0], &states[0].iv.0[&0]));
        // ghi vào bản chép không lọt sang bản gốc
        assert_eq!(states[0].interval(0), u(64).range());
        assert_eq!(states[3].interval(0), Interval::point(I256::from_i128(5)));
    }

    /// `x ← x ± y ± z`: cận của `x − g` phải chứa mọi giá trị thật (vét cạn), kể cả khi bước là chính `g`, và chính xác khi các biến độc lập.
    #[test]
    fn variable_step_shifts_the_zone_soundly() {
        let s64 = Ty::new(64, true);
        let ranges = [(1i128, 4i128), (-3, 2), (0, 0), (-5, -2)];
        let add = |a: Term, b: Term| Term::Add(Box::new(a), Box::new(b));
        let sub = |a: Term, b: Term| Term::Sub(Box::new(a), Box::new(b));
        // (biểu thức gán cho x, giá trị theo (x, y, z))
        type Case = (Term, fn(i128, i128, i128) -> i128);
        let (x, y, z, g) = (Term::var(1), Term::var(3), Term::var(4), Term::var(2));
        let cases: Vec<Case> = vec![
            (add(x.clone(), y.clone()), |x, y, _| x + y),
            (sub(x.clone(), y.clone()), |x, y, _| x - y),
            (add(y.clone(), x.clone()), |x, y, _| y + x),
            (sub(add(x.clone(), y.clone()), z.clone()), |x, y, z| {
                x + y - z
            }),
            (sub(sub(x.clone(), y.clone()), z.clone()), |x, y, z| {
                x - y - z
            }),
            (sub(y.clone(), x.clone()), |x, y, _| y - x),
            (add(x.clone(), g.clone()), |x, _, _| x + x),
            (sub(x.clone(), g.clone()), |_, _, _| 0),
            (add(add(x.clone(), x.clone()), y.clone()), |x, y, _| {
                x + x + y
            }),
        ];
        for (lx, hx) in ranges {
            for (ly, hy) in ranges {
                for (lz, hz) in ranges {
                    for (i, (t, f)) in cases.iter().enumerate() {
                        let mut e = Env::new(&[1, 2, 3, 4]);
                        for v in 1..=4 {
                            e.declare(v, s64);
                        }
                        for (v, lo, hi) in [(1, lx, hx), (3, ly, hy), (4, lz, hz)] {
                            e.assume(&Prop::Le(Term::int(lo), Term::var(v)), true);
                            e.assume(&Prop::Le(Term::var(v), Term::int(hi)), true);
                        }
                        e.assign(2, &Term::var(1)); // g := x
                        e.assign(1, t);
                        let mut ds = vec![];
                        for x in lx..=hx {
                            for y in ly..=hy {
                                ds.extend((lz..=hz).map(|z| f(x, y, z) - x));
                            }
                        }
                        let (dmin, dmax) = (*ds.iter().min().unwrap(), *ds.iter().max().unwrap());
                        let (up, down) = (e.zone_bound(1, 2), e.zone_bound(2, 1));
                        let at = format!("ca {i}: x∈[{lx},{hx}] y∈[{ly},{hy}] z∈[{lz},{hz}]");
                        assert!(
                            up.is_none_or(|b| b >= dmax),
                            "{at}: x−g ≤ {up:?}, thật {dmax}"
                        );
                        assert!(
                            down.is_none_or(|b| b >= -dmin),
                            "{at}: g−x ≤ {down:?}, thật {dmin}"
                        );
                        if i < 5 {
                            assert_eq!((up, down), (Some(dmax), Some(-dmin)), "{at}");
                        }
                    }
                }
            }
        }
    }

    /// Kiểm kê GĐ1 (2026-11-30): `x := k·x + c` (k ≥ 2) dịch quan hệ zone của `x` so với bản chụp `g = x_cũ` ĐÚNG bằng
    /// `[(k−1)·L + c, (k−1)·H + c]` (khoảng cũ `[L, H]`) — so với vét cạn mọi `x_cũ` trong khoảng; cận vô hạn ⇒ không ràng buộc phía đó; k ≤ 1
    /// không tuyến tính đơn vị (k = 0, k < 0) ⇒ quên quan hệ; nhân hai biến ⇒ quên.
    #[test]
    fn scaled_self_assignment_shifts_the_zone_by_the_exact_range() {
        let s64 = Ty::new(64, true);
        for (lo, hi) in [(1i128, 1i128), (1, 9), (3, 40), (-5, 7), (-9, -2), (0, 0)] {
            for k in [2i128, 3, 7] {
                for c in [-3i128, 0, 1, 5] {
                    let mut e = Env::new(&[1, 2]);
                    e.declare(1, s64);
                    e.declare(2, s64);
                    e.assume(&Prop::Le(Term::int(lo), Term::var(1)), true);
                    e.assume(&Prop::Le(Term::var(1), Term::int(hi)), true);
                    e.assign(2, &Term::var(1)); // g := x
                    let t = Term::add(
                        Term::Mul(Box::new(Term::int(k)), Box::new(Term::var(1))),
                        Term::int(c),
                    );
                    e.assign(1, &t);
                    // vét cạn: δ = x_mới − x_cũ trên mọi x_cũ ∈ [lo, hi]
                    let ds: Vec<i128> = (lo..=hi).map(|x| (k - 1) * x + c).collect();
                    let (dmin, dmax) = (*ds.iter().min().unwrap(), *ds.iter().max().unwrap());
                    assert_eq!(
                        e.zone_bound(1, 2),
                        Some(dmax),
                        "x−g ≤ ? lo={lo} hi={hi} k={k} c={c}"
                    );
                    assert_eq!(
                        e.zone_bound(2, 1),
                        Some(-dmin),
                        "g−x ≤ ? lo={lo} hi={hi} k={k} c={c}"
                    );
                }
            }
        }
        // các DẠNG cây khác nhau của cùng `k·x + c` (hằng bên trái/phải, trừ, `x` lặp lại) phải cho cùng một dịch — đột biến tự động
        // (`tools/mut.py` 2026-11-30) cho thấy thiếu ca này: hằng ở vế phải của `+`/`−` và `−` giữa hai biểu thức chứa `x`
        let mul = |k: i128| Term::Mul(Box::new(Term::int(k)), Box::new(Term::var(1)));
        let forms: Vec<(Term, i128, i128)> = vec![
            (Term::Add(Box::new(mul(2)), Box::new(Term::int(3))), 2, 3),
            (Term::Add(Box::new(Term::int(3)), Box::new(mul(2))), 2, 3),
            (Term::Sub(Box::new(mul(3)), Box::new(Term::int(4))), 3, -4),
            (
                Term::Sub(
                    Box::new(Term::int(4)),
                    Box::new(Term::Neg(Box::new(mul(3)))),
                ),
                3,
                4,
            ),
            (Term::Sub(Box::new(mul(3)), Box::new(Term::var(1))), 2, 0),
            (
                Term::Sub(
                    Box::new(Term::Sub(Box::new(mul(4)), Box::new(Term::var(1)))),
                    Box::new(Term::int(2)),
                ),
                3,
                -2,
            ),
            (
                Term::Add(Box::new(Term::var(1)), Box::new(Term::var(1))),
                2,
                0,
            ),
        ];
        for (t, k, c) in forms {
            let mut e = Env::new(&[1, 2]);
            e.declare(1, s64);
            e.declare(2, s64);
            e.assume(&Prop::Le(Term::int(2), Term::var(1)), true);
            e.assume(&Prop::Le(Term::var(1), Term::int(6)), true);
            e.assign(2, &Term::var(1));
            e.assign(1, &t);
            assert_eq!(
                (e.zone_bound(1, 2), e.zone_bound(2, 1)),
                (Some((k - 1) * 6 + c), Some(-((k - 1) * 2 + c))),
                "{t:?}"
            );
        }
        // không giả thiết cận trên ⇒ cận trên của δ lấy từ MIỀN KIỂU (x ≤ i64::MAX ⇒ δ = x ≤ i64::MAX)
        let mut e = Env::new(&[1, 2]);
        e.declare(1, s64);
        e.declare(2, s64);
        e.assume(&Prop::Le(Term::int(1), Term::var(1)), true);
        e.assign(2, &Term::var(1));
        e.assign(
            1,
            &Term::Mul(Box::new(Term::var(1)), Box::new(Term::int(2))),
        );
        assert_eq!(e.zone_bound(1, 2), Some(i128::from(i64::MAX)));
        assert_eq!(e.zone_bound(2, 1), Some(-1));
        // k = 0, k = −1, x·x: quên mọi quan hệ của x
        for t in [
            Term::Mul(Box::new(Term::int(0)), Box::new(Term::var(1))),
            Term::Neg(Box::new(Term::var(1))),
            Term::Mul(Box::new(Term::var(1)), Box::new(Term::var(1))),
        ] {
            let mut e = Env::new(&[1, 2]);
            e.declare(1, s64);
            e.declare(2, s64);
            e.assume(&Prop::Le(Term::int(1), Term::var(1)), true);
            e.assume(&Prop::Le(Term::var(1), Term::int(5)), true);
            e.assign(2, &Term::var(1));
            e.assign(1, &t);
            assert_eq!(
                (e.zone_bound(1, 2), e.zone_bound(2, 1)),
                (None, None),
                "{t:?}"
            );
        }
    }

    /// ADR-M8-03: `x := x + y` dịch quan hệ zone của `x` trong khoảng của `y` (trước đây quên hết).
    #[test]
    fn self_step_assignment_shifts_the_zone_by_the_range_of_the_rest() {
        let s64 = Ty {
            signed: true,
            bits: 64,
        };
        let mut e = Env::new(&[1, 2]);
        e.declare(1, s64);
        e.declare(2, s64);
        e.assume(&Prop::Le(Term::int(1), Term::var(1)), true);
        e.assume(&Prop::Le(Term::var(1), Term::int(5)), true);
        e.assign(2, &Term::var(1));
        e.assign(1, &Term::add(Term::var(1), Term::var(2)));
        assert_eq!(
            (e.zone_bound(1, 2), e.zone_bound(2, 1)),
            (Some(5), Some(-1))
        );
    }

    #[test]
    fn index_proof_from_a_branch_condition_needs_the_zone() {
        // i < len ⇒ i ≤ MAX − 1 (khoảng) và i − len ≤ −1 (zone); mục tiêu `i < len` được chứng minh
        let mut e = Env::new(&[1, 2]);
        e.declare(1, u(64));
        e.declare(2, u(64));
        e.assume(&Prop::Lt(Term::var(1), Term::var(2)), true);
        assert!(!e.is_dead());
        assert_eq!(e.eval_prop(&Prop::Lt(Term::var(1), Term::var(2))), Tri::Yes);
        // i + 1 không tràn: i + 1 ≤ MAX
        assert_eq!(
            e.eval_prop(&Prop::Le(
                Term::add(Term::var(1), Term::int(1)),
                Term::Int(u(64).max())
            )),
            Tri::Yes
        );
        // chỉ khoảng thuần KHÔNG chứng minh được `i < len` (không có zone)
        let mut f = Env::new(&[]);
        f.declare(1, u(64));
        f.declare(2, u(64));
        f.assume(&Prop::Lt(Term::var(1), Term::var(2)), true);
        assert_eq!(
            f.eval_prop(&Prop::Lt(Term::var(1), Term::var(2))),
            Tri::Maybe
        );
    }

    /// R3 (FAIL_OPEN_AUDIT gt-oblig/env.rs `join`/`widen`): biến có ở MỘT phía mà không có ở phía kia ("thiếu" = không biết, như `leq` coi `None` là đỉnh) phải thành KHOẢNG ĐỦ
    /// của kiểu, không được giữ khoảng hẹp của một phía (quá chính xác ⇒ có thể chứng minh nhầm).
    #[test]
    fn join_and_widen_treat_a_variable_missing_on_one_side_as_unknown() {
        let mut a = Env::new(&[]);
        a.declare(1, u(8));
        a.assume(&Prop::Le(Term::var(1), Term::int(2)), true);
        assert_eq!(a.eval_prop(&Prop::Le(Term::var(1), Term::int(2))), Tri::Yes);
        let b = Env::new(&[]); // không khai báo biến 1
        let j = a.join(&b);
        assert_eq!(
            j.eval_prop(&Prop::Le(Term::var(1), Term::int(2))),
            Tri::Maybe,
            "join giữ khoảng hẹp của một phía"
        );
        let w = a.widen(&b, &[]);
        assert_eq!(
            w.eval_prop(&Prop::Le(Term::var(1), Term::int(2))),
            Tri::Maybe,
            "widen giữ khoảng hẹp của một phía"
        );
    }

    #[test]
    fn assignment_updates_relations_and_shift_preserves_them() {
        let mut e = Env::new(&[1, 2]);
        e.declare(1, u(64));
        e.declare(2, u(64));
        e.assume(&Prop::Lt(Term::var(1), Term::var(2)), true);
        e.assign(1, &Term::add(Term::var(1), Term::int(1))); // i := i + 1
        assert_eq!(e.eval_prop(&Prop::Le(Term::var(1), Term::var(2))), Tri::Yes);
        assert_eq!(
            e.eval_prop(&Prop::Lt(Term::var(1), Term::var(2))),
            Tri::Maybe
        );
        e.assign(1, &Term::int(0)); // i := 0 ⇒ quên quan hệ
        assert_eq!(e.zone_bound(1, 2), None);
    }

    #[test]
    fn contradictory_assumptions_make_the_state_unreachable() {
        let mut e = Env::new(&[1]);
        e.declare(1, u(8));
        e.assume(&Prop::Lt(Term::var(1), Term::int(5)), true);
        e.assume(&Prop::Le(Term::int(9), Term::var(1)), true);
        assert!(e.is_dead());
    }

    #[test]
    fn join_widen_leq_are_consistent() {
        let mut a = Env::new(&[1]);
        a.declare(1, u(8));
        a.assign(1, &Term::int(1));
        let mut b = a.clone();
        b.assign(1, &Term::int(5));
        let j = a.join(&b);
        assert!(a.leq(&j) && b.leq(&j));
        let w = a.widen(&b, &[I256::from_i128(10)]);
        assert_eq!(
            w.interval(1),
            Interval::new(B::from_i128(1), B::from_i128(10))
        );
        assert!(b.leq(&w));
    }
}
