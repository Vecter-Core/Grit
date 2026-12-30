//! Ca phá từng giả định của bộ kiểm mượn (30/12/2026): flow-insensitive region, ghi đè một phần, mượn lại.
//! Mỗi chương trình PHẢI bị từ chối đúng mã; nhận bất kỳ ca nào là lỗi an toàn bộ nhớ.
mod common;
use common::*;

fn rejected(src: &str, code: &str) {
    let got: Vec<String> = bc(src)
        .bc
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect();
    assert!(got.iter().any(|c| c == code), "{code}: {got:?}\n{src}");
}

/// một nhánh đổi đích: cả hai đích còn bị mượn sau điểm hợp.
#[test]
fn retarget_in_one_branch_keeps_both_loans() {
    rejected(
        r#"ƒ f(c: bool) → u32 ! ∅ { μa ≔ 1u32; μb ≔ 2u32; μr ≔ &a; ⎇ c { r ← &b; }; a ← 3u32; b ← 4u32; *r }
ƒ main() ! ∅ { }"#,
        "E0406",
    );
}

/// đổi đích trong vòng sang biến chỉ sống một vòng ngoài.
#[test]
fn retarget_in_a_loop_to_a_shorter_local() {
    rejected(
        r#"ƒ f() → u32 ! ∅ { a ≔ 1u32; μr ≔ &a; μi ≔ 0u32; ⟳ i < 3u32 { t ≔ i; r ← &t; i ← i + 1u32; }; *r }
ƒ main() ! ∅ { }"#,
        "E0404",
    );
}

/// tiến lát cắt trong khi khoản mượn lấy qua giá trị cũ còn sống.
#[test]
fn advancing_a_slice_keeps_the_old_loan() {
    rejected(
        r#"ƒ f(s: &![u8]) ! ∅ { μr ≔ &!*s; a ≔ &!(*r)[0usize]; r ← &!(*r)[0usize..1usize]; b ≔ &!(*r)[0usize]; *a ← 1u8; *b ← 2u8; }
ƒ main() ! ∅ { }"#,
        "E0402",
    );
}

/// con trỏ đi trong vòng, đổi đích trong nhánh.
#[test]
fn walking_a_reference_in_a_loop_keeps_the_old_loan() {
    rejected(
        r#"▢ N { v: u32 }
ƒ f(x: &!N, y: &!N, c: bool) ! ∅ { μcur ≔ &!x.v; μi ≔ 0u32; ⟳ i < 2u32 { keep ≔ &!*cur; ⎇ c { cur ← &!y.v; }; x.v ← 1u32; *keep ← 2u32; i ← i + 1u32; } }
ƒ main() ! ∅ { }"#,
        "E0402",
    );
}

/// mượn `&!self` rồi mượn chung một trường làm đối số.
#[test]
fn unique_receiver_and_shared_field_argument() {
    rejected(
        r#"▢ S { x: u32 }
⊐ S { ƒ put(&!self, r: &u32) ! ∅ { self.x ← *r; } }
ƒ f() ! ∅ { μs ≔ S { x: 1u32 }; s.put(&s.x); }
ƒ main() ! ∅ { }"#,
        "E0403",
    );
}

/// ghi đè enum khi tên gắn trong nhánh còn mượn payload.
#[test]
fn overwriting_a_matched_enum_while_its_binding_is_live() {
    rejected(
        r#"⊔ E { A(u32), B(u32) }
ƒ f() → u32 ! ∅ { μe ≔ E::A(1u32); ⌥ &!e { E::A(v) ↦ { e ← E::B(7u32); *v }, E::B(w) ↦ *w } }
ƒ main() ! ∅ { }"#,
        "E0406",
    );
}

/// ghi một trường tham chiếu không giải phóng khoản mượn của trường kia.
#[test]
fn partial_field_write_keeps_the_other_loan() {
    rejected(
        r#"▢ W<'a, 'b> { a: &'a u32, b: &!'b u32 }
ƒ f() → u32 ! ∅ { za ≔ 1u32; μzb ≔ 2u32; μx ≔ 3u32; μw ≔ W { a: &za, b: &!zb }; w.b ← &!x; w.a ← &x; *w.a }
ƒ main() ! ∅ { }"#,
        "E0403",
    );
}

/// mượn lại qua biến trung gian trong khi trường struct lồng đang giữ `&!`.
#[test]
fn reborrow_through_a_local_while_a_nested_field_is_unique() {
    rejected(
        r#"▢ H<'a> { r: &!'a u32 }
⊐ <'a> Drop for H<'a> { ƒ drop(&!self) ! ∅ { *self.r ← 0u32; } }
▢ W<'a, 'b> { a: &'a u32, h: H<'b> }
ƒ f() ! ∅ { za ≔ 1u32; μzb ≔ 2u32; μx ≔ 3u32; μw ≔ W { a: &za, h: H { r: &!zb } }; w.h.r ← &!x; t ≔ &x; w.a ← t; }
ƒ main() ! ∅ { }"#,
        "E0403",
    );
}
