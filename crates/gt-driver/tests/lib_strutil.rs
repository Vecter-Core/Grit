//! Khi tắt llvm, check cả hai nhóm, MIR chỉ chạy nhóm thuần.
//! MIR chưa mô phỏng Arena. So hàm thuần với MIR và LLVM, Vec với LLVM.
#[cfg(feature = "llvm")]
#[path = "support/lib_temp.rs"]
mod lib_temp;
use gt_driver::runner::run_main;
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
        (
            "strutil.gt",
            include_str!("../../../lib/strutil/src/strutil.gt"),
        ),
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
fn strutil_rust_oracle() {
    #[cfg(feature = "llvm")]
    let dir = lib_temp::TempDir::new("strutil_rust_oracle");
    let names = "ascii_lower_into ascii_upper_into eq_ignore_ascii_case contains count replace_into split_into join_into repeat_into pad_left_into pad_right_into char_count decode_at";
    let mut counts = [0usize; 13];
    let mut rng = Rng(987654321);
    let edges = "\u{7f}\u{80}\u{7ff}\u{800}\u{ffff}\u{10000}\u{10ffff}";
    let mut alphabet = vec![
        'λ', '中', '🦀', 'Ж', '한', '𠀀', 'a', 'A', 'z', 'Z', 'é', '€', '𝄞', ' ', '@', '[', '{',
        '`',
    ];
    alphabet.extend(edges.chars());
    for seed in 0usize..43 {
        let mut word = |max| {
            (0..rng.below(max))
                .map(|_| alphabet[rng.below(alphabet.len() as u64) as usize])
                .collect::<String>()
        };
        let (s, p) = match seed {
            0 => (edges.into(), "".into()),
            1 => ("Azé€𝄞".into(), "".into()),
            2 => ("".into(), "".into()),
            3 => ("x".into(), "xyz".into()),
            4 => ("é".into(), "é".into()),
            5 => ("a,,b,".into(), ",".into()),
            6 => ("aaa".into(), "aa".into()),
            7 => ("sameX".into(), "sameY".into()),
            8 => ("@".into(), "`".into()),
            9 => ("[".into(), "{".into()),
            10 => ("a".into(), "b".into()),
            _ => (word(8), word(4)),
        };
        let to = word(4);
        let b = if seed % 2 == 0 && !(7..=10).contains(&seed) {
            s.to_ascii_uppercase()
        } else {
            p.clone()
        };
        let mut checks = vec![
            format!(
                "strutil::eq_ignore_ascii_case({s:?},{b:?}) == {}",
                s.eq_ignore_ascii_case(&b)
            ),
            format!("strutil::contains({s:?},{p:?}) == {}", s.contains(&p)),
            format!(
                "strutil::count({s:?},{p:?}) == {}usize",
                s.matches(&p).count()
            ),
            format!("strutil::char_count({s:?}) == {}usize", s.chars().count()),
        ];
        for i in 0..=s.len() + 1 {
            let expected = match s.get(i..).and_then(|x| x.chars().next()) {
                Some(ch) => format!(
                    "Some((cp,sz)) ↦ cp == {}u32 ∧ sz == {}usize, None ↦ false",
                    ch as u32,
                    ch.len_utf8()
                ),
                None => "Some(_) ↦ false, None ↦ true".into(),
            };
            checks.push(format!(
                "⌥ strutil::decode_at({s:?},{i}usize) {{ {expected} }}"
            ));
        }
        let body = checks
            .iter()
            .map(|x| format!("⎇ ({x}) {{ }} ⇝ {{ ⏎ 0u64; }} "))
            .collect::<String>();
        let pure = format!("ƒ main() → u64 ! ∅ {{ {body} 1u64 }}");
        run(
            #[cfg(feature = "llvm")]
            &dir,
            &pure,
            seed,
            true,
        );
        let mut src = String::from(
            "ƒ same(a: &[u8], b: &[u8]) → bool ! ∅ { ⎇ a.len() != b.len() { ⏎ false; } ⇝ { } μi ≔ 0usize; ⟳ i < a.len() ↓ a.len() - i { ⎇ a[i] != b[i] { ⏎ false; } ⇝ { } i ← i + 1usize; } true }\n",
        );
        let parts = s.split(&p).collect::<Vec<_>>();
        let n = seed % 4;
        let width = seed % 9;
        let fill = [128u8, 127, 46, 255][seed % 4];
        let pad = char::from(if fill < 128 { fill } else { 32 })
            .to_string()
            .repeat(width.saturating_sub(s.chars().count()));
        let sep = match seed {
            1 => "",
            5 => "界",
            _ => "|",
        };
        let want = format!(
            "#!{}{}{}!{sep}{}{}{}{}{}{}",
            s.to_ascii_lowercase(),
            s.to_ascii_uppercase(),
            s.replace(&p, &to),
            parts.join(sep),
            s.repeat(n),
            pad,
            s,
            s,
            pad
        );
        let split_checks = parts
            .iter()
            .enumerate()
            .map(|(i, x)| format!("⎇ xs[{}usize] == {x:?} {{ }} ⇝ {{ ⏎ 0u64; }}", i + 1))
            .collect::<String>();

        let total = parts.len() + 1;
        src += &format!(
            r#"ƒ main() → u64 ! {{mem}} {{
μar ≔ Arena::new(); μv ≔ Vec::new(&ar); v.push(35u8);
μfields ≔ Vec::new(&ar);
strutil::join_into(&!v,fields.as_slice(),"|");
fields.push("!");
strutil::join_into(&!v,fields.as_slice(),"|");
strutil::repeat_into(&!v,"",1000000000usize);
strutil::ascii_lower_into(&!v,{s:?}); strutil::ascii_upper_into(&!v,{s:?});
strutil::replace_into(&!v,{s:?},{p:?},{to:?});

strutil::split_into(&!fields,{s:?},{p:?});
xs ≔ fields.as_slice(); ⎇ xs.len() != {total}usize {{ ⏎ 0u64; }} ⇝ {{ }}
{split_checks}
strutil::join_into(&!v,xs,"{sep}");
strutil::repeat_into(&!v,{s:?},{n}usize);
strutil::pad_left_into(&!v,{s:?},{width}usize,{fill}u8);
strutil::pad_right_into(&!v,{s:?},{width}usize,{fill}u8);
⎇ same(v.as_slice(),{want:?}.as_bytes()) {{ 1u64 }} ⇝ {{ 0u64 }}
}}"#
        );
        run(
            #[cfg(feature = "llvm")]
            &dir,
            &src,
            seed,
            false,
        );
        for (cnt, name) in counts.iter_mut().zip(names.split_whitespace()) {
            let call = format!("strutil::{name}(");
            *cnt += usize::from(
                src.split_once("ƒ main()").unwrap().1.contains(&call) || pure.contains(&call),
            );
        }
    }
    assert!(counts.iter().all(|&n| n >= 30), "{counts:?}");
}
fn run(#[cfg(feature = "llvm")] dir: &lib_temp::TempDir, src: &str, seed: usize, pure: bool) {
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
    #[cfg(feature = "llvm")]
    {
        use gt_driver::pipeline::{attestation, mir_dump};
        let att = {
            let art = res.open_gate().expect("cổng mở");
            attestation(&res, &mir_dump(art))
        };
        let exe = dir.join(format!("strutil{pure}-{seed}.exe"));
        gt_driver::native::build_exe_profile(
            res.open_gate().expect("cổng"),
            &exe,
            true,
            &att,
            gt_codegen_llvm::Opt::Dev,
        )
        .unwrap_or_else(|e| panic!("#{seed}: backend lỗi: {e}"));
        // Thiếu đường tắt cho chuỗi rỗng, 10⁹ lần nối ở Dev dự kiến vượt
        // timeout 60 s của bộ chạy exe. Không đo thời gian khởi động riêng.
        let seconds = 60;
        let r =
            gt_driver::native::run_exe_timeout(&exe, Some(std::time::Duration::from_secs(seconds)));
        assert_eq!(r.end, RunEnd::Normal, "#{seed}: exe {:?}", r.end);
        let got: Option<u64> = r.value.as_deref().and_then(|v| v.trim().parse().ok());
        assert_eq!(got, Some(want), "#{seed}: exe LLVM ≠ mô hình\n{src}");
    }
    if !pure {
        return;
    }
    let art = res.take_gated().expect("cổng mở (XANH/VÀNG)");
    let run = run_main(art);
    assert_eq!(run.end, RunEnd::Normal, "#{seed}: {:?}\n{src}", run.end);
    let got = run
        .value
        .as_deref()
        .and_then(|v| v.strip_prefix("Int("))
        .and_then(|v| v.split(',').next())
        .and_then(|v| v.parse::<u64>().ok());
    assert_eq!(got, Some(want), "#{seed}: MIR ≠ mô hình\n{src}");
}

