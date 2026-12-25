//! So mô hình CSV với MIR và exe LLVM sau check.
#![cfg(feature = "llvm")]

#[path = "support/lib_temp.rs"]
mod lib_temp;
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;

const STD: &str = include_str!("../../../lib/std/src/std.gt");
const STD_ORD: &str = include_str!("../../../lib/std/src/std_ord.gt");
const STD_ORD_INT: &str = include_str!("../../../lib/std/src/std_ord_int.gt");

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn inputs(main: &str) -> Vec<SourceInput> {
    [
        ("std.gt", STD),
        ("std_ord.gt", STD_ORD),
        ("std_ord_int.gt", STD_ORD_INT),
        ("csv.gt", include_str!("../../../lib/csv/src/csv.gt")),
        ("main.gt", main),
    ]
    .iter()
    .map(|(n, t)| SourceInput {
        name: (*n).to_string(),
        text: (*t).to_string(),
    })
    .collect()
}

fn lit(s: &str) -> String {
    format!("{s:?}")
}
fn encode(s: &str, sep: char) -> String {
    let ws = [' ', '\t', '\n', '\r'];
    if s.contains([sep, '"', '\r', '\n']) || s.starts_with(ws) || s.ends_with(ws) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.into()
    }
}

// Đọc CSV hợp lệ, giữ cả lát thô để kiểm field_raw.
fn decode(data: &str, sep: char) -> Vec<Vec<(&str, String)>> {
    #[derive(Clone, Copy)]
    enum State {
        Start,
        Plain,
        Quoted,
        Closed,
    }
    use State::*;
    let mut rows = vec![];
    let mut row = vec![];
    let mut cell = String::new();
    let mut state = Start;
    let mut start = 0;
    let mut it = data.char_indices();
    while let Some((i, c)) = it.next() {
        match (state, c) {
            (Start, '"') => state = Quoted,
            (Quoted, '"') => state = Closed,
            (Quoted, _) => cell.push(c),
            (Closed, '"') => {
                cell.push('"');
                state = Quoted;
            }
            _ if c == sep || matches!(c, '\r' | '\n') => {
                row.push((&data[start..i], std::mem::take(&mut cell)));
                start = i + 1;
                if c != sep {
                    if c == '\r' {
                        assert_eq!(it.next(), Some((start, '\n')));
                        start += 1;
                    }
                    rows.push(std::mem::take(&mut row));
                }
                state = Start;
            }
            (Closed, _) | (_, '"') => panic!("CSV sai tại {i}"),
            _ => {
                cell.push(c);
                state = Plain;
            }
        }
    }
    assert!(!matches!(state, Quoted));
    if start < data.len() || !row.is_empty() {
        row.push((&data[start..], cell));
        rows.push(row);
    }
    rows
}

fn error(arg: &str, sep: u8, pos: usize, kind: &str) -> String {
    format!(
        "⌥ csv::parse(&ar,{arg},{sep}u8) {{ Ok(_) ↦ {{ ⏎ 10u64; }}, Err(e) ↦ {{ ⎇ e.pos != {pos}usize {{ ⏎ 11u64; }} ⇝ {{ }} ⌥ e.kind {{ csv::CsvErrorKind::{kind} ↦ {{ }}, _ ↦ {{ ⏎ 12u64; }} }} }} }}"
    )
}
fn errors(sep: char) -> Vec<String> {
    let mut bad = Vec::new();
    for (s, pos, kind) in [
        ("\"", 1, "UnclosedQuote"),
        ("\"a", 2, "UnclosedQuote"),
        ("a,\"", 3, "UnclosedQuote"),
        ("\"\"\"", 3, "UnclosedQuote"),
        ("\"a\n", 3, "UnclosedQuote"),
        ("a\"", 1, "QuoteInUnquoted"),
        ("a,b\"", 3, "QuoteInUnquoted"),
        (" \"", 1, "QuoteInUnquoted"),
        ("中\"", 3, "QuoteInUnquoted"),
        ("\nx\"", 2, "QuoteInUnquoted"),
        ("\"\"x", 2, "CharAfterQuote"),
        ("\"x\" ", 3, "CharAfterQuote"),
        ("\"\"!", 2, "CharAfterQuote"),
        (",\"\"x", 3, "CharAfterQuote"),
        ("\"a\n\"z", 4, "CharAfterQuote"),
        ("a\rb", 1, "BadLineEnding"),
        ("a\r", 1, "BadLineEnding"),
        ("a,b\r", 3, "BadLineEnding"),
        ("x\r\ny\rz", 4, "BadLineEnding"),
    ] {
        let input = s.replace(',', &sep.to_string());
        bad.push(error(
            &format!("{}.as_bytes()", lit(&input)),
            sep as u8,
            pos,
            kind,
        ));
    }
    bad
}

