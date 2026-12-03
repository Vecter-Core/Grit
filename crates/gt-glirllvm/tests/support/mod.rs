//! Dùng chung cho test của gt-glirllvm: dựng exe theo HAI đường (MIR→LLVM của gt-codegen-llvm, và MIR→GLIR→LLVM) từ CÙNG sản phẩm qua cổng,
//! chạy, và đo trùng IR sau chuẩn hoá. Chỉ có trong test (ADR-P2-02: đường thứ hai không có trong gritc).
#![allow(dead_code)]
pub mod irnorm;
use gt_driver::native::{link_object, run_exe_timeout};
use gt_driver::pipeline::{attestation, mir_dump};
use gt_driver::runner::RunReport;
use gt_driver::{Artifacts, CheckResult, RunEnd};
use gt_llvm::inkwell::context::Context;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

/// MIR mà codegen LLVM nhận (`art.obl.bodies`, FB-P2-03) — cũng là đầu vào của MIR→GLIR.
pub fn glir_input_mir(art: &Artifacts) -> gt_mir::MirOutput {
    gt_mir::MirOutput {
        report: art.mir.report.clone(),
        bodies: art.obl.bodies.clone(),
        keys: art.mir.keys.clone(),
    }
}

/// Kết quả dựng một chương trình qua cả hai đường.
pub struct Both {
    pub glir: gt_glir::Module,
    pub main: String,
    /// IR chữ của codegen trực tiếp (trước tối ưu, dev)
    pub direct_ir: String,
    /// IR chữ của đường GLIR→LLVM
    pub glir_ir: String,
    /// vi phạm Guard (gt_guard::check_module) + chốt (d)-tương đương trên module GLIR→LLVM
    pub guard: Vec<String>,
    /// symbol của từng hàm GLIR
    pub syms: BTreeMap<String, String>,
}

/// tiền tố của lý do `Built::Skip` khi `main` không hạ được sang GLIR (theo sau là nguyên nhân gốc)
pub const MAIN_UNLOWERED: &str = "main chưa hạ được sang GLIR: ";

pub enum Built {
    Ok(Both),
    /// không so được (lý do): main không hạ được sang GLIR, kiểu kết quả không báo được, codegen trực tiếp chưa hỗ trợ…
    Skip(String),
    /// lỗi THẬT của đường GLIR→LLVM (bộ hạ từ chối GLIR đã qua verifier, LLVM verifier từ chối…)
    Bad(String),
}

