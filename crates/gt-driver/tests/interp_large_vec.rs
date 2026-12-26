//! Đọc một phần tử `Vec` từng sao chép CẢ mảng (và `push`, `len` cũng vậy), nên vòng lặp n phần tử tốn n²: check xanh, LLVM chạy tức thì,
//! thông dịch chạy hàng phút với n = 60 000.
use gt_driver::runner::run_main;
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;
use std::time::{Duration, Instant};

#[test]
fn filling_and_reading_a_long_vec_takes_time_linear_in_its_length() {
    let text = "ƒ main() → u64 ! {mem} {\n  μar ≔ Arena::new();\n  μv ≔ Vec::new(&ar);\n  \
                ⟳ i in 0usize..60000usize { v.push(i as u64); }\n  μs ≔ 0u64;\n  \
                ⟳ i in 0usize..v.len() { s ← s + v[i]; }\n  s\n}\n";
    let inputs = [SourceInput {
        name: "main.gt".to_string(),
        text: text.to_string(),
    }];
    let mut res = check(&inputs, &Options::default()).expect("check");
    assert!(res.verdict.allows_output(), "{:?}", res.report);
    let start = Instant::now();
    let out = run_main(res.take_gated().expect("sản phẩm"));
    let spent = start.elapsed();
    assert_eq!(out.end, RunEnd::Normal, "{out:?}");
    assert_eq!(
        out.value.as_deref(),
        Some("Int(1799970000, U64)"),
        "{out:?}"
    );
    // tuyến tính: dưới một giây trên bản release, vài giây trên bản debug; bậc hai: nhiều phút
    assert!(spent < Duration::from_secs(60), "{spent:?}");
}
