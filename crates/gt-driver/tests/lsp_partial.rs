//! LSP ở dự án lớn: một lần kiểm chậm phải hiện được phần đã kiểm xong (kèm phần CHƯA kiểm), dừng khi tài liệu đã đổi,
//! và không bao giờ hiện kết quả cũ từ bộ nhớ.
use gt_diag::Level;
use gt_driver::lsp::{Host, Partial, serve};
use gt_driver::pipeline::{Options, PassStatus, Watch, check_watched};
use gt_resolve::SourceInput;
use serde_json::{Value, json};
use std::io::{BufReader, Cursor, Read};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const URI: &str = "file:///tmp/gt-partial-nodir/main.gt";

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

fn init() -> Vec<u8> {
    frame(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}))
}

fn open(text: &str) -> Vec<u8> {
    frame(
        &json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":URI,"languageId":"grit","version":1,"text":text}}}),
    )
}

fn change(v: u32, text: &str) -> Vec<u8> {
    frame(
        &json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":URI,"version":v},"contentChanges":[{"text":text}]}}),
    )
}

fn shutdown() -> Vec<u8> {
    frame(&json!({"jsonrpc":"2.0","id":99,"method":"shutdown"}))
}

/// Đầu vào có nhịp: mỗi mẩu tới sau một khoảng chờ (để `didChange` đến giữa một lần kiểm).
struct Paced(std::vec::IntoIter<(Duration, Vec<u8>)>, Cursor<Vec<u8>>);

impl Read for Paced {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        loop {
            let n = self.1.read(buf)?;
            if n > 0 {
                return Ok(n);
            }
            let Some((wait, bytes)) = self.0.next() else {
                return Ok(0);
            };
            std::thread::sleep(wait);
            self.1 = Cursor::new(bytes);
        }
    }
}

fn diagnostics(out: &[u8]) -> Vec<Vec<(String, u64, String)>> {
    parse_frames(out)
        .iter()
        .filter(|m| m["method"] == "textDocument/publishDiagnostics")
        .map(|m| {
            m["params"]["diagnostics"]
                .as_array()
                .expect("mảng")
                .iter()
                .map(|d| {
                    (
                        d["code"].as_str().unwrap_or("").to_string(),
                        d["severity"].as_u64().unwrap_or(0),
                        d["message"].as_str().unwrap_or("").to_string(),
                    )
                })
                .collect()
        })
        .collect()
}

fn one_partial() -> Partial {
    Partial {
        checked: "tên, kiểu",
        unchecked: "hợp đồng",
        diags: vec![(0, 0, Level::Warn, "W0000".to_string(), "sớm".to_string())],
    }
}

/// Quá ngân sách mà checker đã báo phần xong ⇒ publish phần đó CÙNG lỗi E9901 nêu phần chưa kiểm; checker được bảo dừng.
#[test]
fn over_budget_keeps_what_was_checked_and_names_what_was_not() {
    let stopped = Arc::new(AtomicBool::new(false));
    let s2 = Arc::clone(&stopped);
    let host = Host::watched(
        move |_, _, _, progress| {
            progress.report(one_partial());
            let start = Instant::now();
            while !progress.cancelled() && start.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(5));
            }
            s2.store(progress.cancelled(), Ordering::SeqCst);
            Vec::new()
        },
        Duration::from_millis(300),
        Duration::from_secs(60),
    );
    let input = [init(), open("x\n"), shutdown()].concat();
    let mut out = Vec::new();
    assert_eq!(serve(Cursor::new(input), &mut out, &host), 0);
    let all = diagnostics(&out);
    let last = all.last().expect("có publish");
    assert!(last.iter().any(|d| d.0 == "W0000"), "{last:?}");
    assert!(
        last.iter()
            .any(|d| d.0 == "E9901" && d.1 == 1 && d.2.contains("CHƯA kiểm: hợp đồng")),
        "{last:?}"
    );
    assert!(all.iter().all(|p| !p.is_empty()), "{all:?}");
    std::thread::sleep(Duration::from_millis(100));
    assert!(
        stopped.load(Ordering::SeqCst),
        "checker không được bảo dừng"
    );
}

