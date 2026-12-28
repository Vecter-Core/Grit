//! LSP BƯỚC 4 — ORACLE CHÉO (docs/LSP_DESIGN.md mục 4/5): với MỌI mẫu đơn tệp của `tests/{pass,fail,warn}`, tập chẩn đoán mà `gritc lsp` publish
//! (`didOpen`) PHẢI TRÙNG tập `gritc check --json` in ra cho cùng tệp (cùng mã, cùng mức, cùng dòng; cột và dòng cuối khi so được).
//! Đây là bằng chứng "LSP không giấu lỗi và không bịa lỗi": hai bề mặt chẩn đoán cùng một phán quyết. Chỉ nói chuyện qua tiến trình (`gritc check`, `gritc lsp`).
//!
//! Mẫu đơn tệp được chép thành `main.gt` trong thư mục RIÊNG (như `corpus_e2e.rs`; LSP đọc tệp anh em cùng thư mục nên mỗi mẫu một thư mục).
//! Mẫu nhiều tệp (thư mục) KHÔNG so được theo từng tệp (LSP chỉ publish chẩn đoán CỦA tài liệu đang mở, cộng `E9901` nếu tệp khác chặn kiểm) ⇒ BỎ QUA,
//! có đếm và có lý do (xem `skipped_multi_file`). Edition 2 (`tests/ed2`) ngoài phạm vi: LSP lấy edition từ `rig.toml`, corpus ed2 chạy bằng cờ `--edition=2`.
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

/// Chờ tối đa cho MỘT publish. Lớn hơn `T_CHECK` (10 s) của LSP: quá hạn nghĩa là LSP KHÔNG BAO GIỜ trả lời (treo), tức lỗi thật.
const WAIT: Duration = Duration::from_secs(60);

fn tests_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests")
}

/// Một chẩn đoán quy về dạng so sánh được: (mã, mức, dòng bắt đầu 0-based, cột bắt đầu nếu so được, dòng cuối 0-based).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct D {
    code: String,
    level: &'static str,
    line: u64,
    col: Option<u64>,
    end_line: u64,
}

/// Cột chỉ so khi phần đầu dòng tới cột đó toàn ASCII (cột của `check` tính theo ký tự/byte, của LSP theo UTF-16: chỉ trùng trên ASCII).
fn ascii_prefix(text: &str, line: u64, col: u64) -> bool {
    text.lines()
        .nth(usize::try_from(line).unwrap_or(usize::MAX))
        .map(|l| {
            l.chars()
                .take(usize::try_from(col).unwrap_or(usize::MAX))
                .all(|c| c.is_ascii())
                && l.chars().count() >= usize::try_from(col).unwrap_or(usize::MAX)
        })
        .unwrap_or(false)
}

fn level_of(s: &str) -> Option<&'static str> {
    match s {
        "error" => Some("error"),
        "warn" => Some("warn"),
        "note" => Some("note"),
        _ => None,
    }
}

fn check_set(file: &Path, text: &str) -> Result<Vec<D>, String> {
    let out = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .arg("check")
        .arg(file)
        .arg("--json")
        .output()
        .map_err(|e| format!("không chạy được gritc check: {e}"))?;
    let j: Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("check --json không phải JSON: {e}"))?;
    let mut v = Vec::new();
    for d in j["diagnostics"].as_array().ok_or("thiếu diagnostics")? {
        if d["file"].as_str() != Some("main.gt") {
            return Err(format!(
                "check báo chẩn đoán ở tệp khác `{}` (mẫu đơn tệp không được vậy): {d}",
                d["file"]
            ));
        }
        let line = d["span"]["start"]["line"].as_u64().ok_or("thiếu line")? - 1;
        let col = d["span"]["start"]["col"].as_u64().ok_or("thiếu col")? - 1;
        let end_line = d["span"]["end"]["line"].as_u64().ok_or("thiếu end.line")? - 1;
        v.push(D {
            code: d["code"].as_str().ok_or("thiếu code")?.to_string(),
            level: level_of(d["level"].as_str().ok_or("thiếu level")?).ok_or("level lạ")?,
            line,
            col: ascii_prefix(text, line, col).then_some(col),
            end_line,
        });
    }
    v.sort();
    Ok(v)
}

fn lsp_set(diags: &[Value], text: &str) -> Result<Vec<D>, String> {
    let mut v = Vec::new();
    for d in diags {
        let line = d["range"]["start"]["line"].as_u64().ok_or("thiếu line")?;
        let col = d["range"]["start"]["character"]
            .as_u64()
            .ok_or("thiếu character")?;
        let level = match d["severity"].as_u64() {
            Some(1) => "error",
            Some(2) => "warn",
            Some(3) => "note",
            s => return Err(format!("severity lạ {s:?}")),
        };
        v.push(D {
            code: d["code"].as_str().ok_or("thiếu code")?.to_string(),
            level,
            line,
            col: ascii_prefix(text, line, col).then_some(col),
            end_line: d["range"]["end"]["line"].as_u64().ok_or("thiếu end.line")?,
        });
    }
    v.sort();
    Ok(v)
}

