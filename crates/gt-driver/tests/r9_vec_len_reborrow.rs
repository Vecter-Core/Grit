//! R9 §6 (cờ `set_vec_len`, MẶC ĐỊNH TẮT), hồi quy cho CI 2026-12-20 (`llvm_sort`, n = 0): với cờ bật, độ dài lát từ `as_slice` được biết
//! (0 sau `Vec::new`), nhưng `s.len()` nhận bản tái mượn `&*s` có nguyên tử độ dài riêng ⇒ phép so `0 < s.len()` không thu hẹp được
//! và phép đọc `s[0]` trong nhánh chết bị E0603 (chỉ số CHẮC CHẮN ngoài biên) oan. Bản sửa: khi cờ bật, gốc là local gán một lần cũng dùng
//! chung nguyên tử (`root_of` trong `gt-oblig/src/analysis.rs`). Đối chứng: chỉ số ngoài biên THẬT vẫn là E0603. Một `#[test]` vì cờ là
//! biến tĩnh dùng chung trong tiến trình.
use gt_driver::{Options, check};
use gt_resolve::SourceInput;

fn codes(src: &str, on: bool) -> Vec<String> {
    gt_oblig::analysis::set_vec_len(on);
    let res = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &Options::default(),
    );
    gt_oblig::analysis::set_vec_len(false);
    res.expect("đầu vào hợp lệ")
        .report
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str().starts_with('E'))
        .map(|d| d.code.as_str().to_string())
        .collect()
}

fn prog(pushes: usize, tail: &str) -> String {
    let p = "  x.push(5u64);\n".repeat(pushes);
    format!(
        "ƒ main() → u64 ! {{mem}} {{\n  μar1 ≔ Arena::new();\n  μx ≔ Vec::new(&ar1);\n{p}  s ≔ x.as_slice();\n  μh ≔ 0u64;\n{tail}\n  h\n}}\n"
    )
}

#[test]
fn vec_len_links_len_call_through_reborrow() {
    let guarded0 = prog(0, "  ⎇ 0usize < s.len() { h ← s[0usize]; }");
    let guarded1 = prog(1, "  ⎇ 1usize < s.len() { h ← s[1usize]; }");
    let looped = prog(
        0,
        "  μj ≔ 0usize;\n  ⟳ j < s.len() ↓ s.len() - j { h ← h +% s[j]; j ← j + 1usize; }",
    );
    let real_oob = prog(1, "  h ← s[1usize];");
    for (name, src) in [
        ("guarded0", &guarded0),
        ("guarded1", &guarded1),
        ("looped", &looped),
    ] {
        assert!(
            codes(src, false).is_empty(),
            "{name} tắt cờ: {:?}",
            codes(src, false)
        );
        assert!(
            codes(src, true).is_empty(),
            "{name} bật cờ: {:?}",
            codes(src, true)
        );
    }
    assert_eq!(codes(&real_oob, true), vec!["E0603".to_string()]);
}
