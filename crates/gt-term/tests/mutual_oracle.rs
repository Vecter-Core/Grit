//! ADR-M8-01, oracle: nhóm 2–4 hàm gọi nhau, mỗi lời gọi GIỮ, GIẢM hoặc TĂNG `n`. Hai phép đối chiếu: (1) phán quyết khớp đúng mô hình
//! (nhận ⇔ không có cạnh tăng và đồ thị cạnh giữ không có chu trình); (2) chương trình được nhận thì thông dịch MIR chạy xong.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
#[path = "../../gt-mir/tests/support/progen.rs"]
mod progen;
use gt_mir::interp::{Interp, Outcome, V};
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;
use std::fmt::Write as _;

/// (nguồn, đích, bước): -1 giảm, 0 giữ, 1 tăng
type Edge = (usize, usize, i8);

fn generate(rng: &mut progen::Rng) -> (String, usize, Vec<Edge>) {
    let k = 2 + rng.below(3) as usize;
    let mut edges = Vec::new();
    let mut src = String::new();
    for f in 0..k {
        let mut body = String::new();
        for _ in 0..1 + rng.below(2) {
            let g = rng.below(k as u64) as usize;
            // nhiều cạnh giảm để có đủ chương trình được nhận; cạnh tăng hiếm
            let d: i8 = match rng.below(10) {
                0..=4 => -1,
                5..=8 => 0,
                _ => 1,
            };
            let call = match d {
                -1 => format!("⎇ n > 0u32 {{ f{g}(n - 1u32); }}"),
                0 => format!("f{g}(n);"),
                _ => format!("⎇ n < 3u32 {{ f{g}(n + 1u32); }}"),
            };
            let _ = write!(body, " {call}");
            edges.push((f, g, d));
        }
        let _ = writeln!(src, "ƒ f{f}(n: u32) ! ∅ ↓ n {{{body} }}");
    }
    (src, k, edges)
}

/// SCC của đồ thị gọi đầy đủ quyết định lời gọi nào là đệ quy; cạnh ngoài SCC không mang nghĩa vụ.
fn model_accepts(k: usize, edges: &[Edge]) -> bool {
    let reach = |only: Option<i8>| {
        let mut r = vec![vec![false; k]; k];
        for &(a, b, d) in edges {
            if only.is_none_or(|o| o == d) {
                r[a][b] = true;
            }
        }
        for m in 0..k {
            for a in 0..k {
                for b in 0..k {
                    r[a][b] |= r[a][m] && r[m][b];
                }
            }
        }
        r
    };
    let all = reach(None);
    let kept = reach(Some(0));
    edges.iter().all(|&(a, b, d)| {
        let recursive = all[b][a];
        !recursive || (d != 1 && !(d == 0 && kept[b][a]))
    })
}

#[test]
fn verdict_matches_the_model_and_accepted_groups_terminate() {
    let n: u64 = std::env::var("GT_MUTUAL_PROGRAMS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1500);
    let (mut accepted, mut rejected, mut with_kept) = (0u64, 0u64, 0u64);
    for seed in 1..=n {
        let mut rng = progen::Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (src, k, edges) = generate(&mut rng);
        let (t, m) = common::mir(&src);
        assert!(m.report.diagnostics.is_empty(), "#{seed}\n{src}");
        let info = build_prog_info(&t, &m);
        let o = check_termination(&t, &m, &info, &mut ZoneProver::new(24));
        let ok = o.report.diagnostics.is_empty();
        assert_eq!(ok, model_accepts(k, &edges), "#{seed}: lệch mô hình\n{src}");
        if !ok {
            rejected += 1;
            continue;
        }
        accepted += 1;
        if edges.iter().any(|e| e.2 == 0) {
            with_kept += 1;
        }
        for f in 0..k {
            let mut it = Interp::new(&m, 5_000_000);
            let out = it.call_key(
                &format!("main::f{f}"),
                vec![V::Int(3, gt_types::IntTy::U32)],
            );
            assert!(
                matches!(out, Outcome::Value(_)),
                "#{seed}: ĐƯỢC NHẬN nhưng f{f} không chạy xong: {out:?}\n{src}"
            );
        }
    }
    eprintln!("nhận {accepted} (có cạnh giữ: {with_kept}), bác {rejected}");
    if n >= 1500 {
        assert!(
            accepted >= 200 && with_kept >= 100 && rejected >= 300,
            "bộ sinh mất phủ: nhận {accepted} (có cạnh giữ {with_kept}), bác {rejected}"
        );
    }
}
