//! Dòng lệnh `rig`: new | check | build | run | test | add | lock | fmt | clean.
//!
//! MÃ THOÁT (D17, ADR-030 §4): mã của GRITC được CHUYỂN NGUYÊN khi lỗi đến từ gritc (0 qua | 1 ĐỎ | 2 ICE | 3 lỗi dùng/IO/chưa hỗ trợ của gritc |
//! `run`: 70 abort, 100+s). Lỗi của CHÍNH RIG dùng vùng riêng 10–13 để không lẫn nghĩa với mã 3 của gritc:
//! 10 `rig.lock` thiếu (với `--locked`) hoặc lệch | 11 dự án/manifest sai (rig.toml, vòng, trùng tên/module, thiếu main) | 12 dùng sai lệnh | 13 IO/môi trường của rig.
//! `rig test` có test hỏng ⇒ 1.
use crate::lock;
use crate::project::{self, Project};
use gt_driver::pipeline::{CheckResult, DEFAULT_CHECKS, Options};
use gt_driver::render::human_report;
#[cfg(feature = "llvm")]
use gt_driver::verdict::RunEnd;
use gt_driver::verdict::{check_exit_code, run_exit_code};
use gt_resolve::SourceInput;
use std::path::{Path, PathBuf};

const USAGE: &str = "dùng: rig <lệnh> …\n  rig new <tên> [--no-std] tạo gói mới (rig.toml, src/main.gt, rig.lock)\n  rig new --lib <tên>      tạo thư viện và test mẫu không phụ thuộc std\n  rig check [--locked] [--deny-yellow]  khoá + gritc check toàn bộ đồ thị gói\n  rig build [--locked] [--deny-yellow] [--profile=dev|release|release-o2]  check rồi dựng target/<tên>.exe (hai lần dựng ⇒ nhị phân giống hệt)\n  rig run [--profile=…] [-- đối số]  build rồi chạy, chuyển đối số cho chương trình\n  rig test [<lọc>] [--locked] [--deny-yellow]  lọc tên tests/*.gt (bỏ đuôi), không khớp trả 12\n  rig test --auto [<lọc>]  lọc tên hàm, sinh test từ hợp đồng ⊳ ⊲ của hàm công khai (đối số biên; tìm phản ví dụ abort); thoát 1 nếu có\n  rig add <đường-dẫn>      thêm phụ thuộc cục bộ vào rig.toml rồi khoá lại\n  rig remove <tên>         bỏ phụ thuộc trực tiếp rồi khoá lại\n  rig tree                 cây phụ thuộc, (*) đánh dấu gói lặp\n  rig doc [gói]            Markdown API công khai của gói gốc hoặc phụ thuộc\n  rig lock                 ghi rig.lock (băm nội dung từng gói)\n  rig fmt [--check]        định dạng src/ và tests/ của gói gốc\n  rig clean                xoá target/\nMã thoát: mã gritc chuyển nguyên (0 qua | 1 ĐỎ/test hỏng | 2 ICE | 3 lỗi của gritc | run: 70 abort, 100+s) | mã riêng của rig: 10 rig.lock thiếu/lệch | 11 dự án/manifest sai | 12 dùng sai | 13 IO/môi trường\n";

/// Mã thoát của lỗi do CHÍNH rig (không lẫn với mã gritc 0–3/70/71/100+).
pub const E_LOCK: i32 = 10;
pub const E_PROJECT: i32 = 11;
pub const E_USAGE: i32 = 12;
pub const E_IO: i32 = 13;

/// Như macro của std nhưng đầu đọc đóng ống sớm (`| head`) không làm sập và không đổi mã thoát (FB-RUNX-3).
macro_rules! println {
    ($($a:tt)*) => { gt_driver::runner::say(&mut std::io::stdout(), format_args!("{}\n", format_args!($($a)*))) };
}
macro_rules! print {
    ($($a:tt)*) => { gt_driver::runner::say(&mut std::io::stdout(), format_args!($($a)*)) };
}
macro_rules! eprintln {
    ($($a:tt)*) => { gt_driver::runner::say(&mut std::io::stderr(), format_args!("{}\n", format_args!($($a)*))) };
}
macro_rules! eprint {
    ($($a:tt)*) => { gt_driver::runner::say(&mut std::io::stderr(), format_args!($($a)*)) };
}

fn usage_err(msg: &str) -> i32 {
    eprintln!("rig: {msg}\n{USAGE}");
    E_USAGE
}

fn fail_with(code: i32, msg: &str) -> i32 {
    eprintln!("rig: {msg}");
    code
}

/// lỗi IO/môi trường của rig
fn fail(msg: &str) -> i32 {
    fail_with(E_IO, msg)
}

struct Args {
    cmd: String,
    pos: Vec<String>,
    deny_yellow: bool,
    check: bool,
    locked: bool,
    no_std: bool,
    lib: bool,
    auto: bool,
    /// `--profile=…` của `build`/`run`; `None` = `dev`
    profile: Option<String>,
    /// đối số của chương trình (`rig run -- đối số`)
    run_args: Vec<String>,
}

