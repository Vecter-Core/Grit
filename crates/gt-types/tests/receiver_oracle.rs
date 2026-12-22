mod common;

#[test]
fn receiver_borrow_matrix() {
    let mut count = 0;
    for (setup, init, depth, shared) in [
        ("μa: i32 ≔ 1;", "a", 0usize, false),
        ("μa: i32 ≔ 1;", "&a", 1, true),
        ("μa: i32 ≔ 1;", "&!a", 1, false),
        ("μa: i32 ≔ 1; μb ≔ &!a;", "&!b", 2, false),
    ] {
        for binding in ["", "μ"] {
            for borrow in ["&", "&!"] {
                for (generics, target, levels) in [("", "i32", 0), ("<'a>", "&!'a i32", 1)] {
                    let prefix = format!(
                        "⊏ Probe {{ ƒ probe({borrow}self) ! ∅; }}
                        ⊐ {generics} Probe for {target} {{ ƒ probe({borrow}self) ! ∅ {{ }} }}
                        ƒ explicit{generics}(x: {borrow} {target}) ! ∅ {{ }}
                        ƒ main() → i32 ! ∅ {{ {setup} {binding}p ≔ {init};"
                    );
                    let check =
                        |call: &str| common::codes(&common::one(&format!("{prefix} {call}; 0 }}")));
                    let place = "*".repeat(depth.saturating_sub(levels));
                    let manual = check(&format!("explicit({borrow}{place}p)"));
                    let method = check("p.probe()");
                    if levels > depth || (shared && levels == 1) {
                        assert!(
                            !manual.is_empty() && !method.is_empty(),
                            "{prefix} {manual:?} {method:?}"
                        );
                    } else {
                        assert_eq!(manual, method, "{prefix}");
                        assert_eq!(
                            manual.is_empty(),
                            borrow == "&" || (!shared && (depth > levels || binding == "μ")),
                            "{prefix} {manual:?}"
                        );
                    }
                    count += 1;
                }
            }
        }
    }
    assert_eq!(count, 32);
}
