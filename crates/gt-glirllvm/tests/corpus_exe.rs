//! ADR-P2-02 điều kiện (i), mức chứng minh đo được (quyết định Opus B 2026-11-30): với MỌI mẫu `tests/pass` mà `main` hạ được sang GLIR,
//! dựng HAI exe từ CÙNG sản phẩm qua cổng — MIR→LLVM (gt-codegen-llvm, hồ sơ dev) và MIR→GLIR→LLVM (gt-glirllvm) — chạy và đòi CÙNG kết thúc
//! (bình thường + giá trị `main` / abort cùng loại); đối chiếu thêm thông dịch GLIR (ba đường). Module GLIR→LLVM phải qua IR Guard đầy đủ
//! (`gt_guard::check_module`) và chốt (d)-tương đương (`check_abort_cover`). Đo (in bằng `--nocapture`): số hàm có IR TRÙNG sau chuẩn hoá
//! bậc 0 (chỉ đổi tên) và bậc 1 (`support/irnorm.rs`: luật giữ ngữ nghĩa, mỗi luật có lập luận + ca âm ở `tests/irnorm.rs`); bậc 1 có NGƯỠNG
//! chỉ-được-tăng. `GT_GLIRLLVM_SHOW=*|<symbol>` in cặp hàm còn khác sau bậc 1.
mod support;
use gt_driver::{Options, check};
use gt_resolve::SourceInput;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use support::{
    Built, MAIN_UNLOWERED, MIR_IO_SKIP, MirRef, Repeat, SPAWN_RUNS, UNMODELED, build_both,
    default_sandbox, glir_obs, irnorm, mir_obs, normalized_functions, obs_eq, run_obs,
    run_obs_repeated, stable_obs,
};

/// ngưỡng IR trùng bậc 1 (số đo 2026-12-02: 18219/18302 hàm; không tính 2 chương trình > 1000 hàm: 185/268; trước đó 18195 và 161)
// S12 (2026-12-04, thêm 10 chương trình spawn so được): 18280/18412; không tính 2 chương trình > 1000 hàm: 246/378 — ngưỡng nâng 18270 / 240
// S15 (2026-12-04, `Option::is_some/unwrap` hạ được; +3 chương trình so được, 2 mẫu `glir_option_*`): 18289/18423; không tính 2 chương trình > 1000 hàm: 255/389 — ngưỡng nâng 18289 / 255
// S16 (2026-12-04, vòng `Repeat` n > 64; +5 mẫu `glir_repeat_*` so được): 18296/18431; không tính 2 chương trình > 1000 hàm: 262/397 — ngưỡng nâng 18296 / 262
// S15/S16 sau đột biến (2026-12-04, +3 mẫu `glir_repeat_64_u8`, `glir_repeat_unit_100`, `glir_option_unwrap_plain_in_secret_module`): 18297/18434; không tính 2 chương trình > 1000 hàm: 263/400 — ngưỡng nâng 18297 / 263
// S17 (2026-12-04, `&str ==` hạ được; +3 chương trình so được: `glir_str_eq`, `glir_str_eq_io` và 1 chương trình cũ rời lớp "khác"; golden: `45_match_exhaustive_forms`, `eq_structural_tuple_option_struct_enum` 1 → 0 instance không hạ được): 18300/18440; không tính 2 chương trình > 1000 hàm: 266/406 — ngưỡng nâng 18300 / 266
// S18 (2026-12-04, kiểu đệ quy qua `Ref` hạ được; +3 chương trình so được, 3 mẫu `glir_recursive_ref_*`): 18311/18451; không tính 2 chương trình > 1000 hàm: 277/417 — ngưỡng nâng 18311 / 277
// S19 (2026-12-04, +2 mẫu khoá độ nhạy `in_sub`: `main` của chúng so được): 18313/18453; không tính 2 chương trình > 1000 hàm: 279/419 — ngưỡng nâng 18313 / 279
// C1 (ADR-P2-13 §14.7, 2026-12-04, +5 mẫu `glir_recursive_ref_{secret,cell,secret_cell,vec_of_refs,slice}` so được): 18329/18471; không tính 2 chương trình > 1000 hàm: 295/437 — ngưỡng nâng 18329 / 295
const T1_MIN: usize = 18329;
const T1_SMALL_MIN: usize = 295;

