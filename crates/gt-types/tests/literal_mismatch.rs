//! E0301 với literal chưa hậu tố nói "một số nguyên/số thực", không in `_`.
mod common;

#[test]
fn a_mismatch_against_a_bare_literal_names_its_class() {
    for (src, want) in [
        (
            "ƒ f(b: bool) ! ∅ { x ≔ 3 - b; x; }",
            "cần một số nguyên, gặp `bool`",
        ),
        (
            "ƒ f(b: bool) ! ∅ { x ≔ 1.5 - b; x; }",
            "cần một số thực, gặp `bool`",
        ),
    ] {
        let messages = common::show(&common::one(src));
        assert!(
            messages.iter().any(|m| m.contains(want))
                && messages.iter().all(|m| !m.contains("`_`")),
            "{src}{messages:?}"
        );
    }
}
