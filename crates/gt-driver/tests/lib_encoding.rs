//! Khi tắt llvm, chỉ kiểm độ dài bằng MIR. Các ca Vec cần exe LLVM.
//! Arena chưa được MIR mô phỏng (std2_lib). So Vec với exe, độ dài với cả MIR và exe.
#[cfg(feature = "llvm")]
#[path = "support/lib_temp.rs"]
mod lib_temp;

use gt_driver::runner::run_main;
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;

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
        (
            "encoding.gt",
            include_str!("../../../lib/encoding/src/encoding.gt"),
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
#[cfg(feature = "llvm")]
const STD64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
#[cfg(feature = "llvm")]
const URL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
#[cfg(feature = "llvm")]
const HEX: &[u8] = b"0123456789abcdef";
#[cfg(feature = "llvm")]
fn encode(b: &[u8], abc: &[u8], pad: bool) -> Vec<u8> {
    let w = abc.len().ilog2() as usize;
    let mut bits = b
        .iter()
        .flat_map(|x| (0..8).rev().map(move |i| (x >> i) & 1))
        .collect::<Vec<_>>();
    bits.resize(bits.len().next_multiple_of(w), 0);
    let mut v = bits
        .chunks(w)
        .map(|c| abc[c.iter().fold(0, |a, &x| 2 * a + x as usize)])
        .collect::<Vec<_>>();
    if pad {
        v.resize(v.len().next_multiple_of(4), b'=');
    }
    v
}
#[cfg(feature = "llvm")]
fn decode(s: &[u8], abc: &[u8]) -> Result<Vec<u8>, String> {
    let hex = abc == HEX;
    let modulus = if hex {
        2
    } else if abc == STD64 || s.contains(&b'=') {
        4
    } else {
        1
    };
    if !s.len().is_multiple_of(modulus) || (!hex && s.len() % 4 == 1) {
        return Err("BadLength".into());
    }
    let mut bits = vec![];
    for (i, &x) in s.iter().enumerate() {
        if !hex && x == b'=' {
            if s.len() - i > 2 || s[i..].iter().any(|&y| y != b'=') {
                return Err("BadPadding".into());
            }
            break;
        }
        let d = abc
            .iter()
            .position(|&y| y == if hex { x.to_ascii_lowercase() } else { x })
            .ok_or_else(|| format!("InvalidByte({i}usize)"))?;
        bits.extend((0..abc.len().ilog2()).rev().map(|j| ((d >> j) & 1) as u8));
    }
    let (bytes, rest) = bits.as_chunks::<8>();
    if rest.contains(&1) {
        return Err(format!("InvalidByte({}usize)", bits.len() / 6 - 1));
    }
    Ok(bytes
        .iter()
        .map(|c| c.iter().fold(0, |a, &x| 2 * a + x))
        .collect())
}
#[cfg(feature = "llvm")]
fn arr(v: &[u8]) -> String {
    if v.is_empty() {
        return "[0u8;1]".into();
    }
    format!(
        "[{}]",
        v.iter()
            .map(|x| format!("{x}u8"))
            .collect::<Vec<_>>()
            .join(",")
    )
}
#[cfg(feature = "llvm")]
fn case(
    src: &mut String,
    calls: &mut Vec<String>,
    name: &str,
    input: &[u8],
    extra: &str,
    result: Result<Vec<u8>, String>,
) {
    let id = calls.len();
    calls.push(format!("c{id}()"));
    let mut want = vec![7, 9];
    let call = format!(
        "encoding::{name}_into(&!v,&x[0usize..{}usize]{extra})",
        input.len()
    );
    let check = if name.ends_with("decode") {
        let ok = match &result {
            Ok(_) => "Ok(_) ↦ true, Err(_) ↦ false".into(),
            Err(e) => format!("Ok(_) ↦ false, Err(e) ↦ e == encoding::DecodeError::{e}"),
        };
        format!("good ≔ ⌥ {call} {{ {ok} }};")
    } else {
        format!("{call}; good ≔ true;")
    };
    if let Ok(b) = result {
        want.extend(b)
    }
    src.push_str(&format!("ƒ c{id}() → bool ! {{mem}} {{ μar ≔ Arena::new(); μv ≔ Vec::new(&ar); v.push(7u8); v.push(9u8); x ≔ {}; {check} y ≔ {}; good ∧ same(v.as_slice(),&y[0usize..{}usize]) }}\n",arr(input),arr(&want),want.len()));
}
#[cfg(feature = "llvm")]
#[test]
fn encoding_vectors_and_random_errors_match_rust() {
    #[cfg(feature = "llvm")]
    let dir = lib_temp::TempDir::new("encoding_vectors_and_random_errors_match_rust");
    let mut rng = Rng(0xabc123);
    let mut counts = [0; 6];
    let vectors = [
        "", "Zg==", "Zm8=", "Zm9v", "Zm9vYg==", "Zm9vYmE=", "Zm9vYmFy",
    ];
    for seed in 0..39 {
        let b = if seed < 7 {
            b"foobar"[..seed].to_vec()
        } else {
            (0..rng.below(81)).map(|_| rng.next() as u8).collect()
        };
        if let Some(vector) = vectors.get(seed) {
            assert_eq!(encode(&b, STD64, true), vector.as_bytes());
            assert_eq!(encode(&b, HEX, false), &b"666f6f626172"[..2 * seed]);
        }
        let mut src = String::from(
            "ƒ same(a: &[u8], b: &[u8]) → bool ! ∅ { ⎇ a.len() != b.len() { ⏎ false; } ⇝ { } μi ≔ 0usize; ⟳ i < a.len() ↓ a.len() - i { ⎇ a[i] != b[i] { ⏎ false; } ⇝ { } i ← i + 1usize; } true }\n",
        );
        let mut calls = vec![];
        for (name, abc, pad, extra) in [
            ("hex", HEX, false, ""),
            ("base64", STD64, true, ""),
            ("base64url", URL, true, ",true"),
            ("base64url", URL, false, ",false"),
        ] {
            let v = encode(&b, abc, pad);
            case(
                &mut src,
                &mut calls,
                &format!("{name}_encode"),
                &b,
                extra,
                Ok(v.clone()),
            );
            let mut samples = vec![v.clone()];
            if abc == HEX {
                samples.push(v.to_ascii_uppercase())
            }
            let mut bad = v.clone();
            let i = rng.below((v.len() + 1) as u64) as usize;
            match seed % 5 {
                0 if !v.is_empty() => bad[i % v.len()] = rng.next() as u8,
                1 if !v.is_empty() => {
                    bad.remove(i % v.len());
                }
                2 => bad.insert(i, rng.next() as u8),
                3 => bad.insert(i, b'='),
                _ if abc != HEX => {
                    let len = 1 + seed % 2;
                    let bytes = [rng.next() as u8, rng.next() as u8];
                    bad = encode(&bytes[..len], abc, pad);
                    bad[len] = abc[abc.iter().position(|&x| x == bad[len]).unwrap() + 1];
                }
                _ => bad.push(255),
            }
            samples.push(bad);
            if seed == 0 {
                for s in [
                    "AAB=", "AAC=", "AAD=", "AAB", "Zm9vYmF", "AA=!", "=A", "A=A", "A", "AAAAA",
                    "/AAA", ":AAA", "@AAA", "[AAA", "`AAA", "{AAA", "gAAA", "====", "A===", "AA=A",
                    "AA==AAAA", "AAA ", "AA!!", "QR==", "QQ", "A=", "AAAAAA=A", "AAAA+/==",
                    "AAAA_w==", "ffFG", "!", "-w==", "QQ==", "FFFF",
                ] {
                    samples.push(s.as_bytes().to_vec())
                }
            }
            for (j, s) in samples.iter().enumerate() {
                let r = decode(s, abc);
                if j == 0 {
                    assert_eq!(r, Ok(b.clone()))
                }
                case(&mut src, &mut calls, &format!("{name}_decode"), s, "", r);
            }
        }
        src.push_str(&format!(
            "ƒ main() → u64 ! {{mem}} {{ ⎇ {} {{ 1u64 }} ⇝ {{ 0u64 }} }}",
            calls.join(" ∧ ")
        ));
        // main chỉ trả 1 nếu mọi cN() trong phép hội đều đã chạy.
        let (helpers, main) = src.split_once("ƒ main()").unwrap();
        let executed: Vec<_> = helpers
            .split("ƒ ")
            .skip(1)
            .filter(|body| {
                let (name, _) = body.split_once('(').unwrap();
                main.contains(&format!("{name}()"))
            })
            .collect();
        for (i, f) in [
            "hex_encode_into",
            "hex_decode_into",
            "base64_encode_into",
            "base64_decode_into",
            "base64url_encode_into",
            "base64url_decode_into",
        ]
        .iter()
        .enumerate()
        {
            let pat = format!("encoding::{f}(");
            counts[i] += usize::from(executed.iter().any(|body| body.contains(&pat)));
        }
        run(
            #[cfg(feature = "llvm")]
            &dir,
            &src,
            seed,
            false,
        );
    }
    assert!(counts.iter().all(|&x| x >= 30));
}
#[test]
fn encoding_lengths_match_rust() {
    #[cfg(feature = "llvm")]
    let dir = lib_temp::TempDir::new("encoding_lengths_match_rust");
    let mut rng = Rng(0xabc123);
    let mut counts = [0; 2];
    for seed in 0..39 {
        let m = usize::MAX;
        let mut lens = vec![];
        for n in [
            if seed < 7 {
                seed
            } else {
                rng.below(81) as usize
            },
            m,
            m - 1,
            m / 2,
            m / 2 + 1,
            m / 4 * 3 - 2,
            m / 4 * 3 - 1,
            m / 4 * 3,
            m / 4 * 3 + 1,
            m / 4 * 3 + 2,
            m / 4 * 3 + 3,
        ] {
            let q = n as u128;
            for (call, val) in [
                (format!("hex_encoded_len({n}usize)"), 2 * q),
                (
                    format!("base64_encoded_len({n}usize,true)"),
                    4 * q.div_ceil(3),
                ),
                (
                    format!("base64_encoded_len({n}usize,false)"),
                    (4 * q).div_ceil(3),
                ),
            ] {
                let expected = if val > m as u128 {
                    "None".into()
                } else {
                    format!("Some({val}usize)")
                };
                lens.push(format!("(encoding::{call} == {expected})"));
            }
        }
        let pure = format!(
            "ƒ main() → u64 ! ∅ {{ ⎇ {} {{ 1u64 }} ⇝ {{ 0u64 }} }}",
            lens.join(" ∧ ")
        );
        run(
            #[cfg(feature = "llvm")]
            &dir,
            &pure,
            seed,
            true,
        );
        for (i, name) in ["hex_encoded_len", "base64_encoded_len"].iter().enumerate() {
            counts[i] += usize::from(pure.contains(&format!("encoding::{name}(")));
        }
    }
    assert!(counts.iter().all(|&x| x >= 30));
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
        let r = gt_driver::native::run_exe_timeout(&exe, Some(std::time::Duration::from_secs(30)));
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
