//! ADR-M8-41: cho nghĩa vụ dừng, `shr(x, n)` với hằng `n` là `x / 2^n`, và `band(a, b)` không lớn hơn `a` lẫn `b`.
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
fn a_loop_that_clears_or_shifts_out_bits_terminates_adr_m8_41() {
    for f in [
        "ƒ f(x: u32) → u32 ! ∅ { μv ≔ x; μn ≔ 0u32; ⟳ v ≠ 0u32 { v ← band(v, v - 1u32); n ← n +% 1u32; } n }",
        "ƒ f(x: u32) → u32 ! ∅ { μv ≔ x; μr ≔ 0u32; ⟳ v > 1u32 { v ← shr(v, 1u32); r ← r + 1u32; } r }",
        "ƒ f(x: u32) ! ∅ { μv ≔ x; ⟳ v > 0u32 { v ← shr(v, 7u32); } }",
        "ƒ f(t: &[u64], at: u32) → u64 ! ∅ { μs ≔ 0u64; μi ≔ at; ⟳ i > 0u32 { s ← s +% t[(i - 1u32) as usize]; i ← band(i, i - 1u32); } s }",
    ] {
        assert!(accepted(f), "{f}");
    }
}

#[test]
fn bit_steps_that_may_not_shrink_stay_rejected_adr_m8_41() {
    for f in [
        "ƒ f(x: u32) ! ∅ { μv ≔ x; ⟳ v > 0u32 { v ← shr(v, 0u32); } }",
        "ƒ f(x: u32, k: u32) ! ∅ ⊳ k < 32u32 { μv ≔ x; ⟳ v > 0u32 { v ← shr(v, k); } }",
        "ƒ f(x: u32, m: u32) ! ∅ { μv ≔ x; ⟳ v ≠ 0u32 { v ← band(v, m); } }",
        "ƒ f(x: u32) ! ∅ { μv ≔ x; ⟳ v ≠ 0u32 { v ← band(v, v); } }",
        "ƒ f(x: u32) ! ∅ { μv ≔ x; ⟳ v ≠ 0u32 { v ← bor(v, v - 1u32); } }",
        "ƒ f(x: u32) ! ∅ { μv ≔ x; μi ≔ 0u32; ⟳ i < v { v ← v +^ 1u32; i ← band(i +^ 1u32, v); } }",
        // hàm người dùng trùng tên không được coi là của prelude
        "ƒ g(a: u32, b: u32) → u32 ! ∅ { a }\nƒ f(x: u32) ! ∅ { μv ≔ x; ⟳ v ≠ 0u32 { v ← g(v, v - 1u32); } }",
    ] {
        assert!(!accepted(f), "{f}");
    }
}

#[test]
fn the_lowest_set_bit_is_at_least_one_adr_m8_43() {
    for f in [
        "ƒ f(t: &![u64], at: u32) ! ∅ ⊳ at < 100u32 { μi ≔ at + 1u32; ⟳ (i as usize) <= t.len() { i ← i + band(i, bnot(i) +% 1u32); } }",
        "ƒ f(at: u32) ! ∅ ⊳ at < 100u32 { μi ≔ at + 1u32; ⟳ i <= 1000u32 { i ← i + band(0u32 -% i, i); } }",
    ] {
        assert!(accepted(f), "{f}");
    }
    for f in [
        // i có thể là 0: bit thấp nhất bằng 0
        "ƒ f(at: u32) ! ∅ { μi ≔ at; ⟳ i <= 1000u32 { i ← i +^ band(i, bnot(i) +% 1u32); } }",
        // không phải -i
        "ƒ f(at: u32) ! ∅ ⊳ at < 100u32 { μi ≔ at + 1u32; ⟳ i <= 1000u32 { i ← i +^ band(i, bnot(i)); } }",
        "ƒ f(at: u32) ! ∅ ⊳ at < 100u32 { μi ≔ at + 1u32; ⟳ i <= 1000u32 { i ← i +^ band(i, bnot(i) +% 2u32); } }",
        // -j chứ không phải -i
        "ƒ f(at: u32, j: u32) ! ∅ ⊳ at < 100u32 { μi ≔ at + 1u32; ⟳ i <= 1000u32 { i ← i +^ band(i, bnot(j) +% 1u32); } }",
        "ƒ f(at: u32, j: u32) ! ∅ ⊳ at < 100u32 { μi ≔ at + 1u32; ⟳ i <= 1000u32 { i ← i +^ band(i, 0u32 -% j); } }",
    ] {
        assert!(!accepted(f), "{f}");
    }
}

