//! Từ 64 thân trở lên, các thân được kiểm song song: lời báo vẫn phải theo đúng thứ tự thân như khi kiểm tuần tự.
mod common;
use common::*;

#[test]
fn diagnostics_of_many_bodies_keep_source_order() {
    let mut src = String::new();
    for i in 0..100 {
        src.push_str(&format!(
            "ƒ f{i}() ! {{mem}} {{\n  μar ≔ Arena::new();\n  μv ≔ Vec::new(&ar);\n  v.push(1u64);\n  ar.reset();\n  v.push(2u64);\n}}\n"
        ));
    }
    let diags = bc(&src).bc.diagnostics;
    let starts: Vec<_> = diags.iter().map(|d| d.span.start).collect();
    assert!(diags.len() > 10, "{}", diags.len());
    assert!(
        diags.iter().all(|d| d.code.as_str() == "E0405"),
        "{diags:?}"
    );
    assert!(starts.windows(2).all(|w| w[0] < w[1]), "{starts:?}");
}
