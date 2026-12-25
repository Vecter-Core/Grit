//! ADR-M8-11: biến `μ` lấy từ `len()` nằm NGOÀI zone vẫn phải giữ được quan hệ với độ dài, không để phép kiểm biên đã chứng minh quay lại.
use gt_driver::{Options, check};
use gt_resolve::SourceInput;

#[test]
fn a_length_bound_outside_the_zone_still_proves_the_index() {
    let mut f = String::from("ƒ f(a: &[u64]) → u64 ! ∅ { μs ≔ 0u64; ");
    for j in 0..30 {
        f += &format!("μv{j} ≔ 0usize; ");
    }
    f += "μn ≔ a.len(); μi ≔ 0usize; ⎇ i < n { s ← s +% a[i]; } ";
    for j in 0..30 {
        f += &format!("v{j} ← v{j} +% 1usize; ");
    }
    f += "s }\nƒ main() ! ∅ { }\n";
    let res = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: f,
        }],
        &Options::default(),
    )
    .expect("đầu vào hợp lệ");
    let codes: Vec<&str> = res
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str())
        .collect();
    assert!(!codes.contains(&"N0602"), "{codes:?}");
    assert!(!codes.iter().any(|c| c.starts_with('E')), "{codes:?}");
}