fn invalid(group: usize) -> Vec<String> {
    let mut bad = Vec::new();
    for sep in [34, 13, 10, 128] {
        bad.push(error("\"\".as_bytes()", sep, 0, "BadSeparator"));
    }
    let cases: &[&[u8]] = &[
        &[0xff],
        &[0x80],
        &[0xbf],
        &[0xc0, 128],
        &[0xc1, 191],
        &[0xe0, 128, 128],
        &[0xf0, 128, 128, 128],
        &[0xed, 160, 128],
        &[0xf4, 144, 128, 128],
        &[0xf5, 128, 128, 128],
        &[0xc3],
        &[0xe4, 184],
        &[0xf0, 159, 152],
        &[0xc2, 127],
        &[0xdf, 192],
        &[0xe4, 128, 127],
        &[0xf1, 128, 192, 128],
        &[0xf1, 128, 128, 127],
    ];
    for bytes in cases {
        let contexts = [("a", ""), ("\"a", "b\""), ("a", "b"), ("\"a", "")];
        let (pre, post) = contexts[group];
        let input = [pre.as_bytes(), bytes, post.as_bytes()].concat();
        let pos = std::str::from_utf8(&input).unwrap_err().valid_up_to();
        assert_eq!(pos, pre.len());
        let arr = input
            .iter()
            .map(|x| format!("{x}u8"))
            .collect::<Vec<_>>()
            .join(",");
        bad.push(format!(
            "invalid ≔ [{arr}]; {}",
            error(
                &format!("&invalid[..{}usize]", input.len()),
                44,
                pos,
                "BadUtf8"
            )
        ));
    }
    bad
}

