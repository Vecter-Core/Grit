//! Lời giải thích E0701 tự suy (`explain.rs`): chỉ nói sự kiện đọc được từ mã. Không đổi phán quyết.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_kernel::CertifiedProver;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

fn message(f: &str) -> String {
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
        .iter()
        .map(|d| d.message.clone())
        .collect()
}

#[test]
fn the_message_names_what_the_code_shows() {
    for (f, want) in [
        (
            "ƒ f(n: usize) ! ∅ { μi ≔ 0usize; μa ≔ 0usize; ⟳ i < n { ⎇ a == 3usize { i ← i + 1usize; } a ← a +% 1usize; } }",
            "mà không gán `i` (đường đó chỉ gán biến `a`)",
        ),
        (
            "ƒ f(p: &[usize], x: usize) ! ∅ ⊳ p.len() > 3usize { μr ≔ x; μi ≔ 0usize; ⟳ i < 3usize { ⎇ r == 0usize { i ← i + 1usize; } ⇝ ⎇ r < p.len() { r ← p[r]; } ⇝ { i ← i + 1usize; } } }",
            "`r` nhận giá trị đọc từ phần tử",
        ),
        (
            "ƒ f(n: usize, d: usize) ! ∅ { μi ≔ 0usize; ⟳ i < n { i ← i +^ d; } }",
            "`i` nhận một tổng hay hiệu có số hạng không phải hằng",
        ),
        (
            "ƒ f(a: usize, n: usize) ! ∅ { μtop ≔ a; ⟳ top > 0usize { top ← top - 1usize; ⎇ top < n { top ← top +^ 1usize; } } }",
            "`top` vừa được cộng vừa bị trừ",
        ),
        // hằng đứng bên trái vẫn là cộng một hằng
        (
            "ƒ f(n: usize) ! ∅ { μi ≔ 0usize; ⟳ i < n { i ← 1usize + i; i ← i - 1usize; } }",
            "`i` vừa được cộng vừa bị trừ",
        ),
        (
            "ƒ f(a: usize) ! ∅ { μh ≔ 0usize; μt ≔ a; ⟳ h < t { h ← h +^ 1usize; t ← t +^ 1usize; } }",
            "nếu thân tăng cả hai thì hiệu của chúng không giảm",
        ),
        (
            "ƒ f(n: usize) ! ∅ { μi ≔ 0usize; ⟳ i < n { } }",
            "thân vòng không gán `i`, `n`",
        ),
        (
            "ƒ f(n: usize) → usize ! ∅ { μi ≔ 0usize; ⟳ { ⎇ i >= n { ⊠; } i ← i + 1usize; } i }",
            "đưa điều ngược lại của nó lên đầu vòng",
        ),
        (
            "ƒ f(a: u32) ! ∅ { μs ≔ a; ⟳ s < 32u32 { ⎇ s == 0u32 { ⊠; } s ← s - 8u32; } }",
            "`s` chỉ được trừ trong thân, mà điều kiện cần nó tăng",
        ),
        (
            "ƒ f(t: &[usize], x: usize) ! ∅ { μi ≔ x; ⟳ i < t.len() { q ≔ t[i]; i ← q; } }",
            "`i` nhận giá trị đọc từ phần tử",
        ),
        (
            "ƒ ok(i: u32) → bool ! ∅ { i < 5u32 }\nƒ f() ! ∅ { μi ≔ 0u32; ⟳ ok(i) { i ← i +% 1u32; } }",
            "điều kiện gọi `ok`",
        ),
        (
            "ƒ f(n: u32) ! ∅ { μd ≔ 1u32; ⟳ d <= n { d ← d +^ 1u32; } }",
            "cộng hay trừ kiểu bão hoà",
        ),
    ] {
        let m = message(f);
        assert!(m.contains(want), "{f}\n{m}");
    }
}