/// So hai tập; cột chỉ so khi CẢ HAI phía so được (cùng dòng ⇒ cùng điều kiện ASCII nên thực tế trùng nhau).
fn same(a: &[D], b: &[D]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.code == y.code
                && x.level == y.level
                && x.line == y.line
                && x.end_line == y.end_line
                && (x.col.is_none() || y.col.is_none() || x.col == y.col)
        })
}

struct Server {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<Value>,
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
        let stdin = child.stdin.take().expect("stdin");
        let mut out = BufReader::new(child.stdout.take().expect("stdout"));
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            loop {
                let mut len = 0usize;
                loop {
                    let mut l = String::new();
                    if !matches!(out.read_line(&mut l), Ok(n) if n > 0) {
                        return;
                    }
                    let l = l.trim_end();
                    if l.is_empty() {
                        break;
                    }
                    if let Some(v) = l.strip_prefix("Content-Length:") {
                        len = v.trim().parse().unwrap_or(0);
                    }
                }
                let mut buf = vec![0u8; len];
                if out.read_exact(&mut buf).is_err() {
                    return;
                }
                if let Ok(v) = serde_json::from_slice::<Value>(&buf)
                    && tx.send(v).is_err()
                {
                    return;
                }
            }
        });
        let mut s = Server { child, stdin, rx };
        s.send(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}));
        let init =
            s.rx.recv_timeout(WAIT)
                .expect("initialize không được trả lời");
        assert_eq!(init["id"], 1, "{init}");
        s.send(&json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
        s
    }

    fn send(&mut self, v: &Value) {
        let body = v.to_string();
        write!(self.stdin, "Content-Length: {}\r\n\r\n{}", body.len(), body).expect("ghi");
        self.stdin.flush().expect("flush");
    }

    /// Mở tài liệu rồi chờ `publishDiagnostics` của ĐÚNG uri đó; khung khác (của tài liệu đã đóng trước) bị bỏ qua.
    fn open_and_diags(&mut self, uri: &str, text: &str) -> Result<Vec<Value>, String> {
        self.send(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"grit","version":1,"text":text}}}));
        self.wait_diags(uri)
    }

    fn wait_diags(&mut self, uri: &str) -> Result<Vec<Value>, String> {
        loop {
            let m = self
                .rx
                .recv_timeout(WAIT)
                .map_err(|e| format!("LSP không publish trong {WAIT:?} ({e}) cho {uri}"))?;
            if m["method"] == "textDocument/publishDiagnostics" && m["params"]["uri"] == uri {
                let list = m["params"]["diagnostics"]
                    .as_array()
                    .cloned()
                    .ok_or_else(|| format!("diagnostics không phải mảng: {m}"))?;
                // bản giữa chừng của lần kiểm chậm (mức cảnh báo, "đang kiểm tiếp") chưa phải kết quả: chờ bản cuối
                if !list.iter().any(|d| {
                    d["code"] == "E9901"
                        && d["severity"] == 2
                        && d["message"]
                            .as_str()
                            .is_some_and(|m| m.starts_with("đang kiểm tiếp"))
                }) {
                    return Ok(list);
                }
            }
        }
    }

    fn close(&mut self, uri: &str) {
        self.send(&json!({"jsonrpc":"2.0","method":"textDocument/didClose","params":{"textDocument":{"uri":uri}}}));
    }

    fn finish(mut self) {
        self.send(&json!({"jsonrpc":"2.0","id":99,"method":"shutdown"}));
        self.send(&json!({"jsonrpc":"2.0","method":"exit"}));
        let st = self.child.wait().expect("chờ gritc lsp");
        assert!(st.success(), "gritc lsp thoát mã {st:?}");
    }
}

struct Case {
    kind: &'static str,
    name: String,
    file: PathBuf,
}

