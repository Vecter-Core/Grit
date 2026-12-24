//! `gt-layout` (ADR-P2-02 bước 1): cỡ/căn lề của kiểu Grit ĐÃ CỤ THỂ, tính bằng Rust thuần theo ĐÚNG quy tắc mà codegen LLVM hiện hạ:
//! struct/tuple không đóng gói (trường theo thứ tự khai báo, đệm theo căn lề), mảng liền kề, con trỏ thường 8/8, con trỏ béo `{ptr, i64}` 8/16,
//! `Mutex<T, L>` = `{T, i64}`, enum theo EnumPayload.
//! TRẠNG THÁI: chỉ để ĐỐI CHIẾU (codegen xác nhận cỡ/căn lề của MỌI kiểu nó hạ bằng `DataLayout` của LLVM; lệch ⇒ ICE) — chưa là nguồn sự thật của bố cục.
use gt_types::{AdtKind, FloatTy, Lang, Ty, TypeDb};
use std::collections::HashMap;

/// Giữ cực đại của cả cây vì mảng rỗng có thể che phần tử vượt trần.
#[derive(Clone, Copy, Debug)]
pub struct Measured<T> {
    value: T,
    peak: u64,
    // Số cạnh dài nhất xuống lá, độc lập với vị trí gặp kiểu lần đầu.
    height: u32,
}

/// Bộ nhớ đệm bố cục theo kiểu (V4-39): kiểu "cây" `L(n) = {a: L(n-1), b: L(n-1)}` có 2^n lá nhưng chỉ n kiểu phân biệt.
pub type LayoutMemo = HashMap<Ty, Measured<Layout>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub size: u64,
    pub align: u64,
}

/// Cỡ và căn lề cực đại có thể thuộc hai biến thể khác nhau.
#[derive(Default)]
pub struct EnumPayload {
    size: u64,
    align: u64,
}

impl EnumPayload {
    pub fn include(&mut self, variant: Layout) -> Result<(), String> {
        if variant.align > 16 {
            return Err("biến thể enum cần căn lề > 16".into());
        }
        self.align = self.align.max(variant.align);
        self.size = self.size.max(variant.size);
        Ok(())
    }

    pub fn wide(&self) -> bool {
        self.align > 8
    }

    fn stride(&self) -> u64 {
        if self.wide() { 16 } else { 8 }
    }

    pub fn count(&self) -> u64 {
        self.size.div_ceil(self.stride())
    }
}

/// Trần cỡ MỘT đối tượng kiểu cố định (V4-38, ADR §21–§22): cỡ byte VÀ số ô (`object_weight`) đều ≤ `2^31 − 1` (mô hình mã nhỏ ±2 GiB của x86-64).
/// Vượt ⇒ `unsupported` ("kiểu quá lớn", exit 3) ở MỌI hồ sơ; số học tràn cũng là vượt.
pub const MAX_OBJECT: u64 = (1 << 31) - 1;

/// Trần chuyển aggregate THEO GIÁ TRỊ (giá trị SSA của LLVM: load/store/ret/tham số/`phi`/…) tính bằng ô lá (V4-38, ADR §22): một số cho MỌI hồ sơ.
/// LLVM tách giá trị SSA aggregate thành từng ô ⇒ chi phí siêu tuyến tính (đo: 1 024 ô ≈ 1 s/hàm ở release, 2 048 ô ≈ 6 s/hàm, 4 096 ô ≈ 48 s).
/// `w > MAX_SSA_AGGREGATE_WEIGHT` ⇒ `unsupported` ("theo giá trị"); đối tượng TẠI CHỖ (`alloca`/global) không bị trần này.
pub const MAX_SSA_AGGREGATE_WEIGHT: u64 = 1024;

/// Tiền tố thông điệp của mọi lỗi vượt trần/tràn (người gọi dùng `is_too_large` để phân biệt với lỗi "chưa hỗ trợ").
pub const TOO_LARGE: &str = "kiểu quá lớn";

