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
// x·10^d = mant·5^d·2^(ef-1075+d). Phần lẻ vừa u128 trước khi chia.
// Khi dịch trái, nhân đôi số nguyên lớn lưu từng chữ số thập phân, thấp trước.
fn fixed(x: f64, d: usize) -> String {
    if !x.is_finite() {
        return x.to_string();
    }
    let bits = x.to_bits();
    let ef = ((bits >> 52) & 2047) as i32;
    let mant = (bits & ((1 << 52) - 1)) | (u64::from(ef != 0) << 52);
    let shift = ef.max(1) - 1075 + d as i32;
    let mut n = u128::from(mant) * 5u128.pow(d as u32);
    if shift <= -128 {
        n = 0;
    } else if shift < 0 {
        let divisor = 1u128 << (-shift);
        let rem = n % divisor;
        n /= divisor;
        if rem > divisor / 2 || (rem == divisor / 2 && n % 2 == 1) {
            n += 1
        }
    }
    let mut v: Vec<_> = n.to_string().bytes().rev().map(|b| b - b'0').collect();
    for _ in 0..shift {
        let mut carry = 0;
        for digit in &mut v {
            let t = *digit * 2 + carry;
            *digit = t % 10;
            carry = t / 10;
        }
        if carry != 0 {
            v.push(carry)
        }
    }
    v.resize(v.len().max(d + 1), 0);
    let mut s: String = v.iter().rev().map(|b| char::from(b + b'0')).collect();
    if d > 0 {
        s.insert(s.len() - d, '.')
    }
    if x.is_sign_negative() {
        s.insert(0, '-')
    }
    assert_eq!(s, format!("{x:.d$}"));
    s
}

#[test]
fn numfmt_matches_rust() {
    #[cfg(feature = "llvm")]
    let dir = lib_temp::TempDir::new("numfmt");
    let mut rng = Rng(9837654321);
    let mut counts = [0; 4];
    for seed in (0..32).rev() {
        let mut src = String::from(
            "ƒ main() → u64 ! {mem} { ar ≔ Arena::new(); μout ≔ Vec::new(&ar); μbad ≔ 0u64; μdefaults ≔ numfmt::default_spec(); defaults.width ← 8usize; ",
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
        add(
            "numfmt::u64_into(&!out,1234u64,10u32,false,defaults)".into(),
            Some("    1234".into()),
        );
        let width: usize = [1, 2, 15, 30][seed / 8];
        let fill = [b'*', b' ', b'0', b'_'][seed % 4];
        let sep = [b',', b'_', b'.', b' '][seed % 4];
        let spec = format!(
            "numfmt::Spec {{ width: {width}usize, fill: {fill}u8, align: numfmt::Align::{align}, sign_plus: {plus}, zero_pad: {zero}, group: {}u8 }}",
            if group { sep } else { 0 }
        );
        let pad = |s: String, neg: bool| {
            let special = matches!(s.as_str(), "NaN" | "inf");
            let sign = if s == "NaN" {
                ""
            } else if neg {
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
                    body.push(char::from(sep))
                }
                body.push(c)
            }
            body += &frac;
            if zero && !special {
                return format!(
                    "{sign}{body:0>width$}",
                    width = width.saturating_sub(sign.len())
                );
            }
            let v = format!("{sign}{body}");
            let count = width.saturating_sub(v.len());
            let left = match align {
                "Left" => 0,
                "Right" => count,
                _ => count / 2,
            };
            let f = char::from(fill).to_string();
            format!("{}{v}{}", f.repeat(left), f.repeat(count - left))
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
        for n in [0, 42, 1234567, u64::MAX] {
            add(
                format!("numfmt::u64_into(&!out,{n}u64,10u32,false,{spec})"),
                Some(pad(format!("{n}"), false)),
            )
        }
        for n in [
            0,
            -1,
            i64::MAX,
            100,
            -100,
            1234,
            -1234,
            123456,
            -123456,
            123456789,
            -123456789,
        ] {
            add(
                format!("numfmt::i64_into(&!out,{n}i64,10u32,false,{spec})"),
                Some(pad(n.unsigned_abs().to_string(), n < 0)),
            );
        }
        for b in [0, 1, 37, u32::MAX] {
            add(
                format!("numfmt::u64_into(&!out,1u64,{b}u32,false,{spec})"),
                None,
            );
            add(
                format!("numfmt::i64_into(&!out,1i64,{b}u32,false,{spec})"),
                None,
            );
        }
        for d in [18, 19, u32::MAX] {
            add(
                format!("numfmt::f64_fixed_into(&!out,1.0,{d}u32,{spec})"),
                None,
            );
        }
        for (x, d) in [
            (-12345.125_f64, 2),
            (12345.5, 0),
            (f64::NAN, 2),
            (-f64::NAN, 2),
            (f64::INFINITY, 2),
            (f64::NEG_INFINITY, 2),
        ] {
            add(
                format!(
                    "numfmt::f64_fixed_into(&!out,core::f64_from_bits({}u64),{d}u32,{spec})",
                    x.to_bits()
                ),
                Some(pad(fixed(x.abs(), d), x.is_sign_negative())),
            );
        }
        for (x, d) in [
            (0.125, 2),
            // k=63, thương 68335656, dư 2^62 + 2^11. Khối giữa bằng 0.
            (f64::from_bits(0x3f46_6469_0c91_3975), 11),
            (9.99, 1),
            (-0.0, 3),
            (f64::MAX, 17),
            (f64::from_bits(1), 17),
            (f64::NAN, 0),
            (f64::INFINITY, 2),
            (f64::NEG_INFINITY, 2),
        ]
        .into_iter()
        .chain(
            [(2.5_f64, 0), (3.5, 0), (5e-18, 17)]
                .into_iter()
                .flat_map(|(x, d)| [x.next_down(), x, x.next_up()].map(|y| (y, d))),
        )
        .chain((0..64).map(|i| {
            let mut bits = rng.next();
            if i < 48 {
                bits = (bits & !(2047 << 52)) | ((950 + rng.next() % 131) << 52);
            }
            (f64::from_bits(bits), (rng.next() % 18) as usize)
        })) {
            add(
                format!(
                    "numfmt::f64_fixed_into(&!out,core::f64_from_bits({}u64),{d}u32,numfmt::default_spec())",
                    x.to_bits()
                ),
                Some(fixed(x, d)),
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
