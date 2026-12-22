//! FB-OBLIG-LEN-1: M7 gộp độ dài của các biến lát chép/tái mượn từ nhau. Oracle: chương trình THẬT SỰ abort vì chỉ số ngoài biên thì M7 phải
//! giữ ghi chú N0602 (chưa chứng minh được), nếu không `--checks=proven` xoá chốt và đọc ngoài mảng.
use gt_driver::runner::run_main_stats;
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;

/// Cách `m` (ban đầu là `long`) thành `short`.
const CHANGES: [(&str, &str); 6] = [
    ("không đổi", ""),
    ("gán thẳng", "m ← short;"),
    ("qua hàm", "set(&!m, short);"),
    ("qua con trỏ", "p ≔ &!m; *p ← short;"),
    ("qua hai con trỏ", "μp ≔ &!m; q ≔ &!p; **q ← short;"),
    ("trong nhánh", "⎇ long.len() > 3usize { set(&!m, short); };"),
];
/// Cách lấy `t` từ `m` sau khi đổi.
const COPIES: [(&str, &str, &str); 6] = [
    ("chép", "t ≔ m;", "t"),
    ("hai lần chép", "u ≔ m; t ≔ u;", "t"),
    ("tái mượn", "t ≔ &*m;", "t"),
    ("chép rồi tái mượn", "u ≔ m; t ≔ &*u;", "t"),
    ("chính m", "", "m"),
    ("qua tuple", "u ≔ (m, 0); t ≔ u.0;", "t"),
];
/// Sự thật dùng để suy ra chỉ số 5 trong biên.
const FACTS: [&str; 3] = ["long.len()", "m.len()", "k.len()"];

#[test]
fn an_index_that_aborts_is_never_reported_as_proven() {
    let (mut wrong, mut aborted, mut proven, mut total) = (Vec::new(), 0, 0, 0);
    for (cn, change) in CHANGES {
        for (kn, copy, t) in COPIES {
            for fact in FACTS {
                for after in [false, true] {
                    // `k` là bản chép của `m` TRƯỚC khi đổi; sự thật được hỏi trước hoặc sau khi đổi
                    let body = if after {
                        format!("{change} {copy} ⎇ 5usize < {fact} {{ {t}[5usize] }} ⇝ {{ 0 }}")
                    } else {
                        format!("⎇ 5usize < {fact} {{ {change} {copy} {t}[5usize] }} ⇝ {{ 0 }}")
                    };
                    let text = format!(
                        "ƒ set<'a>(p: &!(&'a [i32]), v: &'a [i32]) ! ∅ {{ *p ← v; }}\nƒ f<'a>(long: &'a [i32], short: &'a [i32]) → i32 ! ∅ {{\n  μm: &'a [i32] ≔ long; k ≔ m;\n  {body}\n}}\nƒ main() → i32 ! ∅ {{ a ≔ [0, 1, 2, 3, 4, 5, 6, 7]; b ≔ [42]; f(&a[..], &b[..]) }}\n"
                    );
                    let mut res = check(
                        &[SourceInput {
                            name: "main.gt".to_string(),
                            text: text.clone(),
                        }],
                        &Options::default(),
                    )
                    .expect("đầu vào hợp lệ");
                    total += 1;
                    let kept = res
                        .report
                        .diagnostics
                        .iter()
                        .any(|d| d.code.as_str() == "N0602");
                    let art = res
                        .take_gated()
                        .unwrap_or_else(|| panic!("phải xanh:\n{text}"));
                    let (r, _) = run_main_stats(art, 1_000_000);
                    let oob = matches!(&r.end, RunEnd::Aborted(k) if format!("{k:?}").to_lowercase().contains("index"));
                    aborted += usize::from(oob);
                    proven += usize::from(!kept);
                    if oob && !kept {
                        wrong.push(format!("{cn} / {kn} / {fact} / sau={after}"));
                    }
                }
            }
        }
    }
    println!(
        "tổng {total}: abort {aborted}, chứng minh được {proven}, sai {}",
        wrong.len()
    );
    assert!(
        wrong.is_empty(),
        "M7 nói đã chứng minh nhưng chạy thì vượt biên: {wrong:#?}"
    );
    // 30 = mọi trường hợp lát không đổi, trừ đường qua tuple (không theo dõi độ dài trong tuple)
    assert!(
        aborted > 60 && proven >= 30,
        "bộ sinh quá yếu: abort {aborted}, chứng minh {proven}"
    );
}
