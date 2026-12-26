//! `□` phụ thuộc nhau: thông dịch từng tính lại hằng ở MỖI lần dùng, nên chuỗi `C(i+1) = C(i) + C(i)` tốn 2^n và chương trình check xanh, LLVM chạy
//! xong, lại hết nhiên liệu ở thông dịch (mã 71).
use gt_driver::runner::run_main;
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;

#[test]
fn a_chain_of_constants_that_each_use_the_previous_one_twice_runs() {
    let mut text = String::from("□ C0: u64 ≔ 1u64;\n");
    for i in 0..40 {
        text += &format!("□ C{}: u64 ≔ C{i} +% C{i};\n", i + 1);
    }
    text += "ƒ main() → u64 ! ∅ { C40 }\n";
    let inputs = [SourceInput {
        name: "main.gt".to_string(),
        text,
    }];
    let mut res = check(&inputs, &Options::default()).expect("check");
    assert!(res.verdict.allows_output(), "{:?}", res.report);
    let out = run_main(res.take_gated().expect("sản phẩm"));
    assert_eq!(out.end, RunEnd::Normal, "{out:?}");
    assert_eq!(
        out.value.as_deref(),
        Some("Int(1099511627776, U64)"),
        "{out:?}"
    );
}
