//! `gritc lsp` (Seed 1.0 S6): máy chủ LSP TỐI THIỂU qua stdio (JSON-RPC, khung `Content-Length`).
//! Có: `initialize`/`shutdown`/`exit`, đồng bộ TOÀN VĂN (`didOpen`/`didChange`/`didSave`/`didClose`), `publishDiagnostics` (mỗi chẩn đoán gritc = một chẩn đoán LSP; chỉ MÃ và vị trí
//! là giao diện đóng băng), `textDocument/formatting` (gt-fmt, toàn tài liệu). `textDocument/hover` (trên chẩn đoán: thông điệp + tài liệu `gritc explain`; trên MỌI biểu thức
//! hoặc chỗ khai báo biến cục bộ: KIỂU do M4 suy), `definition` (bước 3: theo `Res` của `gt-resolve` và bảng kiểu của `gt-types`, KHÔNG so theo tên — biến cục bộ, item
//! ĐÚNG MỘT vị trí kể cả khi trùng tên ở module/tệp khác, biến thể, phương thức `x.m()`/`Kiểu::m`, trường `x.f`/`S { f: … }`, đường dẫn `⇲`), `documentSymbol`.
//! KHÔNG có: hoàn thành mã, đổi tên, sửa nhanh. Không phân giải được ⇒ `null` (không đoán). Ngoài phạm vi: trường của kiểu prelude/tuple, trường qua deref thông minh.
//! LSP CHỈ HIỂN THỊ: dữ liệu lấy từ `check`/`resolve` của gritc; không có đường nào đổi phán quyết.
//! Nguồn kiểm: tài liệu đang mở (bộ đệm) + các tệp `.gt` cùng thư mục trên đĩa (gói Rig: `src/`) + gói `std` nếu tìm thấy (`GRIT_STD` hoặc `lib/std` cạnh `gritc`).
//! Vị trí LSP là (dòng 0-based, cột UTF-16) tính từ offset BYTE của gritc.
//!
//! CỨNG HOÁ CHỐNG SẬP (docs/LSP_DESIGN.md mục 5 bước 1, Q-LSP3/Q-LSP4) — fail-closed:
//! - [`serve`] tách khỏi stdin/stdout (tiêm `Host`: checker + ngân sách) để kiểm thử E2E; [`run`] chỉ gọi nó.
//! - Luồng chính CHỈ đọc/ghi khung và xử lý yêu cầu nhanh; MỌI lần kiểm chạy ở luồng nền (sửa liên tiếp cùng `uri` được GỘP: chỉ bản mới nhất được kiểm).
//!   Mỗi lần kiểm/phân giải/kiểu/định dạng chạy trong luồng riêng có stack lớn (`gt_stack::run_with_big_stack`, bắt panic) với ngân sách `T_CHECK`.
//! - Chưa kiểm xong (quá ngân sách, panic, quá nhiều lần kiểm đang treo) ⇒ publish `E9901` mức Error — KHÔNG BAO GIỜ `[]` (`[]` nghĩa là "sạch").
//! - Khung đúng mà JSON hỏng ⇒ `-32700` (id null) rồi chạy tiếp; tham số `position`/`uri` sai ⇒ `-32602`; yêu cầu trước `initialize` ⇒ `-32002`.
//!   Lỗi KHUNG (thiếu/quá trần `Content-Length`, tiêu đề quá dài/nhiều, thân bị cắt) ⇒ thoát mã 1 (không đồng bộ lại được luồng byte).
//! - Bộ nhớ: tối đa [`MAX_DOCS`] tài liệu mở và [`MAX_TOTAL_BYTES`] byte; vượt ⇒ tài liệu bị từ chối bằng `E9901`.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
use crate::pipeline::{Options, Watch, check_watched};
use gt_diag::{Diagnostic, Level};
use gt_resolve::SourceInput;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Trần một thông điệp LSP (V3-37): tệp nguồn Grit tối đa vài MiB; 64 MiB là dư.
const MAX_MSG_BYTES: usize = 64 * 1024 * 1024;
/// Trần một dòng tiêu đề (`Content-Length: …`).
const MAX_HEADER_LINE: u64 = 8 * 1024;
/// Trần SỐ dòng tiêu đề của một thông điệp (V4-32): LSP chỉ có `Content-Length` và `Content-Type`; vượt ⇒ lỗi khung (máy chủ thoát mã 1), không đọc vô hạn.
const MAX_HEADER_LINES: usize = 64;
/// Ngân sách một lần kiểm/phân giải (Q-LSP4): quá ⇒ `E9901` "chưa kiểm xong". Đo thật: docs/HISTORY.md (mục LSP bước 1).
pub const T_CHECK: Duration = Duration::from_secs(10);
/// Lần kiểm lâu hơn chừng này ⇒ publish trước phần đã kiểm xong (kèm ghi chú phần CHƯA kiểm), rồi publish tiếp khi có thêm.
const T_PARTIAL: Duration = Duration::from_millis(1500);
/// Số tài liệu mở tối đa (Q-LSP4); tài liệu thứ `MAX_DOCS + 1` bị từ chối bằng `E9901`.
pub const MAX_DOCS: usize = 256;
/// Tổng byte văn bản các tài liệu mở tối đa (Q-LSP4, = `MAX_MSG_BYTES`).
pub const MAX_TOTAL_BYTES: usize = 64 * 1024 * 1024;
/// Số lần kiểm TREO (quá ngân sách mà luồng chưa kết thúc) tối đa cùng lúc; vượt ⇒ từ chối kiểm mới (`E9901`) thay vì chất đống luồng.
const MAX_RUNNING_JOBS: usize = 4;

/// Đọc MỘT khung: trả thân thô (chưa phân tích JSON). `Ok(None)` = hết đầu vào. `Err` = lỗi KHUNG (không đồng bộ lại được).
fn read_frame(r: &mut impl BufRead) -> std::io::Result<Option<Vec<u8>>> {
    let bad = |m: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, m.to_string());
    let mut len: Option<usize> = None;
    let mut lines = 0usize;
    loop {
        lines += 1;
        if lines > MAX_HEADER_LINES {
            return Err(bad("quá nhiều dòng tiêu đề"));
        }
        let mut line = String::new();
        // V3-37: dòng tiêu đề không trần ⇒ một máy khách độc hại làm hết bộ nhớ; chặn ở MAX_HEADER_LINE
        let n = std::io::Read::take(&mut *r, MAX_HEADER_LINE).read_line(&mut line)?;
        if n == 0 && lines == 1 {
            return Ok(None);
        }
        if n as u64 >= MAX_HEADER_LINE && !line.ends_with('\n') {
            return Err(bad("dòng tiêu đề quá dài"));
        }
        if !line.ends_with('\n') {
            return Err(bad("tiêu đề bị cắt"));
        }
        let l = line.trim_end();
        if l.is_empty() {
            break;
        }
        if let Some((name, v)) = l.split_once(':')
            && name.eq_ignore_ascii_case("Content-Length")
        {
            let value = v
                .trim()
                .parse()
                .map_err(|_| bad("Content-Length không hợp lệ"))?;
            if len.replace(value).is_some_and(|old| old != value) {
                return Err(bad("Content-Length mâu thuẫn"));
            }
        }
    }
    let Some(n) = len else {
        return Err(bad("thiếu Content-Length"));
    };
    // V3-37: `vec![0u8; n]` với n tuỳ ý ⇒ OOM/abort; từ chối vượt trần, và đọc qua `take` để bộ nhớ chỉ lớn theo dữ liệu THỰC nhận
    if n > MAX_MSG_BYTES {
        return Err(bad("Content-Length vượt trần"));
    }
    let mut buf = Vec::new();
    std::io::Read::take(&mut *r, n as u64).read_to_end(&mut buf)?;
    if buf.len() != n {
        return Err(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "thân thông điệp bị cắt",
        ));
    }
    Ok(Some(buf))
}

fn send(w: &mut impl Write, v: &Value) -> std::io::Result<()> {
    let body = v.to_string();
    write!(w, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
    w.flush()
}

/// (dòng 0-based, cột UTF-16) của offset byte `off` trong `text` (offset quá cuối ⇒ kẹp về cuối; giữa ký tự ⇒ lùi về đầu ký tự)
fn position(text: &str, off: usize) -> (usize, usize) {
    let mut off = off.min(text.len());
    while off > 0 && !text.is_char_boundary(off) {
        off -= 1;
    }
    let before = text.get(..off).unwrap_or("");
    let line = before.matches('\n').count();
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    let col: usize = before
        .get(start..)
        .unwrap_or("")
        .chars()
        .map(char::len_utf16)
        .sum();
    (line, col)
}

fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest
        .strip_prefix("localhost")
        .filter(|p| p.starts_with('/'))
        .unwrap_or(rest);
    let b = rest.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(&c) = b.get(i) {
        if c == b'%'
            && let Some(h) = b.get(i + 1..i + 3)
            && let Some(v) = std::str::from_utf8(h)
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(c);
        i += 1;
    }
    let mut path = String::from_utf8(out).ok()?;
    // FB-G2-06c (Gemini R2): `file:///c:/Users/x.gt` ⇒ `/c:/Users/x.gt`; trên Windows bỏ dấu `/` đứng trước ký tự ổ đĩa
    if cfg!(windows)
        && let [b'/', d, b':', ..] = path.as_bytes()
        && d.is_ascii_alphabetic()
    {
        path.remove(0);
    }
    Some(PathBuf::from(path))
}

// Kiểm trước khi mở (tránh FIFO), kiểm lại trên handle và chặn cả tệp đang lớn lên.
fn read_regular(path: &Path, remaining: &mut usize) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > *remaining as u64 {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    file.take(*remaining as u64 + 1)
        .read_to_string(&mut text)
        .ok()?;
    *remaining = remaining.checked_sub(text.len())?;
    Some(text)
}

// Đọc rig.toml gần nhất một lần cho cả edition và phụ thuộc std.
fn project(path: &Path, remaining: &mut usize) -> Option<(u32, bool)> {
    for d in path.ancestors().skip(1) {
        let toml = d.join("rig.toml");
        if !toml.try_exists().ok()? || toml.is_dir() {
            continue;
        }
        let text = read_regular(&toml, remaining)?;
        let edition = text
            .lines()
            .find_map(|line| {
                line.split('#')
                    .next()?
                    .trim()
                    .strip_prefix("edition")?
                    .trim_start()
                    .strip_prefix('=')?
                    .trim()
                    .parse::<u32>()
                    .ok()
            })
            .unwrap_or(1);
        let std = text.lines().any(|l| {
            l.trim()
                .strip_prefix("std")
                .is_some_and(|r| r.trim_start().starts_with('='))
        });
        return Some((edition, std));
    }
    Some((1, false))
}

