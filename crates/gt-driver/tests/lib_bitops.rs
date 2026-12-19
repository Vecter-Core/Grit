//! So mô hình Rust với MIR và (khi bật llvm) từng exe. Nạp cả std để kiểm nhiều gói cùng cổng.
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
}

fn inputs(main: &str) -> Vec<SourceInput> {
    [
        ("std.gt", STD),
        ("std_ord.gt", STD_ORD),
        ("std_ord_int.gt", STD_ORD_INT),
        (
            "checksum.gt",
            include_str!("../../../lib/checksum/src/checksum.gt"),
        ),
        (
            "collections.gt",
            include_str!("../../../lib/collections/src/collections.gt"),
        ),
        (
            "encoding.gt",
            include_str!("../../../lib/encoding/src/encoding.gt"),
        ),
        (
            "bitops.gt",
            include_str!("../../../lib/bitops/src/bitops.gt"),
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
fn bitops_matches_rust() {
    #[cfg(feature = "llvm")]
    let dir = std::env::temp_dir().join(format!("gt-bitops-{}", std::process::id()));
    #[cfg(feature = "llvm")]
    std::fs::create_dir_all(&dir).expect("tạo thư mục");
    let mut rng = Rng(0xdead_beef_cafe_1234);
    let edges = [
        0,
        1,
        u64::MAX,
        1 << 63,
        1 << 32,
        (1 << 32) - 1,
        0xaaaa_aaaa_aaaa_aaaa,
        0x5555_5555_5555_5555,
    ];
    let mut counts = std::collections::BTreeMap::new();
    // Chia đều các tổ hợp biên, giữ cả y theo thứ tự sinh ban đầu.
    let mut batches = vec![Vec::new(); 32];
    let mut index = 0;
    for n in [0, 1, 31, 32, 33, 63, 64, 65, 200, u32::MAX] {
        for x in edges {
            batches[index].push((x, rng.next(), n));
            index = (index + 1) % batches.len();
        }
    }
    for (seed, batch) in batches.into_iter().enumerate() {
        let mut checks = Vec::new();
        let n = if seed == 0 {
            u32::MAX
        } else {
            (rng.next() % 201) as u32
        };
        let random = (rng.next(), rng.next(), n);
        macro_rules! compare {
            ($name:literal,$args:expr,$want:expr) => {{
                let expected = $want;
                checks.push(format!(
                    "bitops::{}({}) == {}{}",
                    $name,
                    $args,
                    expected,
                    std::any::type_name_of_val(&expected)
                ));
            }};
        }
        for (i, (x, y, n)) in std::iter::once(random).chain(batch).enumerate() {
            let w = x as u32;
            let h = (x >> 32) as u32;
            let pair = format!("{x}u64, {y}u64");
            let shift = format!("{x}u64, {n}u32");
            let wide = format!("{x}u64");
            let narrow = format!("{w}u32");
            compare!("and64", pair, x & y);
            compare!("or64", pair, x | y);
            compare!("xor64", pair, x ^ y);
            compare!("shl64", shift, x.checked_shl(n).unwrap_or(0));
            compare!("shr64", shift, x.checked_shr(n).unwrap_or(0));
            compare!("rotl64", shift, x.rotate_left(n));
            compare!("rotr64", shift, x.rotate_right(n));
            // Các phép còn lại chỉ phụ thuộc x, kiểm mỗi biên ở n = 0.
            if i > 0 && n != 0 {
                continue;
            }
            compare!("not64", wide, !x);
            compare!("lo32", wide, w);
            compare!("hi32", wide, h);
            compare!("join64", format!("{h}u32, {w}u32"), x);
            compare!("popcount32", narrow, w.count_ones());
            compare!("popcount64", wide, x.count_ones());
            compare!("leading_zeros32", narrow, w.leading_zeros());
            compare!("leading_zeros64", wide, x.leading_zeros());
            compare!("trailing_zeros32", narrow, w.trailing_zeros());
            compare!("trailing_zeros64", wide, x.trailing_zeros());
            compare!("swap_bytes32", narrow, w.swap_bytes());
            compare!("swap_bytes64", wide, x.swap_bytes());
        }
        // Một vị trí u32 và hai vị trí u64 cho mỗi chương trình.
        let w = 1u32 << seed;
        let narrow = format!("{w}u32");
        compare!("popcount32", narrow, w.count_ones());
        compare!("leading_zeros32", narrow, w.leading_zeros());
        compare!("trailing_zeros32", narrow, w.trailing_zeros());
        compare!("swap_bytes32", narrow, w.swap_bytes());
        for x in [1u64 << seed, 1u64 << (seed + 32)] {
            let wide = format!("{x}u64");
            compare!("leading_zeros64", wide, x.leading_zeros());
            compare!("trailing_zeros64", wide, x.trailing_zeros());
        }
        assert!(checks.len() <= 64);
        let mask = checks
            .iter()
            .enumerate()
            .map(|(bit, cmp)| {
                format!(
                    "⎇ {cmp} {{ }} ⇝ {{ errors_ ← errors_ + {}u64; }}",
                    1u64 << bit
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        let src = format!("ƒ main() → u64 ! ∅ {{ μerrors_ ≔ 0u64; {mask} errors_ }}");
        for cmp in &checks {
            let name = cmp.split_once("(").unwrap().0;
            counts
                .entry(name.to_owned())
                .or_insert_with(std::collections::BTreeSet::new)
                .insert(seed);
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
        let run = run_main(art);
        assert_eq!(run.end, RunEnd::Normal, "#{seed}: {:?}\n{src}", run.end);
        let got = run
            .value
            .as_deref()
            .and_then(|v| v.strip_prefix("Int("))
            .and_then(|v| v.split(',').next())
            .and_then(|v| v.parse::<u64>().ok());
        let mir = got.expect("mask MIR");
        let results = [
            ("MIR", mir),
            #[cfg(feature = "llvm")]
            ("LLVM", llvm),
        ];
        for (backend, bits) in &results {
            if *bits != 0 {
                let failed = checks
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| bits & (1u64 << i) != 0)
                    .collect::<Vec<_>>();
                panic!("#{seed}: {backend} sai {failed:?}, mặt nạ {results:?}");
            }
        }
    }
    #[cfg(feature = "llvm")]
    std::fs::remove_dir_all(dir).expect("dọn thư mục bitops");
    assert_eq!(counts.len(), 19);
    assert!(counts.values().all(|s| s.len() >= 30));
}
