//! Giai đoạn SAU cổng: ghi gói `*.gtmir` (build) và chạy bằng thông dịch MIR tuần tự (run). Chỉ nhận [`Artifacts`] — thứ chỉ lấy được qua
//! [`crate::pipeline::CheckResult::take_gated`]/`open_gate` (XANH/VÀNG) — nên ĐỎ/ICE không thể tới đây (ADR-028 §3).
use crate::pipeline::{Artifacts, CheckResult, attestation};
use crate::verdict::RunEnd;
use gt_mir::Body;
use gt_mir::interp::{Interp, Outcome};

/// Nhiên liệu tối đa của bộ chạy tham chiếu (bước MIR). Hết ⇒ [`RunEnd::Limit`] (mã thoát 71), không phải lỗi của chương trình.
pub const FUEL: u64 = 50_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunReport {
    pub end: RunEnd,
    /// giá trị `main` trả về (dạng Debug) khi chạy xong
    pub value: Option<String>,
}

/// Tìm hàm `main`: thân hạng nhất `<tệp>::main` không tham số. Lỗi (thông báo) nếu không có hoặc có nhiều.
pub fn find_main(bodies: &[Body]) -> Result<&Body, String> {
    let cands: Vec<&Body> = bodies
        .iter()
        .filter(|b| {
            b.kind == gt_mir::BodyKind::Fn
                && b.key.ends_with("::main")
                && b.key.matches("::").count() == 1
                && b.arg_count == 0
        })
        .collect();
    match cands.as_slice() {
        [one] => Ok(one),
        [] => Err("không có hàm `main` không tham số ở cấp tệp".to_string()),
        many => Err(format!(
            "có {} hàm `main` ({}): đặt đúng một",
            many.len(),
            many.iter()
                .map(|b| b.key.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// `GRITC_FAULT=types:select-impl`: làm `TypeDb::select_impl` luôn thất bại SAU khi M4 xong, để chứng minh đường ICE E9901 của codegen/thông
/// dịch (ADR-032 phụ lục A, 5b). Chỉ làm gritc từ chối thêm; không bao giờ làm đầu ra tốt hơn.
pub fn apply_types_fault_from_env() {
    if std::env::var("GRITC_FAULT").as_deref() == Ok("types:select-impl") {
        gt_types::set_select_impl_fault_for_test(true);
    }
}

/// Chạy `main` bằng thông dịch tham chiếu trên MIR SAU M7 (đã áp chế độ check).
#[must_use]
pub fn run_main(art: Artifacts) -> RunReport {
    run_main_with(art, FUEL)
}

/// Như [`run_main`] nhưng chọn nhiên liệu (cho test giới hạn bộ chạy).
#[must_use]
pub fn run_main_with(art: Artifacts, fuel: u64) -> RunReport {
    run_main_heap(art, fuel).0
}

/// Như [`run_main_with`], trả thêm số khối heap của `Owned` còn sống khi `main` kết thúc (ADR-C18 bước 2: chương trình kết thúc bình thường
/// mà còn khối sống ⇒ thiếu drop — test đối chiếu với `GRITRT_HEAP_REPORT` của exe).
#[must_use]
pub fn run_main_heap(art: Artifacts, fuel: u64) -> (RunReport, usize) {
    let (r, s) = run_main_stats(art, fuel);
    (r, s.heap_live)
}

/// Số liệu của thông dịch tham chiếu khi `main` kết thúc, để đối chiếu với báo cáo của exe (`GRITRT_HEAP_REPORT`, `GRITRT_SECRET_REPORT`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunStats {
    /// khối heap của `Owned` còn sống (ADR-C18 bước 2)
    pub heap_live: usize,
    /// số lần xoá `Secret` (ADR-P2-03)
    pub secret_wipes: u64,
}

/// Như [`run_main_with`], trả thêm [`RunStats`].
#[must_use]
pub fn run_main_stats(art: Artifacts, fuel: u64) -> (RunReport, RunStats) {
    let (r, s, _) = run_main_located(art, fuel);
    (r, s)
}

/// Chỗ abort trong nguồn: tên tệp và offset byte đầu của câu lệnh.
pub type AbortSite = (String, u32);

/// Như [`run_main_stats`], trả thêm [`AbortSite`] khi chương trình abort ở một `Assert` hay `core::abort`.
#[must_use]
pub fn run_main_located(art: Artifacts, fuel: u64) -> (RunReport, RunStats, Option<AbortSite>) {
    let Artifacts { mir, obl, types } = art;
    let mut mir = mir;
    mir.bodies = obl.bodies;
    let key = match find_main(&mir.bodies) {
        Ok(b) => b.key.clone(),
        Err(e) => {
            return (
                RunReport {
                    end: RunEnd::Internal(e),
                    value: None,
                },
                RunStats::default(),
                None,
            );
        }
    };
    apply_types_fault_from_env();
    let mut it = Interp::new(&mir, fuel)
        .without_assert_trace()
        .with_types(&types);
    it.prime_deep_consts();
    let r = match it.call_key(&key, Vec::new()) {
        Outcome::Value(v) => RunReport {
            end: RunEnd::Normal,
            value: Some(format!("{v:?}")),
        },
        Outcome::Abort(k) => RunReport {
            end: RunEnd::Aborted(k),
            value: None,
        },
        // ADR-P2-13 D1: DÙNG CHUNG `run_end_from_exit` với exe để hai backend `gritc run` không lệch (kẹp 255 như `gritrt_exit`)
        Outcome::Exit(c) => RunReport {
            end: crate::verdict::run_end_from_exit(Some(c.min(255) as i32), ""),
            value: None,
        },
        Outcome::OutOfFuel => RunReport {
            end: RunEnd::Limit,
            value: None,
        },
        Outcome::Bug(m) if m.contains("đệ quy quá sâu") => RunReport {
            end: RunEnd::Limit,
            value: None,
        },
        Outcome::Bug(m) => RunReport {
            end: match m.split_once("không có thân MIR cho $prelude::") {
                Some((_, name)) => RunEnd::Unsupported(name.to_string()),
                None => RunEnd::Internal(format!("bộ chạy phát hiện MIR không hợp lệ: {m}")),
            },
            value: None,
        },
    };
    let stats = RunStats {
        heap_live: it.heap_live(),
        secret_wipes: it.secret_wipes(),
    };
    let site = it.abort_at.and_then(|s| {
        matches!(r.end, RunEnd::Aborted(_)).then(|| (types.file_name(s.node), s.span.start))
    });
    (r, stats, site)
}

/// Văn bản gói: tiêu đề + attestation + MIR sau M7 (Debug tất định).
#[must_use]
pub fn package_text(res: &CheckResult, art: &Artifacts) -> (String, String) {
    let dump = crate::pipeline::mir_dump(art);
    let att = attestation(res, &dump);
    let mut s = String::new();
    s.push_str("GTMIR1\n");
    s.push_str(&format!("attestation: {att}\n"));
    s.push_str(&format!("gritc: {}\n", env!("CARGO_PKG_VERSION")));
    s.push_str(&format!("backend: {}\n", res.backend));
    s.push_str(&format!(
        "checks: {}\n",
        crate::render::checks_name(res.checks)
    ));
    s.push_str(&format!(
        "passes: {}\n",
        res.passes
            .iter()
            .map(|p| format!("{}={}", p.name, p.status.name()))
            .collect::<Vec<_>>()
            .join(",")
    ));
    s.push_str("---\n");
    s.push_str(&dump);
    s.push('\n');
    (s, att)
}

/// Ghi gói NGUYÊN TỬ (tệp tạm rồi đổi tên); lỗi ⇒ không để lại tệp tạm. Trả attestation.
pub fn write_package(
    path: &std::path::Path,
    res: &CheckResult,
    art: &Artifacts,
) -> Result<String, String> {
    let (text, att) = package_text(res, art);
    replace_file(path, text.as_bytes())
        .map_err(|e| format!("không ghi được {}: {e}", path.display()))?;
    Ok(att)
}

pub(crate) struct Neighbor(pub std::path::PathBuf);
impl Drop for Neighbor {
    fn drop(&mut self) {
        if !self.0.as_os_str().is_empty() {
            let _ = std::fs::remove_file(&self.0);
        }
    }
}
#[cfg(feature = "llvm")]
pub(crate) fn neighbor(
    path: &std::path::Path,
    bytes: &[u8],
    ext: &str,
) -> std::io::Result<Neighbor> {
    neighbor_with_permissions(path, bytes, ext, None)
}

fn neighbor_with_permissions(
    path: &std::path::Path,
    bytes: &[u8],
    ext: &str,
    permissions: Option<std::fs::Permissions>,
) -> std::io::Result<Neighbor> {
    use std::io::{ErrorKind, Write};
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    for _ in 0..64 {
        let tmp = path.with_file_name(format!(
            ".grit-{}-{}.{ext}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if tmp == path {
            continue;
        }
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        // Không để nội dung riêng tư đọc được trong lúc đang ghi.
        #[cfg(unix)]
        if permissions.is_some() {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&tmp) {
            Ok(mut file) => {
                let guard = Neighbor(tmp);
                file.write_all(bytes)?;
                if let Some(mode) = permissions {
                    file.set_permissions(mode)?;
                }
                drop(file);
                return Ok(guard);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("không tạo được tệp tạm"))
}
/// Đầu đọc đóng ống sớm là chuyện bình thường của shell, không phải lỗi; lỗi ghi khác giữ nguyên.
pub(crate) fn ignore_closed_pipe(r: std::io::Result<()>) -> std::io::Result<()> {
    match r {
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        r => r,
    }
}
/// In thông báo của `gritc`/`rig`: đầu đọc đóng ống thì bỏ qua, lỗi ghi khác thì sập như `println!` của std.
pub fn say(w: &mut dyn std::io::Write, text: std::fmt::Arguments<'_>) {
    ignore_closed_pipe(w.write_fmt(text)).expect("ghi thông báo");
}
/// Ghi qua tệp tạm cùng thư mục rồi thay thế đường dẫn đích.
pub fn replace_file(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let permissions = match std::fs::metadata(path) {
        // Windows chỉ có thuộc tính chỉ-đọc: chép nó sang tệp tạm thì không dọn được khi rename lỗi.
        Ok(meta) => cfg!(unix).then(|| meta.permissions()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let tmp = neighbor_with_permissions(path, bytes, "tmp", permissions)?;
    std::fs::rename(&tmp.0, path)?;
    // Tên tạm đã tự do, không xoá tệp mới của tiến trình khác.
    let mut tmp = tmp;
    tmp.0.clear();
    Ok(())
}
