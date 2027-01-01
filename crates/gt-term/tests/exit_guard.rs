//! ADR-M8-40: điều kiện vòng không cho ứng viên nào thì lấy ứng viên từ rẽ nhánh THOÁT trong thân (`⎇ tries >= n { ⊠; }`).
//! Ứng viên chỉ là đoán: đúng đắn nằm ở nghĩa vụ giảm và không âm.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_kernel::CertifiedProver;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

fn accepted(f: &str) -> bool {
    let src = format!("{f}\nƒ main() ! ∅ {{ }}\n");
    let (t, m) = common::mir(&src);
    assert!(
        m.report.diagnostics.is_empty(),
        "{:?}\n{src}",
        common::mir_codes(&m)
    );
    let info = build_prog_info(&t, &m);
    let mut prover = CertifiedProver::new(ZoneProver::new(24));
    prover.require_kernel = true;
    check_termination(&t, &m, &info, &mut prover)
        .report
        .diagnostics
        .is_empty()
}

#[test]
fn a_try_counter_that_leaves_the_loop_is_a_variant_adr_m8_40() {
    for f in [
        "ƒ f(keys: &[u64], k: u64) → usize ! ∅ { n ≔ keys.len(); ⎇ n == 0usize { ⏎ 0usize; } μi ≔ 0usize; μtries ≔ 0usize; ⟳ keys[i] ≠ 0u64 ∧ keys[i] ≠ k { i ← (i + 1usize) % n; tries ← tries + 1usize; ⎇ tries >= n { ⊠; } } i }",
        "ƒ f(n: usize, x: &[u8]) ! ∅ { μt ≔ 0usize; μgo ≔ true; ⟳ go { t ← t + 1usize; ⎇ t > n { ⊠; } go ← x.len() > t; } }",
        "ƒ f(a: &[u8], limit: u32) ! ∅ { μleft ≔ limit; μj ≔ 0usize; ⟳ j ≠ a.len() { ⎇ left <= 0u32 { ⊠; } left ← left - 1u32; j ← j +% 7usize; } }",
    ] {
        assert!(accepted(f), "{f}");
    }
}

#[test]
fn an_exit_that_does_not_bound_the_loop_stays_rejected_adr_m8_40() {
    for f in [
        // một đường quay lại không đếm
        "ƒ f(n: usize, c: bool) ! ∅ { μt ≔ 0usize; μx ≔ true; ⟳ x { ⎇ c { t ← t + 1usize; } ⎇ t >= n { ⊠; } } }",
        // bộ đếm bị đặt lại
        "ƒ f(n: usize, c: bool) ! ∅ { μt ≔ 0usize; μx ≔ true; ⟳ x { t ← t + 1usize; ⎇ t >= n { ⊠; } ⎇ c { t ← 0usize; } } }",
        // cận chạy theo
        "ƒ f(m: usize) ! ∅ { μn ≔ m; μt ≔ 0usize; μx ≔ true; ⟳ x { t ← t + 1usize; ⎇ t >= n { ⊠; } n ← n +^ 1usize; } }",
        // lối thoát chỉ đi khi cờ: không phải đường nào cũng gặp so sánh
        "ƒ f(n: usize, c: bool) ! ∅ { μt ≔ 0usize; μx ≔ true; ⟳ x { ⎇ c { t ← t + 1usize; ⎇ t >= n { ⊠; } } } }",
        // so sánh chiều ngược: thoát khi còn NHỎ
        "ƒ f(n: usize) ! ∅ { μt ≔ 0usize; μx ≔ true; ⟳ x { t ← t +% 1usize; ⎇ t <= n { ⊠; } } }",
        // không có lối thoát nào: rẽ nhánh đặt lại bộ đếm
        "ƒ f(n: usize) ! ∅ { μt ≔ 0usize; μx ≔ true; ⟳ x { ⎇ t >= n { t ← 0usize; } t ← t + 1usize; } }",
    ] {
        assert!(!accepted(f), "{f}");
    }
}

/// ADR-M8-44: điều kiện có cho ứng viên (`n - at`) nhưng ứng viên đó trượt; lối thoát trong thân mới là cái dừng được vòng.
#[test]
fn a_depth_guard_saves_a_loop_whose_condition_candidate_fails_adr_m8_44() {
    assert!(accepted(
        "ƒ f(t: &[usize]) ! ∅ { μat ≔ 0usize; μdepth ≔ 0u32; ⟳ at < t.len() { ⎇ depth >= 32u32 { ⊠; } at ← t[at]; depth ← depth + 1u32; } }"
    ));
    assert!(!accepted(
        "ƒ f(t: &[usize]) ! ∅ { μat ≔ 0usize; μdepth ≔ 0u32; ⟳ at < t.len() { ⎇ depth >= 32u32 { ⊠; } at ← t[at]; ⎇ at > 0usize { depth ← depth + 1u32; } } }"
    ));
}
