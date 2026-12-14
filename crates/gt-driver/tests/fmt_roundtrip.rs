//! V4-21 (Gemini V4, Opus §17.3): `gritc fmt` KHÔNG được làm hỏng mã. Bất biến vòng khứ-hồi: `check(fmt(x))` có CÙNG tập mã chẩn đoán với `check(x)` trên mọi mẫu
//! `tests/pass` (edition 1) và `tests/ed2/pass` (edition 2); và mẫu `(true | false) ≔ e;` (mẫu hoặc ở vế trái `≔`, edition 2) giữ ngoặc.
use gt_driver::{Options, check};
use gt_resolve::SourceInput;
use std::path::Path;

fn codes(name: &str, text: &str, edition: u32) -> Option<Vec<String>> {
    let inputs = [SourceInput {
        name: name.to_string(),
        text: text.to_string(),
    }];
    let opts = Options {
        edition,
        ..Options::default()
    };
    let res = check(&inputs, &opts).ok()?;
    let mut v: Vec<String> = res
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect();
    v.sort();
    Some(v)
}

fn roundtrip_dir(dir: &Path, edition: u32) -> (usize, Vec<String>) {
    let mut bad = Vec::new();
    let mut n = 0;
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .expect("đọc thư mục")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "gt"))
        .collect();
    files.sort();
    for p in files {
        let text = std::fs::read_to_string(&p)
            .expect("đọc")
            .replace("\r\n", "\n");
        let name = p
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        // fmt từ chối (comment không gắn được, v.v.) ⇒ không ghi gì ⇒ không có gì để so
        let Ok(out) = gt_fmt::format_with_edition(&name, &text, edition) else {
            continue;
        };
        n += 1;
        let (a, b) = (codes(&name, &text, edition), codes(&name, &out, edition));
        if a != b {
            bad.push(format!(
                "{}: check(gốc) = {a:?}, check(fmt) = {b:?}",
                p.display()
            ));
        }
    }
    (n, bad)
}

#[test]
fn fmt_preserves_check_on_every_pass_sample_fb_v4_21() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests");
    let (n1, bad1) = roundtrip_dir(&root.join("pass"), 1);
    let (n2, bad2) = roundtrip_dir(&root.join("ed2/pass"), 2);
    assert!(n1 >= 400 && n2 >= 10, "quá ít mẫu: {n1}/{n2}");
    let mut bad = bad1;
    bad.extend(bad2);
    assert!(
        bad.is_empty(),
        "fmt làm đổi kết quả check:\n{}",
        bad.join("\n")
    );
}

#[test]
fn or_pattern_on_the_left_of_let_keeps_its_parentheses_fb_v4_21() {
    let src = "ƒ main() → u32 ! ∅ {\n  (true | false) ≔ true;\n  0u32\n}\n";
    let before = codes("main.gt", src, 2);
    assert_eq!(before, Some(Vec::new()), "mẫu gốc phải xanh ở edition 2");
    let out = gt_fmt::format_with_edition("main.gt", src, 2).expect("fmt");
    assert_eq!(
        codes("main.gt", &out, 2),
        before,
        "fmt làm đổi check; đầu ra:\n{out}"
    );
    assert!(
        out.contains("(true | false)"),
        "ngoặc quanh mẫu hoặc bị mất:\n{out}"
    );
}
