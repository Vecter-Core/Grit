//! Dòng lệnh `gritc` (ADR-028 §1): `check`, `build`, `run`, `explain`, `fmt`. Toàn bộ logic phán quyết ở `pipeline`/`verdict`; ở đây chỉ phân tích
//! đối số, đọc đầu vào, gọi cổng và ánh xạ mã thoát. Không có đối số ẩn, không cấu hình ngầm.
use crate::pipeline::{CheckResult, Fault, Options, check};
use crate::render::{Phase, human_report, json_report};
use crate::runner::{RunReport, run_main_located, write_package};
use crate::verdict::{RunEnd, check_exit_code, run_exit_code};
use gt_oblig::driver::Checks;
use gt_resolve::SourceInput;
use std::path::{Path, PathBuf};

/// Như macro của std nhưng đầu đọc đóng ống sớm (`| head`) không làm sập và không đổi mã thoát (FB-RUNX-3).
macro_rules! println {
    ($($a:tt)*) => { crate::runner::say(&mut std::io::stdout(), format_args!("{}\n", format_args!($($a)*))) };
}
macro_rules! print {
    ($($a:tt)*) => { crate::runner::say(&mut std::io::stdout(), format_args!($($a)*)) };
}
macro_rules! eprintln {
    ($($a:tt)*) => { crate::runner::say(&mut std::io::stderr(), format_args!("{}\n", format_args!($($a)*))) };
}
macro_rules! eprint {
    ($($a:tt)*) => { crate::runner::say(&mut std::io::stderr(), format_args!($($a)*)) };
}

include!(concat!(env!("OUT_DIR"), "/explain_table.rs"));

/// Khi dựng không có feature `llvm`, crate `gt_codegen_llvm` không được liên kết; CLI vẫn cần kiểu `Opt` để phân tích `--profile=` (và báo
/// "bản dựng này không có backend llvm" thay vì lỗi biên dịch).
#[cfg(not(feature = "llvm"))]
mod gt_codegen_llvm {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Opt {
        Dev,
        Release,
        ReleaseO2,
    }
    impl Opt {
        pub fn is_release(self) -> bool {
            !matches!(self, Opt::Dev)
        }
    }
}

const USAGE: &str = "dùng: gritc <lệnh> …\n  gritc check <tệp|thư mục> [--json] [--deny-yellow] [--checks=all|proven (mặc định: all; proven là THỬ NGHIỆM: xoá check đã chứng minh, in ghi chú N0606, không dùng với release)] [--term=ranking (THỬ NGHIỆM R8: gỡ E0701 khi kernel chứng nhận hàm xếp hạng, ghi chú N0607, không dùng với release; --verbose in hàm xếp hạng)]\n  gritc build <tệp|thư mục> [-o ra.exe|ra.gtmir] [--backend=llvm|interpreter (mặc định: llvm nếu bản dựng có)] [--profile=dev|release|release-o2 (mặc định: dev; release và release-o2 đã có bằng chứng thực nghiệm dev≡release, KHÔNG phải chứng minh: ADR-036 §9)] [--json] [--deny-yellow] [--checks=all|proven (mặc định: all; proven là THỬ NGHIỆM: xoá check đã chứng minh, in ghi chú N0606, không dùng với release)] [--term=ranking (THỬ NGHIỆM R8: gỡ E0701 khi kernel chứng nhận hàm xếp hạng, ghi chú N0607, không dùng với release; --verbose in hàm xếp hạng)]\n  gritc run   <tệp|thư mục> [--backend=llvm|interpreter (mặc định: llvm nếu bản dựng có)] [--profile=dev|release|release-o2 (mặc định: dev; release và release-o2 đã có bằng chứng thực nghiệm dev≡release, KHÔNG phải chứng minh: ADR-036 §9)] [--json] [--deny-yellow] [--checks=all|proven (mặc định: all; proven là THỬ NGHIỆM: xoá check đã chứng minh, in ghi chú N0606, không dùng với release)] [--term=ranking (THỬ NGHIỆM R8: gỡ E0701 khi kernel chứng nhận hàm xếp hạng, ghi chú N0607, không dùng với release; --verbose in hàm xếp hạng)] [-- đối số của chương trình]\n  gritc explain <mã>\n  gritc fmt <tệp> [--check]\n  gritc lsp      (máy chủ LSP qua stdio: chẩn đoán + định dạng; xem editors/vscode)\n  gritc doctor   (kiểm môi trường: LLVM, runtime, trình liên kết, thư mục tạm; dựng và chạy thử một chương trình)\n  gritc --version\nMã thoát: 0 qua | 1 ĐỎ (hoặc VÀNG khi --deny-yellow) | 2 ICE | 3 lỗi dùng/IO | run: 70 abort, 71 hết giới hạn bộ chạy, 100+s trạng thái chương trình\n";

