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

// ---- bổ sung sau đột biến (docs/MUT_LSP.jsonl): các hành vi quan sát được mà bản đầu chưa khoá ----

/// Đọc có trễ: mỗi đoạn đến sau `Duration` — mô phỏng người dùng gõ chậm (khác `Cursor` đưa hết một lần).
struct Delayed {
    chunks: std::collections::VecDeque<(Duration, Vec<u8>)>,
    cur: Cursor<Vec<u8>>,
}

impl std::io::Read for Delayed {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.cur.position() as usize >= self.cur.get_ref().len() {
            match self.chunks.pop_front() {
                Some((d, c)) => {
                    std::thread::sleep(d);
                    self.cur = Cursor::new(c);
                }
                None => return Ok(0),
            }
        }
        self.cur.read(buf)
    }
}

fn delayed(chunks: Vec<(u64, Vec<u8>)>) -> std::io::BufReader<Delayed> {
    std::io::BufReader::new(Delayed {
        chunks: chunks
            .into_iter()
            .map(|(ms, c)| (Duration::from_millis(ms), c))
            .collect(),
        cur: Cursor::new(Vec::new()),
    })
}

fn run_delayed(chunks: Vec<(u64, Vec<u8>)>, host: &Host) -> (Vec<Value>, i32) {
    let mut out: Vec<u8> = Vec::new();
    let code = serve(delayed(chunks), &mut out, host);
    (parse_frames(&out), code)
}

fn cat(parts: Vec<Vec<u8>>) -> Vec<u8> {
    parts.into_iter().flatten().collect()
}