fn parse(args: &[String]) -> Result<Args, String> {
    // sau `--` là đối số của chương trình; lệnh khác `run` thì `--` là đối số lạ
    let (args, run_args) = match args.iter().position(|a| a == "--") {
        Some(i) if args[0] == "run" => (&args[..i], args[i + 1..].to_vec()),
        _ => (args, Vec::new()),
    };
    let mut it = args.iter();
    let cmd = it.next().ok_or_else(|| "thiếu lệnh".to_string())?.clone();
    let mut a = Args {
        cmd,
        pos: Vec::new(),
        deny_yellow: false,
        check: false,
        locked: false,
        no_std: false,
        lib: false,
        auto: false,
        profile: None,
        run_args,
    };
    for s in it {
        match s.as_str() {
            "--deny-yellow" => a.deny_yellow = true,
            "--check" => a.check = true,
            "--locked" => a.locked = true,
            "--no-std" => a.no_std = true,
            "--lib" => a.lib = true,
            "--auto" => a.auto = true,
            x if x.starts_with("--profile=") => {
                if !matches!(
                    x,
                    "--profile=dev" | "--profile=release" | "--profile=release-o2"
                ) {
                    return Err(format!(
                        "`{x}`: chỉ nhận --profile=dev, --profile=release hoặc --profile=release-o2"
                    ));
                }
                a.profile = Some(x.to_string());
            }
            x if x.starts_with('-') => return Err(format!("đối số lạ `{x}`")),
            x => a.pos.push(x.to_string()),
        }
    }
    // cờ và đối số mà lệnh không dùng là dùng sai, không lặng lẽ bỏ qua (FB-RIGZ-4)
    let (flags, takes_pos): (&[&str], bool) = match a.cmd.as_str() {
        "new" => (&["--no-std", "--lib"], true),
        "add" | "remove" | "doc" => (&[], true),
        "check" => (&["--locked", "--deny-yellow"], false),
        "build" | "run" => (&["--locked", "--deny-yellow", "--profile="], false),
        "test" => (&["--locked", "--deny-yellow", "--auto"], true),
        "fmt" => (&["--check"], false),
        "lock" | "clean" | "tree" => (&[], false),
        _ => return Ok(a),
    };
    if let Some(x) = args[1..].iter().find(|x| {
        x.starts_with('-')
            && !flags.contains(&x.as_str())
            && !(x.starts_with("--profile=") && flags.contains(&"--profile="))
    }) {
        return Err(format!("`rig {}` không nhận `{x}`", a.cmd));
    }
    if let (false, Some(x)) = (takes_pos, a.pos.first()) {
        return Err(format!("`rig {}` không nhận đối số `{x}`", a.cmd));
    }
    if matches!(a.cmd.as_str(), "test" | "doc")
        && (a.pos.len() > 1 || a.pos.first().is_some_and(String::is_empty))
    {
        return Err(format!("rig {} nhận tối đa một đối số không rỗng", a.cmd));
    }
    Ok(a)
}

/// Đọc dự án + ĐỐI CHIẾU rig.lock (chưa có ⇒ tạo và báo; lệch ⇒ từ chối, mã 3).
fn load_locked(dir: &Path, locked: bool) -> Result<Project, i32> {
    let p = project::load(dir).map_err(|e| fail_with(E_PROJECT, &e))?;
    let lock_path = dir.join("rig.lock");
    match std::fs::read_to_string(&lock_path) {
        Ok(existing) => lock::verify(&p, &existing).map_err(|e| fail_with(E_LOCK, &e))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && locked => {
            return Err(fail_with(
                E_LOCK,
                "--locked: không có rig.lock (chạy `rig lock` trước)",
            ));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            write_file(&lock_path, lock::render(&p).as_bytes())
                .map_err(|e| fail(&format!("không ghi được rig.lock: {e}")))?;
            eprintln!(
                "rig: chưa có rig.lock — đã tạo (băm nội dung {} gói)",
                p.pkgs.len()
            );
        }
        Err(e) => return Err(fail(&format!("không đọc được rig.lock: {e}"))),
    }
    Ok(p)
}

/// Cổng phán quyết của gritc trên một tập nguồn. `Err(mã)` = đã in lý do.
fn gate(sources: &[(String, String)], deny_yellow: bool, edition: u32) -> Result<CheckResult, i32> {
    let inputs: Vec<SourceInput> = sources
        .iter()
        .map(|(n, t)| SourceInput {
            name: n.clone(),
            text: t.clone(),
        })
        .collect();
    let res = gt_driver::check(
        &inputs,
        &Options {
            checks: DEFAULT_CHECKS,
            deny_yellow,
            fault: None,
            edition,
            ranking: false,
        },
    )
    .map_err(|e| {
        // lỗi đầu vào do gritc từ chối (vd tên module không hợp lệ): chuyển mã 3 của gritc
        eprintln!("rig: gritc: đầu vào không hợp lệ: {e}");
        3
    })?;
    eprint!("{}", human_report(&res, false));
    if !res.verdict.allows_output() {
        return Err(check_exit_code(res.verdict));
    }
    Ok(res)
}

#[cfg(feature = "llvm")]
fn compile(res: &mut CheckResult, out: &Path, profile: Option<&str>) -> Result<(), i32> {
    use gt_driver::native::{NativeError, Opt, build_exe_profile};
    let opt = match profile {
        Some("--profile=release") => Opt::Release,
        Some("--profile=release-o2") => Opt::ReleaseO2,
        _ => Opt::Dev,
    };
    let Some(art) = res.open_gate() else {
        return Err(2);
    };
    if let Err(e) = gt_driver::runner::find_main(&art.obl.bodies) {
        let library = if Path::new("src/main.gt").exists() {
            ""
        } else {
            " (gói không có src/main.gt là thư viện: dùng `rig check` hoặc `rig test`)"
        };
        return Err(fail_with(E_PROJECT, &format!("{e}{library}")));
    }
    let att = gt_driver::pipeline::attestation(res, &gt_driver::pipeline::mir_dump(art));
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| fail(&format!("không tạo được {}: {e}", parent.display())))?;
    }
    match build_exe_profile(art, out, false, &att, opt) {
        Ok(_) => Ok(()),
        Err(NativeError::Guard(v)) => {
            res.reject_ir(&v);
            res.backend = "llvm";
            eprint!("{}", human_report(res, false));
            Err(check_exit_code(res.verdict))
        }
        Err(e) => {
            eprintln!("rig: backend llvm: {e}");
            Err(e.exit_code())
        }
    }
}

#[cfg(not(feature = "llvm"))]
fn compile(_res: &mut CheckResult, _out: &Path, _profile: Option<&str>) -> Result<(), i32> {
    Err(fail(
        "bản rig này dựng không có backend llvm (--no-default-features)",
    ))
}

fn exe_path(dir: &Path, name: &str) -> PathBuf {
    dir.join("target").join(format!("{name}.exe"))
}

fn cwd() -> Result<PathBuf, i32> {
    std::env::current_dir().map_err(|e| fail(&format!("không biết thư mục hiện tại: {e}")))
}

fn cmd_check(a: &Args) -> i32 {
    let dir = match cwd() {
        Ok(d) => d,
        Err(c) => return c,
    };
    let p = match load_locked(&dir, a.locked) {
        Ok(p) => p,
        Err(c) => return c,
    };
    match gate(&p.sources(false), a.deny_yellow, p.root().edition) {
        Ok(_) => 0,
        Err(c) => c,
    }
}