/// Các LỚP "không hạ được qua GLIR" của (i′) vế 4 (ADR-P2-02, QĐ-5; ROADMAP 0d #8). Mỗi `main` không hạ được rơi vào ĐÚNG MỘT lớp theo nguyên
/// nhân gốc (`Lowered::root_cause`); lý do chưa biết ⇒ lớp "khác" (có ngưỡng riêng — không bao giờ bị bỏ im lặng).
fn unlowered_class(root: &str) -> &'static str {
    if let Some(callee) = root.strip_prefix("Call tới hàm ngoài tập con: ") {
        if callee.ends_with("::spawn") {
            "spawn"
        } else if callee.contains("Cap<Clock>") {
            // ADR-P2-13 D3: nguồn KHÔNG TẤT ĐỊNH (exe đọc đồng hồ thật) ⇒ không mô hình hoá, lớp riêng
            "đồng hồ (không tất định)"
        } else if [
            "Cap<Fs>", "Cap<Env>", "Cap<Out>", "Cap<Net>", "Host::", "File::",
        ]
        .iter()
        .any(|k| callee.contains(k))
        {
            "I/O capability"
        } else if callee.starts_with("$prelude::") {
            "hàm prelude chưa mô hình (khác)"
        } else {
            "hàm người dùng không có chữ ký GLIR"
        }
    } else if root == "Call không trở về" {
        "core::exit"
    } else if root.starts_with("hằng ") {
        "hằng ngoài tập con"
    } else {
        "khác"
    }
}

/// ngưỡng CHỈ-ĐƯỢC-GIẢM cho từng lớp (số đo; lớp mới ⇒ thêm dòng, không nới)
const UNLOWERED_CLASSES: &[(&str, usize)] = &[
    // ADR-P2-13 S12: đo 2026-12-04 trên cây sạch trước sửa 7 (cell_by_value, enum_array, int, struct, static_atomic, static_mutex, E0801) → sau sửa 0
    ("spawn", 0),
    ("I/O capability", 0),
    ("đồng hồ (không tất định)", 2),
    ("core::exit", 0),
    ("hàm người dùng không có chữ ký GLIR", 0),
    // ADR-P2-13 §13.1 S15 (2026-12-04): `Option::is_some/unwrap` hạ trực tiếp; 2 (`run_option_is_some_unwrap`, `run_env_var`) → 0
    ("hàm prelude chưa mô hình (khác)", 0),
    ("hằng ngoài tập con", 5),
    // ADR-P2-13 §13.2 S17 (2026-12-04): `&str ==` hạ được; 1 → 0 (đo: lớp khác 0)
    ("khác", 0),
];
/// số chương trình có `main` mà bộ đo không so được dù không phải lỗi hạ (kiểu kết quả `main`, codegen trực tiếp từ chối) — chỉ được giảm
const HARNESS_SKIP_MAX: usize = 1;
/// số chương trình mà thông dịch MIR (đường thứ tư) KHÔNG so được với exe (7 `■`/hằng ngoài phạm vi thông dịch MIR + 1 `root_net`): đo 2026-12-03 — chỉ được giảm
const MIR_SKIP_MAX: usize = 12;
// 8 → 12 (ADR-P2-13 S12, đo 2026-12-04): 4 chương trình có `■` nay HẠ ĐƯỢC nên mới vào bộ so (`E0501_ok_static_atomic`, `E0501_ok_static_mutex`, 2 mẫu `glir_spawn_*`); thông dịch MIR không có `■` — không phải lỗi mới, chỉ là mẫu số tăng

/// ADR-P2-13 §5 S13: số chương trình `tests/pass` CÓ `spawn` (so được qua GLIR) mà kết quả exe KHÁC giữa `SPAWN_RUNS` lần chạy (lớp "phụ thuộc lịch": ĐẾM, không bao giờ
/// khớp, không vào phép so ba đường) — ngưỡng = số đo, chỉ được giảm
// đo 2026-12-04 (toàn corpus, 486 s): 10 chương trình có spawn, 0 phụ thuộc lịch
const SCHED_DEPENDENT_MAX: usize = 0;
/// số chương trình có `spawn` (exe chạy `SPAWN_RUNS` lần) — chỉ được TĂNG (không để bộ nhận diện `spawn` tắt âm thầm)
const SPAWN_PROGRAMS_MIN: usize = 10;

