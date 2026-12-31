//! ADR-M8-35 (FB-REBORROW-1): `&!*p` chỉ sống trong một lời gọi không làm mất theo dõi trường của `p` ở cả hàm.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_kernel::CertifiedProver;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

const HDR: &str = "▢ P { len: usize, pos: usize, step: usize }
▢ H<'a> { r: &!'a P }
ƒ g(p: &!P) ! ∅ { p.pos ← 0usize; p.step ← 0usize; }
ƒ h(n: &!usize) ! ∅ { *n ← 0usize; }
ƒ at(p: &!P) → &!usize ! ∅ { &!p.pos }
ƒ wrap<'a>(p: &!'a P) → H<'a> ! ∅ { H { r: p } }
ƒ with(p: &!P, x: usize) ! ∅ { p.pos ← x; }
▢ B<T> { t: T }
ƒ keep<'a>(p: &!'a P) → B<&!'a P> ! ∅ { B { t: p } }
";

fn accepted(f: &str) -> bool {
    let src = format!("{HDR}{f}\nƒ main() ! ∅ {{ }}\n");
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

const SCAN: &str = "⟳ p.pos < p.len { p.pos ← p.pos + 1usize; }";

#[test]
fn a_call_outside_the_loop_keeps_the_fields_tracked() {
    for f in [
        format!("ƒ f(p: &!P) ! ∅ {{ g(p); {SCAN} }}"),
        format!("ƒ f(p: &!P) ! ∅ {{ {SCAN} g(p); }}"),
        format!("ƒ f(p: &!P) ! ∅ {{ g(p); {SCAN} g(p); {SCAN} }}"),
        format!("ƒ f(p: &!P, c: bool) ! ∅ {{ ⎇ c {{ g(p); }} {SCAN} }}"),
        format!("ƒ f(p: &!P) ! ∅ {{ h(&!p.pos); {SCAN} }}"),
        "ƒ f() ! ∅ { μs ≔ P { len: 9usize, pos: 0usize, step: 1usize }; g(&!s); ⟳ s.pos < s.len { s.pos ← s.pos + 1usize; } }".to_string(),
    ] {
        assert!(accepted(&f), "bị từ chối oan: {f}");
    }
}

#[test]
fn nothing_is_assumed_about_the_callee() {
    for f in [
        // lời gọi trong vòng đặt lại vị trí
        "ƒ f(p: &!P) ! ∅ { ⟳ p.pos < p.len { p.pos ← p.pos + 1usize; g(p); } }",
        "ƒ f(p: &!P, c: bool) ! ∅ { ⟳ p.pos < p.len { p.pos ← p.pos + 1usize; ⎇ c { g(p); } } }",
        "ƒ f(p: &!P) ! ∅ { ⟳ p.pos < p.len ↓ p.len - p.pos { p.pos ← p.pos + 1usize; g(p); } }",
        "ƒ f(p: &!P) ! ∅ { ⟳ p.pos < p.len { p.pos ← p.pos + 1usize; h(&!p.pos); } }",
        "ƒ f() ! ∅ { μs ≔ P { len: 9usize, pos: 0usize, step: 1usize }; ⟳ s.pos < s.len { s.pos ← s.pos + 1usize; g(&!s); } }",
        "ƒ f(p: &!P) ! ∅ { ⟳ p.pos < p.len { x ≔ p.pos; with(p, x); } }",
        // sự kiện trước lời gọi (kể cả `⊳`) không còn đúng sau nó
        "ƒ f(p: &!P, n: usize) ! ∅ ⊳ p.step > 0usize ∧ n < 100usize ∧ p.step < 100usize { g(p); μi ≔ 0usize; ⟳ i < n ↓ n - i { i ← i + p.step; } }",
        "ƒ f(p: &!P, n: usize, c: bool) ! ∅ ⊳ p.step > 0usize ∧ n < 100usize ∧ p.step < 100usize { ⎇ c { g(p); } μi ≔ 0usize; ⟳ i < n ↓ n - i { i ← i + p.step; } }",
        // tham chiếu sống lâu hơn lời gọi
        "ƒ f(p: &!P) ! ∅ { q ≔ at(p); ⟳ p.pos < p.len { p.pos ← p.pos + 1usize; *q ← 0usize; } }",
        "ƒ f(p: &!P) ! ∅ { x ≔ wrap(p); ⟳ p.pos < p.len { p.pos ← p.pos + 1usize; x.r.pos ← 0usize; } }",
        // tham chiếu nằm trong ĐỐI SỐ KIỂU của kiểu trả về, trường chỉ ghi `T` (đột biến havoc.rs: bỏ kiểm đối số kiểu)
        "ƒ f(p: &!P) ! ∅ { x ≔ keep(p); ⟳ p.pos < p.len { p.pos ← p.pos + 1usize; x.t.pos ← 0usize; } }",
        "ƒ f(p: &!P) ! ∅ { ⟳ p.pos < p.len { p.pos ← p.pos + 1usize; r ≔ &!*p; r.pos ← 0usize; } }",
        "ƒ f(p: &!P) ! ∅ { g(p); ⟳ p.pos < p.len { p.pos ← p.pos + 1usize; r ≔ &!*p; r.pos ← 0usize; } }",
    ] {
        assert!(!accepted(f), "nhận sai: {f}");
    }
}
