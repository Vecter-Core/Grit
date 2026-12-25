//! R8 (nhánh `research/open-problems`, docs/research/R8_RANKING.md): `gritc --term=ranking` — M8 còn E0701 của vòng `⟳ cond` thì thử gỡ bằng hàm xếp hạng do kernel chứng nhận.
//! Chế độ MẶC ĐỊNH TẮT; đầu ra mặc định giữ từng byte (corpus_e2e/golden giữ). Khẳng định ở đây:
//! 1. bất biến "chỉ gỡ E0701": trên mọi mẫu corpus có vòng lặp/biến thể, chẩn đoán ở chế độ ranking ⊆ chẩn đoán mặc định (bỏ N0607), số E0702/E0703 không đổi, xanh vẫn xanh;
//! 2. ca cụ thể: vòng không bao giờ vào / đếm lên / `!=` / bước tăng dần được nhận khi bật cờ; vòng vô hạn thật vẫn E0701;
//! 3. đột biến: bộ kiểm luôn "không có hạng" ⇒ không gỡ gì (cổng nối thật); CLI: cấm cùng release, `--verbose` in hạng, mặc định không in.
use gt_driver::{Options, check};
use std::collections::BTreeSet;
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

fn input(src: &str) -> gt_resolve::SourceInput {
    gt_resolve::SourceInput {
        name: "main.gt".into(),
        text: src.replace("\r\n", "\n"),
    }
}

fn codes(src: &str, ranking: bool) -> Vec<String> {
    let opts = Options {
        ranking,
        ..Options::default()
    };
    let res = check(&[input(src)], &opts).expect("check");
    let mut v: Vec<String> = res
        .report
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str() != "N0607")
        .map(|d| format!("{}@{}..{}", d.code.as_str(), d.span.start, d.span.end))
        .collect();
    v.sort();
    v
}

fn has(v: &[String], code: &str) -> bool {
    v.iter().any(|c| c.starts_with(code))
}

fn count(v: &[String], code: &str) -> usize {
    v.iter().filter(|c| c.starts_with(code)).count()
}

/// Mẫu corpus có thể dính M8: có vòng `⟳` hoặc biến thể `↓`.
fn loopy(dir: &str) -> Vec<(PathBuf, String)> {
    corpus(dir)
        .into_iter()
        .filter_map(|f| {
            let t = std::fs::read_to_string(&f).expect("đọc");
            (t.contains('⟳') || t.contains('↓')).then_some((f, t))
        })
        .collect()
}

#[test]
fn ranking_only_removes_e0701_on_corpus() {
    let (mut n, mut gained) = (0usize, 0usize);
    for dir in ["pass", "warn", "fail"] {
        for (f, src) in loopy(dir) {
            let base = codes(&src, false);
            let rk = codes(&src, true);
            let b: BTreeSet<&String> = base.iter().collect();
            for c in &rk {
                assert!(b.contains(c), "{}: ranking THÊM chẩn đoán {c}", f.display());
            }
            for code in ["E0702", "E0703"] {
                assert_eq!(
                    count(&base, code),
                    count(&rk, code),
                    "{}: ranking đổi số {code}",
                    f.display()
                );
            }
            if base.iter().all(|c| !c.starts_with('E')) {
                assert!(
                    rk.iter().all(|c| !c.starts_with('E')),
                    "{}: xanh thành đỏ",
                    f.display()
                );
            }
            if count(&base, "E0701") > count(&rk, "E0701") {
                gained += 1;
            }
            n += 1;
        }
    }
    assert!(n >= 60, "chỉ {n} mẫu có vòng lặp");
    eprintln!("R8: {n} mẫu có vòng/biến thể; ranking gỡ E0701 ở {gained} mẫu");
}

const NEVER_ENTERED: &str =
    "ƒ f(a0: u8) → u8 ! ∅ { μi ≔ 19u8; ⟳ i <= 14u8 { i ← a0; } i }\nƒ main() → u8 ! ∅ { f(3u8) }\n";