#[derive(Debug)]
struct Cli {
    cmd: String,
    path: Option<String>,
    json: bool,
    deny_yellow: bool,
    checks: Checks,
    ranking: bool,
    verbose: bool,
    out: Option<String>,
    fmt_check: bool,
    backend: Backend,
    profile: gt_codegen_llvm::Opt,
    /// edition của ngôn ngữ (`--edition=N`, mặc định 1; ADR-P2-01/09)
    edition: u32,
    /// đối số của chương trình (`gritc run … -- đối số`)
    run_args: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Backend {
    Interpreter,
    Llvm,
}

/// Backend mặc định (ADR-029 Q63): `llvm` khi bản dựng có feature `llvm`, ngược lại `interpreter`. Luôn được ghi rõ trong đầu ra.
const fn default_backend() -> Backend {
    if cfg!(feature = "llvm") {
        Backend::Llvm
    } else {
        Backend::Interpreter
    }
}

/// `help`, hoặc `--help`/`-h` ở bất kỳ đâu trước `--` (sau đó là đối số của chương trình).
#[must_use]
pub fn asks_for_help(args: &[String]) -> bool {
    matches!(args.first().map(String::as_str), Some("help"))
        || args
            .iter()
            .take_while(|a| *a != "--")
            .any(|a| a == "--help" || a == "-h")
}

fn usage_err(msg: &str) -> i32 {
    eprintln!("gritc: {msg}\n{USAGE}");
    3
}

fn parse(args: &[String]) -> Result<Cli, String> {
    let mut it = args.iter();
    let cmd = it.next().ok_or_else(|| "thiếu lệnh".to_string())?.clone();
    let mut cli = Cli {
        cmd,
        path: None,
        json: false,
        deny_yellow: false,
        checks: crate::pipeline::DEFAULT_CHECKS,
        ranking: false,
        verbose: false,
        out: None,
        fmt_check: false,
        backend: default_backend(),
        profile: gt_codegen_llvm::Opt::Dev,
        edition: 1,
        run_args: Vec::new(),
    };
    while let Some(a) = it.next() {
        let applicable = match a.split('=').next().unwrap_or_default() {
            "--backend" | "--profile" => matches!(cli.cmd.as_str(), "run" | "build"),
            "--json" | "--deny-yellow" | "--checks" | "--term" | "--verbose" => {
                matches!(cli.cmd.as_str(), "check" | "run" | "build")
            }
            "--edition" => matches!(cli.cmd.as_str(), "check" | "run" | "build" | "fmt"),
            _ => true,
        };
        if !applicable {
            return Err(format!("lệnh {} không nhận {a}", cli.cmd));
        }
        match a.as_str() {
            "--" if cli.cmd == "run" => {
                cli.run_args = it.by_ref().cloned().collect();
            }
            "--json" => cli.json = true,
            "--deny-yellow" => cli.deny_yellow = true,
            "--check" => cli.fmt_check = true,
            "--checks=all" => cli.checks = Checks::All,
            "--checks=proven" => cli.checks = Checks::Proven,
            "--checks=cross" => cli.checks = Checks::CrossChecked,
            "--term=ranking" => cli.ranking = true,
            "--verbose" => cli.verbose = true,
            "--backend=interpreter" => cli.backend = Backend::Interpreter,
            "--backend=llvm" => cli.backend = Backend::Llvm,
            "--profile=dev" => cli.profile = gt_codegen_llvm::Opt::Dev,
            "--profile=release" => cli.profile = gt_codegen_llvm::Opt::Release,
            "--profile=release-o2" => cli.profile = gt_codegen_llvm::Opt::ReleaseO2,
            "-o" => {
                cli.out = Some(
                    it.next()
                        // `-o --deny-yellow` từng nuốt cờ làm tên tệp (FB-CLI-1); tệp tên bắt đầu bằng `-` viết `./-tên`
                        .filter(|p| !p.starts_with('-'))
                        .ok_or_else(|| "`-o` cần đường dẫn".to_string())?
                        .clone(),
                );
            }
            s if s.starts_with("--edition=") => {
                let v = &s["--edition=".len()..];
                match v.parse::<u32>() {
                    Ok(n) if crate::SUPPORTED_EDITIONS.contains(&n) => cli.edition = n,
                    _ => {
                        return Err(format!(
                            "`{s}`: edition phải là số nguyên đã hỗ trợ ({})",
                            crate::SUPPORTED_EDITIONS
                                .iter()
                                .map(u32::to_string)
                                .collect::<Vec<_>>()
                                .join(", ")
                        ));
                    }
                }
            }
            s if s.starts_with("--backend=") => {
                return Err(format!(
                    "`{s}`: chỉ nhận --backend=llvm hoặc --backend=interpreter"
                ));
            }
            s if s.starts_with("--profile=") => {
                return Err(format!(
                    "`{s}`: chỉ nhận --profile=dev, --profile=release hoặc --profile=release-o2"
                ));
            }
            s if s.starts_with("--term=") => {
                return Err(format!("`{s}`: chỉ nhận --term=ranking"));
            }
            s if s.starts_with("--checks=") => {
                return Err(format!("`{s}`: chỉ nhận --checks=all hoặc --checks=proven"));
            }
            s if s.starts_with('-') => return Err(format!("đối số lạ `{s}`")),
            s => {
                if cli.path.is_some() || matches!(cli.cmd.as_str(), "lsp" | "doctor") {
                    return Err(format!("thừa đối số `{s}`"));
                }
                cli.path = Some(s.to_string());
            }
        }
    }
    // cờ mà lệnh không dùng thì từ chối, không bỏ qua im lặng: `fmt a.gt -o b.gt` từng ghi đè `a.gt` (FB-CLI-1)
    if cli.out.is_some() && cli.cmd != "build" {
        return Err("`-o` chỉ dùng với `gritc build`".to_string());
    }
    if cli.fmt_check && cli.cmd != "fmt" {
        return Err("`--check` chỉ dùng với `gritc fmt`".to_string());
    }
    // chế độ XOÁ check (`--checks=proven`) là THỬ NGHIỆM và KHÔNG được dùng bởi hồ sơ release (lệnh Giang 2026-10-14, mục 5)
    if cli.checks != Checks::All && cli.profile.is_release() {
        return Err(
            "`--checks=proven`/`--checks=cross` (thử nghiệm: xoá check đã chứng minh) không được dùng cùng `--profile=release*`: hồ sơ release luôn giữ mọi check"
                .to_string(),
        );
    }
    // R8 nhận THÊM chương trình (gỡ E0701) nên cũng là thử nghiệm, không dùng cho hồ sơ release
    if cli.ranking && cli.profile.is_release() {
        return Err(
            "`--term=ranking` (thử nghiệm R8: nhận thêm vòng lặp bằng hàm xếp hạng) không được dùng cùng `--profile=release*`"
                .to_string(),
        );
    }
    Ok(cli)
}

/// Đọc đầu vào: một tệp `.gt` hoặc mọi `.gt` trong thư mục (sắp theo tên).
fn load(path: &str) -> Result<Vec<SourceInput>, String> {
    let p = Path::new(path);
    let read = |q: &Path| -> Result<SourceInput, String> {
        let text = std::fs::read_to_string(q)
            .map_err(|e| format!("không đọc được {}: {e}", q.display()))?;
        let text = gt_span::normalize_newlines(text);
        let file = q
            .file_name()
            .map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned());
        // tên tệp là tên module: tệp có tên không phải định danh (`01_add.gt`, `my-prog.gt`) vẫn dùng được (G1, Seed 1.0)
        let name = gt_resolve::module_file_name_for(&file);
        if name != file {
            eprintln!("gritc: `{file}` không phải tên module hợp lệ; dùng tên module `{name}`");
        }
        Ok(SourceInput { name, text })
    };
    if p.is_dir() {
        let mut files: Vec<PathBuf> = Vec::new();
        for e in std::fs::read_dir(p).map_err(|e| format!("không đọc được thư mục {path}: {e}"))?
        {
            // mục thư mục không đọc được KHÔNG được âm thầm bị bỏ khỏi tập đầu vào (sẽ cho phán quyết xanh trên tập con) — FAIL_OPEN_AUDIT R3
            let q = e
                .map_err(|e| format!("không đọc được mục trong thư mục {path}: {e}"))?
                .path();
            if q.extension().is_some_and(|x| x == "gt") {
                files.push(q);
            }
        }
        files.sort();
        if files.is_empty() {
            if p.join("rig.toml").is_file() {
                return Err(format!(
                    "thư mục {path} là một gói (có rig.toml) và `gritc check` chỉ đọc tệp .gt nằm ngay trong thư mục, nên CHƯA kiểm gì: chạy `rig check` trong thư mục đó"
                ));
            }
            return Err(format!("thư mục {path} không có tệp .gt"));
        }
        if p.join("rig.toml").is_file() {
            eprintln!(
                "gritc: thư mục {path} là một gói (có rig.toml) nhưng chỉ tệp .gt nằm ngay trong thư mục được đọc, mã còn lại của gói CHƯA được kiểm: chạy `rig check` trong thư mục đó"
            );
        }
        files.iter().map(|q| read(q)).collect()
    } else if p.is_file() {
        Ok(vec![read(p)?])
    } else {
        Err(format!("không có tệp hoặc thư mục {path}"))
    }
}