/// số chương trình CÓ I/O mà thông dịch MIR không so được (QĐ-6: thông dịch MIR không có I/O; ADR-P2-13 §1.3) — ngưỡng = số đo, chỉ được giảm
// 20 → 21 (ADR-P2-13 §13.3 dòng S15, đo 2026-12-04, danh sách tên in bởi `MIR_SKIP`): chương trình MỚI duy nhất là `run_env_var.gt` (`Cap<Env>::var` ⇒ I/O); nó HẠ ĐƯỢC sau S15
// nên vào bộ so, mà thông dịch MIR không có I/O ⇒ vào lớp này. 20 tên còn lại không đổi (42/51/57/58/59/64/67, E0310_ok_out_passed_down, 12 mẫu `glir_io_*`), không nằm trong 3 tệp golden đổi của S15.
// 21 → 22 (ADR-P2-13 §13.3 dòng S17, đo 2026-12-04, danh sách tên in bởi `MIR_SKIP`): chương trình MỚI duy nhất là `glir_str_eq_io.gt` (`Cap<Env>::arg/var` ⇒ I/O; hạ được sau S17 nên vào bộ so,
// mà thông dịch MIR không có I/O). 21 tên còn lại không đổi (42/51/57/58/59/64/67, E0310_ok_out_passed_down, 12 mẫu `glir_io_*`, `run_env_var`). `MIR_SKIP_MAX` (không I/O) giữ 12 (đo 12).
// 22 → 23 (GLIRFN-2, Q93, 2026-12-22): chương trình MỚI duy nhất là `206_fn_value_with_cap_param.gt` (giá trị hàm nhận `Cap<Stdout>`), trước đó nằm ở lớp
// "hàm người dùng không có chữ ký GLIR" (7 → 0). Có tham chiếu exe MIR→LLVM: `indirect_exe.rs` so kết quả, stdout và số lần xoá Secret.
const MIR_IO_SKIP_MAX: usize = 23;

/// chương trình có `main` mà bộ đo bỏ qua vì lý do KHÔNG phải hạ GLIR (không tính tệp không có `main`)
fn harness_skip_of(skipped: &BTreeMap<String, usize>) -> usize {
    skipped
        .iter()
        .filter(|(k, _)| k.as_str() != "không có main")
        .map(|(_, n)| n)
        .sum()
}

/// phân loại thô phần còn khác sau bậc 1 (chỉ để báo cáo)
fn diff_kind(d: &str, g: &str) -> &'static str {
    let aborts = |s: &str, k: &str| s.matches(&format!("@gritrt_abort(i32 {k})")).count();
    if d.contains("@llvm.memcpy") {
        "Vec tăng: memcpy (trực tiếp) ≠ vòng chép (GLIR)"
    } else if d.contains(".with.overflow.i64") && d.contains("mul") {
        "nhân có kiểm 64 bit: intrinsic ≠ nhân 128 bit"
    } else if aborts(d, "3") > aborts(g, "3") || aborts(d, "12") > aborts(g, "12") {
        "chốt chia 0 phòng thủ chỉ có ở codegen"
    } else if d.contains("@gritrt_spawn") || d.contains("define void @gt.tramp.") {
        // ADR-P2-13 §4.3: codegen: hộp `{f, a}` + bước đệm THEO KIỂU A + gọi gián tiếp; GLIR: hộp `{a}` + bước đệm THEO INSTANCE + gọi trực tiếp
        "spawn: hộp {f,a} + gọi gián tiếp (trực tiếp) ≠ hộp {a} + gọi trực tiếp (GLIR)"
    } else if d.lines().filter(|l| l.contains(" = alloca ")).count()
        != g.lines().filter(|l| l.contains(" = alloca ")).count()
    {
        "số ô alloca khác (ô tạm)"
    } else {
        "khác"
    }
}

