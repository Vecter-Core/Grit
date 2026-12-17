//! R9 §5 (nghiên cứu, cờ `gt_oblig::analysis::set_goal_fold`, MẶC ĐỊNH TẮT): tiền điều kiện `a ∧ b ∧ c ∧ d` hạ qua `∧` ngắn mạch thành
//! `(¬a ∧ false) ∨ (a ∧ ¬b ∧ false) ∨ ...`; phủ định của mục tiêu đó có 2·3·4·4 = 96 ca DNF, vượt `MAX_CASES` = 64 của kernel, nên kernel
//! không dịch được và nghĩa vụ bị hạ thành N0901 dù lính gác ngay trước lời gọi suy ra được nó. Gấp hằng logic (`Prop::folded`) đưa mục tiêu
//! về `a ∧ b ∧ c ∧ d` (4 ca). Đối chứng: lời gọi không có lính gác vẫn giữ N0901; hằng vi phạm vẫn báo E0901.
//! Một `#[test]` duy nhất vì cờ là biến tĩnh dùng chung trong tiến trình.
use gt_driver::{Options, check};
use gt_oblig::driver::Checks;
use gt_resolve::SourceInput;

fn codes(src: &str, on: bool) -> Vec<String> {
    gt_oblig::analysis::set_goal_fold(on);
    let opts = Options {
        checks: Checks::Proven,
        ..Options::default()
    };
    let res = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &opts,
    );
    gt_oblig::analysis::set_goal_fold(false);
    res.expect("đầu vào hợp lệ")
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect()
}

fn n(v: &[String], c: &str) -> usize {
    v.iter().filter(|x| x.as_str() == c).count()
}

const G: &str = "ƒ g(a: usize, b: usize, c: usize, d: usize) → usize ! ∅ ⊳ a <= b ∧ b <= c ∧ c <= d ∧ a <= d { d - a }\n";

#[test]
fn four_conjunct_precondition_proved_only_when_folded() {
    // (1) lính gác suy ra cả bốn vế
    let guarded = format!(
        "{G}ƒ main() → usize ! ∅ {{ 0usize }}
ƒ f(a: usize, b: usize, c: usize, d: usize) → usize ! ∅ {{
  ⎇ a <= b ∧ b <= c ∧ c <= d {{ g(a, b, c, d) }} ⇝ {{ 0usize }}
}}
"
    );
    let (off, on) = (codes(&guarded, false), codes(&guarded, true));
    assert_eq!(n(&off, "N0901"), 1, "đối chứng tắt cờ: {off:?}");
    assert_eq!(n(&on, "N0901"), 0, "bật cờ: {on:?}");

    // (2) đối chứng: không lính gác ⇒ vẫn kiểm lúc chạy
    let bare = format!(
        "{G}ƒ main() → usize ! ∅ {{ 0usize }}
ƒ f(a: usize, b: usize, c: usize, d: usize) → usize ! ∅ {{ g(a, b, c, d) }}
"
    );
    let on = codes(&bare, true);
    assert_eq!(n(&on, "N0901"), 1, "không lính gác: {on:?}");

    // (3) đối chứng: hằng vi phạm vế thứ ba ⇒ luôn sai
    let bad = format!("{G}ƒ main() → usize ! ∅ {{ g(1usize, 2usize, 5usize, 3usize) }}\n");
    let on = codes(&bad, true);
    assert_eq!(n(&on, "E0901"), 1, "hằng vi phạm: {on:?}");
}
