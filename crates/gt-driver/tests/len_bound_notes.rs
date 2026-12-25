//! ADR-M8-11: biến `μ` lấy từ `len()` nằm NGOÀI zone vẫn phải giữ được quan hệ với độ dài, không để phép kiểm biên đã chứng minh quay lại.
use gt_driver::{Options, check};
use gt_resolve::SourceInput;

fn codes(others: usize) -> Vec<String> {
    let mut f = String::from("ƒ f(a: &[u64]) → u64 ! ∅ { μs ≔ 0u64; ");
    for j in 0..others {
        f += &format!("μv{j} ≔ 0usize; ");
    }
    f += "μn ≔ a.len(); μi ≔ 0usize; ⎇ i < n { s ← s +% a[i]; } ";
    for j in 0..others {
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
    res.report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect()
}

// quét quanh giới hạn 24: có lúc `n` vào zone mà nguyên tử độ dài thì không, có lúc cả hai đều ngoài
#[test]
fn a_length_bound_near_the_zone_limit_still_proves_the_index() {
    for others in 0..=30 {
        let c = codes(others);
        assert!(!c.iter().any(|c| c == "N0602"), "{others}: {c:?}");
        assert!(!c.iter().any(|c| c.starts_with('E')), "{others}: {c:?}");
    }
}