const COUNT_UP: &str = "ƒ f(a0: u8) → u8 ! ∅ { μi ≔ a0; ⟳ i < 10u8 { i ← i + 1u8; } i }\nƒ main() → u8 ! ∅ { f(3u8) }\n";
// M8 bác (điều kiện `!=` không cho biến thể tự suy); đếm lên tới cận kiểu u8 (chạm cận = abort = dừng)
const NE_COUNT_UP: &str = "ƒ f(a0: u8) → u8 ! ∅ { μi ≔ a0; ⟳ i != 14u8 { i ← i + 1u8; } i }\nƒ main() → u8 ! ∅ { f(3u8) }\n";
// bước tăng `j` thay đổi, i tăng ≥ 1 mỗi vòng: từ ADR-M8-03 M8 tự nhận (trước đó E0701, chỉ ranking nhận)
const GROWING_STEP: &str = "ƒ f(a0: u8) → u8 ! ∅ { μi ≔ a0; μj ≔ 0u8; ⟳ i < 10u8 { j ← j + 1u8; i ← i + j; } i }\nƒ main() → u8 ! ∅ { f(3u8) }\n";
// vòng vô hạn thật khi vào được
const SPIN: &str = "ƒ f(a0: u8) → u8 ! ∅ { μi ≔ a0; ⟳ i < 10u8 { i ← i + 0u8; } i }\nƒ main() → u8 ! ∅ { f(3u8) }\n";
const SPIN_NE: &str = "ƒ f(a0: u8) → u8 ! ∅ { μi ≔ a0; ⟳ i != 14u8 { i ← i + 0u8; } i }\nƒ main() → u8 ! ∅ { f(3u8) }\n";
const INFINITE_NO_DIV: &str =
    "ƒ f(a0: u8) → u8 ! ∅ { μi ≔ a0; ⟳ { i ← i + 1u8; } i }\nƒ main() → u8 ! ∅ { f(3u8) }\n";
// `↓` người viết sai ⇒ E0702, không bao giờ gỡ
const WRONG_VARIANT: &str = "ƒ f(a0: u8) → u8 ! ∅ { μi ≔ a0; ⟳ i < 10u8 ↓ i { i ← i + 1u8; } i }\nƒ main() → u8 ! ∅ { f(3u8) }\n";

#[test]
fn ranking_accepts_never_entered_and_counting_up_loops() {
    for (name, src) in [("never", NEVER_ENTERED), ("up", COUNT_UP)] {
        let rk = codes(src, true);
        assert!(!has(&rk, "E"), "{name}: bật cờ phải nhận: {rk:?}");
    }
}

#[test]
fn ranking_accepts_loops_m8_rejects() {
    let (name, src) = ("ne_up", NE_COUNT_UP);
    let base = codes(src, false);
    assert!(has(&base, "E0701"), "{name}: M8 phải bác trước: {base:?}");
    let rk = codes(src, true);
    assert!(!has(&rk, "E"), "{name}: ranking phải nhận: {rk:?}");
}

#[test]
fn a_loop_with_a_growing_step_is_accepted_without_ranking() {
    for ranking in [false, true] {
        let got = codes(GROWING_STEP, ranking);
        assert!(!has(&got, "E"), "ranking={ranking}: {got:?}");
    }
}

#[test]
fn ranking_keeps_e0701_for_genuinely_infinite_loops() {
    for (name, src) in [("spin", SPIN), ("spin_ne", SPIN_NE)] {
        assert!(
            has(&codes(src, false), "E0701"),
            "{name}: mặc định phải E0701"
        );
        assert!(
            has(&codes(src, true), "E0701"),
            "{name}: vòng vô hạn thật mà ranking gỡ E0701 (SAI)"
        );
    }
}

