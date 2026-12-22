//! R8: đường NHẬN THÊM cho M8 (`gritc --term=ranking`, mặc định TẮT). Với mỗi thân hàm còn E0701 của vòng `⟳ cond { … }` không có `↓`,
//! `gt-rank` ĐOÁN ứng viên bất biến + hàm xếp hạng, `gt_invcheck::check_body_term` (Houdini + kernel Farkas) quyết định. E0701 của vòng có đầu `h` chỉ được gỡ
//! khi `HeadResult { head == h, rank: Some(_) }` (ánh xạ theo KHỐI MIR do `gt_term::E0701Site`, không theo span). Bỏ cuộc / ICE / không ánh xạ chắc chắn ⇒ GIỮ lỗi.
//! Không bao giờ gỡ E0702, E0703, E0701 của vòng vô hạn thiếu `div`, hay của thân không phải hàm; không bao giờ THÊM lỗi.
//! `gt-rank` và `gt-invcheck` NGOÀI TCB nhưng phép dịch MIR→ràng buộc tuyến tính của chúng quyết định việc nhận thêm ⇒ ghi ở `docs/TCB_INTRINSICS.md` (CHỜ DUYỆT).
use gt_diag::Report;
use gt_mir::{Body, BodyKind, MirOutput};
use gt_oblig::analysis::{DomainQuery, ProgInfo};
use gt_oblig::ir::{Prop, Term};
use gt_term::{E0701Site, TermOutput};
use std::collections::{BTreeMap, BTreeSet};

/// Bộ kiểm hàm xếp hạng (tham số để test đột biến thay được).
pub type TermCheck = dyn Fn(
        &Body,
        &[Vec<Prop>],
        &BTreeMap<usize, Vec<Term>>,
        &gt_invcheck::Options,
    ) -> (gt_invcheck::Outcome, gt_invcheck::TermOutcome)
    + Sync;

/// Các đầu vòng của `b` có hàm xếp hạng được kernel chứng nhận (đầu → rank). Bỏ cuộc / không dựng được ứng viên ⇒ rỗng.
pub fn proven_heads_with(b: &Body, info: &ProgInfo, check: &TermCheck) -> BTreeMap<u32, Term> {
    let run = || {
        let gs = gt_rank::guess(b);
        let mut cv: Vec<Vec<Prop>> = match DomainQuery::new(b, info) {
            Some(q) => (0..b.blocks.len())
                .map(|bb| q.block_candidates(bb))
                .collect(),
            None => return BTreeMap::new(),
        };
        for (bb, extra) in gs.cands.into_iter().enumerate() {
            if let Some(slot) = cv.get_mut(bb) {
                slot.extend(extra);
            }
        }
        // GIỮ `entry_assumptions` như M7 (`⊳` được kiểm ở mọi nơi gọi); chỉ rankbench (oracle chạy đầu vào tuỳ ý) mới xoá chúng
        let opts = gt_invcheck::options_for(b, info);
        let (out, t) = check(b, &cv, &gs.rf, &opts);
        if out.gave_up.is_some() {
            return BTreeMap::new();
        }
        t.heads
            .into_iter()
            .filter_map(|h| h.rank.map(|r| (h.head, r)))
            .collect()
    };
    gt_stack::run_with_big_stack(run).unwrap_or_default()
}

/// Lọc E0701 khỏi `o.report`: trả (báo cáo mới, ghi chú verbose cho từng vòng được gỡ). Chỉ BỚT chẩn đoán E0701.
#[must_use]
pub fn apply_with(
    m: &MirOutput,
    info: &ProgInfo,
    o: &TermOutput,
    check: &TermCheck,
) -> (Report, Vec<String>) {
    // Phần bị cắt có thể chứa lỗi không gỡ được, kể cả khi mọi vòng còn lại có hạng.
    if o.report.truncated > 0 {
        return (
            o.report.clone(),
            vec!["R8: báo cáo M8 bị cắt, giữ nguyên mọi E0701".into()],
        );
    }
    let mut proven: BTreeMap<(gt_ast::NodeId, u32), Term> = BTreeMap::new();
    let bodies: BTreeSet<gt_ast::NodeId> = o
        .e0701_sites
        .iter()
        .filter(|s| s.rankable)
        .map(|s| s.body)
        .collect();
    for b in m.bodies.iter().filter(|b| b.kind == BodyKind::Fn) {
        if !bodies.contains(&b.node) {
            continue;
        }
        for (h, r) in proven_heads_with(b, info, check) {
            proven.insert((b.node, h), r);
        }
    }
    let mut by_pos: BTreeMap<(&str, (u32, u32)), Vec<&E0701Site>> = BTreeMap::new();
    for s in &o.e0701_sites {
        by_pos
            .entry((s.file.as_str(), (s.span.start, s.span.end)))
            .or_default()
            .push(s);
    }
    let mut notes = Vec::new();
    let mut report = o.report.clone();
    report.diagnostics.retain(|d| {
        if d.code.as_str() != "E0701" {
            return true;
        }
        let Some(sites) = by_pos.get(&(d.file.as_str(), (d.span.start, d.span.end))) else {
            return true; // không ánh xạ được tới khối MIR ⇒ giữ
        };
        let all = sites
            .iter()
            .all(|s| s.rankable && proven.contains_key(&(s.body, s.head)));
        if all {
            for s in sites {
                if let Some(r) = proven.get(&(s.body, s.head)) {
                    notes.push(format!(
                        "R8: {}:{}..{}: vòng (khối bb{}) được nhận nhờ hàm xếp hạng đã chứng nhận (kernel Farkas): {}",
                        s.file,
                        s.span.start,
                        s.span.end,
                        s.head,
                        show(r)
                    ));
                }
            }
        }
        !all
    });
    (report, notes)
}

/// Bộ lọc dùng trong `gritc --term=ranking`.
#[must_use]
pub fn apply(m: &MirOutput, info: &ProgInfo, o: &TermOutput) -> (Report, Vec<String>) {
    apply_with(m, info, o, &gt_invcheck::check_body_term)
}

/// In hàm xếp hạng gọn (`_N` = local N của MIR); chỉ để báo cáo `--verbose`.
fn show(t: &Term) -> String {
    match t {
        Term::Int(v) => v
            .to_i128()
            .map_or_else(|| "<số lớn>".to_string(), |x| x.to_string()),
        Term::Var(v) => format!("_{v}"),
        Term::Add(a, b) => format!("({} + {})", show(a), show(b)),
        Term::Sub(a, b) => format!("({} - {})", show(a), show(b)),
        Term::Mul(a, b) => format!("({} * {})", show(a), show(b)),
        Term::Neg(a) => format!("-{}", show(a)),
        Term::Uf(n, xs) => format!(
            "{n}({})",
            xs.iter().map(show).collect::<Vec<_>>().join(", ")
        ),
        other => format!("{other:?}"),
    }
}