/// Số đo của một phần corpus; các luồng đo riêng rồi cộng lại.
struct Tally {
    compared: usize,
    aborts: usize,
    interp_eq: usize,
    fns_both: usize,
    fns_equal: usize,
    tier1: Vec<usize>,
    rest_kinds: BTreeMap<&'static str, usize>,
    progs_ir: usize,
    progs_ir_equal: usize,
    small: (usize, usize),
    skipped: BTreeMap<String, usize>,
    /// (i′) vế 4: chương trình có `main` KHÔNG hạ được qua GLIR, theo lớp nguyên nhân gốc (và lý do thô để soi)
    unlowered: BTreeMap<&'static str, usize>,
    unlowered_raw: BTreeMap<String, usize>,
    bad: Vec<String>,
    /// đường thứ TƯ (ADR-P2-13 §1.3): thông dịch MIR; không so được ⇒ ĐẾM theo lý do (không bao giờ coi là khớp)
    mir_eq: usize,
    glir_fuel: BTreeMap<&'static str, usize>,
    mir_skip: BTreeMap<String, usize>,
    unmodeled: BTreeMap<String, usize>,
    /// S13: chương trình có `spawn` (chạy R lần) và lớp "phụ thuộc lịch" (kết quả khác giữa các lần chạy; KHÔNG khớp, KHÔNG so ba đường)
    spawn_programs: usize,
    sched_dependent: BTreeMap<String, String>,
}

impl Tally {
    fn new() -> Tally {
        Tally {
            compared: 0,
            aborts: 0,
            interp_eq: 0,
            fns_both: 0,
            fns_equal: 0,
            tier1: vec![0; irnorm::RULES.len() + 1],
            rest_kinds: BTreeMap::new(),
            progs_ir: 0,
            progs_ir_equal: 0,
            small: (0, 0),
            skipped: BTreeMap::new(),
            unlowered: BTreeMap::new(),
            unlowered_raw: BTreeMap::new(),
            bad: vec![],
            mir_eq: 0,
            glir_fuel: BTreeMap::new(),
            mir_skip: BTreeMap::new(),
            unmodeled: BTreeMap::new(),
            spawn_programs: 0,
            sched_dependent: BTreeMap::new(),
        }
    }

    /// Tách `o` ra từng trường: thêm trường mà quên cộng ⇒ lỗi biên dịch.
    fn add(&mut self, o: Tally) {
        fn sum<K: Ord>(a: &mut BTreeMap<K, usize>, b: BTreeMap<K, usize>) {
            for (k, n) in b {
                *a.entry(k).or_default() += n;
            }
        }
        let Tally {
            compared,
            aborts,
            interp_eq,
            fns_both,
            fns_equal,
            tier1,
            rest_kinds,
            progs_ir,
            progs_ir_equal,
            small,
            skipped,
            unlowered,
            unlowered_raw,
            bad,
            mir_eq,
            glir_fuel,
            mir_skip,
            unmodeled,
            spawn_programs,
            sched_dependent,
        } = o;
        self.compared += compared;
        self.aborts += aborts;
        self.interp_eq += interp_eq;
        self.fns_both += fns_both;
        self.fns_equal += fns_equal;
        for (a, b) in self.tier1.iter_mut().zip(tier1) {
            *a += b;
        }
        sum(&mut self.rest_kinds, rest_kinds);
        self.progs_ir += progs_ir;
        self.progs_ir_equal += progs_ir_equal;
        self.small.0 += small.0;
        self.small.1 += small.1;
        sum(&mut self.skipped, skipped);
        sum(&mut self.unlowered, unlowered);
        sum(&mut self.unlowered_raw, unlowered_raw);
        self.bad.extend(bad);
        self.mir_eq += mir_eq;
        sum(&mut self.glir_fuel, glir_fuel);
        sum(&mut self.mir_skip, mir_skip);
        sum(&mut self.unmodeled, unmodeled);
        self.spawn_programs += spawn_programs;
        self.sched_dependent.extend(sched_dependent);
    }
}

