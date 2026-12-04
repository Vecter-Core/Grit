//! ADR-P2-02 điều kiện (ii) cho RELEASE / RELEASE-O2 trên đường GLIR→LLVM (GLIR_DIEU_KIEN_I §5 mục 2): với MỌI mẫu `tests/pass` mà `main` hạ được
//! sang GLIR, dựng HAI exe ở CÙNG hồ sơ — MIR→LLVM và MIR→GLIR→LLVM — mỗi đường qua `RELEASE_PASSES` + Guard-post (`gt_guard::check_post`, đường
//! GLIR do `support::build_both_opt` dựng đúng như `gt_codegen_llvm::compile`) và (O2) `TargetMachine` -O2; chạy và đòi CÙNG `Obs` (trạng thái,
//! stdout/stderr, giá trị, tệp). Khác `corpus_exe` (chỉ dev/-O0): thử cả hai hồ sơ tối ưu. Không so IR (sau tối ưu hai đường khác nhau là bình thường).
//! Chương trình `spawn`: mỗi exe chạy `SPAWN_RUNS` lần như `corpus_exe` (phụ thuộc lịch ⇒ ĐẾM, không so).
mod support;
use gt_codegen_llvm::Opt;
use gt_driver::{Options, check};
use gt_resolve::SourceInput;
use support::{
    Built, SPAWN_RUNS, build_both_opt, default_sandbox, obs_eq, run_obs, run_obs_repeated,
    stable_obs,
};

/// ngưỡng CHỈ-ĐƯỢC-TĂNG số chương trình so được ở mỗi hồ sơ (số đo ghi ở HISTORY; `corpus_exe` dev: 135)
const COMPARED_MIN: usize = 135;
/// chương trình có `spawn` mà kết quả khác giữa các lần chạy (không so): chỉ-được-giảm
const SCHED_DEPENDENT_MAX: usize = 0;

fn run_profile(opt: Opt, tag: &str) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/pass");
    let mut files: Vec<_> = std::fs::read_dir(&root)
        .expect("tests/pass")
        .map(|e| e.expect("mục").path())
        .filter(|p| p.extension().is_some_and(|x| x == "gt"))
        .filter(|p| match std::env::var("GT_GLIRLLVM_ONLY") {
            Ok(f) => p.to_string_lossy().contains(&f),
            Err(_) => true,
        })
        .collect();
    files.sort();
    let dir = std::env::temp_dir().join(format!("gt-glirllvm-opt-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("thư mục tạm");
    let (mut compared, mut aborts, mut spawn_programs) = (0usize, 0usize, 0usize);
    let mut skipped: std::collections::BTreeMap<String, usize> = Default::default();
    let mut sched: Vec<String> = Vec::new();
    let mut bad: Vec<String> = Vec::new();
    for (k, p) in files.iter().enumerate() {
        let src = std::fs::read_to_string(p).expect("đọc");
        let Ok(res) = check(
            &[SourceInput {
                name: "main.gt".to_string(),
                text: src,
            }],
            &Options::default(),
        ) else {
            *skipped.entry("check lỗi".into()).or_default() += 1;
            continue;
        };
        let Some(art) = res.open_gate() else {
            *skipped.entry("cổng đóng".into()).or_default() += 1;
            continue;
        };
        let stem = format!("o{k}");
        let both = match build_both_opt(&res, art, &dir, &stem, opt) {
            Built::Ok(b) => b,
            Built::Skip(why) => {
                *skipped.entry(why.chars().take(70).collect()).or_default() += 1;
                continue;
            }
            Built::Bad(e) => {
                bad.push(format!("{}: {e}", p.display()));
                continue;
            }
        };
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
        if !both.guard.is_empty() {
            bad.push(format!(
                "{name:?}: Guard từ chối IR GLIR→LLVM: {:?}",
                both.guard
            ));
        }
        let sbx = default_sandbox(&dir, &stem);
        let has_spawn = both
            .glir
            .funcs
            .iter()
            .any(|f| gt_glir::is_tramp_name(&f.name));
        let pair = if has_spawn {
            spawn_programs += 1;
            let dr = run_obs_repeated(&dir, &stem, "d", &sbx, SPAWN_RUNS);
            let gr = run_obs_repeated(&dir, &stem, "g", &sbx, SPAWN_RUNS);
            match (stable_obs(&dr), stable_obs(&gr)) {
                (support::Repeat::Stable(d), support::Repeat::Stable(g)) => Some((d, g)),
                (support::Repeat::Failed(e), _) => {
                    bad.push(format!("{name:?}: exe trực tiếp (R = {SPAWN_RUNS}): {e}"));
                    None
                }
                (_, support::Repeat::Failed(e)) => {
                    bad.push(format!("{name:?}: exe qua GLIR (R = {SPAWN_RUNS}): {e}"));
                    None
                }
                (d, g) => {
                    sched.push(format!("{name:?}: trực tiếp {d:?}; qua GLIR {g:?}"));
                    None
                }
            }
        } else {
            Some((
                run_obs(&dir, &stem, "d", &sbx),
                run_obs(&dir, &stem, "g", &sbx),
            ))
        };
        if let Some((d, g)) = pair {
            match obs_eq(&d, &g) {
                Ok(()) => {
                    compared += 1;
                    if d.status == Ok(70) {
                        aborts += 1;
                    }
                }
                Err(e) => bad.push(format!("{name:?}: trực tiếp {d:?} ≠ qua GLIR {g:?}: {e}")),
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    println!(
        "GLIR→LLVM {tag}: {} tệp; so được (trực tiếp ≡ qua GLIR) {compared} (abort {aborts}); chương trình spawn {spawn_programs}; phụ thuộc lịch {}; bỏ qua {skipped:?}",
        files.len(),
        sched.len()
    );
    assert!(
        bad.is_empty(),
        "{} lệch/lỗi ({tag}):\n{}",
        bad.len(),
        bad.join("\n")
    );
    if std::env::var_os("GT_GLIRLLVM_ONLY").is_none() {
        assert!(
            sched.len().saturating_sub(SCHED_DEPENDENT_MAX) == 0,
            "phụ thuộc lịch ({tag}): {sched:?}"
        );
        assert!(
            compared >= COMPARED_MIN,
            "độ phủ giảm ({tag}): {compared} < {COMPARED_MIN}"
        );
    }
}

#[test]
fn corpus_release_glir_and_direct_exes_behave_the_same() {
    // ~14 phút mỗi hồ sơ: `release-o2` (test dưới) chạy cùng `RELEASE_PASSES` + Guard-post + thêm backend -O2 nên là mặc định của cổng;
    // `release` (backend -O0) CHỈ chạy khi đặt GT_GLIR_OPT_ALL=1 (đo 2026-12-04: 135/0 lệch). In rõ khi bỏ qua, không im lặng.
    if std::env::var_os("GT_GLIR_OPT_ALL").is_none() {
        eprintln!("corpus_release: BỎ QUA (đặt GT_GLIR_OPT_ALL=1 để chạy; release-o2 vẫn chạy)");
        return;
    }
    run_profile(Opt::Release, "release");
}

#[test]
fn corpus_release_o2_glir_and_direct_exes_behave_the_same() {
    run_profile(Opt::ReleaseO2, "release-o2");
}
