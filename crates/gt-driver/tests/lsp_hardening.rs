//! LSP BƯỚC 1 (docs/LSP_DESIGN.md mục 5, Q-LSP3/Q-LSP4): cứng hoá chống sập của `gritc lsp`, kiểm qua pipe (E2E, chỉ quan sát khung ra).
//! JSON hỏng trong khung đúng ⇒ `-32700` (id null) rồi chạy tiếp; tham số vị trí sai ⇒ `-32602`; tệp lồng sâu / loạt sửa ⇒ máy chủ sống và publish đúng bản cuối.
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::process::{Command, Stdio};

fn frame(body: &[u8]) -> Vec<u8> {
    let mut v = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    v.extend_from_slice(body);
    v
}

fn parse_frames(mut out: &[u8]) -> Vec<Value> {
    let mut v = Vec::new();
    while !out.is_empty() {
        let s = std::str::from_utf8(out).unwrap_or_else(|_| panic!("đầu ra không phải UTF-8"));
        let (hdr, rest) = s
            .split_once("\r\n\r\n")
            .expect("thiếu dòng trống sau tiêu đề");
        let n: usize = hdr
            .strip_prefix("Content-Length: ")
            .expect("tiêu đề")
            .trim()
            .parse()
            .expect("độ dài");
        v.push(serde_json::from_slice(rest.as_bytes().get(..n).expect("thân")).expect("JSON ra"));
        out = rest.as_bytes().get(n..).expect("phần dư");
    }
    v
}

/// Chạy `gritc lsp`, ghi toàn bộ `input`, đóng stdin (EOF), đọc hết đầu ra; trả (khung ra, mã thoát).
fn run_lsp(input: &[u8]) -> (Vec<Value>, Option<i32>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("chạy gritc lsp");
    let mut stdin = child.stdin.take().expect("stdin");
    let data = input.to_vec();
    let t = std::thread::spawn(move || {
        let _ = stdin.write_all(&data);
        // thả stdin ⇒ EOF
    });
    let mut out = Vec::new();
    child
        .stdout
        .take()
        .expect("stdout")
        .read_to_end(&mut out)
        .expect("đọc");
    let _ = t.join();
    let st = child.wait().expect("chờ");
    (parse_frames(&out), st.code())
}

fn msg(v: &Value) -> Vec<u8> {
    frame(v.to_string().as_bytes())
}

fn init() -> Vec<u8> {
    msg(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}))
}

fn shutdown(id: u64) -> Vec<u8> {
    msg(&json!({"jsonrpc":"2.0","id":id,"method":"shutdown"}))
}

fn tmp_uri(tag: &str) -> (std::path::PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("gt-lsp-h-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tạo thư mục");
    let uri = format!("file://{}/main.gt", dir.display());
    (dir, uri)
}

/// Q-LSP3: khung đúng nhưng thân không phải JSON ⇒ `-32700` với `id: null`, máy chủ CHẠY TIẾP (trả lời `shutdown`, thoát mã 0).
#[test]
fn malformed_json_gets_32700_and_the_server_keeps_going() {
    let mut input = init();
    input.extend(frame(b"{ this is not json"));
    input.extend(shutdown(7));
    let (out, code) = run_lsp(&input);
    let err = out
        .iter()
        .find(|m| m["error"]["code"] == -32700)
        .unwrap_or_else(|| panic!("thiếu lỗi -32700: {out:?}"));
    assert!(err["id"].is_null(), "{err}");
    assert!(
        out.iter().any(|m| m["id"] == 7 && m["result"].is_null()),
        "shutdown sau JSON hỏng phải được trả lời: {out:?}"
    );
    assert_eq!(code, Some(0), "{out:?}");
}

