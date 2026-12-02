//! Đợt V3 (Gemini, `docs/TCB_CODE_AUDIT_GEMINI_V3.md`): FB-V3-02, V3-31, V3-33, V3-34b — kết quả CHẠY của MIR (thông dịch) và `Body.loops`.
mod common;
use common::*;
use gt_mir::interp::{Interp, Outcome, V};
use gt_types::IntTy;

fn run(src: &str) -> Outcome {
    let (_t, m) = mir(src);
    assert!(m.report.diagnostics.is_empty(), "{:?}", mir_codes(&m));
    Interp::new(&m, 1_000_000).call_key("main::f", Vec::new())
}

/// V3-02: `⟳ x in s` lặp trên BẢN CHỤP của `s`; gán lại `s` trong thân không đổi lát đang duyệt (trước sửa: ICE/OOB).
#[test]
fn for_slice_iterates_a_snapshot_of_the_slice_ref_v3_02() {
    let src = "ƒ f() → u64 ! ∅ { big ≔ [1u64, 2u64, 3u64, 4u64]; empty: [u64; 0] ≔ []; μs: &[u64] ≔ &big; μacc ≔ 0u64; ⟳ x in s { acc ← acc +% *x; s ← &empty; } acc }";
    assert_eq!(run(src), Outcome::Value(V::Int(10, IntTy::U64)));
}

/// V3-31: cận đầu `x` của `x..(…)` được đọc TRƯỚC khối ghi `x` ở cận cuối (§3a): 0..5 ⇒ 5 vòng (trước sửa: 10..5 ⇒ 0 vòng).
#[test]
fn for_range_start_is_evaluated_before_the_end_expression_v3_31() {
    let src = "ƒ f() → u32 ! ∅ { μx ≔ 0u32; μn ≔ 0u32; ⟳ i in x..({ x ← 10u32; 5u32 }) { n ← n + 1u32; } n }";
    assert_eq!(run(src), Outcome::Value(V::Int(5, IntTy::U32)));
}

/// V3-33: vòng `a..=b` RỖNG cũng kiểm bất biến `⋈` lúc vào (như `a..b` rỗng): `⋈ false` ⇒ abort.
#[test]
fn empty_inclusive_range_still_checks_the_invariant_v3_33() {
    let src = "ƒ f() → u32 ! ∅ { ⟳ i in 1u32..=0u32 ⋈ false { } 0u32 }";
    assert!(matches!(run(src), Outcome::Abort(_)), "{:?}", run(src));
    let src = "ƒ f() → u32 ! ∅ { ⟳ i in 1u32..0u32 ⋈ false { } 0u32 }";
    assert!(matches!(run(src), Outcome::Abort(_)));
}

/// V3-33 (lúc THOÁT, quyết định Opus 2026-12-01): `⋈` được kiểm mỗi khi điều khiển tới đầu vòng, KỂ CẢ lần thoát — `a..=b` thoát từ bước
/// tăng khi `i == hi` nên phải kiểm `⋈` thêm một lần ở đó (như `a..b` kiểm ở đầu vòng khi `i < hi` sai). Số lần kiểm = số vòng + 1 ở cả hai dạng.
#[test]
fn inclusive_range_checks_the_invariant_on_exit_like_exclusive_range_v3_33() {
    // sau vòng cuối s == 3 ⇒ `s < 3` sai đúng tại điểm thoát
    let src = "ƒ f() → u32 ! ∅ { μs ≔ 0u32; ⟳ i in 0u32..=2u32 ⋈ s < 3u32 { s ← s + 1u32; } s }";
    assert!(matches!(run(src), Outcome::Abort(_)), "{:?}", run(src));
    let src = "ƒ f() → u32 ! ∅ { μs ≔ 0u32; ⟳ i in 0u32..3u32 ⋈ s < 3u32 { s ← s + 1u32; } s }";
    assert!(matches!(run(src), Outcome::Abort(_)), "{:?}", run(src));
    // bất biến đúng cả lúc thoát: không abort; cận trên là MAX vẫn không tràn
    let src = "ƒ f() → u32 ! ∅ { μs ≔ 0u32; ⟳ i in 0u32..=2u32 ⋈ s ≤ 3u32 { s ← s + 1u32; } s }";
    assert!(!matches!(run(src), Outcome::Abort(_)), "{:?}", run(src));
    let src = "ƒ f() → u32 ! ∅ { μs ≔ 0u32; ⟳ i in 254u8..=255u8 ⋈ s ≤ 2u32 { s ← s + 1u32; } s }";
    assert!(!matches!(run(src), Outcome::Abort(_)), "{:?}", run(src));
}

/// V3-34b: vòng lặp lồng trong `iter` của `for` không làm vòng NGOÀI biến mất khỏi `Body.loops`.
#[test]
fn loop_inside_for_iter_keeps_the_outer_loop_recorded_v3_34b() {
    let src = "ƒ f() → u32 ! ∅ { μn ≔ 0u32; ⟳ i in 0u32..({ μk ≔ 0u32; ⟳ k < 2u32 ↓ 2u32 - k { k ← k + 1u32; } k + 1u32 }) { n ← n + i; } n }";
    let (_t, m) = mir(src);
    assert!(m.report.diagnostics.is_empty(), "{:?}", mir_codes(&m));
    assert_eq!(m.body("main::f").expect("thân").loops.len(), 2);
}
