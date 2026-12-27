//! FB-E0404SPAN-1: E0404 vì biến cục bộ chết sớm phải gạch chân chỗ MƯỢN, không phải lệnh mà tại đó biến bị huỷ.
mod common;
use common::*;

fn underlined(src: &str) -> Vec<(String, String)> {
    bc(src)
        .bc
        .diagnostics
        .iter()
        .map(|d| {
            let s = d.span;
            (
                d.code.as_str().to_string(),
                src[s.start as usize..s.end as usize].to_string(),
            )
        })
        .collect()
}

#[test]
fn a_local_that_dies_while_borrowed_is_reported_at_the_borrow() {
    let got = underlined(
        "ƒ main() ! ∅ {\n  r ≔ { y ≔ 5; μn ≔ 0; ⟳ n < 3 ↓ 3 - n { n ← n + 1; } &y };\n  x ≔ *r;\n}\n",
    );
    assert_eq!(got, vec![("E0404".to_string(), "&y".to_string())]);
}
