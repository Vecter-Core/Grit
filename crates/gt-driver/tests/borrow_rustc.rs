//! Đối chiếu bộ kiểm mượn với rustc trên chương trình ngẫu nhiên (`tools/borrow_rustc_diff.py`, ADR-023 §15–§16): Grit không được nhận
//! chương trình mà rustc bác vì mượn, chuyển sở hữu hay thời gian sống.
use std::process::Command;

#[test]
fn borrowck_accepts_nothing_that_rustc_rejects() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let python = if cfg!(windows) { "python" } else { "python3" };
    let out = Command::new(python)
        .arg(format!("{root}/tools/borrow_rustc_diff.py"))
        .args([env!("CARGO_BIN_EXE_gritc"), "800", "3"])
        .env("PYTHONUTF8", "1")
        .output()
        .expect("chạy được python");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // hai bên phải cùng nhận và cùng bác đủ nhiều, nếu không phép so không nói gì
    let count = |key: &str| -> u32 {
        let at = text.split(key).nth(1).unwrap_or("");
        at.chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .unwrap_or(0)
    };
    assert!(count("('nhận', 'nhận')") >= 250, "{text}");
    assert!(count("('bác', 'bác')") >= 150, "{text}");
}
