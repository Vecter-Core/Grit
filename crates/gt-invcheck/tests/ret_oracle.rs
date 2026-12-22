//! R9. So mọi Return nguyên có tóm tắt trên MIR đủ check, kể cả trước abort.
//! Một test duy nhất vì cờ tóm tắt dùng chung toàn tiến trình.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
#[path = "../../gt-mir/tests/support/progen.rs"]
mod progen;
use gt_mir::MirOutput;
use gt_mir::interp::{Interp, Outcome, V};
use gt_oblig::analysis::{DomainQuery, analyze_body, set_ret_summary};
use gt_oblig::driver::build_prog_info;
use gt_oblig::driver::{OblOutput, analyze_program};
use gt_oblig::ir::{Budget, Obligation, Prover, Verdict};
use gt_oblig::prover::ZoneProver;
use gt_types::IntTy;
use std::collections::BTreeMap;

struct ZeroProver;
impl Prover for ZeroProver {
    fn name(&self) -> &'static str {
        "zero"
    }
    fn prove(&mut self, _: &Obligation, _: &mut Budget) -> Verdict {
        Verdict::Unknown
    }
}

fn mir_of(m: &MirOutput, o: &OblOutput) -> MirOutput {
    MirOutput {
        report: gt_diag::Diagnostics::new(1).finish(),
        bodies: o.bodies.clone(),
        keys: m.keys.clone(),
    }
}

fn generate(seed: u64) -> String {
    let mut r = progen::Rng(seed);
    let a = r.below(127) + 1;
    let b = r.below(120) + 1;
    let k = r.below(255) + 1;
    let n = r.below(6) + 1;
    let op = ["+%", "-%", "*%"][r.below(3) as usize];
    let call = ["direct", "even", "odd"][r.below(3) as usize];
    let value = ["pick(x)", "pick(x +% 1u8)", "pick(x *% 2u8)"][r.below(3) as usize];
    format!(
        r#"
ƒ pick(x: u8) → i32 ! ∅ {{
 ⎇ x < {k}u8 {{ ⏎ -{a}i32; }}
 ⎇ x > 250u8 {{ ⏎ {b}i32; }}
 ((x {op} {k}u8) as i32)
}}
ƒ bump(p: &!i8) → i32 ! ∅ {{
 *p ← *p {op} {a}i8;
 *p as i32
}}
ƒ spin(x: u8) → i32 ! ∅ ⊳ x > 0u8 ⊲ result >= -128i32 {{
 μi ≔ {n}u8;
 μv ≔ -{b}i8;
 ⟳ i > 0u8 {{
  v ← v +% {a}i8;
  i ← i - 1u8;
 }}
 bump(&!v)
}}
ƒ direct(x: u8) → i32 ! ∅ {{ ⎇ x == 0u8 {{ 1i32 }} ⇝ {{ direct(x - 1u8) }} }}
ƒ even(x: u8) → i32 ! ∅ {{ ⎇ x == 0u8 {{ 2i32 }} ⇝ {{ odd(x - 1u8) }} }}
ƒ odd(x: u8) → i32 ! ∅ {{ ⎇ x == 0u8 {{ 3i32 }} ⇝ {{ even(x - 1u8) }} }}
ƒ collect(x: u8) → i32 ! {{mem}} {{
 μar ≔ Arena::new();
 μv ≔ Vec::new(&ar);
 v.push({value});
 v.as_slice()[0]
}}
ƒ entry(x: u8) → i32 ! {{mem}} {{
 y ≔ pick(x) * 100i32;
 z ≔ spin(x) * 10i32;
 w ≔ collect(x);
 (y +% z +% w +% {call}({n}u8)) / (pick(x) + {a}i32)
}}
"#
    )
}

#[derive(Debug, Default)]
struct Coverage {
    certified: usize,
    rejected: usize,
    checked: usize,
    uncertified_returns: usize,
    no_summary: usize,
    normal: usize,
    abort: usize,
}