/// `true` nếu `err` (của `layout_of*`/`object_weight`/`check_object`) là lỗi vượt trần hoặc tràn số học hoặc lồng quá sâu.
#[must_use]
pub fn is_too_large(err: &str) -> bool {
    err.starts_with(TOO_LARGE) || err.starts_with("kiểu lồng quá sâu")
}

fn too_large() -> String {
    format!("{TOO_LARGE} (tràn số học khi tính bố cục)")
}

fn round_up(n: u64, a: u64) -> Result<u64, String> {
    n.div_ceil(a).checked_mul(a).ok_or_else(too_large)
}

/// Bố cục struct không đóng gói của các trường (thứ tự khai báo); số học `checked_*`, tràn ⇒ `Err("kiểu quá lớn …")`.
pub fn struct_layout(fields: &[Layout]) -> Result<Layout, String> {
    let mut off = 0u64;
    let mut align = 1u64;
    for f in fields {
        off = round_up(off, f.align)?
            .checked_add(f.size)
            .ok_or_else(too_large)?;
        align = align.max(f.align);
    }
    Ok(Layout {
        size: round_up(off, align)?,
        align,
    })
}

pub(crate) fn int_layout(bits: u32) -> Layout {
    let size = u64::from(bits.div_ceil(8));
    // x86-64: iN căn lề tự nhiên tới 64 bit; i128 căn lề 16 (LLVM ≥ 18)
    let align = if bits >= 128 {
        16
    } else {
        size.next_power_of_two().min(8)
    };
    Layout { size, align }
}

fn is_unsized(t: &Ty) -> bool {
    matches!(t, Ty::Str | Ty::Slice(_))
}

fn fields_of(
    db: &TypeDb,
    def: gt_resolve::DefId,
    args: &[Ty],
    v: usize,
) -> Result<Vec<Ty>, String> {
    let adt = db.adts.get(&def).ok_or("ADT không có trong db")?;
    if adt.generics.len() != args.len() {
        return Err("số đối số kiểu của ADT không khớp".to_string());
    }
    let raw: Vec<&Ty> = match &adt.kind {
        AdtKind::Struct(fs) => fs.iter().map(|f| &f.ty).collect(),
        AdtKind::Enum(vs) => vs
            .get(v)
            .ok_or("biến thể không tồn tại")?
            .fields
            .iter()
            .collect(),
    };
    Ok(raw
        .iter()
        .map(|t| {
            t.subst(&|p| {
                adt.generics
                    .iter()
                    .position(|g| g.id == p)
                    .and_then(|i| args.get(i).cloned())
            })
        })
        .collect())
}

/// Bố cục của một kiểu GLIR: dùng chung quy tắc với `gt_glir::layout` (nguồn duy nhất của offset/cỡ GLIR).
#[must_use]
pub fn glir_layout(t: &gt_glir::Ty) -> Layout {
    let l = gt_glir::layout::layout(t);
    Layout {
        size: l.size,
        align: l.align,
    }
}

/// Cỡ + căn lề của `ty` (đã cụ thể). `Err` khi kiểu chưa hỗ trợ (cùng tập mà codegen từ chối).
pub fn layout_of(db: &TypeDb, ty: &Ty) -> Result<Layout, String> {
    layout_of_memo(db, ty, &mut LayoutMemo::new())
}

/// Như `layout_of` nhưng dùng (và bổ sung) `memo` do người gọi giữ: gọi liên tiếp trên nhiều kiểu chung nhau kiểu con không tính lại (V4-39).
pub fn layout_of_memo(db: &TypeDb, ty: &Ty, memo: &mut LayoutMemo) -> Result<Layout, String> {
    layout_inner(db, ty, 0, memo).map(|m| m.value)
}

