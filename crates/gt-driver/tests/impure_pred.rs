//! FB-C39 (Gemini G-02, kiểm chéo khác họ): hàm `! ∅` đọc/ghi `■ Atomic` KHÔNG thuần ⇒ không được làm nguyên tử vị từ (`pure_preds`).
//! Trước sửa: kernel coi `is_ok(x)` là sự kiện ổn định ⇒ `--checks=proven` xoá nhầm `⊳ is_ok(x)` (chạy exit 0 dù `⊳` thực tế sai).
//! Test động: dưới `--checks=proven` chương trình PHẢI vẫn abort ở `⊳` (lần gọi thứ hai `is_ok` trả `false`).
#![cfg(feature = "llvm")]
#[path = "support/test_dir.rs"]
mod test_dir;
use test_dir::TestDir;

use gt_driver::native::{build_exe_profile, run_exe_timeout};
use gt_driver::pipeline::{attestation, mir_dump};
use gt_driver::{Options, RunEnd, check};
use gt_oblig::driver::Checks;
use gt_resolve::SourceInput;
use std::time::Duration;

const SRC: &str = "\
■ A: Atomic<u32> ≔ Atomic::new(0u32);
ƒ is_ok(x: u32) → bool ! ∅ { A.fetch_add(1u32, AtomicOrdering::SeqCst) == 0u32 }
ƒ need_ok(x: u32) → u32 ! ∅ ⊳ is_ok(x) { x }
ƒ main() → u32 ! ∅ { x: u32 ≔ 1u32; ⎇ is_ok(x) { need_ok(x) } ⇝ { 0u32 } }
";

// FB-PURX-1: giữ ca gốc, kể cả khi bộ chứng minh có thể loại điều kiện.
#[test]
fn writing_predicate_is_rejected_before_lowering() {
    for checks in [Checks::All, Checks::Proven, Checks::CrossChecked] {
        for predicate in ["is_ok(x)", "is_ok(x) ∨ true"] {
            let res = check(
                &[SourceInput {
                    name: "main.gt".to_string(),
                    text: SRC.replace("⊳ is_ok(x)", &format!("⊳ {predicate}")),
                }],
                &Options {
                    checks,
                    ..Options::default()
                },
            )
            .expect("check");
            assert!(!res.verdict.allows_output());
            assert!(
                res.report
                    .diagnostics
                    .iter()
                    .any(|d| d.code.as_str() == "E0902" && d.message.contains("fetch_add")),
                "{checks:?}: {:?}",
                res.report
            );
        }
    }
}

#[test]
fn a_predicate_that_touches_an_atomic_static_is_not_removed_under_checks_proven() {
    for checks in [Checks::All, Checks::Proven] {
        let res = check(
            &[SourceInput {
                name: "main.gt".to_string(),
                // D25: hai lần đọc phải thấy phép ghi ở giữa.
                text: SRC.replace("fetch_add(1u32, ", "load(").replace(
                    "{ need_ok(x) }",
                    "{ A.store(1u32, AtomicOrdering::SeqCst); need_ok(x) }",
                ),
            }],
            &Options {
                checks,
                ..Options::default()
            },
        )
        .expect("check");
        assert!(res.verdict.allows_output(), "{checks:?}: phải xanh/vàng");
        let dir = TestDir::new("gt-impure");
        let exe = dir.join(format!("p{checks:?}.exe"));
        {
            let art = res.open_gate().expect("cổng");
            let att = attestation(&res, &mir_dump(art));
            build_exe_profile(art, &exe, true, &att, gt_codegen_llvm::Opt::Dev).expect("dựng exe");
        }
        let r = run_exe_timeout(&exe, Some(Duration::from_secs(20)));
        let _ = std::fs::remove_file(&exe);
        assert!(
            matches!(r.end, RunEnd::Aborted(_)),
            "{checks:?}: `⊳ is_ok(x)` sai ở lần gọi thứ hai, phải abort, nhận {:?}",
            r.end
        );
    }
}