fn build_root(a: &Args, dir: &Path) -> Result<(Project, PathBuf), i32> {
    let p = load_locked(dir, a.locked)?;
    let mut res = gate(&p.sources(false), a.deny_yellow, p.root().edition)?;
    let out = exe_path(dir, &p.root().name);
    compile(&mut res, &out, a.profile.as_deref())?;
    Ok((p, out))
}

fn cmd_build(a: &Args) -> i32 {
    let dir = match cwd() {
        Ok(d) => d,
        Err(c) => return c,
    };
    match build_root(a, &dir) {
        Ok((_, out)) => {
            eprintln!("rig: đã dựng {}", out.display());
            0
        }
        Err(c) => c,
    }
}

fn cmd_run(a: &Args) -> i32 {
    let dir = match cwd() {
        Ok(d) => d,
        Err(c) => return c,
    };
    let out = match build_root(a, &dir) {
        Ok((_, o)) => o,
        Err(c) => return c,
    };
    match std::process::Command::new(&out).args(&a.run_args).status() {
        // V3-38: mã âm (NTSTATUS Windows) là sập ⇒ ICE (2), không phải ProgramExit(1)
        Ok(st) => run_exit_code(&gt_driver::verdict::run_end_from_exit(st.code(), "")),
        Err(e) => fail(&format!("không chạy được {}: {e}", out.display())),
    }
}

/// Tệp `.gt` trong thư mục con không được chạy/định dạng: phải là lỗi, không âm thầm bỏ qua (FB-RIG-1). Thư mục con không có `.gt` (dữ liệu test) thì được.
fn reject_nested_sources(entry: &Path, sub: &str, depth: u32) -> Result<(), String> {
    // theo cả liên kết tới thư mục (FB-RIGZ-1); liên kết gãy không phải thư mục, tệp `.gt` gãy được báo khi đọc
    let kind = match std::fs::metadata(entry) {
        Ok(k) => k,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && entry.is_symlink() => return Ok(()),
        Err(e) => return Err(format!("không đọc được {}: {e}", entry.display())),
    };
    if !kind.is_dir() {
        return Ok(());
    }
    if depth > 32 {
        return Err(format!(
            "{}: thư mục lồng quá sâu hoặc liên kết vòng",
            entry.display()
        ));
    }
    let rd =
        std::fs::read_dir(entry).map_err(|e| format!("không đọc được {}: {e}", entry.display()))?;
    for e in rd {
        let p = e
            .map_err(|e| format!("lỗi đọc mục trong {}: {e}", entry.display()))?
            .path();
        if p.file_name()
            .is_some_and(|x| x.to_string_lossy().ends_with(".gt"))
        {
            return Err(format!(
                "{}: thư mục con trong {sub}/ chưa hỗ trợ (đặt tệp .gt ngay trong {sub}/)",
                p.display()
            ));
        }
        reject_nested_sources(&p, sub, depth + 1)?;
    }
    Ok(())
}