#[test]
fn csv_roundtrip_and_errors() {
    let dir = lib_temp::TempDir::new("csv");
    let mut rng = Rng(712934);
    let mut counts = [0; 8];
    for seed in 0..42 {
        let sep = if seed == 0 {
            '\x7f'
        } else {
            [',', ';', '\t', '|'][seed % 4]
        };
        let b = sep as u8;
        let pool = [
            "", "a", "é中", ",", "\"", "\n", "\r\n", " a", "x ", ";", "\t", "|", "\r", "\x0b",
            "\x0c", "😀",
        ];
        let mut data = String::new();
        let mut original = vec![];
        let mut writes = String::new();
        let mut expected = String::new();
        let mut first = String::new();
        let mut singles = vec![];
        let n = if seed == 0 { 2 } else { rng.below(7) };
        for r in 0..n {
            let mut row: Vec<String> = (0..1 + rng.below(5))
                .map(|_| {
                    (0..rng.below(5))
                        .map(|_| pool[rng.below(pool.len() as u64) as usize])
                        .collect()
                })
                .collect();
            if seed == 0 {
                row = if r == 0 {
                    vec![
                        "\x7f\u{80}\u{7ff}\u{800}\u{ffff}😀\u{10ffff}".into(),
                        "\x0b".into(),
                        "\x0c".into(),
                        "x\"y".into(),
                    ]
                } else {
                    vec!["".into()]
                };
            } else if rng.below(6) == 0 {
                row = vec![String::new()];
            }
            let width = row.len();
            let raw: Vec<_> = row.iter().map(|s| encode(s, sep)).collect();
            let line = if width == 1 && row[0].is_empty() {
                String::from("\"\"")
            } else {
                raw.join(&sep.to_string())
            };
            expected += &format!("{line}\r\n");
            first += &format!("{}\n", raw[0]);
            singles.push(vec![row[0].clone()]);
            if seed % 2 == 1 {
                // Sinh riêng, bọc mọi ô kể cả ô không cần ngoặc.
                for (j, s) in row.iter().enumerate() {
                    if j > 0 {
                        data.push(sep);
                    }
                    data.push('"');
                    for c in s.chars() {
                        data.push(c);
                        if c == '"' {
                            data.push(c);
                        }
                    }
                    data.push('"');
                }
            } else {
                data += &line;
            }
            if r + 1 < n || line.is_empty() || rng.below(2) == 0 {
                data += if rng.below(2) == 0 { "\r\n" } else { "\n" };
            }
            let arr = row
                .iter()
                .map(|s| format!("{}.as_bytes()", lit(s)))
                .collect::<Vec<_>>()
                .join(",");
            writes += &format!(
                "row{r} ≔ [{arr}]; csv::write_record_into(&!v,&row{r}[..{width}usize],{b}u8); csv::write_field_into(&!single,{}.as_bytes(),{b}u8); single.push(10u8);\n",
                lit(&row[0])
            );
            original.push(row);
        }
        if seed == 0 {
            data += "\n\n";
        }
        if seed == 3 {
            data += "\r\n\"abc\"|\"\"|\"a\"\"b\"|\" \"\n\"x\"|\n\n";
        }
        let rows = decode(&data, sep);
        let nr = rows.len();
        let mut checks = format!(
            "⎇ csv::records(&t) != {nr}usize ∨ csv::fields(&t,{nr}usize) != 0usize ∨ csv::fields(&t,99usize) != 0usize {{ ⏎ 9u64; }} ⇝ {{ }}\n"
        );
        for (r, row) in rows.iter().enumerate() {
            let width = row.len();
            checks +=
                &format!("⎇ csv::fields(&t,{r}usize) != {width}usize {{ ⏎ 4u64; }} ⇝ {{ }}\n");
            for (f, (raw, s)) in row.iter().enumerate() {
                let args = format!("&t,{r}usize,{f}usize");
                let longer = lit(&format!("{s}!"));
                let s = lit(s);
                checks += &format!(
                    "⎇ ¬verify({args},&!v,{},{s},{longer}) {{ ⏎ 7u64; }} ⇝ {{ }}\n",
                    lit(raw)
                );
            }
        }
        let mut missing = String::new();
        for (r, f) in [(nr, 0), (0, rows.first().map_or(0, Vec::len))] {
            let args = format!("&t,{r}usize,{f}usize");
            missing += &format!(
                r#"
 ⌥ csv::field_raw({args}) {{ None ↦ {{ }}, Some(_) ↦ {{ ⏎ 15u64; }} }}
 ⎇ csv::field_eq({args},"") ∨ csv::field_into({args},&!v) ∨ ¬same(v.as_slice(),"A") {{ ⏎ 16u64; }} ⇝ {{ }}
 "#
            );
        }
        let mut bad = Vec::new();
        if seed < 4 {
            bad = errors(if seed == 0 { ',' } else { sep });
            bad.extend(invalid(seed));
        }
        let mut helpers = String::new();
        let mut calls = String::new();
        for (i, line) in bad.iter().enumerate() {
            helpers +=
                &format!("ƒ case{i}() → u64 ! {{mem}} {{ ar ≔ Arena::new(); {line} 1u64 }}\n");
            calls += &format!("⎇ case{i}() != 1u64 {{ ⏎ {}u64; }} ⇝ {{ }}\n", 100 + i);
        }
        let generated = format!(
            r#"
 {writes}
 out.write_bytes(v.as_slice());
 out.write_bytes(single.as_slice());
 ⎇ ¬same(v.as_slice(),{}) ∨ ¬same(single.as_slice(),{}) {{ ⏎ 2u64; }} ⇝ {{ }}
 ⌥ csv::parse(&ar,{}.as_bytes(),{b}u8) {{ Err(_) ↦ 3u64, Ok(t) ↦ {{
 {checks}
 v.truncate(0usize);
 v.push(65u8);
 {missing}
 1u64 }} }}
 "#,
            lit(&expected),
            lit(&first),
            lit(&data)
        );
        let verify = if rows.is_empty() {
            ""
        } else {
            r#"
ƒ verify<'a,'b>(t: &csv::Table<'a>, r: usize, f: usize, v: &!Vec<'b,u8>, raw: &str, s: &str, longer: &str) → bool ! {mem} {
 ⌥ csv::field_raw(t,r,f) { None ↦ { ⏎ false; }, Some(x) ↦ { ⎇ ¬same(x,raw) { ⏎ false; } ⇝ { } } }
 ⎇ ¬csv::field_eq(t,r,f,s) ∨ csv::field_eq(t,r,f,longer) ∨ csv::field_eq(t,r,f,"wrong") { ⏎ false; } ⇝ { }
 v.truncate(0usize);
 csv::field_into(t,r,f,v) ∧ same(v.as_slice(),s)
}
"#
        };
        let src = format!(
            r#"{helpers}{verify}ƒ same(x: &[u8], y: &str) → bool ! ∅ {{ x.len() == y.len() ∧ x.starts_with(y.as_bytes()) }}
ƒ main() → u64 ! {{mem,io}} {{
 ar ≔ Arena::new();
 out ≔ root_out();
 {calls}
 μv ≔ Vec::new(&ar);
 μsingle ≔ Vec::new(&ar);
 {generated}
}}"#
        );
        let bytes = run(&dir, &src, seed);
        let stdout = std::str::from_utf8(&bytes).unwrap();
        let (records, fields) = stdout.split_at(expected.len());
        for (actual, want) in [(records, original), (fields, singles)] {
            let got: Vec<Vec<String>> = decode(actual, sep)
                .into_iter()
                .map(|row| row.into_iter().map(|(_, s)| s).collect())
                .collect();
            assert_eq!(got, want);
        }
        if seed > 0 && seed != 3 && n > 0 {
            // Chỉ đếm lời gọi sinh từ dữ liệu, trước khối kiểm ô thiếu.
            let (dynamic, _) = generated.split_once(&missing).unwrap();
            let dynamic = format!("{dynamic}{verify}");
            let names = [
                "parse",
                "records",
                "fields",
                "field_raw",
                "field_into",
                "field_eq",
                "write_field_into",
                "write_record_into",
            ];
            for (count, name) in counts.iter_mut().zip(names) {
                *count += usize::from(dynamic.contains(&format!("csv::{name}(")));
            }
        }
    }
    eprintln!("phủ {counts:?}");
    assert!(counts.iter().all(|n| *n >= 30), "{counts:?}");
}
fn run(dir: &lib_temp::TempDir, src: &str, seed: usize) -> Vec<u8> {
    let want = 1u64;
    let stdout;
    let res = check(&inputs(src), &Options::default()).expect("đầu vào hợp lệ");
    let codes: Vec<String> = res
        .report
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str().starts_with('E'))
        .map(|d| format!("{}: {}", d.code.as_str(), d.message))
        .collect();
    assert!(codes.is_empty(), "#{seed}: gritc từ chối: {codes:?}\n{src}");
    assert!(res.verdict.allows_output(), "#{seed}: cổng đóng");

    {
        use gt_driver::pipeline::{attestation, mir_dump};
        let att = {
            let art = res.open_gate().expect("cổng mở");
            attestation(&res, &mir_dump(art))
        };
        let exe = dir.join(format!("enc{seed}.exe"));
        gt_driver::native::build_exe_profile(
            res.open_gate().expect("cổng"),
            &exe,
            true,
            &att,
            gt_codegen_llvm::Opt::Dev,
        )
        .unwrap_or_else(|e| panic!("#{seed}: backend lỗi: {e}"));
        let result = dir.join("result");
        std::fs::write(&result, "").unwrap();
        let path = dir.join("bytes");
        let mut child = std::process::Command::new(exe)
            .env("GRITRT_RESULT_FILE", &result)
            .stdout(std::fs::File::create(&path).unwrap())
            .spawn()
            .unwrap();
        let start = std::time::Instant::now();
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert!(status.success(), "#{seed}: {status}");
                break;
            }
            if start.elapsed().as_secs() >= 30 {
                let _ = child.kill();
                let _ = child.wait();
                panic!("#{seed}: quá hạn");
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(
            std::fs::read_to_string(result).unwrap().trim(),
            want.to_string(),
            "#{seed}"
        );
        stdout = std::fs::read(path).unwrap();
    }
    // MIR chưa hỗ trợ root_out. Giữ nguyên các phép so byte, chỉ bỏ xuất stdout.
    let quiet = src
        .replace("out ≔ root_out();", "")
        .replace("out.write_bytes(v.as_slice());", "")
        .replace("out.write_bytes(single.as_slice());", "")
        .replace("mem,io", "mem");
    let mut interp = check(&inputs(&quiet), &Options::default()).unwrap();
    let mir = gt_driver::runner::run_main(interp.take_gated().unwrap());
    assert_eq!(mir.end, RunEnd::Normal);
    assert!(
        mir.value.as_deref().unwrap().starts_with("Int(1,"),
        "{:?}",
        mir.value
    );
    stdout
}

#[test]
fn drvx_csv_separator() {
    for call in [
        r#"csv::write_field_into(&!v,"a".as_bytes(),34u8)"#,
        r#"csv::write_record_into(&!v,&parts[..0usize],128u8)"#,
    ] {
        let src = format!(
            r#"ƒ main() → u64 ! {{mem}} {{
 ar ≔ Arena::new();
 μv ≔ Vec::new(&ar);
 parts ≔ ["a".as_bytes()];
 {call};
 0u64
}}"#
        );
        let mut res = check(&inputs(&src), &Options::default()).unwrap();
        let mir = gt_driver::runner::run_main(res.take_gated().unwrap());
        assert_eq!(mir.end, RunEnd::Aborted("precondition".into()));
    }
}
