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
        // cận đuổi theo bộ đếm: `n - i` không đổi, `n / 2 - i` cũng không giảm hẳn
        "ƒ f(a: u64) → u64 ! ∅ { μn ≔ a; μi ≔ 0u64; ⟳ i < n / 1u64 { i ← i + 1u64; n ← n + 1u64; } i }",
        "ƒ f(a: u64) → u64 ! ∅ { μn ≔ a; μi ≔ 0u64; ⟳ i < n / 2u64 { i ← i + 1u64; n ← n + 2u64; } i }",
        // số bị chia được đặt lại theo bộ đếm
        "ƒ f(a: u64) → u64 ! ∅ ⊳ a < 100u64 { μn ≔ a; μi ≔ 0u64; ⟳ i < n / 2u64 { i ← i + 1u64; n ← 4u64 * i + 4u64; } i }",
        // đi xa khỏi cận
        "ƒ f(n: u64) → u64 ! ∅ { μi ≔ n; ⟳ i > n / 2u64 { i ← i + 1u64; } i }",
    ] {
        assert!(!codes(&program(f)).is_empty(), "nhận nhầm: {f}");
    }
}

/// `loops` vòng nối tiếp, mỗi vòng có một điều kiện đọc được từ trước (`i < k`) và một điều kiện `extra` (cast/thương) mà bản trước bỏ qua.
fn many_loops(loops: usize, extra: &str) -> String {
    let mut f = String::from("ƒ f(k: u64, n: u64, m: u32) → u64 ! ∅ { μs ≔ 0u64; ");
    for j in 0..loops {
        let extra = extra.replace('#', &j.to_string());
        f += &format!(
            "μi{j} ≔ 0u64; k{j} ≔ k; n{j} ≔ n; m{j} ≔ m; ⟳ i{j} < k{j} ∧ {extra} {{ i{j} ← i{j} + 1u64; }} "
        );
    }
    f + "s }"
}

/// Ứng viên mới không được lấy mất biến bóng của ứng viên đã có: chương trình nhiều vòng trước đây qua thì nay vẫn qua.
#[test]
fn a_new_candidate_does_not_use_up_the_budget_of_an_old_one() {
    let f = many_loops(11, "i# < n# / 2u64");
    assert_eq!(codes(&program(&f)), Vec::<String>::new(), "{f}");
}
