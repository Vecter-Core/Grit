//! M12 bước 3: `std::parse_f64` (đường chậm đúng làm tròn, Grit THUẦN) khớp BIT với `str::parse::<f64>` của Rust.
//! Oracle độc lập = chính `str::parse::<f64>` của Rust: (1) ≥ 100 000 chuỗi (bộ sinh trong test: số ngẫu nhiên in nhiều cách, chuỗi chữ số ngẫu nhiên có
//! số mũ, chuỗi dài quanh 768 chữ số, ĐIỂM GIỮA đúng giữa hai số kề nhau và lân cận ±, số nguyên quanh 2^53, số mũ cực, đột biến văn phạm, inf/nan đủ kiểu hoa/thường)
//! chạy qua exe LLVM một lần (stdin), so từng dòng (mã trạng thái + bit); (2) vòng `fmt_f64 → parse_f64` đồng nhất trên đúng bộ giá trị của `std_f64_fmt.rs`;
//! LƯU Ý (V4-11): oracle `str::parse` của Rust CHỈ hợp lệ ngoài vùng Rust sai toán (dec2flt cắt số mũ ở 0x10000: mantissa ≥ 65 536 chữ số ∧ số mũ ≥ 65 536); vùng đó có test riêng
//! `parse_f64_long_mantissa_with_large_exponent_is_exact_fb_v4_11` (mô hình đúng toán độc lập), và bộ sinh 100k bị khẳng định KHÔNG sinh chuỗi trong vùng đó.
//! (3) ca nhỏ so BA NGUỒN: mô hình Rust ≡ thông dịch MIR ≡ exe LLVM.
#![cfg(feature = "llvm")]
#[path = "../../gt-mir/tests/support/progen.rs"]
mod progen;

use gt_driver::native::build_exe_profile;
use gt_driver::pipeline::{attestation, mir_dump};
use gt_driver::runner::run_main;
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;
use progen::Rng;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const STD: &str = include_str!("../../../lib/std/src/std.gt");
const STD_ORD: &str = include_str!("../../../lib/std/src/std_ord.gt");
const STD_ORD_INT: &str = include_str!("../../../lib/std/src/std_ord_int.gt");

fn inputs(main: &str) -> Vec<SourceInput> {
    [
        ("std.gt", STD),
        ("std_ord.gt", STD_ORD),
        ("std_ord_int.gt", STD_ORD_INT),
        ("main.gt", main),
    ]
    .iter()
    .map(|(n, t)| SourceInput {
        name: (*n).to_string(),
        text: (*t).to_string(),
    })
    .collect()
}

fn norm(v: &Option<String>) -> Option<String> {
    let s = v.as_deref()?;
    if let Some(inner) = s.strip_prefix("Int(") {
        return inner.split(',').next().map(str::to_string);
    }
    Some(s.to_string())
}

fn tmp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gt-stdf64p-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tạo thư mục");
    dir
}

/// biên dịch `main` cùng `std` qua cổng gritc → exe (dev). Trả `(exe, thân MIR sau cổng để thông dịch nếu cần)`.
fn build(main: &str, tag: &str) -> Result<(PathBuf, gt_driver::pipeline::Artifacts), String> {
    let mut res = check(&inputs(main), &Options::default()).map_err(|e| e.to_string())?;
    if !res.verdict.allows_output() {
        let d: Vec<String> = res
            .report
            .diagnostics
            .iter()
            .filter(|d| d.code.as_str().starts_with('E'))
            .take(6)
            .map(|d| format!("{} {} @{}", d.code.as_str(), d.message, d.span.start))
            .collect();
        return Err(format!("cổng ĐỎ/ICE: {d:?}"));
    }
    let att = {
        let art = res.open_gate().expect("cổng mở");
        attestation(&res, &mir_dump(art))
    };
    let exe = tmp_dir().join(format!("{tag}.exe"));
    let art = res.take_gated().expect("cổng");
    build_exe_profile(&art, &exe, true, &att, gt_codegen_llvm::Opt::Dev)
        .map_err(|e| format!("backend lỗi (mã {}): {e}", e.exit_code()))?;
    Ok((exe, art))
}

