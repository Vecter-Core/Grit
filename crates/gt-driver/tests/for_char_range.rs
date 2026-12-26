//! `⟳ c in a..b` / `a..=b` trên `char` (semantics §20-§21): mỗi giá trị `char` trong khoảng đúng một lần, theo thứ tự tăng,
//! BỎ khoảng surrogate 0xD800..=0xDFFF (không phải giá trị `char`). Mô hình: range `char` của Rust. Thông dịch và exe LLVM
//! (dev, release, release-o2) phải khớp. Trước khi sửa: M5 báo E9901 "lặp trên range không phải số nguyên chưa hỗ trợ".
#[cfg(feature = "llvm")]
#[path = "support/test_dir.rs"]
mod test_dir;
#[cfg(feature = "llvm")]
use test_dir::TestDir;

use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;

fn lit(c: char) -> String {
    format!("'\\u{{{:X}}}'", c as u32)
}

fn mix(acc: u64, c: char) -> u64 {
    acc.wrapping_mul(1_000_003).wrapping_add(c as u64 + 1)
}

/// Một vòng: `stored` ⇒ range là giá trị giữ trong biến (đường đọc trường), ngược lại viết thẳng ở vòng lặp.
/// `skip` ⇒ `⊡` ở ký tự đó; `stop` ⇒ `⊠` ở ký tự đó.
struct Case {
    lo: char,
    hi: char,
    incl: bool,
    stored: bool,
    skip: Option<char>,
    stop: Option<char>,
}

fn model(c: &Case) -> u64 {
    let it: Box<dyn Iterator<Item = char>> = if c.incl {
        Box::new(c.lo..=c.hi)
    } else {
        Box::new(c.lo..c.hi)
    };
    let mut acc = 0u64;
    for x in it {
        if c.skip == Some(x) {
            continue;
        }
        if c.stop == Some(x) {
            break;
        }
        acc = mix(acc, x);
    }
    acc
}

fn emit(cases: &[Case]) -> (String, u64) {
    let mut src = String::new();
    let mut main = String::from("ƒ main() → u64 ! ∅ {\n  μtotal ≔ 0u64;\n");
    let mut total = 0u64;
    for (k, c) in cases.iter().enumerate() {
        let range = format!(
            "{}{}{}",
            lit(c.lo),
            if c.incl { "..=" } else { ".." },
            lit(c.hi)
        );
        src.push_str(&format!("ƒ f{k}() → u64 ! ∅ {{\n  μacc ≔ 0u64;\n"));
        let iter = if c.stored {
            src.push_str(&format!("  r ≔ {range};\n"));
            "r".to_string()
        } else {
            range
        };
        src.push_str(&format!("  ⟳ x in {iter} {{\n"));
        if let Some(s) = c.skip {
            src.push_str(&format!("    ⎇ x == {} {{ ⊡; }};\n", lit(s)));
        }
        if let Some(s) = c.stop {
            src.push_str(&format!("    ⎇ x == {} {{ ⊠; }};\n", lit(s)));
        }
        src.push_str("    acc ← acc *% 1000003u64 +% (x as u64) +% 1u64;\n  }\n  acc\n}\n");
        main.push_str(&format!("  total ← total *% 31u64 +% f{k}();\n"));
        total = total.wrapping_mul(31).wrapping_add(model(c));
    }
    src.push_str(&main);
    src.push_str("  total\n}\n");
    (src, total)
}

fn case(lo: u32, hi: u32, incl: bool, stored: bool) -> Case {
    Case {
        lo: char::from_u32(lo).expect("lo"),
        hi: char::from_u32(hi).expect("hi"),
        incl,
        stored,
        skip: None,
        stop: None,
    }
}

fn parse_u64(v: Option<&str>) -> Option<u64> {
    let v = v?;
    let v = v.strip_prefix("Int(").unwrap_or(v);
    v.split(',').next()?.trim().parse().ok()
}