/// Hạ `art` theo hai đường và liên kết hai exe `dir/<stem>.{d,g}.exe`.
pub fn build_both(res: &CheckResult, art: &Artifacts, dir: &Path, stem: &str) -> Built {
    let Ok(main_body) = gt_driver::runner::find_main(&art.obl.bodies) else {
        return Built::Skip("không có main".into());
    };
    let report = match main_body.return_ty() {
        gt_types::Ty::Int(it) if it.bits() <= 64 => Some(it.signed()),
        gt_types::Ty::Bool => Some(false),
        t if t.is_unit() => None,
        _ => return Built::Skip("kiểu kết quả main không báo được".into()),
    };
    let mir = glir_input_mir(art);
    let lo = gt_glirgen::lower_module(&art.types, &mir);
    let Some(main) = lo
        .funcs
        .iter()
        .find(|(_, i)| i.node == main_body.node && i.args.is_empty())
        .map(|(n, _)| n.clone())
    else {
        // nguyên nhân GỐC (gt-glirgen `root_cause`): cho bảng "không hạ được theo lớp" của `corpus_exe` ((i′) vế 4)
        let why = lo
            .bad
            .iter()
            .find(|(_, i, _)| i.node == main_body.node && i.args.is_empty())
            .and_then(|(_, i, _)| lo.root_cause.get(i))
            .map_or("không rõ", String::as_str);
        return Built::Skip(format!("{MAIN_UNLOWERED}{why}"));
    };
    let att = attestation(res, &mir_dump(art));
    let allowed = gt_codegen_llvm::expected_instances(&art.types, &art.obl.bodies);
    let input = gt_guard::GuardInput {
        attestation: &att,
        instances: &allowed,
    };
    // đường 1: codegen hiện có (như native::build_exe_profile hồ sơ dev, Guard-pre đầy đủ)
    let direct = gt_codegen_llvm::compile(
        &art.types,
        &art.obl.bodies,
        &art.mir.keys,
        &gt_codegen_llvm::Options {
            report_result: true,
            attestation: att.clone(),
            inject: None,
            opt: gt_codegen_llvm::Opt::Dev,
        },
        &|m| gt_guard::check_module(m, &input),
        &|_| Vec::new(),
    );
    let direct = match direct {
        Ok(c) => c,
        Err(e) => return Built::Skip(format!("codegen trực tiếp: {e}")),
    };
    // đường 2: GLIR → LLVM, cùng Guard + chốt (d)-tương đương
    let mut names: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut syms: BTreeMap<String, String> = BTreeMap::new();
    for (g, i) in &lo.funcs {
        let Some(b) = art.obl.bodies.iter().find(|b| b.node == i.node) else {
            return Built::Bad(format!("không có thân cho `{g}`"));
        };
        let (s, r) = gt_types::instance_name(&b.key, &i.args, &art.types.resolve.defs);
        syms.insert(g.clone(), s.clone());
        names.insert(g.clone(), (s, r));
    }
    let tm = match gt_glirllvm::target_machine() {
        Ok(t) => t,
        Err(e) => return Built::Bad(e),
    };
    let ctx = Context::create();
    let opts = gt_glirllvm::Opts {
        entry: Some(gt_glirllvm::Entry {
            main: main.clone(),
            report,
            dev_checks: true,
        }),
        guard: Some(gt_glirllvm::GuardMeta {
            attestation: att.clone(),
            names,
        }),
    };
    let m = match gt_glirllvm::lower(&ctx, &tm, &lo.module, &opts) {
        Ok(m) => m,
        Err(e) => return Built::Bad(format!("GLIR→LLVM: {e}")),
    };
    let mut guard = gt_guard::check_module(&m, &input);
    guard.extend(gt_glirllvm::check_abort_cover(
        &lo.module,
        &m,
        &|g| syms.get(g).cloned().unwrap_or_else(|| format!("?{g}")),
        opts.entry.is_some(),
    ));
    let obj = match gt_glirllvm::emit_object(&tm, &m) {
        Ok(o) => o,
        Err(e) => return Built::Bad(e),
    };
    if let Err(e) = link_object(&direct.object, &dir.join(format!("{stem}.d.exe"))) {
        return Built::Bad(format!("liên kết exe trực tiếp: {e}"));
    }
    if let Err(e) = link_object(&obj, &dir.join(format!("{stem}.g.exe"))) {
        return Built::Bad(format!("liên kết exe GLIR: {e}"));
    }
    Built::Ok(Both {
        glir: lo.module.clone(),
        main,
        direct_ir: direct.ir,
        glir_ir: m.print_to_string().to_string(),
        guard,
        syms,
    })
}

pub fn run(dir: &Path, stem: &str, which: &str) -> RunReport {
    let p = dir.join(format!("{stem}.{which}.exe"));
    let r = run_exe_timeout(&p, Some(Duration::from_secs(20)));
    let _ = std::fs::remove_file(&p);
    r
}

/// Hai lần chạy cho cùng kết quả (kết thúc + giá trị báo)?
pub fn same(a: &RunReport, b: &RunReport) -> bool {
    a.end == b.end && a.value == b.value
}

/// Giá trị `main` của thông dịch GLIR ở dạng thập phân của exe (có dấu nếu `signed` và kiểu rộng `width`).
fn glir_value(v: Option<u128>, signed: Option<bool>, width: Option<u32>) -> Option<String> {
    match (v, signed, width) {
        (Some(x), Some(s), Some(w)) => {
            let x = if s && w > 1 && w < 128 && (x >> (w - 1)) & 1 == 1 {
                (x as i128) - (1i128 << w)
            } else {
                x as i128
            };
            Some(x.to_string())
        }
        _ => None,
    }
}

