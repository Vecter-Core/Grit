//! NGHIÊN CỨU R8 §11 (docs/research/R8_RANKING.md): R8 chứng minh dừng cho các dạng mà KNOWN_LIMITATIONS ghi là M8 chặn oan
//! (quá 24 biến của biến thể, bước tiến biến, điều kiện `!=`, phép nhân, biến thể từ local chép từ trường), và vẫn bác vòng sai.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
#[path = "support/coverage.rs"]
mod coverage;
use gt_oblig::analysis::DomainQuery;
use gt_oblig::driver::build_prog_info;
use gt_oblig::ir::Prop;

/// R8 nhận khi MỌI vòng của MỌI thân có hàm xếp hạng được kernel chứng nhận (như `rankbench`).
fn r8_accepts(src: &str) -> bool {
    let t = common::run(&[("main.gt", src)]);
    assert!(t.report.diagnostics.is_empty(), "lỗi kiểu: {src}");
    let m = gt_mir::lower_program(&t);
    let info = build_prog_info(&t, &m);
    let mut coverage = coverage::Coverage::default();
    m.bodies.iter().all(|b| {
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
        let (o, t) = gt_invcheck::check_body_term(b, &cv, &gs.rf, &opts);
        coverage.check(b, &o, &t)
    }) && coverage.ranked
}

/// `n` vòng đếm độc lập, mỗi vòng biến riêng (như `many_loops` của gt-term); vòng trong `bad` không tăng biến đếm.
fn many_loops(n: usize, bad: &[usize]) -> String {
    let ps: Vec<String> = (1..=n).map(|k| format!("n{k}: u32")).collect();
    let mut body = String::new();
    for k in 1..=n {
        let step = if bad.contains(&k) {
            String::new()
        } else {
            format!("i{k} ← i{k} + 1;")
        };
        body.push_str(&format!("  μi{k} ≔ 0u32; ⟳ i{k} < n{k} {{ {step} }}\n"));
    }
    format!("ƒ f({}) → () ! ∅ {{\n{body}}}\n", ps.join(", "))
}

#[test]
fn thirty_loops_beyond_the_zone_limit_are_proven() {
    // 30 vòng = 60 biến (> ZONE_MAX_VARS = 24): M8 bác các vòng từ thứ 13 (E0701); R8 không có giới hạn này
    assert!(r8_accepts(&many_loops(30, &[])));
}

#[test]
fn a_non_terminating_loop_among_thirty_is_still_rejected() {
    for bad in [1, 15, 30] {
        assert!(!r8_accepts(&many_loops(30, &[bad])), "vòng sai thứ {bad}");
    }
}

#[test]
fn documented_m8_imprecisions_are_proven() {
    for src in [
        // bước tiến là tham số dương (KNOWN_LIMITATIONS M8: `lo ← lo + w`)
        "ƒ f(n: u32, w0: u32) → () ! ∅ { ⎇ w0 > 0 { μlo ≔ 0u32; ⟳ lo < n { lo ← lo + w0; } } }",
        // điều kiện `!=` (KNOWN_LIMITATIONS M8: `∨`/`!=` không suy được biến thể)
        "ƒ f(n: u32) → () ! ∅ { μi ≔ 0u32; ⟳ i != n { i ← i + 1; } }",
        // phép nhân trong điều kiện
        "ƒ f(n: u32) → () ! ∅ { μi ≔ 0u32; ⟳ 2u32 * i < n { i ← i + 1; } }",
        // biến thể dùng local chép từ trường (mẫu tests/fail/E0702_variant_local_copied_from_field_known_imprecision.gt)
        "ƒ f(p: (usize, usize)) → usize ! ∅ { dp ≔ p.0; μk ≔ 0usize; ⟳ k < dp { k ← k + 1usize; } k }",
    ] {
        assert!(r8_accepts(src), "R8 phải nhận: {src}");
    }
}

#[test]
fn field_copy_loop_without_progress_is_rejected() {
    assert!(!r8_accepts(
        "ƒ f(p: (usize, usize)) → usize ! ∅ { dp ≔ p.0; μk ≔ 0usize; ⟳ k < dp { } k }"
    ));
}
