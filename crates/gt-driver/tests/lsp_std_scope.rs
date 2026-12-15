//! LSP BƯỚC 4 (FB-LSP4-01): gói `std` chỉ được đồng nạp vào lần kiểm của một tài liệu khi dự án của nó KHAI BÁO phụ thuộc `std` (`rig.toml`), đúng như `rig check`;
//! tệp lẻ (không có `rig.toml`) được kiểm như `gritc check <tệp>` — KHÔNG có `std`. Trước sửa, LSP luôn đồng nạp `std` ⇒ lỗi của `std` do chương trình người dùng kích hoạt
//! (vd E0703 đệ quy đa hình) lọt vào kết quả thành `E9901` "chẩn đoán CÓ THỂ THIẾU" mà `gritc check` không có (oracle chéo `lsp_oracle.rs`).
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};

struct Server {
    child: Child,
    out: BufReader<std::process::ChildStdout>,
}

impl Server {
    fn start() -> Server {
        let mut child = Command::new(env!("CARGO_BIN_EXE_gritc"))
            .arg("lsp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("chạy gritc lsp");
        let out = BufReader::new(child.stdout.take().expect("stdout"));
        let mut s = Server { child, out };
        s.send(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}));
        let _ = s.recv();
        s
    }
    fn send(&mut self, v: &Value) {
        let body = v.to_string();
        let w = self.child.stdin.as_mut().expect("stdin");
        write!(w, "Content-Length: {}\r\n\r\n{}", body.len(), body).expect("ghi");
        w.flush().expect("flush");
    }
    fn recv(&mut self) -> Value {
        let mut len = 0usize;
        loop {
            let mut l = String::new();
            assert!(
                self.out.read_line(&mut l).expect("đọc") > 0,
                "máy chủ đóng sớm"
            );
            let l = l.trim_end().to_string();
            if l.is_empty() {
                break;
            }
            if let Some(v) = l.strip_prefix("Content-Length:") {
                len = v.trim().parse().expect("độ dài");
            }
        }
        let mut buf = vec![0u8; len];
        self.out.read_exact(&mut buf).expect("thân");
        serde_json::from_slice(&buf).expect("JSON")
    }
    /// mã chẩn đoán (đã sắp) của tài liệu sau `didOpen`
    fn codes(&mut self, path: &Path, text: &str) -> Vec<String> {
        let uri = format!("file://{}", path.display());
        self.send(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"grit","version":1,"text":text}}}));
        let m = self.recv();
        assert_eq!(m["method"], "textDocument/publishDiagnostics", "{m}");
        let mut v: Vec<String> = m["params"]["diagnostics"]
            .as_array()
            .expect("mảng")
            .iter()
            .map(|d| d["code"].as_str().unwrap_or("").to_string())
            .collect();
        v.sort();
        v
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// đệ quy đa hình trong hàm generic chưa gọi: E0703 ở chương trình người dùng; có `std` trong đồ thị thì `std::<Bytes as Ord>::cmp` bị kéo vào chu trình bảo thủ (E0703 ở `std.gt`)
const POLY: &str = "ƒ f<T>(x: T) ! ∅ { f(Option::Some(x)) }\nƒ main() → u32 ! ∅ { 0u32 }\n";
const USES_STD: &str = "⇲ std::max;\nƒ main() → u32 ! ∅ { max(1u32, 2u32) }\n";

fn fresh(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("gt_lsp_std_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("mkdir");
    d
}

#[test]
fn loose_file_is_checked_without_std_like_gritc_check() {
    let d = fresh("loose");
    let mut s = Server::start();
    assert_eq!(s.codes(&d.join("main.gt"), POLY), ["E0703"]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn project_without_std_dependency_is_checked_without_std() {
    let d = fresh("nodep");
    std::fs::write(
        d.join("rig.toml"),
        "[package]\nname = \"p\"\nversion = \"0.1.0\"\n\n[dependencies]\n",
    )
    .expect("rig.toml");
    let mut s = Server::start();
    assert_eq!(s.codes(&d.join("main.gt"), POLY), ["E0703"]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn project_with_std_dependency_still_sees_std() {
    let d = fresh("withstd");
    std::fs::write(
        d.join("rig.toml"),
        "[package]\nname = \"p\"\nversion = \"0.1.0\"\n\n[dependencies]\nstd = { path = \"../std\" } # gói chuẩn\n",
    )
    .expect("rig.toml");
    let mut s = Server::start();
    assert_eq!(s.codes(&d.join("main.gt"), USES_STD), Vec::<String>::new());
    let _ = std::fs::remove_dir_all(&d);
}

/// Bảo vệ: tệp lẻ KHÔNG khai báo `std` mà dùng `⇲ std::…` phải báo lỗi (to, không im lặng), giống `gritc check`.
#[test]
fn loose_file_importing_std_reports_an_error_like_gritc_check() {
    let d = fresh("loose_import");
    let main = d.join("main.gt");
    std::fs::write(&main, USES_STD).expect("ghi");
    let out = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .arg("check")
        .arg(&main)
        .arg("--json")
        .output()
        .expect("gritc check");
    let j: Value = serde_json::from_slice(&out.stdout).expect("JSON");
    let mut want: Vec<String> = j["diagnostics"]
        .as_array()
        .expect("mảng")
        .iter()
        .map(|x| x["code"].as_str().unwrap_or("").to_string())
        .collect();
    want.sort();
    assert!(
        !want.is_empty(),
        "gritc check phải báo lỗi khi không có std: {j}"
    );
    let mut s = Server::start();
    assert_eq!(s.codes(&main, USES_STD), want);
    let _ = std::fs::remove_dir_all(&d);
}

/// `std` chỉ tính khi là KHOÁ phụ thuộc thật: dòng chú thích `# std = …` và khoá giống tên (`stdx = …`) không đồng nạp `std`.
#[test]
fn commented_or_look_alike_dependency_is_not_std() {
    let d = fresh("lookalike");
    std::fs::write(
        d.join("rig.toml"),
        "[package]\nname = \"p\"\nversion = \"0.1.0\"\n\n[dependencies]\n# std = { path = \"../std\" }\nstdx = { path = \"../stdx\" }\n",
    )
    .expect("rig.toml");
    let mut s = Server::start();
    assert_eq!(s.codes(&d.join("main.gt"), POLY), ["E0703"]);
    let _ = std::fs::remove_dir_all(&d);
}

/// `rig.toml` nằm ở thư mục TỔ TIÊN xa hơn thư mục của tệp vẫn là dự án của tệp (như `edition`).
#[test]
fn std_dependency_of_an_ancestor_project_is_found() {
    let d = fresh("ancestor");
    std::fs::write(
        d.join("rig.toml"),
        "[package]\nname = \"p\"\nversion = \"0.1.0\"\n\n[dependencies]\nstd = { path = \"../std\" }\n",
    )
    .expect("rig.toml");
    let sub = d.join("src");
    std::fs::create_dir_all(&sub).expect("mkdir");
    let mut s = Server::start();
    assert_eq!(
        s.codes(&sub.join("main.gt"), USES_STD),
        Vec::<String>::new()
    );
    let _ = std::fs::remove_dir_all(&d);
}
