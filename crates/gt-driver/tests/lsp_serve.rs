//! LSP BƯỚC 1: `gt_driver::lsp::serve(reader, writer, &Host)` với checker TIÊM (chậm / panic / đếm) — hành vi quan sát qua khung ra:
//! ngân sách `T_CHECK` ⇒ `E9901` (KHÔNG BAO GIỜ `[]` cho bản chưa kiểm xong), panic ⇒ `E9901` và máy chủ sống, gộp sửa, `MAX_DOCS`, tổng byte.
use gt_diag::Level;
use gt_driver::lsp::{Host, RawDiag, serve};
use serde_json::{Value, json};
use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn frame(v: &Value) -> Vec<u8> {
    let b = v.to_string();
    let mut o = format!("Content-Length: {}\r\n\r\n", b.len()).into_bytes();
    o.extend_from_slice(b.as_bytes());
    o
}

fn parse_frames(out: &[u8]) -> Vec<Value> {
    let mut v = Vec::new();
    let mut rest = out;
    while !rest.is_empty() {
        let s = std::str::from_utf8(rest).expect("UTF-8");
        let (hdr, body) = s.split_once("\r\n\r\n").expect("khung");
        let n: usize = hdr
            .strip_prefix("Content-Length: ")
            .expect("tiêu đề")
            .parse()
            .expect("độ dài");
        v.push(serde_json::from_slice(&body.as_bytes()[..n]).expect("JSON"));
        rest = &body.as_bytes()[n..];
    }
    v
}

fn open(uri: &str, text: &str) -> Vec<u8> {
    frame(
        &json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"grit","version":1,"text":text}}}),
    )
}

fn change(uri: &str, v: u32, text: &str) -> Vec<u8> {
    frame(
        &json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":v},"contentChanges":[{"text":text}]}}),
    )
}

fn init() -> Vec<u8> {
    frame(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}))
}

fn shutdown() -> Vec<u8> {
    frame(&json!({"jsonrpc":"2.0","id":99,"method":"shutdown"}))
}

fn run(input: Vec<u8>, host: &Host) -> (Vec<Value>, i32) {
    let mut out: Vec<u8> = Vec::new();
    let code = serve(Cursor::new(input), &mut out, host);
    (parse_frames(&out), code)
}

fn publishes<'a>(out: &'a [Value], uri: &str) -> Vec<&'a Value> {
    out.iter()
        .filter(|m| m["method"] == "textDocument/publishDiagnostics" && m["params"]["uri"] == uri)
        .collect()
}

fn marker(me: &str, text: &str) -> Vec<RawDiag> {
    let _ = me;
    vec![(
        0,
        0,
        Level::Warn,
        "W0000".to_string(),
        format!("checked:{text}"),
    )]
}

/// Checker chậm hơn `T_CHECK` ⇒ publish `E9901` "chưa kiểm xong"; KHÔNG BAO GIỜ một publish rỗng cho tài liệu này.
#[test]
fn slow_checker_yields_e9901_never_an_empty_publish() {
    let host = Host::new(
        |me, inputs, _| {
            std::thread::sleep(Duration::from_millis(1500));
            marker(me, inputs.first().map_or("", |i| i.text.as_str()))
        },
        Duration::from_millis(150),
    );
    let uri = "file:///tmp/gt-slow/main.gt";
    let mut input = init();
    input.extend(open(uri, "ƒ main() → u32 ! ∅ { 1u32 }\n"));
    input.extend(shutdown());
    let (out, code) = run(input, &host);
    let ps = publishes(&out, uri);
    assert!(!ps.is_empty(), "{out:?}");
    for p in &ps {
        let d = p["params"]["diagnostics"].as_array().expect("mảng");
        assert!(!d.is_empty(), "publish rỗng cho bản chưa kiểm xong: {p}");
        assert!(
            d.iter().any(|x| x["code"] == "E9901" && x["severity"] == 1),
            "{p}"
        );
    }
    assert_eq!(code, 0);
}

