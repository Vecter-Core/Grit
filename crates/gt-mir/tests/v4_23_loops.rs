//! V4-23 (FB-V4-23): vòng lặp lồng trong `⋈` của `a..=b` (được hạ ở khối `empty` TRƯỚC `register_head`) ghi đè `pending_loop` ⇒ vòng NGOÀI
//! mất khỏi `Body.loops` (cùng họ với V3-34b ở `iter`). Vòng NGOÀI phải được ghi đúng một lần.
mod common;
use common::*;
use gt_mir::LoopShape;

#[test]
fn loop_inside_the_invariant_of_an_inclusive_range_keeps_the_outer_loop_recorded_v4_23() {
    let src = "ƒ f() → u32 ! ∅ { μn ≔ 0u32; ⟳ i in 0u32..=2u32 ⋈ { μk ≔ 0u32; ⟳ k < 3u32 ↓ 3u32 - k { k ← k +% 1u32; } true } { n ← n + i; } n }";
    let (_t, m) = mir(src);
    assert!(m.report.diagnostics.is_empty(), "{:?}", mir_codes(&m));
    let shapes: Vec<LoopShape> = m
        .body("main::f")
        .expect("thân")
        .loops
        .iter()
        .map(|l| l.shape)
        .collect();
    assert_eq!(
        shapes.iter().filter(|s| **s == LoopShape::ForRange).count(),
        1,
        "vòng for-range NGOÀI phải được ghi đúng một lần: {shapes:?}"
    );
}