/// Đột biến `TypeDb::imut` (biến thể enum sau, đối số kiểu, tham số kiểu có ràng buộc) sống qua kho test: vị từ đọc `Cell` qua các đường này
/// không được coi là thuần, nếu không `--checks=proven` xoá `⊳` dù `Cell` đã bị ghi ở giữa.
#[test]
fn a_predicate_that_reads_a_cell_behind_a_type_is_not_removed_under_checks_proven() {
    const ENUM: &str = "\
⊔ E { A, B(Cell<u32>) }
ƒ ok(e: &E) → bool ! ∅ { ⌥ e { E::A ↦ true, E::B(c) ↦ c.get() < 3u32, } }
ƒ need(e: &E) → u32 ! ∅ ⊳ ok(e) { 1u32 }
ƒ bad(e: &E) ! ∅ { ⌥ e { E::B(c) ↦ { c.set(9u32); }, E::A ↦ { } } }
ƒ main() → u32 ! ∅ { e ≔ E::B(Cell::new(0u32)); ⎇ ok(&e) { bad(&e); need(&e) } ⇝ { 0u32 } }
";
    const ARGS: &str = "\
▢ W<T> { v: T }
▢ E { w: W<Cell<u32>> }
ƒ ok(e: &E) → bool ! ∅ { e.w.v.get() < 3u32 }
ƒ need(e: &E) → u32 ! ∅ ⊳ ok(e) { 1u32 }
ƒ bad(e: &E) ! ∅ { e.w.v.set(9u32); }
ƒ main() → u32 ! ∅ { e ≔ E { w: W { v: Cell::new(0u32) } }; ⎇ ok(&e) { bad(&e); need(&e) } ⇝ { 0u32 } }
";
    const PARAM: &str = "\
⊏ S { ƒ ok(&self) → bool ! ∅; ƒ bad(&self) ! ∅; }
▢ W { v: Cell<u32> }
⊐ S for W { ƒ ok(&self) → bool ! ∅ { self.v.get() < 3u32 } ƒ bad(&self) ! ∅ { self.v.set(9u32); } }
ƒ okk<T: S>(e: &T) → bool ! ∅ { e.ok() }
ƒ need<T: S>(e: &T) → u32 ! ∅ ⊳ okk(e) { 1u32 }
ƒ go<T: S>(e: &T) → u32 ! ∅ { ⎇ okk(e) { e.bad(); need(e) } ⇝ { 0u32 } }
ƒ main() → u32 ! ∅ { e ≔ W { v: Cell::new(0u32) }; go(&e) }
";
    for (name, src) in [("enum", ENUM), ("args", ARGS), ("param", PARAM)] {
        for checks in [Checks::All, Checks::Proven] {
            let res = check(
                &[SourceInput {
                    name: "main.gt".to_string(),
                    text: src.to_string(),
                }],
                &Options {
                    checks,
                    ..Options::default()
                },
            )
            .expect("check");
            assert!(
                res.verdict.allows_output(),
                "{name} {checks:?}: phải xanh/vàng"
            );
            let dir = TestDir::new("gt-impure-cell");
            let exe = dir.join(format!("{name}{checks:?}.exe"));
            {
                let art = res.open_gate().expect("cổng");
                let att = attestation(&res, &mir_dump(art));
                build_exe_profile(art, &exe, true, &att, gt_codegen_llvm::Opt::Dev)
                    .expect("dựng exe");
            }
            let r = run_exe_timeout(&exe, Some(Duration::from_secs(20)));
            let _ = std::fs::remove_file(&exe);
            assert!(
                matches!(r.end, RunEnd::Aborted(_)),
                "{name} {checks:?}: `⊳` sai sau khi `Cell` bị ghi, phải abort, nhận {:?}",
                r.end
            );
        }
    }
}
