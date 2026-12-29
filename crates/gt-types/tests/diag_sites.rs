//! Mỗi mục chạm MỘT chỗ phát lỗi mà trước đây không test nào chạm tới: đúng mã, đúng vị trí (`§`), đúng lời.
mod common;

/// `§` đánh dấu byte mà chẩn đoán phải bắt đầu; bị bỏ khỏi nguồn trước khi kiểm.
fn at(files: &[(&str, &str)], code: &str, part: &str) {
    let mut mark = None;
    let owned: Vec<(String, String)> = files
        .iter()
        .map(|(name, src)| {
            if let Some(i) = src.find('§') {
                mark = Some((name.to_string(), i as u32));
            }
            (name.to_string(), src.replace('§', ""))
        })
        .collect();
    let (file, pos) = mark.expect("thiếu dấu §");
    let refs: Vec<(&str, &str)> = owned.iter().map(|(n, s)| (&**n, &**s)).collect();
    let out = common::run(&refs);
    let shown = common::show(&out);
    let all = &out.report.diagnostics;
    assert!(
        all.iter().any(|d| d.code.as_str() == code
            && d.file == file
            && d.span.start == pos
            && d.message.contains(part)),
        "{code} «{part}» tại byte {pos} của {file}: {shown:?}\n{refs:?}"
    );
    assert!(
        common::codes(&out).iter().all(|c| c == code),
        "có mã khác kèm theo: {shown:?}\n{refs:?}"
    );
}

fn one(src: &str, code: &str, part: &str) {
    at(
        &[("main.gt", &format!("{src}\nƒ main() ! ∅ {{ }}\n"))],
        code,
        part,
    );
}

#[test]
fn names_that_cannot_be_used_where_they_are_written() {
    one(
        "ƒ f() → §Self ! ∅ { }",
        "E0201",
        "`Self` chỉ dùng được bên trong",
    );
    one(
        "ƒ f<T>() ! ∅ { x ≔ §T; }",
        "E0301",
        "tên kiểu không phải giá trị",
    );
    one(
        "⊔ E { A(u8) }\nƒ f() ! ∅ { g ≔ §E::A; }",
        "E0301",
        "viết hàm bọc `ƒ f(x: T) → E ! ∅ { E::A(x) }`",
    );
    one(
        "⊔ W<T> { A(T) }\nƒ f() ! ∅ { g ≔ §W::A; }",
        "E0301",
        "→ W<…> ! ∅",
    );
    one(
        "ƒ f() ! ∅ { x ≔ 1u8; §x(); }",
        "E0301",
        "không phải hàm nên không gọi được",
    );
    one(
        "▢ S { }\n⊐ S { ƒ m(&self, a: u8) ! ∅ { } }\nƒ f(s: S) ! ∅ { §s.m(); }",
        "E0301",
        "nhận 1 đối số, gặp 0",
    );
}

#[test]
fn literals_and_operators_on_the_wrong_type() {
    one("ƒ f() ! ∅ { x ≔ §1.5f32; }", "E0319", "dùng `f64`");
    one("ƒ f() ! ∅ { x ≔ §1f32; }", "E0319", "dùng `f64`");
    one("ƒ f(a: u8) ! ∅ { x ≔ a as §f32; }", "E0319", "dùng `f64`");
    one(
        "ƒ f() ! ∅ { x ≔ §99999999999999999999999999999999999999999u64; }",
        "E0301",
        "không hợp lệ hoặc quá lớn",
    );
    one(
        "ƒ f(a: u8) → u8 ! ∅ { §-a }",
        "E0301",
        "số âm của kiểu không dấu `u8`",
    );
    one(
        "ƒ f(a: bool) → bool ! ∅ { §-a }",
        "E0301",
        "`-` cần kiểu số",
    );
    one(
        "ƒ f(a: u8) → u8 ! ∅ { §*a }",
        "E0301",
        "không thể giải tham chiếu",
    );
    one(
        "ƒ f<T: Copy>(a: T) → T ! ∅ { §a + a }",
        "E0301",
        "tham số kiểu không có toán tử số học",
    );
    one(
        "ƒ f(c: bool) ! ∅ { ⎇ c §{ 1u8 } }",
        "E0301",
        "thêm `⇝ { … }`",
    );
}

#[test]
fn fields_indices_and_ranges() {
    one(
        "⊔ E { A }\nƒ f(e: E) → u8 ! ∅ { e.§x }",
        "E0304",
        "enum không có trường",
    );
    one(
        "ƒ f(a: u8) → u8 ! ∅ { §a[0usize] }",
        "E0301",
        "không thể đánh chỉ số",
    );
    one(
        "ƒ f() ! ∅ { ⟳ i in §false..true { } }",
        "E0301",
        "range cần số nguyên",
    );
    one(
        "ƒ f() ! ∅ { x ≔ §1u8..; }",
        "E0301",
        "chỉ có nghĩa làm chỉ số slice",
    );
    one(
        "ƒ f(n: u8) → bool ! ∅ ⊳ ∀ i ∈ §n : i < 3u8 { true }",
        "E0301",
        "cần một range",
    );
    one(
        "ƒ f(a: u8) ! ∅ { ⟳ x in §a { } }",
        "E0301",
        "`⟳ x in …` cần range",
    );
}

#[test]
fn variants_that_are_not_integers() {
    one(
        "ƒ f(x: f64) ! ∅ { ⟳ x > 0.0 ↓ §x { } }",
        "E0301",
        "biến thể `↓` phải có kiểu số nguyên",
    );
    one(
        "ƒ f(x: f64) ! ∅ ↓ §x { }",
        "E0301",
        "biến thể `↓` phải có kiểu số nguyên",
    );
}

