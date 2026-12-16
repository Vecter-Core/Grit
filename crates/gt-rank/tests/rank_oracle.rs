//! R8 oracle (docs/research/R8_RANKING.md §6): trên chương trình sinh của `gt-term` (bỏ `↓`, kiểu hẹp u8/i8), KHÔNG chương trình nào được R8 nhận
//! mà cạn nhiên liệu (oracle chạy MIR trên 16 đầu vào trải cả số âm và sát cận kiểu), M8 nhận thì R8 cũng nhận (trừ chương trình đệ quy, R8 không xét),
//! và số chương trình R8 nhận không tụt. N = `N_SEEDS` seed đầu (xác định; số liệu đầy đủ: `rankbench 3000 strip narrow` ⇒ R8 nhận 1182).
#[path = "support/bench.rs"]
mod bench;
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
#[path = "../../gt-term/tests/support/loopgen.rs"]
mod loopgen;
#[path = "../../gt-mir/tests/support/progen.rs"]
mod progen;

const N_SEEDS: u64 = 400;
/// Đo 2026-12-16 với N = 400 (`survey(400, true, true, 0)`).
const MIN_R8_ACCEPTS: u64 = 156;

#[test]
fn r8_accepts_are_sound_on_generated_loops() {
    let t = bench::survey(N_SEEDS, true, true, 0);
    let get = |k: &str| t.get(k).copied().unwrap_or(0);
    eprintln!("R8 oracle N={N_SEEDS}: {t:?}");
    assert_eq!(
        get("!!! R8 NHẬN, kiểu hẹp, MÀ CẠN NHIÊN LIỆU"),
        0,
        "R8 nhận chương trình lặp vô hạn (SAI): {t:?}"
    );
    assert_eq!(
        get("M8 nhận, R8 bác (không đệ quy)"),
        0,
        "R8 bác chương trình M8 nhận: {t:?}"
    );
    assert!(
        get("R8 nhận") >= MIN_R8_ACCEPTS,
        "R8 nhận {} < {MIN_R8_ACCEPTS}",
        get("R8 nhận")
    );
}

/// Hàm xếp hạng phải BỊ CHẶN DƯỚI (`0 ≤ f(ghost)`): `x − 5` giảm mỗi vòng nhưng KHÔNG ≥ 0 (x có thể là 0..4) ⇒ không được chứng nhận; `x − 0` thì được.
/// Trên miền số nguyên hữu hạn của oracle rankbench, bỏ điều kiện này không sinh chương trình sai nhận nào (mọi chuỗi giảm trong khoảng hữu hạn đều dừng) —
/// nên đột biến "bỏ `0 ≤ f` trong `check_rf`" cần khẳng định trực tiếp ở đây (xem docs/MUT_R8.jsonl).
#[test]
fn rank_candidate_must_be_bounded_below() {
    use gt_oblig::ir::{Prop, Term};
    let src = "ƒ f(a0: u8) → u8 ! ∅ { μi ≔ a0; ⟳ i != 3u8 { i ← i - 1u8; } i }\n";
    let t = common::run(&[("main.gt", src)]);
    assert!(t.report.diagnostics.is_empty());
    let m = gt_mir::lower_program(&t);
    let info = gt_oblig::driver::build_prog_info(&t, &m);
    let b = m
        .bodies
        .iter()
        .find(|b| b.key == "main::f")
        .expect("thân main::f");
    let gs = gt_rank::guess(b);
    let (&h, _) = gs.rf.iter().next().expect("một đầu vòng");
    let i = b
        .locals
        .iter()
        .position(|l| matches!(&l.kind, gt_mir::LocalKind::User { name, .. } if name == "i"))
        .expect("biến i");
    let var = Term::Var(u32::try_from(i).expect("u32"));
    let cv: Vec<Vec<Prop>> = {
        let q = gt_oblig::analysis::DomainQuery::new(b, &info).expect("domain");
        (0..b.blocks.len())
            .map(|bb| {
                let mut v = q.block_candidates(bb);
                v.extend(gs.cands[bb].clone());
                v
            })
            .collect()
    };
    let rank_of = |f: Term| {
        let rf = std::collections::BTreeMap::from([(h, vec![f])]);
        let (_, t) = gt_invcheck::check_body_term(b, &cv, &rf, &gt_invcheck::options_for(b, &info));
        t.heads
            .iter()
            .find(|x| x.head as usize == h)
            .and_then(|x| x.rank.clone())
    };
    let int = |n: i128| Term::Int(gt_oblig::I256::from_i128(n));
    assert!(
        rank_of(Term::sub(var.clone(), int(0))).is_some(),
        "đối chứng: x − 0 phải được chứng nhận"
    );
    assert!(
        rank_of(Term::sub(var, int(5))).is_none(),
        "x − 5 không bị chặn dưới (≥ 0) mà vẫn được chứng nhận"
    );
}