#[test]
fn ranking_never_touches_infinite_without_div_or_e0702() {
    let rk = codes(INFINITE_NO_DIV, true);
    assert!(has(&rk, "E0701"), "vòng vô hạn thiếu div: {rk:?}");
    let base = codes(WRONG_VARIANT, false);
    let rk = codes(WRONG_VARIANT, true);
    assert_eq!(
        base, rk,
        "chương trình có `↓` người viết: ranking không được đổi gì"
    );
}

#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;

fn e0701_after(src: &str, check: &gt_driver::ranking::TermCheck) -> (usize, usize) {
    let t = common::run(&[("main.gt", src)]);
    assert!(t.report.diagnostics.is_empty(), "lỗi kiểu");
    let m = gt_mir::lower_program(&t);
    let info = gt_oblig::driver::build_prog_info(&t, &m);
    let mut kp = gt_kernel::CertifiedProver::new(gt_oblig::prover::ZoneProver::new(24));
    kp.require_kernel = true;
    let o = gt_term::check_termination(&t, &m, &info, &mut kp);
    let before = o
        .report
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str() == "E0701")
        .count();
    let (r, _) = gt_driver::ranking::apply_with(&m, &info, &o, check);
    let after = r
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str() == "E0701")
        .count();
    (before, after)
}

/// Đột biến "bộ kiểm không bao giờ có hạng": không E0701 nào được gỡ (cổng quyết định thật sự nối); đối chứng: bộ kiểm thật gỡ được.
#[test]
fn ranking_removes_nothing_when_checker_never_finds_a_rank() {
    let never = |b: &gt_mir::Body,
                 c: &[Vec<gt_oblig::ir::Prop>],
                 rf: &std::collections::BTreeMap<usize, Vec<gt_oblig::ir::Term>>,
                 o: &gt_invcheck::Options| {
        let (out, mut t) = gt_invcheck::check_body_term(b, c, rf, o);
        for h in &mut t.heads {
            h.rank = None;
        }
        (out, t)
    };
    let (before, after) = e0701_after(NE_COUNT_UP, &never);
    assert!(before > 0, "đối chứng: M8 phải bác");
    assert_eq!(after, before, "bộ kiểm không có hạng mà vẫn gỡ E0701");
    let (before, after) = e0701_after(NE_COUNT_UP, &gt_invcheck::check_body_term);
    assert!(
        before > 0 && after == 0,
        "đối chứng: bộ kiểm thật phải gỡ ({before}→{after})"
    );
}

/// Bỏ cuộc ⇒ giữ lỗi (fail-closed): bộ kiểm báo `gave_up` kèm hạng vẫn không được gỡ.
#[test]
fn ranking_keeps_error_when_checker_gave_up() {
    let gave_up = |b: &gt_mir::Body,
                   c: &[Vec<gt_oblig::ir::Prop>],
                   rf: &std::collections::BTreeMap<usize, Vec<gt_oblig::ir::Term>>,
                   o: &gt_invcheck::Options| {
        let (mut out, t) = gt_invcheck::check_body_term(b, c, rf, o);
        out.gave_up = Some("test".to_string());
        (out, t)
    };
    let (before, after) = e0701_after(NE_COUNT_UP, &gave_up);
    assert!(before > 0 && after == before, "{before}→{after}");
}