fn options(cli: &Cli) -> Options {
    // Chèn lỗi để KIỂM cổng (chỉ làm gritc từ chối thêm): GRITC_FAULT=panic:<pass> | skip:<pass>
    let fault = std::env::var("GRITC_FAULT").ok().and_then(|v| {
        let (k, name) = v.split_once(':')?;
        match k {
            "panic" => Some(Fault::Panic(name.to_string())),
            "skip" => Some(Fault::Skip(name.to_string())),
            _ => None,
        }
    });
    Options {
        checks: cli.checks,
        deny_yellow: cli.deny_yellow,
        fault,
        edition: cli.edition,
        ranking: cli.ranking,
    }
}

fn emit_ranking(res: &CheckResult, cli: &Cli) {
    if cli.verbose {
        // R8: hàm xếp hạng đã chứng nhận (stderr, không lẫn vào JSON/văn bản chẩn đoán); chế độ thường không in gì
        for n in &res.ranking_notes {
            eprintln!("{n}");
        }
    }
}

fn emit(res: &CheckResult, cli: &Cli, phase: Phase, run: Option<&RunReport>, att: Option<&str>) {
    emit_ranking(res, cli);
    if cli.json {
        println!("{}", json_report(res, cli.deny_yellow, phase, run, att));
    } else {
        eprint!("{}", human_report(res, false));
    }
}