#[cfg(feature = "llvm")]
fn cmd_test(a: &Args) -> i32 {
    let dir = match cwd() {
        Ok(d) => d,
        Err(c) => return c,
    };
    let p = match load_locked(&dir, a.locked) {
        Ok(p) => p,
        Err(c) => return c,
    };
    let tdir = dir.join("tests");
    let mut skipped = 0;
    let mut tests: Vec<(String, String)> = Vec::new();
    // thư mục tests/ KHÔNG có thì thôi, nhưng có mà đọc lỗi/mục lỗi thì phải báo — không được âm thầm chạy ít test hơn (FAIL_OPEN_AUDIT R3)
    let rd = match std::fs::read_dir(&tdir) {
        Ok(rd) => Some(rd),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return fail(&format!("không đọc được thư mục tests/: {e}")),
    };
    if let Some(rd) = rd {
        for e in rd {
            let e = match e {
                Ok(e) => e,
                Err(err) => return fail(&format!("lỗi đọc mục trong tests/: {err}")),
            };
            if let Err(e) = reject_nested_sources(&e.path(), "tests", 0) {
                return fail_with(E_PROJECT, &e);
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if let Some(stem) = name.strip_suffix(".gt") {
                if a.pos.first().is_some_and(|f| !stem.contains(f)) {
                    skipped += 1;
                    continue;
                }
                match std::fs::read_to_string(e.path()) {
                    Ok(t) => tests.push((name, gt_span::normalize_newlines(t))),
                    Err(err) => return fail(&format!("không đọc được tests/{name}: {err}")),
                }
            }
        }
    }
    tests.sort();
    if tests.is_empty() {
        if !a.pos.is_empty() {
            return usage_err(&format!("không khớp test nào, {skipped} bỏ qua"));
        }
        println!("0 test (thư mục tests/ trống hoặc không có)");
        return 0;
    }
    let (mut pass, mut failed, mut ice) = (0, 0, false);
    for (name, text) in &tests {
        let stem = name.trim_end_matches(".gt");
        let mut srcs = p.sources(true);
        // Test cùng tên thư viện dùng module main riêng, vẫn báo tên tệp gốc.
        let input_name = if stem == p.root().name && p.root().files.iter().any(|(n, _)| n == name) {
            "main.gt"
        } else {
            name
        };
        if srcs.iter().any(|(n, _)| n == input_name) {
            return fail_with(
                E_PROJECT,
                &format!("tests/{name} trùng tên module với một tệp src/"),
            );
        }
        srcs.push((input_name.to_owned(), text.clone()));
        srcs.sort();
        let res = {
            let inputs: Vec<SourceInput> = srcs
                .iter()
                .map(|(n, t)| SourceInput {
                    name: n.clone(),
                    text: t.clone(),
                })
                .collect();
            gt_driver::check(
                &inputs,
                &Options {
                    checks: DEFAULT_CHECKS,
                    deny_yellow: a.deny_yellow,
                    fault: None,
                    edition: p.root().edition,
                    ranking: false,
                },
            )
        };
        let mut res = match res {
            Ok(r) => r,
            Err(e) => {
                eprintln!("rig: gritc: tests/{name}: đầu vào không hợp lệ: {e}");
                return 3;
            }
        };
        if !res.verdict.allows_output() {
            eprint!("{}", human_report(&res, false));
            println!(
                "test {stem} ... FAILED (cổng gritc: {})",
                res.verdict.name()
            );
            ice |= check_exit_code(res.verdict) == 2;
            failed += 1;
            continue;
        }
        let out = dir.join("target").join("tests").join(format!("{stem}.exe"));
        match compile(&mut res, &out, None) {
            Ok(()) => {}
            Err(c) => {
                println!("test {stem} ... FAILED (dựng thất bại, mã {c})");
                ice |= c == 2;
                failed += 1;
                continue;
            }
        }
        match gt_driver::native::run_exe(&out).end {
            RunEnd::Normal | RunEnd::ProgramExit(0) => {
                println!("test {stem} ... ok");
                pass += 1;
            }
            RunEnd::Aborted(k) => {
                println!("test {stem} ... FAILED (abort: {k})");
                failed += 1;
            }
            other => {
                println!("test {stem} ... FAILED ({other:?})");
                failed += 1;
            }
        }
    }
    println!("kết quả: {pass} qua, {failed} hỏng, {skipped} bỏ qua");
    if ice { 2 } else { i32::from(failed > 0) }
}

#[derive(Debug, PartialEq, Eq)]
enum Tally {
    Ok,
    Failed,
    Skipped,
}

fn auto_report(label: &str, outcome: crate::autotest::Outcome) -> (Tally, Vec<String>) {
    use crate::autotest::Outcome;
    let mut lines = Vec::new();
    let tally = match outcome {
        Outcome::Ok {
            ran: 0,
            dropped,
            slow,
            ambiguous,
        } if slow > 0 => {
            lines.push(format!(
                    "{label} ... CHƯA KẾT LUẬN (0 lần chạy xong; {slow} hết nhiên liệu, {dropped} ngoài miền ⊳, {ambiguous} mơ hồ: không có bằng chứng)"
                ));
            Tally::Skipped
        }
        Outcome::Ok {
            ran: 0,
            dropped,
            slow: 0,
            ambiguous,
        } => {
            lines.push(format!(
                    "{label} ... BỎ QUA (cả {} ứng viên đều ngoài miền ⊳ hoặc không phân biệt được: không có đầu vào hợp lệ để thử)",
                    dropped + ambiguous
                ));
            Tally::Skipped
        }
        Outcome::Ok {
            ran,
            dropped,
            slow,
            ambiguous,
        } => {
            let slow_note = if slow > 0 {
                format!(", {slow} chậm (hết nhiên liệu — không phải lỗi)")
            } else {
                String::new()
            };
            let amb_note = if ambiguous > 0 {
                format!(
                    ", {ambiguous} mơ hồ (abort precondition mà gritc không quyết định được ⊳ của hàm — không đổ lỗi)"
                )
            } else {
                String::new()
            };
            lines.push(format!(
                "{label} ... ok (chạy {ran}, bỏ {dropped} vì ⊳ sai{slow_note}{amb_note})"
            ));
            Tally::Ok
        }
        Outcome::Failed {
            found,
            ran,
            aborted,
        } => {
            lines.push(format!(
                "{label} ... FAILED ({} phản ví dụ trong {ran} lần chạy)",
                found.len()
            ));
            for f in found.iter().take(3) {
                lines.push(format!("    {f}"));
            }
            if let Some(why) = aborted {
                lines.push(format!("    (dừng sớm, không thử tiếp được: {why})"));
            }
            Tally::Failed
        }
        Outcome::Skipped(why) => {
            lines.push(format!("{label} ... BỎ QUA ({why})"));
            Tally::Skipped
        }
    };
    (tally, lines)
}

/// `rig test --auto` (C1, ADR-P2-06): NGOÀI TCB — chỉ tìm phản ví dụ, không đổi phán quyết gritc; chạy trên thông dịch tham chiếu (không cần LLVM).
fn cmd_test_auto(a: &Args) -> i32 {
    use crate::autotest::{self, Outcome};
    const CAP: usize = 24;
    let dir = match cwd() {
        Ok(d) => d,
        Err(c) => return c,
    };
    let p = match load_locked(&dir, a.locked) {
        Ok(p) => p,
        Err(c) => return c,
    };
    let root_files: Vec<(String, String)> = p
        .pkgs
        .iter()
        .filter(|k| k.is_root)
        .flat_map(|k| k.files.iter())
        .filter(|(n, _)| n != "main.gt")
        .cloned()
        .collect();
    let base = p.sources(true);
    if base.iter().any(|(name, _)| name == "auto_probe.gt") {
        return fail_with(E_PROJECT, "auto_probe.gt trùng tên với module thử tự động");
    }
    let opts = Options {
        checks: DEFAULT_CHECKS,
        deny_yellow: false,
        fault: None,
        edition: p.root().edition,
        ranking: false,
    };
    let mut ts = autotest::targets(&root_files, p.root().edition);
    // Gói phải xanh trước khi thử, kể cả main.gt (bị loại khỏi chương trình thử): lỗi sẵn có không được lẫn với kết quả thử.
    if let Err(c) = gate(&p.sources(false), a.deny_yellow, p.root().edition) {
        return c;
    }
    let total = ts.len();
    if let Some(filter) = a.pos.first() {
        ts.retain(|(t, _, _)| t.name.contains(filter));
        if ts.is_empty() {
            return usage_err(&format!("không khớp hàm nào, {total} bỏ qua"));
        }
    }
    if ts.is_empty() {
        println!("0 hàm công khai để sinh test (cần `◈ ƒ` trong src/ ngoài main.gt)");
        return 0;
    }
    let (mut ok, mut failed, mut skipped) = (0, 0, total - ts.len());
    for (t, skip, prims) in &ts {
        let label = format!("auto {}::{}", t.module, t.name);
        let outcome = match skip {
            Some(why) => Outcome::Skipped(why.clone()),
            None => autotest::run_target(&base, t, prims, CAP, &opts),
        };
        let (tally, lines) = auto_report(&label, outcome);
        for line in lines {
            println!("{line}");
        }
        match tally {
            Tally::Ok => ok += 1,
            Tally::Failed => failed += 1,
            Tally::Skipped => skipped += 1,
        }
    }
    println!("kết quả: {ok} qua, {failed} có phản ví dụ, {skipped} bỏ qua");
    i32::from(failed > 0)
}

#[cfg(not(feature = "llvm"))]
fn cmd_test(_a: &Args) -> i32 {
    fail("bản rig này dựng không có backend llvm (--no-default-features)")
}

fn cmd_lock() -> i32 {
    let dir = match cwd() {
        Ok(d) => d,
        Err(c) => return c,
    };
    let p = match project::load(&dir) {
        Ok(p) => p,
        Err(e) => return fail_with(E_PROJECT, &e),
    };
    match write_file(&dir.join("rig.lock"), lock::render(&p).as_bytes()) {
        Ok(()) => {
            eprintln!("rig: đã ghi rig.lock ({} gói)", p.pkgs.len());
            0
        }
        Err(e) => fail(&format!("không ghi được rig.lock: {e}")),
    }
}

/// Thư mục `lib/std` của bản Grit đang chạy: biến `GRIT_STD`, hoặc `lib/std` ở một thư mục tổ tiên của tệp `rig` (bố cục kho: `target/<hồ-sơ>/rig`).
fn find_std() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("GRIT_STD") {
        let p = PathBuf::from(p);
        // gói mới nằm ở thư mục con: đường dẫn tương đối phải tính từ chỗ đang đứng (FB-RIGZ-2)
        let p = std::path::absolute(p).ok()?;
        return p.join("rig.toml").is_file().then_some(p);
    }
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .skip(1)
        .map(|d| d.join("lib").join("std"))
        .find(|c| c.join("rig.toml").is_file())
}

