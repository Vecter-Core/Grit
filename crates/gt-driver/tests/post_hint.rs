//! FB-E0902POST-1: E0902 của hậu điều kiện hiện ở điểm trả về, nên phải chỉ ra `⊲` nào gây ra.
use gt_driver::{Options, check};
use gt_resolve::SourceInput;

#[test]
fn a_rejected_postcondition_points_at_every_clause_from_the_return_point() {
    let src = "▢ A { n: u32 }\nƒ f(a: &!A, m: u32) → u32 ! ∅ ⊲ result > 0u32 ⊲ result ≠ 3u32 {\n  a.n ← m;\n  m\n}\nƒ main() ! ∅ { }\n";
    let out = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &Options::default(),
    )
    .expect("đầu vào hợp lệ");
    let d = out
        .report
        .diagnostics
        .iter()
        .find(|d| d.code.as_str() == "E0902")
        .expect("E0902");
    let clauses: Vec<&str> = d
        .labels
        .iter()
        .map(|l| &src[l.span.start as usize..l.span.end as usize])
        .collect();
    assert_eq!(clauses, ["result > 0u32", "result ≠ 3u32"], "{d:?}");
    assert!(d.notes.iter().any(|n| n.contains("điểm trả về")), "{d:?}");
}