fn find_std() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("GRIT_STD") {
        let p = PathBuf::from(p);
        return p.join("rig.toml").is_file().then_some(p.join("src"));
    }
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .skip(1)
        .map(|d| d.join("lib").join("std"))
        .find(|c| c.join("rig.toml").is_file())
        .map(|c| c.join("src"))
}

fn file_name(path: &Path) -> String {
    // FB-G2-06a (Gemini R2): tên tệp là tên module — qua cùng phép ánh xạ của `gritc check` (`my-app.gt`, `123.gt` không còn E9901 BadModuleName)
    gt_resolve::module_file_name_for(&path.file_name().map_or_else(
        || "main.gt".to_string(),
        |n| n.to_string_lossy().into_owned(),
    ))
}

/// Thêm mọi tệp `.gt` của `dir` chưa có trong `paths`. Trùng TÊN MODULE với tệp khác thì vẫn thêm: `check` từ chối như `gritc check` (FB-LSPZ-1).
fn add_dir(
    dir: &Path,
    inputs: &mut Vec<SourceInput>,
    paths: &mut Vec<PathBuf>,
    remaining: &mut usize,
) -> Option<()> {
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(()),
        Err(_) => return None,
    };
    let mut names = Vec::new();
    for entry in rd {
        let p = PathBuf::from(entry.ok()?.file_name());
        if p.extension().is_some_and(|x| x == "gt") {
            *remaining = remaining.checked_sub(p.file_name()?.len())?;
            names.push(p);
        }
    }
    names.sort();
    for p in names {
        let full = dir.join(&p);
        if !paths.contains(&full) {
            inputs.push(SourceInput {
                name: file_name(&p),
                text: read_regular(&full, remaining)?,
            });
            paths.push(full);
        }
    }
    Some(())
}

/// Ảnh chụp đầu vào kiểm của MỘT tài liệu: (tên tệp, văn bản, danh sách đầu vào, edition).
struct Snap {
    me: String,
    text: String,
    inputs: Vec<SourceInput>,
    /// tệp thật của từng phần tử `inputs`
    paths: Vec<PathBuf>,
    edition: u32,
}

/// Một tài liệu đang mở: văn bản + số thế hệ (tăng mỗi lần đổi; publish chỉ hợp lệ nếu thế hệ vẫn khớp).
#[derive(Clone)]
struct Doc {
    // None: mất đồng bộ, chỉ bản đầy đủ tiếp theo mới khôi phục được.
    text: Option<Arc<str>>,
    gen_no: u64,
}

/// Dựng đầu vào kiểm cho tài liệu `uri`.
fn build_inputs(uri: &str, docs: &BTreeMap<String, Doc>) -> Option<Snap> {
    let path = uri_to_path(uri)?;
    let mut remaining = MAX_TOTAL_BYTES;
    for (u, doc) in docs {
        if uri_to_path(u)?.parent() != path.parent() {
            continue;
        }
        remaining = remaining.checked_sub(u.len() + doc.text.as_deref().map_or(0, str::len))?;
    }
    let (edition, std) = project(&path, &mut remaining)?;
    let me = file_name(&path);
    let mut inputs: Vec<SourceInput> = Vec::new();
    let text = docs.get(uri)?.text.as_deref()?.to_owned();
    inputs.push(SourceInput {
        name: me.clone(),
        text: text.clone(),
    });
    let mut paths = vec![path.clone()];
    // bộ đệm đang mở khác cùng thư mục, rồi tệp trên đĩa, rồi gói std
    if let Some(dir) = path.parent() {
        for (u, d) in docs {
            if let Some(p) = uri_to_path(u)
                && p.parent() == Some(dir)
                && p.extension().is_some_and(|x| x == "gt")
                && !paths.contains(&p)
            {
                inputs.push(SourceInput {
                    name: file_name(&p),
                    text: d.text.as_deref()?.to_owned(),
                });
                paths.push(p);
            }
        }
        add_dir(dir, &mut inputs, &mut paths, &mut remaining)?;
    }
    if std && let Some(std_dir) = find_std() {
        add_dir(&std_dir, &mut inputs, &mut paths, &mut remaining)?;
    }
    Some(Snap {
        me,
        text,
        inputs,
        paths,
        edition,
    })
}

/// Chẩn đoán THÔ: (đầu byte, cuối byte, mức, mã, thông điệp).
pub type RawDiag = (usize, usize, Level, String, String);

/// Phần đã kiểm xong của một lần kiểm đang chạy: chẩn đoán của chính tài liệu + mô tả phần đã và CHƯA kiểm.
#[derive(Clone)]
pub struct Partial {
    pub checked: &'static str,
    pub unchecked: &'static str,
    pub diags: Vec<RawDiag>,
}

#[derive(Default)]
struct ProgressState {
    cancel: AtomicBool,
    seq: AtomicUsize,
    latest: Mutex<Option<Partial>>,
}

/// Kênh giữa máy chủ và MỘT lần kiểm: checker báo phần đã xong; máy chủ yêu cầu dừng khi kết quả không còn cần.
#[derive(Clone, Default)]
pub struct Progress(Arc<ProgressState>);

impl Progress {
    pub fn report(&self, part: Partial) {
        *lock(&self.0.latest) = Some(part);
        self.0.seq.fetch_add(1, Ordering::SeqCst);
    }

    #[must_use]
    pub fn cancelled(&self) -> bool {
        self.0.cancel.load(Ordering::SeqCst)
    }

    fn cancel(&self) {
        self.0.cancel.store(true, Ordering::SeqCst);
    }

    fn seq(&self) -> usize {
        self.0.seq.load(Ordering::SeqCst)
    }

    fn latest(&self) -> Option<Partial> {
        lock(&self.0.latest).clone()
    }
}

/// Hàm kiểm: (tên tệp của tài liệu, đầu vào, edition, kênh tiến độ) ⇒ chẩn đoán thô CỦA CHÍNH tài liệu. Phải tự bảo đảm "không im lặng": lỗi nội bộ ⇒ `E9901`.
pub type CheckFn = dyn Fn(&str, &[SourceInput], u32, &Progress) -> Vec<RawDiag> + Send + Sync;

/// Phụ thuộc tiêm vào [`serve`]: hàm kiểm + ngân sách thời gian một lần kiểm. Bản chuẩn: [`Host::standard`] (`pipeline::check`, [`T_CHECK`]).
/// Kiểm thử tiêm checker chậm/panic để chứng minh `E9901` (không `[]`).
pub struct Host {
    check: Arc<CheckFn>,
    t_check: Duration,
    t_partial: Duration,
}

impl Host {
    pub fn new(
        check: impl Fn(&str, &[SourceInput], u32) -> Vec<RawDiag> + Send + Sync + 'static,
        t_check: Duration,
    ) -> Host {
        Host::watched(
            move |me, inputs, edition, _| check(me, inputs, edition),
            t_check,
            T_PARTIAL,
        )
    }

    /// Như [`Host::new`] nhưng checker báo được phần đã xong; `t_partial` = chờ bao lâu trước khi publish phần đó.
    pub fn watched(
        check: impl Fn(&str, &[SourceInput], u32, &Progress) -> Vec<RawDiag> + Send + Sync + 'static,
        t_check: Duration,
        t_partial: Duration,
    ) -> Host {
        Host {
            check: Arc::new(check),
            t_check,
            t_partial,
        }
    }

    pub fn standard() -> Host {
        let last = Mutex::new(None);
        Host::watched(
            move |me, inputs, edition, progress| {
                raw_diagnostics(&last, me, inputs, edition, progress)
            },
            T_CHECK,
            T_PARTIAL,
        )
    }
}

fn e9901(message: String) -> RawDiag {
    (0, 0, Level::Error, "E9901".to_string(), message)
}

/// Chẩn đoán của CẢ chương trình ⇒ phần của tài liệu `me`.
fn own_diags(me: &str, all: &[Diagnostic]) -> Vec<RawDiag> {
    let mut v: Vec<RawDiag> = all
        .iter()
        .filter(|d| d.file == me)
        .map(|d| {
            (
                d.span.start as usize,
                d.span.end as usize,
                d.level,
                d.code.as_str().to_string(),
                std::iter::once(&d.message)
                    .chain(&d.notes)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
        })
        .collect();
    // FB-G2-05 (Gemini R2): lỗi ở tệp KHÁC (vd `std` đồng nạp) có thể dừng pass sớm ⇒ chẩn đoán của chính tài liệu biến mất và IDE báo "0 lỗi" trên mã sai.
    // Không được im lặng: nêu rõ lỗi chặn đầu tiên ở tệp khác (fail-closed, mức Error).
    if let Some(d) = all.iter().find(|d| d.file != me && d.level == Level::Error) {
        v.push(e9901(format!(
            "chẩn đoán của tài liệu này CÓ THỂ THIẾU: lỗi {} ở tệp `{}` đã chặn kiểm: {}",
            d.code.as_str(),
            d.file,
            d.message
        )));
    }
    v
}

/// Kết quả của lần kiểm gần nhất, khoá là TOÀN BỘ đầu vào (tên và văn bản từng tệp) cùng edition. So sánh từng byte, không băm:
/// khoá khớp nghĩa là `pipeline::check` được gọi với đúng đầu vào đó, nên không thể hiện kết quả cũ. Dùng khi một phím làm nhiều
/// tài liệu cùng gói được kiểm lại, và cho `hover`.
struct Cached {
    edition: u32,
    inputs: Vec<(String, String)>,
    diags: Vec<Diagnostic>,
}

struct LspWatch<'a> {
    me: &'a str,
    progress: &'a Progress,
}

impl Watch for LspWatch<'_> {
    fn cancelled(&self) -> bool {
        self.progress.cancelled()
    }

    fn reached(&self, checked: &'static str, unchecked: &'static str, so_far: &[Diagnostic]) {
        self.progress.report(Partial {
            checked,
            unchecked,
            diags: own_diags(self.me, so_far),
        });
    }
}