// ------------------------------------------------------------------ mô hình Rust
/// `(mã, bit)`: 0 = Ok, 1 = rỗng, 2 = sai (khớp `ParseError::{Empty, Invalid}` của std)
fn model(s: &str) -> (u64, u64) {
    match s.parse::<f64>() {
        Ok(v) => (0, v.to_bits()),
        Err(_) if s.is_empty() => (1, 0),
        Err(_) => (2, 0),
    }
}

// ------------------------------------------------------------------ bộ sinh chuỗi
/// giá trị `m · 2^e` dạng thập phân đúng, không số mũ (tối đa ~1100 chữ số)
fn exact_decimal(m: u64, e: i32) -> String {
    // chữ số little-endian
    let mut d: Vec<u8> = m.to_string().bytes().rev().map(|c| c - b'0').collect();
    let mul = |d: &mut Vec<u8>, k: u32| {
        let mut c = 0u32;
        for x in d.iter_mut() {
            let t = u32::from(*x) * k + c;
            *x = (t % 10) as u8;
            c = t / 10;
        }
        while c > 0 {
            d.push((c % 10) as u8);
            c /= 10;
        }
    };
    let frac = if e >= 0 {
        for _ in 0..e {
            mul(&mut d, 2);
        }
        0usize
    } else {
        for _ in 0..(-e) {
            mul(&mut d, 5);
        }
        (-e) as usize
    };
    // giá trị = d / 10^frac
    while d.len() <= frac {
        d.push(0);
    }
    let s: String = d.iter().rev().map(|&x| (b'0' + x) as char).collect();
    let (ip, fp) = s.split_at(s.len() - frac);
    let fp = fp.trim_end_matches('0');
    if fp.is_empty() {
        ip.to_string()
    } else {
        format!("{ip}.{fp}")
    }
}

fn mant_exp(bits: u64) -> (u64, i32) {
    let ef = ((bits >> 52) & 0x7ff) as i32;
    let fr = bits & 0x000f_ffff_ffff_ffff;
    if ef == 0 {
        (fr, -1074)
    } else {
        (fr | (1 << 52), ef - 1075)
    }
}

/// điểm giữa đúng của `x` và số kề trên, cùng các lân cận làm tròn lên/xuống/hoà và quá 768 chữ số
fn midpoint_family(x_bits: u64, out: &mut Vec<String>) {
    let (m, e) = mant_exp(x_bits & 0x7fff_ffff_ffff_ffff);
    let mid = exact_decimal(2 * m + 1, e - 1);
    out.push(mid.clone());
    out.push(format!("-{mid}"));
    if mid.contains('.') {
        // lên: thêm chữ số 1 ở cuối; xuống: 5 → 4 rồi thêm 9
        out.push(format!("{mid}1"));
        out.push(format!("{}49", &mid[..mid.len() - 1]));
        out.push(format!("{mid}{}1", "0".repeat(800)));
        out.push(format!("{mid}{}", "0".repeat(900)));
    } else {
        out.push(format!("{mid}.0000001"));
        out.push(format!("{mid}.{}1", "0".repeat(800)));
    }
    // cùng giá trị viết dạng khoa học: bỏ dấu chấm, số mũ bù
    if let Some(pos) = mid.find('.') {
        let digits: String = mid.chars().filter(|&c| c != '.').collect();
        let frac = mid.len() - pos - 1;
        out.push(format!("{digits}e-{frac}"));
    }
}

fn rand_digits(rng: &mut Rng, n: usize) -> String {
    (0..n)
        .map(|_| (b'0' + rng.below(10) as u8) as char)
        .collect()
}

