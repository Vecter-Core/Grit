//! Tên tệp của người dùng là tên module thấy được ở mọi tệp (kể cả `lib/std`), nên D7 cấm biến cục bộ của std trùng nó.
//! `lib/std` vì thế đặt đuôi `_` cho mọi biến và tham số.
use gt_driver::{Options, check};
use gt_resolve::{Prelude, SourceInput, resolve_program};

const STD: [(&str, &str); 3] = [
    ("std.gt", include_str!("../../../lib/std/src/std.gt")),
    (
        "std_ord.gt",
        include_str!("../../../lib/std/src/std_ord.gt"),
    ),
    (
        "std_ord_int.gt",
        include_str!("../../../lib/std/src/std_ord_int.gt"),
    ),
];

fn with_std(extra: &[(&str, &str)]) -> Vec<SourceInput> {
    STD.iter()
        .chain(extra)
        .map(|(n, t)| SourceInput {
            name: (*n).to_string(),
            text: (*t).to_string(),
        })
        .collect()
}

fn errors(inputs: &[SourceInput]) -> Vec<String> {
    let r = check(inputs, &Options::default()).expect("check");
    r.report
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str().starts_with('E'))
        .map(|d| format!("{} {}", d.code.as_str(), d.message))
        .collect()
}

#[test]
fn std_locals_all_end_in_an_underscore() {
    let prelude =
        Prelude::from_source(include_str!("../../../lib/core/prelude.gt")).expect("prelude");
    let out = resolve_program(&with_std(&[]), &prelude).expect("resolve");
    let mut seen = 0;
    for line in out.canonical().lines() {
        if line.starts_with("$prelude") {
            continue;
        }
        let mut words = line.split(' ');
        let (Some(_), Some("decl"), Some(name)) = (words.next(), words.next(), words.next()) else {
            continue;
        };
        seen += 1;
        assert!(
            name.ends_with('_') || name == "self" || name == "result",
            "biến/tham số `{name}` trong lib/std phải mang đuôi `_`: {line}"
        );
    }
    assert!(
        seen > 300,
        "chỉ thấy {seen} khai báo: định dạng canonical đã đổi?"
    );
}

#[test]
fn user_files_named_like_common_words_do_not_turn_std_red() {
    let letters: Vec<String> = ('a'..='z').map(|c| c.to_string()).collect();
    let words = [
        "start", "tmp", "ok", "step", "found", "res", "free", "over", "done", "sum",
    ];
    let files: Vec<(String, String)> = letters
        .iter()
        .map(String::as_str)
        .chain(words)
        .map(|n| {
            (
                format!("{n}.gt"),
                format!("◈ ƒ one_of_{n}() → u32 ! ∅ {{ 1u32 }}\n"),
            )
        })
        .collect();
    let extra: Vec<(&str, &str)> = files
        .iter()
        .map(|(n, t)| (n.as_str(), t.as_str()))
        .collect();
    assert_eq!(errors(&with_std(&extra)), Vec::<String>::new());
}

#[test]
fn a_dependency_local_still_collides_and_the_message_names_the_file_to_rename() {
    let dep = "◈ ƒ twice(x: u32) → u32 ! ∅ { total ≔ x +% x; total }\n";
    let got = errors(&with_std(&[
        ("dep.gt", dep),
        ("total.gt", "◈ ƒ one() → u32 ! ∅ { 1u32 }\n"),
    ]));
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(
        got[0].starts_with("E0205") && got[0].contains("đổi tên tệp `total.gt`"),
        "{got:?}"
    );
}

#[test]
fn shadowing_your_own_file_name_is_still_rejected() {
    let main = "ƒ main() → u32 ! ∅ { total ≔ 1u32; total }\n";
    let got = errors(&with_std(&[
        ("main.gt", main),
        ("total.gt", "◈ ƒ one() → u32 ! ∅ { 1u32 }\n"),
    ]));
    assert!(got.iter().any(|m| m.starts_with("E0205")), "{got:?}");
}

#[test]
fn a_file_named_core_is_named_in_the_message() {
    let got = errors(&with_std(&[("core.gt", "◈ ƒ one() → u32 ! ∅ { 1u32 }\n")]));
    assert!(got.iter().any(|m| m.contains("tệp `core.gt`")), "{got:?}");
}
