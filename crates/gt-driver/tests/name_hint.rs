//! Gõ sai tên: chỉ gợi ý khi có đúng một tên rất gần; không chắc thì không gợi ý.
use std::process::Command;

fn check(name: &str, src: &str) -> String {
    let dir = std::env::temp_dir().join(format!("gt-namehint-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tạo thư mục");
    let file = dir.join("main.gt");
    std::fs::write(&file, src).expect("ghi tệp");
    let out = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .arg("check")
        .arg(&file)
        .output()
        .expect("chạy gritc");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(1));
    String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned()
}

fn suggests(name: &str, src: &str, want: &str) {
    let text = check(name, src);
    assert!(text.contains(&format!("ý bạn là `{want}`?")), "{text}");
}

fn silent(name: &str, src: &str) {
    let text = check(name, src);
    assert!(!text.contains("ý bạn là"), "{text}");
}

const HEAD: &str = "▢ Point { width: i32, height: i32 }\n⊔ Shape { Circle, Square }\n⊐ Point { ƒ area(&self) → i32 ! ∅ { self.width * self.height }\n  ƒ origin() → Point ! ∅ { Point { width: 0, height: 0 } } }\nƒ compute_total() → i32 ! ∅ { 1 }\n";

fn main_with(body: &str) -> String {
    format!("{HEAD}ƒ main() ! ∅ {{\n{body}\n}}\n")
}

#[test]
fn a_misspelled_variable_function_and_type() {
    suggests("var", &main_with("counter ≔ 1; x ≔ countr;"), "counter");
    suggests("fn", &main_with("x ≔ compute_totl();"), "compute_total");
    suggests("ty", &main_with("x: Piont ≔ Point::origin();"), "Point");
    suggests("swap", &main_with("value ≔ 1; x ≔ vaule;"), "value");
}

#[test]
fn a_misspelled_field_method_variant_and_associated_function() {
    let p = "p ≔ Point::origin();";
    suggests("field", &main_with(&format!("{p} x ≔ p.widht;")), "width");
    suggests("method", &main_with(&format!("{p} x ≔ p.aera();")), "area");
    suggests(
        "literal",
        &main_with("p ≔ Point { widt: 1, height: 2 };"),
        "width",
    );
    suggests("variant", &main_with("s ≔ Shape::Circl;"), "Circle");
    suggests("assoc", &main_with("p ≔ Point::orign();"), "origin");
}

#[test]
fn no_suggestion_when_the_name_is_not_clearly_one_thing() {
    // hai ứng viên cùng khoảng cách
    silent("tie", &main_with("lefta ≔ 1; lefty ≔ 2; x ≔ left;"));
    // tên quá ngắn
    silent("short", &main_with("ab ≔ 1; x ≔ ac;"));
    // chỉ khác chữ số: thường là hai biến khác nhau
    silent("digit", &main_with("node1 ≔ 1; x ≔ node2;"));
    // khác xa
    silent("far", &main_with("counter ≔ 1; x ≔ total;"));
    // trường khác xa
    silent("farfield", &main_with("p ≔ Point::origin(); x ≔ p.depth;"));
}

#[test]
fn a_suggestion_is_the_kind_of_name_the_place_can_use() {
    // chỗ cần kiểu: không nêu một hàm
    silent(
        "fn-as-type",
        &main_with("x: totel ≔ 1;\n}\nƒ total() → i32 ! ∅ { 1"),
    );
    // chỗ cần giá trị: không nêu intrinsic của lib/core
    silent("intrinsic-value", &main_with("x ≔ sel;"));
    // chỗ gọi: vẫn gợi ý hàm
    suggests("call", &main_with("x ≔ compute_totl();"), "compute_total");
    // kiểu cụ thể khác: phương thức đó không gọi được
    silent(
        "other-args",
        "▢ B<T> { v: T }\n⊐ B<u8> { ƒ only_bytes(&self) → u8 ! ∅ { self.v } }\nƒ main() ! ∅ {\n b ≔ B { v: 1u64 }; x ≔ b.only_byte();\n}\n",
    );
}