#[test]
fn statements_and_unsized_values() {
    one("ƒ f() → u8 ! ∅ { §⏎; }", "E0301", "`⏎` không có giá trị");
    one("ƒ f() ! ∅ { §⊠; }", "E0301", "chỉ dùng được trong vòng lặp");
    one(
        "ƒ f(x: &[u8]) ! ∅ { y ≔ §*x; }",
        "E0301",
        "không biết kích thước",
    );
}

#[test]
fn patterns_that_do_not_fit_the_value() {
    one(
        "⊔ E { A(u8, u8) }\nƒ f(e: E) ! ∅ { ⌥ e { §E::A(x) ↦ {} } }",
        "E0304",
        "`A` có 2 trường, pattern có 1",
    );
    one(
        "ƒ f(a: u8) ! ∅ { ⌥ a { §(x, y) ↦ {}, _ ↦ {} } }",
        "E0301",
        "pattern tuple không khớp",
    );
    one(
        "ƒ g() ! ∅ { }\nƒ f(a: u8) ! ∅ { ⌥ a { §g { x } ↦ {}, _ ↦ {} } }",
        "E0301",
        "cần tên một struct",
    );
    one(
        "⊏ T { ƒ m(&self) ! ∅; }\n⊐ T for u8 { ƒ m(&self) ! ∅ { ⌥ *self { §Self { a } ↦ {}, _ ↦ {} } } }",
        "E0301",
        "kiểu này không phải struct",
    );
}

#[test]
fn private_fields_in_expressions_literals_and_patterns() {
    let a = (
        "a.gt",
        "◈ ▢ S { x: u8 }\n◈ ƒ mk() → S ! ∅ { S { x: 1u8 } }\n",
    );
    let main = ("main.gt", "ƒ main() ! ∅ { }\n");
    for b in [
        "ƒ g() → u8 ! ∅ { s ≔ a::mk(); s.§x }\n",
        "ƒ g() ! ∅ { s ≔ a::S { §x: 1u8 }; }\n",
        "ƒ g(s: a::S) ! ∅ { ⌥ s { a::S { §x } ↦ {} } }\n",
    ] {
        at(&[a, ("b.gt", b), main], "E0203", "private");
    }
}

#[test]
fn types_and_impls_written_wrongly() {
    one(
        "▢ S { }\nƒ f<T: §S>(x: T) ! ∅ { }",
        "E0309",
        "ràng buộc phải là một trait",
    );
    one(
        "ƒ f<T>(x: §T<u8>) ! ∅ { }",
        "E0301",
        "không nhận đối số kiểu",
    );
    one(
        "ƒ f(x: §Option<u8, u8>) ! ∅ { }",
        "E0301",
        "cần 1 đối số kiểu, có 2",
    );
    one(
        "≡ A<T> ≔ Option<T>;\nƒ f(x: §A) ! ∅ { }",
        "E0301",
        "cần 1 đối số kiểu, có 0",
    );
    one(
        "ƒ g() ! ∅ { }\nƒ f(x: §g) ! ∅ { }",
        "E0301",
        "không phải kiểu",
    );
    one(
        "▢ S { }\nƒ f(x: §S::T) ! ∅ { }",
        "E0301",
        "kiểu liên kết chưa được hỗ trợ",
    );
    one(
        "ƒ f(a: u8) ! ∅ { x: §a ≔ 1u8; }",
        "E0301",
        "không phải kiểu",
    );
    one("▢ S { }\n▢ U { }\n⊐ §S for U { }", "E0311", "cần một trait");
    one("▢ S { }\n§⊐ Send for S { }", "E0313", "trait tự động");
    one(
        "§⊐ Eq for (u8, u8) { }",
        "E0311",
        "chỉ áp dụng cho struct/enum",
    );
    one(
        "▢ S { }\n⊐ S { ƒ a() ! ∅ { } }\n§⊐ S { ƒ a() ! ∅ { } }",
        "E0311",
        "trùng hàm `a`",
    );
}

#[test]
fn a_type_that_is_not_known_yet_where_it_is_needed() {
    let head = "ƒ f() ! ∅ { g ≔ Option::None; y ≔ ";
    one(
        &format!("{head}§*g.unwrap(); }}"),
        "E0301",
        "có kiểu chưa biết",
    );
    one(
        &format!("{head}§g.unwrap().x; }}"),
        "E0301",
        "chưa đủ thông tin để truy cập trường",
    );
    one(
        &format!("{head}g.unwrap().§len(); }}"),
        "E0301",
        "chưa đủ thông tin để chọn phương thức",
    );
}

#[test]
fn braces_on_something_that_is_not_a_struct() {
    one(
        "ƒ g() ! ∅ { }\nƒ f() ! ∅ { x ≔ §g { a: 1u8 }; }",
        "E0301",
        "cần tên một struct",
    );
    one(
        "⊔ E { A }\nƒ f() ! ∅ { x ≔ §E { a: 1u8 }; }",
        "E0301",
        "cần struct, không phải enum",
    );
    one(
        "⊔ E { A }\nƒ f(e: E) ! ∅ { ⌥ e { §E { a } ↦ {}, _ ↦ {} } }",
        "E0301",
        "cần struct, không phải enum",
    );
}

#[test]
fn the_self_type_in_a_value_path_outside_an_impl() {
    one(
        "ƒ f() ! ∅ { §Self::a(); }",
        "E0201",
        "chỉ dùng được bên trong",
    );
}
