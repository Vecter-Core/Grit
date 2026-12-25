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
