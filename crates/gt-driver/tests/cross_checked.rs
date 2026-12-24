//! R1 (nhánh `research/open-problems`, docs/research/R1_CERTIFIED_INVARIANTS.md): chế độ `--checks=cross` — M7 chỉ xoá `Assert` khi bộ kiểm độc lập `gt-invcheck` cũng xác nhận.
//! Chế độ MẶC ĐỊNH TẮT; đầu ra mặc định không đổi (đã có corpus_e2e/golden giữ). Ba khẳng định ở đây:
//! 1. E2E: `gritc check --json --checks=cross` cho CÙNG phán quyết với mặc định trên mọi mẫu `tests/{pass,warn}`;
//! 2. số liệu: trên `tests/pass`, xác nhận ≥ 356 trên 362 `Assert` M7 xoá (đo 2026-12-15 bằng invbench) và tỉ lệ không tụt;
//! 3. đột biến: bộ kiểm luôn "false" ⇒ KHÔNG `Assert` nào bị xoá ở chế độ cross (cổng AND thật sự nối).
use gt_kernel::CertifiedProver;
use gt_oblig::driver::{Checks, analyze_program_cross, analyze_program_with};
use gt_oblig::prover::ZoneProver;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

fn corpus(dir: &str) -> Vec<PathBuf> {
    let d = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests")
        .join(dir);
    let mut v: Vec<PathBuf> = std::fs::read_dir(d)
        .expect("đọc corpus")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "gt"))
        .collect();
    v.sort();
    v
}

fn kernel_prover() -> CertifiedProver<ZoneProver> {
    let mut p = CertifiedProver::new(ZoneProver::new(24));
    p.require_kernel = true;
    p
}

fn input_of(f: &Path) -> gt_resolve::SourceInput {
    gt_resolve::SourceInput {
        name: "main.gt".into(),
        text: std::fs::read_to_string(f)
            .expect("đọc")
            .replace("\r\n", "\n"),
    }
}

fn verdict_of(f: &Path, mode: Option<&str>) -> (String, i32, usize) {
    let tmp = std::env::temp_dir().join(format!(
        "gt_cross_{}_{}",
        std::process::id(),
        f.file_name().unwrap().to_string_lossy()
    ));
    std::fs::create_dir_all(&tmp).expect("mkdir");
    let main = tmp.join("main.gt");
    std::fs::write(&main, input_of(f).text).expect("ghi");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_gritc"));
    cmd.arg("check").arg(&main).arg("--json");
    if let Some(m) = mode {
        cmd.arg(m);
    }
    let out = cmd.output().expect("chạy gritc");
    let _ = std::fs::remove_dir_all(&tmp);
    let j: Value = serde_json::from_slice(&out.stdout).expect("JSON");
    let deleted = j["checks"]["deleted"].as_array().map_or(0, Vec::len);
    (
        j["verdict"].as_str().expect("verdict").to_string(),
        out.status.code().expect("mã thoát"),
        deleted,
    )
}

#[test]
fn cross_mode_gives_the_same_verdict_as_default_on_pass_and_warn_corpus() {
    let mut deleted_any = 0usize;
    let mut n = 0usize;
    for dir in ["pass", "warn"] {
        for f in corpus(dir) {
            let base = verdict_of(&f, None);
            let cross = verdict_of(&f, Some("--checks=cross"));
            assert_eq!(base.2, 0, "{}: mặc định không được xoá check", f.display());
            assert_eq!(
                (&base.0, base.1),
                (&cross.0, cross.1),
                "{}: phán quyết khác giữa mặc định và --checks=cross",
                f.display()
            );
            deleted_any += cross.2;
            n += 1;
        }
    }
    assert!(n >= 440, "chỉ {n} mẫu");
    assert!(
        deleted_any > 0,
        "chế độ cross không xoá check nào: cổng AND chưa chạy"
    );
}

/// (M7 xoá, xác nhận) = số khối `Assert` nằm trong `discharged_blocks` ở `Proven` và ở `CrossChecked` (đúng định nghĩa của invbench); (số thêm) không đo ở đây (không xoá thêm trong R1).
type Totals = [(usize, usize); 3];

