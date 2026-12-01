//! ADR-P2-02 điều kiện (i), bộ sinh: chương trình số nguyên ngẫu nhiên của oracle M7 (`obgen`, như `llvm_diff` của gt-driver) với đầu vào
//! thiên về biên, nhúng vào `main`; mỗi (chương trình, đầu vào) dựng HAI exe (MIR→LLVM trực tiếp và MIR→GLIR→LLVM) — kết thúc + giá trị/loại
//! abort phải TRÙNG, thông dịch GLIR phải trùng exe qua GLIR, module GLIR→LLVM phải qua IR Guard + chốt (d)-tương đương. Chương trình mà `main`
//! chưa hạ được sang GLIR bị ĐẾM riêng (không so). Seed cố định ⇒ tất định.
#[path = "../../gt-oblig/tests/support/obgen.rs"]
mod obgen;
#[path = "../../gt-mir/tests/support/progen.rs"]
mod progen;
mod support;

use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;
use support::{Built, build_both, glir_interp, run, same};

fn lit(ty: obgen::Ity, v: i128) -> String {
    if ty.signed && v == ty.min() {
        format!("(-{}{} -% 1{})", ty.max(), ty.name, ty.name)
    } else {
        ty.lit(v)
    }
}

fn inputs(rng: &mut progen::Rng, ranges: &[(i128, i128)], count: usize) -> Vec<Vec<i128>> {
    (0..count)
        .map(|_| {
            ranges
                .iter()
                .map(|&(lo, hi)| {
                    let edges = [lo, lo + 1, hi - 1, hi, (lo + hi) / 2, 0, 1, -1];
                    if rng.chance(70) {
                        let e = edges[rng.below(edges.len() as u64) as usize];
                        if e >= lo && e <= hi {
                            return e;
                        }
                    }
                    let span = ((hi - lo).min(1 << 30)) as u64;
                    lo + rng.below(span + 1) as i128
                })
                .collect()
        })
        .collect()
}

#[test]
fn generated_integer_programs_behave_the_same_through_glir_and_directly() {
    let dir = std::env::temp_dir().join(format!("gt-glirllvm-gen-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("thư mục tạm");
    let (mut runs, mut compared, mut aborts, mut interp_eq, mut not_lowered, mut red) =
        (0, 0, 0, 0, 0, 0);
    let mut kinds: std::collections::BTreeMap<String, usize> = Default::default();
    let mut bad: Vec<String> = Vec::new();
    let seeds: u64 = std::env::var("GT_GLIRLLVM_SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(150);
    for seed in 1..=seeds {
        let mut g = obgen::OGen::new(seed);
        let p = g.program();
        let mut rng = progen::Rng(seed ^ 0x5151_7777_ABCD_0123 | 1);
        for (k, input) in inputs(&mut rng, &p.entry_ranges, 3).into_iter().enumerate() {
            runs += 1;
            let args: Vec<String> = input.iter().map(|v| lit(p.ty, *v)).collect();
            let src = format!(
                "{}ƒ main() → {} ! ∅ {{ entry({}) }}\n",
                p.src,
                p.ty.name,
                args.join(", ")
            );
            let Ok(res) = check(
                &[SourceInput {
                    name: "main.gt".to_string(),
                    text: src.clone(),
                }],
                &Options::default(),
            ) else {
                red += 1;
                continue;
            };
            let Some(art) = res.open_gate() else {
                red += 1;
                continue;
            };
            let stem = format!("s{seed}_{k}");
            let both = match build_both(&res, art, &dir, &stem) {
                Built::Ok(b) => b,
                Built::Skip(_) => {
                    not_lowered += 1;
                    continue;
                }
                Built::Bad(e) => {
                    bad.push(format!("#{seed} {input:?}: {e}\n{src}"));
                    continue;
                }
            };
            if !both.guard.is_empty() {
                bad.push(format!("#{seed}: Guard/chốt (d): {:?}", both.guard));
            }
            let d = run(&dir, &stem, "d");
            let gx = run(&dir, &stem, "g");
            if d.end == RunEnd::Limit || gx.end == RunEnd::Limit {
                continue;
            }
            if !same(&d, &gx) {
                bad.push(format!(
                    "#{seed} {input:?}: trực tiếp {d:?} ≠ qua GLIR {gx:?}\n{src}"
                ));
                continue;
            }
            compared += 1;
            if let RunEnd::Aborted(a) = &d.end {
                aborts += 1;
                *kinds.entry(a.clone()).or_default() += 1;
            }
            if let Some(i) = glir_interp(&both, Some(p.ty.signed)) {
                if same(&i, &gx) {
                    interp_eq += 1;
                } else {
                    bad.push(format!(
                        "#{seed} {input:?}: thông dịch GLIR {i:?} ≠ exe {gx:?}"
                    ));
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    println!(
        "GLIR→LLVM bộ sinh: {seeds} seed, {runs} lượt; so được {compared} (abort {aborts}: {kinds:?}); thông dịch GLIR ≡ exe {interp_eq}; main chưa hạ {not_lowered}; ĐỎ/không qua cổng {red}"
    );
    assert!(
        bad.is_empty(),
        "{} lệch/lỗi:\n{}",
        bad.len(),
        bad.join("\n")
    );
    // ngưỡng = số đo 2026-11-30 (150 seed: 99 lượt so được, 30 abort); chỉ được tăng
    assert!(
        compared >= 99 && aborts >= 30,
        "độ phủ giảm: {compared} lượt, {aborts} abort"
    );
}
