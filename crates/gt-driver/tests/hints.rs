//! Lời nhắc viết ra mã cụ thể phải sửa được mã: `hints.txt` giữ cho mỗi lời nhắc một ví dụ bị bác và bản viết đúng theo lời.
//! Test thứ hai quét nguồn: lời nhắc mới mà chưa có ví dụ (cũng không nằm trong `hints_exempt.txt`) thì đỏ.
use std::process::Command;

const CRATES: [&str; 7] = [
    "gt-term",
    "gt-lexer",
    "gt-parser",
    "gt-resolve",
    "gt-types",
    "gt-borrowck",
    "gt-conc",
];
const VERBS: [&str; 10] = [
    "viết", "dùng", "thêm", "khai ", "đặt", "tách", "gọi ", "đổi", "bỏ ", "thay ",
];

struct Case {
    name: String,
    edition2: bool,
    hint: String,
    bad: String,
    fix: String,
}

fn cases() -> Vec<Case> {
    let text = include_str!("hints.txt").replace("\r\n", "\n");
    let blocks = text.split("\n=== ").skip(1);
    blocks
        .map(|block| {
            let (head, rest) = block.split_once('\n').expect("khối thiếu lời nhắc");
            let (hint, rest) = rest
                .split_once("\n--- bad\n")
                .expect("khối thiếu `--- bad`");
            let (bad, fix) = rest
                .split_once("\n--- fix\n")
                .expect("khối thiếu `--- fix`");
            let mut words = head.split(' ');
            Case {
                name: words.next().expect("tên").to_string(),
                edition2: words.next() == Some("ed2"),
                hint: hint.to_string(),
                bad: bad.to_string(),
                fix: fix.trim_end().to_string(),
            }
        })
        .collect()
}

fn check(name: &str, src: &str, edition2: bool) -> String {
    let dir = std::env::temp_dir().join(format!("gt-hints-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let main = if src.contains("ƒ main(") {
        ""
    } else {
        "\nƒ main() ! ∅ { }"
    };
    std::fs::write(dir.join("chuong_trinh.gt"), format!("{src}{main}\n")).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_gritc"));
    cmd.arg("check");
    if edition2 {
        cmd.arg("--edition=2");
    }
    let out = cmd
        .arg("chuong_trinh.gt")
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

/// Chuỗi hằng của một tệp Rust (chuỗi thường và chuỗi thô), bỏ chú thích và phần `#[cfg(test)]` cuối tệp.
fn literals(src: &str) -> Vec<String> {
    let src = src.split("#[cfg(test)]").next().unwrap_or_default();
    let c: Vec<char> = src.chars().collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < c.len() {
        if c[i] == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if c[i] == '\'' && c.get(i + 2) == Some(&'\'') {
            i += 3; // ký tự đơn, gồm cả '"'
        } else if c[i] == '\'' && c.get(i + 1) == Some(&'\\') && c.get(i + 3) == Some(&'\'') {
            i += 4;
        } else if c[i] == 'r' && matches!(c.get(i + 1), Some('"' | '#')) {
            let hashes = c[i + 1..].iter().take_while(|x| **x == '#').count();
            if c.get(i + 1 + hashes) != Some(&'"') {
                i += 1;
                continue;
            }
            let end: String = std::iter::once('"')
                .chain("#".repeat(hashes).chars())
                .collect();
            let body: String = c[i + 2 + hashes..].iter().collect();
            let lit = body.split(&end).next().unwrap_or_default().to_string();
            i += 2 + hashes + lit.chars().count() + end.len();
            out.push(lit);
        } else if c[i] == '"' {
            let mut lit = String::new();
            i += 1;
            while i < c.len() && c[i] != '"' {
                if c[i] == '\\' && i + 1 < c.len() {
                    i += 1;
                    match c[i] {
                        '\n' => {
                            while i + 1 < c.len() && c[i + 1].is_whitespace() {
                                i += 1;
                            }
                        }
                        'n' => lit.push_str("\\n"),
                        x => lit.push(x),
                    }
                } else {
                    lit.push(c[i]);
                }
                i += 1;
            }
            i += 1;
            out.push(lit);
        } else {
            i += 1;
        }
    }
    out
}

/// Lời nhắc: tiếng Việt, có động từ gợi ý đứng trước một đoạn mã trong dấu `` ` ``.
fn is_hint(lit: &str) -> bool {
    !lit.is_ascii()
        && lit.match_indices('`').any(|(at, _)| {
            let before: String = {
                let mut v: Vec<char> = lit[..at].chars().rev().take(40).collect();
                v.reverse();
                v.into_iter().collect()
            };
            !before.contains('`') && VERBS.iter().any(|v| before.contains(v))
        })
}

/// Các đoạn cố định của một chuỗi `format!`, theo thứ tự (chỗ điền `{…}` bỏ đi, `{{`/`}}` là ngoặc thật).
fn fragments(lit: &str) -> Vec<String> {
    let lit = lit.replace("{{", "\u{1}").replace("}}", "\u{2}");
    let mut out = vec![String::new()];
    let mut inside = false;
    for ch in lit.chars() {
        match ch {
            '{' => inside = true,
            '}' if inside => {
                inside = false;
                out.push(String::new());
            }
            _ if inside => {}
            '\u{1}' => out.last_mut().unwrap().push('{'),
            '\u{2}' => out.last_mut().unwrap().push('}'),
            x => out.last_mut().unwrap().push(x),
        }
    }
    out
}

fn printed_in(lit: &str, output: &str) -> bool {
    let mut rest = output;
    fragments(lit).iter().all(|f| match rest.find(f.as_str()) {
        Some(at) => {
            rest = &rest[at + f.len()..];
            true
        }
        None => false,
    })
}

fn rust_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

#[test]
fn every_concrete_hint_has_an_example_it_fixes_and_no_hint_is_missing_one() {
    let mut printed = String::new();
    let mut wrong = Vec::new();
    for c in cases() {
        let before = check(&c.name, &c.bad, c.edition2);
        if !before.contains(&c.hint) {
            wrong.push(format!(
                "{}: không thấy lời nhắc `{}`:\n{before}",
                c.name, c.hint
            ));
        }
        let after = check(&c.name, &c.fix, c.edition2);
        if !after.contains("phán quyết green") {
            wrong.push(format!("{}: làm theo lời nhắc vẫn đỏ:\n{after}", c.name));
        }
        printed.push_str(&before);
        printed.push('\n');
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));

    let exempt: Vec<&str> = include_str!("hints_exempt.txt")
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for name in CRATES {
        rust_files(&root.join(name).join("src"), &mut files);
    }
    let mut missing = Vec::new();
    let mut used = vec![false; exempt.len()];
    for file in files {
        let src = std::fs::read_to_string(&file)
            .unwrap()
            .replace("\r\n", "\n");
        for lit in literals(&src).iter().filter(|l| is_hint(l)) {
            if let Some(k) = exempt.iter().position(|e| lit.contains(e)) {
                used[k] = true;
            } else if !printed.lines().any(|line| printed_in(lit, line)) {
                missing.push(format!("{}: {lit}", file.display()));
            }
        }
    }
    missing.sort();
    assert!(
        missing.is_empty(),
        "lời nhắc chưa có ví dụ trong hints.txt (hoặc ghi vào hints_exempt.txt kèm lý do):\n{}",
        missing.join("\n")
    );
    let stale: Vec<_> = exempt.iter().zip(&used).filter(|(_, u)| !**u).collect();
    assert!(
        stale.is_empty(),
        "dòng thừa trong hints_exempt.txt: {stale:?}"
    );
}
