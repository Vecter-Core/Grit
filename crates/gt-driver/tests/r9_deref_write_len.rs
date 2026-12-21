//! R9 §2 (nghiên cứu, cờ `gt_oblig::analysis::set_deref_write_len`, MẶC ĐỊNH TẮT): ghi qua con trỏ `a[k] ← v` với `a: &![T]` không gán lại
//! chính `a` (độ dài nằm trong con trỏ béo). Trước bản sửa, phép ghi đó làm `a` mất tư cách gốc của chuỗi tái mượn, nên `k < a.len()`
//! (đối số `&*a` của `len`) không nối được với `len(*a)` của check chỉ số ⇒ check chỉ số của phép GHI bị giữ, còn phép ĐỌC cùng dạng thì xoá.
//! Ca đối chứng: tham số bị gán lại thật (`a ← c`) và chỉ số tràn thật (`a[n]`) vẫn phải giữ check / báo lỗi.
//! Một `#[test]` duy nhất vì cờ là biến tĩnh dùng chung trong tiến trình.
use gt_driver::{Options, check};
use gt_oblig::driver::Checks;
use gt_resolve::SourceInput;

fn codes(src: &str, on: bool) -> Vec<String> {
    gt_oblig::analysis::set_deref_write_len(on);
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
    gt_oblig::analysis::set_deref_write_len(false);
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

const MAIN: &str = "ƒ main() → i32 ! ∅ { 0 }\n";

#[test]
fn deref_write_keeps_slice_length_only_when_enabled() {
    // (1) điều kiện vòng nhắc thẳng `a.len()`
    let direct = format!(
        "ƒ f(a: &![u8]) ! ∅ {{
  μk ≔ 0usize;
  ⟳ k < a.len() ↓ a.len() - k {{ a[k] ← 0u8; k ← k + 1; }}
}}
{MAIN}"
    );
    let (off, on) = (codes(&direct, false), codes(&direct, true));
    assert_eq!(n(&off, "N0602"), 1, "đối chứng tắt cờ: {off:?}");
    assert_eq!(n(&on, "N0602"), 0, "bật cờ: {on:?}");

    // (2) độ dài chụp trước vòng, có lời gọi `&!*a` xen giữa (mẫu `msort::sort` của examples/wordfreq)
    let captured = format!(
        "ƒ touch(x: &![u8]) ! ∅ {{ }}
ƒ f(a: &![u8], b: &[u8]) ! ∅ {{
  n ≔ a.len();
  touch(&!*a);
  μk ≔ 0usize;
  ⟳ k < n ↓ n - k {{ a[k] ← 1u8; k ← k + 1; }}
}}
{MAIN}"
    );
    let (off, on) = (codes(&captured, false), codes(&captured, true));
    assert_eq!(n(&off, "N0602"), 1, "đối chứng tắt cờ: {off:?}");
    assert_eq!(n(&on, "N0602"), 0, "bật cờ: {on:?}");

    // (3) đối chứng: chỉ số tràn thật vẫn không được xoá
    let oob = format!(
        "ƒ f(a: &![u8]) ! ∅ {{
  n ≔ a.len();
  a[n] ← 1u8;
}}
{MAIN}"
    );
    let on = codes(&oob, true);
    assert!(
        n(&on, "N0602") + n(&on, "E0603") >= 1,
        "chỉ số tràn thật: {on:?}"
    );
}
