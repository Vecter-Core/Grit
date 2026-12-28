//! E0405 do truyền `&!ar` cho một hàm: nói rằng cấp phát chỉ cần `&Arena`. `ar.reset()` thật thì không gợi ý.
mod common;
use common::*;

fn messages(src: &str) -> Vec<String> {
    bc(src)
        .bc
        .diagnostics
        .iter()
        .map(|d| format!("{} {}", d.code.as_str(), d.message))
        .collect()
}

fn program(helper: &str, call: &str) -> String {
    format!(
        "{helper}\nƒ main() ! {{mem}} {{\n  μar ≔ Arena::new();\n  μv ≔ Vec::new(&ar);\n  v.push(1u64);\n  {call};\n  v.push(2u64);\n}}\n"
    )
}

#[test]
fn arena_borrowed_uniquely_for_a_call_is_told_allocation_needs_only_a_shared_one() {
    let got = messages(&program(
        "ƒ g(ar: &!Arena) ! {mem} { μw ≔ Vec::new(&*ar); w.push(1u64); }",
        "g(&!ar)",
    ));
    assert!(
        got.iter()
            .any(|m| m.starts_with("E0405") && m.contains("`&Arena`")),
        "{got:?}"
    );
    // đúng cách được gợi ý thì qua
    let fixed = messages(&program(
        "ƒ g(ar: &Arena) ! {mem} { μw ≔ Vec::new(ar); w.push(1u64); }",
        "g(&ar)",
    ));
    assert!(fixed.is_empty(), "{fixed:?}");
    let reset = messages(&program("", "ar.reset()"));
    assert!(
        reset.iter().any(|m| m.starts_with("E0405"))
            && reset.iter().all(|m| !m.contains("`&Arena`")),
        "{reset:?}"
    );
}