#[test]
fn lsp_diagnostics_equal_check_json_on_whole_corpus() {
    let root = std::env::temp_dir().join(format!("gt-lsp-oracle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("tạo thư mục tạm");

    let mut cases: Vec<Case> = Vec::new();
    let mut skipped_multi_file = 0usize;
    let mut listed = 0usize;
    for kind in ["pass", "fail", "warn"] {
        let mut ents: Vec<PathBuf> = std::fs::read_dir(tests_dir().join(kind))
            .expect("đọc thư mục corpus")
            .map(|e| e.expect("entry").path())
            .filter(|p| p.is_dir() || p.extension().is_some_and(|x| x == "gt"))
            .collect();
        ents.sort();
        for p in ents {
            listed += 1;
            if p.is_dir() {
                skipped_multi_file += 1;
                continue;
            }
            let name = p.file_name().expect("tên").to_string_lossy().into_owned();
            cases.push(Case {
                kind,
                name,
                file: p,
            });
        }
    }
    assert_eq!(cases.len() + skipped_multi_file, listed);
    assert!(
        cases.len() > 500,
        "corpus đơn tệp quá ít ({}): thư mục tests/ đổi chỗ?",
        cases.len()
    );

    // hai công nhân, mỗi người một tiến trình `gritc lsp`; mẫu chia theo chỉ số chẵn/lẻ
    let mismatches: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let per_kind: Mutex<BTreeMap<&'static str, usize>> = Mutex::new(BTreeMap::new());
    std::thread::scope(|sc| {
        for w in 0..2usize {
            let (cases, root, mismatches, per_kind) = (&cases, &root, &mismatches, &per_kind);
            sc.spawn(move || {
                let mut srv = Server::start();
                for (i, c) in cases.iter().enumerate().filter(|(i, _)| i % 2 == w) {
                    let text = std::fs::read_to_string(&c.file).expect("đọc mẫu");
                    let dir = root.join(format!("{i:05}"));
                    std::fs::create_dir_all(&dir).expect("tạo thư mục mẫu");
                    let main = dir.join("main.gt");
                    std::fs::write(&main, &text).expect("ghi main.gt");
                    let uri = format!("file://{}", main.display());
                    let res = (|| -> Result<(), String> {
                        let want = check_set(&main, &text)?;
                        let got = lsp_set(&srv.open_and_diags(&uri, &text)?, &text)?;
                        if same(&want, &got) {
                            Ok(())
                        } else {
                            Err(format!("check --json = {want:?}\n    LSP        = {got:?}"))
                        }
                    })();
                    srv.close(&uri);
                    if let Err(e) = res {
                        mismatches
                            .lock()
                            .expect("khoá")
                            .push(format!("tests/{}/{}: {e}", c.kind, c.name));
                    }
                    *per_kind.lock().expect("khoá").entry(c.kind).or_insert(0) += 1;
                }
                srv.finish();
            });
        }
    });
    let _ = std::fs::remove_dir_all(&root);
    eprintln!(
        "lsp_oracle: so {} mẫu đơn tệp {:?}; BỎ QUA {} mẫu nhiều tệp (thư mục): LSP chỉ publish chẩn đoán của tài liệu đang mở",
        cases.len(),
        per_kind.lock().expect("khoá"),
        skipped_multi_file
    );
    let m = mismatches.lock().expect("khoá");
    assert!(
        m.is_empty(),
        "{} mẫu LSP ≠ check --json:\n  {}",
        m.len(),
        m.join("\n  ")
    );
}

/// FB-LSPX-8: bản đĩa xanh không chứng minh được gì khi bản mở bị từ chối.
#[test]
fn lspx8_oracle_rejected_overlay_and_recovery() {
    let root = std::env::temp_dir().join(format!("grit-overlay-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let file = root.join("a.gt");
    let good = "ƒ main() ! ∅ {}";
    std::fs::write(&file, good).unwrap();
    let want = check_set(&file, good).unwrap();
    assert!(want.is_empty());
    let uri = |name: &str| {
        format!(
            "file:///{}/{}",
            root.to_string_lossy()
                .replace('\\', "/")
                .trim_start_matches('/'),
            name
        )
    };
    let a = uri("a.gt");
    let b = uri("b.gt");
    let mut srv = Server::start();
    assert!(srv.open_and_diags(&b, "ƒ g() ! ∅ {}").unwrap().is_empty());
    for i in 1..gt_driver::lsp::MAX_DOCS {
        srv.send(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri(&format!("z{i}/main.gt")),"text":good}}}));
    }
    assert_eq!(
        srv.open_and_diags(&a, "ƒ main(").unwrap()[0]["code"],
        "E9901"
    );
    srv.send(&json!({"jsonrpc":"2.0","method":"textDocument/didSave","params":{"textDocument":{"uri":b}}}));
    assert!(
        srv.wait_diags(&b)
            .unwrap()
            .iter()
            .any(|d| d["code"] == "E9901")
    );
    srv.close(&uri("z1/main.gt"));
    srv.send(&json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":a,"version":2},"contentChanges":[{"text":good}]}}));
    assert!(same(
        &want,
        &lsp_set(&srv.wait_diags(&a).unwrap(), good).unwrap()
    ));
    srv.finish();
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(root).unwrap();
}