fn manifest_path(path: &str) -> String {
    manifest_path_for(path, cfg!(windows))
}

fn manifest_path_for(path: &str, windows: bool) -> String {
    if windows {
        path.replace('\\', "/")
    } else {
        path.to_owned()
    }
}

fn cmd_new(a: &Args) -> i32 {
    let [name] = a.pos.as_slice() else {
        return usage_err("`rig new` cần đúng một tên gói");
    };
    if !project::valid_name(name)
        || (a.lib
            && (name == "main"
                || gt_resolve::module_file_name_for(&format!("{name}.gt")) != format!("{name}.gt")))
    {
        return fail_with(
            E_PROJECT,
            &format!("tên gói `{name}` không hợp lệ (chữ thường/số/`_`, bắt đầu bằng chữ cái)"),
        );
    }
    let parent = match cwd() {
        Ok(d) => d,
        Err(c) => return c,
    };
    let dir = parent.join(name);
    if dir.exists() {
        return fail(&format!("{} đã tồn tại", dir.display()));
    }
    // D7 cấm cả tên module trùng tham số của std (ví dụ x). Mẫu thư viện
    // độc lập, tên tham số bắt đầu bằng _ nên không thể trùng tên gói.
    let std_dir = if a.no_std || a.lib { None } else { find_std() };
    let std_dep = match &std_dir {
        Some(p) => match p
            .to_str()
            .ok_or_else(|| format!("đường dẫn std không phải UTF-8: {p:?}"))
            .and_then(|path| crate::toml::quote(&manifest_path(path)))
        {
            Ok(value) => format!("std = {{ path = {value} }}\n"),
            Err(e) => return fail_with(E_PROJECT, &e),
        },
        None => String::new(),
    };
    if std_dir.is_none() && !a.no_std && !a.lib {
        eprintln!(
            "rig: không tìm thấy lib/std (đặt GRIT_STD hoặc chạy `rig add <đường-dẫn lib/std>`); gói mới không có `std`"
        );
    }
    if let Err(e) = std::fs::create_dir(&dir) {
        return fail(&format!("không tạo được gói: {e}"));
    }
    let cleanup = |code, msg: &str| {
        // valid_name giới hạn tên ở một thành phần. create_dir tạo nguyên tử,
        // thất bại nếu đã tồn tại nên chỉ dọn thư mục vừa tạo.
        if let Err(e) = std::fs::remove_dir_all(&dir) {
            eprintln!("rig: không xoá được {}: {e}", dir.display());
        }
        fail_with(code, msg)
    };
    let mk = || -> std::io::Result<()> {
        std::fs::create_dir(dir.join("src"))?;
        write_file(
            &dir.join("rig.toml"),
            format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n\n[dependencies]\n{std_dep}"
            )
            .as_bytes(),
        )?;
        if a.lib {
            std::fs::create_dir(dir.join("tests"))?;
            write_file(&dir.join(format!("src/{name}.gt")), "// Trả lại giá trị đầu vào.\n◈ ƒ identity(_value: u32) → u32 ! ∅\n  ⊲ result == _value\n{ _value }\n".as_bytes())?;
            write_file(
                &dir.join(format!("tests/{name}.gt")),
                format!("ƒ main() ! ∅ {{\n  {name}::identity(42u32);\n}}\n").as_bytes(),
            )?;
        } else {
            std::fs::write(
                dir.join("src").join("main.gt"),
                format!("// {name}: gói Grit mới (rig new)\nƒ main() → i32 ! ∅ {{ 0 }}\n"),
            )?;
        }
        std::fs::write(dir.join(".gitignore"), "target/\n")?;
        Ok(())
    };
    if let Err(e) = mk() {
        return cleanup(E_IO, &format!("không tạo được gói: {e}"));
    }
    let p = match project::load(&dir) {
        Ok(p) => p,
        Err(e) => return cleanup(E_PROJECT, &e),
    };
    if let Err(e) = write_file(&dir.join("rig.lock"), lock::render(&p).as_bytes()) {
        return cleanup(E_IO, &format!("không ghi được rig.lock: {e}"));
    }
    eprintln!("rig: đã tạo gói `{name}` tại {}", dir.display());
    0
}

fn write_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // Theo cả liên kết tương đối tới rig.lock chưa tồn tại.
    let mut dest = path.to_owned();
    for _ in 0..40 {
        match std::fs::symlink_metadata(&dest) {
            Ok(m) if m.is_symlink() => {
                let next = std::fs::read_link(&dest)?;
                dest = dest.with_file_name(next);
            }
            Ok(_) => return gt_driver::runner::replace_file(&dest, bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return gt_driver::runner::replace_file(&dest, bytes);
            }
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("quá nhiều liên kết tượng trưng"))
}