fn cmd_check(cli: &Cli) -> i32 {
    let Some(path) = &cli.path else {
        return usage_err("thiếu đường dẫn");
    };
    let inputs = match load(path) {
        Ok(i) => i,
        Err(e) => return usage_err(&e),
    };
    let res = match check(&inputs, &options(cli)) {
        Ok(r) => r,
        Err(e) => return usage_err(&e),
    };
    emit(&res, cli, Phase::Check, None, None);
    check_exit_code(res.verdict)
}

/// Lỗi backend llvm ⇒ thông báo + mã thoát. IR Guard từ chối ⇒ ĐỎ (E1101, mã 1) in như mọi chẩn đoán; còn lại ⇒ thông báo môi trường/nội bộ.
#[cfg(feature = "llvm")]
fn native_failure(res: &mut CheckResult, cli: &Cli, e: &crate::native::NativeError) -> i32 {
    if let crate::native::NativeError::Guard(v) = e {
        res.reject_ir(v);
        res.backend = "llvm";
        let phase = if cli.cmd == "run" {
            Phase::Run
        } else {
            Phase::Check
        };
        emit(res, cli, phase, None, None);
        return check_exit_code(res.verdict);
    }
    eprintln!("gritc: backend llvm: {e}");
    e.exit_code()
}

#[cfg(feature = "llvm")]
fn build_llvm(cli: &Cli, mut res: CheckResult, path: &str) -> i32 {
    let code = check_exit_code(res.verdict);
    let Some(art) = res.open_gate() else {
        return 2;
    };
    let out = cli.out.clone().unwrap_or_else(|| {
        let stem = Path::new(path)
            .file_stem()
            .map_or_else(|| "out".to_string(), |s| s.to_string_lossy().into_owned());
        format!("{stem}.exe")
    });
    let att = crate::pipeline::attestation(&res, &crate::pipeline::mir_dump(art));
    match crate::native::build_exe_profile(art, Path::new(&out), false, &att, cli.profile) {
        Err(e) => return native_failure(&mut res, cli, &e),
        Ok(info) => {
            if let Some(post) = &info.ir_post_sha256 {
                eprintln!(
                    "gritc: hồ sơ release; băm IR trước tối ưu {} và sau tối ưu {post}",
                    info.ir_pre_sha256
                );
            }
        }
    }
    res.backend = "llvm";
    emit(&res, cli, Phase::Check, None, Some(&att));
    if !cli.json {
        eprintln!("gritc: đã ghi {out} (backend: llvm)");
    }
    code
}

