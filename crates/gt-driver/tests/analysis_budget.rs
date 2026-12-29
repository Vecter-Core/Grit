//! Hàm lớn tới mức bộ phân tích hết ngân sách bước: ghi chú N0605, và lỗi dừng kéo theo phải nói rõ nguyên nhân.
use gt_driver::{Options, check};
use gt_resolve::SourceInput;
use std::fmt::Write;

fn messages(ifs: u32) -> Vec<(String, String)> {
    let mut src =
        String::from("ƒ f(n: u32) → u32 ! {div} {\n μs ≔ 0u32;\n μi ≔ 0u32;\n ⟳ i < n {\n");
    for j in 1..=ifs {
        let _ = writeln!(src, "  ⎇ s < {j}u32 {{ s ← s +% 1u32; }}");
    }
    src.push_str("  i ← i + 1u32;\n }\n s\n}\nƒ main() ! ∅ { }\n");
    check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src,
        }],
        &Options::default(),
    )
    .expect("đầu vào hợp lệ")
    .report
    .diagnostics
    .iter()
    .map(|d| (d.code.as_str().to_string(), d.message.clone()))
    .collect()
}

#[test]
fn a_function_too_large_to_analyze_says_so_on_the_termination_error() {
    let small = messages(20);
    assert!(
        small
            .iter()
            .all(|(c, _)| !c.starts_with('E') && c != "N0605"),
        "{small:?}"
    );
    let big = messages(450);
    assert!(
        big.iter()
            .any(|(c, m)| c == "N0605" && m.contains("hết ngân sách")),
        "{big:?}"
    );
    let e: Vec<&String> = big
        .iter()
        .filter(|(c, _)| c == "E0701")
        .map(|(_, m)| m)
        .collect();
    assert_eq!(e.len(), 1, "{big:?}");
    assert!(e[0].contains("tách thành hàm nhỏ hơn"), "{}", e[0]);
}