fn gritc(args: &[&str], src: &str) -> (i32, String, String) {
    let dir = std::env::temp_dir().join(format!("gt_rank_{}_{}", std::process::id(), src.len()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let f = dir.join("main.gt");
    std::fs::write(&f, src).expect("ghi");
    let out = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .arg("check")
        .arg(&f)
        .args(args)
        .output()
        .expect("chạy gritc");
    let _ = std::fs::remove_dir_all(&dir);
    (
        out.status.code().expect("mã thoát"),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn cli_flag_verbose_and_release_rules() {
    // mặc định: đỏ, không nói gì về R8
    let (code, _, err) = gritc(&[], NE_COUNT_UP);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("E0701") && !err.contains("R8:"), "{err}");
    // bật cờ: xanh; không --verbose thì không in hạng; --verbose in hạng đã chứng nhận (stderr)
    let (code, _, err) = gritc(&["--term=ranking"], NE_COUNT_UP);
    assert_eq!(code, 0, "{err}");
    assert!(!err.contains("R8:"), "{err}");
    let (code, out, err) = gritc(&["--term=ranking", "--verbose", "--json"], NE_COUNT_UP);
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("R8:") && err.contains("hàm xếp hạng"), "{err}");
    let _: serde_json::Value = serde_json::from_str(&out).expect("stdout vẫn là JSON thuần");
    // cấm cùng release; đối số lạ bị từ chối
    let (code, _, err) = gritc(&["--term=ranking", "--profile=release"], NE_COUNT_UP);
    assert_eq!(code, 3, "{err}");
    let (code, _, _) = gritc(&["--term=lexi"], NE_COUNT_UP);
    assert_eq!(code, 3);
}

// hàm không vòng lặp đứng TRƯỚC hàm có vòng (bộ lọc thân không được dừng sớm)
const LOOPFREE_THEN_LOOP: &str = "ƒ g(a0: u8) → u8 ! ∅ { a0 }\nƒ h(a0: u8) → u8 ! ∅ { a0 }\nƒ f(a0: u8) → u8 ! ∅ { μi ≔ a0; ⟳ i != 14u8 { i ← i + 1u8; } i }\nƒ main() → u8 ! ∅ { f(3u8) }\n";
// E0702 (`↓` sai) và E0701 (có hạng) trong CÙNG báo cáo M8: chỉ E0701 được gỡ
const E0702_NEXT_TO_RANKABLE: &str = "ƒ w(a0: u8) → u8 ! ∅ { μi ≔ a0; ⟳ i < 10u8 ↓ i { i ← i + 1u8; } i }\nƒ f(a0: u8) → u8 ! ∅ { μi ≔ a0; ⟳ i != 14u8 { i ← i + 1u8; } i }\nƒ main() → u8 ! ∅ { f(w(3u8)) }\n";
// E0702 cạnh E0701 KHÔNG có hạng: giữ cả hai
const E0702_NEXT_TO_SPIN: &str = "ƒ w(a0: u8) → u8 ! ∅ { μi ≔ a0; ⟳ i < 10u8 ↓ i { i ← i + 1u8; } i }\nƒ f(a0: u8) → u8 ! ∅ { μi ≔ a0; ⟳ i != 14u8 { i ← i + 0u8; } i }\nƒ main() → u8 ! ∅ { f(w(3u8)) }\n";
// vòng trong thân `■` (không phải hàm): E0701 không bao giờ gỡ, kể cả khi vòng đếm lên tới cận
const STATIC_BODY_LOOP: &str =
    "■ BAD: u8 ≔ { μi ≔ 0u8; ⟳ i != 5u8 { i ← i + 1u8; } i };\nƒ main() → u8 ! ∅ { BAD }\n";

#[test]
fn ranking_filter_covers_every_body_and_only_removes_e0701() {
    assert!(has(&codes(LOOPFREE_THEN_LOOP, false), "E0701"));
    assert!(
        !has(&codes(LOOPFREE_THEN_LOOP, true), "E"),
        "hàm có vòng đứng sau hàm không vòng vẫn phải được xét: {:?}",
        codes(LOOPFREE_THEN_LOOP, true)
    );
    let base = codes(E0702_NEXT_TO_RANKABLE, false);
    let rk = codes(E0702_NEXT_TO_RANKABLE, true);
    assert!(has(&base, "E0701") && has(&base, "E0702"), "{base:?}");
    assert!(!has(&rk, "E0701"), "E0701 có hạng phải được gỡ: {rk:?}");
    assert_eq!(
        count(&base, "E0702"),
        count(&rk, "E0702"),
        "E0702 bị đổi: {rk:?}"
    );
    let base = codes(E0702_NEXT_TO_SPIN, false);
    let rk = codes(E0702_NEXT_TO_SPIN, true);
    assert_eq!(base, rk, "không có hạng ⇒ báo cáo không đổi");
}

#[test]
fn ranking_never_removes_e0701_of_non_function_bodies() {
    let base = codes(STATIC_BODY_LOOP, false);
    assert!(has(&base, "E0701"), "{base:?}");
    assert_eq!(base, codes(STATIC_BODY_LOOP, true));
}

// chia/dư cho hằng (bộ dịch `Div`/`Rem` của gt-invcheck): `i / 2` giảm ngặt khi i > 0 (M8 bác vì điều kiện `!=`), `i % 3` có thể dừng ở 2 mãi, `i / 1` đứng yên
const HALVING_NE: &str = "ƒ f(a0: u8) → u8 ! ∅ { μi ≔ a0; ⟳ ¬(i == 0u8) { i ← i / 2u8; } i }\nƒ main() → u8 ! ∅ { f(3u8) }\n";
const SPIN_REM: &str = "ƒ f(a0: u8) → u8 ! ∅ { μi ≔ a0; ⟳ i != 0u8 { i ← i % 3u8; } i }\nƒ main() → u8 ! ∅ { f(5u8) }\n";
const SPIN_DIV1: &str = "ƒ f(a0: u8) → u8 ! ∅ { μi ≔ a0; ⟳ i != 0u8 { i ← i / 1u8; } i }\nƒ main() → u8 ! ∅ { f(5u8) }\n";
// `¬(i == 0)` thay cho `i != 0`: từ ADR-M8-15 M8 tự nhận `x != 0` nên dạng đó không còn thử được đường ranking
// độ dài lát (`xs.len()`): đếm lên tới độ dài (M8 bác vì `!=`), và đứng yên
const SLICE_COUNT_UP: &str = "ƒ f(xs: &[u8]) → usize ! ∅ { μi ≔ 0usize; ⟳ i != xs.len() { i ← i + 1usize; } i }\nƒ main() → usize ! ∅ { f(&[1u8, 2u8]) }\n";
const SLICE_SPIN: &str = "ƒ f(xs: &[u8]) → usize ! ∅ { μi ≔ 0usize; ⟳ i != xs.len() { i ← i + 0usize; } i }\nƒ main() → usize ! ∅ { f(&[1u8, 2u8]) }\n";

#[test]
fn ranking_handles_division_and_slice_lengths_soundly() {
    for (name, src, accepted) in [
        ("halving_ne", HALVING_NE, true),
        ("spin_rem", SPIN_REM, false),
        ("spin_div1", SPIN_DIV1, false),
        ("slice_count_up", SLICE_COUNT_UP, true),
        ("slice_spin", SLICE_SPIN, false),
    ] {
        let base = codes(src, false);
        let rk = codes(src, true);
        if accepted {
            assert!(has(&base, "E0701"), "{name}: M8 phải bác trước: {base:?}");
            assert!(!has(&rk, "E"), "{name}: ranking phải nhận: {rk:?}");
        } else {
            assert!(has(&base, "E0701"), "{name}: M8 phải bác: {base:?}");
            assert!(
                has(&rk, "E0701"),
                "{name}: vòng không dừng mà ranking gỡ E0701 (SAI): {rk:?}"
            );
        }
    }
}

#[test]
fn ranking_keeps_truncated_report() {
    fn countdowns(n: usize) -> String {
        (0..n)
            .map(|k| {
                format!("ƒ f{k}(a: u8) → u8 ! ∅ {{ μi ≔ a; ⟳ ¬(i == 0u8) {{ i ← i - 1u8; }} i }}\n")
            })
            .collect()
    }

    let finish = "ƒ main() → u8 ! ∅ { 0u8 }\n";
    let spin = "ƒ main() → u8 ! ∅ { ⟳ true { } 0u8 }\n";
    let small = countdowns(5) + finish;
    assert_eq!(count(&codes(&small, false), "E0701"), 5);
    assert_eq!(gritc(&["--term=ranking"], &small).0, 0);
    assert_eq!(count(&codes(spin, true), "E0701"), 1);

    // Đúng 200 lỗi vẫn gỡ được. Vòng vô hạn đứng cuối sẽ bị cắt ở lỗi 201.
    let prefix = countdowns(200);
    assert_eq!(gritc(&["--term=ranking"], &(prefix.clone() + finish)).0, 0);
    let src = prefix + spin;
    let base = check(&[input(&src)], &Options::default()).expect("check");
    assert_eq!(base.report.truncated, 1);
    assert_eq!(base.report.errors(), 200);
    let (exit, _, err) = gritc(&["--term=ranking"], &src);
    assert_eq!(exit, 1, "{err}");
    assert_eq!(codes(&src, true), codes(&src, false));
}

/// Tiêm va chạm vị trí sau M8 vì hai vòng nguồn thường có span khác nhau.
#[test]
fn mutr8_shared_position() {
    let t = common::run(&[("main.gt", NE_COUNT_UP)]);
    let m = gt_mir::lower_program(&t);
    let info = gt_oblig::driver::build_prog_info(&t, &m);
    let mut kp = gt_kernel::CertifiedProver::new(gt_oblig::prover::ZoneProver::new(24));
    kp.require_kernel = true;
    let mut o = gt_term::check_termination(&t, &m, &info, &mut kp);
    let mut other = o
        .report
        .diagnostics
        .iter()
        .find(|d| d.code.as_str() == "E0701")
        .unwrap()
        .clone();
    other.code = gt_diag::Code::parse("E0702").unwrap();
    o.report.diagnostics.push(other);
    let retained = |o: &gt_term::TermOutput| {
        gt_driver::ranking::apply(&m, &info, o)
            .0
            .diagnostics
            .into_iter()
            .map(|d| d.code.as_str().to_owned())
            .collect::<Vec<_>>()
    };
    let first = retained(&o);
    assert!(has(&first, "E0702") && !has(&first, "E0701"));
    let mut blocked = o.e0701_sites[0].clone();
    blocked.rankable = false;
    o.e0701_sites.push(blocked);
    assert!(has(&retained(&o), "E0701"));
    assert!(
        gt_driver::ranking::apply(&m, &info, &o).1.is_empty(),
        "không được báo đã nhận khi vẫn giữ lỗi"
    );
}

/// Bộ kiểm chỉ được gọi cho thân CÓ site E0701 xếp hạng được: thân M8 đã nhận hay không có vòng không tốn công kiểm (và không
/// phụ thuộc ngân sách của nó).
#[test]
fn ranking_checks_only_bodies_with_a_rankable_site() {
    let src = "ƒ accepted(n: u8) → u8 ! ∅ { μi ≔ 0u8; ⟳ i < n { i ← i + 1u8; } i }\n\
               ƒ stuck(n: u8) → u8 ! ∅ { μi ≔ 0u8; ⟳ i != n { i ← i + 1u8; } i }\n\
               ƒ main() → u8 ! ∅ { stuck(accepted(3u8)) }\n";
    static SEEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let spy = |b: &gt_mir::Body,
               c: &[Vec<gt_oblig::ir::Prop>],
               rf: &std::collections::BTreeMap<usize, Vec<gt_oblig::ir::Term>>,
               o: &gt_invcheck::Options| {
        SEEN.lock().unwrap().push(b.key.clone());
        gt_invcheck::check_body_term(b, c, rf, o)
    };
    assert_eq!(e0701_after(src, &spy), (1, 0));
    assert_eq!(*SEEN.lock().unwrap(), ["main::stuck"]);
}
