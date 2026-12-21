//! R9 §7 (nghiên cứu, cờ `gt_oblig::analysis::set_lin_compact`, MẶC ĐỊNH TẮT): một chuỗi dài phép cộng hằng sinh định nghĩa quá cỡ
//! (`MAX_DEF_NODES`), vốn bị bỏ để tránh bộ nhớ O(n³) (V3). Bỏ định nghĩa thì giá trị của `x` mất, nên `⊳ x == 40u32` không chứng minh
//! được (N0901, kèm các check tràn N0601 bị giữ). Bật cờ: số hạng tuyến tính quá cỡ được dựng lại thành `c ± v…` (bằng nhau trên ℤ) nên `x = 40` được giữ.
//! Đối chứng (bật cờ, vẫn còn chẩn đoán): đòi `x == 41u32` (sai); và chuỗi nhân `1u32 * 1u32 * …` (không tuyến tính, cờ không đụng tới).
//! Một `#[test]` duy nhất vì cờ là biến tĩnh dùng chung trong tiến trình.
use gt_driver::{Options, check};
use gt_oblig::driver::Checks;
use gt_resolve::SourceInput;

fn codes(src: &str, on: bool) -> Vec<String> {
    gt_oblig::analysis::set_lin_compact(on);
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
    gt_oblig::analysis::set_lin_compact(false);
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

/// `x ≔ 1u32 <op> 1u32 <op> …` (`k` hạng), rồi gọi `need(x)` với `⊳ x == want`.
fn prog(op: &str, k: usize, want: u32) -> String {
    let chain = vec!["1u32"; k].join(&format!(" {op} "));
    format!(
        "ƒ need(x: u32) ! ∅ ⊳ x == {want}u32 {{ }}
ƒ main() → i32 ! ∅ {{
  x ≔ {chain};
  need(x);
  0
}}
"
    )
}

#[test]
fn long_constant_add_chain_keeps_its_value_only_with_the_flag() {
    let sum = prog("+", 40, 40);
    let (off, on) = (codes(&sum, false), codes(&sum, true));
    assert!(
        n(&off, "N0901") >= 1 && n(&off, "N0601") >= 1,
        "đối chứng tắt cờ: {off:?}"
    );
    assert_eq!(
        n(&on, "N0901") + n(&on, "N0601") + n(&on, "E0902"),
        0,
        "bật cờ: {on:?}"
    );

    let wrong = prog("+", 40, 41);
    let on = codes(&wrong, true);
    assert!(
        n(&on, "N0901") + n(&on, "E0902") + n(&on, "E0901") >= 1,
        "x == 41 sai, phải còn chẩn đoán: {on:?}"
    );
    assert_ne!(on, codes(&sum, true), "x == 41: {on:?}");

    let product = prog("*", 40, 1);
    let on = codes(&product, true);
    assert!(
        n(&on, "N0901") + n(&on, "E0902") >= 1,
        "chuỗi nhân không tuyến tính: {on:?}"
    );
}