fn cached<T: Copy>(
    memo: &HashMap<Ty, Measured<T>>,
    ty: &Ty,
    depth: u32,
) -> Result<Option<Measured<T>>, String> {
    let remaining = 256_u32.checked_sub(depth).ok_or("kiểu lồng quá sâu")?;
    let hit = memo.get(ty).copied();
    if hit.is_some_and(|m| m.height > remaining) {
        return Err("kiểu lồng quá sâu".to_string());
    }
    Ok(hit)
}

fn layout_inner(
    db: &TypeDb,
    ty: &Ty,
    depth: u32,
    memo: &mut LayoutMemo,
) -> Result<Measured<Layout>, String> {
    if let Some(m) = cached(memo, ty, depth)? {
        return Ok(m);
    }
    let mut height = 0;
    let mut peak = 0;
    let value = layout_compute(db, ty, |t| {
        let child = layout_inner(db, t, depth + 1, memo)?;
        height = height.max(child.height + 1);
        peak = peak.max(child.peak);
        Ok(child.value)
    })?;
    let measured = Measured {
        height,
        value,
        peak: peak.max(value.size),
    };
    memo.insert(ty.clone(), measured);
    Ok(measured)
}

fn layout_compute(
    db: &TypeDb,
    ty: &Ty,
    mut rec: impl FnMut(&Ty) -> Result<Layout, String>,
) -> Result<Layout, String> {
    Ok(match ty {
        Ty::Int(it) => int_layout(it.bits()),
        Ty::Bool => Layout { size: 1, align: 1 },
        Ty::Char => Layout { size: 4, align: 4 },
        Ty::Never => Layout { size: 0, align: 1 },
        Ty::Float(FloatTy::F64) => Layout { size: 8, align: 8 },
        Ty::Float(_) => return Err("f32".to_string()),
        Ty::Tuple(v) => struct_layout(&v.iter().map(&mut rec).collect::<Result<Vec<_>, _>>()?)?,
        Ty::Array(e, n) => {
            let el = rec(e)?;
            Layout {
                size: el.size.checked_mul(*n).ok_or_else(too_large)?,
                align: el.align,
            }
        }
        Ty::Ref(_, inner) | Ty::RawPtr(_, inner) => {
            if is_unsized(inner) {
                Layout { size: 16, align: 8 }
            } else {
                Layout { size: 8, align: 8 }
            }
        }
        Ty::Fn(..) => Layout { size: 8, align: 8 },
        Ty::Adt(def, args) => {
            let adt = db.adts.get(def).ok_or("ADT không có trong db")?;
            match (&adt.kind, adt.lang) {
                (AdtKind::Struct(_), Some(Lang::Mutex)) => {
                    let fs = fields_of(db, *def, args, 0)?;
                    let [t0] = fs.as_slice() else {
                        return Err("Mutex phải có đúng một trường".to_string());
                    };
                    struct_layout(&[rec(t0)?, Layout { size: 8, align: 8 }])?
                }
                (AdtKind::Struct(_), _) => {
                    let fs = fields_of(db, *def, args, 0)?;
                    struct_layout(&fs.iter().map(&mut rec).collect::<Result<Vec<_>, _>>()?)?
                }
                (AdtKind::Enum(vs), _) => {
                    let mut payload = EnumPayload::default();
                    for v in 0..vs.len() {
                        let fs = fields_of(db, *def, args, v)?;
                        let l = struct_layout(
                            &fs.iter().map(&mut rec).collect::<Result<Vec<_>, _>>()?,
                        )?;
                        payload.include(l)?;
                    }
                    let stride = payload.stride();
                    struct_layout(&[
                        Layout { size: 8, align: 8 },
                        Layout {
                            size: payload.count().checked_mul(stride).ok_or_else(too_large)?,
                            align: stride,
                        },
                    ])?
                }
            }
        }
        Ty::Str | Ty::Slice(_) => return Err("kiểu không kích thước đứng riêng".to_string()),
        Ty::Param(_) | Ty::Infer(_) => return Err("tham số kiểu chưa được thế".to_string()),
        Ty::Err => return Err("Ty::Err sau cổng".to_string()),
    })
}

