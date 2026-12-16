//! R8 §12 (nhánh nghiên cứu, 2026-12-16): biến thể `↓` (viết tay hay suy ra) dùng local BẤT BIẾN sao chép từ TRƯỜNG.
//! Trước bản sửa: local `dp ≔ p.0` mang định nghĩa `dp = p.0` nên điều kiện vòng được viết theo biến trường `p.0`, vốn không có chỗ
//! trong zone, còn biến bóng chụp `dp` ⇒ mất quan hệ ⇒ E0702/E0701 OAN (KNOWN_LIMITATIONS 2026-12-03). Sau bản sửa: vòng đúng qua,
//! vòng sai vẫn bị bác đúng mã.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;
use std::sync::Mutex;

/// cờ R8 §12 là biến toàn cục: các test trong tệp này chạy tuần tự qua khoá
static LOCK: Mutex<()> = Mutex::new(());

fn codes(src: &str) -> Vec<String> {
    codes_with(src, true)
}

fn codes_with(src: &str, fix: bool) -> Vec<String> {
    let _g = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    gt_oblig::analysis::set_field_copy_variant_fix(fix);
    let (t, m) = common::mir(src);
    assert!(
        m.report.diagnostics.is_empty(),
        "{:?}\n{src}",
        common::mir_codes(&m)
    );
    let info = build_prog_info(&t, &m);
    let o = check_termination(&t, &m, &info, &mut ZoneProver::new(24));
    let mut v: Vec<String> = o
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect();
    v.sort();
    gt_oblig::analysis::set_field_copy_variant_fix(false);
    v
}

fn f(init: &str, lp: &str) -> String {
    format!("ƒ f(p: (usize, usize)) → usize ! ∅ {{\n  {init}\n  μk ≔ 0usize;\n  {lp}\n  k\n}}\n")
}

#[test]
fn loops_over_a_local_copied_from_a_field_are_accepted() {
    let step = "{ k ← k + 1usize; }";
    for init in [
        "dp ≔ p.0;",
        "dp ≔ p.0 + 0usize;",
        "q ≔ p.0; dp ≔ q;",
        "dp: usize ≔ p.0;",
        "μdp ≔ p.0;",
    ] {
        for lp in [
            format!("⟳ k < dp ↓ dp - k {step}"),
            format!("⟳ k < dp {step}"),
        ] {
            let src = f(init, &lp);
            assert_eq!(codes(&src), Vec::<String>::new(), "\n{src}");
        }
    }
    // qua tham chiếu tới struct
    let src = "▢ A { dp: usize, x: usize }\nƒ g(a: &A) → usize ! ∅ {\n  dp ≔ a.dp;\n  μk ≔ 0usize;\n  ⟳ k < dp ↓ dp - k { k ← k + 1usize; }\n  k\n}\n";
    assert_eq!(codes(src), Vec::<String>::new(), "\n{src}");
}

#[test]
fn wrong_loops_over_a_field_copy_are_still_rejected() {
    // vòng đứng yên
    assert_eq!(codes(&f("dp ≔ p.0;", "⟳ k < dp { }")), ["E0701"]);
    assert_eq!(codes(&f("dp ≔ p.0;", "⟳ k < dp ↓ dp - k { }")), ["E0702"]);
    // biến thể không bị chặn dưới: điều kiện dùng p.1, biến thể dùng dp
    assert_eq!(
        codes(&f("dp ≔ p.0;", "⟳ k < p.1 ↓ dp - k { k ← k + 1usize; }")),
        ["E0702"]
    );
    // biến thể tăng
    assert_eq!(
        codes(&f("dp ≔ p.0;", "⟳ k < dp ↓ k { k ← k + 1usize; }")),
        ["E0702"]
    );
}

#[test]
fn without_the_fix_the_known_imprecision_is_unchanged() {
    // mặc định (cờ tắt) = hành vi của main: mẫu tests/fail/E0702_variant_local_copied_from_field_known_imprecision.gt vẫn E0702
    let step = "{ k ← k + 1usize; }";
    assert_eq!(
        codes_with(&f("dp ≔ p.0;", &format!("⟳ k < dp ↓ dp - k {step}")), false),
        ["E0702"]
    );
    assert_eq!(
        codes_with(&f("dp ≔ p.0;", &format!("⟳ k < dp {step}")), false),
        ["E0701"]
    );
}
