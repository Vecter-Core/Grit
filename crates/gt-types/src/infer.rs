//! Bảng suy luận cục bộ: biến kiểu (chung / số nguyên / số thực), hợp nhất (unify), mặc định hoá literal.
use crate::ty::{FloatTy, IntTy, Ty};
use std::borrow::Cow;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VarKind {
    General,
    /// Biến của literal số nguyên chưa có hậu tố: chỉ hợp nhất với kiểu nguyên (hoặc biến nguyên khác).
    Int,
    /// Biến của literal số thực chưa có hậu tố.
    Float,
}

#[derive(Clone, Debug)]
struct Slot {
    kind: VarKind,
    binding: Option<Ty>,
}

#[derive(Clone, Debug, Default)]
pub struct InferCtx {
    slots: Vec<Slot>,
    /// Ô đã bị ghi khi đang trong `probe`, kèm giá trị cũ. Chép cả `slots` mỗi lần dò làm hàm dài chậm theo bậc hai (105 s cho 57 KB).
    undo: Vec<(usize, Slot)>,
    probing: u32,
}

impl InferCtx {
    #[must_use]
    pub fn new() -> InferCtx {
        InferCtx::default()
    }

    pub fn fresh(&mut self, kind: VarKind) -> Ty {
        let id = u32::try_from(self.slots.len()).unwrap_or(u32::MAX);
        self.slots.push(Slot {
            kind,
            binding: None,
        });
        Ty::Infer(id)
    }

    pub fn fresh_var(&mut self) -> Ty {
        self.fresh(VarKind::General)
    }

    #[must_use]
    pub fn kind_of(&self, id: u32) -> VarKind {
        self.slots
            .get(id as usize)
            .map_or(VarKind::General, |s| s.kind)
    }

    /// Theo chuỗi liên kết tới gốc (không đệ quy vào cấu trúc).
    #[must_use]
    pub fn shallow(&self, ty: &Ty) -> Ty {
        self.shallow_ref(ty).clone()
    }

    /// Như [`Self::shallow`] nhưng không sao chép. Nơi đệ quy theo kiểu PHẢI dùng bản này: sao cả cây con ở mỗi tầng tốn cỡ × độ sâu
    /// (FB-CHECKSLOW-1).
    fn shallow_ref<'a>(&'a self, ty: &'a Ty) -> &'a Ty {
        let mut cur = ty;
        while let Ty::Infer(i) = cur {
            match self.slots.get(*i as usize).and_then(|s| s.binding.as_ref()) {
                Some(next) => cur = next,
                None => break,
            }
        }
        cur
    }

    /// Thay mọi biến đã giải bằng giá trị của nó (đệ quy).
    #[must_use]
    pub fn resolve(&self, ty: &Ty) -> Ty {
        match self.shallow_ref(ty) {
            Ty::Tuple(v) => Ty::Tuple(v.iter().map(|t| self.resolve(t)).collect()),
            Ty::Adt(d, v) => Ty::Adt(*d, v.iter().map(|t| self.resolve(t)).collect()),
            Ty::Array(t, n) => Ty::Array(Box::new(self.resolve(t)), *n),
            Ty::Slice(t) => Ty::Slice(Box::new(self.resolve(t))),
            Ty::Ref(m, t) => Ty::Ref(*m, Box::new(self.resolve(t))),
            Ty::RawPtr(m, t) => Ty::RawPtr(*m, Box::new(self.resolve(t))),
            Ty::Fn(p, r, e) => Ty::Fn(
                p.iter().map(|t| self.resolve(t)).collect(),
                Box::new(self.resolve(r)),
                e.clone(),
            ),
            other => other.clone(),
        }
    }

    /// Số nút của `ty` SAU khi giải biến, nếu không quá `limit` (không dựng kiểu). `memo` nhớ cỡ của biến đã giải HẾT (không còn biến trống
    /// bên trong) nên không bao giờ đổi; vì thế chỉ gọi ngoài `probe`.
    #[must_use]
    pub fn resolved_nodes_within(
        &self,
        ty: &Ty,
        limit: u32,
        memo: &mut HashMap<u32, u32>,
    ) -> Option<u32> {
        let mut open = false;
        self.walk_size(ty, limit, memo, &mut open)
    }

    fn walk_size(
        &self,
        ty: &Ty,
        limit: u32,
        memo: &mut HashMap<u32, u32>,
        open: &mut bool,
    ) -> Option<u32> {
        if let Ty::Infer(i) = ty {
            if let Some(n) = memo.get(i) {
                return (*n <= limit).then_some(*n);
            }
            let Some(bound) = self.slots.get(*i as usize).and_then(|s| s.binding.as_ref()) else {
                *open = true;
                return (limit >= 1).then_some(1);
            };
            let mut inner_open = false;
            let n = self.walk_size(bound, limit, memo, &mut inner_open)?;
            if inner_open {
                *open = true;
            } else {
                memo.insert(*i, n);
            }
            return Some(n);
        }
        let mut total = 1u32;
        let mut add = |t: &Ty| -> Option<()> {
            let n = self.walk_size(t, limit.checked_sub(total)?, memo, open)?;
            total = total.checked_add(n)?;
            Some(())
        };
        match ty {
            Ty::Tuple(v) | Ty::Adt(_, v) => v.iter().try_for_each(&mut add)?,
            Ty::Array(t, _) | Ty::Slice(t) | Ty::Ref(_, t) | Ty::RawPtr(_, t) => add(t)?,
            Ty::Fn(p, r, _) => {
                p.iter().try_for_each(&mut add)?;
                add(r)?;
            }
            Ty::Int(_)
            | Ty::Float(_)
            | Ty::Bool
            | Ty::Char
            | Ty::Str
            | Ty::Never
            | Ty::Param(_)
            | Ty::Infer(_)
            | Ty::Err => {}
        }
        (total <= limit).then_some(total)
    }

