//! Seed 1.0 S6: `gritc lsp` nói LSP thật qua stdio — khởi tạo, chẩn đoán đúng mã và vị trí (UTF-16), xoá chẩn đoán khi sửa, định dạng, lỗi cho phương thức lạ, thoát sạch.
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};

struct Server {
    child: std::process::Child,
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
        Server { child, out }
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
    fn open(&mut self, uri: &str, text: &str) -> Value {
        self.send(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"grit","version":1,"text":text}}}));
        self.recv()
    }
}

#[test]
fn lsp_session_diagnostics_formatting_and_exit() {
    let mut s = Server::start();
    s.send(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}));
    let init = s.recv();
    assert_eq!(init["id"], 1);
    assert_eq!(
        init["result"]["capabilities"]["documentFormattingProvider"],
        true
    );
    assert_eq!(init["result"]["capabilities"]["textDocumentSync"], 1);
    s.send(&json!({"jsonrpc":"2.0","method":"initialized","params":{}}));

    let dir = std::env::temp_dir().join(format!("gt-lsp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tạo thư mục");
    let uri = format!("file://{}/main.gt", dir.display());

    // chương trình SAI kiểu; ký tự ngoài BMP (😀 = 2 đơn vị UTF-16, 4 byte UTF-8) nằm TRƯỚC lỗi trên CÙNG dòng ⇒ cột phải tính theo UTF-16
    let bad = "// chú thích\nƒ main() → u32 ! ∅ { s ≔ \"😀\"; true }\n";
    let p = s.open(&uri, bad);
    assert_eq!(p["method"], "textDocument/publishDiagnostics");
    assert_eq!(p["params"]["uri"], uri.as_str());
    let d = p["params"]["diagnostics"].as_array().expect("mảng");
    assert!(!d.is_empty(), "{p}");
    let e = d
        .iter()
        .find(|x| x["code"] == "E0301")
        .unwrap_or_else(|| panic!("thiếu E0301: {p}"));
    assert_eq!(e["severity"], 1);
    assert_eq!(e["source"], "gritc");
    assert_eq!(e["range"]["start"]["line"], 1, "{p}");
    let col_true = "ƒ main() → u32 ! ∅ { s ≔ \"😀\"; ".encode_utf16().count();
    assert_eq!(e["range"]["start"]["character"], col_true, "{p}");

    // sửa đúng ⇒ chẩn đoán rỗng
    s.send(&json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":"ƒ main() → u32 ! ∅ { 1u32 }\n"}]}}));
    let p = s.recv();
    assert!(
        p["params"]["diagnostics"]
            .as_array()
            .expect("mảng")
            .iter()
            .all(|x| x["severity"] != 1),
        "{p}"
    );

    // định dạng: mã lộn xộn ⇒ một TextEdit toàn văn bằng đầu ra gt-fmt
    s.send(&json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":3},"contentChanges":[{"text":"ƒ   main()  →  u32 ! ∅ {   1u32   }\n"}]}}));
    let _ = s.recv();
    s.send(&json!({"jsonrpc":"2.0","id":2,"method":"textDocument/formatting","params":{"textDocument":{"uri":uri},"options":{"tabSize":2,"insertSpaces":true}}}));
    let f = s.recv();
    assert_eq!(f["id"], 2);
    let edits = f["result"].as_array().expect("danh sách sửa");
    assert_eq!(edits.len(), 1);
    assert!(
        edits[0]["newText"]
            .as_str()
            .expect("văn bản")
            .contains("ƒ main() → u32 ! ∅ { 1u32 }"),
        "{f}"
    );

    // cú pháp sai ⇒ không định dạng (null), không làm hỏng
    s.send(&json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":4},"contentChanges":[{"text":"ƒ main( {\n"}]}}));
    let p = s.recv();
    assert_eq!(p["params"]["diagnostics"][0]["code"], "E0101", "{p}");
    s.send(&json!({"jsonrpc":"2.0","id":3,"method":"textDocument/formatting","params":{"textDocument":{"uri":uri},"options":{}}}));
    assert!(s.recv()["result"].is_null());

    // phương thức lạ có id ⇒ lỗi -32601; đóng tài liệu ⇒ xoá chẩn đoán
    s.send(&json!({"jsonrpc":"2.0","id":4,"method":"textDocument/completion","params":{}}));
    assert_eq!(s.recv()["error"]["code"], -32601);
    s.send(&json!({"jsonrpc":"2.0","method":"textDocument/didClose","params":{"textDocument":{"uri":uri}}}));
    assert!(
        s.recv()["params"]["diagnostics"]
            .as_array()
            .expect("mảng")
            .is_empty()
    );

    // tắt sạch: shutdown rồi exit ⇒ mã 0
    s.send(&json!({"jsonrpc":"2.0","id":5,"method":"shutdown"}));
    assert!(s.recv()["result"].is_null());
    s.send(&json!({"jsonrpc":"2.0","method":"exit"}));
    let st = s.child.wait().expect("chờ");
    assert_eq!(st.code(), Some(0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn exit_without_shutdown_is_nonzero() {
    let mut s = Server::start();
    s.send(&json!({"jsonrpc":"2.0","method":"exit"}));
    assert_eq!(s.child.wait().expect("chờ").code(), Some(1));
}

/// M13 (P3.b): hover trên chẩn đoán = thông điệp + `gritc explain`; định nghĩa cấp item; ký hiệu tài liệu; và LSP KHÔNG đổi phán quyết:
/// tập MÃ chẩn đoán LSP == tập mã của `gritc check --json` trên cùng tệp (LSP chỉ hiển thị).
#[test]
fn lsp_hover_definition_symbols_and_it_never_changes_the_verdict() {
    let dir = std::env::temp_dir().join(format!("gt-lsp2-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tạo thư mục");
    // `helper` định nghĩa ở dòng 0; `main` gọi `helper` ở dòng 1 và có lỗi kiểu (trả bool cho u32)
    let src = "ƒ helper() → u32 ! ∅ { 1u32 }
ƒ main() → u32 ! ∅ { x ≔ helper(); true }
";
    let path = dir.join("main.gt");
    std::fs::write(&path, src).expect("ghi");
    let uri = format!("file://{}/main.gt", dir.display());
    let mut s = Server::start();
    s.send(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}));
    let init = s.recv();
    for k in [
        "hoverProvider",
        "definitionProvider",
        "documentSymbolProvider",
    ] {
        assert_eq!(init["result"]["capabilities"][k], true, "{k}");
    }
    let p = s.open(&uri, src);
    let lsp_codes: std::collections::BTreeSet<String> = p["params"]["diagnostics"]
        .as_array()
        .expect("mảng")
        .iter()
        .map(|d| d["code"].as_str().expect("mã").to_string())
        .collect();
    // phán quyết gốc từ CLI
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_gritc"))
        .args(["check", "--json"])
        .arg(&path)
        .output()
        .expect("chạy gritc");
    let v: Value = serde_json::from_slice(&o.stdout).expect("JSON của gritc check");
    let cli_codes: std::collections::BTreeSet<String> = v["diagnostics"]
        .as_array()
        .expect("mảng")
        .iter()
        .map(|d| d["code"].as_str().expect("mã").to_string())
        .collect();
    assert_eq!(lsp_codes, cli_codes, "LSP và gritc check phải cùng tập mã");
    assert!(lsp_codes.contains("E0301"), "{lsp_codes:?}");

    // hover tại đầu chẩn đoán E0301 ⇒ markdown có mã và nội dung explain
    let e = p["params"]["diagnostics"]
        .as_array()
        .expect("mảng")
        .iter()
        .find(|d| d["code"] == "E0301")
        .expect("E0301")
        .clone();
    let (hl, hc) = (
        e["range"]["start"]["line"].clone(),
        e["range"]["start"]["character"].clone(),
    );
    s.send(&json!({"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{"textDocument":{"uri":uri},"position":{"line":hl,"character":hc}}}));
    let h = s.recv();
    let md = h["result"]["contents"]["value"].as_str().expect("markdown");
    assert!(md.contains("E0301"), "{h}");
    assert!(md.len() > 80, "thiếu nội dung explain: {h}");
    // hover ở vị trí không có chẩn đoán ⇒ null
    s.send(&json!({"jsonrpc":"2.0","id":3,"method":"textDocument/hover","params":{"textDocument":{"uri":uri},"position":{"line":0,"character":0}}}));
    assert!(s.recv()["result"].is_null());

    // định nghĩa: `helper` ở dòng 1 (gọi) ⇒ dòng 0
    let call_col = "ƒ main() → u32 ! ∅ { x ≔ ".encode_utf16().count() + 2;
    s.send(&json!({"jsonrpc":"2.0","id":4,"method":"textDocument/definition","params":{"textDocument":{"uri":uri},"position":{"line":1,"character":call_col}}}));
    let d = s.recv();
    let locs = d["result"].as_array().unwrap_or_else(|| panic!("{d}"));
    assert_eq!(locs.len(), 1, "{d}");
    assert_eq!(locs[0]["uri"], uri.as_str());
    assert_eq!(locs[0]["range"]["start"]["line"], 0);
    // định danh không phải item ⇒ null
    s.send(&json!({"jsonrpc":"2.0","id":5,"method":"textDocument/definition","params":{"textDocument":{"uri":uri},"position":{"line":1,"character":0}}}));
    assert!(s.recv()["result"].is_null());

    // ký hiệu tài liệu: helper, main
    s.send(&json!({"jsonrpc":"2.0","id":6,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":uri}}}));
    let sy = s.recv();
    let names: Vec<&str> = sy["result"]
        .as_array()
        .expect("mảng")
        .iter()
        .map(|x| x["name"].as_str().expect("tên"))
        .collect();
    assert!(names.contains(&"helper") && names.contains(&"main"), "{sy}");

    s.send(&json!({"jsonrpc":"2.0","id":7,"method":"shutdown"}));
    let _ = s.recv();
    s.send(&json!({"jsonrpc":"2.0","method":"exit"}));
    let _ = s.child.wait();
    let _ = std::fs::remove_dir_all(&dir);
}

/// P3.b: bản kê khai `editors/vscode` hợp lệ BẰNG MÁY (JSON đúng, mọi tệp được tham chiếu tồn tại, sự kiện kích hoạt khớp ngôn ngữ). CHƯA THỬ trong VS Code thật.
#[test]
fn vscode_manifest_is_valid_and_references_existing_files() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../editors/vscode");
    let pkg: Value =
        serde_json::from_slice(&std::fs::read(root.join("package.json")).expect("đọc"))
            .expect("JSON hợp lệ");
    assert_eq!(pkg["contributes"]["languages"][0]["id"], "grit");
    assert_eq!(pkg["activationEvents"][0], "onLanguage:grit");
    for rel in [
        pkg["main"].as_str().expect("main"),
        pkg["contributes"]["languages"][0]["configuration"]
            .as_str()
            .expect("configuration"),
        pkg["contributes"]["grammars"][0]["path"]
            .as_str()
            .expect("grammar"),
    ] {
        assert!(root.join(rel).is_file(), "thiếu {rel}");
    }
    for rel in [
        "language-configuration.json",
        "syntaxes/grit.tmLanguage.json",
    ] {
        serde_json::from_slice::<Value>(&std::fs::read(root.join(rel)).expect("đọc"))
            .unwrap_or_else(|e| panic!("{rel}: {e}"));
    }
}

/// FB-G2-05/06 (Gemini R2): tên tệp trùng biến của `std` (`a.gt`) không được làm IDE báo "0 lỗi"; tên không phải định danh (`my-app.gt`) không được E9901;
/// `rig.toml` có `edition = 2` ⇒ cú pháp edition 2 (`?`) không bị E0101 giả.
#[test]
fn lsp_file_names_and_edition_do_not_hide_diagnostics() {
    let base = std::env::temp_dir().join(format!("gt_lsp_names_{}", std::process::id()));
    let mut s = Server::start();
    s.send(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}));
    let _ = s.recv();
    let bad = "ƒ main() → u32 ! ∅ { x: u32 ≔ true; 0u32 }\n";
    let diag_codes = |v: &Value| -> Vec<String> {
        v["params"]["diagnostics"]
            .as_array()
            .expect("mảng")
            .iter()
            .map(|d| d["code"].as_str().unwrap_or("").to_string())
            .collect()
    };
    for name in ["a.gt", "my-app.gt", "123.gt"] {
        let dir = base.join(name.replace('.', "_"));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let uri = format!("file://{}", dir.join(name).display());
        let codes = diag_codes(&s.open(&uri, bad));
        assert!(!codes.is_empty(), "{name}: IDE báo 0 lỗi trên mã sai");
        assert!(
            !codes.iter().any(|c| c == "E9901") || name == "a.gt",
            "{name}: E9901 (BadModuleName?): {codes:?}"
        );
        if name != "a.gt" {
            assert!(
                codes.iter().any(|c| c == "E0301"),
                "{name}: thiếu E0301: {codes:?}"
            );
        }
    }
    let dir = base.join("ed2");
    std::fs::create_dir_all(&dir).expect("mkdir");
    std::fs::write(
        dir.join("rig.toml"),
        "[package]\nname = \"ed2\"\nversion = \"0.1.0\"\nedition = 2\n",
    )
    .expect("rig.toml");
    let uri = format!("file://{}", dir.join("p.gt").display());
    let codes = diag_codes(&s.open(
        &uri,
        "ƒ f(x: u32) → u32 ! ∅ { x }\nƒ main() → u32 ! ∅ { 0u32 }\n",
    ));
    assert!(
        codes.iter().all(|c| c != "E0101"),
        "edition 2 bị E0101: {codes:?}"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// Kiểm kê GĐ1 (M13, 2026-12-01): hover trên biến/chỗ khai báo biến cục bộ = KIỂU do M4 suy; định nghĩa của biến CỤC BỘ = ident khai
/// báo (tham số, `≔`), không phải item trùng tên; vị trí không phải định danh vẫn `null`. LSP chỉ hiển thị (không thêm lỗi E).
#[test]
fn lsp_hover_shows_local_types_and_definition_finds_local_declarations() {
    let dir = std::env::temp_dir().join(format!("gt-lsp3-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tạo thư mục");
    let l0 = "ƒ add(a: u32, b: u32) → u32 ! ∅ { s ≔ a + b; t ≔ s; t }";
    let l1 = "▢ P { v: i64 }";
    let l2 = "ƒ main() → u32 ! ∅ { p ≔ P { v: 1i64 }; q ≔ p; add(1u32, 2u32) }";
    let src = format!("{l0}\n{l1}\n{l2}\n");
    let path = dir.join("main.gt");
    std::fs::write(&path, &src).expect("ghi");
    let uri = format!("file://{}/main.gt", dir.display());
    let col = |line: &str, pat: &str, k: usize| -> usize {
        let b = line.match_indices(pat).nth(k).expect("mẫu").0;
        line[..b].encode_utf16().count()
    };
    let mut s = Server::start();
    s.send(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}));
    let _ = s.recv();
    let p = s.open(&uri, &src);
    // chỉ cấm LỖI (E…); ghi chú N… (vd N0601 cho `a + b`) vẫn được phép
    assert!(
        !p["params"]["diagnostics"]
            .as_array()
            .expect("mảng")
            .iter()
            .any(|d| d["code"].as_str().is_some_and(|c| c.starts_with('E'))),
        "{p}"
    );
    let mut id = 10;
    let mut ask = |s: &mut Server, method: &str, line: usize, ch: usize| -> Value {
        id += 1;
        s.send(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":{"textDocument":{"uri":uri},"position":{"line":line,"character":ch}}}));
        s.recv()["result"].clone()
    };
    // hover: `s` dùng ở `t ≔ s` (biểu thức), `b` tham số (khai báo), `q` (khai báo, kiểu struct người dùng)
    let h = ask(&mut s, "textDocument/hover", 0, col(l0, "s;", 0));
    let md = h["contents"]["value"]
        .as_str()
        .unwrap_or_else(|| panic!("{h}"));
    assert!(md.contains("`s`") && md.contains("u32"), "{md}");
    let h = ask(&mut s, "textDocument/hover", 0, col(l0, "b:", 0));
    let md = h["contents"]["value"]
        .as_str()
        .unwrap_or_else(|| panic!("{h}"));
    assert!(md.contains("`b`") && md.contains("u32"), "{md}");
    let h = ask(&mut s, "textDocument/hover", 2, col(l2, "q ≔", 0));
    let md = h["contents"]["value"]
        .as_str()
        .unwrap_or_else(|| panic!("{h}"));
    assert!(md.contains("`q`") && md.contains('P'), "{md}");
    // không phải định danh ⇒ null
    assert!(ask(&mut s, "textDocument/hover", 0, 0).is_null());
    // định nghĩa: `s` ở `t ≔ s` ⇒ ident `s` của `s ≔`; `t` ở đuôi ⇒ `t ≔`; `p` ở `q ≔ p` ⇒ `p ≔`; tham số `a` ở `a + b` ⇒ tham số
    for (line, text, use_pat, k, decl_pat) in [
        (0usize, l0, "s;", 0usize, "s ≔"),
        (0, l0, "t }", 0, "t ≔"),
        (2, l2, "p;", 0, "p ≔"),
        (0, l0, "a + b", 0, "a:"),
    ] {
        let d = ask(
            &mut s,
            "textDocument/definition",
            line,
            col(text, use_pat, k),
        );
        let locs = d.as_array().unwrap_or_else(|| panic!("{use_pat}: {d}"));
        assert_eq!(locs.len(), 1, "{use_pat}: {d}");
        assert_eq!(locs[0]["uri"], uri.as_str());
        assert_eq!(locs[0]["range"]["start"]["line"], line, "{use_pat}: {d}");
        assert_eq!(
            locs[0]["range"]["start"]["character"],
            col(text, decl_pat, 0),
            "{use_pat}: {d}"
        );
    }
    s.send(&json!({"jsonrpc":"2.0","id":99,"method":"shutdown"}));
    let _ = s.recv();
    s.send(&json!({"jsonrpc":"2.0","method":"exit"}));
    let _ = s.child.wait();
    let _ = std::fs::remove_dir_all(&dir);
}

/// V3-37: `Content-Length` khổng lồ KHÔNG được làm máy chủ cấp phát/abort (SIGABRT): phải đóng với mã 1 (lỗi khung), tiến trình thoát có mã.
#[test]
fn lsp_rejects_absurd_content_length_without_crashing() {
    let mut s = Server::start();
    {
        let w = s.child.stdin.as_mut().expect("stdin");
        write!(w, "Content-Length: 99999999999999\r\n\r\n").expect("ghi");
        w.flush().expect("flush");
    }
    let st = s.child.wait().expect("chờ");
    assert_eq!(
        st.code(),
        Some(1),
        "phải thoát có mã 1, không phải tín hiệu: {st:?}"
    );
}