/// Checker panic ⇒ `E9901`, máy chủ vẫn sống (trả lời `shutdown`, mã 0).
#[test]
fn panicking_checker_yields_e9901_and_the_server_survives() {
    let host = Host::new(
        |_, _, _| -> Vec<RawDiag> { panic!("checker cố tình sập") },
        Duration::from_secs(10),
    );
    let uri = "file:///tmp/gt-panic/main.gt";
    let mut input = init();
    input.extend(open(uri, "ƒ main() → u32 ! ∅ { 1u32 }\n"));
    input.extend(shutdown());
    let (out, code) = run(input, &host);
    let ps = publishes(&out, uri);
    assert!(
        ps.iter().any(|p| p["params"]["diagnostics"]
            .as_array()
            .expect("mảng")
            .iter()
            .any(|x| x["code"] == "E9901")),
        "{out:?}"
    );
    assert!(out.iter().any(|m| m["id"] == 99), "{out:?}");
    assert_eq!(code, 0);
}

/// Gộp sửa: 50 `didChange` liên tiếp với checker chậm 40 ms ⇒ ít lần kiểm hơn 51 và publish CUỐI là của bản cuối.
#[test]
fn rapid_changes_are_coalesced_and_the_last_publish_is_for_the_last_text() {
    let calls = Arc::new(AtomicUsize::new(0));
    let c2 = Arc::clone(&calls);
    let host = Host::new(
        move |me, inputs, _| {
            c2.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(40));
            marker(me, inputs.first().map_or("", |i| i.text.as_str()))
        },
        Duration::from_secs(10),
    );
    let uri = "file:///tmp/gt-burst/main.gt";
    let mut input = init();
    input.extend(open(uri, "v1"));
    for v in 2..=51u32 {
        input.extend(change(uri, v, &format!("v{v}")));
    }
    input.extend(shutdown());
    let (out, code) = run(input, &host);
    let ps = publishes(&out, uri);
    let last = ps.last().expect("có publish");
    assert_eq!(
        last["params"]["diagnostics"][0]["message"], "checked:v51",
        "{last}"
    );
    assert!(
        calls.load(Ordering::SeqCst) < 51,
        "không gộp: {} lần kiểm",
        calls.load(Ordering::SeqCst)
    );
    assert_eq!(code, 0);
}

/// `MAX_DOCS` = 256: tài liệu thứ 257 bị từ chối bằng `E9901` (không `[]`, không kiểm); 256 tài liệu đầu vẫn được kiểm.
#[test]
fn the_257th_open_document_is_refused_with_e9901() {
    let host = Host::new(
        |me, inputs, _| marker(me, inputs.first().map_or("", |i| i.text.as_str())),
        Duration::from_secs(10),
    );
    let mut input = init();
    for i in 0..257 {
        input.extend(open(&format!("file:///tmp/gt-many/d{i}/main.gt"), "x"));
    }
    input.extend(shutdown());
    let (out, code) = run(input, &host);
    let refused = publishes(&out, "file:///tmp/gt-many/d256/main.gt");
    assert!(!refused.is_empty(), "{} khung", out.len());
    for p in &refused {
        let d = p["params"]["diagnostics"].as_array().expect("mảng");
        assert!(d.iter().any(|x| x["code"] == "E9901"), "{p}");
    }
    let ok = publishes(&out, "file:///tmp/gt-many/d0/main.gt");
    assert!(
        ok.iter()
            .any(|p| p["params"]["diagnostics"][0]["message"] == "checked:x"),
        "tài liệu đầu bị từ chối nhầm"
    );
    assert_eq!(code, 0);
}

/// Tổng byte tài liệu mở tối đa 64 MiB: tài liệu làm vượt trần bị từ chối bằng `E9901`.
#[test]
fn documents_over_the_total_byte_cap_are_refused_with_e9901() {
    let host = Host::new(|_, _, _| Vec::new(), Duration::from_secs(10));
    let big = "a".repeat(24 * 1024 * 1024);
    let mut input = init();
    for i in 0..3 {
        input.extend(open(&format!("file:///tmp/gt-big/d{i}/main.gt"), &big));
    }
    input.extend(shutdown());
    let (out, code) = run(input, &host);
    let third = publishes(&out, "file:///tmp/gt-big/d2/main.gt");
    assert!(
        third.iter().all(|p| p["params"]["diagnostics"]
            .as_array()
            .expect("mảng")
            .iter()
            .any(|x| x["code"] == "E9901")),
        "tài liệu thứ 3 (72 MiB tổng) phải bị từ chối"
    );
    assert!(!third.is_empty());
    let first = publishes(&out, "file:///tmp/gt-big/d0/main.gt");
    assert!(first.iter().all(|p| {
        p["params"]["diagnostics"]
            .as_array()
            .expect("mảng")
            .is_empty()
    }));
    assert_eq!(code, 0);
}