#[test]
fn a_negation_changed_through_a_reference_gives_no_lower_bound_fb_lowbit_1() {
    for f in [
        "ƒ f(n: u32, x: u32) ! ∅ { μi ≔ 0u32; ⟳ i < n { a ≔ x; ⎇ a == 0u32 { ⊠; } μm ≔ 0u32 -% a; p ≔ &!m; *p ← 0u32; step ≔ band(a, m); i ← i + step; } }",
        "ƒ f(n: u32, x: u32) ! ∅ { μi ≔ 0u32; ⟳ i < n { a ≔ x; ⎇ a == 0u32 { ⊠; } μm ≔ 0u32 -% a; p ≔ &!m; *p ← 0u32; step ≔ band(m, a); i ← i + step; } }",
        "ƒ z(p: &!u32) ! ∅ { *p ← 0u32; }\nƒ f(n: u32, x: u32) ! ∅ { μi ≔ 0u32; ⟳ i < n { a ≔ x; ⎇ a == 0u32 { ⊠; } μm ≔ 0u32; p ≔ &!m; ⎇ n > 0u32 { } m ← 0u32 -% a; *p ← 0u32; step ≔ band(a, m); i ← i + step; } }",
    ] {
        assert!(!accepted(f), "{f}");
    }
}

#[test]
fn a_rewritten_complement_gives_no_lower_bound_fb_lowbit_2() {
    for f in [
        // `c` bị gán lại giữa `bnot` và `c +% 1`: `m` là 1, không phải `−i`
        "ƒ f(at: u32) ! ∅ ⊳ at < 100u32 { μi ≔ at + 1u32; ⟳ i <= 1000u32 { μc ≔ bnot(i); c ← 0u32; μm ≔ c +% 1u32; i ← i + band(i, m); } }",
        // như trên, ghi qua tham chiếu
        "ƒ f(at: u32) ! ∅ ⊳ at < 100u32 { μi ≔ at + 1u32; ⟳ i <= 1000u32 { μc ≔ bnot(i); p ≔ &!c; *p ← 0u32; μm ≔ c +% 1u32; i ← i + band(i, m); } }",
    ] {
        assert!(!accepted(f), "{f}");
    }
    // `c` không đổi: vẫn nhận
    let f = "ƒ f(at: u32) ! ∅ ⊳ at < 100u32 { μi ≔ at + 1u32; ⟳ i <= 1000u32 { μc ≔ bnot(i); μm ≔ c +% 1u32; i ← i + band(i, m); } }";
    assert!(accepted(f), "{f}");
}

#[test]
fn a_negation_made_after_the_argument_was_read_gives_no_lower_bound_fb_lowbit_3() {
    // đối số đầu là giá trị CŨ của `m` (bằng `z`), không phải `−i` gán sau đó trong đối số thứ hai
    let f = "ƒ f(at: u32, z: u32) ! ∅ ⊳ at < 100u32 { μi ≔ at + 1u32; μm ≔ z; ⟳ i <= 1000u32 { m ← z; i ← i + band(m, { m ← bnot(i) +% 1u32; i }); } }";
    assert!(!accepted(f), "{f}");
    // phủ định gán trước khi đọc: vẫn nhận
    let f = "ƒ f(at: u32) ! ∅ ⊳ at < 100u32 { μi ≔ at + 1u32; ⟳ i <= 1000u32 { m ≔ bnot(i) +% 1u32; i ← i + band(m, { i }); } }";
    assert!(accepted(f), "{f}");
}
