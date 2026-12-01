//! V3-26 (Gemini V3): thông dịch MIR vứt `generics` của `V::Fn` ⇒ gọi hàm generic qua BIẾN HÀM mất môi trường kiểu: ICE "drop glue của kiểu chưa cụ thể"
//! (exit 2) trong khi LLVM chạy bình thường, và bỏ qua `Wipe` của `Secret` trên tham số kiểu `T`.
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;

fn run_interp(src: &str) -> (RunEnd, Option<String>, u64) {
    let mut res = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &Options::default(),
    )
    .expect("check");
    assert!(
        res.verdict.allows_output(),
        "cổng không xanh: {:?}",
        res.report.diagnostics
    );
    let art = res.take_gated().expect("cổng mở");
    let (r, stats) = gt_driver::runner::run_main_stats(art, 10_000_000);
    (r.end, r.value, stats.secret_wipes)
}

#[test]
fn generic_function_called_through_a_function_value_keeps_its_type_environment() {
    // `eat<T>` nhận Secret<u64> qua biến hàm: drop glue của `x: T` phải cụ thể hoá thành Secret ⇒ đúng một lần xoá
    let (end, v, wipes) = run_interp(
        "ƒ eat<T>(x: T) ! ∅ { }\nƒ main() → u32 ! ∅ {\n  g: ƒ(Secret<u64>) ! ∅ ≔ eat;\n  g(Secret::new(5u64));\n  0u32\n}\n",
    );
    assert_eq!(end, RunEnd::Normal, "{v:?}");
    // đối chiếu: cùng chương trình với hàm KHÔNG generic gọi trực tiếp (số lần xoá không phụ thuộc generic/giá-trị-hàm)
    let (end2, _, wipes2) = run_interp(
        "ƒ eat(x: Secret<u64>) ! ∅ { }\nƒ main() → u32 ! ∅ {\n  eat(Secret::new(5u64));\n  0u32\n}\n",
    );
    assert_eq!(end2, RunEnd::Normal);
    assert!(wipes2 >= 1);
    assert_eq!(
        wipes, wipes2,
        "Secret qua tham số kiểu T phải bị xoá như hàm không generic"
    );
}