fn compare_program(k: usize, p: &Path, dir: &Path, t: &mut Tally) {
    if std::env::var_os("GT_GLIRLLVM_TRACE").is_some() {
        eprintln!("[{k}] {}", p.display());
    }
    let src = std::fs::read_to_string(p).expect("đọc");
    let Ok(res) = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src,
        }],
        &Options::default(),
    ) else {
        *t.skipped.entry("check lỗi".into()).or_default() += 1;
        return;
    };
    let Some(art) = res.open_gate() else {
        *t.skipped.entry("cổng đóng".into()).or_default() += 1;
        return;
    };
    let stem = format!("c{k}");
    let both = match build_both(&res, art, dir, &stem) {
        Built::Ok(b) => b,
        Built::Skip(why) => {
            if let Some(root) = why.strip_prefix(MAIN_UNLOWERED) {
                *t.unlowered.entry(unlowered_class(root)).or_default() += 1;
                *t.unlowered_raw.entry(root.to_string()).or_default() += 1;
            } else {
                let key: String = why.chars().take(60).collect();
                *t.skipped.entry(key).or_default() += 1;
            }
            return;
        }
        Built::Bad(e) => {
            t.bad.push(format!("{}: {e}", p.display()));
            return;
        }
    };
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
    if !both.guard.is_empty() {
        t.bad.push(format!(
            "{name:?}: Guard/chốt (d) từ chối IR GLIR→LLVM: {:?}",
            both.guard
        ));
    }
    // ADR-P2-13 S3: so `Obs` (trạng thái, byte stdout/stderr, giá trị báo, tệp) — exe trực tiếp là THAM CHIẾU của hai đường còn lại
    // bộ cố định MẶC ĐỊNH (ADR-P2-13 §3.2): cùng hộp cát/đường dẫn cho exe trực tiếp, exe qua GLIR và mô hình thông dịch GLIR
    let sbx = default_sandbox(dir, &stem);
    // ADR-P2-13 §5 S13: chương trình có `spawn` (bước đệm `gt.tramp.k` trong GLIR) chạy luồng HĐH thật ⇒ MỖI exe chạy R = SPAWN_RUNS lần;
    // kết quả khác giữa các lần chạy ⇒ lớp "phụ thuộc lịch" (ĐẾM, ngưỡng chỉ-được-giảm, không bao giờ khớp), lần chạy hỏng ⇒ LỖI,
    // ổn định mà lệch ⇒ LỖI như mọi chương trình khác. Chương trình không có `spawn` chạy MỘT lần như trước.
    let has_spawn = both
        .glir
        .funcs
        .iter()
        .any(|f| gt_glir::is_tramp_name(&f.name));
    let pair = if has_spawn {
        t.spawn_programs += 1;
        let dr = run_obs_repeated(dir, &stem, "d", &sbx, SPAWN_RUNS);
        let gr = run_obs_repeated(dir, &stem, "g", &sbx, SPAWN_RUNS);
        match (stable_obs(&dr), stable_obs(&gr)) {
            (Repeat::Stable(d), Repeat::Stable(g)) => Some((d, g)),
            (Repeat::Failed(e), _) => {
                t.bad
                    .push(format!("{name:?}: exe trực tiếp (R = {SPAWN_RUNS}): {e}"));
                None
            }
            (_, Repeat::Failed(e)) => {
                t.bad
                    .push(format!("{name:?}: exe qua GLIR (R = {SPAWN_RUNS}): {e}"));
                None
            }
            (d, g) => {
                t.sched_dependent.insert(
                    format!("{name:?}"),
                    format!("trực tiếp {d:?}; qua GLIR {g:?}"),
                );
                None
            }
        }
    } else {
        let d = run_obs(dir, &stem, "d", &sbx);
        let g = run_obs(dir, &stem, "g", &sbx);
        Some((d, g))
    };
    if let Some((d, g)) = pair {
        if let Err(e) = obs_eq(&d, &g) {
            t.bad
                .push(format!("{name:?}: trực tiếp {d:?} ≠ qua GLIR {g:?}: {e}"));
            return;
        }
        t.compared += 1;
        if d.status == Ok(70) {
            t.aborts += 1;
        }
        let signed = gt_driver::runner::find_main(&art.obl.bodies)
            .ok()
            .and_then(|b| match b.return_ty() {
                gt_types::Ty::Int(it) => Some(it.signed()),
                gt_types::Ty::Bool => Some(false),
                _ => None,
            });
        match glir_obs(&both, signed, &sbx.fix) {
            // ADR-P2-13 §1.4: `Unmodeled` ĐƯỢC ĐẾM (ngưỡng 0 trên corpus), không bao giờ là khớp
            Some(i) if i.status.as_ref().is_err_and(|e| e.starts_with(UNMODELED)) => {
                *t.unmodeled
                    .entry(format!("{name:?}: {:?}", i.status))
                    .or_default() += 1;
            }
            Some(i) => match obs_eq(&i, &g) {
                Ok(()) => t.interp_eq += 1,
                Err(e) => t.bad.push(format!(
                    "{name:?}: thông dịch GLIR {i:?} ≠ exe qua GLIR {g:?}: {e}"
                )),
            },
            None => *t.glir_fuel.entry("hết nhiên liệu").or_default() += 1,
        }
        match mir_obs(art, 5_000_000) {
            MirRef::Run(m) => match obs_eq(&m, &d) {
                Ok(()) => t.mir_eq += 1,
                Err(e) => t.bad.push(format!(
                    "{name:?}: thông dịch MIR {m:?} ≠ exe trực tiếp {d:?}: {e}"
                )),
            },
            MirRef::Skip(why) => {
                // tên chương trình theo lý do (S15: chứng minh chương trình nào vào lớp "I/O: không có tham chiếu MIR")
                println!("MIR_SKIP {why}: {name:?}");
                *t.mir_skip.entry(why).or_default() += 1
            }
        }
    }
    let a = normalized_functions(&both.direct_ir);
    let b = normalized_functions(&both.glir_ir);
    let (mut here, mut here_eq) = (0usize, 0usize);
    for s in both.syms.values() {
        if let (Some(x), Some(y)) = (a.get(s), b.get(s)) {
            t.fns_both += 1;
            here += 1;
            if x == y {
                t.fns_equal += 1;
            }
            // bậc 1 (support/irnorm.rs): đếm cộng dồn theo từng luật
            let (nx, ny) = (irnorm::normalize_all(x), irnorm::normalize_all(y));
            for (j, (p, q)) in nx.iter().zip(ny.iter()).enumerate() {
                if p == q {
                    t.tier1[j] += 1;
                }
            }
            let last = irnorm::RULES.len();
            if nx[last] == ny[last] {
                here_eq += 1;
            } else {
                *t.rest_kinds
                    .entry(diff_kind(&nx[last], &ny[last]))
                    .or_default() += 1;
                if std::env::var("GT_GLIRLLVM_SHOW").is_ok_and(|v| v == *s || v == "*") {
                    eprintln!(
                        "== trực tiếp {s} ({name:?})\n{}\n== qua GLIR {s}\n{}",
                        nx[last], ny[last]
                    );
                }
            }
        }
    }
    if here > 0 {
        t.progs_ir += 1;
        if here == here_eq {
            t.progs_ir_equal += 1;
        }
        if here <= 1000 {
            t.small.0 += here;
            t.small.1 += here_eq;
        }
    }
}

