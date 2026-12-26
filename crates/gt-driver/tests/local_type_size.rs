//! Trần 100 000 nút cho kiểu của MỘT biểu thức: ngay dưới trần xanh, vượt trần đỏ E0312, và không cách nhân đôi nào làm cạn bộ nhớ.
use gt_driver::{Options, check};
use gt_resolve::SourceInput;

fn codes(text: String) -> Vec<String> {
    let inputs = [SourceInput {
        name: "main.gt".to_string(),
        text,
    }];
    let res = check(&inputs, &Options::default()).expect("check");
    res.report
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect()
}

/// `a0 … a_n` với `a_{i+1} = step(a_i)`; số nút của `a_i` là `2^(i+1) - 1` khi `step` là bộ đôi.
fn chain(prelude: &str, n: u32, step: impl Fn(&str) -> String, last: &str) -> String {
    let mut s = format!("{prelude}ƒ main() ! ∅ {{\n  a0 ≔ 1u64;\n");
    for i in 0..n {
        s += &format!("  a{} ≔ {};\n", i + 1, step(&format!("a{i}")));
    }
    s + last + "}\n"
}

#[test]
fn a_local_type_just_under_the_node_cap_is_accepted_and_just_over_is_rejected() {
    let pair = |x: &str| format!("({x}, {x})");
    // 1 + 65535 + 32767 + 1023 = 99 326 nút
    let under = chain("", 15, pair, "  b ≔ (a15, a14, a9);\n");
    assert_eq!(codes(under), Vec::<String>::new());
    // 1 + 65535 + 32767 + 2047 = 100 350 nút
    let over = chain("", 15, pair, "  b ≔ (a15, a14, a10);\n");
    assert_eq!(codes(over), ["E0312"]);
}

#[test]
fn every_way_of_doubling_a_local_type_stops_with_one_error() {
    let dup = "ƒ dup<T: Copy>(x: T) → (T, T) ! ∅ { (x, x) }\n";
    let pair = "▢ P<A, B> { a: A, b: B }\n";
    for text in [
        chain("", 60, |x| format!("({x}, {x})"), ""),
        chain("", 60, |x| format!("(&{x}, &{x})"), ""),
        chain(dup, 60, |x| format!("dup({x})"), ""),
        chain(pair, 60, |x| format!("P {{ a: {x}, b: {x} }}"), ""),
    ] {
        assert_eq!(codes(text.clone()), ["E0312"], "{text}");
    }
}
