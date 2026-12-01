//! Kiểm kê GĐ1 (NEXT_PRODUCT_BATCH #6/#9, `docs/MUT_GT_TERM_GOI10.md`): giết các đột biến gt-term theo hướng CHẤP-NHẬN-THÊM ở nhánh
//! phòng thủ mà chương trình hợp lệ không chạm tới (đo GÓI 11: 0 lần trên 974 đầu vào). Cách: CHÈN LỖI vào MIR hợp lệ (bỏ terminator,
//! đối số trỏ local ngoài bảng, callee không có chữ ký) rồi gọi `check_termination` — hợp đồng D12: thiếu thông tin ⇒ KHÔNG được chấp
//! nhận dừng (đỏ E0701/E0702/E0703 hoặc ICE E9901), không bao giờ "sạch". Mỗi ca có đối chứng: MIR gốc cho đúng phán quyết thường.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_mir::{Callee, Local, MirOutput, Operand, Place, TerminatorKind};
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

fn lower(src: &str) -> (gt_types::TypesOutput, MirOutput) {
    let (t, m) = common::mir(src);
    assert!(
        m.report.diagnostics.is_empty(),
        "{:?}\n{src}",
        common::mir_codes(&m)
    );
    (t, m)
}

fn codes_of(t: &gt_types::TypesOutput, info_from: &MirOutput, m: &MirOutput) -> Vec<String> {
    let info = build_prog_info(t, info_from);
    let o = check_termination(t, m, &info, &mut ZoneProver::new(24));
    let mut v: Vec<String> = o
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect();
    v.sort();
    v
}

fn dup(m: &MirOutput) -> MirOutput {
    MirOutput {
        report: gt_diag::Diagnostics::new(1).finish(),
        bodies: m.bodies.clone(),
        keys: m.keys.clone(),
    }
}

fn body_mut<'m>(m: &'m mut MirOutput, key: &str) -> &'m mut gt_mir::Body {
    m.bodies
        .iter_mut()
        .find(|b| b.key == key)
        .unwrap_or_else(|| panic!("không có thân {key}"))
}

// `has_back_edge` (khối thiếu terminator ⇒ `true`): KHÔNG có test giết riêng. Chèn lỗi thử (bỏ terminator của đầu vòng hoặc khối kế) cho thấy
// lớp M7 phía sau (`no_back_edge_heads`) vẫn chấp nhận MIR cụt, nên đột biến `None => true → false` tương đương quan sát được; MIR thiếu
// terminator không sinh ra từ trình dựng M5. Ghi nhận ở `docs/MUT_GT_TERM_GOI10.md` (phân loại: tương đương/không tới được).

/// Tìm lời gọi `spawn` trong thân `key`: (khối, chỉ số đối số là local).
fn spawn_call(m: &MirOutput, t: &gt_types::TypesOutput, key: &str) -> usize {
    let b = m.bodies.iter().find(|b| b.key == key).expect("thân");
    b.blocks
        .iter()
        .position(|bb| {
            matches!(&bb.terminator, Some(term) if matches!(&term.kind,
                TerminatorKind::Call { callee: Callee::Fn { node, .. }, .. }
                    if t.fn_keys.get(node).is_none_or(|k| k.ends_with("spawn"))
                        && !m.bodies.iter().any(|x| x.node == *node)))
        })
        .expect("lời gọi spawn")
}

/// `dyn_fn_arg`: đối số trỏ local NGOÀI bảng local ⇒ coi là "có thể là giá trị hàm" ⇒ lùi về đồ thị bảo thủ ⇒ đệ quy qua `spawn` bị ĐỎ.
/// `takes_fn_param`: callee không thân KHÔNG tìm được chữ ký ⇒ coi là "nhận hàm" ⇒ như trên. Đột biến `None => true` → `false` ở hai chỗ
/// làm mất cạnh ⇒ `f` (đệ quy qua worker là chính nó, lấy qua biến) được chấp nhận.
#[test]
fn unknown_argument_or_callee_signature_falls_back_to_the_conservative_graph() {
    let src = "ƒ f(n: u64) → () ! ∅ { g ≔ f; spawn(g, n); }\nƒ main() → i32 ! ∅ { f(1u64); 0 }\n";
    let (t, m) = lower(src);
    assert!(
        codes_of(&t, &m, &m).iter().any(|c| c == "E0703"),
        "đối chứng: đệ quy qua spawn(g) phải ĐỎ"
    );
    let bi = spawn_call(&m, &t, "main::f");
    // (a) đối số local ngoài bảng
    let mut m1 = dup(&m);
    {
        let b = body_mut(&mut m1, "main::f");
        let far = Local(u32::try_from(b.locals.len() + 1000).expect("u32"));
        if let Some(term) = &mut b.blocks[bi].terminator
            && let TerminatorKind::Call { args, .. } = &mut term.kind
        {
            for a in args.iter_mut() {
                if let Operand::Copy(p) | Operand::Move(p) = a
                    && matches!(b.locals[p.local.index()].ty, gt_types::Ty::Fn(..))
                {
                    *a = Operand::Copy(Place::local(far));
                }
            }
        }
    }
    let c = codes_of(&t, &m, &m1);
    assert!(
        c.iter().any(|x| x == "E0703" || x == "E9901"),
        "đối số local ngoài bảng làm mất cạnh gián tiếp: {c:?}"
    );
    // (b) callee không thân, không tìm được chữ ký (NodeId lạ)
    let mut m2 = dup(&m);
    {
        let b = body_mut(&mut m2, "main::f");
        if let Some(term) = &mut b.blocks[bi].terminator
            && let TerminatorKind::Call {
                callee: Callee::Fn { node, .. },
                ..
            } = &mut term.kind
        {
            *node = gt_ast::NodeId::new(node.file(), u32::MAX - 7);
        }
    }
    let c = codes_of(&t, &m, &m2);
    assert!(
        c.iter().any(|x| x == "E0703" || x == "E9901"),
        "callee không chữ ký làm mất cạnh gián tiếp: {c:?}"
    );
}
