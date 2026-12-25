//! ADR-M8-11: `μhi ≔ a.len()` không được cho `hi` một định nghĩa "bằng độ dài": `hi` còn được gán lại, sự kiện phải nói về `hi`.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_kernel::CertifiedProver;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

fn codes(src: &str) -> Vec<String> {
    let (t, m) = common::mir(src);
    assert!(
        m.report.diagnostics.is_empty(),
        "{:?}\n{src}",
        common::mir_codes(&m)
    );
    let info = build_prog_info(&t, &m);
    // cùng bộ chứng minh với gritc: zone tìm, kernel quyết định
    let mut prover = CertifiedProver::new(ZoneProver::new(24));
    prover.require_kernel = true;
    let o = check_termination(&t, &m, &info, &mut prover);
    let mut v: Vec<String> = o
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect();
    v.sort();
    v.dedup();
    v
}

fn program(f: &str) -> String {
    format!("{f}\nƒ main() ! ∅ {{ }}\n")
}

#[test]
fn a_bound_initialised_from_a_length_keeps_facts_about_itself() {
    let body = "mid ≔ lo + (hi - lo) / 2usize;";
    let step = "⎇ a[mid] < k { lo ← mid + 1usize; } ⇝ { hi ← mid; }";
    for f in [
        // tìm nhị phân có trả sớm
        format!(
            "ƒ f(a: &[u64], k: u64) → Option<usize> ! ∅ {{ μlo ≔ 0usize; μhi ≔ a.len(); ⟳ lo < hi {{ {body} ⎇ a[mid] == k {{ ⏎ Some(mid); }} {step} }} None }}"
        ),
        format!(
            "ƒ f(a: &[u64], k: u64) → u64 ! ∅ {{ μlo ≔ 0usize; μhi ≔ a.len(); ⟳ lo < hi ↓ hi - lo {{ {body} ⎇ k == 0u64 {{ }} {step} }} 0u64 }}"
        ),
        format!(
            "ƒ f(a: &[u64], k: u64) → u64 ! ∅ {{ μlo ≔ 0usize; μhi ≔ a.len(); ⟳ lo < hi {{ {body} {step} ⎇ k == 0u64 {{ ⊠; }} }} 0u64 }}"
        ),
    ] {
        assert_eq!(codes(&program(&f)), Vec::<String>::new(), "{f}");
    }
}

#[test]
fn a_length_bound_does_not_accept_a_search_that_may_stall() {
    for f in [
        "ƒ f(a: &[u64], k: u64) → u64 ! ∅ { μlo ≔ 0usize; μhi ≔ a.len(); ⟳ lo < hi { mid ≔ lo + (hi - lo) / 2usize; ⎇ k == 0u64 { } ⎇ a[mid] < k { lo ← mid; } ⇝ { hi ← mid; } } 0u64 }",
        "ƒ f(a: &[u64], k: u64) → u64 ! ∅ { μlo ≔ 0usize; μhi ≔ a.len(); ⟳ lo < hi { hi ← a.len(); ⎇ k == 0u64 { lo ← lo + 1usize; } } 0u64 }",
    ] {
        assert!(!codes(&program(f)).is_empty(), "nhận nhầm: {f}");
    }
}
