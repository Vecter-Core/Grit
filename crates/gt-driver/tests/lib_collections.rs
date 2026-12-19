//! Oracle Arena cho collections với VecDeque và BinaryHeap độc lập của Rust.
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
use std::collections::{BinaryHeap, VecDeque};
fn program(seed: u64) -> (String, u64) {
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
    for x in [7, 2, 4, 2, 1] {
        src.push_str(&format!("m.push(Rev {{ v: {x}u64 }});\n"));
    }
    for x in [1, 2, 2, 4, 7] {
        mix!("rv(m.pop())", x);
    }
    let mut ops = vec![
        2, 3, 8, 4, 5, 1, 1, 1, 1, 0, 0, 4, 5, 6, 7, 7, 7, 7, 7, 7, 8, 8, 8, 8, 8, 8, 9,
    ];
    for _ in 0..9 {
        ops.extend([1, 2]);
    }
    ops.extend((0..32).map(|_| r.below(15)));
    for (step, op) in ops.into_iter().enumerate() {
        let x = if (14..20).contains(&step) {
            3
        } else {
            r.below(12)
        };
        let i = if step < 5 {
            99
        } else {
            r.below(q.len() as u64 + 1) as usize
        };
        match op {
            0 | 10 => {
                q.push_back(x);
                src.push_str(&format!("q.push_back({x}u64);\n"));
            }
            1 | 11 => {
                q.push_front(x);
                src.push_str(&format!("q.push_front({x}u64);\n"));
            }
            2 => mix!("ov(q.pop_back())", ov(q.pop_back())),
            3 => mix!("ov(q.pop_front())", ov(q.pop_front())),
            4 => mix!(format!("ov(q.get({i}usize))"), ov(q.get(i).copied())),
            5 => {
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
            7 | 12 | 13 => {
                h.push(x);
                src.push_str(&format!("h.push({x}u64);\n"));
            }
            8 | 14 => mix!("ov(h.pop())", ov(h.pop())),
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
    (src, acc)
}
#[test]
fn collections_match_rust_models() {
    let mut counts = std::collections::BTreeMap::new();
    for seed in 1..=32u64 {
        let (src, want) = program(seed);
        for name in "Deque::new q.len q.is_empty q.capacity q.push_back q.push_front q.pop_back q.pop_front q.front q.back q.get q.set q.clear Heap::new h.len h.is_empty h.push h.pop h.peek h.clear".split_whitespace(){
*counts.entry(name).or_insert(0)+=usize::from(src.contains(&format!("{name}(")));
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
            use gt_driver::pipeline::{attestation, mir_dump};
            let att = {
                let art = res.open_gate().expect("cổng mở");
                attestation(&res, &mir_dump(art))
            };
            let dir =
                std::env::temp_dir().join(format!("gt-std-collections-{}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("tạo thư mục");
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
    for (name, n) in counts {
        assert!(n >= 30, "{name}: {n}");
    }
}