fn gen_strings(seed: u64) -> Vec<String> {
    let mut rng = Rng(seed);
    let mut v: Vec<String> = Vec::new();
    // A: số ngẫu nhiên in nhiều cách
    for i in 0..30_000u64 {
        let bits = match i % 4 {
            0 => rng.next(),
            1 => ((1023 - 30 + rng.below(60)) << 52) | (rng.next() & 0x000f_ffff_ffff_ffff),
            2 => rng.next() & 0x800f_ffff_ffff_ffff, // dưới chuẩn
            _ => ((rng.below(2047)) << 52) | (rng.next() & 0x000f_ffff_ffff_ffff),
        };
        let x = f64::from_bits(bits);
        if !x.is_finite() {
            continue;
        }
        v.push(match rng.below(6) {
            0 => format!("{x:e}"),
            1 => format!("{x:?}"),
            2 => format!("{x:.*e}", rng.below(20) as usize),
            3 => format!("{x:.17e}"),
            4 => format!("{x:E}").replace('-', if rng.chance(50) { "-" } else { "+" }),
            _ => format!("{x:.*e}", 16 + rng.below(8) as usize),
        });
        if i % 7 == 0 {
            v.push(format!("{x}")); // dạng thập phân dài (kể cả 1e300 ⇒ 301 chữ số)
        }
    }
    // B: chuỗi chữ số ngẫu nhiên có chấm và số mũ
    for _ in 0..20_000 {
        let nd = 1 + rng.below(30) as usize;
        let mut s = String::new();
        if rng.chance(30) {
            s.push(if rng.chance(50) { '-' } else { '+' });
        }
        let digits = rand_digits(&mut rng, nd);
        match rng.below(4) {
            0 => s.push_str(&digits),
            1 => {
                let p = rng.below(nd as u64 + 1) as usize;
                s.push_str(&format!("{}.{}", &digits[..p], &digits[p..]));
            }
            2 => s.push_str(&format!(
                "0.{}{}",
                "0".repeat(rng.below(40) as usize),
                digits
            )),
            _ => s.push_str(&format!("{digits}{}", "0".repeat(rng.below(40) as usize))),
        }
        if rng.chance(75) {
            let ex = rng.below(760) as i64 - 380;
            s.push(if rng.chance(50) { 'e' } else { 'E' });
            if ex < 0 || rng.chance(30) {
                s.push(if ex < 0 { '-' } else { '+' });
            }
            s.push_str(&ex.abs().to_string());
        }
        v.push(s);
    }
    // C: chuỗi dài quanh 768 chữ số
    for i in 0..10_000 {
        let nd = if i % 2 == 0 {
            755 + rng.below(30) as usize
        } else {
            1 + rng.below(1200) as usize
        };
        let mut s = rand_digits(&mut rng, nd);
        if rng.chance(50) {
            let p = rng.below(nd as u64 + 1) as usize;
            s.insert(p, '.');
        }
        let ex = rng.below(800) as i64 - 400 - (nd as i64 / 2);
        s.push_str(&format!("e{ex}"));
        v.push(s);
    }
    // D: điểm giữa chính xác (hoà về chẵn / cờ cắt)
    let mut xs: Vec<u64> = Vec::new();
    for ef in (0u64..2047).step_by(3) {
        xs.push((ef << 52) | (rng.next() & 0x000f_ffff_ffff_ffff));
        xs.push(ef << 52);
        xs.push((ef << 52) | 0x000f_ffff_ffff_ffff);
    }
    for _ in 0..800 {
        xs.push(rng.next() & 0x7fef_ffff_ffff_ffff);
    }
    for _ in 0..400 {
        xs.push(rng.next() & 0x000f_ffff_ffff_ffff); // dưới chuẩn
    }
    xs.extend([
        0,
        1,
        2,
        3,
        0x000f_ffff_ffff_ffff,
        0x0010_0000_0000_0000,
        0x7fef_ffff_ffff_fffe,
    ]);
    for x in xs {
        midpoint_family(x, &mut v);
    }
    // G: số nguyên quanh 2^53 .. 2^64 và phân số nhỏ sau chúng
    for i in 0..8_000u64 {
        let base = 1u128 << (53 + rng.below(12));
        let n = base + rng.below(4096) as u128 - 2048;
        v.push(match i % 4 {
            0 => format!("{n}"),
            1 => format!("{n}.5"),
            2 => format!("{n}.{}1", "0".repeat(rng.below(30) as usize)),
            _ => format!("{n}.49999999999999999999999"),
        });
    }
    // H: số mũ cực và số 0
    for _ in 0..4_000 {
        let nb = 1 + rng.below(25) as usize;
        let big = rand_digits(&mut rng, nb);
        let d = if rng.chance(30) {
            "0".to_string()
        } else {
            format!("{}", 1 + rng.below(99999))
        };
        let sg = if rng.chance(50) { "-" } else { "" };
        let es = if rng.chance(50) { "-" } else { "+" };
        v.push(format!("{sg}{d}e{es}{big}"));
        let z = rng.below(1500) as usize;
        v.push(format!(
            "0.{}1e{}",
            "0".repeat(z),
            (z + 1).saturating_sub(rng.below(3) as usize)
        ));
    }
    // E: cạnh văn phạm và đột biến
    let fixed = [
        "",
        "+",
        "-",
        ".",
        "+.",
        "e5",
        "1e",
        "1e+",
        "1e-",
        "5.",
        ".5",
        "+.5e1",
        "-.e1",
        "1e5.0",
        "1_0",
        "0x10",
        "1 ",
        " 1",
        "1\t",
        "--1",
        "1e+-2",
        "..1",
        "1..2",
        "1.2.3",
        "0",
        "-0",
        "+0",
        "00",
        "00.5",
        "0.0",
        "-0.0",
        "0e0",
        "0e999999999999999999999",
        "1e-99999999999999999999",
        "1e99999999999999999999",
        "1.e3",
        ".e3",
        "0.000e5",
        "1e309",
        "1e308",
        "1.7976931348623157e308",
        "1.7976931348623159e308",
        "1.797693134862315807e308",
        "1.7976931348623158e308",
        "1e-324",
        "2e-324",
        "4.9e-324",
        "2.4703282292062327e-324",
        "2.4703282292062328e-324",
        "2.2250738585072011e-308",
        "2.2250738585072012e-308",
        "2.2250738585072014e-308",
        "9007199254740993",
        "9007199254740992.5",
        "9007199254740993.0000000000000001",
        "18446744073709551615",
        "18446744073709551616",
        "123456789012345678901234567890",
        "0.1",
        "0.2",
        "0.3",
        "1e23",
        "8.41e21",
        "5e-324",
    ];
    v.extend(fixed.iter().map(|s| (*s).to_string()));
    for w in [
        "inf",
        "infinity",
        "nan",
        "infinit",
        "infinityx",
        "in",
        "na",
        "nana",
        "infin",
        "i",
        "n",
    ] {
        for sign in ["", "+", "-"] {
            for mask in 0..(1u32 << w.len().min(8)) {
                let s: String = w
                    .chars()
                    .enumerate()
                    .map(|(i, c)| {
                        if i < 8 && (mask >> i) & 1 == 1 {
                            c.to_ascii_uppercase()
                        } else {
                            c
                        }
                    })
                    .collect();
                v.push(format!("{sign}{s}"));
            }
        }
    }
    let alphabet: Vec<char> = " .+-eE0123456789xinfatyINFTY_,:ñ".chars().collect();
    let base_len = v.len();
    for _ in 0..12_000 {
        let mut s: Vec<char> = v[rng.below(base_len as u64) as usize].chars().collect();
        if s.len() > 60 {
            s.truncate(60);
        }
        for _ in 0..1 + rng.below(2) {
            let pos = rng.below(s.len() as u64 + 1) as usize;
            let c = alphabet[rng.below(alphabet.len() as u64) as usize];
            match rng.below(3) {
                0 => s.insert(pos, c),
                1 if pos < s.len() => {
                    s.remove(pos);
                }
                _ if pos < s.len() => s[pos] = c,
                _ => {}
            }
        }
        v.push(s.into_iter().collect());
    }
    v.retain(|s| !s.contains('\n'));
    v
}

