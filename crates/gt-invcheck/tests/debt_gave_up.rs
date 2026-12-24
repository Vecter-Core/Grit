//! Bỏ cuộc phải để lại kết quả fail-closed TƯỜNG MINH: `Assert` chưa duyệt có dòng `false`, mục tiêu trả về là `Some(false)`.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_invcheck::{Options, check_body, check_body_term};
use gt_mir::{Body, TerminatorKind};
use gt_oblig::ir::Term;

fn body(src: &str) -> Body {
    let (_, m) = common::mir(src);
    assert!(m.report.diagnostics.is_empty(), "{src}");
    m.body("main::f").unwrap().clone()
}

fn assert_blocks(b: &Body) -> Vec<u32> {
    (0..b.blocks.len())
        .filter(|&i| {
            matches!(
                b.blocks[i].terminator.as_ref().map(|t| &t.kind),
                Some(TerminatorKind::Assert { .. })
            )
        })
        .map(|i| i as u32)
        .collect()
}

#[test]
fn asserts_not_visited_in_the_final_pass_are_reported_unproven() {
    let b = body("ƒ f(a: i32) → i32 ! ∅ { x ≔ a + 1; y ≔ x + 1; y + 1 }");
    let all = assert_blocks(&b);
    assert_eq!(all.len(), 3);
    let opts = Options {
        max_queries: 0,
        ..Options::default()
    };
    let out = check_body(&b, &[], &opts);
    assert!(out.gave_up.is_some());
    let mut rows: Vec<(u32, &str)> = out.asserts.iter().map(|a| (a.0, a.1)).collect();
    rows.sort_unstable();
    assert_eq!(
        rows,
        all.iter().map(|&bb| (bb, "overflow")).collect::<Vec<_>>()
    );
    assert!(out.asserts.iter().all(|a| !a.2));
    assert_eq!(out.dead_asserts, 0, "khối tới được không phải assert chết");
}

/// `Assert` ở khối không tới được: dòng "đã chứng minh" (tầm thường) và được đếm riêng.
#[test]
fn an_unreachable_assert_is_counted_as_dead() {
    let mut b = body("ƒ f(a: i32) → i32 ! ∅ { a + 1 }");
    let reachable = check_body(&b, &[], &Options::default());
    assert_eq!((reachable.dead_asserts, reachable.asserts.len()), (0, 1));
    assert!(!reachable.asserts[0].2);
    // bản sao của khối có `Assert`, không cạnh nào tới
    let copy = b.blocks[assert_blocks(&b)[0] as usize].clone();
    let dead = b.blocks.len() as u32;
    b.blocks.push(copy);
    let out = check_body(&b, &[], &Options::default());
    assert_eq!(out.dead_asserts, 1);
    assert_eq!(out.asserts.len(), 2);
    assert!(out.asserts.iter().any(|a| a.0 == dead && a.2));
}

#[test]
fn an_invalid_body_does_not_leave_the_return_goal_undecided() {
    let mut b = body("ƒ f() → i32 ! ∅ { 1 }");
    let opts = Options {
        ret_goal: Some((Term::int(1), Term::int(1))),
        ..Options::default()
    };
    assert_eq!(check_body(&b, &[], &opts).ret_ok, Some(true));
    let good = b.clone();
    b.blocks[0].terminator = None;
    assert_eq!(
        check_body(&b, &[], &opts).ret_ok,
        Some(false),
        "thiếu terminator"
    );
    b = good.clone();
    b.blocks[0].terminator.as_mut().unwrap().kind =
        TerminatorKind::Goto(gt_mir::BasicBlock(u32::MAX));
    assert_eq!(check_body(&b, &[], &opts).ret_ok, Some(false), "đích sai");
    b = good;
    b.blocks.clear();
    let (out, _) = check_body_term(&b, &[], &Default::default(), &opts);
    assert_eq!(out.ret_ok, Some(false), "không có khối");
    assert_eq!(check_body(&b, &[], &Options::default()).ret_ok, None);
}

/// FB-INVX-1: một ứng viên đồng dư hỏi kernel `m - 1` lần; ngân sách phải chặn cả bên trong vòng đó.
#[test]
fn the_query_budget_also_stops_a_congruence_with_a_large_modulus() {
    let b = body("ƒ f(n: u8) → u8 ! ∅ { μi ≔ 0u8; ⟳ i < n { i ← i + 1u8; } i }");
    let cands = vec![vec![gt_invcheck::cong(Term::int(0), 3000, 0)]; b.blocks.len()];
    let opts = Options {
        int_cuts: true,
        max_queries: 20,
        ..Options::default()
    };
    let out = check_body(&b, &cands, &opts);
    assert!(out.gave_up.is_some());
    assert!(out.queries <= 40, "{} truy vấn", out.queries);
}

/// FB-INVX-2: ô của phép có kiểm bị ghi qua tham chiếu thì giá trị `a + 1` không còn đúng cho nó.
#[test]
fn a_checked_result_written_through_a_reference_is_forgotten() {
    use gt_mir::{
        BorrowId, BorrowKind, Const, Local, LocalDecl, Operand, Place, PlaceElem, Rvalue,
        Statement, StatementKind,
    };
    let mut b = body("ƒ f(a: i64) → i64 ! ∅ { a + 1i64 }");
    // giả thiết cạnh vào chỉ có hiệu lực qua ứng viên ở khối vào
    let small = vec![
        gt_oblig::ir::Prop::Le(Term::int(0), Term::Var(1)),
        gt_oblig::ir::Prop::Le(Term::Var(1), Term::int(10)),
    ];
    let mut cands = vec![Vec::new(); b.blocks.len()];
    cands[0] = small.clone();
    let opts = Options {
        entry_assumptions: small,
        ret_goal: Some((Term::int(1), Term::int(11))),
        ..Options::default()
    };
    assert_eq!(check_body(&b, &cands, &opts).ret_ok, Some(true));
    let (bb, i, pair) = b
        .blocks
        .iter()
        .enumerate()
        .find_map(|(k, x)| {
            x.statements
                .iter()
                .enumerate()
                .find_map(|(i, s)| match &s.kind {
                    StatementKind::Assign(p, Rvalue::CheckedBinaryOp(..)) => Some((k, i, p.local)),
                    _ => None,
                })
        })
        .expect("có phép có kiểm");
    let gt_types::Ty::Tuple(ts) = b.locals[pair.index()].ty.clone() else {
        panic!("không phải bộ đôi")
    };
    let gt_types::Ty::Int(int) = ts[0] else {
        panic!("không phải số nguyên")
    };
    let r = Local(b.locals.len() as u32);
    b.locals.push(LocalDecl {
        ty: gt_types::Ty::Ref(true, Box::new(ts[0].clone())),
        ..b.locals[pair.index()].clone()
    });
    let source = b.blocks[bb].statements[i].source.clone();
    let at = |local, projection| Place { local, projection };
    let new = [
        StatementKind::Assign(
            at(r, vec![]),
            Rvalue::Ref(
                BorrowId(0),
                BorrowKind::Unique,
                at(pair, vec![PlaceElem::Field(0, ts[0].clone())]),
            ),
        ),
        StatementKind::Assign(
            at(r, vec![PlaceElem::Deref]),
            Rvalue::Use(Operand::Const(Const::Int { bits: 999, ty: int })),
        ),
    ];
    for (k, kind) in new.into_iter().enumerate() {
        b.blocks[bb].statements.insert(
            i + 1 + k,
            Statement {
                kind,
                source: source.clone(),
            },
        );
    }
    assert_eq!(check_body(&b, &cands, &opts).ret_ok, Some(false));
}