/// Lần kiểm chậm: phần xong được publish trước (có ghi chú đang kiểm), bản cuối thay nó và không còn ghi chú.
#[test]
fn slow_check_publishes_early_then_the_full_result() {
    let host = Host::watched(
        |_, _, _, progress| {
            progress.report(one_partial());
            std::thread::sleep(Duration::from_millis(600));
            Vec::new()
        },
        Duration::from_secs(10),
        Duration::from_millis(100),
    );
    let input = [init(), open("x\n"), shutdown()].concat();
    let mut out = Vec::new();
    assert_eq!(serve(Cursor::new(input), &mut out, &host), 0);
    let all = diagnostics(&out);
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all[0].iter().any(|d| d.0 == "W0000"), "{all:?}");
    assert!(
        all[0]
            .iter()
            .any(|d| d.0 == "E9901" && d.1 == 2 && d.2.contains("CHƯA kiểm: hợp đồng")),
        "{all:?}"
    );
    assert!(all[1].is_empty(), "{all:?}");
}

/// Phím mới giữa lần kiểm ⇒ lần cũ được bảo dừng ngay, không phải chờ hết; chỉ kết quả của bản mới được publish.
#[test]
fn a_new_keystroke_cancels_the_running_check() {
    let cancelled = Arc::new(AtomicUsize::new(0));
    let c2 = Arc::clone(&cancelled);
    let host = Host::watched(
        move |_, inputs, _, progress| {
            let text = inputs[0].text.clone();
            if text == "cu\n" {
                let start = Instant::now();
                while !progress.cancelled() && start.elapsed() < Duration::from_secs(20) {
                    std::thread::sleep(Duration::from_millis(5));
                }
                c2.fetch_add(usize::from(progress.cancelled()), Ordering::SeqCst);
            }
            vec![(0, 0, Level::Warn, "W0000".to_string(), text)]
        },
        Duration::from_secs(30),
        Duration::from_secs(60),
    );
    let chunks = vec![
        (Duration::ZERO, [init(), open("cu\n")].concat()),
        (Duration::from_millis(300), change(2, "moi\n")),
        (Duration::from_millis(500), shutdown()),
    ];
    let start = Instant::now();
    let mut out = Vec::new();
    let input = BufReader::new(Paced(chunks.into_iter(), Cursor::new(Vec::new())));
    assert_eq!(serve(input, &mut out, &host), 0);
    assert!(start.elapsed() < Duration::from_secs(15), "không huỷ");
    assert_eq!(cancelled.load(Ordering::SeqCst), 1);
    let all = diagnostics(&out);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0][0].2, "moi\n");
}

/// Máy chủ chuẩn nhớ kết quả gần nhất theo toàn bộ đầu vào: sai → đúng → sai phải cho đúng ba kết quả đó.
#[test]
fn the_standard_host_never_serves_a_stale_result() {
    let bad = "ƒ main() → u32 ! ∅ { khong_co }\n";
    let good = "ƒ main() → u32 ! ∅ { 1u32 }\n";
    let chunks = vec![
        (Duration::ZERO, [init(), open(bad)].concat()),
        (Duration::from_secs(2), change(2, good)),
        (Duration::from_secs(2), change(3, bad)),
        (Duration::from_secs(2), change(4, bad)),
        (Duration::from_secs(2), shutdown()),
    ];
    let mut out = Vec::new();
    let input = BufReader::new(Paced(chunks.into_iter(), Cursor::new(Vec::new())));
    assert_eq!(serve(input, &mut out, &Host::standard()), 0);
    let codes: Vec<Vec<String>> = diagnostics(&out)
        .into_iter()
        .map(|p| p.into_iter().map(|d| d.0).collect())
        .collect();
    assert_eq!(codes.len(), 4, "{codes:?}");
    assert!(!codes[0].is_empty() && codes[1].is_empty(), "{codes:?}");
    assert_eq!(codes[0], codes[2]);
    assert_eq!(codes[0], codes[3]);
}