fn glir_main_width(b: &Both) -> Option<u32> {
    b.glir
        .funcs
        .iter()
        .find(|f| f.name == b.main)
        .and_then(|f| f.ret.bits())
}

/// Kết quả thông dịch GLIR của `main` ở dạng của exe (giá trị thập phân theo dấu / loại abort). `None` = hết nhiên liệu (không so).
pub fn glir_interp(b: &Both, signed: Option<bool>) -> Option<RunReport> {
    use gt_glir::interp::Outcome;
    let o = gt_glir::interp::run_module(&b.glir, &b.main, &[], 2_000_000);
    let width = glir_main_width(b);
    Some(match o {
        Outcome::Value(v) => RunReport {
            end: RunEnd::Normal,
            value: glir_value(v, signed, width),
        },
        Outcome::Abort(k) => RunReport {
            end: RunEnd::Aborted(k),
            value: None,
        },
        // ADR-P2-13 D1: `Exit(c)` ⇒ trạng thái `min(c, 255)` phân loại bằng CHÍNH hàm của exe (`exit(70)` ⇒ abort `unknown`, như `gritc run`)
        Outcome::Exit(c) => RunReport {
            end: gt_driver::verdict::run_end_from_exit(Some(c.min(255) as i32), ""),
            value: None,
        },
        Outcome::OutOfFuel => return None,
        other => RunReport {
            end: RunEnd::Internal(format!("thông dịch GLIR: {other:?}")),
            value: None,
        },
    })
}

/// ADR-P2-13 §1.1: QUAN SÁT ĐƯỢC của một lần chạy `main` — trạng thái thoát, byte stdout/stderr, giá trị báo, tệp đã ghi.
/// `status = Err(lý do)` (quá hạn, bị tín hiệu giết, mã âm, thông dịch trả `Ub`/`Unmodeled`/`Bug`…) KHÔNG BAO GIỜ bằng gì cả (fail-closed).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Obs {
    pub status: Result<u8, String>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub value: Option<String>,
    /// tệp đã ghi (đường dẫn trong hộp cát → byte); S4 (W1) chưa ghi tệp ⇒ luôn rỗng, W3 điền
    pub files: BTreeMap<String, Vec<u8>>,
    /// CHỈ phía mô hình (thông dịch): `Some(k)` khi kết quả là abort `k` (trạng thái 70; stderr của mô hình = `S`, chưa gồm dòng `abort: k`).
    /// Phía exe LUÔN `None` (exe mang dòng chẩn đoán trong chính stderr) ⇒ so exe↔exe là so BẰNG ĐÚNG.
    pub abort: Option<String>,
}

impl Obs {
    /// trạng thái 0, mọi trường khác rỗng
    pub fn ok() -> Obs {
        Obs {
            status: Ok(0),
            stdout: Vec::new(),
            stderr: Vec::new(),
            value: None,
            files: BTreeMap::new(),
            abort: None,
        }
    }
}

