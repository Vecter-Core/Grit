//! Luật MỘT CHỖ cho xoá `Secret` sau move vào đối số lời gọi (ADR-P2-03; hợp đồng TCB B6 "xoá tại MỌI điểm giá trị Secret hết sống"; QĐ-1 2026-12-02).
//! Nằm ở `gt-mir` (không phải `gt-dataflow`) vì thông dịch MIR cũng là nơi tiêu thụ và `gt-dataflow` phụ thuộc `gt-mir`; `gt-dataflow` tái xuất.
//! - lời gọi CÓ đích (`target: Some`): `insert_secret_wipes` (gt-dataflow) chèn `Wipe` trên cạnh TRỞ VỀ — dùng [`moved_secret_args`];
//! - lời gọi PHÂN KỲ (`target: None`): không có cạnh trở về ⇒ chỗ nguồn phải bị xoá NGAY SAU KHI đọc đối số, TRƯỚC khi chuyển điều khiển —
//!   [`divergent_call_wipes`] trả danh sách; codegen LLVM và thông dịch MIR cùng tiêu thụ ⇒ số lần xoá hai đường bằng nhau
//!   (`gt-glirgen` chưa hạ lời gọi phân kỳ: `Unsupported`, có đếm; khi hạ phải dùng đúng hàm này).
use crate::types::place_ty;
use crate::{BasicBlock, Body, Operand, Place, TerminatorKind};
use gt_types::TypeDb;

/// Các đối số `Move(chỗ)` (không qua `*`) có kiểu CÓ THỂ chứa `Secret` — chỗ nguồn còn bản sao bit sau move. Backend lọc lại theo kiểu đã thế.
///
/// # Errors
/// Kiểu của chỗ bị move không xác định (MIR hỏng) — người gọi phải coi là ICE.
pub fn moved_secret_args(body: &Body, db: &TypeDb, args: &[Operand]) -> Result<Vec<Place>, String> {
    let mut ps = Vec::new();
    if !db.secret_used {
        return Ok(ps);
    }
    for a in args {
        if let Operand::Move(p) = a
            && !p.has_deref()
        {
            let t = place_ty(body, p)
                .ok_or_else(|| format!("kiểu của chỗ bị move {p:?} không xác định"))?;
            if db.may_contain_secret(&t) {
                ps.push(p.clone());
            }
        }
    }
    Ok(ps)
}

/// Chỗ phải xoá ngay sau khi đọc đối số của lời gọi PHÂN KỲ (`Call { target: None }`) kết thúc khối `bb`; rỗng nếu khối không kết thúc bằng
/// lời gọi như vậy. Thứ tự = thứ tự đối số.
///
/// # Errors
/// Như [`moved_secret_args`].
pub fn divergent_call_wipes(
    body: &Body,
    db: &TypeDb,
    bb: BasicBlock,
) -> Result<Vec<Place>, String> {
    match body
        .blocks
        .get(bb.index())
        .and_then(|b| b.terminator.as_ref())
        .map(|t| &t.kind)
    {
        Some(TerminatorKind::Call {
            args, target: None, ..
        }) => moved_secret_args(body, db, args),
        _ => Ok(Vec::new()),
    }
}
