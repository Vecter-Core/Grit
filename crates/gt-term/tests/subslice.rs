//! ADR-M8-07: độ dài lát con. `&s[a..b]` dài `b − a`, nên đệ quy trên `&s[1..]` giảm độ dài.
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

/// `ƒ f(s: &[u32], k: usize) → u64 ↓ s.len() { body }`
fn rec(body: &str) -> String {
    format!(
        "ƒ f(s: &[u32], k: usize) → u64 ! ∅ ↓ s.len() {{ {body} }}\n\
         ƒ main() ! ∅ {{ }}\n"
    )
}

/// đệ quy có điều kiện dừng `s.len() < low`
fn guarded(low: &str, call: &str) -> String {
    rec(&format!("⎇ s.len() < {low}usize {{ 0u64 }} ⇝ {{ {call} }}"))
}

fn assert_accepted(src: &str) {
    assert_eq!(codes(src), Vec::<String>::new(), "{src}");
}

#[test]
fn recursion_on_the_tail_is_accepted() {
    for call in [
        "f(&s[1usize..], k)",
        "r ≔ &s[1usize..]; f(r, k)",
        "r ≔ &s[1usize..]; q ≔ &*r; f(q, k)",
        "r ≔ &s[1usize..]; q ≔ r; f(q, k)",
        "f(&s[..s.len() - 1usize], k)",
        "f(&s[1usize..=s.len() - 1usize], k)",
    ] {
        assert_accepted(&guarded("1", call));
    }
}

#[test]
fn recursion_on_both_halves_is_accepted() {
    assert_accepted(&guarded(
        "2",
        "m ≔ s.len() / 2usize; f(&s[..m], k) +% f(&s[m..], k)",
    ));
}

#[test]
fn a_loop_that_shortens_a_slice_is_accepted() {
    assert_accepted(&rec(
        "μt ≔ &s[0usize..]; ⟳ t.len() > 0usize ↓ t.len() { t ← &t[1usize..]; } 0u64",
    ));
}

#[test]
fn a_subslice_that_may_not_be_shorter_is_rejected() {
    for (low, call) in [
        ("1", "f(&s[0usize..], k)"),
        ("1", "f(&s[..s.len()], k)"),
        ("1", "f(&*s, k)"),
        ("1", "⎇ k <= s.len() { f(&s[k..], k) } ⇝ { 0u64 }"),
        // độ dài 1 cho m = 0, `&s[m..]` không ngắn đi
        ("1", "m ≔ s.len() / 2usize; f(&s[..m], k) +% f(&s[m..], k)"),
        // lát con rồi gán lại bằng lát gốc: độ dài cũ phải bị quên
        ("1", "μt ≔ &s[1usize..]; t ← s; f(t, k)"),
    ] {
        let src = guarded(low, call);
        assert_eq!(codes(&src), ["E0702"], "{src}");
    }
    // phần tử đọc từ một lát của các lát: độ dài của nó KHÔNG phải độ dài lát ngoài (3)
    let src = "ƒ f(s: &[u32], v: &[&[u32]]) → u64 ! ∅ ↓ s.len() { ⎇ s.len() < 4usize { 0u64 } ⇝ { \
               ⎇ v.len() == 3usize { t ≔ v[0usize]; f(t, v) } ⇝ { 0u64 } } }\nƒ main() ! ∅ { }\n";
    assert_eq!(codes(src), ["E0702"], "{src}");
    let src = rec("μt ≔ &s[0usize..]; ⟳ t.len() > 0usize ↓ t.len() { t ← &t[0usize..]; } 0u64");
    assert_eq!(codes(&src), ["E0702"], "{src}");
}