#[cfg(not(feature = "llvm"))]
fn build_llvm(_cli: &Cli, _res: CheckResult, _path: &str) -> i32 {
    usage_err("bản gritc này dựng không có backend llvm (--no-default-features)")
}

/// Dựng exe vào thư mục tạm, chạy, dọn. `Err(mã)`: lỗi môi trường/codegen đã in thông báo.
#[cfg(feature = "llvm")]
fn run_llvm(
    art: &crate::pipeline::Artifacts,
    res: &mut CheckResult,
    cli: &Cli,
) -> Result<RunReport, i32> {
    // V3-38: thư mục tạm khó đoán + 0700 (không dùng `/tmp/gritc-<pid>` đoán được)
    let dir = match crate::native::secure_temp_dir("gritc") {
        Ok(d) => d,
        Err(e) => return Err(usage_err(&format!("không tạo được thư mục tạm: {e}"))),
    };
    let exe = dir.join("prog.exe");
    let att = crate::pipeline::attestation(res, &crate::pipeline::mir_dump(art));
    let r = match crate::native::build_exe_profile(art, &exe, true, &att, cli.profile) {
        Ok(_) => Ok(crate::native::run_with_output(
            &exe,
            &cli.run_args,
            None,
            cli.json,
        )),
        Err(e) => Err(native_failure(res, cli, &e)),
    };
    let _ = std::fs::remove_dir_all(&dir);
    r
}

#[cfg(not(feature = "llvm"))]
fn run_llvm(
    _art: &crate::pipeline::Artifacts,
    _res: &mut CheckResult,
    _cli: &Cli,
) -> Result<RunReport, i32> {
    Err(usage_err(
        "bản gritc này dựng không có backend llvm (--no-default-features)",
    ))
}

fn cmd_build(cli: &Cli) -> i32 {
    let Some(path) = &cli.path else {
        return usage_err("thiếu đường dẫn");
    };
    let inputs = match load(path) {
        Ok(i) => i,
        Err(e) => return usage_err(&e),
    };
    let res = match check(&inputs, &options(cli)) {
        Ok(r) => r,
        Err(e) => return usage_err(&e),
    };
    let mut res = res;
    if cli.backend == Backend::Llvm {
        res.backend = "llvm";
    }
    let code = check_exit_code(res.verdict);
    // CỔNG: chỉ XANH/VÀNG mới có sản phẩm để ghi. ĐỎ/ICE ⇒ không tạo tệp nào.
    let Some(art) = res.open_gate() else {
        emit(&res, cli, Phase::Check, None, None);
        return code;
    };
    if cli.backend == Backend::Llvm {
        if let Err(e) = crate::runner::find_main(&art.obl.bodies) {
            return usage_err(&e);
        }
        return build_llvm(cli, res, path);
    }
    let out = cli.out.clone().unwrap_or_else(|| {
        let stem = Path::new(path)
            .file_stem()
            .map_or_else(|| "out".to_string(), |s| s.to_string_lossy().into_owned());
        format!("{stem}.gtmir")
    });
    match write_package(Path::new(&out), &res, art) {
        Ok(att) => {
            emit(&res, cli, Phase::Check, None, Some(&att));
            if !cli.json {
                eprintln!("gritc: đã ghi gói {out} (backend: {})", res.backend);
            }
            code
        }
        Err(e) => usage_err(&e),
    }
}

