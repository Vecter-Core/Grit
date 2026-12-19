//! So mô hình Rust với MIR và (khi bật llvm) từng exe. Nạp cả std để kiểm hai gói cùng cổng.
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
            "checksum.gt",
            include_str!("../../../lib/checksum/src/checksum.gt"),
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
// Duyệt từ bit cao với đa thức thuận, đảo thứ tự bit vào và ra.
fn model(data: &[u8]) -> [u32; 3] {
    let crc = |poly: u32| {
        let mut r = u32::MAX;
        for &b in data {
            r ^= u32::from(b.reverse_bits()) << 24;
            for _ in 0..8 {
                r = (r << 1) ^ if r >> 31 == 1 { poly } else { 0 };
            }
        }
        !r.reverse_bits()
    };
    // Tổng có trọng số, chỉ lấy dư ở cuối.
    let mut a = 1u64;
    let mut b = data.len() as u64;
    for (i, &v) in data.iter().enumerate() {
        a += u64::from(v);
        b += (data.len() - i) as u64 * u64::from(v);
    }
    [
        crc(0x04c11db7),
        crc(0x1edc6f41),
        ((b % 65521) << 16 | (a % 65521)) as u32,
    ]
}

#[test]
fn checksum_vectors_and_random_splits_match_rust() {
    assert_eq!(model(b"123456789"), [0xcbf43926, 0xe3069283, 0x091e01de]);
    assert_eq!(model(b""), [0, 0, 1]);
    assert_eq!(model(b"Wikipedia")[2], 0x11e60398);
    assert_eq!(model(&[0; 32])[1], 0x8a9136aa);
    assert_eq!(model(&[255; 32])[1], 0x62a8ab43);
    let mut cases = vec![
        (b"123456789".to_vec(), 4),
        (vec![], 0),
        (b"Wikipedia".to_vec(), 9),
        (vec![0; 32], 0),
        (vec![255; 32], 16),
        (vec![128; 200], 1),
    ];
    let mut rng = Rng(0x123456789abcdef);
    for _ in 0..32 {
        let n = rng.below(201);
        cases.push((
            (0..n).map(|_| rng.next() as u8).collect(),
            rng.below(n + 1) as usize,
        ));
    }
    cases.push((vec![255; 6000], 5552));
    let names = ["crc32", "crc32c", "adler32"];
    let mut counts = [0; 6];
    for (seed, (data, k)) in cases.iter().enumerate() {
        let n = data.len();
        let array = match n {
            0 => "[0u8; 1]".into(),
            6000 => "[255u8; 6000]".into(),
            _ => format!(
                "[{}]",
                data.iter()
                    .map(|b| format!("{b}u8"))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        };
        let mut checks = vec![];
        for (i, (name, value)) in names.iter().zip(model(data)).enumerate() {
            if n == 6000 && i != 2 {
                continue;
            }
            let init = usize::from(i == 2);
            for call in [
                format!("{name}(b)"),
                format!("{name}_update({init}u32,b)"),
                format!("{name}_update(checksum::{name}(left),right)"),
            ] {
                checks.push(format!("(checksum::{call} == {value}u32)"));
            }
        }
        let src = format!(
            "ƒ main() → u64 ! ∅ {{ x ≔ {array}; b ≔ &x[0usize..{n}usize]; left ≔ &x[0usize..{k}usize]; right ≔ &x[{k}usize..{n}usize]; ⎇ {} {{ 1u64 }} ⇝ {{ 0u64 }} }}",
            checks.join(" ∧ ")
        );
        for (i, name) in names.iter().enumerate() {
            for (j, suffix) in ["", "_update"].iter().enumerate() {
                counts[2 * i + j] +=
                    usize::from(src.contains(&format!("checksum::{name}{suffix}(")));
            }
        }
        let want = 1u64;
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
        {
            use gt_driver::pipeline::{attestation, mir_dump};
            let att = {
                let art = res.open_gate().expect("cổng mở");
                attestation(&res, &mir_dump(art))
            };
            let dir = std::env::temp_dir().join(format!("gt-checksum-{}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("tạo thư mục");
            let exe = dir.join(format!("sum{seed}.exe"));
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
            let _ = std::fs::remove_file(&exe);
            assert_eq!(r.end, RunEnd::Normal, "#{seed}: exe {:?}", r.end);
            let got: Option<u64> = r.value.as_deref().and_then(|v| v.trim().parse().ok());
            assert_eq!(got, Some(want), "#{seed}: exe LLVM ≠ mô hình\n{src}");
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
    assert!(counts.iter().all(|&n| n >= 30), "{counts:?}");
}
