//! Khi tắt llvm, chạy check và đối chiếu MIR với kết quả kỳ vọng.
//! So mô hình Rust với MIR và (khi bật llvm) từng exe. Nạp cả std để kiểm mọi gói cùng cổng.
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
}

fn inputs(main: &str) -> Vec<SourceInput> {
    [
        ("std.gt", STD),
        ("std_ord.gt", STD_ORD),
        ("std_ord_int.gt", STD_ORD_INT),
        (
            "numfmt.gt",
            include_str!("../../../lib/numfmt/src/numfmt.gt"),
        ),
        ("main.gt", main),
    ]
    .into_iter()
    .map(|(n, t)| SourceInput {
        name: n.into(),
        text: t.into(),
    })
    .collect()
}
fn radix(mut n: u64, b: u32, upper: bool) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, char::from_digit((n % b as u64) as u32, b).unwrap());
        n /= b as u64;
        if n == 0 {
            break;
        }
    }
    if upper {
        s.make_ascii_uppercase()
    }
    s
}
#[test]
fn numfmt_matches_rust() {
    #[cfg(feature = "llvm")]
    let dir = lib_temp::TempDir::new("numfmt");
    let mut rng = Rng(9837654321);
    let mut counts = [0; 4];
    for seed in 0..32 {
        let mut src = String::from(
            "ƒ main() → u64 ! {mem} { ar ≔ Arena::new(); μout ≔ Vec::new(&ar); μbad ≔ 0u64; ",
        );
        let mut expected = String::new();
        let mut add = |call: String, value: Option<String>| {
            src += &format!(
                "⎇ {call} == {} {{ }} ⇝ {{ bad ← bad + 1u64; }}\n",
                value.is_some()
            );
            if let Some(s) = value {
                expected += &s
            }
        };
        let align = ["Left", "Right", "Center"][seed % 3];
        let plus = seed & 1 != 0;
        let zero = seed & 2 != 0;
        let group = seed & 4 != 0;
        let spec = format!(
            "numfmt::Spec {{ width: 15usize, fill: 42u8, align: numfmt::Align::{align}, sign_plus: {plus}, zero_pad: {zero}, group: {}u8 }}",
            if group { 44 } else { 0 }
        );
        let pad = |s: String, neg: bool| {
            let sign = if neg {
                "-"
            } else if plus {
                "+"
            } else {
                ""
            };
            let (int, frac) = s
                .split_once('.')
                .map_or((s.as_str(), String::new()), |(a, b)| (a, format!(".{b}")));
            let mut body = String::new();
            for (i, c) in int.chars().enumerate() {
                if group && i > 0 && (int.len() - i) % 3 == 0 {
                    body.push(',')
                }
                body.push(c)
            }
            body += &frac;
            if zero {
                return format!("{sign}{body:0>width$}", width = 15 - sign.len());
            }
            let v = format!("{sign}{body}");
            match align {
                "Left" => format!("{v:*<15}"),
                "Right" => format!("{v:*>15}"),
                _ => format!("{v:*^15}"),
            }
        };
        for b in [2, 10, 16, 36, 2 + (rng.next() % 35) as u32] {
            let n = rng.next();
            let upper = seed & 8 != 0;
            add(
                format!("numfmt::u64_into(&!out,{n}u64,{b}u32,{upper},{spec})"),
                Some(pad(radix(n, b, upper), false)),
            );
            let i = if b == 10 { i64::MIN } else { n as i64 };
            let lit = if i == i64::MIN {
                "(0i64 - 9223372036854775807i64 - 1i64)".into()
            } else {
                format!("{i}i64")
            };
            add(
                format!("numfmt::i64_into(&!out,{lit},{b}u32,{upper},{spec})"),
                Some(pad(radix(i.unsigned_abs(), b, upper), i < 0)),
            );
        }
        for n in [0, 42, 1234567] {
            add(
                format!("numfmt::u64_into(&!out,{n}u64,10u32,false,{spec})"),
                Some(pad(format!("{n}"), false)),
            )
        }
        add(
            format!("numfmt::u64_into(&!out,1u64,1u32,false,{spec})"),
            None,
        );
        add(
            format!("numfmt::i64_into(&!out,1i64,37u32,false,{spec})"),
            None,
        );
        add(
            format!("numfmt::f64_fixed_into(&!out,1.0,18u32,{spec})"),
            None,
        );
        add(
            format!("numfmt::f64_fixed_into(&!out,-12345.125,2u32,{spec})"),
            Some(pad(format!("{:.2}", 12345.125), true)),
        );
        for (x, d) in [
            (0.125, 2),
            (2.5, 0),
            (3.5, 0),
            (9.99, 1),
            (-0.0, 3),
            (f64::MAX, 17),
            (f64::from_bits(1), 17),
            (f64::NAN, 0),
            (f64::INFINITY, 2),
            (f64::NEG_INFINITY, 2),
        ]
        .into_iter()
        .chain((0..64).map(|_| (f64::from_bits(rng.next()), (rng.next() % 18) as usize)))
        {
            add(
                format!(
                    "numfmt::f64_fixed_into(&!out,core::f64_from_bits({}u64),{d}u32,numfmt::default_spec())",
                    x.to_bits()
                ),
                Some(format!("{x:.d$}")),
            );
        }
        src += &format!(
            "⎇ out.len() == {}usize ∧ out.as_slice().starts_with(\"{expected}\".as_bytes()) {{ bad }} ⇝ {{ 999u64 }} }}",
            expected.len()
        );
        for (i, name) in ["default_spec", "u64_into", "i64_into", "f64_fixed_into"]
            .iter()
            .enumerate()
        {
            counts[i] += usize::from(src.contains(&format!("numfmt::{name}(")))
        }
        let mut res = check(&inputs(&src), &Options::default()).expect("đầu vào hợp lệ");
        let codes: Vec<String> = res
            .report
            .diagnostics
            .iter()
            .filter(|d| d.code.as_str().starts_with('E'))
            .map(|d| format!("{}: {}", d.code.as_str(), d.message))
            .collect();
        assert!(codes.is_empty(), "#{seed}: gritc từ chối: {codes:?}\n{src}");
        #[cfg(feature = "llvm")]
        let llvm = {
            use gt_driver::pipeline::{attestation, mir_dump};
            let att = {
                let art = res.open_gate().expect("cổng mở");
                attestation(&res, &mir_dump(art))
            };
            let exe = dir.join(format!("ops{seed}.exe"));
            gt_driver::native::build_exe_profile(
                res.open_gate().expect("cổng"),
                &exe,
                true,
                &att,
                gt_codegen_llvm::Opt::Dev,
            )
            .unwrap_or_else(|e| panic!("#{seed}: backend lỗi: {e}"));
            let r =
                gt_driver::native::run_exe_timeout(&exe, Some(std::time::Duration::from_secs(30)));
            assert_eq!(r.end, RunEnd::Normal, "#{seed}: exe {:?}", r.end);
            r.value
                .as_deref()
                .expect("giá trị LLVM")
                .trim()
                .parse::<u64>()
                .expect("mask LLVM")
        };
        let art = res.take_gated().expect("cổng mở (XANH/VÀNG)");
        let run = gt_driver::runner::run_main_with(art, 100_000_000);
        assert_eq!(run.end, RunEnd::Normal, "#{seed}: {:?}\n{src}", run.end);
        let got = run
            .value
            .as_deref()
            .and_then(|v| v.strip_prefix("Int("))
            .and_then(|v| v.split(',').next())
            .and_then(|v| v.parse::<u64>().ok());
        let mir = got.expect("mask MIR");
        assert_eq!(mir, 0, "MIR {seed}");
        #[cfg(feature = "llvm")]
        assert_eq!(llvm, 0, "LLVM {seed}");
    }
    assert!(counts.into_iter().all(|n| n >= 30));
}
