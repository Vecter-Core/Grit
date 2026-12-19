//! Khi tắt llvm, chạy check và đối chiếu MIR với kết quả kỳ vọng.
//! So mô hình Rust với MIR và (khi bật llvm) từng exe. Nạp cả std để kiểm mọi gói cùng cổng.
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
        (
            "random.gt",
            include_str!("../../../lib/random/src/random.gt"),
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
struct Pcg(u64, u64);
impl Pcg {
    fn new(seed: u64, seq: u64) -> Self {
        let mut p = Self(0, seq << 1 | 1);
        p.draw();
        p.0 = p.0.wrapping_add(seed);
        p.draw();
        p
    }
    fn draw(&mut self) -> u32 {
        let x = self.0;
        self.0 = x.wrapping_mul(6364136223846793005).wrapping_add(self.1);
        ((((x >> 18) ^ x) >> 27) as u32).rotate_right((x >> 59) as u32)
    }
    fn below(&mut self, b: u32) -> u32 {
        if b == 0 {
            return 0;
        }
        loop {
            let v = self.draw();
            if v as u64 >= (1u64 << 32) % b as u64 {
                return v % b;
            }
        }
    }
    fn below64(&mut self, b: u64) -> u64 {
        if b == 0 {
            return 0;
        }
        loop {
            let v = (u128::from(self.draw()) << 32) | u128::from(self.draw());
            if v >= (1u128 << 64) % u128::from(b) {
                return (v % u128::from(b)) as u64;
            }
        }
    }
    fn real(&mut self) -> f64 {
        let k = ((self.draw() as u64 >> 5) << 26) | (self.draw() as u64 >> 6);
        k as f64 * 2f64.powi(-53)
    }
}
fn split(x: &mut u64) -> u64 {
    *x = x.wrapping_add(0x9e3779b97f4a7c15);
    let a = (*x ^ (*x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    let b = (a ^ (a >> 27)).wrapping_mul(0x94d049bb133111eb);
    b ^ (b >> 31)
}
fn vectors() {
    let mut p = Pcg::new(42, 54);
    for v in [
        0xa15c02b7, 0x7b47f409, 0xba1d3330, 0x83d2f293, 0xbfa4784b, 0xcbed606e,
    ] {
        assert_eq!(p.draw(), v);
    }
    assert_eq!(split(&mut 0), 0xe220a8397b1dcdaf);
}
#[test]
fn random_matches_rust() {
    #[cfg(feature = "llvm")]
    let dir = lib_temp::TempDir::new("random");
    let mut rng = Rng(0xdead_beef_cafe_1234);
    vectors();
    let mut counts = [0; 8];
    for seed in 0..=42 {
        let (x, y, mut z) = match seed {
            0 => (42, 54, 0),
            1 => (u64::MAX, u64::MAX, u64::MAX),
            41 => (0, 0, 0),
            42 => (164005, 0, 0),
            _ => (rng.next(), rng.next(), rng.next()),
        };
        let mut p = Pcg::new(x, y);
        let mut start = format!(
            "μp ≔ random::Pcg32::new({x}u64,{y}u64); μg ≔ random::SplitMix64::new({z}u64);"
        );
        let mut checks = vec![];
        start.push_str("μp2 ≔ p; μg2 ≔ g;");
        let mut q = Pcg::new(x, y);
        let mut w = z;
        if seed == 42 {
            let mut probe = Pcg::new(x, y);
            assert_eq!(
                std::iter::from_fn(|| Some(probe.draw()))
                    .take_while(|&v| v < 2147483647)
                    .count(),
                22
            );
            checks.push(format!(
                "p2.next_below(2147483649u32) == {}u32",
                q.below(2147483649)
            ));
        }
        for _ in 0..2 {
            checks.push(format!("g2.next_u64() == {}u64", split(&mut w)));
            checks.push(format!("p2.next_u32() == {}u32", q.draw()));
            if seed == 0 && checks.len() == 2 {
                let v = 0x7b47f409u32;
                let b = v.wrapping_neg();
                assert_eq!((1u64 << 32) % u64::from(b), u64::from(v));
                assert_eq!(q.below(b), v);
                checks.push(format!("p2.next_below({b}u32) == {v}u32"));
            }
        }
        for b in [
            0,
            1,
            1 << 32,
            (1 << 32) + 1,
            1 << 63,
            (1 << 63) + 1,
            u64::MAX,
            rng.next(),
        ] {
            checks.push(format!("p2.next_below64({b}u64) == {}u64", q.below64(b)));
        }
        checks.push(format!("p2.next_u32() == {}u32", q.draw()));
        for _ in 0..6 {
            checks.push(format!("p.next_u32() == {}u32", p.draw()));
        }
        for b in [0, 1, 2, 3, 7, 1 << 31, (1 << 31) + 1, u32::MAX] {
            checks.push(format!("g.next_u64() == {}u64", split(&mut z)));
            checks.push(format!("p.next_below({b}u32) == {}u32", p.below(b)));
            checks.push(format!(
                "p.next_f64().to_bits() == {}u64",
                p.real().to_bits()
            ));
        }
        let mut a = (0..seed).collect::<Vec<u32>>();
        let ty = match seed {
            41 => "u8",
            42 => "u64",
            _ => "u32",
        };
        assert!(checks.len() <= 56);
        start.push_str(&format!("μa ≔ [0{ty}; {seed}];"));
        for i in &a {
            start.push_str(&format!("a[{i}usize] ← {i}{ty};"));
        }
        for n in (2..=seed).rev() {
            a.swap((n - 1) as usize, p.below(n) as usize);
        }
        let mask = checks
            .iter()
            .enumerate()
            .map(|(i, c)| format!("⎇ {c} {{ }} ⇝ {{ errors_ ← errors_ + {}u64; }}", 1u64 << i))
            .collect::<String>();
        let perm = a
            .iter()
            .enumerate()
            .map(|(i, v)| {
                format!("⎇ a[{i}usize] ≠ {v}{ty} {{ errors_ ← errors_ + 288230376151711744u64; }}")
            })
            .collect::<String>();
        let src = format!(
            "ƒ main() → u64 ! ∅ {{ μerrors_ ≔ 0u64; {start} {mask} random::shuffle(&!p,&!a); {perm} ⎇ p.next_u32() ≠ {}u32 {{ errors_ ← errors_ + 72057594037927936u64; }} errors_ }}",
            p.draw()
        );
        // main chạy tuần tự. Đếm đúng lời gọi có tên gói hoặc receiver.
        let main = src.split_once("ƒ main()").unwrap().1;
        for (i, name) in [
            "random::Pcg32::new(",
            "random::SplitMix64::new(",
            ".next_u32(",
            ".next_u64(",
            ".next_below(",
            ".next_f64(",
            ".next_below64(",
            "random::shuffle(",
        ]
        .iter()
        .enumerate()
        {
            counts[i] += usize::from(main.contains(name));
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
                panic!(
                    "#{seed}: {backend} sai {failed:?}, số vị trí sai {}, sai lần rút sau xáo {}, mặt nạ {results:?}",
                    bits >> 58,
                    bits & (1 << 56) != 0
                );
            }
        }
    }
    assert!(counts.into_iter().all(|s| s >= 30));
}