#[test]
fn differential_returns() {
    let seeds = std::env::var("R9_SEEDS").map_or(16, |s| s.parse::<u64>().unwrap());
    let mut counts = Coverage::default();
    let mut losses = BTreeMap::new();
    for seed in 1..=seeds {
        let src = generate(seed);
        let (t, m) = common::mir(&src);
        assert!(
            common::mir_codes(&m).is_empty(),
            "{seed} {:?}",
            common::mir_codes(&m)
        );
        set_ret_summary(false);
        let full = analyze_program(&t, &m, &mut ZeroProver);
        set_ret_summary(true);
        let info = build_prog_info(&t, &m);
        let fast = analyze_program(&t, &m, &mut ZoneProver::new(24));
        set_ret_summary(false);
        for o in [&full, &fast] {
            for d in &o.report.diagnostics {
                assert!(
                    !d.code.as_str().starts_with('E'),
                    "{seed} {} {} {src}",
                    d.code.as_str(),
                    d.message
                );
            }
        }
        // Theo thứ tự callee trước caller, chỉ truyền các khoảng đã chứng nhận.
        let mut certified = BTreeMap::new();
        let mut filtered = build_prog_info(&t, &m);
        assert!(filtered.ret_iv.is_empty());
        for node in &info.ret_order {
            if !info.ret_iv.contains_key(node) {
                continue;
            }
            let body = m.bodies.iter().find(|b| b.node == *node).unwrap();
            let q = DomainQuery::new(body, &info).unwrap();
            let candidates = (0..body.blocks.len())
                .map(|i| q.block_candidates(i))
                .collect::<Vec<_>>();
            let mut opts = gt_invcheck::options_for(body, &info);
            opts.ret_iv = certified.clone();
            if gt_invcheck::check_body(body, &candidates, &opts)
                .ret_ok
                .unwrap()
            {
                certified.insert(*node, opts.ret_goal.unwrap());
                filtered.ret_iv.insert(*node, info.ret_iv[node]);
                counts.certified += 1;
            } else {
                eprintln!(
                    "seed={seed} ret_ok=false {} {:?}",
                    body.key, info.ret_iv[node]
                );
                counts.rejected += 1;
            }
        }
        for body in &m.bodies {
            let judge = |i| analyze_body(body, i, &mut ZoneProver::new(24));
            let all = judge(&info);
            let safe = judge(&filtered);
            assert!(all.ice.is_none() && safe.ice.is_none());
            for block in all.discharged_blocks.difference(&safe.discharged_blocks) {
                if !losses.contains_key(&(body.key.clone(), *block)) {
                    eprintln!(
                        "seed={seed} {} bb{block} {:?}",
                        body.key, body.blocks[*block as usize].terminator
                    );
                }
                *losses.entry((body.key.clone(), *block)).or_insert(0usize) += 1;
            }
        }
        assert!(
            info.ret_iv.keys().any(|id| info.keys[id] == "main::pick"),
            "seed={seed} thiếu khoảng pick"
        );
        let reference = mir_of(&m, &full);
        let optimized = mir_of(&m, &fast);
        for x in 0..=255 {
            let args = vec![V::Int(x, IntTy::U8)];
            let mut ir = Interp::new(&reference, 200_000).with_types(&t);
            ir.int_returns = Some(Vec::new());
            let expected = ir.call_key("main::entry", args.clone());
            let actual = Interp::new(&optimized, 200_000)
                .with_types(&t)
                .call_key("main::entry", args);
            for (node, v) in ir.int_returns.unwrap() {
                if let Some(iv) = info.ret_iv.get(&node) {
                    assert!(
                        iv.contains(gt_oblig::I256::from_i128(v)),
                        "seed={seed} x={x} {:?} {v} outside {iv:?}\n{src}",
                        info.keys.get(&node)
                    );
                    counts.checked += 1;
                    if !certified.contains_key(&node) {
                        counts.uncertified_returns += 1;
                    }
                } else {
                    counts.no_summary += 1;
                }
            }
            match expected {
                Outcome::Value(_) => counts.normal += 1,
                Outcome::Abort(_) => counts.abort += 1,
                _ => panic!("{seed} {x} {expected:?} {src}"),
            }
            assert_eq!(expected, actual, "{seed} {x} {src}");
        }
    }
    eprintln!("{seeds} seeds, {counts:?}, lost={losses:?}");
    assert!(counts.checked > 0 && counts.normal > 0 && counts.abort > 0);
}