/// Chẩn đoán THÔ của chính tài liệu. Lỗi nội bộ của `check` KHÔNG được nuốt: thành chẩn đoán E9901 (FAIL_OPEN_AUDIT G2.1.b).
fn raw_diagnostics(
    last: &Mutex<Option<Cached>>,
    me: &str,
    inputs: &[SourceInput],
    edition: u32,
    progress: &Progress,
) -> Vec<RawDiag> {
    let mut key: Vec<(&str, &str)> = inputs
        .iter()
        .map(|i| (i.name.as_str(), i.text.as_str()))
        .collect();
    key.sort_unstable();
    if let Some(c) = lock(last).as_ref()
        && c.edition == edition
        && c.inputs
            .iter()
            .map(|(n, t)| (n.as_str(), t.as_str()))
            .eq(key.iter().copied())
    {
        return own_diags(me, &c.diags);
    }
    let opts = Options {
        edition,
        ..Options::default()
    };
    match check_watched(inputs, &opts, &LspWatch { me, progress }) {
        // lần kiểm bị huỷ thiếu pass: không phải kết quả, không lưu (máy chủ cũng bỏ nó vì tài liệu đã đổi)
        Ok(_) if progress.cancelled() => vec![e9901(
            "lần kiểm này bị huỷ giữa chừng: tài liệu CHƯA được kiểm (không phải 'sạch')".into(),
        )],
        Ok(res) => {
            let diags = res.report.diagnostics;
            let v = own_diags(me, &diags);
            // lỗi nội bộ có thể là nhất thời (không tạo được luồng): không lưu
            if diags.iter().all(|d| d.code.as_str() != "E9901") {
                *lock(last) = Some(Cached {
                    edition,
                    inputs: key
                        .into_iter()
                        .map(|(n, t)| (n.to_owned(), t.to_owned()))
                        .collect(),
                    diags,
                });
            }
            v
        }
        Err(e) => vec![e9901(format!("gritc không kiểm được tài liệu này: {e}"))],
    }
}

/// Chẩn đoán thô ⇒ chẩn đoán LSP (đổi offset byte ⇒ dòng/cột UTF-16 theo `text`).
fn lsp_diag(text: &str, (s, e, level, code, message): RawDiag) -> Value {
    let (sl, sc) = position(text, s);
    let (el, ec) = position(text, e);
    let sev = match level {
        Level::Error => 1,
        Level::Warn => 2,
        Level::Note => 3,
    };
    json!({
        "range": {"start": {"line": sl, "character": sc}, "end": {"line": el, "character": ec}},
        "severity": sev,
        "code": code,
        "source": "gritc",
        "message": message,
    })
}

/// offset byte của (dòng 0-based, cột UTF-16); `None` nếu ngoài văn bản
fn offset_of(text: &str, line: usize, col16: usize) -> Option<usize> {
    let mut start = 0usize;
    for _ in 0..line {
        start += text.get(start..)?.find('\n')? + 1;
    }
    let mut c = 0usize;
    for (i, ch) in text.get(start..)?.char_indices() {
        if matches!(ch, '\n' | '\r') || c + ch.len_utf16() > col16 {
            return Some(start + i);
        }
        c += ch.len_utf16();
    }
    Some(text.len())
}

/// `textDocument/hover`: vị trí nằm trong một chẩn đoán ⇒ thông điệp + tài liệu `gritc explain <mã>`; ngược lại `null`. CHỈ HIỂN THỊ.
fn hover_core(
    check: &CheckFn,
    known: Option<Vec<RawDiag>>,
    progress: &Progress,
    snap: &Snap,
    line: usize,
    col: usize,
) -> Value {
    let Some(off) = offset_of(&snap.text, line, col) else {
        return Value::Null;
    };
    // chẩn đoán của đúng bản này đã publish ⇒ dùng lại: dự án lớn không phải kiểm lại cho mỗi lần di chuột
    let all = known.unwrap_or_else(|| {
        let raws = check(&snap.me, &snap.inputs, snap.edition, progress);
        let early = progress.latest().filter(|_| progress.cancelled());
        early.map_or(raws, |part| part.diags)
    });
    let hits: Vec<RawDiag> = all
        .into_iter()
        .filter(|(s, e, ..)| *s <= off && (off < *e || (*s == *e && off == *s)))
        .collect();
    let ty_line = type_at(snap, off);
    if hits.is_empty() {
        return match ty_line {
            Some(t) => json!({"contents": {"kind": "markdown", "value": t}}),
            None => Value::Null,
        };
    }
    let mut md = String::new();
    if let Some(t) = ty_line {
        md.push_str(&t);
        md.push_str("\n\n---\n");
    }
    for (_, _, _, code, msg) in &hits {
        md.push_str(&format!("**{code}** — {msg}\n\n"));
        match crate::cli::explain_text(code) {
            Some(doc) => md.push_str(doc),
            None => md.push_str(&format!("(chưa có tài liệu `gritc explain {code}`)")),
        }
        md.push_str("\n\n---\n");
    }
    json!({"contents": {"kind": "markdown", "value": md}})
}