/// Cạnh lùi thứ hai phải kiểm cả những ứng viên SAU một ứng viên đã hỏng ở cạnh trước (`rf_fail` chỉ bỏ qua ứng viên đã hỏng, không dừng vòng kiểm), và ứng viên
/// không thế được vào trạng thái (`Uf` không diễn giải) KHÔNG bao giờ được chứng nhận. Vòng có hai cạnh lùi: nhánh `⊡` chỉ giảm `j`, nhánh thân chỉ giảm `i`
/// ⇒ `i` hỏng ở cạnh `⊡`, `j` hỏng ở cạnh thân: cả hai thứ tự ứng viên đều phải không có hạng.
#[test]
fn rank_candidates_are_checked_on_every_back_edge_in_any_order() {
    use gt_oblig::ir::{Prop, Term};
    let src = "ƒ f(a0: u8, a1: u8) → u8 ! ∅ { μi ≔ a0; μj ≔ a1; ⟳ i != 3u8 { ⎇ j > 5u8 { j ← j - 1u8; ⊡; } i ← i - 1u8; } i }\n";
    let t = common::run(&[("main.gt", src)]);
    assert!(t.report.diagnostics.is_empty());
    let m = gt_mir::lower_program(&t);
    let info = gt_oblig::driver::build_prog_info(&t, &m);
    let b = m
        .bodies
        .iter()
        .find(|b| b.key == "main::f")
        .expect("thân main::f");
    let gs = gt_rank::guess(b);
    let (&h, _) = gs.rf.iter().next().expect("một đầu vòng");
    let local = |n: &str| {
        let i = b
            .locals
            .iter()
            .position(|l| matches!(&l.kind, gt_mir::LocalKind::User { name, .. } if name == n))
            .expect("biến");
        Term::Var(u32::try_from(i).expect("u32"))
    };
    let cv: Vec<Vec<Prop>> = {
        let q = gt_oblig::analysis::DomainQuery::new(b, &info).expect("domain");
        (0..b.blocks.len())
            .map(|bb| {
                let mut v = q.block_candidates(bb);
                v.extend(gs.cands[bb].clone());
                v
            })
            .collect()
    };
    let ranks = |fs: Vec<Term>| {
        let rf = std::collections::BTreeMap::from([(h, fs)]);
        let (_, t) = gt_invcheck::check_body_term(b, &cv, &rf, &gt_invcheck::options_for(b, &info));
        t.heads
            .iter()
            .find(|x| x.head as usize == h)
            .and_then(|x| x.rank.clone())
    };
    let uf = Term::Uf("không_diễn_giải".to_string(), Vec::new());
    for fs in [
        vec![local("i"), local("j")],
        vec![local("j"), local("i")],
        vec![local("i"), uf.clone(), local("j")],
        vec![uf.clone()],
    ] {
        assert_eq!(
            ranks(fs.clone()),
            None,
            "ứng viên {fs:?} không được chứng nhận"
        );
    }
}
