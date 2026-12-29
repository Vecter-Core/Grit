//! FB-CONSTEXP-1: hằng tuple/mảng/struct dựng từ hằng khác phải thành giá trị viết thẳng, nếu không backend LLVM gọi lại cả chuỗi ở mỗi lần
//! dùng (2^n).
mod common;
use common::*;
use gt_mir::{BodyKind, validate::validate};

fn chain(ty: &str, first: &str, step: fn(usize) -> String) -> String {
    let mut s = format!("▢ P {{ x: u32, y: bool }}\n□ C0: {ty} ≔ {first};\n");
    for i in 1..40 {
        s += &format!("□ C{i}: {ty} ≔ {};\n", step(i - 1));
    }
    s + "ƒ main() ! ∅ { z ≔ C39; }"
}

fn mentions_a_constant(src: &str, key: &str) -> bool {
    mir_ok(src, key).contains("item ")
}

#[test]
fn chains_of_aggregate_constants_become_literals() {
    let cases = [
        chain("(u32, u32)", "(1u32, 0u32)", |p| {
            format!("(C{p}.0, C{p}.1)")
        }),
        chain("[u32; 2]", "[1u32, 0u32]", |p| {
            format!("[C{p}[0usize], C{p}[1usize]]")
        }),
        chain("P", "P { x: 1u32, y: true }", |p| {
            format!("P {{ x: C{p}.x, y: C{p}.y }}")
        }),
        chain(
            "((u32, u32), Option<u32>)",
            "((1u32, 2u32), Option::Some(3u32))",
            |p| format!("((C{p}.0.1, C{p}.0.0), C{p}.1)"),
        ),
    ];
    for src in &cases {
        let (t, m) = mir(src);
        assert!(
            m.report.diagnostics.is_empty(),
            "{:?}\n{src}",
            mir_codes(&m)
        );
        for b in m.bodies.iter().filter(|b| b.kind == BodyKind::Const) {
            assert!(validate(b, &t.db).is_ok(), "{:?}", validate(b, &t.db));
            assert!(
                !text(&t, &m, &b.key).contains("item "),
                "{}",
                text(&t, &m, &b.key)
            );
        }
    }
}

/// Thân có biến người dùng hay rẽ nhánh giữ nguyên, để các bộ kiểm vẫn soi đúng thứ người dùng viết.
#[test]
fn bodies_with_locals_or_branches_are_left_alone() {
    let head = "□ A: (u32, u32) ≔ (1u32, 2u32);\n";
    let local =
        format!("{head}□ B: (u32, u32) ≔ {{ t ≔ A.0; (t, t) }};\nƒ main() ! ∅ {{ z ≔ B; }}");
    let branch = format!(
        "{head}□ B: (u32, u32) ≔ ⎇ A.0 == 1u32 {{ A }} ⇝ {{ (0u32, 0u32) }};\nƒ main() ! ∅ {{ z ≔ B; }}"
    );
    // chuyển một phần tử không Copy ra khỏi chỉ số: bộ kiểm mượn phải còn thấy để báo E0407
    let moved = "▢ P { x: u8 }\n□ A: [P; 1] ≔ [P { x: 1u8 }];\n□ B: P ≔ A[0usize];\nƒ main() ! ∅ { z ≔ B; }".to_string();
    for src in [local, branch, moved] {
        assert!(mentions_a_constant(&src, "main::B"), "{src}");
    }
}