/// Bộ nhớ đệm trọng số ô theo kiểu (V4-38; như `LayoutMemo`: kiểu "cây" 2^n lá chỉ có n kiểu phân biệt).
pub type WeightMemo = HashMap<Ty, Measured<u64>>;

/// Trọng số ô `weight(T)` của kiểu đã cụ thể (V4-38, ADR §20.1 bước 1): vô hướng/con trỏ/`Fn`/`!` = 1; tuple/struct = `max(1, Σ trường)`; `Mutex<T>` = `max(1, w(T) + 1)`;
/// mảng `[E; n]` = `n · max(1, w(E))` (`n = 0` ⇒ 1); enum = `1 + max_biến_thể`. Số học `checked_*`; tràn ⇒ `Err("kiểu quá lớn …")`. Đếm ô theo kiểu Grit cho trần đối tượng.
/// Ví dụ `&str` tính một ô dù LLVM dùng hai ô. Trần SSA dùng `ssa_agg::weight` riêng.
pub fn object_weight(db: &TypeDb, ty: &Ty, memo: &mut WeightMemo) -> Result<u64, String> {
    weight_inner(db, ty, 0, memo).map(|m| m.value)
}

fn weight_inner(
    db: &TypeDb,
    ty: &Ty,
    depth: u32,
    memo: &mut WeightMemo,
) -> Result<Measured<u64>, String> {
    if let Some(m) = cached(memo, ty, depth)? {
        return Ok(m);
    }
    let mut height = 0;
    let mut peak = 0;
    let value = weight_compute(db, ty, |t| {
        let child = weight_inner(db, t, depth + 1, memo)?;
        height = height.max(child.height + 1);
        peak = peak.max(child.peak);
        Ok(child.value)
    })?;
    let measured = Measured {
        height,
        value,
        peak: peak.max(value),
    };
    memo.insert(ty.clone(), measured);
    Ok(measured)
}

fn weight_compute(
    db: &TypeDb,
    ty: &Ty,
    mut rec: impl FnMut(&Ty) -> Result<u64, String>,
) -> Result<u64, String> {
    let mut sum = |ts: &[Ty]| -> Result<u64, String> {
        let mut s = 0u64;
        for t in ts {
            s = s.checked_add(rec(t)?).ok_or_else(too_large)?;
        }
        Ok(s.max(1))
    };
    Ok(match ty {
        Ty::Int(_) | Ty::Bool | Ty::Char | Ty::Never | Ty::Float(FloatTy::F64) | Ty::Fn(..) => 1,
        Ty::Ref(..) | Ty::RawPtr(..) => 1,
        Ty::Float(_) => return Err("f32".to_string()),
        Ty::Tuple(v) => sum(v)?,
        Ty::Array(e, n) => {
            let w = rec(e)?;
            n.checked_mul(w.max(1)).ok_or_else(too_large)?.max(1)
        }
        Ty::Adt(def, args) => {
            let adt = db.adts.get(def).ok_or("ADT không có trong db")?;
            match (&adt.kind, adt.lang) {
                (AdtKind::Struct(_), Some(Lang::Mutex)) => {
                    let fs = fields_of(db, *def, args, 0)?;
                    let [t0] = fs.as_slice() else {
                        return Err("Mutex phải có đúng một trường".to_string());
                    };
                    rec(t0)?.checked_add(1).ok_or_else(too_large)?
                }
                (AdtKind::Struct(_), _) => sum(&fields_of(db, *def, args, 0)?)?,
                (AdtKind::Enum(vs), _) => {
                    let mut max = 0u64;
                    for v in 0..vs.len() {
                        max = max.max(sum(&fields_of(db, *def, args, v)?)?);
                    }
                    max.checked_add(1).ok_or_else(too_large)?
                }
            }
        }
        Ty::Str | Ty::Slice(_) => return Err("kiểu không kích thước đứng riêng".to_string()),
        Ty::Param(_) | Ty::Infer(_) => return Err("tham số kiểu chưa được thế".to_string()),
        Ty::Err => return Err("Ty::Err sau cổng".to_string()),
    })
}

