//! Tệp viết dở chỉ báo lỗi gốc: phần còn lại của item hỏng không sinh thêm "mong đợi item" cho từng câu lệnh,
//! và phương thức còn lại của `⊐` hỏng không báo thêm lỗi về `self`.
use std::process::Command;

fn errors(name: &str, src: &str) -> Vec<String> {
    let dir = std::env::temp_dir().join(format!("gt-cascade-{}-{name}", std::process::id()));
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
    let text = [out.stdout, out.stderr].concat();
    String::from_utf8_lossy(&text)
        .lines()
        .filter(|l| l.starts_with("error["))
        .map(str::to_string)
        .collect()
}

#[test]
fn a_missing_opening_brace_reports_one_error() {
    let e = errors(
        "brace",
        "ƒ main() → u64 ! ∅\n  a ≔ 1u64;\n  b ≔ a;\n  c ≔ b;\n  c\n}\n",
    );
    assert_eq!(e.len(), 1, "{e:?}");
    assert!(e[0].contains("mong đợi `{`"), "{e:?}");
}

#[test]
fn a_broken_method_does_not_report_self_for_the_others() {
    let e = errors(
        "impl",
        "▢ S { v: i32 }\n⊐ S {\n  ƒ a(&self) i32 ! ∅ { self.v }\n  ƒ b(&self) → i32 ! ∅ { self.v }\n}\nƒ main() ! ∅ { }\n",
    );
    assert_eq!(e.len(), 1, "{e:?}");
}

#[test]
fn errors_in_two_separate_items_are_both_reported() {
    let e = errors(
        "two",
        "ƒ a() ! ∅ { x ≔ ; }\nƒ b() ! ∅ { y ≔ ; }\nƒ main() ! ∅ { }\n",
    );
    assert_eq!(e.len(), 2, "{e:?}");
}

#[test]
fn self_outside_an_impl_is_still_reported() {
    let e = errors("self", "ƒ a(&self) ! ∅ { }\nƒ main() ! ∅ { }\n");
    assert!(e.iter().any(|l| l.contains("`self`")), "{e:?}");
}

#[test]
fn a_missing_closing_brace_points_at_the_unclosed_one() {
    let dir = std::env::temp_dir().join(format!("gt-cascade-{}-unclosed", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tạo thư mục");
    let file = dir.join("main.gt");
    std::fs::write(&file, "ƒ main() → u64 ! ∅ {\n  1u64\n").expect("ghi tệp");
    let out = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .arg("check")
        .arg(&file)
        .output()
        .expect("chạy gritc");
    let _ = std::fs::remove_dir_all(&dir);
    let text = String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned();
    assert!(text.contains("`{` này chưa có `}` đóng"), "{text}");
    assert!(
        text.contains("main.gt:1:20") || text.contains("1 |"),
        "{text}"
    );
}