fn restore(
    path: &Path,
    original: Option<&[u8]>,
    write: &mut impl FnMut(&Path, &[u8]) -> std::io::Result<()>,
) -> String {
    let result = match original {
        Some(bytes) => write(path, bytes),
        None => match std::fs::remove_file(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            result => result,
        },
    };
    match result {
        Ok(()) => format!("đã hoàn nguyên {}", path.display()),
        Err(e) => format!("hoàn nguyên thất bại {}: {e}", path.display()),
    }
}

fn write_manifest_or_restore(
    path: &Path,
    edited: &str,
    original: &[u8],
    write: &mut impl FnMut(&Path, &[u8]) -> std::io::Result<()>,
) -> Result<(), String> {
    write(path, edited.as_bytes()).map_err(|e| {
        format!(
            "không ghi được rig.toml: {e} ({})",
            restore(path, Some(original), write)
        )
    })
}

fn write_dep_lock(
    path: &Path,
    contents: String,
    write: &mut impl FnMut(&Path, &[u8]) -> std::io::Result<()>,
) -> Result<(), String> {
    let old = match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_file() || (m.is_symlink() && path.is_file()) => {
            Some(std::fs::read(path).map_err(|e| format!("không đọc được rig.lock: {e}"))?)
        }
        Ok(_) => return Err(format!("{} không phải tệp thường", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("không kiểm tra được rig.lock: {e}")),
    };
    write(path, contents.as_bytes()).map_err(|e| {
        format!(
            "không ghi được rig.lock: {e} ({})",
            restore(path, old.as_deref(), write)
        )
    })
}

fn cmd_add(a: &Args) -> i32 {
    let [path] = a.pos.as_slice() else {
        return usage_err("`rig add` cần đúng một đường dẫn");
    };
    let dir = match cwd() {
        Ok(d) => d,
        Err(c) => return c,
    };
    let dep_name = match project::parse_manifest(&dir.join(path)) {
        Ok(m) => m.name,
        Err(e) => return fail_with(E_PROJECT, &e),
    };
    let manifest = dir.join("rig.toml");
    let original = match std::fs::read(&manifest) {
        Ok(t) => t,
        Err(e) => return fail(&format!("không đọc được rig.toml: {e}")),
    };
    let deps = match project::parse_manifest(&dir) {
        Ok(m) => m.deps,
        Err(e) => return fail_with(E_PROJECT, &e),
    };
    if deps.iter().any(|(n, _)| *n == dep_name) {
        return fail_with(E_PROJECT, &format!("đã có phụ thuộc `{dep_name}`"));
    }
    let normalized = manifest_path(path);
    let entry = match crate::toml::quote(&normalized) {
        Ok(value) => format!("{dep_name} = {{ path = {value} }}"),
        Err(e) => return fail_with(E_PROJECT, &e),
    };
    let text = match std::str::from_utf8(&original) {
        Ok(t) => t,
        Err(e) => return fail(&format!("không đọc được rig.toml: {e}")),
    };
    let newline = if text.contains("\r\n")
        && text
            .split_inclusive('\n')
            .all(|l| !l.ends_with('\n') || l.ends_with("\r\n"))
    {
        "\r\n"
    } else {
        "\n"
    };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    match lines
        .iter()
        .position(|l| crate::toml::section_header(l) == Some("dependencies"))
    {
        Some(i) => {
            // chèn sau dòng khoá cuối của mục (trước mục kế hoặc cuối tệp)
            let mut at = i + 1;
            while at < lines.len() && crate::toml::section_header(&lines[at]).is_none() {
                at += 1;
            }
            // Giữ chú thích ngay trước tiêu đề kế tiếp cùng với mục đó.
            let has_next = at < lines.len();
            while at > i + 1
                && (lines[at - 1].trim().is_empty()
                    || (has_next && lines[at - 1].trim_start().starts_with('#')))
            {
                at -= 1;
            }
            lines.insert(at, entry);
        }
        None => {
            lines.push(String::new());
            lines.push("[dependencies]".to_string());
            lines.push(entry);
        }
    }
    let edited = format!("{}{newline}", lines.join(newline));
    update_dep(&dir, &original, &edited, &dep_name, Some(&normalized))
}

fn update_dep(
    dir: &Path,
    original: &[u8],
    edited: &str,
    dep_name: &str,
    expected: Option<&str>,
) -> i32 {
    let manifest = dir.join("rig.toml");
    if let Err(e) = write_manifest_or_restore(&manifest, edited, original, &mut write_file) {
        return fail(&e);
    }
    let loaded = project::load(dir).and_then(|p| {
        let actual = p
            .root()
            .deps
            .iter()
            .find(|(n, _)| n == dep_name)
            .map(|(_, v)| v.as_str());
        if actual != expected {
            return Err(format!("phụ thuộc `{dep_name}` không khớp sau khi đọc lại"));
        }
        Ok(p)
    });
    let (code, reason) = match loaded {
        Ok(p) => match write_dep_lock(&dir.join("rig.lock"), lock::render(&p), &mut write_file) {
            Ok(()) => {
                match expected {
                    Some(path) => {
                        eprintln!("rig: đã thêm phụ thuộc `{dep_name}` ({path}) và khoá lại")
                    }
                    None => eprintln!("rig: đã bỏ phụ thuộc `{dep_name}` và khoá lại"),
                }
                return 0;
            }
            Err(e) => (E_IO, e),
        },
        Err(e) => (E_PROJECT, e),
    };
    let rollback = restore(&manifest, Some(original), &mut write_file);
    fail_with(
        code,
        &format!("không cập nhật được `{dep_name}`: {reason} ({rollback})"),
    )
}

