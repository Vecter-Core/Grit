//! M8 nhiều luồng phải cho đúng kết quả của bản tuần tự: cùng chẩn đoán, cùng thứ tự, cùng báo cáo từng thân.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_oblig::driver::build_prog_info;
use gt_oblig::ir::Prover;
use gt_oblig::prover::ZoneProver;
use gt_term::{TermOutput, check_termination, check_termination_with};

/// Đủ thân để đi đường song song; trộn vòng đúng, vòng sai, đệ quy đúng, đệ quy sai, đệ quy tương hỗ và hàm không có gì để kiểm.
fn program() -> String {
    let mut s = String::new();
    for i in 0..40 {
        let step = if i % 3 == 0 { "0u32" } else { "1u32" };
        s.push_str(&format!(
            "ƒ w{i}(n: u32) → u32 ! ∅ {{ μi ≔ 0u32; ⟳ i < n ↓ n - i {{ i ← i + {step}; }} i }}\n"
        ));
        let arg = if i % 4 == 0 { "n" } else { "n - 1u32" };
        s.push_str(&format!(
            "ƒ r{i}(n: u32) → u32 ! ∅ ↓ n {{ ⎇ n == 0u32 {{ 0u32 }} ⇝ {{ r{i}({arg}) }} }}\n"
        ));
        let back = if i % 5 == 0 { "n" } else { "n - 1u32" };
        s.push_str(&format!(
            "ƒ a{i}(n: u32) → u32 ! ∅ ↓ n {{ ⎇ n == 0u32 {{ 0u32 }} ⇝ {{ b{i}({back}) }} }}\n\
             ƒ b{i}(n: u32) → u32 ! ∅ ↓ n {{ ⎇ n == 0u32 {{ 0u32 }} ⇝ {{ a{i}(n) }} }}\n\
             ƒ p{i}(n: u32) → u32 ! ∅ {{ n }}\n"
        ));
    }
    s
}

fn shown(o: &TermOutput) -> String {
    format!(
        "{:?}\n{:?}\n{:?}\n{} {}",
        o.report, o.per_body, o.e0701_sites, o.loops_checked, o.loops_proved
    )
}

#[test]
fn parallel_termination_check_matches_the_sequential_one() {
    let (t, m) = common::mir(&program());
    let info = build_prog_info(&t, &m);
    let seq = check_termination(&t, &m, &info, &mut ZoneProver::new(24));
    let make = || -> Box<dyn Prover + Send> { Box::new(ZoneProver::new(24)) };
    let want = shown(&seq);
    assert!(want.contains("E0702"), "cần có ca bị bác");
    for _ in 0..5 {
        let par = check_termination_with(&t, &m, &info, &mut ZoneProver::new(24), Some(&make));
        assert_eq!(shown(&par), want);
    }
}
