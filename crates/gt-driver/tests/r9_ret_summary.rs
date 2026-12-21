//! R9 §8 (nghiên cứu, cờ `gt_oblig::analysis::set_ret_summary`, MẶC ĐỊNH TẮT): tóm tắt khoảng giá trị trả về của hàm không đệ quy
//! có kiểu trả về nguyên. Tắt cờ: kết quả lời gọi bị quên (⊤ của kiểu), nên `pick(7u8) * 268435456u32` giữ check tràn (N0601).
//! Bật cờ: `pick` trả trong [3, 15], 15·2²⁸ < 2³², nên check tràn được xoá.
//! Đối chứng (bật cờ, vẫn giữ check): nhân với 300000000 (15·3·10⁸ > 2³²); và hàm trả lại tham số (tóm tắt là cả miền u32).
//! Một `#[test]` duy nhất vì cờ là biến tĩnh dùng chung trong tiến trình.
use gt_driver::{Options, check};
use gt_oblig::driver::Checks;
use gt_resolve::SourceInput;

fn codes(src: &str, on: bool) -> Vec<String> {
    gt_oblig::analysis::set_ret_summary(on);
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
    gt_oblig::analysis::set_ret_summary(false);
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

/// `v ≔ <callee>; r ≔ v * <mul>u32` với hai hàm phụ `pick` (trả 3 hoặc 15) và `id` (trả lại tham số).
fn prog(call: &str, mul: u32) -> String {
    format!(
        "ƒ pick(c: u8) → u32 ! ∅ {{ ⎇ c < 10u8 {{ 3u32 }} ⇝ {{ 15u32 }} }}
ƒ id(c: u32) → u32 ! ∅ {{ c }}
ƒ main() → i32 ! ∅ {{
  v ≔ {call};
  r ≔ v * {mul}u32;
  0
}}
"
    )
}

#[test]
fn bounded_return_interval_removes_overflow_check_only_with_the_flag() {
    let ok = prog("pick(7u8)", 268_435_456);
    let (off, on) = (codes(&ok, false), codes(&ok, true));
    assert!(n(&off, "N0601") >= 1, "đối chứng tắt cờ: {off:?}");
    assert_eq!(n(&on, "N0601"), 0, "bật cờ: {on:?}");

    let big = prog("pick(7u8)", 300_000_000);
    let on = codes(&big, true);
    assert!(
        n(&on, "N0601") >= 1,
        "15·3·10⁸ tràn u32, phải giữ check: {on:?}"
    );

    let wide = prog("id(15u32)", 268_435_456);
    let on = codes(&wide, true);
    assert!(
        n(&on, "N0601") >= 1,
        "id trả cả miền u32, phải giữ check: {on:?}"
    );
}
