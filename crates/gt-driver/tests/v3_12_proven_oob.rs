//! V3-12 (f07c, Gemini V3 §4.12e) dưới `--checks=proven`: sau `*p ← empty` (ghi qua `&!s`) sự kiện độ dài cũ `s.len() > 0` KHÔNG còn đúng,
//! nên chốt biên của `s[0]` không được chứng minh/xoá; trước sửa (`b696d7a`/`e34de76`) `--checks=proven` xoá chốt ⇒ đọc OOB, thoát 0.
//! Test động: cả `--checks=all` lẫn `--checks=proven` phải xanh và chương trình PHẢI abort (không đọc ngoài biên).
#![cfg(feature = "llvm")]
use gt_driver::native::{build_exe_profile, run_exe_timeout};
use gt_driver::pipeline::{attestation, mir_dump};
use gt_driver::{Options, RunEnd, check};
use gt_oblig::driver::Checks;
use gt_resolve::SourceInput;
use std::time::Duration;

const F07C: &str = "\
ƒ boom<'a>(μs: &'a [u64], empty: &'a [u64]) → u64 ! ∅ {
  ⎇ s.len() > 0usize {
    p ≔ &!s;
    *p ← empty;
    ⏎ s[0usize];
  };
  0u64
}
ƒ main() → u64 ! ∅ {
  a ≔ [1u64, 2u64];
  b ≔ [0u64; 0];
  boom(&a, &b)
}
";

#[test]
fn slice_length_fact_is_dropped_after_write_through_unique_borrow_under_proven() {
    for checks in [Checks::All, Checks::Proven] {
        let res = check(
            &[SourceInput {
                name: "main.gt".to_string(),
                text: F07C.to_string(),
            }],
            &Options {
                checks,
                ..Options::default()
            },
        )
        .expect("check");
        assert!(res.verdict.allows_output(), "{checks:?}: phải xanh/vàng");
        let dir = std::env::temp_dir().join(format!("gt-f07c-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tạo");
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
            "{checks:?}: `s[0]` trên lát rỗng phải abort (index_out_of_bounds), nhận {:?}",
            r.end
        );
    }
}
