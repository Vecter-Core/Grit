//! FB-LONECR-1: `\r` lẻ là E1202 (semantics §15), kể cả khi đứng ngay trước CRLF (`\r\r\n`).
//! `check`/`fmt` từng đổi CRLF thành LF trước khi lex, biến `\r\r\n` thành `\r\n` và nhận tệp.
use std::process::Command;

fn run(cmd: &str, name: &str, src: &str) -> (Option<i32>, String) {
    let dir = std::env::temp_dir().join(format!("gt-lonecr-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tạo thư mục");
    let file = dir.join("main.gt");
    std::fs::write(&file, src).expect("ghi tệp");
    let out = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .arg(cmd)
        .arg(&file)
        .output()
        .expect("chạy gritc");
    let after = std::fs::read_to_string(&file).expect("đọc lại");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(cmd != "fmt" || out.status.success() || after == src);
    let text = [out.stdout, out.stderr].concat();
    (
        out.status.code(),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

#[test]
fn lone_cr_before_crlf_is_rejected() {
    for cmd in ["check", "fmt"] {
        let (code, out) = run(cmd, cmd, "ƒ main() → u64 ! ∅ {\r\r\n    1u64\r\n}\r\n");
        assert_ne!(code, Some(0), "{cmd}: {out}");
        assert!(out.contains("E1202") || cmd == "fmt", "{cmd}: {out}");
    }
}

#[test]
fn crlf_is_still_one_newline() {
    let (code, out) = run("check", "crlf", "ƒ main() → u64 ! ∅ {\r\n    1u64\r\n}\r\n");
    assert_eq!(code, Some(0), "{out}");
}
