//! V4-38 (ADR §21.1(1), §22): trần chuyển aggregate THEO GIÁ TRỊ. LLVM tách một giá trị SSA kiểu mảng/struct thành từng ô lá (SelectionDAG/FastISel, mọi mức tối ưu)
//! ⇒ chi phí siêu tuyến tính theo số ô MỖI lần chuyển (đo: 1 024 ô ≈ 1 s/hàm ở release, 2 048 ô ≈ 6 s/hàm, 4 096 ô ≈ 48 s; 16 384 ô OOM). Thay vì liệt kê từng chỗ
//! `lower.rs` tạo giá trị aggregate (dễ sót), quét IR: MỌI lệnh của MỌI hàm — kiểu kết quả và kiểu từng toán hạng — rồi cả chữ ký hàm. `alloca` chỉ có kiểu kết quả là
//! con trỏ (kiểu được cấp phát KHÔNG phải toán hạng ⇒ đối tượng tại chỗ không bị trần); global/hằng khởi tạo không được xét (không phải giá trị SSA của lệnh).
//! Quét CHỈ THÊM từ chối: không đổi IR của chương trình nào được nhận.
use crate::CodegenError;
use gt_layout::MAX_SSA_AGGREGATE_WEIGHT;
use gt_llvm::inkwell::module::Module;
use gt_llvm::inkwell::types::{AsTypeRef, BasicTypeEnum};
use gt_llvm::inkwell::values::Operand;
use std::collections::HashMap;

/// `w(T)` của kiểu LLVM: vô hướng/con trỏ = 1; struct = `max(1, Σ trường)`; mảng = `n · max(1, w(phần tử))` (`n = 0` ⇒ 1). `None` nếu tràn `u64`.
pub(crate) fn weight(t: BasicTypeEnum<'_>, memo: &mut HashMap<usize, Option<u64>>) -> Option<u64> {
    let key = t.as_type_ref() as usize;
    if let Some(w) = memo.get(&key) {
        return *w;
    }
    let w = match t {
        BasicTypeEnum::ArrayType(a) => weight(a.get_element_type(), memo)
            .and_then(|e| u64::from(a.len()).checked_mul(e.max(1)))
            .map(|x| x.max(1)),
        BasicTypeEnum::StructType(s) => {
            let mut sum = Some(0u64);
            for f in s.get_field_types() {
                sum = sum.and_then(|a| weight(f, memo).and_then(|b| a.checked_add(b)));
            }
            sum.map(|x| x.max(1))
        }
        // vectơ (Grit không sinh; một pass có thể tạo): mỗi làn một ô
        BasicTypeEnum::VectorType(v) => Some(u64::from(v.get_size()).max(1)),
        BasicTypeEnum::ScalableVectorType(v) => Some(u64::from(v.get_size()).max(1)),
        // số nguyên/thực/con trỏ: vô hướng = 1 ô
        _ => Some(1),
    };
    memo.insert(key, w);
    w
}

/// Quét `m`: `Ok(w lớn nhất của một giá trị SSA)` nếu mọi giá trị ≤ `MAX_SSA_AGGREGATE_WEIGHT`; ngược lại `Unsupported` ("theo giá trị").
/// Gọi SAU `guard` (trước tối ưu) VÀ sau `run_passes` (một pass có thể tạo aggregate mới) — kết quả độc lập hồ sơ.
pub(crate) fn ssa_aggregate_check(m: &Module<'_>) -> Result<u64, CodegenError> {
    let mut memo = HashMap::new();
    let mut best = 0u64;
    let mut check = |t: BasicTypeEnum<'_>, at: &dyn Fn() -> String| -> Result<(), CodegenError> {
        let w = weight(t, &mut memo).unwrap_or(u64::MAX);
        if w > MAX_SSA_AGGREGATE_WEIGHT {
            let shown = if w == u64::MAX {
                "quá nhiều".to_string()
            } else {
                w.to_string()
            };
            return Err(CodegenError::Unsupported(format!(
                "chuyển aggregate {shown} ô theo giá trị > {MAX_SSA_AGGREGATE_WEIGHT} (giới hạn backend, V4-38; tại {}); dùng tham chiếu `&` hoặc `Vec`",
                at()
            )));
        }
        best = best.max(w);
        Ok(())
    };
    for f in m.get_functions() {
        let fname = f.get_name().to_string_lossy().into_owned();
        // chữ ký: tham số và kiểu trả về (kể cả hàm chỉ khai báo)
        for p in f.get_param_iter() {
            check(p.get_type(), &|| format!("tham số của `{fname}`"))?;
        }
        if let Some(r) = f.get_type().get_return_type() {
            check(r, &|| format!("kiểu trả về của `{fname}`"))?;
        }
        for bb in f.get_basic_blocks() {
            let mut cur = bb.get_first_instruction();
            while let Some(i) = cur {
                let at = || format!("`{fname}`: {:?}", i.get_opcode());
                if let Ok(b) = BasicTypeEnum::try_from(i.get_type()) {
                    check(b, &at)?;
                }
                for k in 0..i.get_num_operands() {
                    if let Some(Operand::Value(v)) = i.get_operand(k) {
                        check(v.get_type(), &at)?;
                    }
                }
                cur = i.get_next_instruction();
            }
        }
    }
    Ok(best)
}
