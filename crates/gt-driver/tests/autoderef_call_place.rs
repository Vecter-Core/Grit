//! FB-PLACE-1: `f(..)ACC` với `f` trả về tham chiếu là một CHỖ sau tham chiếu đó, không phải giá trị tạm. Mọi backend dùng chung MIR nên so chéo
//! không thấy lỗi này. Oracle biến hình: ba cách viết cùng một chỗ (ngầm, `(*f(..))ACC`, qua biến) phải cho cùng kết quả tính tay (9);
//! khi `f` trả về tham chiếu chỉ đọc thì cả ba phải bị từ chối khi mượn `&!`.
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;

const TYPES: &str = "▢ I { v: i32 }\n⊐ Copy for I { }\n⊐ I { ƒ up(&!self) ! ∅ { self.v ← 9; } }\n▢ O { inner: I, arr: [i32; 2], t: (i32, [I; 2]) }\n⊐ Copy for O { }\nƒ set(p: &!i32) ! ∅ { *p ← 9; }\n";
const NEW_O: &str = "O { inner: I { v: 1 }, arr: [1, 2], t: (1, [I { v: 1 }, I { v: 1 }]) }";

/// (tên, kiểu, giá trị đầu, đường truy cập tới một `i32`)
fn places() -> Vec<(&'static str, &'static str, String, &'static str)> {
    let o = NEW_O.to_string();
    vec![
        ("mang", "[i32; 2]", "[1, 2]".into(), "[0]"),
        (
            "mang_long",
            "[[i32; 2]; 2]",
            "[[1, 2], [3, 4]]".into(),
            "[0][1]",
        ),
        ("truong", "I", "I { v: 1 }".into(), ".v"),
        ("truong_long", "O", o.clone(), ".inner.v"),
        ("truong_mang", "O", o.clone(), ".arr[1]"),
        ("tuple", "(i32, i32)", "(1, 2)".into(), ".1"),
        ("hon_hop", "O", o, ".t.1[1].v"),
    ]
}

/// Giá trị `main` (thông dịch), hoặc các mã lỗi.
fn run(src: &str) -> Result<i64, Vec<String>> {
    let inputs = [SourceInput {
        name: "main.gt".to_string(),
        text: src.to_string(),
    }];
    let mut res = check(&inputs, &Options::default()).expect("đầu vào hợp lệ");
    let errs: Vec<String> = res
        .report
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str().starts_with('E'))
        .map(|d| d.code.as_str().to_string())
        .collect();
    if !errs.is_empty() {
        return Err(errs);
    }
    let art = res.take_gated().expect("cổng mở");
    let (r, _) = gt_driver::runner::run_main_stats(art, 1_000_000);
    assert_eq!(r.end, RunEnd::Normal, "{src}");
    let v = r.value.as_deref().and_then(|v| {
        v.strip_prefix("Int(")?
            .split(',')
            .next()?
            .trim()
            .parse()
            .ok()
    });
    Ok(v.expect("main trả về số nguyên"))
}

fn program(ty: &str, init: &str, m: &str, body: &str, acc: &str) -> String {
    format!(
        "{TYPES}ƒ id<'a>(p: {m}'a {ty}) → {m}'a {ty} ! ∅ {{ p }}\nƒ main() → i32 ! ∅ {{\n  μx: {ty} ≔ {init};\n  {{ {body} }};\n  x{acc}\n}}\n"
    )
}

/// Các thân ghi 9 vào chỗ `P` (đã thay bằng một trong ba cách viết).
fn writes(acc: &str) -> Vec<(&'static str, String)> {
    let mut v = vec![
        ("đối số", "set(&!P);".to_string()),
        ("let", "r ≔ &!P; *r ← 9;".to_string()),
        ("tái mượn", "r ≔ &!*&!P; *r ← 9;".to_string()),
    ];
    if acc.ends_with(".v") {
        // người nhận `&!self` là struct chứa `.v`
        v.push(("phương thức", "Q.up();".to_string()));
    }
    v
}

/// (tên, câu lệnh đứng trước, gốc của chỗ)
fn spellings(m: &str) -> [(&'static str, String, String); 3] {
    [
        ("ngầm", String::new(), format!("id({m}x)")),
        ("tường minh", String::new(), format!("(*id({m}x))")),
        ("qua biến", format!("p ≔ id({m}x); "), "p".to_string()),
    ]
}

#[test]
fn place_behind_a_returned_reference_is_the_original_place() {
    let mut bad = Vec::new();
    let mut n = 0;
    for (name, ty, init, acc) in places() {
        let recv = acc.strip_suffix(".v").unwrap_or(acc);
        for (what, body) in writes(acc) {
            for (sp, pre, root) in spellings("&!") {
                let b = body
                    .replace('P', &format!("{root}{acc}"))
                    .replace('Q', &format!("{root}{recv}"));
                let src = program(ty, &init, "&!", &format!("{pre}{b}"), acc);
                n += 1;
                let got = run(&src);
                if got != Ok(9) {
                    bad.push(format!("{name}/{what}/{sp}: {got:?}"));
                }
            }
        }
    }
    assert!(n >= 60, "chỉ có {n} chương trình");
    assert!(bad.is_empty(), "{}/{n} sai:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn unique_borrow_behind_a_returned_shared_reference_is_rejected() {
    let mut bad = Vec::new();
    for (name, ty, init, acc) in places() {
        let recv = acc.strip_suffix(".v").unwrap_or(acc);
        for (what, body) in writes(acc) {
            for (sp, pre, root) in spellings("&") {
                let b = body
                    .replace('P', &format!("{root}{acc}"))
                    .replace('Q', &format!("{root}{recv}"));
                let got = run(&program(ty, &init, "&", &format!("{pre}{b}"), acc));
                if !matches!(&got, Err(c) if c.iter().all(|c| c == "E0308")) {
                    bad.push(format!("{name}/{what}/{sp}: {got:?}"));
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} được nhận sai:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
