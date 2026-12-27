//! Lát cắt của lát (`&!s[1..]` với `s` đã là lát) cho đường đi có hai bước cửa sổ liền nhau; `push` tại chỗ phải đi được qua đó
//! (từng báo "lỗi nội bộ ... chỗ cần sửa không phải mảng" trong khi LLVM chạy đúng).
use gt_driver::runner::run_main;
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;

#[test]
fn push_through_a_slice_of_a_slice_reaches_the_vec() {
    let text = "ƒ main() → usize ! {mem} {\n  μar ≔ Arena::new();\n  μx ≔ Vec::new(&ar); μy ≔ Vec::new(&ar); μz ≔ Vec::new(&ar); \
                μw ≔ Vec::new(&ar);\n  x.push(1u32); y.push(2u32); z.push(3u32); w.push(4u32);\n  μarr ≔ [x, y, z, w];\n  \
                {\n    s ≔ &!arr[1..];\n    t ≔ &!s[1..];\n    t[0].push(7u32);\n    u ≔ &!t[1..];\n    u[0].push(8u32);\n    \
                u[0].push(9u32);\n  };\n  arr[0].len() * 1000usize + arr[1].len() * 100usize + arr[2].len() * 10usize + arr[3].len()\n}\n";
    let inputs = [SourceInput {
        name: "main.gt".to_string(),
        text: text.to_string(),
    }];
    let mut res = check(&inputs, &Options::default()).expect("check");
    assert!(res.verdict.allows_output(), "{:?}", res.report);
    let out = run_main(res.take_gated().expect("sản phẩm"));
    assert_eq!(out.end, RunEnd::Normal, "{out:?}");
    assert_eq!(out.value.as_deref(), Some("Int(1123, Usize)"), "{out:?}");
}
