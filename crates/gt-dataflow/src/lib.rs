#![forbid(unsafe_code)]
//! gt-dataflow (M5, ADR-020 §3): khung dataflow tổng quát + phân tích cài sẵn (khởi tạo chắc chắn, liveness) và kiểm
//! bất biến khởi tạo của MIR (vi phạm = ICE; E0306 đã nghỉ — ADR-020 §9).
pub mod analyses;
pub mod elaborate;
pub mod framework;

pub use analyses::{
    DefinitelyAssigned, Liveness, MaybeInit, MaybeUninit, MovePaths, check_definitely_assigned,
};
pub use elaborate::{DropDiag, GlueMemo, elaborate_drops};
pub use framework::{
    Analysis, BitSet, Direction, Dual, JoinSemiLattice, Results, predecessors, reverse_postorder,
    solve, state_at,
};
/// Luật xoá Secret cho lời gọi phân kỳ (QĐ-1): cài ở `gt-mir::secret` (thông dịch MIR cũng tiêu thụ), tái xuất ở đây.
pub use gt_mir::secret::{divergent_call_wipes, moved_secret_args};

use gt_diag::{Code, Diagnostic, Diagnostics, Report};
use gt_mir::types::place_ty;
use gt_mir::{MirOutput, TerminatorKind};
use gt_types::Ty;
use gt_types::TypesOutput;
use std::collections::HashMap;

/// Kiểm bất biến dataflow của mọi thân MIR; vi phạm là ICE (E9901).
#[must_use]
pub fn check_invariants(t: &TypesOutput, m: &MirOutput) -> Report {
    let mut bag = Diagnostics::new(100);
    for b in &m.bodies {
        if let Err(errs) = check_definitely_assigned(b)
            && let Ok(c) = Code::parse("E9901")
        {
            bag.push(Diagnostic::new(
                c,
                &t.file_name(b.node),
                b.span,
                format!(
                    "lỗi nội bộ của compiler (ICE): MIR của `{}` đọc biến chưa được gán: {}",
                    b.key,
                    errs.join("; ")
                ),
            ));
        }
    }
    bag.finish()
}

/// Elaboration drop cho mọi thân (ADR-C18; chạy ngay sau bước hạ MIR, TRƯỚC M6). Chẩn đoán người dùng (E0407, E0318) và lỗi nội bộ (E9901).
#[must_use]
pub fn elaborate_program(t: &TypesOutput, m: &mut MirOutput) -> Report {
    let mut bag = Diagnostics::new(200);
    let memo = GlueMemo::default();
    for b in &mut m.bodies {
        match elaborate_drops(b, &t.db, &memo)
            .and_then(|ds| elaborate::insert_secret_wipes(b, &t.db).map(|()| ds))
        {
            Ok(ds) => {
                for d in ds {
                    if let Ok(c) = Code::parse(d.code) {
                        bag.push(Diagnostic::new(c, &t.file_name(b.node), d.span, d.msg));
                    }
                }
            }
            Err(e) => {
                if let Ok(c) = Code::parse("E9901") {
                    bag.push(Diagnostic::new(
                        c,
                        &t.file_name(b.node),
                        b.span,
                        format!(
                            "lỗi nội bộ của compiler (ICE): elaboration drop của `{}`: {e}",
                            b.key
                        ),
                    ));
                }
            }
        }
    }
    check_instance_glue(t, m, &mut bag);
    bag.finish()
}

/// Trần nút của drop glue tính trên kiểu CỤ THỂ, mà thân generic chỉ cụ thể ở từng instance: `elaborate_drops` không thấy được. Kiểm ở đây
/// để `check` báo ĐỎ, thay vì `check` xanh rồi `run`/`build` chết lỗi nội bộ khi dựng glue.
fn check_instance_glue(t: &TypesOutput, m: &MirOutput, bag: &mut Diagnostics) {
    let Ok(code) = Code::parse("E0318") else {
        return;
    };
    if !t.db.glue_possible() {
        return;
    }
    // kết quả theo kiểu, nhớ CẢ lỗi: nhiều thân cùng drop một kiểu quá trần không dựng lại glue
    let mut checked: HashMap<Ty, Option<String>> = HashMap::new();
    // gom instance theo hàm một lần: lọc cả danh sách cho mỗi thân generic là bậc hai theo số hàm
    let mut by_node = std::collections::BTreeMap::new();
    for inst in &t.instances {
        by_node.entry(inst.node).or_insert_with(Vec::new).push(inst);
    }
    for b in &m.bodies {
        let params = t.db.fn_params(b.sig_node);
        if params.is_empty() {
            continue;
        }
        'body: for inst in by_node.get(&b.sig_node).into_iter().flatten() {
            for bd in &b.blocks {
                let Some(term) = &bd.terminator else {
                    continue;
                };
                let TerminatorKind::Drop { place, .. } = &term.kind else {
                    continue;
                };
                let Some(ty) = place_ty(b, place) else {
                    continue;
                };
                // kiểu đã cụ thể ở thân đa hình: `elaborate_drops` đã kiểm
                if !ty.has_param() {
                    continue;
                }
                let ty = ty.subst(&|p| {
                    params
                        .iter()
                        .position(|q| *q == p)
                        .and_then(|i| inst.args.get(i).cloned())
                });
                if ty.has_param() || ty.has_infer() {
                    continue;
                }
                let failed = checked
                    .entry(ty)
                    .or_insert_with_key(|ty| t.db.drop_glue(ty).err());
                if let Some(why) = failed {
                    // chỉ khuyên thu nhỏ kiểu khi lỗi là do kích thước
                    let hint = if why.contains("quá nhiều chỗ") || why.contains("quá sâu") {
                        "; dùng kiểu nhỏ hơn làm đối số kiểu"
                    } else {
                        ""
                    };
                    bag.push(Diagnostic::new(
                        code.clone(),
                        &t.file_name(b.node),
                        term.source.span,
                        format!(
                            "giá trị này không drop được ở một instance của `{}`: {why}{hint}",
                            b.key
                        ),
                    ));
                    break 'body;
                }
            }
        }
    }
}
