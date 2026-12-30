//! Lời nhắc của các từ chối oan hay gặp. Mỗi cách viết được nhắc đều phải được nhận.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_kernel::CertifiedProver;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

fn messages(f: &str) -> String {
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

const P: &str = "▢ P { len: usize, pos: usize }\nƒ g(p: &!P) ! ∅ { }\n";

#[test]
fn a_position_behind_a_unique_reference_is_explained() {
    for f in [
        "ƒ f(p: &!P) ! ∅ { ⟳ p.pos < p.len { g(p); p.pos ← p.pos +^ 1usize; } }",
        "ƒ f(p: &!P) ! ∅ { g(p); f(p); }",
    ] {
        let m = messages(&format!("{P}{f}"));
        assert!(m.contains("`p` là `&!` struct"), "{f}: {m}");
    }
}

#[test]
fn each_variant_hint_names_a_form_that_is_accepted() {
    for (bad, hint, good) in [
        (
            "ƒ f(q: &[usize]) ! ∅ { μh ≔ 0usize; μt ≔ 1usize; ⟳ h < t { h ← h + 1usize; ⎇ t < q.len() { t ← t + 1usize; } } }",
            "cả hai vế",
            "ƒ f(q: &[usize]) ! ∅ { n ≔ q.len(); μh ≔ 0usize; μt ≔ 1usize; ⟳ h < t ∧ h < n { h ← h + 1usize; ⎇ t < n { t ← t + 1usize; } } }",
        ),
        (
            "ƒ f(p: &[usize], x: usize) ! ∅ { μr ≔ x; ⟳ r < p.len() ∧ p[r] < r { r ← p[r]; } }",
            "đi theo chỉ số",
            "ƒ f(p: &[usize], x: usize) ! ∅ { μr ≔ x; ⟳ r < p.len() ↓ r { q ≔ p[r]; ⎇ q >= r { ⊠; } r ← q; } }",
        ),
        (
            "ƒ f(w: usize, hi: usize) ! ∅ { μlo ≔ 0usize; ⟳ hi - lo > w { lo ← lo + 1usize; } }",
            "`↓ a - b`",
            "ƒ f(w: usize, hi: usize) ! ∅ { μlo ≔ 0usize; ⟳ hi - lo > w ↓ hi - lo { lo ← lo + 1usize; } }",
        ),
    ] {
        let m = messages(bad);
        assert!(m.contains(hint), "{bad}: {m}");
        assert!(messages(good).is_empty(), "cách được nhắc bị bác: {good}");
    }
}

/// Vòng đưa `&!` struct cho lời gọi: lời nhắc chỉ cách đếm bằng cận thật, và viết đúng như thế thì được nhận.
#[test]
fn a_loop_over_a_lent_struct_is_told_to_count_down_a_real_bound() {
    const R: &str =
        "▢ R { len: usize }\nƒ pop(r: &!R) ! ∅ { ⎇ r.len > 0usize { r.len ← r.len - 1usize; } }\n";
    let bad = format!("{R}ƒ f(r: &!R) ! ∅ {{ ⟳ r.len > 0usize {{ pop(r); }} }}");
    let good = format!(
        "{R}ƒ f(r: &!R) ! ∅ {{ μleft ≔ r.len; ⟳ r.len > 0usize ∧ left > 0usize ↓ left {{ pop(r); left ← left - 1usize; }} }}"
    );
    let m = messages(&bad);
    assert!(m.contains("`μleft ≔ <cận>;`"), "{m}");
    assert!(messages(&good).is_empty(), "cách được nhắc bị bác: {good}");
}

#[test]
fn a_growing_vec_behind_a_unique_reference_is_not_called_a_parser_position() {
    let m = messages(
        "ƒ f<'a>(order: &!Vec<'a, usize>) ! {mem} { μh ≔ 0usize; ⟳ h < order.len() { h ← h +^ 1usize; order.push(h); } }",
    );
    assert!(m.contains("vòng rút `Vec`"), "{m}");
    assert!(m.contains("`None ↦ { ⊠; }`"), "{m}");
    assert!(!m.contains("`order` là `&!` struct"), "{m}");
}
