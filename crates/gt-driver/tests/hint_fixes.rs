//! Lời nhắc trong thông báo lỗi phải sửa được chính ví dụ sinh ra nó: mỗi ca là (chương trình bị bác, đoạn lời nhắc, chương trình
//! viết ĐÚNG NGUYÊN VĂN lời nhắc).
use std::process::Command;

fn check(name: &str, src: &str) -> String {
    let dir = std::env::temp_dir().join(format!("gt-hint-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("chuong_trinh.gt"), src).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .args(["check", "chuong_trinh.gt"])
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

fn hint_fixes(name: &str, bad: &str, hint: &str, fixed: &str) {
    let main = "\nƒ main() ! ∅ { }\n";
    let before = check(name, &format!("{bad}{main}"));
    assert!(
        before.contains(hint),
        "{name}: thiếu lời nhắc `{hint}`:\n{before}"
    );
    let after = check(name, &format!("{fixed}{main}"));
    assert!(
        after.contains("phán quyết green"),
        "{name}: làm theo vẫn đỏ:\n{after}"
    );
}

#[test]
fn the_comparison_chain_hint_fixes_the_program() {
    hint_fixes(
        "chain",
        "ƒ f(a: u32, b: u32, c: u32) → bool ! ∅ { a < b < c }",
        "tách thành `a < b ∧ b < c`",
        "ƒ f(a: u32, b: u32, c: u32) → bool ! ∅ { a < b ∧ b < c }",
    );
}

#[test]
fn the_float_equality_hint_fixes_the_program() {
    hint_fixes(
        "float",
        "ƒ f(a: f64, b: f64, eps: f64) → bool ! ∅ { a == b }",
        "`a - b < eps ∧ b - a < eps`",
        "ƒ f(a: f64, b: f64, eps: f64) → bool ! ∅ { a - b < eps ∧ b - a < eps }",
    );
}

#[test]
fn the_float_cast_hint_fixes_the_program() {
    hint_fixes(
        "cast",
        "ƒ f(x: f64) → Option<i64> ! ∅ { Some(x as i64) }",
        "`x.to_i64()`",
        "ƒ f(x: f64) → Option<i64> ! ∅ { x.to_i64() }",
    );
}

#[test]
fn a_drop_with_effects_is_told_to_declare_none() {
    hint_fixes(
        "drop",
        "▢ T { a: u32 }\n⊐ Drop for T { ƒ drop(&!self) ! {io} { } }",
        "đổi `! {io}` thành `! ∅`",
        "▢ T { a: u32 }\n⊐ Drop for T { ƒ drop(&!self) ! ∅ { } }",
    );
}

#[test]
fn a_moved_value_of_an_all_copy_struct_is_offered_copy() {
    let decl =
        "▢ P { x: u32 }\nƒ take(p: P) ! ∅ { }\nƒ f() ! ∅ { p ≔ P { x: 1u32 }; take(p); take(p); }";
    hint_fixes(
        "moved",
        decl,
        "thêm `⊐ Copy for P { }`",
        &format!("⊐ Copy for P {{ }}\n{decl}"),
    );
}

#[test]
fn copy_is_not_offered_when_it_cannot_work() {
    let main = "\nƒ main() ! ∅ { }\n";
    for decl in [
        "▢ P { c: Cap<Out> }\nƒ take(p: P) ! ∅ { }\nƒ f(p: P) ! ∅ { take(p); take(p); }",
        "▢ P { x: u32 }\n⊐ Drop for P { ƒ drop(&!self) ! ∅ { } }\nƒ take(p: P) ! ∅ { }\nƒ f(p: P) ! ∅ { take(p); take(p); }",
    ] {
        let out = check("nocopy", &format!("{decl}{main}"));
        assert!(out.contains("E0401"), "{out}");
        assert!(!out.contains("⊐ Copy for"), "{out}");
    }
}

#[test]
fn a_missing_ord_impl_for_a_number_says_where_it_lives() {
    let src =
        "ƒ lt<T: Ord>(a: T, b: T) → bool ! ∅ { a < b }\nƒ main() ! ∅ { x ≔ lt(1u32, 2u32); }\n";
    let out = check("ordstd", src);
    assert!(out.contains("nằm trong gói `std`"), "{out}");
}

#[test]
fn std_is_not_offered_for_a_float_ord_because_it_has_none() {
    let src =
        "ƒ lt<T: Ord>(a: T, b: T) → bool ! ∅ { a < b }\nƒ main() ! ∅ { x ≔ lt(1.0f64, 2.0f64); }\n";
    let out = check("ordf64", src);
    assert!(out.contains("E0309"), "{out}");
    assert!(!out.contains("gói `std`"), "{out}");
}
