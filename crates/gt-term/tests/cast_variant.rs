//! ADR-M8-10: ép kiểu NỚI RỘNG trong `↓` và điều kiện vòng giữ nguyên giá trị nên bộ kiểm đọc được.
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
fn a_widening_cast_keeps_the_value_in_a_variant() {
    for f in [
        "ƒ f(n: u32) → u64 ! ∅ { μw ≔ 1u64; ⟳ w < n as u64 ↓ n as u64 - w { w ← w * 2u64; } w }",
        "ƒ f(n: u32) → u64 ! ∅ { μw ≔ 1u64; ⟳ w < n as u64 { w ← w + 1u64; } w }",
        // ép sang chính kiểu đó
        "ƒ f(n: u32) → u32 ! ∅ { μi ≔ 0u32; ⟳ i < n ↓ n as u32 - i { i ← i + 1u32; } i }",
        "ƒ f(n: u8) → u8 ! ∅ { μi ≔ 0u8; ⟳ i < n ↓ n as i32 - i as i32 { i ← i + 1u8; } i }",
        "ƒ f(n: u16) → u32 ! ∅ ↓ n as u32 { ⎇ n == 0u16 { 0u32 } ⇝ { f(n - 1u16) } }",
    ] {
        assert_eq!(codes(&program(f)), Vec::<String>::new(), "{f}");
    }
}

#[test]
fn a_narrowing_cast_in_a_variant_is_not_read() {
    for f in [
        // `as u8` cắt giá trị: không được coi `n as u8 - i` là `n - i`
        "ƒ f(n: u32) → u32 ! ∅ { μi ≔ 0u32; ⟳ i < n ↓ n as u8 - i as u8 { i ← i + 1u32; } i }",
        // cùng số bit, khác dấu
        "ƒ f(n: u32) → u32 ! ∅ { μi ≔ 0u32; ⟳ i < n ↓ n as i32 - i as i32 { i ← i + 1u32; } i }",
        // nới rộng nhưng vòng không tiến
        "ƒ f(n: u32) → u32 ! ∅ { μi ≔ 0u32; ⟳ i < n ↓ n as u64 - i as u64 { } i }",
    ] {
        assert!(!codes(&program(f)).is_empty(), "nhận nhầm: {f}");
    }
}

#[test]
fn a_candidate_through_a_cast_does_not_use_up_the_budget_of_an_old_one() {
    let mut f = String::from("ƒ f(k: u64, m: u32) → u64 ! ∅ { μs ≔ 0u64; ");
    for j in 0..11 {
        f += &format!(
            "μi{j} ≔ 0u64; k{j} ≔ k; m{j} ≔ m; ⟳ i{j} < k{j} ∧ i{j} < m{j} as u64 {{ i{j} ← i{j} + 1u64; }} "
        );
    }
    f += "s }";
    assert_eq!(codes(&program(&f)), Vec::<String>::new(), "{f}");
}