    fn occurs(&self, id: u32, ty: &Ty) -> bool {
        match self.shallow_ref(ty) {
            Ty::Infer(j) => *j == id,
            Ty::Tuple(v) | Ty::Adt(_, v) => v.iter().any(|t| self.occurs(id, t)),
            Ty::Array(t, _) | Ty::Slice(t) | Ty::Ref(_, t) | Ty::RawPtr(_, t) => self.occurs(id, t),
            Ty::Fn(p, r, _) => p.iter().any(|t| self.occurs(id, t)) || self.occurs(id, r),
            _ => false,
        }
    }

    fn bind(&mut self, id: u32, ty: Ty) -> bool {
        // kiểu của biến nguyên/thực phải tương thích
        if let Ty::Infer(j) = ty {
            let (ka, kb) = (self.kind_of(id), self.kind_of(j));
            let merged = match (ka, kb) {
                (VarKind::General, k) | (k, VarKind::General) => k,
                (a, b) if a == b => a,
                _ => return false,
            };
            self.set(j as usize, |s| s.kind = merged);
        } else {
            let ok = matches!(
                (self.kind_of(id), &ty),
                (VarKind::General, _) | (VarKind::Int, Ty::Int(_)) | (VarKind::Float, Ty::Float(_))
            );
            if !ok || self.occurs(id, &ty) {
                return false;
            }
        }
        self.set(id as usize, |s| s.binding = Some(ty));
        true
    }

    /// Mọi lần ghi vào ô có sẵn phải qua đây để `probe` hoàn tác được.
    fn set(&mut self, i: usize, f: impl FnOnce(&mut Slot)) {
        if let Some(s) = self.slots.get_mut(i) {
            if self.probing > 0 {
                self.undo.push((i, s.clone()));
            }
            f(s);
        }
    }

    /// Hợp nhất hai kiểu. `Never` chỉ hợp nhất với `Never` (ép kiểu `!` xử lý ở nơi gọi, ADR-018 §3).
    pub fn unify<'t>(&mut self, a: &'t Ty, b: &'t Ty) -> bool {
        // chỉ biến suy luận mới cần sao để thả mượn `self`; kiểu đã rõ đầu thì dùng tại chỗ (FB-CHECKSLOW-1)
        let head = |ctx: &Self, t: &'t Ty| match t {
            Ty::Infer(_) => Cow::Owned(ctx.shallow(t)),
            _ => Cow::Borrowed(t),
        };
        let (a, b) = (head(self, a), head(self, b));
        match (&*a, &*b) {
            (Ty::Err, _) | (_, Ty::Err) => true,
            (Ty::Infer(i), Ty::Infer(j)) if i == j => true,
            (Ty::Infer(i), _) => self.bind(*i, (*b).clone()),
            (_, Ty::Infer(j)) => self.bind(*j, (*a).clone()),
            (Ty::Int(x), Ty::Int(y)) => x == y,
            (Ty::Float(x), Ty::Float(y)) => x == y,
            (Ty::Bool, Ty::Bool)
            | (Ty::Char, Ty::Char)
            | (Ty::Str, Ty::Str)
            | (Ty::Never, Ty::Never) => true,
            (Ty::Tuple(x), Ty::Tuple(y)) => {
                x.len() == y.len() && x.iter().zip(y).all(|(p, q)| self.unify(p, q))
            }
            (Ty::Array(x, n), Ty::Array(y, m)) => n == m && self.unify(x, y),
            (Ty::Slice(x), Ty::Slice(y)) => self.unify(x, y),
            (Ty::Ref(m1, x), Ty::Ref(m2, y)) | (Ty::RawPtr(m1, x), Ty::RawPtr(m2, y)) => {
                m1 == m2 && self.unify(x, y)
            }
            (Ty::Adt(d1, x), Ty::Adt(d2, y)) => {
                d1 == d2 && x.len() == y.len() && x.iter().zip(y).all(|(p, q)| self.unify(p, q))
            }
            (Ty::Fn(p1, r1, e1), Ty::Fn(p2, r2, e2)) => {
                e1 == e2
                    && p1.len() == p2.len()
                    && p1.iter().zip(p2).all(|(p, q)| self.unify(p, q))
                    && self.unify(r1, r2)
            }
            (Ty::Param(x), Ty::Param(y)) => x == y,
            _ => false,
        }
    }

    /// Thử `f` rồi hoàn tác mọi ràng buộc đã thêm (dò ứng viên phương thức/impl).
    pub fn probe<R>(&mut self, f: impl FnOnce(&mut InferCtx) -> R) -> R {
        let (len, mark) = (self.slots.len(), self.undo.len());
        self.probing += 1;
        let r = f(self);
        self.probing -= 1;
        for (i, old) in self.undo.drain(mark..).rev() {
            self.slots[i] = old;
        }
        self.slots.truncate(len);
        r
    }

    /// Mặc định hoá: biến nguyên chưa giải → `i32`, biến thực → `f64` (ADR-018; `semantics.md` §2).
    pub fn default_literals(&mut self) {
        for i in 0..self.slots.len() {
            if self.slots[i].binding.is_none() {
                match self.slots[i].kind {
                    VarKind::Int => self.set(i, |s| s.binding = Some(Ty::Int(IntTy::I32))),
                    VarKind::Float => self.set(i, |s| s.binding = Some(Ty::Float(FloatTy::F64))),
                    VarKind::General => {}
                }
            }
        }
    }
}
