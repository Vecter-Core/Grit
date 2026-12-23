//! Khi tắt llvm, bỏ qua toàn bộ test JSON vì MIR chưa mô phỏng Arena.
//! So serde_json và exe LLVM sau cổng check.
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

use serde_json::Value;

fn branch(r: &mut Rng, depth: usize) -> Value {
    let kind = r.below(if depth == 0 { 4 } else { 7 });
    let n = r.below(4);
    match kind {
        0 => Value::Null,
        1 => Value::Bool(r.below(2) == 1),
        2 => Value::from(r.below(500)),
        3 => Value::from("é中"),
        4 => Value::Object(
            (0..n)
                .map(|i| (format!("k{i}"), branch(r, depth - 1)))
                .collect(),
        ),
        _ => Value::Array((0..n).map(|_| branch(r, depth - 1)).collect()),
    }
}

// So từng thành phần thay vì băm để tránh va chạm.
fn walk(m: &Value, next: &mut usize, check: &mut impl FnMut(String)) {
    let n = *next;
    *next += 1;
    let kind = match m {
        Value::Null => "Null",
        Value::Bool(b) => {
            check(format!("d.as_bool({n}usize) == Some({b})"));
            "Bool"
        }
        Value::Number(x) => {
            check(format!("d.as_i64({n}usize) == Some({x}i64)"));
            "Number"
        }
        Value::String(x) => {
            check(format!(
                "d.string_into({n}usize,&!v) ∧ v.len() == {}usize ∧ v.as_slice().starts_with({x:?}.as_bytes())",
                x.len()
            ));
            check("clear_(&!v)".into());
            "String"
        }
        Value::Array(a) => {
            check(format!("d.len({n}usize) == {}usize", a.len()));
            for (i, v) in a.iter().enumerate() {
                check(format!("d.child({n}usize,{i}usize) == Some({next}usize)"));
                walk(v, next, check);
            }
            "Array"
        }
        Value::Object(o) => {
            check(format!("d.len({n}usize) == {}usize", o.len()));
            for (i, (k, v)) in o.iter().enumerate() {
                check(format!("d.key_at({n}usize,{i}usize) == Some({next}usize)"));
                walk(&Value::String(k.clone()), next, check);
                check(format!(
                    "d.value_at({n}usize,{i}usize) == Some({next}usize) ∧ d.object_get({n}usize,{k:?}) == Some({next}usize)"
                ));
                walk(v, next, check);
            }
            "Object"
        }
    };
    check(format!(
        "⌥ d.kind({n}usize) {{ Some(json::Kind::{kind}) ↦ true, _ ↦ false }}"
    ));
}

