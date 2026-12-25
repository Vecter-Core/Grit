//! ADR-M8-06: tìm nhị phân. `mid ≔ lo + (hi − lo) / 2` giữ `lo ≤ mid < hi`; `lo ≠ hi` cùng `lo ≤ hi` cho `lo < hi`.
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

/// vòng `⟳ lo cmp hi ↓ variant { body }` trên kiểu `ty`
fn loop_of(ty: &str, cmp: &str, variant: &str, body: &str) -> String {
    format!(
        "ƒ f(n: {ty}) → {ty} ! ∅ ⊳ n > 0{ty} ⊳ n < 1000{ty} {{ μlo ≔ 0{ty}; μhi ≔ n; ⟳ lo {cmp} hi ↓ {variant} {{ {body} }} lo }}\n\
         ƒ main() ! ∅ {{ }}\n"
    )
}

#[test]
fn half_open_binary_search_is_accepted() {
    for ty in ["u64", "i64", "i32"] {
        let mid = format!("mid ≔ lo + (hi - lo) / 2{ty};");
        for body in [
            format!("{mid} lo ← mid + 1{ty};"),
            format!("{mid} hi ← mid;"),
            format!("{mid} ⎇ mid < 5{ty} {{ lo ← mid + 1{ty}; }} ⇝ {{ hi ← mid; }}"),
        ] {
            let src = loop_of(ty, "<", "hi - lo", &body);
            assert_eq!(codes(&src), Vec::<String>::new(), "{src}");
        }
    }
}

#[test]
fn closed_binary_search_is_accepted() {
    let src = loop_of(
        "i64",
        "<=",
        "hi - lo + 1i64",
        "mid ≔ lo + (hi - lo) / 2i64; ⎇ mid < 5i64 { lo ← mid + 1i64; } ⇝ { hi ← mid - 1i64; }",
    );
    assert_eq!(codes(&src), Vec::<String>::new(), "{src}");
}

#[test]
fn recursive_binary_search_is_accepted() {
    // cả hai chiều viết của `≠`
    for test in ["lo == hi", "hi == lo"] {
        let src = format!(
            "ƒ f(lo: u64, hi: u64, k: u64) → u64 ! ∅ ⊳ lo <= hi ↓ hi - lo {{ \
             ⎇ {test} {{ lo }} ⇝ {{ m ≔ lo + (hi - lo) / 2u64; ⎇ m < k {{ f(m + 1u64, hi, k) }} ⇝ {{ f(lo, m, k) }} }} }}\n\
             ƒ main() ! ∅ {{ }}\n"
        );
        assert_eq!(codes(&src), Vec::<String>::new(), "{src}");
    }
}

#[test]
fn a_midpoint_that_does_not_move_the_bound_is_rejected() {
    // `lo ← mid` đứng yên khi `hi = lo + 1`; `hi ← mid + 1` cũng vậy
    let mid = "mid ≔ lo + (hi - lo) / 2u64;";
    for tail in ["lo ← mid;", "hi ← mid + 1u64;"] {
        let src = loop_of("u64", "<", "hi - lo", &format!("{mid} {tail}"));
        assert_eq!(codes(&src), vec!["E0702".to_string()], "{src}");
    }
    let closed = loop_of(
        "i64",
        "<=",
        "hi - lo + 1i64",
        "mid ≔ lo + (hi - lo) / 2i64; ⎇ mid < 5i64 { lo ← mid; } ⇝ { hi ← mid - 1i64; }",
    );
    assert_eq!(codes(&closed), vec!["E0702".to_string()], "{closed}");
    // làm tròn LÊN: `mid` có thể bằng `hi`
    let up = loop_of(
        "u64",
        "<",
        "hi - lo",
        "mid ≔ lo + (hi - lo + 1u64) / 2u64; hi ← mid;",
    );
    assert_eq!(codes(&up), vec!["E0702".to_string()], "{up}");
}

#[test]
fn not_equal_alone_does_not_order_the_bounds() {
    // `lo ≠ hi` mà không biết `lo ≤ hi` thì không được suy `lo < hi`
    let src = "ƒ f(lo: i64, hi: i64) → i64 ! ∅ ↓ hi - lo { ⎇ lo == hi { lo } ⇝ { f(lo + 1i64, hi) } }\nƒ main() ! ∅ { }\n";
    assert_eq!(codes(src), vec!["E0702".to_string()]);
    let down = "ƒ f(lo: i64, hi: i64) → i64 ! ∅ ↓ lo - hi { ⎇ lo == hi { lo } ⇝ { f(lo - 1i64, hi) } }\nƒ main() ! ∅ { }\n";
    assert_eq!(codes(down), vec!["E0702".to_string()]);
}
