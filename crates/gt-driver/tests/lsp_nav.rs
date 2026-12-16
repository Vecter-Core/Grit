//! LSP BƯỚC 3 (docs/LSP_DESIGN.md mục 5, Q-LSP5): hover kiểu cho mọi biểu thức và đi-tới-định-nghĩa theo `Res::Def` (item: ĐÚNG MỘT vị trí, không so theo tên cuối),
//! phương thức, trường. E2E thuần: duyệt `tests/lsp/` (mẫu `*.gt` hoặc thư mục có `main.gt` + tệp anh em), sao vào thư mục tạm, mở `main.gt` qua `gritc lsp`
//! (pipe), hỏi từng dòng kỳ vọng ở CHÍNH tệp đó và so với phản hồi quan sát được. Cú pháp dòng kỳ vọng (vị trí: dòng 1-based : cột 1-based, đếm KÝ TỰ):
//!   `// lsp-hover L:C => <chuỗi con của markdown>`, `=> =<markdown chính xác>`, hoặc `=> none` (kết quả `null`)
//!   `// lsp-def   L:C => <tệp>:L:C [| <tệp>:L:C …]` (`-` = chính `main.gt`; tập vị trí ĐẦU tên, đòi ĐÚNG số lượng) hoặc `=> none`
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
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
}

/// (dòng 1-based, cột 1-based theo ký tự) → vị trí LSP (dòng 0-based, cột UTF-16).
fn lsp_pos(text: &str, line: usize, col: usize) -> (usize, usize) {
    let l = text
        .split('\n')
        .nth(line - 1)
        .unwrap_or_else(|| panic!("không có dòng {line}"));
    let prefix: String = l.chars().take(col - 1).collect();
    assert_eq!(
        prefix.chars().count(),
        col - 1,
        "cột {col} vượt dòng {line}: {l:?}"
    );
    (line - 1, prefix.encode_utf16().count())
}

/// Ngược lại: vị trí LSP (dòng 0-based, cột UTF-16) → "L:C" 1-based theo ký tự.
fn human_pos(text: &str, line: usize, col16: usize) -> String {
    let l = text.split('\n').nth(line).unwrap_or("");
    let mut n16 = 0usize;
    let mut chars = 0usize;
    for ch in l.chars() {
        if n16 >= col16 {
            break;
        }
        n16 += ch.len_utf16();
        chars += 1;
    }
    format!("{}:{}", line + 1, chars + 1)
}

fn parse_lc(s: &str) -> (usize, usize) {
    let (l, c) = s
        .trim()
        .split_once(':')
        .unwrap_or_else(|| panic!("vị trí sai dạng: {s:?}"));
    (
        l.parse().unwrap_or_else(|_| panic!("dòng sai: {s:?}")),
        c.parse().unwrap_or_else(|_| panic!("cột sai: {s:?}")),
    )
}

fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).expect("tạo thư mục");
    for e in std::fs::read_dir(src).expect("đọc thư mục") {
        let p = e.expect("mục").path();
        if p.is_file() {
            std::fs::copy(&p, dst.join(p.file_name().expect("tên"))).expect("sao");
        }
    }
}

/// Mọi mẫu: (tên, thư mục tạm đã dựng sẵn với `main.gt`).
fn samples(tmp: &Path) -> Vec<(String, PathBuf)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/lsp");
    let mut names: Vec<PathBuf> = std::fs::read_dir(&root)
        .expect("thiếu tests/lsp")
        .map(|e| e.expect("mục").path())
        .collect();
    names.sort();
    let mut v = Vec::new();
    for p in names {
        let stem = p.file_stem().expect("tên").to_string_lossy().into_owned();
        let d = tmp.join(&stem);
        if p.is_dir() {
            copy_dir(&p, &d);
        } else if p.extension().is_some_and(|x| x == "gt") {
            std::fs::create_dir_all(&d).expect("tạo");
            std::fs::copy(&p, d.join("main.gt")).expect("sao");
        } else {
            continue;
        }
        v.push((stem, d));
    }
    v
}