/// Bản kiểm cũ trả về SAU khi văn bản đã đổi không được publish (publish chỉ hợp lệ cho đúng thế hệ văn bản hiện tại).
#[test]
fn a_stale_check_result_is_never_published() {
    let host = Host::new(
        |me, inputs, _| {
            std::thread::sleep(Duration::from_millis(400));
            marker(me, inputs.first().map_or("", |i| i.text.as_str()))
        },
        Duration::from_secs(10),
    );
    let uri = "file:///tmp/gt-stale/main.gt";
    let (out, code) = run_delayed(
        vec![
            (0, cat(vec![init(), open(uri, "v1")])),
            (150, cat(vec![change(uri, 2, "v2"), shutdown()])),
        ],
        &host,
    );
    let msgs: Vec<String> = publishes(&out, uri)
        .iter()
        .flat_map(|p| {
            p["params"]["diagnostics"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .map(|d| d["message"].as_str().unwrap_or("").to_string())
        .collect();
    assert!(msgs.contains(&"checked:v2".to_string()), "{msgs:?}");
    assert!(
        !msgs.contains(&"checked:v1".to_string()),
        "publish cũ lọt qua: {msgs:?}"
    );
    assert_eq!(code, 0);
}

/// `didSave` kiểm lại tài liệu đang mở (một publish nữa); trên tài liệu chưa mở thì không làm gì.
#[test]
fn did_save_rechecks_an_open_document_only() {
    let calls = Arc::new(AtomicUsize::new(0));
    let c2 = Arc::clone(&calls);
    let host = Host::new(
        move |me, inputs, _| {
            c2.fetch_add(1, Ordering::SeqCst);
            marker(me, inputs.first().map_or("", |i| i.text.as_str()))
        },
        Duration::from_secs(10),
    );
    let uri = "file:///tmp/gt-save/main.gt";
    let save = |u: &str| {
        frame(
            &json!({"jsonrpc":"2.0","method":"textDocument/didSave","params":{"textDocument":{"uri":u}}}),
        )
    };
    let (out, code) = run_delayed(
        vec![
            (0, cat(vec![init(), open(uri, "v1")])),
            (
                300,
                cat(vec![save(uri), save("file:///tmp/gt-save/never-opened.gt")]),
            ),
            (300, shutdown()),
        ],
        &host,
    );
    assert_eq!(publishes(&out, uri).len(), 2, "{out:?}");
    assert!(publishes(&out, "file:///tmp/gt-save/never-opened.gt").is_empty());
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(code, 0);
}

/// Tệp đổi trên đĩa ngoài trình soạn thảo: `rig.toml` kiểm lại mọi tài liệu bên dưới nó, `.gt` kiểm lại tài liệu cùng thư mục; tệp khác và tệp đang mở thì không.
#[test]
fn watched_file_changes_recheck_the_documents_they_affect() {
    let root = "file:///tmp/gt-watch";
    let (a, b) = (format!("{root}/p/src/a.gt"), format!("{root}/q/src/b.gt"));
    let counts_of = |changes: &[String]| {
        let host = Host::new(|me, _, _| marker(me, "x"), Duration::from_secs(10));
        let list: Vec<Value> = changes
            .iter()
            .map(|uri| json!({"uri": uri, "type": 2}))
            .collect();
        let watched = frame(
            &json!({"jsonrpc":"2.0","method":"workspace/didChangeWatchedFiles","params":{"changes":list}}),
        );
        let (out, code) = run_delayed(
            vec![
                (0, cat(vec![init(), open(&a, "v"), open(&b, "v")])),
                (300, watched),
                (300, shutdown()),
            ],
            &host,
        );
        assert_eq!(code, 0);
        (publishes(&out, &a).len(), publishes(&out, &b).len())
    };
    let counts = |changes: &[&str]| {
        counts_of(
            &changes
                .iter()
                .map(|c| format!("{root}/{c}"))
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(counts(&["p/rig.toml"]), (2, 1));
    assert_eq!(counts(&["rig.toml"]), (2, 2));
    assert_eq!(counts(&["q/src/other.gt"]), (1, 2));
    assert_eq!(
        counts(&["p/src/deep/x.gt", "p/src/rig.toml.bak", "p/notes.txt"]),
        (1, 1)
    );
    assert_eq!(
        counts(&["p/src/a.gt"]),
        (1, 1),
        "tệp đang mở: bộ đệm quyết định"
    );
    let std = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../lib/std/src/std.gt")
        .canonicalize()
        .expect("nguồn std");
    let std = std.to_string_lossy().replace('\\', "/");
    let std = std.trim_start_matches("//?/").trim_start_matches('/');
    assert_eq!(
        counts_of(&[format!("file:///{std}")]),
        (2, 2),
        "nguồn std là đầu vào của mọi dự án"
    );
}

/// Yêu cầu có id trước `initialize` ⇒ `-32002`; thông báo/yêu cầu sau `initialize` bình thường.
#[test]
fn requests_before_initialize_get_32002() {
    let host = Host::standard();
    let req = frame(
        &json!({"jsonrpc":"2.0","id":5,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":"file:///tmp/x/main.gt"}}}),
    );
    let (out, _) = run(cat(vec![req, init()]), &host);
    let first = out.first().expect("có phản hồi");
    assert_eq!(first["id"], 5);
    assert_eq!(first["error"]["code"], -32002, "{first}");
    assert!(
        out.iter()
            .any(|m| m["id"] == 1 && m["result"]["capabilities"].is_object())
    );
}

/// JSON hợp lệ nhưng không phải đối tượng ⇒ `-32600` (id null) rồi chạy tiếp.
#[test]
fn a_non_object_message_gets_32600_and_the_server_keeps_going() {
    let host = Host::standard();
    let mut input = init();
    for raw in ["[1,2]", "42", "null", "\"x\""] {
        input.extend(format!("Content-Length: {}\r\n\r\n{raw}", raw.len()).into_bytes());
    }
    input.extend(shutdown());
    let (out, code) = run(input, &host);
    assert_eq!(
        out.iter().filter(|m| m["error"]["code"] == -32600).count(),
        4,
        "{out:?}"
    );
    assert!(out.iter().any(|m| m["id"] == 99));
    assert_eq!(code, 0);
}

/// Thông báo/yêu cầu sai dạng (thiếu uri/text/id) bị bỏ qua: máy chủ KHÔNG thoát và `shutdown` sau đó vẫn được trả lời, mã 0.
#[test]
fn malformed_notifications_are_ignored_without_killing_the_server() {
    let host = Host::standard();
    let n = |m: &str, p: Value| frame(&json!({"jsonrpc":"2.0","method":m,"params":p}));
    let mut input = init();
    input.extend(n(
        "textDocument/didOpen",
        json!({"textDocument":{"uri":"file:///tmp/m/main.gt"}}),
    ));
    input.extend(n(
        "textDocument/didChange",
        json!({"textDocument":{"uri":"file:///tmp/m/main.gt"},"contentChanges":[]}),
    ));
    input.extend(n("textDocument/didSave", json!({})));
    input.extend(n("textDocument/didClose", json!({})));
    input.extend(n(
        "textDocument/hover",
        json!({"textDocument":{"uri":"file:///tmp/m/main.gt"},"position":{"line":0,"character":0}}),
    ));
    input.extend(n("textDocument/unknownNotification", json!({})));
    input.extend(shutdown());
    let (out, code) = run(input, &host);
    assert!(out.iter().any(|m| m["id"] == 99), "{out:?}");
    assert_eq!(code, 0);
}

/// `exit` bỏ phần đang chờ: một lần kiểm 4 s đang chạy không giữ máy chủ lại (thoát trong < 2 s).
#[test]
fn exit_does_not_wait_for_an_in_flight_check() {
    let host = Host::new(
        |me, inputs, _| {
            std::thread::sleep(Duration::from_secs(4));
            marker(me, inputs.first().map_or("", |i| i.text.as_str()))
        },
        Duration::from_secs(10),
    );
    let uri = "file:///tmp/gt-exit/main.gt";
    let exit = frame(&json!({"jsonrpc":"2.0","method":"exit"}));
    let t0 = std::time::Instant::now();
    let (_, code) = run_delayed(
        vec![
            (0, cat(vec![init(), open(uri, "v1"), shutdown()])),
            (200, exit),
        ],
        &host,
    );
    assert!(
        t0.elapsed() < Duration::from_secs(2),
        "exit chờ lần kiểm: {:?}",
        t0.elapsed()
    );
    assert_eq!(code, 0);
}

/// Quá 4 lần kiểm đang treo ⇒ lần kiểm mới bị từ chối bằng `E9901` "treo" (không chất đống luồng, không `[]`).
#[test]
fn too_many_hung_checks_are_refused_with_e9901() {
    let host = Host::new(
        |_, _, _| {
            std::thread::sleep(Duration::from_secs(3));
            Vec::new()
        },
        Duration::from_millis(60),
    );
    let mut input = init();
    for i in 0..6 {
        input.extend(open(&format!("file:///tmp/gt-hang/d{i}/main.gt"), "x"));
    }
    input.extend(shutdown());
    let (out, code) = run(input, &host);
    let busy: Vec<_> = (0..6)
        .filter(|i| {
            publishes(&out, &format!("file:///tmp/gt-hang/d{i}/main.gt"))
                .iter()
                .any(|p| {
                    p["params"]["diagnostics"][0]["message"]
                        .as_str()
                        .is_some_and(|m| m.contains("đang treo"))
                })
        })
        .collect();
    assert_eq!(
        busy.len(),
        2,
        "đúng 2 tài liệu (thứ 5, 6) bị từ chối vì treo: {busy:?}"
    );
    for i in 0..6 {
        for p in publishes(&out, &format!("file:///tmp/gt-hang/d{i}/main.gt")) {
            assert!(
                !p["params"]["diagnostics"]
                    .as_array()
                    .expect("mảng")
                    .is_empty(),
                "{p}"
            );
        }
    }
    assert_eq!(code, 0);
}

struct FailingWriter;
impl std::io::Write for FailingWriter {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("đường ra hỏng"))
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Không ghi được đầu ra ⇒ thoát mã 1 (kể cả khi `shutdown` đã thấy): không giả vờ phục vụ.
#[test]
fn a_broken_output_pipe_ends_the_server_with_code_1() {
    let host = Host::standard();
    let code = serve(
        Cursor::new(cat(vec![init(), shutdown()])),
        FailingWriter,
        &host,
    );
    assert_eq!(code, 1);
}

#[test]
fn lspx1_rechecks_dependents() {
    let a = "file:///tmp/lspx1/a.gt";
    let b = "file:///tmp/lspx1/b.gt";
    let close =
        frame(&json!({"method":"textDocument/didClose","params":{"textDocument":{"uri":b}}}));
    for (before, event, expected) in [
        (vec![], open(b, "new"), "new"),
        (open(b, "old"), change(b, 2, "new"), "new"),
        (open(b, "old"), close, "missing"),
    ] {
        let host = Host::new(
            |me, inputs, _| {
                if me != "a.gt" {
                    return vec![];
                }
                std::thread::sleep(Duration::from_millis(300));
                marker(
                    me,
                    inputs
                        .iter()
                        .find(|i| i.name == "b.gt")
                        .map_or("missing", |i| &i.text),
                )
            },
            Duration::from_secs(5),
        );
        let (out, code) = run_delayed(
            vec![
                (
                    0,
                    cat(vec![init(), before, open(a, "ƒ g() → u32 ! ∅ { b::f() }")]),
                ),
                (120, cat(vec![event, shutdown()])),
            ],
            &host,
        );
        assert_eq!(code, 0);
        let ps = publishes(&out, a);
        assert_eq!(ps.len(), 1, "{out:?}");
        assert_eq!(
            ps[0]["params"]["diagnostics"][0]["message"],
            format!("checked:{expected}")
        );
    }
}

#[test]
fn lspx2_requires_full_sync() {
    let u = "file:///tmp/lspx2/a.gt";
    let host = Host::new(|_, _, _| vec![], Duration::from_secs(2));
    for changes in [json!([{"range":{},"text":"partial"}]), json!([{}])] {
        let bad = frame(
            &json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":u},"contentChanges":changes}}),
        );
        let (out, code) = run(cat(vec![init(), open(u, "ok"), bad, shutdown()]), &host);
        assert_eq!(code, 0);
        assert_eq!(
            publishes(&out, u).last().unwrap()["params"]["diagnostics"][0]["code"],
            "E9901",
            "{out:?}"
        );
    }
    let (out, code) = run(cat(vec![init(), change(u, 2, "ghost"), shutdown()]), &host);
    assert_eq!(code, 0);
    assert!(publishes(&out, u).is_empty());
}

#[test]
fn lspx3_bounds_disk_inputs() {
    let dir = std::env::temp_dir().join(format!("grit-lspx3-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("b.gt");
    std::fs::File::create(&path)
        .unwrap()
        .set_len(gt_driver::lsp::MAX_TOTAL_BYTES as u64)
        .unwrap();
    let uri = format!(
        "file:///{}/a.gt",
        dir.to_string_lossy()
            .replace('\\', "/")
            .trim_start_matches('/')
    );
    let host = Host::new(|_, _, _| vec![], Duration::from_secs(2));
    let (out, code) = run(cat(vec![init(), open(&uri, "a"), shutdown()]), &host);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
    assert_eq!(code, 0);
    assert_eq!(
        publishes(&out, &uri).last().unwrap()["params"]["diagnostics"][0]["code"],
        "E9901"
    );
}

#[test]
fn lspx4_rejects_broken_headers() {
    for suffix in [
        "Content-Length: 2\r\n",
        "Content-Length: 5\r\nContent-Length: 2\r\n\r\n{}",
    ] {
        assert_eq!(
            run(
                cat(vec![init(), shutdown(), suffix.as_bytes().to_vec()]),
                &Host::standard()
            )
            .1,
            1
        );
    }
}

#[test]
fn lspx5_maps_localhost_and_utf16() {
    let u = "file://localhost/tmp/lspx5/a.gt";
    let host = Host::new(
        |_, inputs, _| {
            if !inputs.iter().any(|i| i.name == "b.gt") {
                return vec![];
            }
            [0, 4, 7]
                .into_iter()
                .map(|i| (i, i, Level::Warn, "W0000".into(), format!("byte{i}")))
                .collect()
        },
        Duration::from_secs(3),
    );
    let mut input = cat(vec![
        init(),
        open("file:///tmp/lspx5/b.gt", ""),
        open(u, "😀\r\nx"),
    ]);
    for (id, line, col) in [(2, 0, 1), (3, 0, 99), (4, 1, 99)] {
        input.extend(frame(&json!({"id":id,"method":"textDocument/hover","params":{"textDocument":{"uri":u},"position":{"line":line,"character":col}}})));
    }
    input.extend(shutdown());
    let (out, code) = run(input, &host);
    assert_eq!(code, 0);
    for (id, expected) in [(2, "byte0"), (3, "byte4"), (4, "byte7")] {
        assert!(
            out.iter()
                .any(|m| m["id"] == id && m["result"].to_string().contains(expected)),
            "{out:?}"
        );
    }
}

#[test]
fn lspx7_empty_change_keeps_buffers() {
    let a = "file:///tmp/lspx7/a.gt";
    let b = "file:///tmp/lspx7/b.gt";
    let host = Host::new(
        |me, inputs, _| marker(me, &inputs.iter().find(|i| i.name == "a.gt").unwrap().text),
        Duration::from_secs(2),
    );
    let empty = frame(
        &json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":a},"contentChanges":[]}}),
    );
    let (out, code) = run(
        cat(vec![
            init(),
            open(a, "ƒ main() ! ∅ {}"),
            empty,
            open(b, "ƒ g() ! ∅ {}"),
            shutdown(),
        ]),
        &host,
    );
    assert_eq!(code, 0);
    for u in [a, b] {
        assert_eq!(
            publishes(&out, u).last().unwrap()["params"]["diagnostics"][0]["message"],
            "checked:ƒ main() ! ∅ {}"
        );
    }
}

#[test]
fn lspx8_refusal_blocks_disk_fallback_until_full_sync() {
    let a = "file:///tmp/lspx8/a.gt";
    let b = "file:///tmp/lspx8/b.gt";
    let filler = |i| format!("file:///tmp/z-lspx8-other/{i}/main.gt");
    let mut input = init();
    input.extend(open(b, "ƒ g() ! ∅ {}"));
    for i in 1..gt_driver::lsp::MAX_DOCS {
        input.extend(open(&filler(i), ""));
    }
    input.extend(open(a, "ƒ main() ! ∅ {}"));
    input.extend(open("file:///tmp/lspx8-unrelated/q.gt", ""));
    let close = |u: &str| {
        frame(&json!({"method":"textDocument/didClose","params":{"textDocument":{"uri":u}}}))
    };
    let host = Host::new(
        |me, inputs, _| {
            marker(
                me,
                inputs
                    .iter()
                    .find(|i| i.name == "a.gt")
                    .map_or("disk", |i| &i.text),
            )
        },
        Duration::from_secs(2),
    );
    let (out, code) = run_delayed(
        vec![(0, input.clone()), (500, cat(vec![close(a), shutdown()]))],
        &host,
    );
    assert_eq!(code, 0);
    assert_eq!(
        publishes(&out, b).last().unwrap()["params"]["diagnostics"][0]["message"],
        "checked:disk"
    );
    for recover in [false, true] {
        let mut frames = input.clone();
        if recover {
            frames.extend(close(&filler(1)));
            frames.extend(change(a, 2, "ƒ main() ! ∅ {}"));
        }
        frames.extend(change(b, 2, "ƒ g() ! ∅ {}"));
        frames.extend(shutdown());
        let (out, code) = run(frames, &host);
        assert_eq!(code, 0);
        let last = |u: &str| publishes(&out, u).last().unwrap()["params"]["diagnostics"][0].clone();
        for u in [a, b] {
            if recover {
                assert_eq!(last(u)["message"], "checked:ƒ main() ! ∅ {}");
            } else {
                assert_eq!(last(u)["code"], "E9901");
            }
        }
    }
}

#[test]
fn lspx9_manifest_directory_is_not_a_project_file() {
    let dir = std::env::temp_dir().join(format!("grit-lspx9-{}", std::process::id()));
    let manifest = dir.join("rig.toml");
    std::fs::create_dir_all(&manifest).unwrap();
    let uri = format!(
        "file:///{}/a.gt",
        dir.to_string_lossy()
            .replace('\\', "/")
            .trim_start_matches('/')
    );
    let (out, code) = run(
        cat(vec![init(), open(&uri, "ƒ main() ! ∅ {}"), shutdown()]),
        &Host::standard(),
    );
    std::fs::remove_dir(manifest).unwrap();
    std::fs::remove_dir(dir).unwrap();
    assert_eq!(code, 0);
    assert_eq!(
        publishes(&out, &uri).last().unwrap()["params"]["diagnostics"],
        json!([])
    );
}

#[test]
fn lspx10_save_discards_running_check_and_refreshes_siblings() {
    let a = "file:///tmp/lspx10/a.gt";
    let b = "file:///tmp/lspx10/b.gt";
    let calls = AtomicUsize::new(0);
    let host = Host::new(
        move |me, _, _| {
            if me == "b.gt" && calls.fetch_add(1, Ordering::SeqCst) == 0 {
                std::thread::sleep(Duration::from_millis(500));
                return marker(me, "stale");
            }
            marker(me, "fresh")
        },
        Duration::from_secs(3),
    );
    let save = frame(&json!({"method":"textDocument/didSave","params":{"textDocument":{"uri":a}}}));
    let (out, code) = run_delayed(
        vec![
            (
                0,
                cat(vec![
                    init(),
                    open(a, "ƒ main() ! ∅ {}"),
                    open(b, "ƒ g() ! ∅ {}"),
                ]),
            ),
            (250, cat(vec![save, shutdown()])),
        ],
        &host,
    );
    assert_eq!(code, 0);
    let ps = publishes(&out, b);
    assert_eq!(ps.len(), 1);
    assert_eq!(
        ps[0]["params"]["diagnostics"][0]["message"],
        "checked:fresh"
    );
    assert_eq!(publishes(&out, a).len(), 2);
}

#[test]
fn lspx11_other_buffers_do_not_consume_snapshot_budget() {
    let dir = std::env::temp_dir().join(format!("grit-lspx11-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("b.gt");
    std::fs::write(
        &path,
        format!("ƒ g() ! ∅ {{}}\n// {}", "x".repeat(1024 * 1024)),
    )
    .unwrap();
    let uri = format!(
        "file:///{}/a.gt",
        dir.to_string_lossy()
            .replace('\\', "/")
            .trim_start_matches('/')
    );
    let host = Host::new(|_, _, _| vec![], Duration::from_secs(3));
    let big = " ".repeat(32 * 1024 * 1024 - 1024);
    let other = "file:///tmp/gt-lspx11-other/a.gt";
    let (out, code) = run(
        cat(vec![
            init(),
            open(other, &big),
            open("file:///tmp/gt-lspx11-other/b.gt", &big),
            open(&uri, "ƒ main() ! ∅ {}"),
            shutdown(),
        ]),
        &host,
    );
    // URI khác đứng trước không được làm ngừng tính byte của chính tài liệu.
    std::fs::File::create(&path)
        .unwrap()
        .set_len((gt_driver::lsp::MAX_TOTAL_BYTES - 16) as u64)
        .unwrap();
    let (local, local_code) = run(
        cat(vec![
            init(),
            open("file:///0/other.gt", ""),
            open(&uri, "ƒ main() ! ∅ {}"),
            shutdown(),
        ]),
        &host,
    );
    assert_eq!(local_code, 0);
    assert_eq!(
        publishes(&local, &uri).last().unwrap()["params"]["diagnostics"][0]["code"],
        "E9901"
    );
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
    assert_eq!(code, 0);
    assert_eq!(
        publishes(&out, &uri).last().unwrap()["params"]["diagnostics"],
        json!([])
    );
}

#[test]
fn lspx12_blocked_publish_allows_reading_changes() {
    use std::sync::mpsc::{Receiver, Sender, channel};
    struct Blocked {
        started: Sender<()>,
        consumed: Receiver<()>,
        progressed: bool,
    }
    impl std::io::Write for Blocked {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            if b.windows(b"publishDiagnostics".len())
                .any(|w| w == b"publishDiagnostics")
                && self.started.send(()).is_ok()
            {
                self.progressed = self.consumed.recv_timeout(Duration::from_secs(3)).is_ok();
            }
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    struct Reader {
        first: Cursor<Vec<u8>>,
        second: Cursor<Vec<u8>>,
        started: Option<Receiver<()>>,
        consumed: Sender<()>,
    }
    impl std::io::Read for Reader {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            let n = self.first.read(b)?;
            if n != 0 {
                return Ok(n);
            }
            if let Some(rx) = self.started.take() {
                rx.recv_timeout(Duration::from_secs(5))
                    .map_err(std::io::Error::other)?;
            }
            let n = self.second.read(b)?;
            if n == 0 {
                let _ = self.consumed.send(());
            }
            Ok(n)
        }
    }
    let (tx, rx) = channel();
    let (done, acks) = channel();
    let uri = "file:///tmp/lspx12/a.gt";
    let mut writer = Blocked {
        started: tx,
        consumed: acks,
        progressed: false,
    };
    let reader = Reader {
        first: Cursor::new(cat(vec![init(), open(uri, "old")])),
        second: Cursor::new(change(uri, 2, "new")),
        started: Some(rx),
        consumed: done,
    };
    let host = Host::new(|_, _, _| vec![], Duration::from_secs(2));
    assert_eq!(
        serve(std::io::BufReader::new(reader), &mut writer, &host),
        1
    );
    assert!(writer.progressed);
}

#[test]
fn lspx8_refused_metadata_is_bounded() {
    let host = Host::new(
        |_, _, _| {
            std::thread::sleep(Duration::from_millis(3));
            vec![]
        },
        Duration::from_secs(3),
    );
    let mut frames = init();
    for i in 0..2 * gt_driver::lsp::MAX_DOCS {
        frames.extend(open(&format!("file:///tmp/lspx8-cap/{i}/a.gt"), ""));
    }
    // Từ chối lại cùng URI không chiếm thêm chỗ.
    frames.extend(change("file:///tmp/lspx8-cap/256/a.gt", 2, ""));
    let last = "file:///tmp/lspx8-over/a.gt";
    frames.extend(open(last, ""));
    frames.extend(shutdown());
    let (out, code) = run(frames, &host);
    assert_eq!(code, 1);
    assert_eq!(out.last().unwrap()["params"]["uri"], last);
    assert_eq!(
        publishes(&out, last).last().unwrap()["params"]["diagnostics"][0]["code"],
        "E9901"
    );
}