fn cmd_remove(a: &Args) -> i32 {
    let [name] = a.pos.as_slice() else {
        return usage_err("rig remove cần đúng một tên phụ thuộc");
    };
    let dir = match cwd() {
        Ok(d) => d,
        Err(c) => return c,
    };
    let original = match std::fs::read_to_string(dir.join("rig.toml")) {
        Ok(s) => s,
        Err(e) => return fail(&format!("không đọc được rig.toml: {e}")),
    };
    if let Err(e) = project::parse_manifest(&dir) {
        return fail_with(E_PROJECT, &e);
    }
    let doc = match crate::toml::parse(&original) {
        Ok(d) => d,
        Err(e) => return fail_with(E_PROJECT, &e),
    };
    let deps = doc.get("dependencies");
    let Some((_, line)) = deps.and_then(|ds| ds.get(name)) else {
        let names = deps
            .into_iter()
            .flat_map(|ds| ds.keys().map(String::as_str))
            .collect::<Vec<_>>()
            .join(", ");
        return fail_with(
            E_PROJECT,
            &format!("không có phụ thuộc `{name}`, hiện có: [{names}]"),
        );
    };
    let mut edited = String::new();
    for (i, raw) in original.split_inclusive('\n').enumerate() {
        if i + 1 == *line {
            // Giữ cả chú thích cuối dòng, kể cả khi đường dẫn chứa '#'.
            let comment = &raw[crate::toml::strip_comment(raw).len()..];
            edited.push_str(comment);
        } else {
            edited.push_str(raw);
        }
    }
    update_dep(&dir, original.as_bytes(), &edited, name, None)
}

fn cmd_inspect(a: &Args) -> i32 {
    let project = match project::load(Path::new(".")) {
        Ok(p) => p,
        Err(e) => return fail_with(E_PROJECT, &e),
    };
    if a.cmd == "tree" {
        let by_name: std::collections::BTreeMap<_, _> =
            project.pkgs.iter().map(|p| (&p.name, p)).collect();
        let mut seen = std::collections::BTreeSet::new();
        let mut stack = vec![(project.root(), 0)];
        while let Some((pkg, depth)) = stack.pop() {
            let first = seen.insert(&pkg.name);
            println!(
                "{}{}{}",
                "  ".repeat(depth),
                pkg.name,
                if first { "" } else { " (*)" }
            );
            if first {
                for (dep, _) in pkg.deps.iter().rev() {
                    stack.push((by_name[dep], depth + 1));
                }
            }
        }
        return 0;
    }
    let name = a.pos.first().unwrap_or(&project.root().name);
    let Some(pkg) = project.pkgs.iter().find(|p| &p.name == name) else {
        return fail_with(E_PROJECT, &format!("không có gói `{name}` trong đồ thị"));
    };
    match crate::doc::render(pkg) {
        Ok(text) => {
            print!("{text}");
            0
        }
        Err(e) => fail_with(E_PROJECT, &e),
    }
}

fn cmd_fmt(a: &Args) -> i32 {
    let dir = match cwd() {
        Ok(d) => d,
        Err(c) => return c,
    };
    let edition = match project::load(&dir) {
        Ok(p) => p.root().edition,
        Err(e) => return fail_with(E_PROJECT, &e),
    };
    let mut code = 0;
    for sub in ["src", "tests"] {
        let rd = match std::fs::read_dir(dir.join(sub)) {
            Ok(rd) => rd,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return fail(&format!("không đọc được thư mục {sub}/: {e}")),
        };
        let mut files: Vec<PathBuf> = Vec::new();
        for e in rd {
            // mục đọc lỗi không được âm thầm bị bỏ khỏi việc định dạng/kiểm (FAIL_OPEN_AUDIT R3)
            let p = match e {
                Ok(e) => e.path(),
                Err(err) => return fail(&format!("lỗi đọc mục trong {sub}/: {err}")),
            };
            if let Err(e) = reject_nested_sources(&p, sub, 0) {
                return fail_with(E_PROJECT, &e);
            }
            if p.file_name()
                .is_some_and(|x| x.to_string_lossy().ends_with(".gt"))
            {
                files.push(p);
            }
        }
        files.sort();
        for f in files {
            let name = f
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let text = match std::fs::read_to_string(&f) {
                Ok(t) => gt_span::normalize_newlines(t),
                Err(e) => return fail(&format!("không đọc được {}: {e}", f.display())),
            };
            match gt_fmt::format_with_edition(&name, &text, edition) {
                Ok(out) if out == text => {}
                Ok(out) => {
                    if a.check {
                        eprintln!("rig fmt: {sub}/{name} chưa đúng định dạng chuẩn");
                        code = code.max(1);
                    } else {
                        if let Err(e) = write_file(&f, out.as_bytes()) {
                            return fail(&format!("không ghi được {}: {e}", f.display()));
                        }
                        eprintln!(
                            "rig fmt: đã định dạng {sub}/{name} (chạy `rig lock` nếu là gói đã khoá)"
                        );
                    }
                }
                Err(e) => {
                    // từ chối định dạng: tuyệt đối KHÔNG sửa tệp
                    for d in &e.report.diagnostics {
                        eprintln!("rig fmt: {sub}/{name}: {}: {}", d.code.as_str(), d.message);
                    }
                    code = e.report.exit_code(false).max(code);
                }
            }
        }
    }
    code
}

