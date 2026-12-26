//! Một ghi chú (`N…`) hay cảnh báo (`S…`) ở tầng trước KHÔNG được làm MIR hoặc borrowck bị bỏ qua: chỉ lỗi ĐỎ mới chặn.
mod common;
use common::*;
use gt_diag::{Code, Diagnostic, Report};
use gt_span::Span;

const USE_AFTER_MOVE: &str = "▢ S { v: u32 }\nƒ take(s: S) → u32 ! ∅ { s.v }\nƒ f() → u32 ! ∅ { s ≔ S { v: 1u32 }; a ≔ take(s); b ≔ take(s); a }\nƒ main() ! ∅ { }\n";

fn push(report: &mut Report, code: &str) {
    let d = Diagnostic::new(
        Code::parse_or_internal(code),
        "main.gt",
        Span::new(0, 0),
        "chèn để thử cổng",
    );
    report.diagnostics.push(d);
}

/// Chạy như `pipeline` nhưng chèn `code` vào báo cáo của tầng kiểu (`in_types`) hoặc của MIR.
fn borrow_codes(code: &str, in_types: bool) -> Vec<String> {
    let mut t = run(&[("main.gt", USE_AFTER_MOVE)]);
    assert!(t.report.diagnostics.is_empty(), "M4 báo: {:?}", show(&t));
    if in_types {
        push(&mut t.report, code);
    }
    let mut m = gt_mir::lower_program(&t);
    assert!(!m.bodies.is_empty(), "MIR bị bỏ qua vì {code}");
    let _ = gt_dataflow::elaborate_program(&t, &mut m);
    if !in_types {
        push(&mut m.report, code);
    }
    let bc = gt_borrowck::check_program(&t, &m);
    bc.diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect()
}

#[test]
fn a_note_or_warning_from_types_does_not_skip_borrowck() {
    for code in ["N0601", "S101"] {
        assert_eq!(borrow_codes(code, true), ["E0401"], "{code}");
    }
}

#[test]
fn a_note_or_warning_from_mir_does_not_skip_borrowck() {
    for code in ["N0601", "S101"] {
        assert_eq!(borrow_codes(code, false), ["E0401"], "{code}");
    }
}