// ------------------------------------------------------------------ chương trình thử
/// đọc stdin, mỗi dòng một chuỗi; in `mã bit` mỗi dòng (mã: 0 Ok, 1 Empty, 2 Invalid)
const STDIN_PROG: &str = "ƒ main() ! {io} {
  i_ ≔ root_in();
  o ≔ root_out();
  ⌥ i_.read_all() {
    Ok(f) ↦ {
      b ≔ f.bytes();
      n ≔ b.len();
      μpos ≔ 0usize;
      ⟳ pos < n ↓ n - pos {
        e ≔ b.find_byte_or_end(pos, 10u8);
        line ≔ &b[pos..e];
        ⌥ line.parse_f64() {
          Ok(v) ↦ { o.write_u64(0u64); o.write_str(\" \"); o.write_u64(v.to_bits()); o.write_str(\"\\n\"); },
          Err(er) ↦ {
            ⌥ er {
              std::ParseError::Empty ↦ { o.write_str(\"1 0\\n\"); },
              std::ParseError::Invalid ↦ { o.write_str(\"2 0\\n\"); },
              std::ParseError::Overflow ↦ { o.write_str(\"3 0\\n\"); }
            }
          }
        }
        pos ← e + 1usize;
      }
    },
    Err(er) ↦ { o.write_str(\"ERR\\n\"); }
  }
}
";

#[test]
fn parse_f64_matches_rust_bitwise_on_100k_strings() {
    let strs = gen_strings(0x00f6_4f64_0001_0001);
    assert!(
        strs.len() >= 100_000,
        "bộ sinh chỉ có {} chuỗi (< 100 000)",
        strs.len()
    );
    // Oracle `str::parse` của Rust CHỈ hợp lệ ngoài vùng Rust sai toán (dec2flt cắt số mũ ở 0x10000, V4-11): bộ sinh không được sinh chuỗi mantissa ≥ 65 536 chữ số ∧ số mũ ≥ 65 536
    for s in &strs {
        if let Some(ep) = s.find(['e', 'E']) {
            let digits = s[..ep].bytes().filter(u8::is_ascii_digit).count();
            let exp: String = s[ep + 1..].chars().filter(char::is_ascii_digit).collect();
            let big_exp = exp.len() > 5 || exp.parse::<u64>().is_ok_and(|v| v >= 65_536);
            assert!(
                !(digits >= 65_536 && big_exp),
                "bộ sinh sinh chuỗi trong vùng Rust sai toán: dài {}",
                s.len()
            );
        }
    }
    let (exe, _art) = build(STDIN_PROG, "stdin").unwrap_or_else(|e| panic!("dựng exe: {e}"));
    let mut input = Vec::new();
    for s in &strs {
        input.extend_from_slice(s.as_bytes());
        input.push(b'\n');
    }
    let mut child = Command::new(&exe)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("chạy exe");
    let mut stdin = child.stdin.take().expect("stdin");
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let out = child.wait_with_output().expect("chờ exe");
    writer.join().expect("ghi stdin");
    let _ = std::fs::remove_file(&exe);
    assert!(
        out.status.success(),
        "exe lỗi: {:?} {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let got = String::from_utf8_lossy(&out.stdout).into_owned();
    let lines: Vec<&str> = got.lines().collect();
    assert_eq!(lines.len(), strs.len(), "số dòng ra ≠ số chuỗi vào");
    let mut bad = Vec::new();
    let mut ok = 0usize;
    for (s, l) in strs.iter().zip(&lines) {
        let (c, b) = model(s);
        let want = format!("{c} {b}");
        if *l != want {
            if bad.len() < 12 {
                let shown: String = s.chars().take(80).collect();
                bad.push(format!(
                    "{shown:?} (dài {}): Grit {l} ≠ Rust {want}",
                    s.len()
                ));
            } else {
                bad.push(String::new());
            }
        } else if c == 0 {
            ok += 1;
        }
    }
    let nbad = bad.len();
    bad.retain(|s| !s.is_empty());
    assert!(
        nbad == 0,
        "lệch {nbad}/{} chuỗi:\n{}",
        strs.len(),
        bad.join("\n")
    );
    assert!(ok > 60_000, "quá ít chuỗi hợp lệ ({ok}): bộ sinh suy biến");
    eprintln!("parse_f64: {} chuỗi, {ok} hợp lệ, 0 lệch bit", strs.len());
}

// ------------------------------------------------------------------ vòng in ↔ đọc
fn round_trip_values() -> Vec<u64> {
    // CÙNG bộ giá trị với `std_f64_fmt.rs` (edge_values + 3000 ngẫu nhiên, seed 0x00f6_4f64_0000_0001)
    let f = |x: f64| x.to_bits();
    let mut v = vec![
        f(0.0),
        f(-0.0),
        f64::INFINITY.to_bits(),
        f64::NEG_INFINITY.to_bits(),
        0x7ff8_0000_0000_0000,
        0xfff8_0000_0000_0000,
        0x7ff0_0000_0000_0001,
        0xffff_ffff_ffff_ffff,
        f(1.0),
        f(-1.0),
        f(0.1),
        f(0.2),
        f(0.3),
        f(0.5),
        f(1.0 / 3.0),
        f(2.0 / 3.0),
        f(123456.789),
        f(9007199254740992.0),
        f(9007199254740994.0),
        f(9007199254740993.0),
        f(1e22),
        f(1e23),
        f(5e-324),
        f(1e-323),
        f(2.5e-323),
        f64::MAX.to_bits(),
        f64::MIN.to_bits(),
        f64::MIN_POSITIVE.to_bits(),
        f64::MIN_POSITIVE.to_bits() - 1,
        f64::MIN_POSITIVE.to_bits() + 1,
        0x000f_ffff_ffff_ffff,
        f(1e16),
        f(9999999999999998.0),
        f(1e15),
        f(123456789012345680.0),
        f(1e-4),
        f(9.999999999999999e-5),
        f(1e-5),
        f(0.00012345678901234567),
        f(1e100),
        f(1e-100),
        f(1e300),
        f(1e-300),
        f(1.7976931348623157e308),
        f(4.35),
        f(2.2250738585072014e-308),
        f(f64::EPSILON),
        f(std::f64::consts::PI),
        f(std::f64::consts::E),
        f(-std::f64::consts::PI),
        f(100.0),
        f(1e7),
        f(12345678.9),
    ];
    for base in [1e16f64, 1e-4f64, 1e15, 1e-3, 1.0, 10.0, 0.1, 1e21, 1e-7] {
        for d in [-3i64, -2, -1, 0, 1, 2, 3] {
            v.push((base.to_bits() as i64 + d) as u64);
        }
    }
    for ef in 1u64..2047 {
        let b = ef << 52;
        v.push(b);
        v.push(b + 1);
        v.push(b - 1);
        v.push(b | 0x000f_ffff_ffff_ffff);
    }
    for sh in 0..52 {
        v.push(1u64 << sh);
    }
    let mut rng = Rng(0x00f6_4f64_0000_0001);
    for i in 0..3000 {
        let x = match i % 5 {
            0 => rng.next(),
            1 => {
                let k = rng.below(1_000_000_000) as f64;
                let j = rng.below(12) as i32;
                (k / 10f64.powi(j)).to_bits()
            }
            2 => (rng.next() >> rng.below(64)) as f64 as u64,
            3 => {
                let m = 1.0 + (rng.below(1 << 52) as f64) / (1u64 << 52) as f64;
                let e = rng.below(80) as i32 - 20;
                (m * 2f64.powi(e)).to_bits()
            }
            _ => rng.next() & 0x800f_ffff_ffff_ffff,
        };
        let x = if i % 5 == 2 { (x as f64).to_bits() } else { x };
        v.push(x);
    }
    v
}

#[test]
fn fmt_f64_then_parse_f64_is_identity() {
    let vals = round_trip_values();
    assert!(vals.len() >= 3396, "bộ giá trị chỉ có {}", vals.len());
    let n = vals.len();
    let lits: Vec<String> = vals.iter().map(|v| format!("{v}u64")).collect();
    let src = format!(
        "ƒ main() ! {{io}} {{\n  o ≔ root_out();\n  vals ≔ [{}];\n  μbad ≔ 0u64;\n  μi ≔ 0usize;\n  ⟳ i < {n}usize ↓ {n}usize - i {{\n    μb ≔ [0u8; 32];\n    x ≔ core::f64_from_bits(vals[i]);\n    len_ ≔ std::fmt_f64(&!b, x);\n    ok ≔ ⌥ (&b[0usize..len_]).parse_f64() {{\n      Ok(y) ↦ ⎇ x.is_nan() ∧ y.is_nan() {{ true }} ⇝ {{ y.to_bits() == x.to_bits() }},\n      Err(er) ↦ false\n    }};\n    ⎇ ok {{ }} ⇝ {{ bad ← bad + 1u64; o.write_u64(vals[i]); o.write_str(\"\\n\"); }}\n    i ← i + 1usize;\n  }}\n  o.write_str(\"bad \");\n  o.write_u64(bad);\n  o.write_str(\"\\n\");\n}}\n",
        lits.join(", ")
    );
    let (exe, _art) = build(&src, "roundtrip").unwrap_or_else(|e| panic!("dựng exe: {e}"));
    let out = Command::new(&exe).output().expect("chạy exe");
    let _ = std::fs::remove_file(&exe);
    assert!(out.status.success(), "exe lỗi: {:?}", out.status);
    let got = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(
        got, "bad 0\n",
        "vòng fmt_f64 → parse_f64 không đồng nhất:\n{got}"
    );
}

// ------------------------------------------------------------------ ba nguồn trên khối nhỏ
fn fold(h: u64, x: u64) -> u64 {
    h.wrapping_mul(31).wrapping_add(x)
}

fn small_program(strs: &[&str]) -> String {
    let mut body = String::new();
    for s in strs {
        body.push_str(&format!("  h ← one(h, \"{s}\");\n"));
    }
    format!(
        "ƒ one(h: u64, s: &str) → u64 ! ∅ {{\n  ⌥ s.parse_f64() {{\n    Ok(v) ↦ (h *% 31u64 +% 0u64) *% 31u64 +% v.to_bits(),\n    Err(er) ↦ ⌥ er {{\n      std::ParseError::Empty ↦ (h *% 31u64 +% 1u64) *% 31u64 +% 0u64,\n      std::ParseError::Invalid ↦ (h *% 31u64 +% 2u64) *% 31u64 +% 0u64,\n      std::ParseError::Overflow ↦ (h *% 31u64 +% 3u64) *% 31u64 +% 0u64\n    }}\n  }}\n}}\nƒ main() → u64 ! ∅ {{\n  μh ≔ 0u64;\n{body}  h\n}}\n"
    )
}

#[test]
fn parse_f64_interpreter_equals_llvm_equals_model() {
    let cases: [&[&str]; 6] = [
        &["0.1", "-0", "1e400"],
        &["5e-324", "2.4703282292062328e-324", "abc"],
        &["", "+inf", "-NaN"],
        &["9007199254740993", "1.7976931348623157e308", "123.456e-2"],
        &["2.2250738585072011e-308", "8.41e21", "1e23"],
        &["0.000001", ".5e1", "1e"],
    ];
    for (ci, chunk) in cases.iter().enumerate() {
        let mut want = 0u64;
        for s in *chunk {
            let (c, b) = model(s);
            want = fold(fold(want, c), b);
        }
        let src = small_program(chunk);
        let (exe, art) =
            build(&src, &format!("tri{ci}")).unwrap_or_else(|e| panic!("khối {ci}: {e}"));
        let result_file = exe.with_extension("result");
        let _ = std::fs::remove_file(&result_file);
        let _ = Command::new(&exe)
            .env("GRITRT_RESULT_FILE", &result_file)
            .output()
            .expect("chạy exe");
        let llvm = std::fs::read_to_string(&result_file).ok();
        let _ = std::fs::remove_file(&result_file);
        let _ = std::fs::remove_file(&exe);
        let interp = run_main(art);
        assert_eq!(interp.end, RunEnd::Normal, "thông dịch khối {ci}");
        assert_eq!(
            llvm.as_deref(),
            Some(want.to_string().as_str()),
            "llvm khối {ci}"
        );
        assert_eq!(
            norm(&interp.value).as_deref(),
            Some(want.to_string().as_str()),
            "thông dịch khối {ci}"
        );
    }
}

// ------------------------------------------------------------------ V4-11: mantissa dài + số mũ ≥ 6 chữ số
/// Mô hình ĐỘC LẬP theo đúng toán (không phải `str::parse`: dec2flt của Rust cắt số mũ ở 0x10000 nên SAI với mantissa ≥ 65 536 chữ số): chữ số đầu `d` (1..9)
/// theo sau là `z` số 0, hoặc `0.` + `z` số 0 + `d`; số mũ `±e`. Giá trị = d × 10^k với k tính bằng i128 (không tràn); bit = `str::parse` của `"{d}e{k}"` với k kẹp ±400.
fn exact_long(shape_frac: bool, d: u8, z: usize, neg: bool, e: u64) -> (String, u64) {
    let mant = if shape_frac {
        format!("0.{}{d}", "0".repeat(z))
    } else {
        format!("{d}{}", "0".repeat(z))
    };
    let e = e as i128;
    let base: i128 = if shape_frac {
        -(z as i128) - 1
    } else {
        z as i128
    };
    let k = base + if neg { -e } else { e };
    let k = k.clamp(-400, 400);
    let bits = format!("{d}e{k}")
        .parse::<f64>()
        .expect("mô hình")
        .to_bits();
    (format!("{mant}e{}{e}", if neg { "-" } else { "+" }), bits)
}

#[test]
fn parse_f64_long_mantissa_with_large_exponent_is_exact_fb_v4_11() {
    let mut rng = Rng(0x00f6_4f64_0b04_0011);
    let mut cases: Vec<(String, u64)> = Vec::new();
    for z in [0usize, 7, 65_535, 65_536, 66_000, 140_000] {
        for e in [
            65_536u64,
            99_999,
            100_000,
            655_360,
            1_234_567,
            99_999_999_999_999,
            10_000_000_000_000_000_000,
        ] {
            for neg in [true, false] {
                for frac in [false, true] {
                    cases.push(exact_long(frac, 1 + rng.below(9) as u8, z, neg, e));
                }
            }
        }
        // số mũ lệch nhẹ quanh độ dài mantissa ⇒ giá trị gần 10^t (chuẩn / phi chuẩn / 0 / inf)
        for t in [-330i64, -325, -324, -323, -1, 0, 1, 307, 308, 309, 320] {
            let e = z as i64 + t;
            if e >= 0 {
                cases.push(exact_long(false, 1 + rng.below(9) as u8, z, true, e as u64));
            }
        }
    }
    // sát ngưỡng bão hoà `e > n + 1000` (n = độ dài chuỗi): số mũ = n+999, n+1000, n+1001, cả hai dấu; và mantissa toàn số 0 với số mũ 20 chữ số (⇒ 0)
    for z in [0usize, 1_500, 70_000] {
        for off in [999i64, 1000, 1001] {
            for neg in [true, false] {
                for d in 1..=8usize {
                    let n = (1 + z) + 2 + d; // "1" + z số 0 + "e" + dấu + d chữ số
                    let e = n as i64 + off;
                    if e.to_string().len() == d {
                        cases.push(exact_long(false, 1 + rng.below(9) as u8, z, neg, e as u64));
                    }
                }
            }
        }
        cases.push((format!("{}e+12345678901234567890", "0".repeat(z.max(1))), 0));
        cases.push((
            format!("-{}e-12345678901234567890", "0".repeat(z.max(1))),
            1u64 << 63,
        ));
    }
    let (exe, _art) = build(STDIN_PROG, "long").unwrap_or_else(|e| panic!("dựng exe: {e}"));
    let mut input = Vec::new();
    for (s, _) in &cases {
        input.extend_from_slice(s.as_bytes());
        input.push(b'\n');
    }
    let mut child = Command::new(&exe)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("chạy exe");
    let mut stdin = child.stdin.take().expect("stdin");
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let out = child.wait_with_output().expect("chờ exe");
    writer.join().expect("ghi stdin");
    let _ = std::fs::remove_file(&exe);
    assert!(out.status.success(), "exe lỗi: {:?}", out.status);
    let got = String::from_utf8_lossy(&out.stdout).into_owned();
    let lines: Vec<&str> = got.lines().collect();
    assert_eq!(lines.len(), cases.len(), "số dòng ra ≠ số chuỗi vào");
    let bad: Vec<String> = cases
        .iter()
        .zip(&lines)
        .filter(|((_, b), l)| **l != format!("0 {b}"))
        .take(12)
        .map(|((s, b), l)| {
            let shown: String = s.chars().take(20).collect();
            let tail: String = s
                .chars()
                .rev()
                .take(20)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            format!(
                "{shown}…{tail} (dài {}): Grit {l} ≠ đúng toán 0 {b}",
                s.len()
            )
        })
        .collect();
    assert!(bad.is_empty(), "lệch:\n{}", bad.join("\n"));
    assert!(cases.len() >= 100, "bộ sinh quá ít ca: {}", cases.len());
}