#[test]
fn corpus_programs_behave_the_same_through_glir_and_directly() {
    // chẩn đoán: GT_GLIRLLVM_DIR=<thư mục mẫu khác> (ngưỡng độ phủ khi đó không áp)
    let root = std::env::var_os("GT_GLIRLLVM_DIR").map_or_else(
        || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/pass"),
        std::path::PathBuf::from,
    );
    let mut files: Vec<_> = std::fs::read_dir(&root)
        .expect("tests/pass")
        .map(|e| e.expect("mục").path())
        .filter(|p| p.extension().is_some_and(|x| x == "gt"))
        // chẩn đoán: GT_GLIRLLVM_ONLY=<chuỗi con của tên tệp> (ngưỡng độ phủ khi đó không áp)
        .filter(|p| match std::env::var("GT_GLIRLLVM_ONLY") {
            Ok(f) => p.to_string_lossy().contains(&f),
            Err(_) => true,
        })
        .collect();
    files.sort();
    let dir = std::env::temp_dir().join(format!("gt-glirllvm-corpus-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("thư mục tạm");
    // mỗi luồng lấy chương trình kế tiếp; một luồng hoảng loạn ⇒ `scope` hoảng loạn ⇒ test đỏ
    let next = AtomicUsize::new(0);
    let total = Mutex::new(Tally::new());
    let jobs = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    std::thread::scope(|s| {
        for _ in 0..jobs {
            s.spawn(|| {
                let mut t = Tally::new();
                while let Some((k, p)) = {
                    let k = next.fetch_add(1, Ordering::Relaxed);
                    files.get(k).map(|p| (k, p))
                } {
                    compare_program(k, p, &dir, &mut t);
                }
                total.lock().expect("một luồng đã hoảng loạn").add(t);
            });
        }
    });
    let Tally {
        compared,
        aborts,
        interp_eq,
        fns_both,
        fns_equal,
        tier1,
        rest_kinds,
        progs_ir,
        progs_ir_equal,
        small,
        skipped,
        unlowered,
        unlowered_raw,
        mut bad,
        mir_eq,
        glir_fuel,
        mir_skip,
        unmodeled,
        spawn_programs,
        sched_dependent,
    } = total.into_inner().expect("một luồng đã hoảng loạn");
    bad.sort();
    let _ = std::fs::remove_dir_all(&dir);
    let unlowered_total: usize = unlowered.values().sum();
    println!(
        "GLIR_KHONG_HA_DUOC mẫu số (chương trình có main): {} = so được {compared} + main không hạ được {unlowered_total} + ngoài khả năng so của bộ đo {}",
        compared + unlowered_total + harness_skip_of(&skipped),
        harness_skip_of(&skipped),
    );
    for c in UNLOWERED_CLASSES {
        println!(
            "  lớp {:<40} {:3} (ngưỡng tối đa {})",
            c.0,
            unlowered.get(c.0).copied().unwrap_or(0),
            c.1
        );
    }
    println!("  lý do gốc thô: {unlowered_raw:?}");
    let harness_skip = harness_skip_of(&skipped);
    println!(
        "GLIR→LLVM corpus: {} tệp; so được {compared} (abort {aborts}); thông dịch GLIR ≡ exe {interp_eq}; bỏ qua {skipped:?}",
        files.len()
    );
    println!("thông dịch GLIR hết nhiên liệu (không so, không phải khớp): {glir_fuel:?}");
    println!(
        "thông dịch MIR (đường thứ tư) ≡ exe trực tiếp: {mir_eq}; không so được {}: {mir_skip:?}",
        mir_skip.values().sum::<usize>()
    );
    println!("thông dịch GLIR `Unmodeled` (không phải khớp; ngưỡng 0): {unmodeled:?}");
    println!(
        "S13 chương trình có `spawn` (mỗi exe chạy R = {SPAWN_RUNS} lần): {spawn_programs}; lớp \"phụ thuộc lịch\" (kết quả khác giữa các lần chạy; không khớp, không so ba đường): {} (ngưỡng tối đa {SCHED_DEPENDENT_MAX}): {sched_dependent:?}",
        sched_dependent.len()
    );
    println!(
        "IR trùng sau chuẩn hoá bậc 0 (đổi tên, bỏ metadata/thuộc tính/alloca chết): {fns_equal}/{fns_both} hàm có ở cả hai đường"
    );
    let steps: Vec<String> = irnorm::RULES
        .iter()
        .enumerate()
        .map(|(j, (n, _))| format!("+{n} {}", tier1[j + 1]))
        .collect();
    println!(
        "IR trùng bậc 1 (cộng dồn theo luật, support/irnorm.rs): {} → {}",
        tier1[0],
        steps.join(", ")
    );
    let t1 = tier1[irnorm::RULES.len()];
    println!(
        "IR trùng bậc 1: {t1}/{fns_both} hàm; không tính chương trình > 1000 hàm (e0317_*_just_under_cap): {}/{}; chương trình trùng MỌI hàm: {progs_ir_equal}/{progs_ir}; còn khác theo loại: {rest_kinds:?}",
        small.1, small.0
    );
    assert!(
        bad.is_empty(),
        "{} lệch/lỗi:\n{}",
        bad.len(),
        bad.join("\n")
    );
    // độ phủ chỉ được tăng (ngưỡng = số đo: 67 chương trình 2026-11-30; 2026-12-02 sau ADR-P2-02 Q8 S2 (□/■ hạ được): 94 đo được, gồm 4 mẫu
    // `glir_*` mới + mẫu `□`/`■` sẵn có, 0 lệch ba đường; đặt 93 vì một mẫu (`div128_glir_exe`) của lô khác có thể chưa vào cây sạch)
    if std::env::var_os("GT_GLIRLLVM_ONLY").is_none()
        && std::env::var_os("GT_GLIRLLVM_DIR").is_none()
    {
        // (i′) vế 4: mẫu số công khai theo lớp, ngưỡng CHỈ-ĐƯỢC-GIẢM; mọi lớp phải nằm trong bảng (lý do mới ⇒ lớp "khác", không im lặng)
        for (class, n) in &unlowered {
            let max = UNLOWERED_CLASSES
                .iter()
                .find(|c| c.0 == *class)
                .map_or(0, |c| c.1);
            assert!(
                *n <= max,
                "lớp không-hạ-được `{class}` tăng: {n} > {max} (chỉ được giảm)"
            );
        }
        // thông dịch MIR không có I/O (QĐ-6): chương trình có I/O được ĐẾM riêng ("không có tham chiếu MIR"), phần còn lại giữ ngưỡng cũ
        let mir_io = mir_skip.get(MIR_IO_SKIP).copied().unwrap_or(0);
        assert!(
            mir_skip.values().sum::<usize>() - mir_io <= MIR_SKIP_MAX,
            "số chương trình thông dịch MIR không so được (không phải I/O) tăng: {mir_skip:?} > {MIR_SKIP_MAX}"
        );
        assert!(
            mir_io <= MIR_IO_SKIP_MAX,
            "số chương trình có I/O mà thông dịch MIR không so được tăng: {mir_io} > {MIR_IO_SKIP_MAX}"
        );
        assert!(
            sched_dependent.len().saturating_sub(SCHED_DEPENDENT_MAX) == 0,
            "lớp `phụ thuộc lịch` (chương trình có spawn, exe khác giữa {SPAWN_RUNS} lần chạy) tăng: {} > {SCHED_DEPENDENT_MAX}: {sched_dependent:?}",
            sched_dependent.len()
        );
        assert!(
            spawn_programs >= SPAWN_PROGRAMS_MIN,
            "số chương trình có spawn giảm: {spawn_programs} < {SPAWN_PROGRAMS_MIN}"
        );
        assert!(
            unmodeled.is_empty(),
            "thông dịch GLIR `Unmodeled` (ra ngoài mô hình I/O) trên corpus: {unmodeled:?}"
        );
        // ADR-P2-13 §1.4: hết nhiên liệu KHÔNG phải khớp; đo 2026-12-03: 0 ⇒ chỉ được giữ 0
        assert!(
            glir_fuel.is_empty(),
            "thông dịch GLIR hết nhiên liệu (không so được): {glir_fuel:?}"
        );
        assert!(
            harness_skip <= HARNESS_SKIP_MAX,
            "số chương trình có main bộ đo bỏ qua tăng: {harness_skip} > {HARNESS_SKIP_MAX}"
        );
        // 2026-12-03 (ADR-P2-13 S2, 5 mẫu `exit_*`): 104 đo được (3 đường ≡), 96 thông dịch MIR ≡ exe; đặt 103 và 95
        // S4 (W1, 4 mẫu `glir_io_*` + 1 mẫu cũ dùng `write_u64`): 110 đo được, thông dịch MIR ≡ exe 97, 5 chương trình I/O không có tham chiếu MIR; đặt 109
        assert!(compared >= 125, "độ phủ giảm: {compared} chương trình");
        assert!(
            mir_eq >= 95,
            "thông dịch MIR ≡ exe giảm: {mir_eq} chương trình"
        );
        // IR trùng bậc 1 chỉ được tăng (ngưỡng = số đo khi thêm luật; luật mới phải có lập luận ở irnorm.rs)
        assert!(t1 >= T1_MIN, "IR trùng bậc 1 giảm: {t1} < {T1_MIN}");
        assert!(
            small.1 >= T1_SMALL_MIN,
            "IR trùng bậc 1 (không tính chương trình > 1000 hàm) giảm: {} < {T1_SMALL_MIN}",
            small.1
        );
    }
}
