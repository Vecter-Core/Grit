//! Đầu vào dị dạng hoặc cực đoan: `gritc check` phải trả phán quyết trong thời gian hữu hạn.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Chạy `gritc check` trên `src`; `None` nếu quá `limit`.
fn check_within(name: &str, src: &str, limit: Duration) -> Option<i32> {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join(format!("robust_{name}.gt"));
    std::fs::write(&path, src).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .args(["check", path.to_str().unwrap(), "--edition=2"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return Some(status.code().unwrap_or(-1));
        }
        if start.elapsed() > limit {
            child.kill().unwrap();
            child.wait().unwrap();
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_deeply_nested_generic_type_is_checked_quickly() {
    let n = 60;
    let src = format!(
        "ƒ f(x: {}u64{}) ! ∅ {{ }}\nƒ main() ! ∅ {{ }}\n",
        "Option<".repeat(n),
        ">".repeat(n)
    );
    assert_eq!(
        check_within("nested_option", &src, Duration::from_secs(30)),
        Some(0)
    );
}

/// `P<P<…<leaf>…>>`: 40 kiểu phân biệt nhưng 2^40 đường đi qua trường. Kèm một `Drop` để drop glue được dựng.
fn doubled(leaf: &str) -> String {
    let n = 40;
    format!(
        "▢ P<T> {{ a: T, b: T }}\n▢ D {{ v: u64 }}\n⊐ Drop for D {{ ƒ drop(&!self) ! ∅ {{ }} }}\n\
         ƒ f(x: {}{leaf}{}) ! ∅ {{ }}\nƒ main() ! ∅ {{ }}\n",
        "P<".repeat(n),
        ">".repeat(n)
    )
}

#[test]
fn a_type_with_exponentially_many_plain_fields_is_checked_quickly() {
    assert_eq!(
        check_within("plain_fields", &doubled("u64"), Duration::from_secs(5)),
        Some(0)
    );
}

#[test]
fn drop_glue_too_large_to_build_is_rejected_instead_of_exhausting_memory() {
    assert_eq!(
        check_within("huge_glue", &doubled("D"), Duration::from_secs(5)),
        Some(1)
    );
}

#[test]
fn a_secret_of_an_exponentially_wide_type_is_checked_quickly() {
    let n = 40;
    let src = format!(
        "▢ P<T> {{ a: T, b: T }}\n▢ D {{ v: u64 }}\n⊐ Drop for D {{ ƒ drop(&!self) ! ∅ {{ }} }}\n\
         ƒ f(s: Secret<{}u64{}>) ! ∅ {{ }}\nƒ main() ! ∅ {{ }}\n",
        "P<".repeat(n),
        ">".repeat(n)
    );
    assert_eq!(
        check_within("secret_wide", &src, Duration::from_secs(5)),
        Some(0)
    );
}
