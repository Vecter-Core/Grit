//! Khi tắt llvm, bỏ qua toàn bộ test JSON vì MIR chưa mô phỏng Arena.
//! MIR chưa mô phỏng Arena. So serde_json và exe LLVM sau cổng check.
#![cfg(feature = "llvm")]
#[cfg(feature = "llvm")]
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
        ("json.gt", include_str!("../../../lib/json/src/json.gt")),
        ("main.gt", main),
    ]
    .iter()
    .map(|(n, t)| SourceInput {
        name: (*n).to_string(),
        text: (*t).to_string(),
    })
    .collect()
}
#[test]
fn json_rust_oracle() {
    #[cfg(feature = "llvm")]
    let dir = lib_temp::TempDir::new("json_rust_oracle");
    let mut rng = Rng(141324);
    let names = "parse root kind len child key_at value_at object_get as_bool as_f64 as_i64 string_into write_doc_into write_string_into";
    let mut counts = [0; 14];
    let cases = [
        "",
        " ",
        "[",
        "{",
        "[1,]",
        "{\"a\":1,}",
        "01",
        "-",
        "1.",
        ".1",
        "1e",
        "1e+",
        "NaN",
        "+1",
        "true false",
        "nullx",
        "/*x*/0",
        "[1 2]",
        "{a:1}",
        "[}",
        "{\"a\" 1}",
        "\"\\x\"",
        "\"\\ud800\"",
        "\"\\udfff\"",
        "\"\\ud800\\ud800\"",
        "\"\\uZZZZ\"",
        "\"\n\"",
        "\"abc",
        "\u{feff}0",
        "\u{b}0",
        "true",
        "false",
        "null",
        "-0",
        "1e-2",
        "0.1",
        "[]",
        "{}",
        " [ ] ",
        "\"中\"",
        "\"\\u0000\"",
        "\"\\uD834\\uDD1E\"",
        "{\"a\":1,\"a\":2}",
        "-01",
        "Infinity",
        "[,,]",
        "[,]",
        "1.e2",
    ];
    for seed in 0..32 {
        let num = match seed {
            0 => i64::MIN.to_string(),
            1 => i64::MAX.to_string(),
            2 => "9223372036854775808".into(),
            3 => "-9223372036854775809".into(),
            4 => "-0".into(),
            _ if seed % 2 == 0 => format!("{}.{}e-8", rng.below(900), rng.below(999)),
            _ => rng.next().to_string(),
        };
        let ws = [" ", "\n", "\r\t", ""][rng.below(4) as usize];
        let depth = rng.below(5) as usize;
        let flag = rng.below(2) == 1;
        let text = [r"中\n\uD834\uDD1E", r#"a b\"\\\t\u00DF"#, r"\b\f\r\u20ac😀"][seed % 3];
        let render = |ws: &str| {
            let mut tree = format!(r#"{{"\u0061":{ws}[{flag},{ws}{num},"{text}",null]}}"#);
            for _ in 0..depth {
                tree = format!("[{ws}{tree}]");
            }
            tree
        };
        let tree = render(ws);
        let compact = render("");
        let model: serde_json::Value = serde_json::from_str(&tree).unwrap();
        let mut m = &model;
        let mut checks = String::new();
        let mut expect =
            |expr: String| checks.push_str(&format!("⎇ ¬({expr}) {{ ⏎ false; }} ⇝ {{ }}\n"));
        expect("d.root() == 0usize".into());
        for n in 0..depth {
            expect(format!(
                "⌥ d.kind({n}usize) {{ Some(json::Kind::Array) ↦ true, _ ↦ false }}"
            ));
            m = &m[0];
            expect(format!(
                "d.len({n}usize) == 1usize ∧ d.child({n}usize,0usize).unwrap_or(99usize) == {}usize",
                n + 1
            ));
        }
        let a = depth + 2;
        let vals = &m["a"];
        for (i, k) in [
            "Object", "String", "Array", "Bool", "Number", "String", "Null",
        ]
        .iter()
        .enumerate()
        {
            expect(format!(
                "⌥ d.kind({}usize) {{ Some(json::Kind::{k}) ↦ true, _ ↦ false }}",
                depth + i
            ));
        }
        for (method, arg, index) in [
            ("key_at", "0usize", a - 1),
            ("value_at", "0usize", a),
            ("object_get", "\"a\"", a),
        ] {
            expect(format!(
                "d.{method}({depth}usize,{arg}).unwrap_or(99usize) == {index}usize"
            ));
        }
        expect(format!(
            "d.len({depth}usize) == 1usize ∧ d.len({a}usize) == 4usize ∧ d.child({a}usize,3usize).unwrap_or(99usize) == {}usize",
            a + 4
        ));
        expect(format!(
            "⌥ d.as_bool({}usize) {{ Some(x) ↦ x == {}, None ↦ false }}",
            a + 1,
            vals[0]
        ));
        expect(format!(
            "⌥ d.as_f64({}usize) {{ Some(x) ↦ x.to_bits() == {}u64, None ↦ false }}",
            a + 2,
            num.parse::<f64>().unwrap().to_bits()
        ));
        let pat = match num.parse::<i64>() {
            Ok(i64::MIN) => "Some(x) ↦ x == -9223372036854775807i64 - 1i64, None ↦ false".into(),
            Ok(x) => format!("Some(x) ↦ x == {x}i64, None ↦ false"),
            Err(_) => "None ↦ true, _ ↦ false".into(),
        };
        expect(format!("⌥ d.as_i64({}usize) {{ {pat} }}", a + 2));
        expect(format!("d.string_into({}usize,&!v)", a + 3));
        let decoded = vals[2].as_str().unwrap();
        expect(format!(
            "v.len() == {}usize ∧ v.as_slice().starts_with({decoded:?}.as_bytes())",
            decoded.len()
        ));
        expect("d.kind(999usize).is_none() ∧ d.child(0usize,999usize).is_none()".into());
        let mut extra = String::new();
        for (i, s) in cases.iter().enumerate().filter(|(i, _)| i % 32 == seed) {
            let ok = serde_json::from_str::<serde_json::Value>(s).is_ok();
            let err = match i {
                2 | 6 | 7 => "e.pos == 1usize",
                4 => "e.pos == 3usize",
                _ => "true",
            };
            extra.push_str(&format!("⎇ ¬(⌥ json::parse(&ar,{s:?}.as_bytes()) {{ Ok(_) ↦ {ok}, Err(e) ↦ {} ∧ {err} }}) {{ ⏎ 2u64; }} ⇝ {{ }}",!ok));
        }
        if seed == 0 {
            extra.push_str(r#"⎇ ¬(⌥ json::parse(&ar,"{\"\\u0061\":1,\"a\":2}".as_bytes()) { Ok(obj_) ↦ obj_.object_get(0usize,"a").unwrap_or(0usize) == 2usize, Err(_) ↦ false }) { ⏎ 11u64; } ⇝ { }"#);
            extra.push_str(
                "bad ≔ [34u8,255u8,34u8]; ⎇ json::parse(&ar,&bad[..]).is_ok() { ⏎ 3u64; } ⇝ { }",
            );
        }
        if seed < 2 {
            let deep = format!("{}{}", "[".repeat(512 + seed), "]".repeat(512 + seed));
            extra.push_str(&format!(
                "⎇ ¬(⌥ json::parse(&ar,{deep:?}.as_bytes()) {{ Ok(_) ↦ {}, Err(e) ↦ {} ∧ e.pos == 512usize ∧ (⌥ e.kind {{ json::ErrorKind::TooDeep ↦ true, _ ↦ false }}) }}) {{ ⏎ 4u64; }} ⇝ {{ }}",
                seed == 0, seed == 1
            ));
        }
        let src = format!(
            r#"ƒ verify<'a>(d: &json::Doc<'a>, ar: &'a Arena) → bool ! {{mem}} {{
 μv ≔ Vec::new(ar);
 {checks}
 true
}}
ƒ main() → u64 ! {{mem}} {{
 μar ≔ Arena::new();
 {extra}
 μout ≔ Vec::new(&ar);
 json::write_string_into(&!out,{decoded:?});
 ⎇ out.len() != {qlen}usize ∨ ¬out.as_slice().starts_with({quoted:?}.as_bytes()) {{ ⏎ 5u64; }} ⇝ {{ }}
 out.truncate(0usize);
 ⌥ json::parse(&ar,{tree:?}.as_bytes()) {{
 Err(_) ↦ 6u64, Ok(doc_) ↦ {{
 ⎇ ¬verify(&doc_,&ar) {{ ⏎ 7u64; }} ⇝ {{ }}
 json::write_doc_into(&!out,&doc_,0usize);
 ⎇ out.len() != {size}usize ∨ ¬out.as_slice().starts_with({compact:?}.as_bytes()) {{ ⏎ 8u64; }} ⇝ {{ }}
 ⌥ json::parse(&ar,out.as_slice()) {{ Err(_) ↦ 9u64, Ok(copy_) ↦ ⎇ verify(&copy_,&ar) {{ 1u64 }} ⇝ {{ 10u64 }} }}
 }}
 }}
}}"#,
            qlen = vals[2].to_string().len(),
            quoted = vals[2].to_string(),
            size = compact.len()
        );
        run(
            #[cfg(feature = "llvm")]
            &dir,
            &src,
            seed,
        );
        for (n, name) in counts.iter_mut().zip(names.split_whitespace()) {
            let main = src.split_once("ƒ main()").unwrap().1;
            let called = main.contains(&format!("json::{name}("))
                || (main.contains("verify(&doc_,&ar)") && checks.contains(&format!("d.{name}(")));
            *n += usize::from(called);
        }
    }
    assert!(counts.iter().all(|n| *n >= 30));
}
fn run(#[cfg(feature = "llvm")] dir: &lib_temp::TempDir, src: &str, seed: usize) {
    let want = 1u64;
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
    #[cfg(feature = "llvm")]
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
}
