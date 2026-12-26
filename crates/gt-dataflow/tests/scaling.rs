//! FB-QUAD-2: những việc không được lặp lại theo số hàm. Đếm số lần làm (không đo đồng hồ).
use gt_resolve::{Prelude, SourceInput};

const PRELUDE: &str = include_str!("../../../lib/core/prelude.gt");

fn glue_builds(functions: usize) -> u64 {
    let mut src = String::from(
        "▢ D { a: u64 }\n⊐ Drop for D { ƒ drop(&!self) ! ∅ { } }\n▢ W { x: D, y: D }\n",
    );
    for i in 0..functions {
        src.push_str(&format!("ƒ g{i}(w: W) ! ∅ {{ }}\n"));
    }
    let prelude = Prelude::from_source(PRELUDE).expect("prelude");
    let input = SourceInput {
        name: "main.gt".to_string(),
        text: src,
    };
    let t = gt_types::check_program(&[input], &prelude).expect("đầu vào");
    assert!(t.report.diagnostics.is_empty());
    let mut m = gt_mir::lower_program(&t);
    let before = gt_types::glue_builds_for_test();
    assert!(
        gt_dataflow::elaborate_program(&t, &mut m)
            .diagnostics
            .is_empty()
    );
    gt_types::glue_builds_for_test() - before
}

/// `drop_glue` dựng nguyên cây glue: 100 hàm cùng drop một kiểu không được dựng 100 lần (trước đây 500 hàm × kiểu rộng mất 6 s).
#[test]
fn drop_glue_of_one_type_is_not_rebuilt_for_every_function_fb_quad_2() {
    let few = glue_builds(2);
    assert!(few > 0, "chương trình thử phải có drop");
    assert_eq!(glue_builds(100), few);
}
