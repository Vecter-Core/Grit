//! Thói quen Rust còn để lời báo vô ích: lời báo phải nêu cách viết Grit. Chỉ kiểm lời, không đổi việc nhận hay bác.
use gt_driver::{Options, check};
use gt_resolve::SourceInput;

fn first_error(text: &str) -> String {
    check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: format!("{text}\nƒ main() ! ∅ {{ }}\n"),
        }],
        &Options::default(),
    )
    .expect("đầu vào hợp lệ")
    .report
    .diagnostics
    .iter()
    .find(|d| d.code.as_str().starts_with('E'))
    .map(|d| d.message.clone())
    .unwrap_or_default()
}

#[test]
fn a_rust_habit_names_the_grit_spelling() {
    for (src, want) in [
        (
            "ƒ f(o: Option<u8>) ! ∅ { ⎇ Some(x) ≔ o { } }",
            "không có `if let`",
        ),
        (
            "ƒ f(o: Option<u8>) ! ∅ { ⟳ Some(x) ≔ o { } }",
            "không có `while let`",
        ),
        ("ƒ f(x: u8) ! ∅ { ⎇ x > 0u8 { } else { } }", "viết `⇝`"),
        ("ƒ f(s: String) ! ∅ { }", "`&str`"),
        ("ƒ f() ! ∅ { v ≔ vec![1u8]; }", "mảng `[a, b]`"),
        (
            "ƒ f() ! ∅ { println!(\"x\"); v ≔ 1u8 + println!(\"y\"); }",
            "println!",
        ),
        ("▢ A(u8);", "`▢ A { x: u8 }`"),
        ("ƒ f() ! ∅ { v ≔ Vec::new(); }", "Arena::new()"),
    ] {
        let m = first_error(src);
        assert!(m.contains(want), "{src}: {m}");
    }
}