/// Chạy exe và đo `Obs` THÔ theo byte (KHÔNG `read_to_string` như `run_exe_timeout`: lỗi UTF-8 không được nuốt thành rỗng).
pub fn run_obs(dir: &Path, stem: &str, which: &str) -> Obs {
    let exe = dir.join(format!("{stem}.{which}.exe"));
    let side = |ext: &str| dir.join(format!("{stem}.{which}.{ext}"));
    let (result_file, out_file, err_file) = (side("result"), side("stdout"), side("stderr"));
    let _ = std::fs::remove_file(&result_file);
    let status = (|| -> Result<u8, String> {
        let mut cmd = std::process::Command::new(&exe);
        cmd.env("GRITRT_RESULT_FILE", &result_file)
            .stdout(std::fs::File::create(&out_file).map_err(|e| e.to_string())?)
            .stderr(std::fs::File::create(&err_file).map_err(|e| e.to_string())?);
        let mut child = cmd.spawn().map_err(|e| format!("không chạy được: {e}"))?;
        let start = std::time::Instant::now();
        let st = loop {
            if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
                break st;
            }
            if start.elapsed() > Duration::from_secs(20) {
                let _ = child.kill();
                let _ = child.wait();
                return Err("quá hạn".into());
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        match st.code() {
            Some(c) if (0..=255).contains(&c) => Ok(c as u8),
            Some(c) => Err(format!("mã trạng thái ngoài 0..=255: {c}")),
            None => Err("bị tín hiệu giết".into()),
        }
    })();
    let obs = Obs {
        status,
        stdout: std::fs::read(&out_file).unwrap_or_default(),
        stderr: std::fs::read(&err_file).unwrap_or_default(),
        value: std::fs::read_to_string(&result_file).ok(),
        files: BTreeMap::new(),
        abort: None,
    };
    for f in [&result_file, &out_file, &err_file, &exe] {
        let _ = std::fs::remove_file(f);
    }
    obs
}

/// `Obs` của thông dịch GLIR (ADR-P2-13 §1.1): `Value` ⇒ (0, giá trị), `Abort(k)` ⇒ 70 + `abort = Some(k)`, `Exit(c)` ⇒ `min(c, 255)`,
/// biến thể khác (`Ub`, …) ⇒ `status = Err`. `None` = hết nhiên liệu (không so, nhưng ĐẾM ở nơi gọi). Chưa có I/O ⇒ stdout/stderr rỗng (S4).
pub fn glir_obs(b: &Both, signed: Option<bool>) -> Option<Obs> {
    use gt_glir::interp::Outcome;
    let o = gt_glir::interp::run_module(&b.glir, &b.main, &[], 2_000_000);
    let width = glir_main_width(b);
    let base = Obs::ok();
    Some(match o {
        Outcome::Value(v) => Obs {
            value: glir_value(v, signed, width),
            ..base
        },
        Outcome::Abort(k) => Obs {
            status: Ok(70),
            abort: Some(k),
            ..base
        },
        Outcome::Exit(c) => Obs {
            status: Ok(c.min(255) as u8),
            ..base
        },
        Outcome::OutOfFuel => return None,
        other => Obs {
            status: Err(format!("thông dịch GLIR: {other:?}")),
            ..base
        },
    })
}

/// So hai `Obs`; `a` là THAM CHIẾU (ADR-P2-13 §1.2). `Ok(())` = khớp; `Err` = mô tả chỗ lệch.
/// Trạng thái, giá trị báo, stdout, tệp: BẰNG ĐÚNG. stderr: bằng đúng, TRỪ khi `a.abort = Some(k)` (mô hình báo abort `k`): `b.stderr`
/// phải có dạng `S ++ X ++ "abort: k\n"` với `S = a.stderr`; `X` rỗng trừ khi `k ∈ {io_error, arg_out_of_range}` và KHÔNG chứa `"abort: "`.
/// `status = Err` ở bên nào cũng ⇒ không khớp.
pub fn obs_eq(a: &Obs, b: &Obs) -> Result<(), String> {
    let (sa, sb) = match (&a.status, &b.status) {
        (Ok(x), Ok(y)) => (*x, *y),
        (x, y) => return Err(format!("trạng thái không so được: {x:?} / {y:?}")),
    };
    if sa != sb {
        return Err(format!("trạng thái {sa} ≠ {sb}"));
    }
    if a.value != b.value {
        return Err(format!("giá trị báo {:?} ≠ {:?}", a.value, b.value));
    }
    if a.stdout != b.stdout {
        return Err(format!(
            "stdout {:?} ≠ {:?}",
            String::from_utf8_lossy(&a.stdout),
            String::from_utf8_lossy(&b.stdout)
        ));
    }
    if a.files != b.files {
        return Err(format!("tệp đã ghi {:?} ≠ {:?}", a.files, b.files));
    }
    match &a.abort {
        None => {
            if a.stderr != b.stderr {
                return Err(format!(
                    "stderr {:?} ≠ {:?}",
                    String::from_utf8_lossy(&a.stderr),
                    String::from_utf8_lossy(&b.stderr)
                ));
            }
        }
        Some(k) => {
            if sa != 70 {
                return Err(format!(
                    "mô hình báo abort `{k}` nhưng trạng thái {sa} ≠ 70"
                ));
            }
            let tail = format!("abort: {k}\n");
            let Some(mid) = b
                .stderr
                .strip_prefix(a.stderr.as_slice())
                .and_then(|r| r.strip_suffix(tail.as_bytes()))
            else {
                return Err(format!(
                    "stderr {:?} không có dạng S ++ X ++ {tail:?} với S = {:?}",
                    String::from_utf8_lossy(&b.stderr),
                    String::from_utf8_lossy(&a.stderr)
                ));
            };
            if !mid.is_empty() && !matches!(k.as_str(), "io_error" | "arg_out_of_range") {
                return Err(format!(
                    "dòng chẩn đoán thừa {:?} với abort `{k}` (chỉ io_error/arg_out_of_range được có)",
                    String::from_utf8_lossy(mid)
                ));
            }
            if mid.windows(7).any(|w| w == b"abort: ") {
                return Err(format!(
                    "dòng chẩn đoán chứa `abort: `: {:?}",
                    String::from_utf8_lossy(mid)
                ));
            }
        }
    }
    Ok(())
}

/// Kết quả thông dịch MIR (đường thứ TƯ của ADR-P2-13 §1.3) của `main`, ở dạng `Obs`.
pub enum MirRef {
    Run(Obs),
    /// không so được, kèm lý do (hết nhiên liệu; `Bug` — vd chương trình gọi hàm I/O mà thông dịch MIR không có; giá trị `main` không phải số/bool/`()`)
    Skip(String),
}

/// Chạy `main` bằng thông dịch MIR trên đúng MIR mà codegen nhận (`art.obl.bodies`), đổi sang `Obs`: số nguyên ⇒ thập phân,
/// `bool` ⇒ `1`/`0` (exe báo `i1` mở rộng không dấu), `()` ⇒ không giá trị, `Abort(k)` ⇒ 70 + `abort = Some(k)`, `Exit(c)` ⇒ `min(c, 255)`.
pub fn mir_obs(art: &Artifacts, fuel: u64) -> MirRef {
    use gt_mir::interp::{Interp, Outcome, V};
    let mir = glir_input_mir(art);
    let Ok(main) = gt_driver::runner::find_main(&art.obl.bodies) else {
        return MirRef::Skip("không có main".into());
    };
    let mut it = Interp::new(&mir, fuel).with_types(&art.types);
    let val = |value: Option<String>| MirRef::Run(Obs { value, ..Obs::ok() });
    match it.call_key(&main.key, Vec::new()) {
        Outcome::Value(V::Int(x, _)) => val(Some(x.to_string())),
        Outcome::Value(V::Bool(b)) => val(Some(u8::from(b).to_string())),
        Outcome::Value(V::Unit) => val(None),
        Outcome::Value(_) => MirRef::Skip("giá trị main không phải số/bool/()".into()),
        Outcome::Abort(k) => MirRef::Run(Obs {
            status: Ok(70),
            abort: Some(k),
            ..Obs::ok()
        }),
        Outcome::Exit(c) => MirRef::Run(Obs {
            status: Ok(c.min(255) as u8),
            ..Obs::ok()
        }),
        Outcome::OutOfFuel => MirRef::Skip("hết nhiên liệu".into()),
        Outcome::Bug(m) => MirRef::Skip(format!("Bug: {}", m.chars().take(60).collect::<String>())),
    }
}

/// Thân từng hàm (`define … { … }`) theo symbol, đã CHUẨN HOÁ: tên giá trị/khối đổi thành số thứ tự xuất hiện, bỏ metadata đính kèm (`!…`)
/// và nhóm thuộc tính (`#N`). Hai hàm "trùng IR sau chuẩn hoá" ⇔ chuỗi bằng nhau.
pub fn normalized_functions(ir: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut cur: Option<(String, Vec<String>)> = None;
    for line in ir.lines() {
        if let Some(rest) = line.strip_prefix("define ") {
            let name = rest
                .split('@')
                .nth(1)
                .map(|s| {
                    s.split('(')
                        .next()
                        .unwrap_or("")
                        .trim_matches('"')
                        .to_string()
                })
                .unwrap_or_default();
            cur = Some((name, vec![line.to_string()]));
            continue;
        }
        if let Some((name, mut body)) = cur.take() {
            if line == "}" {
                out.insert(name, normalize(&body));
            } else {
                body.push(line.to_string());
                cur = Some((name, body));
            }
        }
    }
    out
}

/// Chuẩn hoá: (1) đánh số lại tên; (2) bỏ `alloca` CHẾT (không dùng ở đâu: codegen cấp ô cho MỌI local MIR, GLIR chỉ cho local được
/// dùng — không có ngữ nghĩa); (3) đánh số lại lần nữa.
fn normalize(lines: &[String]) -> String {
    let once = rename(lines);
    let toks: Vec<&str> = once
        .split(|c: char| !(c.is_alphanumeric() || c == '%'))
        .filter(|t| t.starts_with('%'))
        .collect();
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for t in &toks {
        *count.entry(t).or_default() += 1;
    }
    let kept: Vec<String> = once
        .lines()
        .filter(|l| match l.split_once(" = alloca ") {
            Some((v, _)) => count.get(v).copied().unwrap_or(0) > 1,
            None => true,
        })
        .map(str::to_string)
        .collect();
    rename(&kept)
}

fn rename(lines: &[String]) -> String {
    let mut map: BTreeMap<String, usize> = BTreeMap::new();
    let id = |s: &str, map: &mut BTreeMap<String, usize>| -> String {
        let n = map.len();
        format!("%v{}", *map.entry(s.to_string()).or_insert(n))
    };
    let mut res = Vec::new();
    for (k, l) in lines.iter().enumerate() {
        let mut l = l.split(", !").next().unwrap_or("").to_string();
        if let Some(p) = l.find(" #") {
            l.truncate(p);
        }
        if k == 0 {
            // dòng `define`: chỉ giữ kiểu (tên hàm/tham số khác nhau giữa hai đường)
            l = l.split('@').next().unwrap_or("").to_string();
        }
        let t = l.trim_start();
        if t.is_empty() || t.starts_with(';') {
            continue;
        }
        // nhãn khối `ten:` (cột 0, sau dòng `define`)
        if k > 0
            && !l.starts_with(' ')
            && let Some((lbl, _)) = l.split_once(':')
        {
            let v = id(lbl.trim_matches('"').trim_start_matches('%'), &mut map);
            res.push(format!("{v}:"));
            continue;
        }
        let mut o = String::new();
        let cs: Vec<char> = l.chars().collect();
        let mut i = 0;
        while i < cs.len() {
            if cs[i] == '%' {
                let mut j = i + 1;
                if j < cs.len() && cs[j] == '"' {
                    j += 1;
                    while j < cs.len() && cs[j] != '"' {
                        j += 1;
                    }
                    j += 1;
                } else {
                    while j < cs.len()
                        && (cs[j].is_alphanumeric() || matches!(cs[j], '_' | '.' | '$' | '-'))
                    {
                        j += 1;
                    }
                }
                let name: String = cs[i + 1..j.min(cs.len())].iter().collect();
                o.push_str(&id(name.trim_matches('"'), &mut map));
                i = j;
            } else {
                o.push(cs[i]);
                i += 1;
            }
        }
        res.push(o.trim().to_string());
    }
    res.join("\n")
}
