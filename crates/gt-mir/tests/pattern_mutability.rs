//! ADR-P2-17: biến `μ` khai trong pattern phải là local KHẢ BIẾN ở MIR (kể cả trong or-pattern); biến không `μ` thì không.
mod common;

#[test]
fn only_mu_bindings_in_patterns_are_mutable_locals() {
    let src = "⊔ E { P(u64, u64), Q(u64) }\nƒ f(e: E) → u64 ! ∅ { ⌥ e { E::P(μa, b) ↦ { a ← a +% b; a }, E::Q(μc) ⎇ c > 1u64 ↦ { c ← 1u64; c }, E::Q(d) ↦ d } }\nƒ main() ! ∅ { }\n";
    let t = gt_types::check_program_with_edition(
        &[gt_resolve::SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &common::prelude(),
        2,
    )
    .expect("đầu vào hợp lệ");
    assert!(t.report.diagnostics.is_empty(), "{:?}", common::show(&t));
    let m = gt_mir::lower_program(&t);
    assert!(m.report.diagnostics.is_empty(), "{:?}", m.report);
    let body = m
        .bodies
        .iter()
        .find(|b| b.key.ends_with("f"))
        .expect("có f");
    for (name, want) in [("a", true), ("b", false), ("c", true), ("d", false)] {
        let l = body
            .locals
            .iter()
            .find(|l| matches!(&l.kind, gt_mir::LocalKind::User { name: n, .. } if n == name))
            .unwrap_or_else(|| panic!("không thấy local {name}"));
        assert_eq!(l.mutable, want, "{name}");
    }
}
