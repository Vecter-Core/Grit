//! Rust ≡ MIR ≡ LLVM. Một triệu a chỉ chạy LLVM vì chi phí thông dịch.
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
}

fn inputs(main: &str) -> Vec<SourceInput> {
    [
        (
            "bitops.gt",
            include_str!("../../../lib/bitops/src/bitops.gt"),
        ),
        (
            "hashes.gt",
            include_str!("../../../lib/hashes/src/hashes.gt"),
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
// FIPS 180-4. Sinh hằng từ phần lẻ căn bậc hai và ba của số nguyên tố.
fn model(data: &[u8]) -> [u8; 32] {
    with_length(data, data.len() as u64 * 8)
}

fn with_length(data: &[u8], bits: u64) -> [u8; 32] {
    let primes: Vec<u32> = (2..)
        .filter(|n| (2..*n).all(|d| n % d != 0))
        .take(64)
        .collect();
    let frac = |x: f64| (x.fract() * 4294967296.) as u32;
    let mut state: [u32; 8] = std::array::from_fn(|i| frac(f64::from(primes[i]).sqrt()));
    let k: Vec<_> = primes.iter().map(|&p| frac(f64::from(p).cbrt())).collect();
    let mut msg = data.to_vec();
    msg.push(128);
    while msg.len() % 64 != 56 {
        msg.push(0)
    }
    msg.extend(bits.to_be_bytes());
    for chunk in msg.as_chunks::<64>().0 {
        let mut w: Vec<u32> = chunk
            .as_chunks::<4>()
            .0
            .iter()
            .map(|v| u32::from_be_bytes(*v))
            .collect();
        let mut regs = state;
        for i in 0..64 {
            if i >= 16 {
                let x = w[i - 15];
                let y = w[i - 2];
                w.push(
                    w[i - 16]
                        .wrapping_add(x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3))
                        .wrapping_add(w[i - 7])
                        .wrapping_add(y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10)),
                );
            }
            let [a, b, c, d, e, f, g, h] = regs;
            let t = h
                .wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25))
                .wrapping_add(g ^ (e & (f ^ g)))
                .wrapping_add(k[i])
                .wrapping_add(w[i]);
            let u = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22))
                .wrapping_add((a & b) | (c & (a | b)));
            regs = [t.wrapping_add(u), a, b, c, d.wrapping_add(t), e, f, g];
        }
        for (s, r) in state.iter_mut().zip(regs) {
            *s = s.wrapping_add(r)
        }
    }
    state.map(u32::to_be_bytes).concat().try_into().unwrap()
}
fn hex(d: &[u8]) -> String {
    d.iter().map(|v| format!("{v:02x}")).collect()
}
fn fnv(data: &[u8]) -> (u32, u64) {
    data.iter()
        .fold((0x811c9dc5, 0xcbf29ce484222325), |(a, b), &x| {
            (
                (a ^ u32::from(x)).wrapping_mul(16777619),
                (b ^ u64::from(x)).wrapping_mul(1099511628211),
            )
        })
}
#[test]
fn hashes_matches_rust() {
    #[cfg(feature = "llvm")]
    let dir = std::env::temp_dir().join(format!(
        "gt-hashes-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    #[cfg(feature = "llvm")]
    std::fs::create_dir(&dir).expect("tạo thư mục");
    #[cfg(feature = "llvm")]
    let _cleanup = {
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        Cleanup(dir.clone())
    };
    let mut rng = Rng(0xdead_beef_cafe_1234);
    let mut cases = vec![
        vec![],
        b"abc".to_vec(),
        b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq".to_vec(),
        vec![97; 1_000_000],
        vec![97],
    ];
    for (v, (start, end)) in cases.iter().zip([
        ("e3b0c442", "b855"),
        ("ba7816bf", "f20015ad"),
        ("248d6a61", "19db06c1"),
        ("cdc76e5c", "112cd0"),
    ]) {
        let s = hex(&model(v));
        assert!(s.starts_with(start) && s.ends_with(end), "{s}");
    }
    assert_eq!(fnv(b""), (0x811c9dc5, 0xcbf29ce484222325));
    assert_eq!(fnv(b"a"), (0xe40c292c, 0xaf63dc4c8601ec8c));
    assert_eq!(fnv(b"foobar"), (0xbf9cf968, 0x85944171f73967e8));
    for n in [55, 56, 63, 64, 119, 120, 300]
        .into_iter()
        .chain((0..32).map(|_| rng.next() as usize % 301))
        .collect::<Vec<_>>()
    {
        cases.push((0..n).map(|_| rng.next() as u8).collect());
    }
    let mut counts = std::collections::BTreeMap::new();
    for (seed, data) in cases.iter().enumerate() {
        let large = data.len() == 1_000_000;
        if large && !cfg!(feature = "llvm") {
            continue;
        }
        let d = model(data);
        let array = |v: &[u8]| {
            format!(
                "[{}]",
                v.iter()
                    .map(|x| format!("{x}u8"))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        };
        let input = if large {
            "[97u8; 1000]".into()
        } else if data.is_empty() {
            "[0u8; 1]".into()
        } else {
            array(data)
        };
        let mut calls = String::new();
        if large {
            calls.push_str(
                "μj ≔ 0usize; ⟳ j < 1000usize ↓ 1000usize - j { s.update(&v[..]); j ← j + 1; }",
            );
        } else {
            let mut pos = 0;
            if data.len() == 300 {
                calls.push_str(&format!(
                    "s.update(&v[..65usize]); snap_ ≔ s;
                    s.update(&v[..0usize]); s.update(&v[65usize..205usize]);
                    snap_.finish(&!one); verify_(&one, &{}, &!err_);",
                    array(&model(&data[..65]))
                ));
                pos = 205;
            }
            while pos < data.len() {
                let next = (pos + 1 + rng.next() as usize % 140).min(data.len());
                calls.push_str(&format!("s.update(&v[{pos}usize..{next}usize]);"));
                pos = next;
            }
        }
        let (a, b) = fnv(data);
        let once = if large {
            String::new()
        } else {
            format!(
                "hashes::sha256(&v[..{0}usize],&!one); ⎇ hashes::fnv1a32(&v[..{0}usize]) ≠ {a}u32 ∨ hashes::fnv1a64(&v[..{0}usize]) ≠ {b}u64 {{ err_ ← 1u64; }}",
                data.len()
            )
        };
        let extra = if large { "" } else { " ∨ one[i] ≠ want[i]" };
        // Trạng thái giả lập sau 2^61 - 1 byte, giữ IV và 63 byte đuôi bằng 0.
        let wrap = if seed == 0 {
            format!(
                "μnear_ ≔ hashes::near_limit_();
                near_.finish(&!one); verify_(&one, &{}, &!err_);
                near_.update(&v[..]); near_.finish(&!one); verify_(&one, &{}, &!err_);",
                array(&with_length(&[0; 63], u64::MAX - 7)),
                array(&with_length(&[0; 64], 0))
            )
        } else {
            String::new()
        };
        let src = format!(
            "ƒ verify_(got_: &[u8;32], expected_: &[u8;32], result_: &!u64) ! ∅ {{
 μj_ ≔ 0usize;
 ⟳ j_ < 32usize ↓ 32usize - j_ {{ ⎇ got_[j_] ≠ expected_[j_] {{ *result_ ← 4u64; }} j_ ← j_ + 1; }}
}}
ƒ main() → u64 ! ∅ {{
v ≔ {input}; μs ≔ hashes::Sha256::new();
μout ≔ [0xAAu8;32]; μone ≔ [0xAAu8;32]; μtxt ≔ [0xAAu8;64]; μerr_ ≔ 0u64;
{wrap} {calls} one ← [0xAAu8;32]; s.finish(&!out); {once} hashes::hex_digest32(&out,&!txt);
want ≔ {}; ascii ≔ {};
μi ≔ 0usize;
⟳ i < 32usize ↓ 32usize - i {{ ⎇ out[i] ≠ want[i]{extra} {{ err_ ← 2u64; }} i ← i + 1; }}
i ← 0usize;
⟳ i < 64usize ↓ 64usize - i {{ ⎇ txt[i] ≠ ascii[i] {{ err_ ← 3u64; }} i ← i + 1; }}
err_ }}",
            array(&d),
            array(hex(&d).as_bytes())
        );
        for name in [
            "Sha256::new(",
            ".update(",
            ".finish(",
            "::sha256(",
            "::fnv1a32(",
            "::fnv1a64(",
            "::hex_digest32(",
        ] {
            *counts.entry(name).or_insert(0usize) += usize::from(src.contains(name));
        }
        let mut sources = inputs(&src);
        if seed == 0 {
            sources[1].text.push_str("
◈ ƒ near_limit_() → Sha256 ! ∅ { μctx_ ≔ Sha256::new(); ctx_.bits ← 18446744073709551608u64; ctx_ }");
        }
        let mut res = check(&sources, &Options::default()).expect("đầu vào hợp lệ");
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
        #[cfg(feature = "llvm")]
        assert_eq!(llvm, 0, "LLVM #{seed}");
        if large {
            continue;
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
        let mir = got.expect("mask MIR");
        assert_eq!(mir, 0, "MIR #{seed}");
    }

    assert!(counts.values().all(|&n| n >= 30));
}