#[test]
fn strutil_words_oracle() {
    #[cfg(feature = "llvm")]
    let dir = lib_temp::TempDir::new("strutil_words_oracle");
    let mut rng = Rng(987654321);
    let alphabet = "abc09界é🙂\t\n\x0b\x0c\r  \u{a0}\u{2003}"
        .chars()
        .collect::<Vec<_>>();
    let mut cases = vec![
        String::new(),
        "\t\n\x0c\r ".into(),
        " a\tb\nc\x0cd\re f\x0bg ".into(),
        "界\u{a0}🙂\u{2003}é".into(),
    ];
    for _ in 0..2048 {
        cases.push(
            (0..rng.below(48))
                .map(|_| alphabet[rng.below(alphabet.len() as u64) as usize])
                .collect(),
        );
    }
    // | phân cách ca và từ trong dữ liệu đóng gói. # đánh dấu từng lần nối.
    let mut expected = Vec::new();
    for s in &cases {
        expected.push("#");
        expected.extend(s.split_ascii_whitespace());
    }
    let data = cases.join("|");
    let want = expected.join("|");
    let src = format!(
        r##"ƒ main() → u64 ! {{mem}} {{
  μar ≔ Arena::new();
  μrows ≔ Vec::new(&ar);
  μactual ≔ Vec::new(&ar);
  μexpected ≔ Vec::new(&ar);
  strutil::split_into(&!rows,{data:?},"|");
  strutil::split_into(&!expected,{want:?},"|");
  inputs ≔ rows.as_slice();
  ⎇ inputs.len() != {n}usize {{ ⏎ 0u64; }} ⇝ {{ }}
  μi ≔ 0usize;
  ⟳ i < inputs.len() ↓ inputs.len() - i {{
    actual.push("#");
    strutil::split_ascii_whitespace_into(&!actual,inputs[i]);
    i ← i + 1usize;
  }}
  xs ≔ actual.as_slice();
  ys ≔ expected.as_slice();
  ⎇ xs.len() != ys.len() {{ ⏎ 0u64; }} ⇝ {{ }}
  μj ≔ 0usize;
  ⟳ j < xs.len() ↓ xs.len() - j {{
    ⎇ xs[j] != ys[j] {{ ⏎ 0u64; }} ⇝ {{ }}
    j ← j + 1usize;
  }}
  1u64
}}"##,
        n = cases.len()
    );
    run(
        #[cfg(feature = "llvm")]
        &dir,
        &src,
        987654321,
        false,
    );
}
