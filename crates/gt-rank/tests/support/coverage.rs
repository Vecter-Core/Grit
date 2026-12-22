//! Kiểm từng thân, kể cả hợp đồng prelude không có vòng. Toàn chương trình
//! phải có ít nhất một chứng nhận, không suy ra bằng chứng từ danh sách rỗng.
use gt_invcheck::{Outcome, TermOutcome, retreating_edges};
use std::collections::BTreeSet;

#[derive(Default)]
pub struct Coverage {
    pub ranked: bool,
}

impl Coverage {
    pub fn check(&mut self, b: &gt_mir::Body, out: &Outcome, term: &TermOutcome) -> bool {
        if out.gave_up.is_some() || b.blocks.is_empty() {
            return false;
        }
        let expected: BTreeSet<_> = retreating_edges(b).into_iter().map(|(_, h)| h).collect();
        if expected.is_empty() {
            return term.heads.is_empty();
        }
        if !term.all_proven()
            || term.heads.len() != expected.len()
            || term
                .heads
                .iter()
                .map(|h| h.head as usize)
                .collect::<BTreeSet<_>>()
                != expected
        {
            return false;
        }
        self.ranked = true;
        true
    }
}
