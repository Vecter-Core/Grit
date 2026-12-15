//! Khảo sát 1500 chương trình của `term_oracle`: phân loại các chương trình M8 BÁC mà vẫn dừng trên đầu vào thử.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
#[path = "../../gt-term/tests/support/loopgen.rs"]
mod loopgen;
#[path = "../../gt-mir/tests/support/progen.rs"]
mod progen;
use gt_mir::interp::{Interp, Outcome, V};
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use std::collections::BTreeMap;

fn ity_of(name: &str) -> gt_types::IntTy {
    match name {
        "i32" => gt_types::IntTy::I32,
        "u32" => gt_types::IntTy::U32,
        "i64" => gt_types::IntTy::I64,
        "u8" => gt_types::IntTy::U8,
        _ => gt_types::IntTy::I16,
    }
}

fn main() {
    let n: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(1500);
    let show: usize = std::env::args()
        .nth(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    // `strip`: xoá MỌI biến thể vòng lặp người viết (`⟳ cond ↓ v {` → `⟳ cond {`) để đo riêng độ chính xác của phần TỰ SUY
    let strip = std::env::args().any(|a| a == "strip");
    let mut tally: BTreeMap<String, u64> = BTreeMap::new();
    let mut shown = 0;
    for seed in 1..=n {
        let mut g = loopgen::LGen::new(seed);
        let mut p = g.program();
        if strip {
            p.src = strip_loop_variants(&p.src);
        }
        let t = common::run(&[("main.gt", p.src.as_str())]);
        let m = gt_mir::lower_program(&t);
        let info = build_prog_info(&t, &m);
        let o = gt_term::check_termination(&t, &m, &info, &mut ZoneProver::new(24));
        let accepted = o.report.diagnostics.is_empty();
        let ty = ity_of(p.ty);
        let mut rng = progen::Rng(seed ^ 0x1357_9BDF_2468_ACE1 | 1);
        let mut diverged = false;
        for _ in 0..8 {
            let args: Vec<V> = (0..p.entry_params)
                .map(|_| V::Int(rng.below(26) as i128, ty))
                .collect();
            let mut it = Interp::new(&m, 300_000);
            match it.call_key("main::entry", args) {
                Outcome::OutOfFuel => diverged = true,
                Outcome::Bug(b) if b.contains("đệ quy quá sâu") => diverged = true,
                _ => {}
            }
        }
        if accepted || diverged {
            continue;
        }
        let mut codes: Vec<String> = o
            .report
            .diagnostics
            .iter()
            .map(|d| d.code.as_str().to_string())
            .collect();
        codes.sort();
        codes.dedup();
        let user_var = p.src.contains('↓');
        *tally
            .entry(format!(
                "{} biến thể người viết={}",
                codes.join("+"),
                user_var
            ))
            .or_default() += 1;
        *tally.entry("TỔNG".into()).or_default() += 1;
        if shown < show && !user_var {
            shown += 1;
            println!("#{seed} {codes:?}\n{}", p.src);
            for d in &o.report.diagnostics {
                println!("   {} {}", d.code.as_str(), d.message);
            }
        }
    }
    for (k, v) in &tally {
        println!("{v:6}  {k}");
    }
}

fn strip_loop_variants(src: &str) -> String {
    let mut out = String::new();
    let mut rest = src;
    while let Some(k) = rest.find('⟳') {
        out.push_str(&rest[..k]);
        let tail = &rest[k..];
        let brace = tail.find('{').unwrap_or(tail.len());
        let head = &tail[..brace];
        match head.find(" ↓ ") {
            Some(v) => {
                out.push_str(&head[..v]);
                out.push(' ');
            }
            None => out.push_str(head),
        }
        rest = &tail[brace..];
    }
    out.push_str(rest);
    out
}