fn cmd_clean() -> i32 {
    let dir = match cwd() {
        Ok(d) => d,
        Err(c) => return c,
    };
    if !dir.join("rig.toml").is_file() {
        return fail_with(
            E_PROJECT,
            "không có rig.toml ở thư mục hiện tại (không xoá gì)",
        );
    }
    let t = dir.join("target");
    match std::fs::remove_dir_all(&t) {
        Ok(()) => eprintln!("rig: đã xoá target/"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => {
            return fail(&format!("không xoá được target/: {e}"));
        }
    }
    0
}

#[must_use]
pub fn main(args: Vec<String>) -> i32 {
    if gt_driver::cli::asks_for_help(&args) {
        print!("{USAGE}");
        return 0;
    }
    let a = match parse(&args) {
        Ok(a) => a,
        Err(e) => return usage_err(&e),
    };
    if matches!(
        a.cmd.as_str(),
        "check" | "build" | "run" | "test" | "add" | "remove" | "tree" | "doc" | "lock"
    ) && let Some(e) = std::env::current_dir()
        .ok()
        .and_then(|d| missing_manifest(&d))
    {
        return fail_with(E_PROJECT, &e);
    }
    match a.cmd.as_str() {
        "new" => cmd_new(&a),
        "check" => cmd_check(&a),
        "build" => cmd_build(&a),
        "run" => cmd_run(&a),
        "test" if a.auto => cmd_test_auto(&a),
        "test" => cmd_test(&a),
        "add" => cmd_add(&a),
        "remove" => cmd_remove(&a),
        "tree" | "doc" => cmd_inspect(&a),
        "lock" => cmd_lock(),
        "fmt" => cmd_fmt(&a),
        "clean" => cmd_clean(),
        other => usage_err(&format!("lệnh lạ `{other}`")),
    }
}

/// Chạy ngoài thư mục gói (thường là trong `src/`): chỉ ra gói ở đâu. `None` nếu có `rig.toml` ngay đây.
fn missing_manifest(dir: &Path) -> Option<String> {
    if dir.join("rig.toml").exists() {
        return None;
    }
    let above = dir
        .ancestors()
        .skip(1)
        .find(|d| d.join("rig.toml").is_file());
    Some(match above {
        Some(root) => format!(
            "thư mục này không có rig.toml; gói nằm ở {}: chạy lệnh từ đó",
            root.display()
        ),
        None => "thư mục này và các thư mục cha không có rig.toml; tạo gói bằng `rig new <tên>` rồi `cd` vào".to_string(),
    })
}

#[cfg(test)]
mod add_tests {
    use super::*;

    fn partial_write(name: &str, existing: bool) {
        let dir = std::env::temp_dir().join(format!("rig-partial-{}-{name}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join(name);
        let original = b"old\r\n";
        if existing {
            std::fs::write(&path, original).unwrap();
        }
        let mut calls = 0;
        let mut write = |target: &Path, bytes: &[u8]| {
            calls += 1;
            if calls == 1 {
                std::fs::write(target, &bytes[..2]).unwrap();
                return Err(std::io::Error::other("partial write"));
            }
            std::fs::write(target, bytes)
        };
        let msg = if name == "rig.toml" {
            write_manifest_or_restore(&path, "edited", original, &mut write)
        } else {
            write_dep_lock(&path, "edited".into(), &mut write)
        }
        .unwrap_err();
        assert!(
            msg.contains("partial write") && msg.contains("đã hoàn nguyên"),
            "{msg}"
        );
        if existing {
            assert!(path.try_exists().unwrap(), "{name} bị xoá");
            assert_eq!(std::fs::read(&path).unwrap(), original);
            assert_eq!(calls, 2);
            std::fs::remove_file(path).unwrap();
        } else {
            assert!(!path.try_exists().unwrap());
            assert_eq!(calls, 1);
        }
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn manifest_partial_write() {
        partial_write("rig.toml", true);
    }

    #[test]
    fn lock_partial_write() {
        partial_write("rig.lock", true);
        partial_write("rig.lock", false);
    }

    #[test]
    fn manifest_write_error() {
        let path = std::env::temp_dir();
        let msg = write_manifest_or_restore(&path, "edited", b"old", &mut write_file).unwrap_err();
        assert!(
            msg.contains("không ghi được rig.toml") && msg.contains("hoàn nguyên thất bại"),
            "{msg}"
        );
    }

    #[test]
    fn path_separators() {
        assert_eq!(manifest_path_for(r"a\b", true), "a/b");
        assert_eq!(manifest_path_for(r"a\b", false), r"a\b");
    }

    #[test]
    fn restore_file() {
        let dir = std::env::temp_dir().join(format!("rig-restore-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("rig.lock");
        std::fs::write(&path, "truncated").unwrap();
        let original = b"\xff\r\n";
        let ok = format!("đã hoàn nguyên {}", path.display());
        assert_eq!(restore(&path, Some(original), &mut write_file), ok);
        assert_eq!(std::fs::read(&path).unwrap(), original);
        for _ in 0..2 {
            assert_eq!(restore(&path, None, &mut write_file), ok);
            assert!(!path.try_exists().unwrap());
        }
        assert!(restore(&dir, None, &mut write_file).starts_with("hoàn nguyên thất bại"));
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn lock_write_error() {
        let path = std::env::temp_dir()
            .join(format!("rig-missing-{}", std::process::id()))
            .join("rig.lock");
        assert!(!path.parent().unwrap().try_exists().unwrap());
        let msg = write_dep_lock(&path, "lock".into(), &mut write_file).unwrap_err();
        assert!(
            msg.starts_with("không ghi được rig.lock")
                && msg.contains(&format!("đã hoàn nguyên {}", path.display())),
            "{msg}"
        );
    }
}

#[cfg(test)]
mod auto_tests {
    use super::{Tally, auto_report};
    use crate::autotest::Outcome;

    #[test]
    fn classifies_completed_and_unfinished_runs() {
        let report = |ran, slow| {
            auto_report(
                "f",
                Outcome::Ok {
                    ran,
                    slow,
                    dropped: 1,
                    ambiguous: 1,
                },
            )
        };
        assert_eq!(report(0,2),(Tally::Skipped, vec!["f ... CHƯA KẾT LUẬN (0 lần chạy xong; 2 hết nhiên liệu, 1 ngoài miền ⊳, 1 mơ hồ: không có bằng chứng)".into()]));
        let (tally, lines) = report(0, 0);
        assert_eq!(tally, Tally::Skipped);
        assert!(lines[0].starts_with("f ... BỎ QUA"));
        let (tally, lines) = report(2, 1);
        assert_eq!(tally, Tally::Ok);
        assert!(lines[0].starts_with("f ... ok (chạy 2, bỏ 1 vì ⊳ sai, 1 chậm"));
    }

    #[test]
    fn reports_early_stop_only_when_aborted() {
        let report = |aborted| {
            auto_report(
                "f",
                Outcome::Failed {
                    ran: 1,
                    found: vec!["f(0) → abort overflow".into()],
                    aborted,
                },
            )
        };
        let mut lines = vec![
            "f ... FAILED (1 phản ví dụ trong 1 lần chạy)".to_string(),
            "    f(0) → abort overflow".to_string(),
        ];
        assert_eq!(report(None), (Tally::Failed, lines.clone()));
        lines.push("    (dừng sớm, không thử tiếp được: lỗi thử)".into());
        assert_eq!(report(Some("lỗi thử".into())), (Tally::Failed, lines));
    }
}
