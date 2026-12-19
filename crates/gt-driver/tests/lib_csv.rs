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

fn encode(s: &str, sep: char) -> String {
    if s.contains([sep, '"', '\r', '\n']) || s.trim_ascii() != s {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.into()
    }
}
// Đọc lại dòng chuẩn hoá, xử lý cặp ngoặc bằng peek.
fn decode(line: &str, sep: char) -> Vec<String> {
    let mut it = line.strip_suffix("\r\n").unwrap().chars().peekable();
    let mut row = vec![];
    let mut cell = String::new();
    let mut quoted = false;
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                it.next();
                cell.push(c);
            }
            '"' => quoted = !quoted,
            _ if c == sep && !quoted => row.push(std::mem::take(&mut cell)),
            _ => cell.push(c),
        }
    }
    assert!(!quoted);
    row.push(cell);
    row
}
#[test]
fn csv_roundtrip_and_errors() {
    let dir = lib_temp::TempDir::new("csv");
    let mut rng = Rng(712934);
    let mut counts = [0; 8];
    for seed in 0..32 {
        let sep = [',', ';', '\t', '|'][seed % 4];
        let b = sep as u8;
        let pool = [
            "", "a", "é中", ",", "\"", "\n", "\r\n", " a", "x ", ";", "\t", "|", "\r",
        ];
        let mut data = String::new();
        let mut checks = String::new();
        let mut writes = String::new();
        let mut expected = String::new();
        for r in 0..2 {
            let mut row: Vec<String> = (0..3)
                .map(|_| {
                    (0..rng.below(5))
                        .map(|_| pool[rng.below(pool.len() as u64) as usize])
                        .collect()
                })
                .collect();
            if seed == 0 && r == 0 {
                row = vec![" a".into(), "x\"y,\n".into(), "".into()];
            }
            let raw: Vec<_> = row.iter().map(|s| encode(s, sep)).collect();
            let line = raw.join(&sep.to_string());
            data.push_str(&line);
            if r == 0 || seed % 3 == 0 {
                data.push_str(if seed % 2 == 0 { "\r\n" } else { "\n" });
            }
            let record = format!("{line}\r\n");
            assert_eq!(decode(&record, sep), row);
            expected.push_str(&record);
            expected.push_str(&raw[0]);
            let arr = row
                .iter()
                .map(|s| format!("{s:?}.as_bytes()"))
                .collect::<Vec<_>>()
                .join(",");
            writes += &format!(
                "row{r} ≔ [{arr}]; csv::write_record_into(&!v,&row{r}[..3usize],{b}u8); csv::write_field_into(&!v,{:?}.as_bytes(),{b}u8);\n",
                row[0]
            );
            checks += &format!("⎇ csv::fields(&t,{r}usize) != 3usize {{ ⏎ 4u64; }} ⇝ {{ }}\n");
            for (f, s) in row.iter().enumerate() {
                let args = format!("&t,{r}usize,{f}usize");
                checks += &format!(
                    r#"
 ⌥ csv::field_raw({args}) {{ None ↦ {{ ⏎ 5u64; }}, Some(x) ↦ {{ ⎇ ¬same(x,{:?}) {{ ⏎ 6u64; }} ⇝ {{ }} }} }}
 ⎇ ¬csv::field_eq({args},{s:?}) ∨ csv::field_eq({args},"wrong") {{ ⏎ 7u64; }} ⇝ {{ }}
 v.truncate(0usize);
 ⎇ ¬csv::field_into({args},&!v) ∨ ¬same(v.as_slice(),{s:?}) {{ ⏎ 8u64; }} ⇝ {{ }}
"#,
                    raw[f]
                );
            }
        }
        let mut bad = String::new();
        if seed == 0 {
            for (i, (s, pos, kind)) in [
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
                ("\"\";", 2, "CharAfterQuote"),
                (",\"\"x", 3, "CharAfterQuote"),
                ("\"a\n\"z", 4, "CharAfterQuote"),
                ("", 0, "BadSeparator"),
                ("", 0, "BadUtf8"),
                ("", 0, "BadSeparator"),
                ("", 0, "BadSeparator"),
                ("", 0, "BadSeparator"),
            ]
            .iter()
            .enumerate()
            {
                let arg = if i == 16 {
                    "&invalid[..1usize]".into()
                } else {
                    format!("{s:?}.as_bytes()")
                };
                let sep_ = [34, 44, 13, 10, 128].get(i.wrapping_sub(15)).unwrap_or(&44);
                bad += &format!(
                    "⌥ csv::parse(&ar,{arg},{sep_}u8) {{ Ok(_) ↦ {{ ⏎ 10u64; }}, Err(e) ↦ {{ ⎇ e.pos != {pos}usize {{ ⏎ 11u64; }} ⇝ {{ }} ⌥ e.kind {{ csv::CsvErrorKind::{kind} ↦ {{ }}, _ ↦ {{ ⏎ 12u64; }} }} }} }}\n"
                );
            }
            bad += r#"⌥ csv::parse(&ar,"".as_bytes(),44u8) { Err(_) ↦ { ⏎ 13u64; }, Ok(z) ↦ { ⎇ csv::records(&z) != 0usize { ⏎ 14u64; } ⇝ { } } }"#;
        }
        let src = format!(
            r#"ƒ same(x: &[u8], y: &str) → bool ! ∅ {{ x.len() == y.len() ∧ x.starts_with(y.as_bytes()) }}
ƒ main() → u64 ! {{mem}} {{
 ar ≔ Arena::new();
 invalid ≔ [255u8];
 {bad}
 μv ≔ Vec::new(&ar);
 {writes}
 ⎇ ¬same(v.as_slice(),{expected:?}) {{ ⏎ 2u64; }} ⇝ {{ }}
 ⌥ csv::parse(&ar,{data:?}.as_bytes(),{b}u8) {{ Err(_) ↦ 3u64, Ok(t) ↦ {{
 ⎇ csv::records(&t) != 2usize ∨ csv::fields(&t,2usize) != 0usize ∨ csv::field_into(&t,0usize,3usize,&!v) {{ ⏎ 9u64; }} ⇝ {{ }}
 {checks}
 1u64 }} }}
}}"#
        );
        run(&dir, &src, seed);
        for (count, name) in counts.iter_mut().zip(
            "parse records fields field_raw field_into field_eq write_field_into write_record_into"
                .split_whitespace(),
        ) {
            *count += usize::from(src.contains(&format!("csv::{name}(")));
        }
    }
    assert!(counts.iter().all(|n| *n >= 30));
}
fn run(dir: &lib_temp::TempDir, src: &str, seed: usize) {
    let want = 1u64;
    let mut res = check(&inputs(src), &Options::default()).expect("đầu vào hợp lệ");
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
        let seconds = 30;
        let r =
            gt_driver::native::run_exe_timeout(&exe, Some(std::time::Duration::from_secs(seconds)));
        assert_eq!(r.end, RunEnd::Normal, "#{seed}: exe {:?}", r.end);
        let got: Option<u64> = r.value.as_deref().and_then(|v| v.trim().parse().ok());
        assert_eq!(got, Some(want), "#{seed}: exe LLVM ≠ mô hình\n{src}");
    }
    let mir = gt_driver::runner::run_main(res.take_gated().unwrap());
    assert_eq!(mir.end, RunEnd::Normal);
    assert!(
        mir.value.as_deref().unwrap().starts_with("Int(1,"),
        "{:?}",
        mir.value
    );
}
