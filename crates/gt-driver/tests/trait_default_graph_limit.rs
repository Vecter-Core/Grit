//! Cận số nút của đồ thị instance không đếm instance gieo từ thân mặc định (ADR-P2-19). Tệp riêng vì dùng chốt toàn cục.
use gt_driver::{Options, check};
use gt_resolve::SourceInput;

fn errors(src: &str) -> Vec<String> {
    let opts = Options {
        edition: 2,
        ..Options::default()
    };
    check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &opts,
    )
    .expect("đầu vào hợp lệ")
    .report
    .diagnostics
    .iter()
    .map(|d| d.code.as_str().to_string())
    .filter(|c| c.starts_with('E'))
    .collect()
}

#[test]
fn inherited_defaults_do_not_push_the_program_over_the_graph_limit() {
    // đệ quy theo cấu trúc kiểu: đồ thị instance không có chu trình, đồ thị bảo thủ thì có
    let generic = "⊏ A { ƒ a(&self) → u64 ! ∅; }\n▢ S { }\n▢ W<T> { i: T }\n⊐ A for S { ƒ a(&self) → u64 ! ∅ { 1u64 } }\n⊐<T: A> A for W<T> { ƒ a(&self) → u64 ! ∅ { self.i.a() } }\nƒ main() → u64 ! ∅ { W { i: S { } }.a() }\n";
    // 4 impl × 4 thân mặc định = 16 instance gieo
    let mut defaults = String::from("⊏ D {");
    for j in 0..4 {
        defaults += &format!(" ƒ m{j}(&self) → u64 ! ∅ {{ 1u64 }}");
    }
    defaults += " }\n";
    for i in 0..4 {
        defaults += &format!("▢ H{i} {{ }}\n⊐ D for H{i} {{ }}\n");
    }
    let src = format!("{generic}{defaults}");
    gt_term::set_graph_limit_for_test(10);
    let got = errors(&src);
    // cận vẫn còn tác dụng với instance không gieo
    gt_term::set_graph_limit_for_test(2);
    let below = errors(&src);
    // một instance gieo nới cận đúng MỘT: cận nhỏ nhất dựng được đồ thị không đổi khi thêm một thân mặc định được thừa kế
    let templates = format!(
        "{generic}ƒ u1<X>(x: &X) → u64 ! ∅ {{ 1u64 }}\nƒ u2<X>(x: &X) → u64 ! ∅ {{ 1u64 }}\n"
    );
    let smallest = |src: &str| {
        (1..40).find(|n| {
            gt_term::set_graph_limit_for_test(*n);
            errors(src).is_empty()
        })
    };
    let plain = smallest(&templates);
    let one_seed = smallest(&format!(
        "{templates}⊏ D {{ ƒ m(&self) → u64 ! ∅ {{ 1u64 }} }}\n▢ H {{ }}\n⊐ D for H {{ }}\n"
    ));
    gt_term::set_graph_limit_for_test(0);
    assert_eq!(got, Vec::<String>::new());
    assert_eq!(below, ["E0703"]);
    assert!(plain.is_some());
    assert_eq!(one_seed, plain);
}
