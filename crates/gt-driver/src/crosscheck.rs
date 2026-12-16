//! R1: xác nhận chéo việc M7 xoá `Assert` bằng bộ kiểm độc lập `gt-invcheck` (SSA theo vùng + Houdini; mọi kéo theo do kernel quyết định).
//! `gt-invcheck` KHÔNG thuộc TCB: kernel (`gt-kernel`) là TCB duy nhất. Ở đây chỉ GIAO tập: kết quả là tập con của khối M7 muốn xoá, nên không thể xoá
//! thêm khối nào M7 giữ. Bỏ cuộc / vượt ngân sách / bị ngắt ⇒ tập rỗng ⇒ giữ mọi `Assert` (fail-closed).
use gt_mir::Body;
use gt_oblig::analysis::{DomainQuery, ProgInfo};
use std::collections::BTreeSet;

/// Khối trong `m7_removed` mà `gt_invcheck::check_body` báo `(bb, kind, true)`. `check_body` là tham số để test đột biến thay được.
pub fn confirm_with(
    b: &Body,
    info: &ProgInfo,
    m7_removed: &BTreeSet<u32>,
    check: impl Fn(&Body, &[Vec<gt_oblig::ir::Prop>], &gt_invcheck::Options) -> gt_invcheck::Outcome
    + Sync,
) -> BTreeSet<u32> {
    if m7_removed.is_empty() {
        return BTreeSet::new();
    }
    let run = || {
        let cv: Vec<Vec<gt_oblig::ir::Prop>> = match DomainQuery::new(b, info) {
            Some(q) => (0..b.blocks.len())
                .map(|bb| q.block_candidates(bb))
                .collect(),
            None => return BTreeSet::new(),
        };
        let opts = gt_invcheck::options_for(b, info);
        let out = check(b, &cv, &opts);
        if out.gave_up.is_some() {
            return BTreeSet::new();
        }
        out.asserts
            .iter()
            .filter(|(bb, _kind, ok)| *ok && m7_removed.contains(bb))
            .map(|(bb, _, _)| *bb)
            .collect()
    };
    gt_stack::run_with_big_stack(run).unwrap_or_default()
}

/// Bộ xác nhận dùng trong `gritc --checks=cross`.
#[must_use]
pub fn confirm(b: &Body, info: &ProgInfo, m7_removed: &BTreeSet<u32>) -> BTreeSet<u32> {
    confirm_with(b, info, m7_removed, gt_invcheck::check_body)
}
