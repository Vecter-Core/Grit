//! R9 §1 (nghiên cứu, cờ `gt_oblig::analysis::set_div_facts`, MẶC ĐỊNH TẮT): sau `q ← x / c` (c hằng ≥ 2, x ≥ 0) M7 giữ hai sự kiện tuyến
//! tính chặt `c·q ≤ x ≤ c·q + c − 1` (zone chỉ giữ hệ số đơn vị nên trước đây mất). Bộ chứng minh của gritc (zone + chứng chỉ Farkas do
//! kernel kiểm) dùng chúng. Ca mẫu lấy từ `examples/sha256` (`digest`): đi qua từng khối 64 byte, rồi phần đuôi `rem = len − 64·full`.
//! Ca đối chứng: vòng lặp lệch một (`n ≤ full`) ⇒ tiền điều kiện SAI thật với `len` chia hết cho 64 ⇒ vẫn phải kiểm lúc chạy.
//! Một `#[test]` duy nhất vì cờ là biến tĩnh dùng chung trong tiến trình.
use gt_driver::{Options, check};
use gt_resolve::SourceInput;

fn codes(src: &str, div: bool) -> Vec<String> {
    gt_oblig::analysis::set_div_facts(div);
    let res = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &Options::default(),
    );
    gt_oblig::analysis::set_div_facts(false);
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

const NEED: &str =
    "ƒ need(b: &[u8], off: usize) ! ∅ ⊳ off <= b.len() ∧ b.len() - off >= 64usize { }\n";

#[test]
fn div_by_constant_facts_prove_block_and_tail_checks_only_when_enabled() {
    // (1) tiền điều kiện của từng khối 64 byte
    let blocks = format!(
        "{NEED}ƒ blocks(b: &[u8]) ! ∅ {{
  full ≔ b.len() / 64usize;
  μn ≔ 0usize;
  ⟳ n < full ↓ full - n {{
    need(b, n * 64usize);
    n ← n + 1;
  }}
}}
ƒ main() → i32 ! ∅ {{ 0 }}
"
    );
    let off = codes(&blocks, false);
    let on = codes(&blocks, true);
    assert_eq!(n(&off, "N0901"), 1, "đối chứng tắt cờ: {off:?}");
    assert_eq!(n(&on, "N0901") + n(&on, "E0901"), 0, "bật cờ: {on:?}");

    // (2) phần đuôi: `rem = len − 64·full < 64` nên `t[rem]` với `t: [u8; 128]` trong biên
    let tail = "ƒ tailpos(b: &[u8]) → u8 ! ∅ {
  full ≔ b.len() / 64usize;
  rem ≔ b.len() - full * 64usize;
  μt ≔ [0u8; 128];
  t[rem] ← 1u8;
  t[rem]
}
ƒ main() → i32 ! ∅ { 0 }
";
    let off = codes(tail, false);
    let on = codes(tail, true);
    assert!(n(&off, "N0602") >= 1, "đối chứng tắt cờ: {off:?}");
    assert_eq!(n(&on, "N0602"), 0, "bật cờ: {on:?}");

    // (3) đối chứng: vòng lệch một ⇒ tiền điều kiện sai thật ⇒ KHÔNG được coi là đã chứng minh dù bật cờ
    let bad = blocks.replace("⟳ n < full ↓ full - n", "⟳ n <= full ↓ full + 1usize - n");
    let on = codes(&bad, true);
    assert_eq!(
        n(&on, "N0901") + n(&on, "E0901"),
        1,
        "lệch một vẫn phải kiểm: {on:?}"
    );
}