fn cmd_run(cli: &Cli) -> i32 {
    let Some(path) = &cli.path else {
        return usage_err("thiếu đường dẫn");
    };
    if cli.backend == Backend::Interpreter && !cli.run_args.is_empty() {
        return usage_err(
            "bộ thông dịch không có I/O nên không nhận đối số chương trình; dùng --backend=llvm",
        );
    }
    let inputs = match load(path) {
        Ok(i) => i,
        Err(e) => return usage_err(&e),
    };
    let res = match check(&inputs, &options(cli)) {
        Ok(r) => r,
        Err(e) => return usage_err(&e),
    };
    let mut res = res;
    if cli.backend == Backend::Llvm {
        res.backend = "llvm";
    }
    let code = check_exit_code(res.verdict);
    if !res.verdict.allows_output() {
        emit(&res, cli, Phase::Check, None, None);
        return code;
    }
    emit_ranking(&res, cli);
    // VÀNG: chạy và in cảnh báo (trước khi chạy)
    if !cli.json {
        eprint!("{}", human_report(&res, false));
    }
    // CỔNG: sản phẩm chỉ lấy được khi XANH/VÀNG
    let Some(art) = res.take_gated() else {
        eprintln!("gritc: lỗi nội bộ: cổng mở nhưng không có sản phẩm để chạy");
        return 2;
    };
    if let Err(e) = crate::runner::find_main(&art.obl.bodies) {
        return usage_err(&e);
    }
    let mut site = None;
    let rr = if cli.backend == Backend::Llvm {
        match run_llvm(&art, &mut res, cli) {
            Ok(r) => {
                res.backend = "llvm";
                r
            }
            Err(code) => return code,
        }
    } else {
        let (r, _, at) = run_main_located(art, crate::runner::FUEL);
        site = at;
        r
    };
    let exit = run_exit_code(&rr.end);
    if cli.json {
        println!(
            "{}",
            json_report(&res, cli.deny_yellow, Phase::Run, Some(&rr), None)
        );
    } else {
        match &rr.end {
            RunEnd::Normal | RunEnd::ProgramExit(0) => println!(
                "chạy xong (backend: {}); main trả về {}",
                res.backend,
                rr.value.as_deref().unwrap_or("()")
            ),
            RunEnd::Aborted(k) => {
                eprintln!(
                    "chương trình abort: {k} (mã thoát {exit}, backend: {})",
                    res.backend
                );
                if let Some(at) = site.as_ref().and_then(|s| source_position(&res.sources, s)) {
                    eprintln!("  tại {at}");
                }
            }
            RunEnd::Limit => eprintln!(
                "bộ chạy tham chiếu hết giới hạn (nhiên liệu/độ sâu); chương trình chưa kết thúc (mã thoát {exit})"
            ),
            RunEnd::ProgramExit(s) => {
                eprintln!("chương trình thoát với trạng thái {s} (mã thoát {exit})")
            }
            RunEnd::Internal(m) => eprintln!("gritc: lỗi nội bộ khi chạy: {m}"),
            RunEnd::Unsupported(what) => eprintln!(
                "gritc: backend thông dịch chưa hỗ trợ `{what}` (thường là I/O); chạy với --backend=llvm"
            ),
        }
    }
    exit
}

/// tài liệu `gritc explain <mã>` (dùng chung với LSP hover)
pub(crate) fn explain_text(code: &str) -> Option<&'static str> {
    EXPLAIN.iter().find(|(c, _)| *c == code).map(|(_, d)| *d)
}

fn cmd_explain(cli: &Cli) -> i32 {
    let Some(code) = &cli.path else {
        return usage_err("thiếu mã (vd `gritc explain E0601`)");
    };
    if gt_diag::Code::parse(code).is_err() {
        return usage_err(&format!(
            "`{code}` không phải mã hợp lệ (dạng E0601, S101, N0601)"
        ));
    }
    match EXPLAIN.iter().find(|(c, _)| c == code) {
        Some((_, doc)) => {
            println!("{doc}");
            0
        }
        None => usage_err(&format!(
            "chưa có tài liệu cho mã `{code}` trong docs/errors/"
        )),
    }
}

/// Tập mã chẩn đoán (đã sắp) của `check` trên MỘT tệp; `None` nếu đầu vào không hợp lệ cho `check`.
fn check_codes(name: &str, text: &str, edition: u32) -> Option<Vec<String>> {
    let inputs = [SourceInput {
        name: name.to_string(),
        text: text.to_string(),
    }];
    let opts = Options {
        edition,
        ..Options::default()
    };
    let res = check(&inputs, &opts).ok()?;
    let mut v: Vec<String> = res
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect();
    v.sort();
    // ICE: bộ kiểm chưa nói gì về chương trình, hai ICE giống nhau không phải là tương đương (FB-DRVY-2)
    (!v.iter().any(|c| c == "E9901")).then_some(v)
}

/// V4-21: `check(fmt(x))` phải cho CÙNG tập mã chẩn đoán với `check(x)`; khác ⇒ `Err` (fmt từ chối ghi, không bao giờ ghi mã đã bị đổi nghĩa).
fn fmt_preserves_check(name: &str, text: &str, out: &str, edition: u32) -> Result<(), String> {
    let (a, b) = (
        check_codes(name, text, edition),
        check_codes(name, out, edition),
    );
    if a.is_some() && a == b {
        Ok(())
    } else {
        Err(format!(
            "định dạng làm đổi kết quả check (gốc {a:?}, sau fmt {b:?}); đây là lỗi của gritc fmt, tệp KHÔNG bị sửa"
        ))
    }
}