#[test]
fn json_rust_oracle() {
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
        // Tối đa sáu container, kể cả các mảng bao và hai tầng cố định trong sub.
        let depth = rng.below(2) as usize;
        let sub =
            serde_json::json!({"a":[[],{},branch(&mut rng,2-depth)],"b":branch(&mut rng,3-depth)});
        let sub_index = depth + 7;
        let flag = rng.below(2) == 1;
        let text = [
            r#"中\/\n\uD834\uDD1E\" x"#,
            r#"a b\"\\\t\u00DF"#,
            r"\b\f\r\u20ac😀",
        ][seed % 3];
        let render = |ws: &str| {
            let mut tree =
                format!(r#"{{"\u0061":{ws}[{flag},{ws}{num},"{text}",null,{ws}{sub}]}}"#);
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
        // Mỗi điều kiện có mã riêng để tìm lại trong nguồn khi exe sai.
        let mut code = 200;
        let mut expect = |expr: String| {
            code += 1;
            checks.push_str(&format!("⎇ ¬({expr}) {{ ⏎ {code}u64; }} ⇝ {{ }}\n"));
        };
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
            "d.len({depth}usize) == 1usize ∧ d.len({a}usize) == 5usize ∧ d.child({a}usize,3usize).unwrap_or(99usize) == {}usize",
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
        expect(format!(
            r#"d.string_into({}usize,&!v) ∧ v.len() == 1usize ∧ v.as_slice().starts_with("a".as_bytes())"#,
            a - 1
        ));
        expect("clear_(&!v)".into());
        expect(format!("d.string_into({}usize,&!v)", a + 3));
        let decoded = vals[2].as_str().unwrap();
        expect(format!(
            "v.len() == {}usize ∧ v.as_slice().starts_with({decoded:?}.as_bytes())",
            decoded.len()
        ));
        expect("d.kind(999usize).is_none() ∧ d.child(0usize,999usize).is_none()".into());

        expect("clear_(&!v)".into());
        for i in 0..5 {
            expect(format!(
                "d.child({a}usize,{i}usize) == Some({}usize)",
                a + i + 1
            ));
        }
        let mut next = sub_index;
        walk(&vals[4], &mut next, &mut expect);
        expect(format!("d.kind({next}usize).is_none()"));
        let mut extra = String::new();
        if seed == 0 {
            extra.push_str("cut_ ≔ [34u8,240u8,144u8]; ⎇ ¬(⌥ json::parse(&ar,&cut_[..]) { Err(e) ↦ e.pos == 1usize, _ ↦ false }) { ⏎ 26u64; } ⇝ { }");
            for (i, bytes) in [
                &[0xc0u8, 128][..],
                &[193, 191],
                &[224, 128, 128],
                &[224, 159, 128],
                &[237, 160, 128],
                &[240, 128, 128, 128],
                &[240, 143, 128, 128],
                &[244, 144, 128, 128],
                &[245],
                &[245, 128, 128, 128],
                &[226, 130],
                &[128],
            ]
            .iter()
            .enumerate()
            {
                let raw = bytes.iter().map(|b| format!(",{b}u8")).collect::<String>();
                extra.push_str(&format!("bad{i} ≔ [34u8{raw},34u8]; ⎇ ¬(⌥ json::parse(&ar,&bad{i}[..]) {{ Err(e) ↦ e.pos == 1usize, _ ↦ false }}) {{ ⏎ 20u64; }} ⇝ {{ }}"));
            }
            for (s, pos) in [
                ("", 0),
                (" ", 1),
                ("[", 1),
                ("{", 1),
                ("[1,]", 3),
                ("01", 1),
                ("-", 1),
                ("1.", 2),
                ("1e", 2),
                ("1e+", 3),
                ("nulx", 0),
                (" truX", 1),
                ("[falsX]", 1),
                ("\"abc", 4),
                ("\"\\", 2),
                (r#""\x""#, 1),
                (r#""\uZZZZ""#, 1),
                ("1:", 1),
                ("1/", 1),
            ] {
                extra.push_str(&format!("⎇ ¬(⌥ json::parse(&ar,{s:?}.as_bytes()) {{ Err(e) ↦ e.pos == {pos}usize, _ ↦ false }}) {{ ⏎ {}u64; }} ⇝ {{ }}",100+pos));
            }
            for s in [
                r#""\/""#,
                r#""\u000@""#,
                r#""\u000G""#,
                r#""\u000`""#,
                r#""\u000g""#,
                r#""\ud7ff""#,
                r#""\udc00\udc00""#,
                r#""\udbff\udfff""#,
                "\"\u{80}\u{800}\u{d7ff}\u{10000}\u{10ffff}\"",
            ] {
                let ok = serde_json::from_str::<Value>(s).is_ok();
                extra.push_str(&format!(
                    "⎇ json::parse(&ar,{s:?}.as_bytes()).is_ok() != {ok} {{ ⏎ 21u64; }} ⇝ {{ }}"
                ));
            }
            for s in ["1e999", "1e2", "1E2", "-0"] {
                let bits = s.parse::<f64>().unwrap().to_bits();
                let int = if s == "-0" {
                    "== Some(0i64)"
                } else {
                    ".is_none()"
                };
                extra.push_str(&format!("⎇ ¬(⌥ json::parse(&ar,{s:?}.as_bytes()) {{ Ok(t) ↦ t.as_i64(0usize){int} ∧ (⌥ t.as_f64(0usize) {{ Some(x) ↦ x.to_bits() == {bits}u64, _ ↦ false }}), _ ↦ false }}) {{ ⏎ 22u64; }} ⇝ {{ }}"));
            }
        }
        let c = char::from(31 - seed as u8);
        let raw = format!("\"{c}\"");
        let mut encoded = serde_json::to_string(&c).unwrap();
        if encoded.starts_with(r#""\u"#) {
            encoded[3..7].make_ascii_uppercase();
        }
        extra.push_str(&format!("⎇ json::parse(&ar,{raw:?}.as_bytes()).is_ok() {{ ⏎ 23u64; }} ⇝ {{ }} μctl ≔ Vec::new(&ar); json::write_string_into(&!ctl,{:?}); ⎇ ctl.len() != {}usize ∨ ¬ctl.as_slice().starts_with({encoded:?}.as_bytes()) {{ ⏎ 24u64; }} ⇝ {{ }}",c.to_string(),encoded.len()));
        for (i, s) in cases.iter().enumerate().filter(|(i, _)| i % 32 == seed) {
            let ok = serde_json::from_str::<serde_json::Value>(s).is_ok();
            let err = match i {
                2 | 6 | 7 => "e.pos == 1usize",
                4 => "e.pos == 3usize",
                _ => "true",
            };
            extra.push_str(&format!("⎇ ¬(⌥ json::parse(&ar,{s:?}.as_bytes()) {{ Ok(_) ↦ {ok}, Err(e) ↦ {} ∧ {err} }}) {{ ⏎ 2u64; }} ⇝ {{ }}", !ok));
        }

        // Value gộp khoá trùng. Giữ hai giá trị riêng để kiểm thứ tự và lần khớp đầu.
        let key = format!("k{}", rng.below(10));
        let dup = format!(r#"{{"\u006b{}":{sub},"{key}":{flag}}}"#, &key[1..]);
        let last = next - sub_index + 3;
        extra.push_str(&format!(r#"⎇ ¬(⌥ json::parse(&ar,{dup:?}.as_bytes()) {{ Ok(obj_) ↦ obj_.len(0usize) == 2usize ∧ obj_.object_get(0usize,{key:?}) == Some(2usize) ∧ obj_.value_at(0usize,1usize) == Some({last}usize) ∧ obj_.as_bool({last}usize) == Some({flag}), Err(_) ↦ false }}) {{ ⏎ 11u64; }} ⇝ {{ }}"#));
        if seed == 0 {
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
            r#"ƒ clear_<'a>(v: &!Vec<'a,u8>) → bool ! {{mem}} {{ v.truncate(0usize); true }}
ƒ verify<'a>(d: &json::Doc<'a>, ar: &'a Arena) → u64 ! {{mem}} {{
 μv ≔ Vec::new(ar);
 {checks}
 1u64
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
 status_ ≔ verify(&doc_,&ar); ⎇ status_ != 1u64 {{ ⏎ status_; }} ⇝ {{ }}
 json::write_doc_into(&!out,&doc_,{sub_index}usize);
 json::write_doc_into(&!out,&doc_,999usize);
 ⎇ out.len() != {sub_len}usize ∨ ¬out.as_slice().starts_with({sub_text:?}.as_bytes()) {{ ⏎ 25u64; }} ⇝ {{ }}
 out.truncate(0usize);
 json::write_doc_into(&!out,&doc_,0usize);
 ⎇ out.len() != {size}usize ∨ ¬out.as_slice().starts_with({compact:?}.as_bytes()) {{ ⏎ 8u64; }} ⇝ {{ }}
 ⌥ json::parse(&ar,out.as_slice()) {{ Err(_) ↦ 9u64, Ok(copy_) ↦ verify(&copy_,&ar) }}
 }}
 }}
}}"#,
            sub_len = sub.to_string().len(),
            sub_text = sub.to_string(),
            qlen = vals[2].to_string().len(),
            quoted = vals[2].to_string(),
            size = compact.len()
        );
        run(&dir, &src, seed);
        for (n, name) in counts.iter_mut().zip(names.split_whitespace()) {
            let main = src.split_once("ƒ main()").unwrap().1;
            let called = main.contains(&format!("json::{name}("))
                || (main.contains("verify(&doc_,&ar)") && checks.contains(&format!("d.{name}(")));
            *n += usize::from(called);
        }
    }
    assert!(counts.iter().all(|n| *n >= 30));
}
fn run(dir: &lib_temp::TempDir, src: &str, seed: usize) {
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

#[test]
fn drvx_json_regions() {
    let src = "ƒ copy<'a,'b>(d: &json::Doc<'a>, out: &!Vec<'b,u8>) → bool ! {mem} {
 json::write_doc_into(out,d,0usize);
 d.string_into(0usize,out)
}";
    let res = check(&inputs(src), &Options::default()).unwrap();
    assert!(res.open_gate().is_some(), "{:?}", res.report.diagnostics);
}