fn path_to_uri(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file://");
    if !s.starts_with('/') {
        out.push('/');
    }
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~:".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Chạy `gt-resolve` trên đầu vào (tên tệp qua cùng phép ánh xạ module của cli): (kết quả, tên module theo chỉ số đầu vào).
/// CHỈ gọi trong luồng stack lớn có ngân sách (xem `Jobs::run`).
fn resolve_inputs(
    inputs: &[SourceInput],
    edition: u32,
) -> Option<(gt_resolve::ResolveOutput, Vec<String>)> {
    let prelude = gt_resolve::Prelude::from_source(&crate::pipeline::prelude_text()).ok()?;
    let mapped: Vec<SourceInput> = inputs
        .iter()
        .map(|i| SourceInput {
            name: gt_resolve::module_file_name_for(&i.name),
            text: i.text.clone(),
        })
        .collect();
    let mods: Vec<String> = mapped
        .iter()
        .map(|i| i.name.strip_suffix(".gt").unwrap_or(&i.name).to_string())
        .collect();
    let out = gt_resolve::resolve_program_with_edition(&mapped, &prelude, edition).ok()?;
    Some((out, mods))
}

fn range_json(text: &str, s: usize, e: usize) -> Value {
    let (sl, sc) = position(text, s);
    let (el, ec) = position(text, e);
    json!({"start": {"line": sl, "character": sc}, "end": {"line": el, "character": ec}})
}

/// Chạy giải tên + kiểm kiểu (M3/M4) trên đầu vào để HIỂN THỊ: (kết quả, tên module theo chỉ số đầu vào; phần tử đầu = chính tài liệu).
/// Lỗi giải tên ⇒ bảng kiểu rỗng nhưng `resolve` vẫn dùng được (định nghĩa item/biến cục bộ vẫn chạy). CHỈ gọi trong luồng stack lớn có ngân sách (xem `Jobs::run`).
fn analyze(inputs: &[SourceInput], edition: u32) -> Option<(gt_types::TypesOutput, Vec<String>)> {
    let prelude = gt_resolve::Prelude::from_source(&crate::pipeline::prelude_text()).ok()?;
    let mapped: Vec<SourceInput> = inputs
        .iter()
        .map(|i| SourceInput {
            name: gt_resolve::module_file_name_for(&i.name),
            text: i.text.clone(),
        })
        .collect();
    let mods: Vec<String> = mapped
        .iter()
        .map(|i| i.name.strip_suffix(".gt").unwrap_or(&i.name).to_string())
        .collect();
    let t = gt_types::check_program_with_edition(&mapped, &prelude, edition).ok()?;
    Some((t, mods))
}

/// Một vị trí định nghĩa: tên MODULE (theo `module_names`) + khoảng byte của tên trong văn bản của module đó.
#[derive(Clone, PartialEq, Eq)]
struct Loc {
    module: String,
    start: usize,
    end: usize,
}

/// Chỉ mục các item/hàm của MỌI tệp người dùng theo `NodeId` (để đi từ `Def.node`, `MethodRes`, `CallTarget` tới tên được khai báo). Chỉ đọc.
struct Index<'a> {
    items: BTreeMap<gt_ast::NodeId, (usize, &'a gt_ast::Item)>,
    fns: BTreeMap<gt_ast::NodeId, (usize, usize, usize)>,
}

impl<'a> Index<'a> {
    fn new(programs: &'a [gt_ast::Program]) -> Index<'a> {
        let mut ix = Index {
            items: BTreeMap::new(),
            fns: BTreeMap::new(),
        };
        for (k, p) in programs.iter().enumerate() {
            ix.add(k, &p.items);
        }
        ix
    }

    fn name(&mut self, k: usize, node: gt_ast::NodeId, n: &gt_ast::Ident) {
        self.fns
            .insert(node, (k, n.span.start as usize, n.span.end as usize));
    }

    fn add(&mut self, k: usize, items: &'a [gt_ast::Item]) {
        use gt_ast::ItemKind as K;
        for it in items {
            self.items.insert(it.id, (k, it));
            match &it.kind {
                K::Fn(f) => self.name(k, it.id, &f.sig.name),
                K::Impl(i) => {
                    for m in &i.members {
                        self.name(k, m.id, &m.func.sig.name);
                    }
                }
                K::Trait(t) => {
                    for m in &t.members {
                        self.name(k, m.id, &m.sig.name);
                    }
                }
                K::Mod(m) => self.add(k, &m.items),
                K::Struct(_)
                | K::Enum(_)
                | K::Use(_)
                | K::TypeAlias(_)
                | K::Const(_)
                | K::Static(_) => {}
            }
        }
    }
}

fn loc_of_def(out: &gt_resolve::ResolveOutput, d: gt_resolve::DefId) -> Option<Loc> {
    let def = out.defs.get(d.index())?;
    if def.path.starts_with("$prelude") {
        return None;
    }
    Some(Loc {
        module: out.module_names.get(def.file.index())?.clone(),
        start: def.name_span.start as usize,
        end: def.name_span.end as usize,
    })
}

/// Tổ tiên cách `levels` bậc theo `Def.parent` (module/enum chứa).
fn ancestor(
    out: &gt_resolve::ResolveOutput,
    mut d: gt_resolve::DefId,
    levels: usize,
) -> Option<gt_resolve::DefId> {
    for _ in 0..levels {
        d = out.defs.get(d.index())?.parent?;
    }
    Some(d)
}

fn loc_of_fn(out: &gt_resolve::ResolveOutput, ix: &Index<'_>, node: gt_ast::NodeId) -> Option<Loc> {
    let (k, s, e) = *ix.fns.get(&node)?;
    Some(Loc {
        module: out.module_names.get(k)?.clone(),
        start: s,
        end: e,
    })
}

/// Hàm kết hợp `Kiểu::tên` (đường dẫn biểu thức `expr`): chỗ dùng đã giải (`sites`) cho đích chính xác; thiếu ⇒ mọi thành viên cùng tên của impl cho ĐÚNG kiểu đó.
fn assoc_targets(
    t: &gt_types::TypesOutput,
    ix: &Index<'_>,
    expr: Option<gt_ast::NodeId>,
    base: gt_resolve::DefId,
    member: &str,
) -> Vec<Loc> {
    let out = &t.resolve;
    if let Some(gt_types::CallTarget::Fn(n)) = expr.and_then(|e| t.sites.get(&e)).map(|s| &s.target)
    {
        return loc_of_fn(out, ix, *n).into_iter().collect();
    }
    t.db.impls
        .iter()
        .filter(|i| matches!(&i.self_ty, gt_types::Ty::Adt(d, _) if *d == base))
        .flat_map(|i| i.members.iter())
        .filter(|m| m.name == member)
        .filter_map(|m| loc_of_fn(out, ix, m.node))
        .collect()
}

/// Phương thức `x.m(…)`: đích của lời gọi `call` (impl cụ thể, hoặc khai báo trong trait khi gọi qua ràng buộc).
fn method_targets(t: &gt_types::TypesOutput, ix: &Index<'_>, call: gt_ast::NodeId) -> Vec<Loc> {
    let out = &t.resolve;
    let Some(site) = t.sites.get(&call) else {
        return Vec::new();
    };
    match &site.target {
        gt_types::CallTarget::Fn(n) => loc_of_fn(out, ix, *n).into_iter().collect(),
        gt_types::CallTarget::TraitMethod {
            trait_def, member, ..
        } => {
            let Some(def) = out.defs.get(trait_def.index()) else {
                return Vec::new();
            };
            let Some((k, item)) = ix.items.get(&def.node) else {
                return Vec::new();
            };
            let gt_ast::ItemKind::Trait(tr) = &item.kind else {
                return Vec::new();
            };
            let (Some(m), Some(module)) = (tr.members.get(*member), out.module_names.get(*k))
            else {
                return Vec::new();
            };
            vec![Loc {
                module: module.clone(),
                start: m.sig.name.span.start as usize,
                end: m.sig.name.span.end as usize,
            }]
        }
    }
}

/// Trường `tên` của struct mà `ty` chỉ tới (bóc `&`/`&!`); kiểu không phải struct của người dùng ⇒ rỗng.
fn field_targets(
    t: &gt_types::TypesOutput,
    ix: &Index<'_>,
    ty: Option<&gt_types::Ty>,
    name: &str,
) -> Vec<Loc> {
    let out = &t.resolve;
    let mut ty = ty;
    while let Some(gt_types::Ty::Ref(_, inner)) = ty {
        ty = Some(inner);
    }
    let Some(gt_types::Ty::Adt(d, _)) = ty else {
        return Vec::new();
    };
    let Some(def) = out.defs.get(d.index()) else {
        return Vec::new();
    };
    let Some((k, item)) = ix.items.get(&def.node) else {
        return Vec::new();
    };
    let gt_ast::ItemKind::Struct(s) = &item.kind else {
        return Vec::new();
    };
    let (Some(f), Some(module)) = (
        s.fields.iter().find(|f| f.name.name == name),
        out.module_names.get(*k),
    ) else {
        return Vec::new();
    };
    vec![Loc {
        module: module.clone(),
        start: f.name.span.start as usize,
        end: f.name.span.end as usize,
    }]
}

/// Đích của đoạn thứ `k` (trong `n` đoạn) của đường dẫn `pid`, theo `Res` do `gt-resolve` ghi — KHÔNG so theo tên.
fn path_targets(
    t: &gt_types::TypesOutput,
    ix: &Index<'_>,
    sp: &AstSpans,
    my_mod: &str,
    (pid, k, n): (gt_ast::NodeId, usize, usize),
) -> Vec<Loc> {
    use gt_resolve::Res;
    let out = &t.resolve;
    match out.uses.get(&pid) {
        Some(Res::Local(lid)) => sp
            .decls
            .iter()
            .find(|(_, _, d)| out.decls.get(d) == Some(lid))
            .map(|(s, e, _)| Loc {
                module: my_mod.to_string(),
                start: *s,
                end: *e,
            })
            .into_iter()
            .collect(),
        Some(Res::Def(d)) => ancestor(out, *d, n.saturating_sub(1 + k))
            .and_then(|a| loc_of_def(out, a))
            .into_iter()
            .collect(),
        Some(Res::Assoc { base, member }) => {
            let Res::Def(bd) = &**base else {
                return Vec::new();
            };
            if k + 1 == n {
                assoc_targets(t, ix, sp.path_expr.get(&pid).copied(), *bd, member)
            } else {
                ancestor(out, *bd, n.saturating_sub(2 + k))
                    .and_then(|a| loc_of_def(out, a))
                    .into_iter()
                    .collect()
            }
        }
        _ => Vec::new(),
    }
}

/// Đường dẫn của `⇲` không có `Res` riêng: khớp ĐÚNG đường dẫn đủ tên (`module::tên` từ gốc, hoặc tương đối với module của tài liệu); đúng MỘT def mới trả.
fn import_targets(out: &gt_resolve::ResolveOutput, my_mod: &str, joined: &str) -> Vec<Loc> {
    for cand in [joined.to_string(), format!("{my_mod}::{joined}")] {
        let hits: Vec<gt_resolve::DefId> = out
            .defs
            .iter()
            .enumerate()
            .filter(|(_, d)| d.path == cand)
            .map(|(i, _)| gt_resolve::DefId::from_index(i))
            .collect();
        if let [d] = hits.as_slice() {
            return loc_of_def(out, *d).into_iter().collect();
        }
    }
    Vec::new()
}

/// Mọi vị trí định nghĩa của con trỏ `off` (theo thứ tự: chỗ khai báo/biến thể, tên trường, tên phương thức, đường dẫn, `⇲`).
fn definition_targets(
    t: &gt_types::TypesOutput,
    sp: &AstSpans,
    my_mod: &str,
    off: usize,
) -> Vec<Loc> {
    use gt_resolve::Res;
    let out = &t.resolve;
    let ix = Index::new(&out.programs);
    if let Some((s, e, n)) = AstSpans::innermost(&sp.decls, off) {
        // ident của pattern có thể là BIẾN THỂ (`Empty ↦ …`): `uses` ghi `Res::Def`; ngược lại là chỗ khai báo biến cục bộ (chính nó)
        if let Some(Res::Def(d)) = out.uses.get(&n) {
            return loc_of_def(out, *d).into_iter().collect();
        }
        return vec![Loc {
            module: my_mod.to_string(),
            start: s,
            end: e,
        }];
    }
    if let Some(f) = sp
        .fields
        .iter()
        .filter(|f| f.s <= off && off <= f.e)
        .min_by_key(|f| f.e - f.s)
    {
        return field_targets(t, &ix, t.types.get(&f.base), &f.name);
    }
    if let Some(i) = sp
        .inits
        .iter()
        .filter(|i| i.s <= off && off <= i.e)
        .min_by_key(|i| i.e - i.s)
    {
        return field_targets(t, &ix, t.types.get(&i.lit), &i.name);
    }
    if let Some((_, _, call)) = AstSpans::innermost(&sp.methods, off) {
        return method_targets(t, &ix, call);
    }
    if let Some((_, _, pid)) = AstSpans::innermost(&sp.paths, off) {
        let segs = sp.path_segs.get(&pid).map_or(&[][..], Vec::as_slice);
        let k = segs
            .iter()
            .position(|(s, e)| *s <= off && off <= *e)
            .or_else(|| segs.len().checked_sub(1));
        if let Some(k) = k {
            return path_targets(t, &ix, sp, my_mod, (pid, k, segs.len()));
        }
    }
    for imp in &sp.imports {
        let segs: Vec<&(usize, usize, String)> = imp.segs.iter().collect();
        if let Some(k) = segs.iter().position(|(s, e, _)| *s <= off && off <= *e) {
            let joined: Vec<&str> = segs
                .iter()
                .take(k + 1)
                .map(|(_, _, n)| n.as_str())
                .collect();
            return import_targets(out, my_mod, &joined.join("::"));
        }
        if let Some((_, _, n)) = imp.names.iter().find(|(s, e, _)| *s <= off && off <= *e) {
            let mut joined: Vec<&str> = segs.iter().map(|(_, _, n)| n.as_str()).collect();
            joined.push(n);
            return import_targets(out, my_mod, &joined.join("::"));
        }
    }
    Vec::new()
}

/// `textDocument/definition` (bước 3): mọi đích theo `Res` của `gt-resolve` / bảng kiểu của `gt-types` — biến cục bộ, item (ĐÚNG MỘT vị trí, kể cả khi trùng tên ở module/tệp khác),
/// biến thể, phương thức (`x.m()`, `Kiểu::m`), trường (`x.f`, `S { f: … }`). Không phân giải được ⇒ `null` (không đoán theo tên).
fn definition_core(uri: &str, snap: &Snap, line: usize, col: usize) -> Value {
    let Snap {
        me,
        text,
        inputs,
        paths,
        edition,
    } = snap;
    let Some(off) = offset_of(text, line, col) else {
        return Value::Null;
    };
    let Some((t, mods)) = analyze(inputs, *edition) else {
        return Value::Null;
    };
    let Some(my_mod) = mods.first() else {
        return Value::Null;
    };
    let Some(sp) = my_spans(&t.resolve, my_mod) else {
        return Value::Null;
    };
    let mut targets = definition_targets(&t, &sp, my_mod, off);
    targets.dedup();
    let mut locs = Vec::new();
    for l in &targets {
        let Some(k) = mods.iter().position(|m| *m == l.module) else {
            continue;
        };
        let (Some(inp), Some(p)) = (inputs.get(k), paths.get(k)) else {
            continue;
        };
        let duri = if inp.name == *me {
            uri.to_string()
        } else {
            path_to_uri(p)
        };
        locs.push(json!({"uri": duri, "range": range_json(&inp.text, l.start, l.end)}));
    }
    if locs.is_empty() {
        Value::Null
    } else {
        Value::Array(locs)
    }
}

/// Tên trường dùng `x.f` / đường dẫn của `⇲` — phần của [`AstSpans`].
struct FieldUse {
    s: usize,
    e: usize,
    /// NodeId của biểu thức `x` (khoá của `types` để biết struct)
    base: gt_ast::NodeId,
    name: String,
}

/// Tên trường trong literal `S { f: … }`.
struct InitUse {
    s: usize,
    e: usize,
    /// NodeId của biểu thức literal (kiểu = struct)
    lit: gt_ast::NodeId,
    name: String,
}

/// Đường dẫn của một `⇲`: các đoạn `(đầu, cuối, tên)` và tên trong `{…}`.
struct ImportPath {
    segs: Vec<(usize, usize, String)>,
    names: Vec<(usize, usize, String)>,
}

/// Vị trí AST của TÀI LIỆU ĐANG MỞ (tệp đầu vào đầu tiên): mọi đường dẫn (biểu thức, kiểu, literal struct, pattern), mọi biểu thức, mọi ident khai báo biến cục bộ
/// (tham số, `≔`, pattern, biến `⟳ … in`, lượng từ), tên trường, tên phương thức, đường dẫn `⇲`. Chỉ để HIỂN THỊ (hover/định nghĩa); không ảnh hưởng phán quyết.
#[derive(Default)]
struct AstSpans {
    /// (đầu, cuối, NodeId của `Path` — khoá của `uses`); `path_expr`: NodeId `Path` → NodeId BIỂU THỨC (khoá của `types`/`sites`), chỉ cho đường dẫn biểu thức
    paths: Vec<(usize, usize, gt_ast::NodeId)>,
    path_expr: BTreeMap<gt_ast::NodeId, gt_ast::NodeId>,
    /// đoạn `(đầu, cuối)` của từng đường dẫn
    path_segs: BTreeMap<gt_ast::NodeId, Vec<(usize, usize)>>,
    decls: Vec<(usize, usize, gt_ast::NodeId)>,
    /// MỌI biểu thức (trừ chân gọi phương thức `x.m` của `x.m(…)`: không có kiểu riêng, lời gọi mới có)
    exprs: Vec<(usize, usize, gt_ast::NodeId)>,
    fields: Vec<FieldUse>,
    inits: Vec<InitUse>,
    /// tên phương thức của `x.m(…)`: (đầu, cuối của tên, NodeId của lời gọi)
    methods: Vec<(usize, usize, gt_ast::NodeId)>,
    imports: Vec<ImportPath>,
}

impl AstSpans {
    fn ident(&mut self, i: &gt_ast::Ident) {
        self.decls
            .push((i.span.start as usize, i.span.end as usize, i.id));
    }

    fn path(&mut self, p: &gt_ast::Path) {
        self.paths
            .push((p.span.start as usize, p.span.end as usize, p.id));
        self.path_segs.insert(
            p.id,
            p.segments
                .iter()
                .map(|s| (s.span.start as usize, s.span.end as usize))
                .collect(),
        );
    }

    fn import(&mut self, u: &gt_ast::UseItem) {
        use gt_ast::SegmentKind as S;
        let seg_name = |k: &S| match k {
            S::Name(n) => n.clone(),
            S::SelfType => "Self".to_string(),
            S::SelfValue => "self".to_string(),
        };
        self.imports.push(ImportPath {
            segs: u
                .path
                .segments
                .iter()
                .map(|s| {
                    (
                        s.span.start as usize,
                        s.span.end as usize,
                        seg_name(&s.kind),
                    )
                })
                .collect(),
            names: u
                .names
                .iter()
                .map(|n| (n.span.start as usize, n.span.end as usize, n.name.clone()))
                .collect(),
        });
    }

    fn ty(&mut self, t: &gt_ast::Type) {
        use gt_ast::TypeKind as T;
        match &t.kind {
            T::Path { path, args, .. } => {
                self.path(path);
                args.iter().for_each(|a| self.ty(a));
            }
            T::Ref { inner, .. } | T::RawPtr { inner, .. } | T::Slice(inner) => self.ty(inner),
            T::Array { elem, len } => {
                self.ty(elem);
                self.expr(len);
            }
            T::Tuple(v) => v.iter().for_each(|a| self.ty(a)),
            T::Fn { params, ret, .. } => {
                params.iter().for_each(|a| self.ty(a));
                if let Some(r) = ret {
                    self.ty(r);
                }
            }
            T::Prim(_) | T::SelfType | T::Never => {}
        }
    }

    fn generics(&mut self, g: Option<&gt_ast::Generics>) {
        let Some(g) = g else {
            return;
        };
        for p in &g.params {
            if let gt_ast::GenericParamKind::Type { bounds, .. } = &p.kind {
                bounds.iter().for_each(|b| self.path(b));
            }
        }
    }

    fn items(&mut self, items: &[gt_ast::Item]) {
        use gt_ast::ItemKind as K;
        for it in items {
            match &it.kind {
                K::Fn(f) => self.func(f),
                K::Impl(i) => {
                    self.generics(i.generics.as_ref());
                    if let Some(tp) = &i.trait_path {
                        self.path(tp);
                    }
                    self.ty(&i.self_ty);
                    for m in &i.members {
                        self.func(&m.func);
                    }
                }
                K::Mod(m) => self.items(&m.items),
                K::Const(c) => {
                    self.ty(&c.ty);
                    self.expr(&c.value);
                }
                K::Static(c) => {
                    self.ty(&c.ty);
                    self.expr(&c.value);
                }
                K::Trait(t) => {
                    self.generics(t.generics.as_ref());
                    for m in &t.members {
                        self.sig(&m.sig);
                    }
                }
                K::Struct(s) => {
                    self.generics(s.generics.as_ref());
                    for f in &s.fields {
                        self.ty(&f.ty);
                    }
                }
                K::Enum(e) => {
                    self.generics(e.generics.as_ref());
                    for v in &e.variants {
                        v.fields.iter().for_each(|t| self.ty(t));
                    }
                }
                K::TypeAlias(a) => self.ty(&a.ty),
                K::Use(u) => self.import(u),
            }
        }
    }

    fn sig(&mut self, s: &gt_ast::FnSig) {
        self.generics(s.generics.as_ref());
        for p in &s.params {
            if let gt_ast::ParamKind::Named { name, ty, .. } = &p.kind {
                self.ident(name);
                self.ty(ty);
            }
        }
        if let Some(r) = &s.ret {
            self.ty(r);
        }
        for c in &s.contracts {
            self.expr(&c.expr);
        }
    }

    fn func(&mut self, f: &gt_ast::FnItem) {
        self.sig(&f.sig);
        self.block(&f.body);
    }

    fn block(&mut self, b: &gt_ast::Block) {
        use gt_ast::StmtKind as S;
        for st in &b.stmts {
            match &st.kind {
                S::Let { name, ty, init, .. } => {
                    if let Some(t) = ty {
                        self.ty(t);
                    }
                    self.expr(init);
                    self.ident(name);
                }
                S::LetPat { pat, ty, init } => {
                    if let Some(t) = ty {
                        self.ty(t);
                    }
                    self.expr(init);
                    self.pat(pat);
                }
                S::Assign { target, value } => {
                    self.expr(target);
                    self.expr(value);
                }
                S::Expr { expr, .. } | S::Return(Some(expr)) => self.expr(expr),
                S::Return(None) | S::Break | S::Continue => {}
            }
        }
        if let Some(t) = &b.tail {
            self.expr(t);
        }
    }

    fn pat(&mut self, p: &gt_ast::Pattern) {
        use gt_ast::PatternKind as P;
        match &p.kind {
            P::Binding(i) => self.ident(i),
            P::Variant { path, args } => {
                self.path(path);
                args.iter().for_each(|a| self.pat(a));
            }
            P::Struct { path, fields, .. } => {
                self.path(path);
                for f in fields {
                    match &f.pattern {
                        Some(q) => self.pat(q),
                        None => self.ident(&f.name),
                    }
                }
            }
            P::Tuple(v) | P::Or(v) => v.iter().for_each(|a| self.pat(a)),
            P::Wildcard | P::Rest | P::Lit(_) | P::Range { .. } => {}
        }
    }

    fn expr(&mut self, e: &gt_ast::Expr) {
        use gt_ast::ExprKind as E;
        // chân gọi phương thức `x.m` của `x.m(…)` không phải biểu thức có kiểu riêng: lời gọi mang kiểu kết quả (xem `Call` bên dưới)
        let method_callee = matches!(&e.kind, E::Call { callee, .. }
            if matches!(&callee.kind, E::Field { name: gt_ast::FieldName::Named(_), .. }));
        let span = (e.span.start as usize, e.span.end as usize);
        self.exprs.push((span.0, span.1, e.id));
        match &e.kind {
            E::Path(p) => {
                self.path(p);
                self.path_expr.insert(p.id, e.id);
            }
            E::Lit(_) => {}
            E::Unary { operand, .. } => self.expr(operand),
            E::Binary { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            E::Cast { expr, ty } => {
                self.expr(expr);
                self.ty(ty);
            }
            E::Try(expr) => self.expr(expr),
            E::Call { callee, args } => {
                if method_callee
                    && let E::Field {
                        base,
                        name: gt_ast::FieldName::Named(n),
                    } = &callee.kind
                {
                    self.methods
                        .push((n.span.start as usize, n.span.end as usize, e.id));
                    self.expr(base);
                } else {
                    self.expr(callee);
                }
                args.iter().for_each(|a| self.expr(a));
            }
            E::Field { base, name } => {
                if let gt_ast::FieldName::Named(n) = name {
                    self.fields.push(FieldUse {
                        s: n.span.start as usize,
                        e: n.span.end as usize,
                        base: base.id,
                        name: n.name.clone(),
                    });
                }
                self.expr(base);
            }
            E::Index { base, index } => {
                self.expr(base);
                self.expr(index);
            }
            E::Range { start, end, .. } => {
                if let Some(x) = start {
                    self.expr(x);
                }
                if let Some(x) = end {
                    self.expr(x);
                }
            }
            E::Tuple(v) | E::Array(v) => v.iter().for_each(|a| self.expr(a)),
            E::ArrayRepeat { value, len } => {
                self.expr(value);
                self.expr(len);
            }
            E::StructLit { path, fields } => {
                self.path(path);
                for f in fields {
                    self.inits.push(InitUse {
                        s: f.name.span.start as usize,
                        e: f.name.span.end as usize,
                        lit: e.id,
                        name: f.name.name.clone(),
                    });
                    self.expr(&f.value);
                }
            }
            E::Block(b) => self.block(b),
            E::If {
                cond,
                then_block,
                else_branch,
            } => {
                self.expr(cond);
                self.block(then_block);
                if let Some(x) = else_branch {
                    self.expr(x);
                }
            }
            E::Match { scrutinee, arms } => {
                self.expr(scrutinee);
                for a in arms {
                    self.pat(&a.pattern);
                    if let Some(g) = &a.guard {
                        self.expr(g);
                    }
                    self.expr(&a.body);
                }
            }
            E::Loop(l) => {
                match &l.kind {
                    gt_ast::LoopKind::While(c) => self.expr(c),
                    gt_ast::LoopKind::ForIn { var, iter } => {
                        self.expr(iter);
                        self.ident(var);
                    }
                    gt_ast::LoopKind::Infinite => {}
                }
                if let Some(v) = &l.variant {
                    self.expr(v);
                }
                l.invariants.iter().for_each(|i| self.expr(i));
                self.block(&l.body);
            }
            E::Unsafe { proofs, body } => {
                proofs.iter().for_each(|p| self.expr(p));
                self.block(body);
            }
            E::Quantifier {
                var, domain, body, ..
            } => {
                self.ident(var);
                self.expr(domain);
                self.expr(body);
            }
        }
    }

    /// phần tử HẸP nhất chứa `off` (gồm cả vị trí ngay sau định danh)
    fn innermost(
        v: &[(usize, usize, gt_ast::NodeId)],
        off: usize,
    ) -> Option<(usize, usize, gt_ast::NodeId)> {
        v.iter()
            .filter(|(s, e, _)| *s <= off && off <= *e)
            .min_by_key(|(s, e, _)| e.saturating_sub(*s))
            .copied()
    }
}

/// AST của tài liệu đang mở trong kết quả giải tên (tìm theo TÊN module — `FileId` theo thứ tự sắp xếp, không theo thứ tự đầu vào).
fn my_spans(out: &gt_resolve::ResolveOutput, my_mod: &str) -> Option<AstSpans> {
    let k = out.module_names.iter().position(|m| m == my_mod)?;
    let prog = out.programs.get(k)?;
    gt_stack::run_with_big_stack(|| {
        let mut sp = AstSpans::default();
        sp.items(&prog.items);
        sp
    })
    .ok()
}

/// Hover KIỂU: biểu thức BẤT KỲ (literal, toán tử, lời gọi hàm/phương thức, trường, tham chiếu, khối, …) hoặc chỗ khai báo biến cục bộ dưới con trỏ ⇒ "`nguồn`: `Kiểu`" theo M4
/// (nguồn quá dài/nhiều dòng ⇒ chỉ kiểu). Kiểu chưa có (lỗi trước M4, nút không được kiểm) hoặc `Err` ⇒ `None` (không đoán).
fn type_at(snap: &Snap, off: usize) -> Option<String> {
    let (t, mods) = analyze(&snap.inputs, snap.edition)?;
    let sp = my_spans(&t.resolve, mods.first()?)?;
    let defs = &t.resolve.defs;
    if let Some((_, _, n)) = AstSpans::innermost(&sp.decls, off) {
        let lid = t.resolve.decls.get(&n)?;
        let (_, name, ty) = t.locals.get(lid)?;
        return Some(format!("`{name}`: `{}`", ty.render(defs)));
    }
    let (s, e, id) = AstSpans::innermost(&sp.exprs, off)?;
    let ty = t.types.get(&id)?;
    if matches!(ty, gt_types::Ty::Err) {
        return None;
    }
    match snap.text.get(s..e) {
        Some(src) if !src.contains('\n') && src.chars().count() <= 48 => {
            Some(format!("`{src}`: `{}`", ty.render(defs)))
        }
        _ => Some(format!("`{}`", ty.render(defs))),
    }
}

/// `textDocument/documentSymbol`: item của CHÍNH tài liệu (từ `gt-resolve`).
fn symbols_core(snap: &Snap) -> Value {
    let Some((out, mods)) = resolve_inputs(&snap.inputs, snap.edition) else {
        return Value::Array(Vec::new());
    };
    let my_mod = mods.first().cloned().unwrap_or_default();
    let mut syms = Vec::new();
    for d in &out.defs {
        // module của chính tệp không có chỗ khai báo trong văn bản: không phải ký hiệu
        let file_module =
            d.kind == gt_resolve::DefKind::Module && d.name_span.start == d.name_span.end;
        if file_module
            || d.path.starts_with("$prelude")
            || out.module_names.get(d.file.index()) != Some(&my_mod)
        {
            continue;
        }
        let kind = match d.kind {
            gt_resolve::DefKind::Module => 2,
            gt_resolve::DefKind::Fn => 12,
            gt_resolve::DefKind::Struct => 23,
            gt_resolve::DefKind::Enum => 10,
            gt_resolve::DefKind::Trait => 11,
            gt_resolve::DefKind::TypeAlias => 26,
            gt_resolve::DefKind::Const | gt_resolve::DefKind::Static => 14,
            gt_resolve::DefKind::Variant => 22,
        };
        let r = range_json(
            &snap.text,
            d.name_span.start as usize,
            d.name_span.end as usize,
        );
        syms.push(json!({"name": d.path.rsplit("::").next().unwrap_or(""), "kind": kind, "range": r, "selectionRange": r}));
    }
    Value::Array(syms)
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Ngân sách + luồng nền
// ---------------------------------------------------------------------------------------------------------------------------------

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Kết quả một công việc có ngân sách.
enum Outcome<T> {
    Done(T),
    /// panic hoặc không tạo được luồng (thông điệp)
    Failed(String),
    Timeout,
    /// quá [`MAX_RUNNING_JOBS`] công việc đang treo
    Busy,
    /// máy chủ đang thoát (`exit`)
    Cancelled,
    /// kết quả không còn cần: bỏ, không chờ
    Superseded,
}

/// Chạy công việc trong luồng RIÊNG có stack lớn, bắt panic, chờ tối đa `budget`. Luồng quá hạn bị BỎ RƠI (không giết được) nhưng được đếm:
/// quá [`MAX_RUNNING_JOBS`] luồng treo ⇒ từ chối công việc mới (`Busy`) thay vì chất đống.
struct Jobs {
    running: Arc<AtomicUsize>,
    budget: Duration,
    quit: Arc<AtomicBool>,
}

impl Jobs {
    fn run<T: Send + 'static>(&self, f: impl FnOnce() -> T + Send + 'static) -> Outcome<T> {
        self.run_ticking(f, |_| false)
    }

    /// Như `run`; `tick(đã chờ)` được gọi ít nhất mỗi 50 ms trong lúc chờ. `tick` trả `true` = kết quả không còn cần:
    /// bỏ rơi luồng NGAY nếu nó là luồng duy nhất đang chạy (luồng tự dừng ở ranh giới pass kế tiếp), nên cùng lúc nhiều
    /// nhất một lần kiểm cũ chạy kèm lần mới; nếu không thì chờ nó.
    fn run_ticking<T: Send + 'static>(
        &self,
        f: impl FnOnce() -> T + Send + 'static,
        mut tick: impl FnMut(Duration) -> bool,
    ) -> Outcome<T> {
        if self.running.fetch_add(1, Ordering::SeqCst) >= MAX_RUNNING_JOBS {
            self.running.fetch_sub(1, Ordering::SeqCst);
            return Outcome::Busy;
        }
        let (tx, rx) = mpsc::channel();
        let running = Arc::clone(&self.running);
        let spawned = std::thread::Builder::new()
            .name("gt-lsp-job".to_string())
            .spawn(move || {
                let r = gt_stack::run_with_big_stack(f);
                running.fetch_sub(1, Ordering::SeqCst);
                let _ = tx.send(r);
            });
        if let Err(e) = spawned {
            self.running.fetch_sub(1, Ordering::SeqCst);
            return Outcome::Failed(format!("không tạo được luồng: {e}"));
        }
        let start = Instant::now();
        let deadline = start + self.budget;
        loop {
            if tick(start.elapsed()) && self.running.load(Ordering::SeqCst) == 1 {
                return Outcome::Superseded;
            }
            if self.quit.load(Ordering::SeqCst) {
                return Outcome::Cancelled;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Outcome::Timeout;
            }
            match rx.recv_timeout(left.min(Duration::from_millis(50))) {
                Ok(Ok(v)) => return Outcome::Done(v),
                Ok(Err(e)) => return Outcome::Failed(e.to_string()),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return Outcome::Failed("luồng kiểm kết thúc không trả kết quả".to_string());
                }
            }
        }
    }
}

#[derive(Default)]
struct State {
    // Chỉ giữ URI để nhận lại bản toàn văn và chặn đọc nhầm bản đĩa.
    refused: BTreeSet<String>,
    docs: BTreeMap<String, Doc>,
    total: usize,
    gen_no: u64,
    /// các `uri` cần kiểm lại (tập ⇒ sửa liên tiếp được GỘP)
    pending: BTreeSet<String>,
    /// chẩn đoán đã publish gần nhất của mỗi tài liệu, kèm thế hệ của văn bản sinh ra nó
    shown: BTreeMap<String, (u64, Vec<RawDiag>)>,
    /// hết đầu vào: luồng nền kiểm nốt phần chờ rồi thoát
    done: bool,
}

impl State {
    fn snapshot_docs(&self, uri: &str) -> Option<BTreeMap<String, Doc>> {
        let path = uri_to_path(uri)?;
        self.docs.get(uri)?;
        if self
            .refused
            .iter()
            .any(|u| uri_to_path(u).is_some_and(|p| p.parent() == path.parent()))
        {
            return None;
        }
        Some(self.docs.clone())
    }
}

struct Shared {
    state: Mutex<State>,
    cv: Condvar,
    quit: Arc<AtomicBool>,
    broken: AtomicBool,
}

struct Ctx<'a, W> {
    out: &'a Mutex<W>,
    sh: &'a Shared,
    host: &'a Host,
    jobs: &'a Jobs,
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn rpc_result(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

/// `textDocument.uri` của yêu cầu: phải là chuỗi `file://…` (nếu không ⇒ `-32602`).
fn req_uri(params: &Value) -> Option<&str> {
    params
        .pointer("/textDocument/uri")?
        .as_str()
        .filter(|u| u.starts_with("file://"))
}

/// `position` của yêu cầu: `line`/`character` phải là số nguyên không âm (nếu không ⇒ `-32602`; KHÔNG đoán 0:0).
fn req_pos(params: &Value) -> Option<(usize, usize)> {
    let l = params.pointer("/position/line")?.as_u64()?;
    let c = params.pointer("/position/character")?.as_u64()?;
    Some((usize::try_from(l).ok()?, usize::try_from(c).ok()?))
}

impl<W: Write> Ctx<'_, W> {
    fn emit(&self, v: &Value) -> bool {
        self.write_frame(&mut *lock(self.out), v)
    }

    fn write_frame(&self, w: &mut W, v: &Value) -> bool {
        if send(w, v).is_err() {
            self.sh.broken.store(true, Ordering::SeqCst);
            return false;
        }
        true
    }

    // Chốt thứ tự ghi trước khi kiểm thế hệ. Nếu didClose tới sau đó,
    // khung xoá luôn đứng sau khung này. Không giữ state trong lúc ghi.
    fn publish(&self, uri: &str, diags: Vec<Value>, generation: Option<u64>) -> bool {
        let mut w = lock(self.out);
        if let Some(expected) = generation {
            let st = lock(&self.sh.state);
            if self.sh.quit.load(Ordering::SeqCst)
                || st.docs.get(uri).map(|d| d.gen_no) != Some(expected)
            {
                return true;
            }
        }
        self.write_frame(&mut *w, &json!({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": {"uri": uri, "diagnostics": diags}}))
    }

    fn snapshot(&self, uri: &str) -> Option<Snap> {
        let docs = lock(&self.sh.state).snapshot_docs(uri)?;
        build_inputs(uri, &docs)
    }

    // Cùng phạm vi bộ đệm với build_inputs. Chỉ sự kiện từ máy khách mới xếp lại hàng.
    fn invalidate_dir(&self, st: &mut State, uri: &str) {
        let Some(path) = uri_to_path(uri) else { return };
        self.invalidate(st, |p| p.parent() == path.parent());
    }

    fn invalidate(&self, st: &mut State, affected: impl Fn(&Path) -> bool) {
        st.gen_no += 1;
        for (u, doc) in &mut st.docs {
            if uri_to_path(u).is_some_and(|p| affected(&p)) {
                doc.gen_no = st.gen_no;
                st.pending.insert(u.clone());
            }
        }
        self.sh.cv.notify_all();
    }

    /// Gỡ tài liệu khỏi bảng (cập nhật tổng byte, bỏ khỏi hàng chờ).
    fn remove_doc(&self, st: &mut State, uri: &str) {
        if let Some(d) = st.docs.remove(uri) {
            st.total = st
                .total
                .saturating_sub(uri.len() + d.text.as_deref().map_or(0, str::len));
            self.invalidate_dir(st, uri);
        }
        st.pending.remove(uri);
        st.shown.remove(uri);
    }

    /// `didOpen`/`didChange`: ghi văn bản mới (kiểm trần), xếp hàng kiểm. Bị từ chối ⇒ gỡ tài liệu và publish `E9901` (KHÔNG `[]`).
    fn put_doc(&self, uri: &str, text: String) -> bool {
        let mut st = lock(&self.sh.state);
        let old = st
            .docs
            .get(uri)
            .map(|d| uri.len() + d.text.as_deref().map_or(0, str::len));
        let reject = if uri_to_path(uri).is_none() {
            Some("chỉ kiểm được tài liệu có URI `file://`; tài liệu này CHƯA được kiểm".to_string())
        } else if old.is_none() && st.docs.len() >= MAX_DOCS {
            Some(format!(
                "quá {MAX_DOCS} tài liệu đang mở: tài liệu này bị từ chối và CHƯA được kiểm"
            ))
        } else if st
            .total
            .saturating_sub(old.unwrap_or(0))
            .saturating_add(uri.len() + text.len())
            > MAX_TOTAL_BYTES
        {
            Some(format!(
                "tổng văn bản các tài liệu mở vượt {MAX_TOTAL_BYTES} byte: tài liệu này bị từ chối và CHƯA được kiểm"
            ))
        } else {
            None
        };
        if let Some(why) = reject {
            self.remove_doc(&mut st, uri);
            if uri_to_path(uri).is_some() && !st.refused.contains(uri) {
                // Giới hạn cả siêu dữ liệu. Hết chỗ ghi URI thì kết thúc phiên
                // vì tiếp tục sẽ có thể kiểm nhầm bản cũ trên đĩa.
                if st.refused.len() >= MAX_DOCS
                    || st.refused.iter().map(String::len).sum::<usize>() + uri.len()
                        > MAX_TOTAL_BYTES
                {
                    self.sh.quit.store(true, Ordering::SeqCst);
                    drop(st);
                    self.publish(uri, vec![lsp_diag("", e9901(why))], None);
                    return false;
                }
                st.refused.insert(uri.to_owned());
                self.invalidate_dir(&mut st, uri);
            }
            drop(st);
            return self.publish(uri, vec![lsp_diag("", e9901(why))], None);
        }

        st.total = st
            .total
            .saturating_sub(old.unwrap_or(0))
            .saturating_add(uri.len() + text.len());
        st.refused.remove(uri);
        st.docs.insert(
            uri.to_string(),
            Doc {
                text: Some(text.into()),
                gen_no: 0,
            },
        );
        self.invalidate_dir(&mut st, uri);
        true
    }

    fn resave(&self, uri: &str) {
        let mut st = lock(&self.sh.state);
        if st.docs.contains_key(uri) {
            self.invalidate_dir(&mut st, uri);
        }
    }

    /// `didChangeWatchedFiles`: tệp đổi trên đĩa. `rig.toml` ảnh hưởng mọi tài liệu bên dưới, `.gt` của gói std ảnh hưởng mọi tài liệu,
    /// `.gt` khác chỉ tài liệu cùng thư mục. Tệp đang mở thì bỏ qua (bộ đệm của trình soạn thảo mới là văn bản được kiểm), trừ gói std:
    /// `build_inputs` luôn đọc nó từ đĩa.
    fn files_changed(&self, params: &Value) {
        let mut st = lock(&self.sh.state);
        let (mut projects, mut dirs, mut std_changed) = (BTreeSet::new(), BTreeSet::new(), false);
        let std_dir = find_std().and_then(|d| d.canonicalize().ok());
        let changes = params.get("changes").and_then(Value::as_array);
        for c in changes.into_iter().flatten() {
            let Some(uri) = c.get("uri").and_then(Value::as_str) else {
                continue;
            };
            let Some(path) = uri_to_path(uri) else {
                continue;
            };
            let Some(dir) = path.parent().map(Path::to_path_buf) else {
                continue;
            };
            if path.file_name().is_some_and(|n| n == "rig.toml") {
                projects.insert(dir);
            } else if path.extension().is_some_and(|e| e == "gt") {
                std_changed |= std_dir.is_some() && dir.canonicalize().ok() == std_dir;
                if !st.docs.contains_key(uri) {
                    dirs.insert(dir);
                }
            }
        }
        if std_changed || !projects.is_empty() || !dirs.is_empty() {
            self.invalidate(&mut st, |p| {
                std_changed
                    || p.parent().is_some_and(|d| dirs.contains(d))
                    || p.ancestors().skip(1).any(|d| projects.contains(d))
            });
        }
    }

    /// `didClose`: gỡ tài liệu rồi publish `[]` (tài liệu không còn mở — KHÔNG phải "sạch").
    fn close_doc(&self, uri: &str) -> bool {
        let mut st = lock(&self.sh.state);
        self.remove_doc(&mut st, uri);
        if st.refused.remove(uri) {
            self.invalidate_dir(&mut st, uri);
        }
        drop(st);
        self.publish(uri, Vec::new(), None)
    }

    /// Kết quả một truy vấn hiển thị; `Err(())` = tham số sai (`-32602`).
    fn query(&self, method: &str, params: &Value) -> Result<Value, ()> {
        let uri = req_uri(params).ok_or(())?;
        match method {
            "textDocument/hover" | "textDocument/definition" => {
                let (line, col) = req_pos(params).ok_or(())?;
                let Some(snap) = self.snapshot(uri) else {
                    return Ok(Value::Null);
                };
                let hover = method == "textDocument/hover";
                let check = Arc::clone(&self.host.check);
                let known = {
                    let st = lock(&self.sh.state);
                    let now = st.docs.get(uri).map(|d| d.gen_no);
                    st.shown
                        .get(uri)
                        .filter(|(g, _)| Some(*g) == now)
                        .map(|(_, d)| d.clone())
                };
                let uri = uri.to_string();
                let progress = Progress::default();
                let job = progress.clone();
                let t_partial = self.host.t_partial;
                Ok(
                    match self.jobs.run_ticking(
                        move || {
                            if hover {
                                hover_core(&*check, known, &job, &snap, line, col)
                            } else {
                                definition_core(&uri, &snap, line, col)
                            }
                        },
                        // chưa có chẩn đoán sẵn và kiểm lâu ⇒ dừng ở pass kế tiếp, vẫn trả kiểu và phần đã kiểm
                        |waited| {
                            if waited >= t_partial {
                                progress.cancel();
                            }
                            false
                        },
                    ) {
                        Outcome::Done(v) => v,
                        _ => Value::Null,
                    },
                )
            }
            "textDocument/documentSymbol" => {
                let Some(snap) = self.snapshot(uri) else {
                    return Ok(Value::Array(Vec::new()));
                };
                Ok(match self.jobs.run(move || symbols_core(&snap)) {
                    Outcome::Done(v) => v,
                    _ => Value::Array(Vec::new()),
                })
            }
            _ => {
                // textDocument/formatting
                let text = lock(&self.sh.state)
                    .docs
                    .get(uri)
                    .and_then(|d| d.text.clone());
                let Some(text) = text else {
                    return Ok(Value::Null);
                };
                let uri = uri.to_string();
                Ok(
                    match self.jobs.run(move || {
                        let mut remaining = MAX_TOTAL_BYTES;
                        match gt_fmt::format_with_edition(
                            &uri,
                            &text,
                            match uri_to_path(&uri).and_then(|p| project(&p, &mut remaining)) {
                                Some((edition,_)) => edition,
                                None => return Value::Null,
                            },
                        ) {
                            Ok(new) => {
                                let (el, ec) = position(&text, text.len());
                                json!([{"range": {"start": {"line": 0, "character": 0}, "end": {"line": el, "character": ec}}, "newText": new}])
                            }
                            Err(_) => Value::Null, // không định dạng được (cú pháp sai): KHÔNG sửa gì
                        }
                    }) {
                        Outcome::Done(v) => v,
                        _ => Value::Null,
                    },
                )
            }
        }
    }

    /// Vòng đọc khung ở luồng chính. Trả mã thoát; `exit` đặt cờ `quit` (bỏ phần chờ), các đường khác để luồng nền kiểm nốt.
    fn main_loop(&self, r: &mut impl BufRead) -> i32 {
        let mut initialized = false;
        let mut shutdown = false;
        loop {
            if self.sh.broken.load(Ordering::SeqCst) {
                return 1;
            }
            let body = match read_frame(r) {
                Ok(Some(b)) => b,
                Ok(None) => return i32::from(!shutdown),
                Err(_) => return 1,
            };
            let msg: Value = match serde_json::from_slice(&body) {
                Ok(m) => m,
                Err(_) => {
                    // khung đúng, JSON hỏng (Q-LSP3): trả lỗi và chạy tiếp
                    if !self.emit(&rpc_error(Value::Null, -32700, "JSON không hợp lệ")) {
                        return 1;
                    }
                    continue;
                }
            };
            if !msg.is_object() {
                if !self.emit(&rpc_error(
                    Value::Null,
                    -32600,
                    "yêu cầu phải là một đối tượng JSON",
                )) {
                    return 1;
                }
                continue;
            }
            let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
            let id = msg.get("id").cloned();
            let params = msg.get("params").cloned().unwrap_or(Value::Null);
            let ok = match method {
                "initialize" => {
                    initialized = true;
                    self.emit(&rpc_result(
                        id.unwrap_or(Value::Null),
                        json!({
                            "capabilities": {"textDocumentSync": 1, "documentFormattingProvider": true, "hoverProvider": true, "definitionProvider": true, "documentSymbolProvider": true},
                            "serverInfo": {"name": "gritc", "version": env!("CARGO_PKG_VERSION")}}),
                    ))
                }
                _ if id.is_some() && !initialized => self.emit(&rpc_error(
                    id.unwrap_or(Value::Null),
                    -32002,
                    "máy chủ chưa nhận `initialize`",
                )),
                "shutdown" => {
                    shutdown = true;
                    self.emit(&rpc_result(id.unwrap_or(Value::Null), Value::Null))
                }
                "exit" => {
                    self.sh.quit.store(true, Ordering::SeqCst);
                    return i32::from(!shutdown);
                }
                "textDocument/didOpen" => {
                    match (
                        params.pointer("/textDocument/uri").and_then(Value::as_str),
                        params.pointer("/textDocument/text").and_then(Value::as_str),
                    ) {
                        (Some(u), Some(t)) => self.put_doc(u, t.to_string()),
                        _ => true, // thông báo sai dạng: bỏ qua (không có id để trả lỗi)
                    }
                }
                "textDocument/didChange" => {
                    let Some(uri) = req_uri(&params) else { continue };
                    {
                        let st = lock(&self.sh.state);
                        if !st.docs.contains_key(uri) && !st.refused.contains(uri) { continue; }
                    }
                    let changes = params.get("contentChanges").and_then(Value::as_array);
                    if changes.is_some_and(Vec::is_empty) { continue; }
                    if let Some(items) = changes
                        && items.iter().all(|c| c.get("range").is_none() && c.get("text").is_some_and(Value::is_string))
                        && let Some(text) = items.last().and_then(|c| c.get("text")?.as_str())
                    {
                        self.put_doc(uri, text.to_owned())
                    } else {
                        let mut st = lock(&self.sh.state);
                        if let Some(doc) = st.docs.get_mut(uri) {
                            let removed = doc.text.take().map_or(0, |t| t.len());
                            st.total -= removed;
                            self.invalidate_dir(&mut st, uri);
                            st.pending.remove(uri);
                        }
                        drop(st);
                        self.publish(uri, vec![lsp_diag("", e9901("cần đồng bộ toàn bộ văn bản".into()))], None)
                    }
                }
                "textDocument/didSave" => {
                    if let Some(u) = params.pointer("/textDocument/uri").and_then(Value::as_str) {
                        self.resave(u);
                    }
                    true
                }
                "workspace/didChangeWatchedFiles" => {
                    self.files_changed(&params);
                    true
                }
                "textDocument/didClose" => match params
                    .pointer("/textDocument/uri")
                    .and_then(Value::as_str)
                {
                    Some(u) => self.close_doc(u),
                    None => true,
                },
                "textDocument/hover"
                | "textDocument/definition"
                | "textDocument/documentSymbol"
                | "textDocument/formatting" => match id {
                    Some(i) => match self.query(method, &params) {
                        Ok(result) => self.emit(&rpc_result(i, result)),
                        Err(()) => self.emit(&rpc_error(i, -32602, "tham số sai: cần `textDocument.uri` dạng file:// và (hover/definition) `position.line`/`position.character` là số nguyên không âm")),
                    },
                    None => true,
                },
                _ => match id {
                    Some(i) => self.emit(&rpc_error(i, -32601, &format!("không hỗ trợ: {method}"))),
                    None => true, // thông báo lạ: bỏ qua
                },
            };
            if !ok {
                return 1;
            }
        }
    }
}

/// Luồng nền: lấy `uri` chờ kiểm (đã gộp), kiểm trong ngân sách, publish nếu thế hệ văn bản VẪN khớp. Không bao giờ publish `[]` cho bản chưa kiểm xong.
fn worker<W: Write>(cx: &Ctx<'_, W>) {
    let sh = cx.sh;
    loop {
        let (uri, gen_no, docs) = {
            let mut st = lock(&sh.state);
            loop {
                if sh.quit.load(Ordering::SeqCst) {
                    return;
                }
                if let Some(uri) = st.pending.pop_first() {
                    let Some(gen_no) = st.docs.get(&uri).map(|d| d.gen_no) else {
                        continue;
                    };
                    let docs = st.snapshot_docs(&uri);
                    break (uri, gen_no, docs);
                }
                if st.done {
                    return;
                }
                st = sh.cv.wait(st).unwrap_or_else(PoisonError::into_inner);
            }
        };
        let snap = docs.and_then(|docs| build_inputs(&uri, &docs));
        let Some(snap) = snap else {
            cx.publish(
                &uri,
                vec![lsp_diag(
                    "",
                    e9901("thiếu văn bản, không đọc được tệp thường hoặc vượt trần byte".into()),
                )],
                Some(gen_no),
            );
            continue;
        };
        let Snap {
            me,
            text,
            inputs,
            edition,
            ..
        } = snap;
        let check = Arc::clone(&cx.host.check);
        let secs = cx.host.t_check.as_secs_f64();
        let progress = Progress::default();
        let job = progress.clone();
        let (mut sent, t_partial) = (0, cx.host.t_partial);
        let outcome = cx.jobs.run_ticking(
            move || check(&me, &inputs, edition, &job),
            |waited| {
                // tài liệu đã đổi hoặc đã đóng ⇒ kết quả này sẽ bị bỏ: bảo checker dừng ở ranh giới pass kế tiếp
                if lock(&sh.state).docs.get(&uri).map(|d| d.gen_no) != Some(gen_no) {
                    progress.cancel();
                    return true;
                } else if waited >= t_partial
                    && progress.seq() != sent
                    && let Some(part) = {
                        sent = progress.seq();
                        progress.latest()
                    }
                {
                    let mut diags = part.diags;
                    diags.push((
                        0,
                        0,
                        Level::Warn,
                        "E9901".to_string(),
                        format!(
                            "đang kiểm tiếp. Đã kiểm: {}. CHƯA kiểm: {} (chưa phải 'sạch')",
                            part.checked, part.unchecked
                        ),
                    ));
                    lock(&sh.state)
                        .shown
                        .insert(uri.clone(), (gen_no, diags.clone()));
                    let diags = diags.into_iter().map(|d| lsp_diag(&text, d)).collect();
                    cx.publish(&uri, diags, Some(gen_no));
                }
                false
            },
        );
        let raws = match outcome {
            Outcome::Done(v) => v,
            Outcome::Failed(m) => vec![e9901(format!(
                "gritc không kiểm được tài liệu này (lỗi nội bộ): {m}"
            ))],
            Outcome::Timeout => {
                progress.cancel();
                match progress.latest() {
                    Some(part) => {
                        let mut v = part.diags;
                        v.push(e9901(format!(
                            "chưa kiểm xong trong ngân sách {secs} s. Đã kiểm: {}. CHƯA kiểm: {} (không phải 'sạch')",
                            part.checked, part.unchecked
                        )));
                        v
                    }
                    None => vec![e9901(format!(
                        "chưa kiểm xong trong ngân sách {secs} s: chẩn đoán của tài liệu này CHƯA CÓ (không phải 'sạch')"
                    ))],
                }
            }
            Outcome::Busy => vec![e9901(format!(
                "quá {MAX_RUNNING_JOBS} lần kiểm đang treo: tài liệu này CHƯA được kiểm (không phải 'sạch')"
            ))],
            Outcome::Cancelled => return,
            Outcome::Superseded => continue,
        };
        {
            let mut st = lock(&sh.state);
            if st.docs.contains_key(&uri) {
                st.shown.insert(uri.clone(), (gen_no, raws.clone()));
            }
        }
        let diags: Vec<Value> = raws.into_iter().map(|d| lsp_diag(&text, d)).collect();
        cx.publish(&uri, diags, Some(gen_no));
    }
}

/// Chạy máy chủ LSP trên `r`/`w` tới khi `exit` hoặc hết đầu vào; trả mã thoát (0 nếu `shutdown` rồi `exit`/EOF, 1 nếu thiếu `shutdown` hoặc lỗi khung/ghi).
/// Hết đầu vào (EOF) hoặc lỗi khung: luồng nền kiểm nốt phần chờ (mỗi lần tối đa `t_check`) rồi mới thoát; `exit`: bỏ phần chờ.
pub fn serve<R: BufRead, W: Write + Send>(mut r: R, w: W, host: &Host) -> i32 {
    let out = Mutex::new(w);
    let quit = Arc::new(AtomicBool::new(false));
    let sh = Shared {
        state: Mutex::new(State::default()),
        cv: Condvar::new(),
        quit: Arc::clone(&quit),
        broken: AtomicBool::new(false),
    };
    let jobs = Jobs {
        running: Arc::new(AtomicUsize::new(0)),
        budget: host.t_check,
        quit,
    };
    let cx = Ctx {
        out: &out,
        sh: &sh,
        host,
        jobs: &jobs,
    };
    std::thread::scope(|sc| {
        let Ok(handle) = std::thread::Builder::new()
            .name("gt-lsp-worker".to_string())
            .spawn_scoped(sc, || worker(&cx))
        else {
            return 1;
        };
        let code = cx.main_loop(&mut r);
        lock(&sh.state).done = true;
        sh.cv.notify_all();
        if handle.join().is_err() || sh.broken.load(Ordering::SeqCst) {
            return 1;
        }
        code
    })
}

/// Chạy máy chủ trên stdin/stdout; trả mã thoát (xem [`serve`]).
pub fn run() -> i32 {
    let stdin = std::io::stdin();
    serve(stdin.lock(), std::io::stdout(), &Host::standard())
}