/// `position` thiếu / âm / không phải số nguyên ⇒ `-32602` (không đoán 0:0 và trả kết quả).
#[test]
fn bad_position_params_get_32602_not_a_guess() {
    let (dir, uri) = tmp_uri("pos");
    let mut input = init();
    input.extend(msg(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"grit","version":1,"text":"ƒ main() → u32 ! ∅ { 1u32 }\n"}}})));
    let bad_positions = [
        json!({"line": -1, "character": 0}),
        json!({"line": 0, "character": -3}),
        json!({"line": "0", "character": 0}),
        json!({"line": 0.5, "character": 0}),
        json!({"line": 0}),
        Value::Null,
    ];
    let mut id = 10;
    for p in &bad_positions {
        for method in ["textDocument/hover", "textDocument/definition"] {
            id += 1;
            input.extend(msg(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":{"textDocument":{"uri":uri},"position":p}})));
        }
    }
    input.extend(shutdown(99));
    let (out, code) = run_lsp(&input);
    for i in 11..=id {
        let r = out
            .iter()
            .find(|m| m["id"] == i)
            .unwrap_or_else(|| panic!("không có phản hồi id {i}: {out:?}"));
        assert_eq!(r["error"]["code"], -32602, "id {i}: {r}");
    }
    assert!(out.iter().any(|m| m["id"] == 99), "{out:?}");
    assert_eq!(code, Some(0));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Tệp lồng sâu (dưới trần `MAX_DEPTH` của AST): `didOpen` + hover + definition tại chỗ sâu nhất ⇒ máy chủ KHÔNG sập: vẫn trả lời `shutdown`, thoát mã 0.
#[test]
fn deeply_nested_document_does_not_kill_the_server() {
    let (dir, uri) = tmp_uri("deep");
    for depth in [200usize, 250, 1000, 20000] {
        let src = format!(
            "ƒ main() → u32 ! ∅ {{ x ≔ 1u32; {}x{} }}\n",
            "{ ".repeat(depth),
            " }".repeat(depth)
        );
        let col =
            u32::try_from("ƒ main() → u32 ! ∅ { x ≔ 1u32; ".encode_utf16().count() + 2 * depth)
                .expect("cột");
        let mut input = init();
        input.extend(msg(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"grit","version":1,"text":src}}})));
        input.extend(msg(&json!({"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{"textDocument":{"uri":uri},"position":{"line":0,"character":col}}})));
        input.extend(msg(&json!({"jsonrpc":"2.0","id":3,"method":"textDocument/definition","params":{"textDocument":{"uri":uri},"position":{"line":0,"character":col}}})));
        input.extend(msg(&json!({"jsonrpc":"2.0","id":4,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":uri}}})));
        input.extend(shutdown(5));
        let (out, code) = run_lsp(&input);
        for id in [2, 3, 4, 5] {
            assert!(
                out.iter().any(|m| m["id"] == id),
                "độ sâu {depth}: thiếu phản hồi id {id} (máy chủ sập? mã {code:?}): {} khung",
                out.len()
            );
        }
        // tài liệu đã mở phải có ít nhất MỘT publish và KHÔNG được là `[]` im lặng khi quá sâu
        let p = out
            .iter()
            .find(|m| m["method"] == "textDocument/publishDiagnostics")
            .unwrap_or_else(|| panic!("độ sâu {depth}: không có publishDiagnostics"));
        if depth >= 1000 {
            assert!(
                !p["params"]["diagnostics"]
                    .as_array()
                    .expect("mảng")
                    .is_empty(),
                "độ sâu {depth}: tệp không kiểm được mà publish [] (sạch giả): {p}"
            );
        }
        assert_eq!(code, Some(0), "độ sâu {depth}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 50 `didChange` liên tiếp (gộp sửa): publish CUỐI CÙNG phải khớp bản cuối (E0301 ở bản cuối sai kiểu), không phải một bản cũ.
#[test]
fn fifty_rapid_changes_end_with_the_diagnostics_of_the_last_text() {
    let (dir, uri) = tmp_uri("burst");
    let good = "ƒ main() → u32 ! ∅ { 1u32 }\n";
    let bad = "ƒ main() → u32 ! ∅ { true }\n";
    let mut input = init();
    input.extend(msg(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"grit","version":1,"text":good}}})));
    for v in 2..=51 {
        // bản lẻ SAI, bản chẵn ĐÚNG, bản cuối (51) SAI
        let t = if v % 2 == 1 { bad } else { good };
        input.extend(msg(&json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":v},"contentChanges":[{"text":t}]}})));
    }
    input.extend(shutdown(9));
    let (out, code) = run_lsp(&input);
    let last = out
        .iter()
        .rfind(|m| m["method"] == "textDocument/publishDiagnostics")
        .unwrap_or_else(|| panic!("không có publish: {out:?}"));
    assert!(
        last["params"]["diagnostics"]
            .as_array()
            .expect("mảng")
            .iter()
            .any(|d| d["code"] == "E0301"),
        "publish cuối không phải của bản cuối (sai kiểu): {last}"
    );
    assert_eq!(code, Some(0));
    let _ = std::fs::remove_dir_all(&dir);
}

/// FB-LSPX-6: tệp nguồn là liên kết tượng trưng tới tệp thường ⇒ LSP kiểm như `gritc check` (không báo E9901 cho cả thư mục).
#[cfg(unix)]
#[test]
fn symlinked_source_files_are_read_like_gritc_check() {
    let (dir, uri) = tmp_uri("symlink");
    let real = dir.join("helper.txt");
    std::fs::write(&real, "◈ ƒ two() → u32 ! ∅ { 2u32 }\n").expect("ghi tệp");
    std::os::unix::fs::symlink(&real, dir.join("helper.gt")).expect("liên kết");
    let mut input = init();
    input.extend(msg(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"grit","version":1,"text":"⇲ helper::two;\nƒ main() → u32 ! ∅ { two() }\n"}}})));
    input.extend(shutdown(9));
    let (out, code) = run_lsp(&input);
    let _ = std::fs::remove_dir_all(&dir);
    let last = out
        .iter()
        .rfind(|m| m["method"] == "textDocument/publishDiagnostics" && m["params"]["uri"] == uri)
        .unwrap_or_else(|| panic!("không có chẩn đoán: {out:?}"));
    assert_eq!(last["params"]["diagnostics"], json!([]), "{last}");
    assert_eq!(code, Some(0));
}