struct Recorder {
    stop_after_first: bool,
    stopped: AtomicBool,
    stages: Mutex<Vec<&'static str>>,
}

impl Watch for Recorder {
    fn cancelled(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    fn reached(&self, _: &'static str, unchecked: &'static str, _: &[gt_diag::Diagnostic]) {
        self.stages.lock().expect("khoá").push(unchecked);
        if self.stop_after_first {
            self.stopped.store(true, Ordering::SeqCst);
        }
    }
}

/// `check_watched` báo ba chặng; huỷ sau chặng đầu ⇒ các pass còn lại `Skipped` và phán quyết KHÔNG xanh.
#[test]
fn a_cancelled_check_is_never_a_green_verdict() {
    let inputs = [SourceInput {
        name: "main.gt".to_string(),
        text: "ƒ main() → u32 ! ∅ { 1u32 }\n".to_string(),
    }];
    for stop_after_first in [false, true] {
        let w = Recorder {
            stop_after_first,
            stopped: AtomicBool::new(false),
            stages: Mutex::new(Vec::new()),
        };
        let res = check_watched(&inputs, &Options::default(), &w).expect("đầu vào hợp lệ");
        let n = w.stages.lock().expect("khoá").len();
        let skipped = res
            .passes
            .iter()
            .filter(|p| p.status == PassStatus::Skipped)
            .count();
        if stop_after_first {
            assert_eq!(n, 1);
            assert!(skipped > 0);
            assert!(!res.verdict.allows_output());
        } else {
            assert_eq!((n, skipped), (3, 0));
            assert!(res.verdict.allows_output());
        }
    }
}

fn request(id: u64, method: &str) -> Vec<u8> {
    frame(
        &json!({"jsonrpc":"2.0","id":id,"method":method,"params":{"textDocument":{"uri":URI},"position":{"line":0,"character":0}}}),
    )
}

/// Di chuột sau khi chẩn đoán đã publish không kiểm lại cả dự án.
#[test]
fn hover_reuses_the_published_diagnostics() {
    let calls = Arc::new(AtomicUsize::new(0));
    let c2 = Arc::clone(&calls);
    let host = Host::new(
        move |_, _, _| {
            c2.fetch_add(1, Ordering::SeqCst);
            vec![(0, 1, Level::Warn, "W0000".to_string(), "sẵn".to_string())]
        },
        Duration::from_secs(10),
    );
    let chunks = vec![
        (Duration::ZERO, [init(), open("x\n")].concat()),
        (
            Duration::from_millis(500),
            [request(5, "textDocument/hover"), shutdown()].concat(),
        ),
    ];
    let mut out = Vec::new();
    let input = BufReader::new(Paced(chunks.into_iter(), Cursor::new(Vec::new())));
    assert_eq!(serve(input, &mut out, &host), 0);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let all = parse_frames(&out);
    let hover = all.iter().find(|m| m["id"] == 5).expect("trả lời hover");
    assert!(
        hover["result"]["contents"]["value"]
            .as_str()
            .is_some_and(|v| v.contains("sẵn")),
        "{hover}"
    );
}

/// Danh sách ký hiệu không có "module" rỗng đại diện cho chính tệp.
#[test]
fn document_symbols_list_only_what_the_file_declares() {
    let input = [
        init(),
        open("▢ P { x: u32 }\nƒ main() ! ∅ { }\n"),
        request(5, "textDocument/documentSymbol"),
        shutdown(),
    ]
    .concat();
    let mut out = Vec::new();
    assert_eq!(serve(Cursor::new(input), &mut out, &Host::standard()), 0);
    let all = parse_frames(&out);
    let reply = all.iter().find(|m| m["id"] == 5).expect("trả lời");
    let names: Vec<&str> = reply["result"]
        .as_array()
        .expect("mảng")
        .iter()
        .filter_map(|s| s["name"].as_str())
        .collect();
    assert_eq!(names, ["P", "main"], "{reply}");
}
