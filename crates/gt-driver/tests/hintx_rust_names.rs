//! HINTX: tên và thói quen của Rust được báo kèm cách viết Grit. Chỉ thông báo đổi; mã lỗi và phán quyết giữ nguyên.
use std::process::Command;

/// Mỗi dòng: chương trình, mã, đoạn phải có trong thông báo hoặc ghi chú của mã đó.
const CASES: &[(&str, &str, &str)] = &[
    (
        "ƒ r(x: &u32) → u32 ! ∅ { *x } ƒ f(x: &!u32) → u32 ! ∅ { r(x) }",
        "E0301",
        "`&*",
    ),
    (
        "ƒ r<T>(x: &T) → &T ! ∅ { x } ƒ f(x: &!u32) → u32 ! ∅ { *r(x) }",
        "E0301",
        "`&*",
    ),
    (
        "ƒ f(x: &!u32) → u32 ! ∅ { y: &u32 ≔ x; *y }",
        "E0301",
        "`&*",
    ),
    (
        "ƒ main() ! {div} { ⟳ i ∈ (0..5) { } }",
        "E0201",
        "`⟳ i in a..b",
    ),
    ("ƒ main() ! ∅ { print(\"a\"); }", "E0201", "root_out()"),
    ("ƒ main() ! ∅ { println(\"a\"); }", "E0201", "root_out()"),
    ("ƒ f(s: String) ! ∅ { }", "E0201", "`Vec<'a, u8>`"),
    ("ƒ f(s: Box<u32>) ! ∅ { }", "E0201", "`Owned<T>`"),
    ("ƒ f(s: HashMap<u32, u32>) ! ∅ { }", "E0201", "gói `std`"),
    ("ƒ f(d: bool) ! ∅ { ⎇ d { return; } }", "E0201", "`⏎"),
    ("ƒ f() ! {div} { ⟳ { break; } }", "E0201", "`⊠;`"),
    ("ƒ f() ! {div} { ⟳ { continue; } }", "E0201", "`⊡;`"),
    (
        "ƒ f<'a>(v: &!Vec<'a, u32>) ! ∅ { v.pop(); }",
        "E0309",
        "gói `std`",
    ),
    (
        "ƒ f<'a>(v: &!Vec<'a, u8>) ! {mem} { v.push_str(\"a\"); }",
        "E0309",
        "gói `std`",
    ),
    (
        "ƒ f(o: Option<u32>) → u32 ! ∅ { o.unwrap_or(1) }",
        "E0309",
        "gói `std`",
    ),
    ("ƒ f(v: &[u32]) ! ∅ { v.iter(); }", "E0309", "`⟳ x in"),
    ("ƒ f(v: u32) ! ∅ { v.to_string(); }", "E0309", "write_u64"),
    ("ƒ f() ! {div} { loop { } }", "E0201", "`⟳ { … }`"),
    ("ƒ f() ! ∅ { x ≔ null; x; }", "E0201", "`Option<T>`"),
    ("ƒ f() ! ∅ { crate::h::g(); }", "E0201", "tên module"),
    ("ƒ f() ! ∅ { mut x ≔ 1u32; x; }", "E0101", "mut x := e;"),
    (
        "ƒ f(n: u32) ⊳ n > 0u32 ! ∅ { }",
        "E0101",
        "SAU khai báo hiệu ứng",
    ),
    (
        "⊔ E { A, B } ƒ f() ! ∅ { x ≔ E.A; x; }",
        "E0301",
        "`E::Tên`",
    ),
    ("ƒ f() ! ∅ { v ≔ [1u32]; v.length(); }", "E0309", "`.len()`"),
    ("ƒ f() ! ∅ { x ≔ 1.5 + 1u32; x; }", "E0302", "hằng số thực"),
    (
        "ƒ f(y: u32) ! ∅ { z ≔ y + 1.5; z; }",
        "E0302",
        "hằng số thực",
    ),
    (
        "ƒ f(o: Option<u32>) ! ∅ { ⎇ let Some(x) = o { x; } }",
        "E0101",
        "không có `if let`",
    ),
    (
        "ƒ f(x: u32) → u32 ! ∅ { ⌥ x { d @ 1u32 ↦ d, _ ↦ 0u32 } }",
        "E0101",
        "`x @ mẫu`",
    ),
    (
        "ƒ f(x: &[u8], y: &[u8]) → bool ! ∅ { x.equals(y) }",
        "E0309",
        "gói `std`",
    ),
];

/// Chương trình sai theo cách khác: không được kèm gợi ý lạc đề.
const QUIET: &[(&str, &str, &str)] = &[
    (
        "ƒ r(x: &u32) → u32 ! ∅ { *x } ƒ f(x: &!u8) → u32 ! ∅ { r(x) }",
        "E0301",
        "`&*",
    ),
    (
        "ƒ r(x: &!u32) ! ∅ { } ƒ f(x: &u32) ! ∅ { r(x) }",
        "E0301",
        "`&*",
    ),
    ("ƒ main() ! {div} { ⟳ j < 5 { } }", "E0201", "in a..b"),
    ("ƒ f() ! ∅ { x ≔ nothere; }", "E0201", "root_out()"),
    (
        "ƒ f<'a>(v: &Vec<'a, u32>) ! ∅ { v.nothere(); }",
        "E0309",
        "gói `std`",
    ),
    (
        "▢ P { a: u32 } ƒ f(p: &P) ! ∅ { p.pop(); }",
        "E0309",
        "gói `std`",
    ),
];

fn messages(tag: &str, i: usize, src: &str, code: &str) -> Vec<String> {
    let dir = std::env::temp_dir().join(format!("grit_hintx_{tag}_{}_{i}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.gt");
    std::fs::write(&path, src).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .args(["check", "--json"])
        .arg(&path)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(out.status.code(), Some(1), "{src}");
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    json["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["code"] == code)
        .map(|d| format!("{} {}", d["message"], d["notes"]))
        .collect()
}

#[test]
fn hintx_rust_habits_get_the_grit_spelling() {
    let mut bad = Vec::new();
    for (i, (src, code, want)) in CASES.iter().enumerate() {
        let ms = messages("c", i, src, code);
        if !ms.iter().any(|m| m.contains(want)) {
            bad.push(format!("{src}\n   {code} thiếu {want}: {ms:?}"));
        }
    }
    assert!(
        bad.is_empty(),
        "{}/{} sai:\n{}",
        bad.len(),
        CASES.len(),
        bad.join("\n")
    );
}

#[test]
fn hintx_other_mistakes_get_no_unrelated_hint() {
    for (i, (src, code, never)) in QUIET.iter().enumerate() {
        let ms = messages("q", i, src, code);
        assert!(!ms.is_empty(), "{src}: không có {code}");
        assert!(ms.iter().all(|m| !m.contains(never)), "{src}: {ms:?}");
    }
}

/// Edition 2 (mặc định của `rig`) đọc `mut x ≔ …` thành mẫu: trước đây chỉ báo "mong đợi `≔`, gặp `x`".
#[test]
fn hintx_mut_binding_in_edition_2_names_the_mu_spelling() {
    let dir = std::env::temp_dir().join(format!("gritc-hintx-mut-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.gt"), "ƒ main() ! ∅ { mut x ≔ 1u32; x; }\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .args(["check", "--edition=2"])
        .arg(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let err = String::from_utf8_lossy(&out.stderr) + String::from_utf8_lossy(&out.stdout);
    assert!(err.contains("`μx ≔ e;`"), "{err}");
}
