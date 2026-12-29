//! `std::…` khi đầu vào không có gói `std`: lời E0201 phải nói thư viện lấy từ đâu.
mod common;
use common::*;

#[test]
fn a_missing_std_says_where_it_comes_from() {
    let said = |src: &str| {
        let out = one(src);
        let message = out.report.diagnostics.first().map(|d| d.message.clone());
        message.is_some_and(|m| m.contains("`rig new` khai sẵn") && m.contains("`rig add "))
    };
    assert!(said("ƒ main() ! ∅ { x ≔ std::min_u64(1u64, 2u64); }"));
    assert!(said("⇲ std::vec::Vec;\nƒ main() ! ∅ { }"));
    // biến tên `std` (độ lệch chuẩn) chưa khai: không nói chuyện thư viện
    assert!(!said("ƒ main() → u64 ! ∅ { std }"));
}

#[test]
fn a_bare_field_name_in_a_method_suggests_self() {
    let said = |src: &str| {
        let out = one(src);
        let message = out.report.diagnostics.first().map(|d| d.message.clone());
        message.is_some_and(|m| m.contains("viết `self.n`"))
    };
    assert!(said("▢ A { n: u32 }\n⊐ A { ƒ g(&self) → u32 ! ∅ { n } }"));
    assert!(said(
        "▢ A { n: u32 }\n⊐ A { ƒ g(&!self) ! ∅ { n ← 1u32; } }"
    ));
    // chỗ cần kiểu hay hàm thì tên trường không phải ý người viết
    assert!(!said("▢ A { n: u32 }\n⊐ A { ƒ g(&self) ! ∅ { n(); } }"));
    assert!(!said(
        "▢ A { n: u32 }\n⊐ A { ƒ g(&self) ! ∅ { x: n ≔ 1u32; } }"
    ));
    // không có `self`, không phải trường, hoặc ngoài `⊐`: không nhắc
    assert!(!said("▢ A { n: u32 }\n⊐ A { ƒ g() → u32 ! ∅ { n } }"));
    assert!(!said("▢ A { m: u32 }\n⊐ A { ƒ g(&self) → u32 ! ∅ { n } }"));
    assert!(!said(
        "▢ A { n: u32 }\n⊐ A { ƒ g(&self) ! ∅ { } }\nƒ h() → u32 ! ∅ { n }"
    ));
}

#[test]
fn a_prelude_type_written_under_std_is_told_to_drop_the_prefix() {
    let src = "ƒ f<'a>(v: &std::Vec<'a, u8>) ! ∅ { }\nƒ main() ! ∅ { }";
    let out = run(&[("main.gt", src), ("std.gt", "")]);
    let message = out.report.diagnostics.first().map(|d| d.message.clone());
    assert!(
        message
            .as_deref()
            .is_some_and(|m| m.contains("viết `Vec`, không có `std::`")),
        "{message:?}"
    );
}
