//! Khi tắt llvm, chạy check và đối chiếu MIR với kết quả kỳ vọng.
//! Oracle Arena cho collections với VecDeque và BinaryHeap độc lập của Rust.
#[cfg(feature = "llvm")]
#[path = "support/lib_temp.rs"]
mod lib_temp;
#[cfg(feature = "llvm")]
use gt_driver::pipeline::{attestation, mir_dump};
use gt_driver::runner::run_main;
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;
use std::collections::{BinaryHeap, VecDeque};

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

fn program(seed: u64) -> (String, u64, bool, usize) {
    let mut r = Rng(seed.wrapping_mul(0x9e3779b97f4a7c15));
    let mut q = VecDeque::new();
    let mut h = BinaryHeap::new();
    let mut peak = 0usize;
    let mut acc = 7u64;
    let mut src = String::from(
        "▢ Rev { v: u64 }
⊐ Copy for Rev { }
⊐ Ord for Rev { ƒ cmp(&self, o: &Rev) → Ordering ! ∅ { o.v.cmp(&self.v) } }
ƒ rv(o: Option<Rev>) → u64 ! ∅ { ⌥ o { Some(x) ↦ x.v, None ↦ 99u64 } }
ƒ bn(b: bool) → u64 ! ∅ { ⎇ b { 1u64 } ⇝ { 0u64 } }
ƒ ov(o: Option<u64>) → u64 ! ∅ { ⌥ o { Some(x) ↦ x +% 1u64, None ↦ 0u64 } }
ƒ snapshot<'a>(q: &collections::Deque<'a, u64>, h: &collections::Heap<'a, u64>, acc: u64) → u64 ! ∅ {
  (((((((acc *% 31u64 +% ov(q.front())) *% 31u64 +% ov(q.back())) *% 31u64 +% ov(h.peek())) *% 31u64 +% bn(q.is_empty())) *% 31u64 +% bn(h.is_empty())) *% 31u64 +% (h.len() as u64)) *% 31u64 +% (q.len() as u64)) *% 31u64 +% (q.capacity() as u64)
}
ƒ main() → u64 ! {mem} {
 ar ≔ Arena::new();
 μq ≔ collections::Deque::new(&ar);
 μh ≔ collections::Heap::new(&ar);
 μm ≔ collections::Heap::new(&ar);
 μacc ≔ 7u64;
 μok ≔ true;
",
    );
    macro_rules! mix {
        ($e:expr,$v:expr) => {{
            src.push_str(&format!("acc ← acc *% 31u64 +% {};\n", $e));
            acc = acc.wrapping_mul(31).wrapping_add($v);
        }};
    }
    // Phần tử thứ tám phải leo ba bậc. Xen kẽ rồi rút đến rỗng.
    for x in [7, 2, 4, 2, 6, 5, 3, 1] {
        src.push_str(&format!("m.push(Rev {{ v: {x}u64 }});\n"));
    }
    mix!("rv(m.peek())", 1);
    mix!("rv(m.pop())", 1);
    src.push_str("m.push(Rev { v: 0u64 });\n");
    mix!("rv(m.peek())", 0);
    for x in [0, 2, 2, 3, 4, 5, 6, 7, 99] {
        mix!("rv(m.pop())", x);
    }
    // 4→8 bằng push_back và 8→16 bằng push_front, đều từ head = 2.
    let mut ops = vec![
        2, 3, 8, 4, 5, 1, 1, 0, 0, 0, 0, 0, 0, 1, 15, 16, 17, 18, 19, 20, 6,
        // head = 15, hai pop liên tiếp qua ô 0.
        1, 0, 0, 3, 3, 6, 7, 9, 7, 7, 7, 7, 7, 7, 8, 8, 8, 8, 8, 8,
    ];
    for _ in 0..18 {
        ops.extend([1, 2]);
    }
    let random_len = 20 + r.below(40);
    ops.extend((0..random_len).map(|_| match r.below(64) {
        0..=35 => 7,
        36..=45 => r.below(2),
        46..=51 => 8,
        52..=61 => 2 + r.below(4),
        62 => 6,
        _ => 9,
    }));
    // 21 thao tác Rev và 14 lần đọc sau khi nở.
    let mut total = ops.len() + 21;
    let mut head = 0;
    let mut grew = false;
    let mut depth_peak = 0;
    for (step, op) in ops.into_iter().enumerate() {
        let x = match step {
            5..=13 => step as u64,
            29..=34 => 3,
            _ => r.below(12),
        };
        let i = match op {
            15 | 16 => 4,
            17 | 18 => q.len(),
            19 | 20 => usize::MAX,
            _ => r.below(q.len() as u64 + 1) as usize,
        };
        // LIB-COL quy định nở gấp đôi từ 4. Kiểm cả chính sách này và
        // bất biến capacity ≤ max(4, 2·peak). head chỉ theo dõi ca nở lệch đầu.
        let old_cap = if peak == 0 {
            0
        } else {
            peak.next_power_of_two().max(4)
        };
        if op == 3 && !q.is_empty() {
            head = (head + 1) % old_cap;
        }
        if op == 6 {
            head = 0;
        }
        match op {
            0 => {
                q.push_back(x);
                src.push_str(&format!("q.push_back({x}u64);\n"));
            }
            1 => {
                q.push_front(x);
                src.push_str(&format!("q.push_front({x}u64);\n"));
            }
            2 => mix!("ov(q.pop_back())", ov(q.pop_back())),
            3 => mix!("ov(q.pop_front())", ov(q.pop_front())),
            4 | 16 | 17 | 19 => mix!(format!("ov(q.get({i}usize))"), ov(q.get(i).copied())),
            5 | 15 | 18 | 20 => {
                if i < q.len() {
                    q[i] = x;
                }
                mix!(
                    format!("bn(q.set({i}usize, {x}u64))"),
                    u64::from(i < q.len())
                );
            }
            6 => {
                q.clear();
                src.push_str("q.clear();\n");
            }
            7 => {
                h.push(x);
                src.push_str(&format!("h.push({x}u64);\n"));
            }
            8 => mix!("ov(h.pop())", ov(h.pop())),
            _ => {
                h.clear();
                src.push_str("h.clear();\n");
            }
        }
        peak = peak.max(q.len());
        let cap = if peak == 0 {
            0
        } else {
            peak.next_power_of_two().max(4)
        };
        if cap > old_cap && old_cap > 0 {
            if step == 9 || step == 13 {
                assert_eq!(head, 2);
            }
            grew |= old_cap == 8 && head != 0;
            total += q.len();
            for (j, &v) in q.iter().enumerate() {
                mix!(format!("ov(q.get({j}usize))"), ov(Some(v)));
            }
        }
        if op == 1 {
            head = (head + cap - 1) % cap;
        }
        depth_peak = depth_peak.max(h.len());
        assert!(cap <= 4.max(2 * peak));
        src.push_str(&format!("ok ← ok ∧ q.capacity() == {cap}usize;\n"));
        src.push_str("acc ← snapshot(&q, &h, acc);\n");
        for v in [
            ov(q.front().copied()),
            ov(q.back().copied()),
            ov(h.peek().copied()),
            u64::from(q.is_empty()),
            u64::from(h.is_empty()),
            h.len() as u64,
            q.len() as u64,
            cap as u64,
        ] {
            acc = acc.wrapping_mul(31).wrapping_add(v);
        }
    }
    src.push_str("⎇ ok { acc } ⇝ { acc +% 1u64 }\n}\n");
    assert!((20..=200).contains(&total));
    (src, acc, grew, depth_peak)
}
#[test]
fn collections_match_rust_models() {
    let mut counts = std::collections::BTreeMap::new();
    let (mut growth, mut deep) = (0, 0);
    #[cfg(feature = "llvm")]
    let dir = lib_temp::TempDir::new("std-collections");
    for seed in 1..=32u64 {
        let (src, want, grew, peak) = program(seed);
        growth += usize::from(grew);
        deep += usize::from(peak >= 15);
        let (helpers, main) = src.split_once("ƒ main()").unwrap();
        let snapshot = helpers.split_once("ƒ snapshot").unwrap().1;
        let sampled = main.contains("acc ← snapshot(&q, &h, acc)");
        for name in [
            "Deque::new",
            "q.len",
            "q.is_empty",
            "q.capacity",
            "q.push_back",
            "q.push_front",
            "q.pop_back",
            "q.pop_front",
            "q.front",
            "q.back",
            "q.get",
            "q.set",
            "q.clear",
            "Heap::new",
            "h.len",
            "h.is_empty",
            "h.push",
            "h.pop",
            "h.peek",
            "h.clear",
        ] {
            let call = format!("{name}(");
            *counts.entry(name).or_insert(0) +=
                usize::from(main.contains(&call) || (sampled && snapshot.contains(&call)));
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
            let exe = dir.join(format!("collections{seed}.exe"));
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
    eprintln!("8→16 lệch đầu: {growth}, Heap ≥ 15: {deep}");
    assert!(growth >= 10 && deep >= 10);
    for (name, n) in counts {
        assert!(n >= 30, "{name}: {n}");
    }
}
