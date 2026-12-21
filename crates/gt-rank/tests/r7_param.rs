//! NGHIÊN CỨU R7 bước 3–4 (docs/research/R7_BOUNDS.md §7–§8): cận trên của hàm xếp hạng ở đầu vòng, hằng và theo tham số ổn định.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_oblig::analysis::DomainQuery;
use gt_oblig::driver::build_prog_info;
use gt_oblig::ir::{Prop, Term};

/// Giá trị của `t` khi local 1 (tham số `n`) bằng `n`.
fn eval(t: &Term, n: i128) -> Option<i128> {
    Some(match t {
        Term::Int(k) => k.to_i128()?,
        Term::Var(1) => n,
        Term::Add(a, b) => eval(a, n)? + eval(b, n)?,
        Term::Sub(a, b) => eval(a, n)? - eval(b, n)?,
        _ => return None,
    })
}

/// Cận ở mỗi đầu vòng của thân `f`: (cận hằng `M`, các cận theo tham số).
fn heads(src: &str) -> Vec<(Option<i128>, Vec<Term>)> {
    let t = common::run(&[("main.gt", src)]);
    assert!(t.report.diagnostics.is_empty(), "lỗi kiểu");
    let m = gt_mir::lower_program(&t);
    let info = build_prog_info(&t, &m);
    let b = m
        .bodies
        .iter()
        .find(|b| b.key.ends_with("::f"))
        .expect("thân f");
    let gs = gt_rank::guess(b);
    let mut cv: Vec<Vec<Prop>> = match DomainQuery::new(b, &info) {
        Some(q) => (0..b.blocks.len())
            .map(|bb| q.block_candidates(bb))
            .collect(),
        None => vec![Vec::new(); b.blocks.len()],
    };
    for (bb, extra) in gs.cands.into_iter().enumerate() {
        cv[bb].extend(extra);
    }
    let mut opts = gt_invcheck::options_for(b, &info);
    opts.entry_assumptions.clear();
    opts.rank_max = true;
    opts.rank_param = true;
    let (_, term) = gt_invcheck::check_body_term(b, &cv, &gs.rf, &opts);
    assert!(term.all_proven(), "R8 phải nhận vòng");
    term.heads
        .iter()
        .map(|h| (h.max_at_head, h.param_bounds.clone()))
        .collect()
}

#[test]
fn param_bound_counts_iterations_of_counting_loop() {
    let src = "ƒ f(n: u8, k: u8) → u8 ! ∅ { μi ≔ 0u8; ⟳ i < n { i ← i + 1u8; } i }\n\
               ƒ entry(a: u8) → u8 ! ∅ { f(a, a) }";
    let hs = heads(src);
    assert_eq!(hs.len(), 1);
    let (m, gs) = &hs[0];
    // cận hằng: hàm xếp hạng hợp lệ bị chặn bởi cận kiểu u8
    let m = m.expect("cận hằng");
    assert!((0..=255).contains(&m), "M = {m}");
    // cận theo tham số: với n = 7 vòng chạy đúng 7 lần; cận + 1 phải ≥ 7 (đúng) và nhỏ hơn hẳn cận hằng
    let best = gs
        .iter()
        .filter_map(|g| eval(g, 7))
        .min()
        .expect("có cận theo tham số n");
    assert!(best + 1 >= 7, "cận {best} + 1 < 7 vòng thật");
    assert!(
        best < m,
        "cận theo tham số {best} không tốt hơn cận hằng {m}"
    );
    // đo được: hàm xếp hạng `n − i` cùng bất biến `i ≤ n` cho đúng `g = n`, tức cận `n + 1` cho `n` vòng thật
    assert_eq!(best, 7);
}

#[test]
fn stable_params_lists_unwritten_params() {
    let src = "ƒ f(n: u8) → u8 ! ∅ { μi ≔ 0u8; ⟳ i < n { i ← i + 1u8; } i }\n\
               ƒ entry(a: u8) → u8 ! ∅ { f(a) }";
    let t = common::run(&[("main.gt", src)]);
    assert!(t.report.diagnostics.is_empty(), "lỗi kiểu");
    let m = gt_mir::lower_program(&t);
    for key in ["::f", "::entry"] {
        let b = m.bodies.iter().find(|b| b.key.ends_with(key)).unwrap();
        assert_eq!(gt_invcheck::stable_params(b), vec![1], "thân {key}");
    }
}
