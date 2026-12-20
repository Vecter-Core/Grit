//! Khi tắt llvm, chạy check và đối chiếu MIR với kết quả kỳ vọng.
//! SortedMap so với BTreeMap qua MIR và LLVM.
#[cfg(feature = "llvm")]
#[path = "support/lib_temp.rs"]
mod lib_temp;
#[cfg(feature = "llvm")]
use gt_driver::pipeline::{attestation, mir_dump};
use gt_driver::runner::run_main;
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;
use std::collections::BTreeMap;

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
fn ov(o: Option<u64>) -> u64 {
    o.map_or(0, |x| x.wrapping_add(1))
}
fn inputs(main: &str) -> Vec<SourceInput> {
    [
        ("std.gt", STD),
        ("std_ord.gt", STD_ORD),
        ("std_ord_int.gt", STD_ORD_INT),
        (
            "collections.gt",
            include_str!("../../../lib/collections/src/collections.gt"),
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

fn pair(p: Option<(&u64, &u64)>) -> u64 {
    p.map_or(0, |(k, v)| k.wrapping_mul(1000).wrapping_add(*v))
}
fn program(seed: u64) -> (String, u64, usize) {
    let mut r = Rng(seed.wrapping_mul(0x9e3779b97f4a7c15));
    let mut m = BTreeMap::new();
    let mut acc = 7u64;
    let mut src = String::from(
        "
▢ Rev { v: u64, tag: u64 }
⊐ Copy for Rev { }
⊐ Ord for Rev { ƒ cmp(&self, o: &Rev) → Ordering ! ∅ { o.v.cmp(&self.v) } }
ƒ bn(b: bool) → u64 ! ∅ { ⎇ b { 1u64 } ⇝ { 0u64 } }
ƒ ov(o: Option<u64>) → u64 ! ∅ { ⌥ o { Some(x) ↦ x +% 1u64, None ↦ 0u64 } }
ƒ pair(o: Option<(u64,u64)>) → u64 ! ∅ { ⌥ o { Some((x,y)) ↦ x *% 1000u64 +% y, None ↦ 0u64 } }
ƒ tagged(o: Option<(Rev,u64)>) → u64 ! ∅ { ⌥ o { Some((x,y)) ↦ x.tag * 100u64 + y, None ↦ 0u64 } }
ƒ main() → u64 ! {mem} {
 ar ≔ Arena::new();
 μm ≔ collections::SortedMap::new(&ar);
 μrev ≔ collections::SortedMap::new(&ar);
 μacc ≔ 7u64;
",
    );
    macro_rules! mix {
        ($e:expr,$v:expr) => {{
            src.push_str(&format!("acc ← acc *% 31u64 +% {};\n", $e));
            acc = acc.wrapping_mul(31).wrapping_add($v);
        }};
    }
    for k in [2, 7, 3] {
        mix!(
            format!("ov(rev.insert(Rev {{ v: {k}u64, tag: {k}u64 }}, {k}u64))"),
            0
        );
    }
    mix!("(rev.lower_bound(&Rev { v: 3u64, tag: 0u64 }) as u64)", 1);
    mix!("(rev.upper_bound(&Rev { v: 7u64, tag: 0u64 }) as u64)", 1);
    mix!(
        "ov(rev.insert(Rev { v: 3u64, tag: 9u64 }, 42u64))",
        ov(Some(3))
    );
    mix!("tagged(rev.entry_at(1usize))", 342);
    mix!("tagged(rev.first())", 707);
    mix!("tagged(rev.last())", 202);
    mix!("ov(rev.get(&Rev { v: 3u64, tag: 0u64 }))", ov(Some(42)));
    mix!("ov(rev.remove(&Rev { v: 3u64, tag: 0u64 }))", ov(Some(42)));
    let mut peak = 0;
    let mut ops = vec![
        (4, 4),
        (5, 4),
        (6, 4),
        (7, 4),
        (8, 4),
        (0, 4),
        (0, 2),
        (0, 4),
        (4, 1),
        (4, 3),
        (4, 4),
        (4, 8),
        (2, 4),
        (3, 4),
        (5, 4),
        (6, 4),
        (4, 2),
        (2, 3),
        (3, 3),
        (1, 3),
        (0, 6),
        (0, 8),
        (0, 10),
        (1, 2),
        (11, 0),
        (1, 6),
        (11, 0),
        (1, 10),
        (11, 0),
        (0, 0),
        (0, u64::MAX),
        (4, u64::MAX),
        (8, usize::MAX as u64),
        (9, 4),
    ];
    if seed <= 10 {
        ops.extend((0..32).map(|i| (0, (i * 17 + seed) % 32)));
    }
    ops.extend((0..40).map(|_| {
        (
            match r.below(36) {
                11..=18 => 1,
                19..=24 => 4,
                op => op,
            },
            r.below(64),
        )
    }));
    for (op, k) in ops {
        let v = 1 + r.below(999);
        match op {
            1 | 10 => mix!(format!("ov(m.remove(&{k}u64))"), ov(m.remove(&k))),
            2 => mix!(format!("ov(m.get(&{k}u64))"), ov(m.get(&k).copied())),
            3 => mix!(
                format!("bn(m.contains_key(&{k}u64))"),
                u64::from(m.contains_key(&k))
            ),
            4 => {
                mix!(
                    format!("(m.lower_bound(&{k}u64) as u64)"),
                    m.range(..k).count() as u64
                );
                mix!(
                    format!("(m.upper_bound(&{k}u64) as u64)"),
                    m.range(..=k).count() as u64
                );
            }
            5 => mix!("pair(m.first())", pair(m.first_key_value())),
            6 => mix!("pair(m.last())", pair(m.last_key_value())),
            7 => mix!("bn(m.is_empty())", u64::from(m.is_empty())),
            8 => mix!(
                format!("pair(m.entry_at({k}usize))"),
                pair(m.iter().nth(k as usize))
            ),
            11 => {
                for i in 0..=m.len() {
                    mix!(format!("pair(m.entry_at({i}usize))"), pair(m.iter().nth(i)));
                }
            }
            9 => {
                src.push_str("m.clear();\n");
                m.clear();
            }
            _ => mix!(format!("ov(m.insert({k}u64,{v}u64))"), ov(m.insert(k, v))),
        }
        peak = peak.max(m.len());
        mix!("(m.len() as u64)", m.len() as u64);
    }
    for i in 0..=m.len() {
        mix!(format!("pair(m.entry_at({i}usize))"), pair(m.iter().nth(i)));
    }
    src.push_str("acc }");
    (src, acc, peak)
}
#[test]
fn sortedmap_matches_btreemap() {
    let mut counts = BTreeMap::new();
    let mut large = 0;
    #[cfg(feature = "llvm")]
    let dir = lib_temp::TempDir::new("std-sortedmap");
    for seed in 1..=32 {
        let (src, want, peak) = program(seed);
        large += usize::from(peak >= 30);
        for name in [
            "SortedMap::new",
            "m.len",
            "m.is_empty",
            "m.insert",
            "m.remove",
            "m.get",
            "m.contains_key",
            "m.first",
            "m.last",
            "m.entry_at",
            "m.lower_bound",
            "m.upper_bound",
            "m.clear",
        ] {
            *counts.entry(name).or_insert(0) += usize::from(
                src.split_once("ƒ main()")
                    .unwrap()
                    .1
                    .contains(&format!("{name}(")),
            );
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
        {
            let att = {
                let art = res.open_gate().expect("cổng mở");
                attestation(&res, &mir_dump(art))
            };
            let exe = dir.join(format!("sortedmap{seed}.exe"));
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
    assert!(large >= 10);
    for (name, n) in counts {
        assert!(n >= 30, "{name}: {n}");
    }
}