fn cmd_fmt(cli: &Cli) -> i32 {
    let Some(path) = &cli.path else {
        return usage_err("thiếu đường dẫn");
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => gt_span::normalize_newlines(t),
        Err(e) => return usage_err(&format!("không đọc được {path}: {e}")),
    };
    let name = Path::new(path)
        .file_name()
        .map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
    // như `load`: tên tệp không phải định danh làm `check` lỗi cả hai lần, và phép so khứ-hồi thành `None == None` (FB-CLI-1)
    let name = gt_resolve::module_file_name_for(&name);
    match gt_fmt::format_with_edition(&name, &text, cli.edition) {
        Ok(out) => {
            // V4-21: bất biến vòng khứ-hồi — định dạng không được đổi kết quả `check` (cùng tập mã chẩn đoán); vi phạm ⇒ KHÔNG ghi, thoát 1
            if let Err(why) = fmt_preserves_check(&name, &text, &out, cli.edition) {
                eprintln!("gritc fmt: từ chối {path}: {why}");
                return 2;
            }
            if cli.fmt_check {
                if out == text {
                    0
                } else {
                    eprintln!("gritc fmt: {path} chưa đúng định dạng chuẩn");
                    1
                }
            } else {
                if out != text
                    && let Err(e) = std::fs::canonicalize(path)
                        .and_then(|dest| crate::runner::replace_file(&dest, out.as_bytes()))
                {
                    return usage_err(&format!("không ghi được {path}: {e}"));
                }
                0
            }
        }
        Err(e) => {
            // từ chối định dạng (E1301 khi không gắn được comment, lỗi cú pháp, ICE): tuyệt đối KHÔNG sửa tệp
            let sf = gt_span::SourceFile::new(name.clone(), text.clone()).ok();
            for d in &e.report.diagnostics {
                match &sf {
                    Some(f) => eprint!(
                        "{}",
                        gt_diag::render_human(d, f, &gt_diag::RenderOptions { color: false })
                    ),
                    None => eprintln!("{}: {}", d.code.as_str(), d.message),
                }
            }
            e.report.exit_code(false)
        }
    }
}

/// `gritc doctor` (S5a): kiểm môi trường; MỖI mục in `OK`/`LỖI` + cách sửa; cuối cùng dựng và chạy thử một chương trình nhỏ THẬT.
#[cfg(feature = "llvm")]
fn cmd_doctor() -> i32 {
    let mut bad = 0;
    let mut line = |ok: bool, name: &str, detail: String, fix: &str| {
        if ok {
            println!("OK   {name}: {detail}");
        } else {
            bad += 1;
            println!("LỖI  {name}: {detail}\n     → {fix}");
        }
    };
    println!(
        "gritc doctor — gritc {} · {} {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    line(
        true,
        "backend llvm",
        "có trong bản dựng này".to_string(),
        "",
    );
    match crate::native::runtime_lib_path() {
        Ok(p) => line(true, "runtime (gt-rt)", p.display().to_string(), ""),
        Err(e) => line(
            false,
            "runtime (gt-rt)",
            e.to_string(),
            "dựng: `cargo build --release --manifest-path runtime/gt-rt/Cargo.toml`, hoặc đặt GRIT_RT_LIB=<đường dẫn libgt_rt.a|gt_rt.lib>",
        ),
    }
    match crate::native::linker_probe() {
        Ok(v) => line(true, "trình liên kết", v, ""),
        Err(e) => line(
            false,
            "trình liên kết",
            e.to_string(),
            "Linux: cài `build-essential` (cung cấp `cc`); Windows: cài Visual Studio Build Tools (link.exe)",
        ),
    }
    let tmp = std::env::temp_dir();
    // V3-38: thư mục mới tên khó đoán, quyền 0700 (tên theo pid cho phép đặt trước symlink để thay chương trình sắp chạy)
    let made = crate::native::secure_temp_dir("gritc-doctor");
    match &made {
        Ok(_) => line(
            true,
            "thư mục tạm",
            format!("{} ghi được", tmp.display()),
            "",
        ),
        Err(e) => line(
            false,
            "thư mục tạm",
            format!("{}: {e}", tmp.display()),
            "đặt TMPDIR/TEMP tới một thư mục ghi được",
        ),
    }
    // dựng và chạy thử THẬT: phủ LLVM, IR Guard, runtime, trình liên kết và quyền chạy
    let smoke = made.as_ref().is_ok_and(|probe| {
        let src = probe.join("probe.gt");
        std::fs::write(&src, "ƒ main() → u64 ! ∅ { 40u64 + 2u64 }\n").is_ok()
            && std::env::current_exe().is_ok_and(|me| {
                std::process::Command::new(me)
                    .args(["run"])
                    .arg(&src)
                    .env_remove("GRIT_NOTES")
                    .output()
                    .is_ok_and(|o| {
                        let t = String::from_utf8_lossy(&o.stdout).into_owned()
                            + &String::from_utf8_lossy(&o.stderr);
                        o.status.success() && t.contains("main trả về 42")
                    })
            })
    });
    if let Ok(probe) = &made {
        let _ = std::fs::remove_dir_all(probe);
    }
    line(
        smoke,
        "dựng và chạy thử",
        if smoke {
            "chương trình mẫu cho đúng 42 (LLVM + IR Guard + runtime + liên kết)".to_string()
        } else {
            "không dựng/chạy được chương trình mẫu".to_string()
        },
        "xem các mục LỖI ở trên; nếu tất cả OK mà vẫn hỏng: chạy `gritc run <tệp>` bằng tay và đọc thông báo; LLVM 20 (libLLVM-20.so / LLVM-C.dll) phải có",
    );
    if bad == 0 {
        println!("doctor: XANH");
        0
    } else {
        println!("doctor: ĐỎ ({bad} mục)");
        3
    }
}