/// Kiểm trần đối tượng (V4-38, ADR §21.1(2)): cỡ byte VÀ `object_weight` của `ty` và các kiểu con theo giá trị phải ≤ `MAX_OBJECT`; tràn số học/lồng quá sâu cũng là vượt.
/// `Err` CHỈ cho vi phạm trần (thông điệp bắt đầu bằng `TOO_LARGE`) — lỗi "chưa hỗ trợ" (f32, kiểu không kích thước, …) là việc của người hạ kiểu, ở đây trả `Ok`.
pub fn check_object(
    db: &TypeDb,
    ty: &Ty,
    layouts: &mut LayoutMemo,
    weights: &mut WeightMemo,
) -> Result<(), String> {
    match layout_inner(db, ty, 0, layouts) {
        Ok(l) if l.peak > MAX_OBJECT => {
            return Err(format!(
                "{TOO_LARGE}: {} byte > {MAX_OBJECT} (giới hạn backend, V4-38)",
                l.peak
            ));
        }
        Err(e) if is_too_large(&e) => return Err(e),
        _ => {}
    }
    match weight_inner(db, ty, 0, weights).map(|m| m.peak) {
        Ok(w) if w > MAX_OBJECT => Err(format!(
            "{TOO_LARGE}: {w} ô > {MAX_OBJECT} (giới hạn backend, V4-38)"
        )),
        Err(e) if is_too_large(&e) => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn verx_6_memo_depth() {
        // Tách trần độ sâu của kiểu khỏi giới hạn stack của luồng test.
        std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn(|| {
                let db = TypeDb::default();
                let nested = |n| (0..n).fold(Ty::Bool, |t, _| Ty::Array(Box::new(t), 1));
                for depths in [[200, 400], [400, 200], [200, 256], [256, 200], [200, 255]] {
                    let ty = Ty::Tuple(depths.map(nested).into());
                    let valid = depths.into_iter().max().unwrap() < 256;
                    let l = layout_of(&db, &ty);
                    let w = object_weight(&db, &ty, &mut WeightMemo::new());
                    assert_eq!((l.is_ok(), w.is_ok()), (valid, valid), "{depths:?}");
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn verx_5_zero_array_element() {
        let db = TypeDb::default();
        let array = |t, n| Ty::Array(Box::new(t), n);
        for (elem, n) in [
            (Ty::Bool, 5_000_000_000),
            (Ty::Char, MAX_OBJECT / 4 + 1),
            (Ty::Never, MAX_OBJECT + 1),
        ] {
            let ty = Ty::Tuple(vec![array(array(elem, n), 0)]);
            let mut layouts = LayoutMemo::new();
            let mut weights = WeightMemo::new();
            assert_eq!(layout_of_memo(&db, &ty, &mut layouts).unwrap().size, 0);
            assert_eq!(object_weight(&db, &ty, &mut weights), Ok(1));
            assert!(
                check_object(&db, &ty, &mut layouts, &mut weights).is_err_and(|e| is_too_large(&e))
            );
        }
        let ok = array(array(Ty::Bool, MAX_OBJECT), 0);
        assert_eq!(
            check_object(&db, &ok, &mut LayoutMemo::new(), &mut WeightMemo::new()),
            Ok(())
        );
    }
    use super::*;

    #[test]
    fn struct_padding_follows_declaration_order() {
        let l = |s, a| Layout { size: s, align: a };
        // {u8, u32, u8}: 1 + 3 đệm + 4 + 1 + 3 đệm = 12
        assert_eq!(struct_layout(&[l(1, 1), l(4, 4), l(1, 1)]), Ok(l(12, 4)));
        assert_eq!(struct_layout(&[]), Ok(l(0, 1)));
    }
}
