//! ADR-M8-08: cận vòng lặp là một thương (`i < n / 2`). Thương không lớn hơn số bị chia, nên `n - i` là biến thể.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_kernel::CertifiedProver;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

fn codes(src: &str) -> Vec<String> {
    let (t, m) = common::mir(src);
    assert!(
        m.report.diagnostics.is_empty(),
        "{:?}\n{src}",
        common::mir_codes(&m)
    );
    let info = build_prog_info(&t, &m);
    // cùng bộ chứng minh với gritc: zone tìm, kernel quyết định
    let mut prover = CertifiedProver::new(ZoneProver::new(24));
    prover.require_kernel = true;
    let o = check_termination(&t, &m, &info, &mut prover);
    let mut v: Vec<String> = o
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect();
    v.sort();
    v.dedup();
    v
}

fn program(f: &str) -> String {
    format!("{f}\nƒ main() ! ∅ {{ }}\n")
}

#[test]
fn a_quotient_in_the_condition_bounds_the_counter() {
    for f in [
        "ƒ f(n: u64) → u64 ! ∅ { μi ≔ 0u64; ⟳ i < n / 2u64 ↓ n - i { i ← i + 1u64; } i }",
        "ƒ f(n: u64) → u64 ! ∅ { μi ≔ 0u64; ⟳ i < n / 2u64 { i ← i + 1u64; } i }",
        "ƒ f(n: u64) → u64 ! ∅ ⊳ n < 100u64 { μi ≔ 0u64; ⟳ i <= n / 3u64 ↓ n + 1u64 - i { i ← i + 1u64; } i }",
        "ƒ f(xs: &![u32]) ! ∅ { n ≔ xs.len(); μi ≔ 0usize; ⟳ i < n / 2usize { t ≔ xs[i]; xs[i] ← xs[n - 1usize - i]; xs[n - 1usize - i] ← t; i ← i + 1usize; } }",
        // có định nghĩa khác (phép so không nhắc thương) cùng sống lúc tạm chết
        "ƒ f(n: u64, k: u64) → u64 ! ∅ { μi ≔ 0u64; ⟳ i < k ∧ i < n / 2u64 ↓ n - i { i ← i + 1u64; } i }",
    ] {
        assert_eq!(codes(&program(f)), Vec::<String>::new(), "{f}");
    }
}

#[test]
fn a_quotient_bound_does_not_accept_loops_that_may_not_stop() {
    for f in [
        // không tiến
        "ƒ f(n: u64) → u64 ! ∅ { μi ≔ 0u64; ⟳ i < n / 2u64 { } i }",
        // lùi
        "ƒ f(n: u64) → u64 ! ∅ ⊳ n > 4u64 { μi ≔ 1u64; ⟳ i < n / 2u64 { i ← i - 1u64; } i }",
        // cận đuổi theo bộ đếm
        "ƒ f(a: u64) → u64 ! ∅ { μn ≔ a; μi ≔ 0u64; ⟳ i < n / 2u64 { i ← i + 1u64; n ← n +% 2u64; } i }",
        // chia cho 1 rồi tăng cận
        "ƒ f(a: u64) → u64 ! ∅ { μn ≔ a; μi ≔ 0u64; ⟳ i < n / 1u64 { i ← i +% 1u64; n ← n +% 1u64; } i }",
    ] {
        assert!(!codes(&program(f)).is_empty(), "nhận nhầm: {f}");
    }
}