#[cfg(not(feature = "llvm"))]
fn cmd_doctor() -> i32 {
    println!(
        "gritc doctor: bản dựng này KHÔNG có backend llvm (--no-default-features): chỉ `check`/`fmt`/`explain` và thông dịch"
    );
    println!("doctor: ĐỎ (không có backend llvm)");
    3
}

/// Điểm vào: trả mã thoát.
#[must_use]
pub fn main(args: Vec<String>) -> i32 {
    if args.first().map(String::as_str) == Some("--version") {
        println!(
            "gritc {} (backend mặc định: {})",
            env!("CARGO_PKG_VERSION"),
            if default_backend() == Backend::Llvm {
                "llvm"
            } else {
                "interpreter"
            }
        );
        return 0;
    }
    if asks_for_help(&args) {
        print!("{USAGE}");
        return 0;
    }
    let cli = match parse(&args) {
        Ok(c) => c,
        Err(e) => return usage_err(&e),
    };
    if cli.backend == Backend::Interpreter && cli.profile.is_release() {
        eprintln!(
            "gritc: cảnh báo: hồ sơ tối ưu hoá --profile=release hoặc --profile=release-o2 chỉ có tác dụng với LLVM"
        );
    }
    match cli.cmd.as_str() {
        "check" => cmd_check(&cli),
        "build" => cmd_build(&cli),
        "run" => cmd_run(&cli),
        "explain" => cmd_explain(&cli),
        "fmt" => cmd_fmt(&cli),
        "doctor" => cmd_doctor(),
        "lsp" => crate::lsp::run(),
        other => usage_err(&format!("lệnh lạ `{other}`")),
    }
}

/// `tệp:dòng:cột` của một [`crate::runner::AbortSite`]; `None` nếu tệp không nằm trong đầu vào (prelude).
fn source_position(
    sources: &[(String, String)],
    site: &crate::runner::AbortSite,
) -> Option<String> {
    let (name, text) = sources.iter().find(|(n, _)| *n == site.0)?;
    // tệp dài quá `u32` không qua được trình nạp nguồn, nên nhánh này không đạt tới: chỉ mất dòng "tại …"
    let Ok(file) = gt_span::SourceFile::new(name.clone(), text.clone()) else {
        return None;
    };
    let at = file.line_col(site.1)?;
    Some(format!("{name}:{}:{}", at.line, at.col))
}

#[cfg(test)]
mod fmt_invariant_tests {
    use super::fmt_preserves_check;

    /// V4-21: bất biến từ chối đầu ra làm đổi `check` (ở đây: đầu ra cố tình hỏng cú pháp) và chấp nhận đầu ra tương đương.
    #[test]
    fn fmt_refuses_an_output_that_changes_check_results() {
        let ok = "ƒ main() → u32 ! ∅ { 0u32 }\n";
        let bad = "ƒ main() → u32 ! ∅ { 0u32 \n";
        assert!(fmt_preserves_check("bad-name.gt", ok, ok, 1).is_err());
        assert!(fmt_preserves_check("main.gt", ok, ok, 1).is_ok());
        assert!(fmt_preserves_check("main.gt", ok, bad, 1).is_err());
        assert!(fmt_preserves_check("main.gt", bad, ok, 1).is_err());
    }
}