fn run(src: &str, tag: &str) -> Vec<(String, Option<u64>)> {
    let opts = Options {
        edition: 1,
        ..Options::default()
    };
    let mut res = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &opts,
    )
    .expect("đầu vào hợp lệ");
    let errs: Vec<String> = res
        .report
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str().starts_with('E'))
        .map(|d| format!("{}: {}", d.code.as_str(), d.message))
        .collect();
    assert!(errs.is_empty(), "{tag}: gritc từ chối: {errs:?}\n{src}");
    #[allow(unused_mut)]
    let mut out = Vec::new();
    #[cfg(feature = "llvm")]
    {
        use gt_driver::pipeline::{attestation, mir_dump};
        let att = {
            let art = res.open_gate().expect("cổng mở");
            attestation(&res, &mir_dump(art))
        };
        let dir = TestDir::new("gt-charrange");
        for (pname, prof) in [
            ("dev", gt_codegen_llvm::Opt::Dev),
            ("release", gt_codegen_llvm::Opt::Release),
            ("release-o2", gt_codegen_llvm::Opt::ReleaseO2),
        ] {
            let exe = dir.join(format!("{tag}-{pname}.exe"));
            gt_driver::native::build_exe_profile(
                res.open_gate().expect("cổng"),
                &exe,
                true,
                &att,
                prof,
            )
            .unwrap_or_else(|e| panic!("{tag}/{pname}: backend lỗi: {e}\n{src}"));
            let r =
                gt_driver::native::run_exe_timeout(&exe, Some(std::time::Duration::from_secs(30)));
            let _ = std::fs::remove_file(&exe);
            assert_eq!(
                r.end,
                RunEnd::Normal,
                "{tag}/{pname}: exe {:?}\n{src}",
                r.end
            );
            out.push((format!("llvm-{pname}"), parse_u64(r.value.as_deref())));
        }
    }
    let art = res.take_gated().expect("cổng mở");
    let r = gt_driver::runner::run_main(art);
    assert_eq!(
        r.end,
        RunEnd::Normal,
        "{tag}: thông dịch {:?}\n{src}",
        r.end
    );
    out.push(("interp".to_string(), parse_u64(r.value.as_deref())));
    out
}

fn agree(cases: &[Case], tag: &str) {
    let (src, want) = emit(cases);
    for (backend, got) in run(&src, tag) {
        assert_eq!(got, Some(want), "{tag} ({backend}): kỳ vọng {want}\n{src}");
    }
}

#[test]
fn char_range_loops_visit_every_scalar_value_once() {
    let mut cases = Vec::new();
    // biên: ASCII, rỗng, ngược, một phần tử, hai phía khoảng surrogate, đầu và cuối miền `char`
    for (lo, hi) in [
        (0x61, 0x7A),
        (0x41, 0x41),
        (0x7A, 0x61),
        (0x0, 0x3),
        (0xD7FE, 0xD7FF),
        (0xD7FE, 0xE001),
        (0xD7FF, 0xE000),
        (0xE000, 0xE001),
        (0x10FFFD, 0x10FFFF),
        (0x10FFFF, 0x10FFFF),
    ] {
        for incl in [false, true] {
            for stored in [false, true] {
                cases.push(case(lo, hi, incl, stored));
            }
        }
    }
    // `⊡`/`⊠` ngay ở ký tự trước và sau khoảng surrogate, và `⊡` ở phần tử cuối
    for (skip, stop) in [
        (Some('\u{D7FF}'), None),
        (Some('\u{E000}'), None),
        (None, Some('\u{E000}')),
        (Some('\u{E002}'), None),
    ] {
        for incl in [false, true] {
            cases.push(Case {
                skip,
                stop,
                ..case(0xD7FD, 0xE002, incl, false)
            });
        }
    }
    agree(&cases, "fixed");
}

#[test]
fn random_char_ranges_match_rust_ranges() {
    let mut s = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = |n: u64| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s % n
    };
    let anchors = [0u32, 0x7F, 0xD7F0, 0xE000, 0xFFFF, 0x10_FFF0];
    let mut cases = Vec::new();
    while cases.len() < 60 {
        let base = anchors[next(anchors.len() as u64) as usize];
        let lo = base + next(16) as u32;
        let hi = if next(4) == 0 {
            base + next(16) as u32
        } else {
            lo + next(0x830) as u32
        };
        if char::from_u32(lo).is_none() || char::from_u32(hi).is_none() {
            continue;
        }
        cases.push(case(lo, hi, next(2) == 0, next(2) == 0));
    }
    agree(&cases, "random");
}
