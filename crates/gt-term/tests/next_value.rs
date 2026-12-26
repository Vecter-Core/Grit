//! ADR-M8-19: `⟳ y < x { x ← y; … }` (lặp kiểu Newton): điều kiện cho `x − y`, nhưng cái giảm qua mỗi vòng là chính `x`.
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
fn the_larger_side_replaced_by_the_smaller_one_is_a_variant() {
    for f in [
        "ƒ f(n: u64) → u64 ! ∅ { μx ≔ n; μy ≔ n / 2u64; ⟳ y < x { x ← y; y ← y / 2u64; } x }",
        "ƒ f(n: u64) → u64 ! ∅ { μx ≔ n; μy ≔ n / 2u64; ⟳ x > y { x ← y; y ← n % 7u64; } x }",
        "ƒ f(n: u64) → u64 ! ∅ ⊳ n < 1000000u64 { ⎇ n < 2u64 { ⏎ n; } μx ≔ n; μy ≔ (x + 1u64) / 2u64; ⟳ y < x { x ← y; ⎇ x == 0u64 { ⏎ 0u64; } y ← (x + n / x) / 2u64; } x }",
    ] {
        assert_eq!(codes(&program(f)), Vec::<String>::new(), "{f}");
    }
}

#[test]
fn a_larger_side_that_does_not_shrink_is_still_refused() {
    for f in [
        // `≤` không cho giảm nghiêm ngặt
        "ƒ f(n: u64) → u64 ! ∅ { μx ≔ n; μy ≔ n; ⟳ y <= x { x ← y; } x }",
        // chỉ một nhánh thay `x`
        "ƒ f(n: u64, c: bool) → u64 ! ∅ { μx ≔ n; μy ≔ 0u64; ⟳ y < x { ⎇ c { x ← y; } } x }",
        // `x` tăng lại sau khi nhận `y`
        "ƒ f(n: u64) → u64 ! ∅ ⊳ n < 100u64 { μx ≔ n; μy ≔ 0u64; ⟳ y < x { x ← y; x ← x + 1u64; y ← x - 1u64; } x }",
        // số có dấu không có cận dưới
        "ƒ f(n: i64) → i64 ! ∅ ⊳ n > -100i64 ∧ n < 100i64 { μx ≔ n; μy ≔ n - 1i64; ⟳ y < x { x ← y; ⎇ y > -1000i64 { y ← y - 1i64; } } x }",
    ] {
        assert_eq!(codes(&program(f)), ["E0701"], "{f}");
    }
}