fn measure(first: usize) -> Totals {
    // Hai test bắt đầu ở hai nửa khác nhau. Chạy riêng một test vẫn đo đủ corpus.
    static HALVES: [std::sync::OnceLock<Totals>; 2] = [const { std::sync::OnceLock::new() }; 2];
    let mut totals = [(0, 0); 3];
    for half in [first, 1 - first] {
        let part = HALVES[half].get_or_init(|| measure_half(half));
        for ((m7, conf), (p, c)) in totals.iter_mut().zip(part) {
            *m7 += p;
            *conf += c;
        }
    }
    totals
}

fn measure_half(half: usize) -> Totals {
    let always_false = |b: &gt_mir::Body,
                        info: &gt_oblig::analysis::ProgInfo,
                        m7: &std::collections::BTreeSet<u32>| {
        gt_driver::crosscheck::confirm_with(b, info, m7, |b, c, o| {
            let mut out = gt_invcheck::check_body(b, c, o);
            for a in &mut out.asserts {
                a.2 = false;
            }
            out
        })
    };
    let modes: [Option<gt_oblig::driver::Confirm<'_>>; 3] = [
        Some(&gt_driver::crosscheck::confirm),
        Some(&always_false),
        None,
    ];
    let mut totals = [(0usize, 0usize); 3];
    for f in corpus("pass").into_iter().skip(half).step_by(2) {
        let res = gt_driver::check(&[input_of(&f)], &gt_driver::Options::default()).expect("check");
        let Some(art) = res.open_gate() else { continue };
        let p = analyze_program_with(&art.types, &art.mir, &mut kernel_prover(), Checks::Proven);
        for (cross, (m7, conf)) in modes.into_iter().zip(&mut totals) {
            let c = analyze_program_cross(
                &art.types,
                &art.mir,
                &mut kernel_prover(),
                Checks::CrossChecked,
                cross,
            );
            assert_eq!(p.per_body.len(), c.per_body.len());
            for (i, body) in art.mir.bodies.iter().enumerate() {
                let is_assert = |bb: &u32| {
                    matches!(
                        body.blocks[*bb as usize]
                            .terminator
                            .as_ref()
                            .map(|t| &t.kind),
                        Some(gt_mir::TerminatorKind::Assert { .. })
                    )
                };
                let (pd, cd) = (
                    &p.per_body[i].discharged_blocks,
                    &c.per_body[i].discharged_blocks,
                );
                assert!(cd.is_subset(pd), "{}: cross xoá khối M7 giữ", f.display());
                *m7 += pd.iter().filter(|x| is_assert(x)).count();
                *conf += cd.iter().filter(|x| is_assert(x)).count();
            }
        }
    }
    totals
}

/// Số đo từ 2026-12-20, khi sáu cờ R9 bật mặc định: M7 xoá 609, invcheck xác nhận 452 (cờ R9 §2 và §6 vẫn tắt). Phần chênh gần hết nằm ở tệp kiểm sức chịu
/// `V3_long_add_chain_250.gt` (R9 §7: M7 xoá 249/249, kernel chỉ dịch được ~102 vì `gt_kernel::search::MAX_ROWS`).
#[test]
fn cross_mode_confirms_at_least_452_of_609_m7_removals_on_pass_corpus() {
    let (m7, conf) = measure(0)[0];
    eprintln!("R1: M7 xoá {m7}, xác nhận {conf}");
    assert!(conf >= 452, "xác nhận {conf} < 452 (M7 xoá {m7})");
    assert!(
        conf * 609 >= m7 * 452,
        "tỉ lệ xác nhận tụt: {conf}/{m7} < 452/609"
    );
    assert!(conf <= m7);
}

/// Đột biến "check_body luôn false": bộ kiểm bị lật mọi kết luận ⇒ không `Assert` nào bị xoá; đối chứng M7 vẫn xoá > 0.
#[test]
fn cross_mode_deletes_nothing_when_check_body_always_says_false() {
    let [_, (m7, conf), (_, none)] = measure(1);
    assert!(m7 > 0, "đối chứng: M7 không xoá gì nên test vô nghĩa");
    assert_eq!(conf, 0, "check_body luôn false mà vẫn xoá {conf} Assert");
    // không có bộ xác nhận (None) cũng phải giữ hết
    assert_eq!(none, 0);
}