#[test]
fn lsp_nav_samples() {
    let tmp = std::env::temp_dir().join(format!("gt-lsp-nav-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let all = samples(&tmp);
    // mỗi loại bắt buộc có (thiếu tệp ⇒ đỏ, như `corpus_e2e`)
    for need in [
        "01_local",
        "02_item_same_file",
        "03_item_other_file",
        "04_dup_name_files",
        "05_dup_name_modules",
        "06_method",
        "07_field",
        "08_expr_hover",
        "09_import_names",
        "10_label_len",
    ] {
        assert!(
            all.iter().any(|(n, _)| n == need),
            "thiếu mẫu tests/lsp/{need}"
        );
    }
    let mut s = Server::start();
    s.send(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}));
    let _ = s.recv();
    let mut failures: Vec<String> = Vec::new();
    let mut checked = 0usize;
    let mut id = 100;
    for (name, dir) in &all {
        let main = dir.join("main.gt");
        let text = std::fs::read_to_string(&main).expect("main.gt");
        let uri = format!("file://{}", main.display());
        s.send(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"grit","version":1,"text":text}}}));
        let p = s.recv();
        let bad: Vec<&Value> = p["params"]["diagnostics"]
            .as_array()
            .expect("mảng")
            .iter()
            .filter(|d| d["severity"] == 1)
            .collect();
        assert!(bad.is_empty(), "{name}: mẫu phải sạch lỗi: {p}");
        for raw in text.lines() {
            let Some(rest) = raw.strip_prefix("// lsp-") else {
                continue;
            };
            let (kind, rest) = rest
                .split_once(' ')
                .unwrap_or_else(|| panic!("{name}: dòng kỳ vọng sai: {raw}"));
            let (pos, want) = rest
                .split_once("=>")
                .unwrap_or_else(|| panic!("{name}: thiếu `=>`: {raw}"));
            let (line, col) = parse_lc(pos);
            let (l0, c16) = lsp_pos(&text, line, col);
            let want = want.trim();
            id += 1;
            let method = match kind {
                "hover" => "textDocument/hover",
                "def" => "textDocument/definition",
                k => panic!("{name}: loại kỳ vọng lạ `{k}`"),
            };
            s.send(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":{"textDocument":{"uri":uri},"position":{"line":l0,"character":c16}}}));
            let resp = s.recv();
            assert_eq!(resp["id"], id, "{name}: {raw}: {resp}");
            let res = &resp["result"];
            checked += 1;
            if kind == "hover" {
                if want == "none" {
                    if !res.is_null() {
                        failures.push(format!("{name}: {raw}\n   thực tế: {res}"));
                    }
                } else {
                    let md = res["contents"]["value"].as_str().unwrap_or("");
                    let ok = match want.strip_prefix('=') {
                        Some(exact) => md == exact.trim(),
                        None => md.contains(want),
                    };
                    if !ok {
                        failures.push(format!("{name}: {raw}\n   thực tế: {res}"));
                    }
                }
                continue;
            }
            // định nghĩa: `none` đòi `null` đúng nghĩa (không phải `[]`); ngược lại so TẬP vị trí đầu tên, đúng số lượng
            if want == "none" {
                if !res.is_null() {
                    failures.push(format!("{name}: {raw}\n   thực tế: {res}"));
                }
                continue;
            }
            let mut got: Vec<String> = Vec::new();
            for loc in res.as_array().map_or(&[][..], Vec::as_slice) {
                let u = loc["uri"].as_str().unwrap_or("");
                let file = u.rsplit('/').next().unwrap_or("");
                let ftext = std::fs::read_to_string(dir.join(file)).unwrap_or_default();
                let sl = usize::try_from(loc["range"]["start"]["line"].as_u64().unwrap_or(0))
                    .unwrap_or(0);
                let sc = usize::try_from(loc["range"]["start"]["character"].as_u64().unwrap_or(0))
                    .unwrap_or(0);
                let tag = if file == "main.gt" { "-" } else { file };
                got.push(format!("{tag}:{}", human_pos(&ftext, sl, sc)));
            }
            got.sort();
            let mut exp: Vec<String> = if want == "none" {
                Vec::new()
            } else {
                want.split('|').map(|x| x.trim().to_string()).collect()
            };
            exp.sort();
            if got != exp {
                failures.push(format!(
                    "{name}: {raw}\n   thực tế: {got:?}\n   kỳ vọng: {exp:?}"
                ));
            }
        }
    }
    s.send(&json!({"jsonrpc":"2.0","id":9999,"method":"shutdown"}));
    let _ = s.recv();
    s.send(&json!({"jsonrpc":"2.0","method":"exit"}));
    let _ = s.child.wait();
    let _ = std::fs::remove_dir_all(&tmp);
    assert!(checked >= 40, "quá ít kỳ vọng được kiểm: {checked}");
    assert!(
        failures.is_empty(),
        "{} / {checked} kỳ vọng sai:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
