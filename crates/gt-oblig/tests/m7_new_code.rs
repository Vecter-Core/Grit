//! Đột biến sống sót trong phần mới của `analysis.rs`: các nghĩa vụ SAI dưới đây không được coi là đã chứng minh.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_oblig::analysis::Status;
use gt_oblig::driver::analyze_program;
use gt_oblig::prover::ZoneProver;

fn proven(src: &str, kind: &str) -> Vec<bool> {
    let (t, m) = common::mir(&format!("{src}\nƒ main() ! ∅ {{ }}"));
    assert!(
        m.report.diagnostics.is_empty(),
        "{:?}\n{src}",
        common::mir_codes(&m)
    );
    let o = analyze_program(&t, &m, &mut ZoneProver::new(24));
    let r = o.per_body.iter().find(|r| r.key == "main::f").unwrap();
    let v: Vec<bool> = r
        .judged
        .iter()
        .filter(|j| j.ob.kind.name() == kind)
        .map(|j| matches!(j.status, Status::Discharged { .. }))
        .collect();
    assert!(!v.is_empty(), "không có nghĩa vụ {kind}: {src}");
    v
}

#[test]
fn a_fact_from_one_path_only_is_not_a_proof() {
    for (src, kind) in [
        (
            "ƒ f(c: bool, a: u64, b: u64) → u64 ! ∅ ⊲ result == a { ⎇ c { a } ⇝ { b } }",
            "post",
        ),
        (
            "ƒ f(c: bool, a: u64, b: u64) → u64 ! ∅ ⊲ result == a ⊲ result == a ∨ result == b { ⎇ c { b } ⇝ { a } }",
            "post",
        ),
        (
            "ƒ f(c: bool, a: u64, b: u64) → u64 ! ∅ ⊳ a < 100u64 ∧ b < 100u64 { x ≔ ⎇ c { a + 1u64 } ⇝ { b + 2u64 }; 100u64 / (x -% a -% 1u64) }",
            "div_zero",
        ),
        (
            "ƒ f(c: bool, a: u64, b: u64) → u64 ! ∅ ⊳ a < 100u64 ∧ b < 100u64 { μx ≔ 0u64; ⎇ c { x ← a + 1u64; } ⇝ { x ← b + 1u64; } 100u64 / (x -% a) }",
            "div_zero",
        ),
        (
            "ƒ f(c: bool, a: u64, b: u64, w: u64) → u64 ! ∅ ⊳ a < 100u64 ∧ b < 100u64 { μx ≔ a + 1u64; ⎇ c { x ← b + 1u64; } y ≔ x; 100u64 / (y -% a) }",
            "div_zero",
        ),
        (
            "ƒ f(c: bool, a: u64, n: u64) → u64 ! ∅ ⊳ a < n { d ≔ c ∧ a + 1u64 < n; ⎇ c { } ⇝ { } 100u64 / (n -% a -% 1u64) }",
            "div_zero",
        ),
        (
            "ƒ f(a: u64, w: u64) → u64 ! ∅ ⊳ a < 100u64 { μx ≔ a; x ← x + 1u64; x ← x + 1u64; 100u64 / w }",
            "div_zero",
        ),
    ] {
        assert!(!proven(src, kind).iter().all(|p| *p), "nhận sai: {src}");
    }
}

#[test]
fn replacing_the_slice_behind_a_reference_forgets_its_length() {
    for src in [
        "ƒ f<'a>(s: &!&'a [u8]) → u8 ! ∅ ⊳ (*s).len() > 3usize { *s ← &(*s)[0usize..0usize]; (*s)[0usize] }",
        "ƒ f<'a>(s: &!&'a [u8]) → u8 ! ∅ ⊳ (*s).len() > 3usize { n ≔ (*s).len(); *s ← &(*s)[0usize..0usize]; t ≔ &**s; t[0usize] }",
    ] {
        assert!(!proven(src, "index").iter().all(|p| *p), "nhận sai: {src}");
    }
}
