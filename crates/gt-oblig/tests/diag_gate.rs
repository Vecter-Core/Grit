//! Ghi chú hay cảnh báo của MIR không được làm cả tầng nghĩa vụ bị bỏ qua (chỉ lỗi ĐỎ mới chặn).
#[path = "../../gt-types/tests/common/mod.rs"]
mod tc;
use gt_diag::{Code, Diagnostic};
use gt_oblig::driver::analyze_program;
use gt_oblig::prover::ZoneProver;
use gt_span::Span;

#[test]
fn a_note_or_warning_from_mir_does_not_skip_obligations() {
    let t = tc::run(&[(
        "main.gt",
        "ƒ add(a: u32, b: u32) → u32 ! ∅ { a + b }\nƒ main() ! ∅ { }\n",
    )]);
    let mut m = gt_mir::lower_program(&t);
    for code in ["N0601", "S101"] {
        m.report.diagnostics = vec![Diagnostic::new(
            Code::parse_or_internal(code),
            "main.gt",
            Span::new(0, 0),
            "chèn để thử cổng",
        )];
        let o = analyze_program(&t, &m, &mut ZoneProver::new(24));
        assert!(!o.bodies.is_empty(), "nghĩa vụ bị bỏ qua vì {code}");
    }
}
