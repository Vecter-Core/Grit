//! Nợ kiểm chứng phép dịch MIR → ràng buộc: các dạng MIR mà nguồn Grit không sinh ra được dựng tay.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_invcheck::{Options, check_body, check_body_term, retreating_edges, stable_params};
use gt_mir::{
    BinOp, Body, Const, Local, Operand, Place, PlaceElem, Rvalue, Statement, StatementKind,
    TerminatorKind,
};
use gt_oblig::ir::Term;
use gt_types::{IntTy, Ty};

fn body(src: &str) -> Body {
    let (_, m) = common::mir(src);
    assert!(m.report.diagnostics.is_empty(), "{src}");
    m.body("main::f").unwrap().clone()
}

/// Chèn câu lệnh vào đầu khối vào.
fn prepend(b: &mut Body, kind: StatementKind) {
    let source = b.blocks[0].statements[0].source;
    b.blocks[0].statements.insert(0, Statement { kind, source });
}

/// Chèn câu lệnh vào cuối khối `bb`.
fn append(b: &mut Body, bb: usize, kind: StatementKind) {
    let source = b.blocks[0].statements[0].source;
    b.blocks[bb].statements.push(Statement { kind, source });
}

/// `l.0` với phần tử kiểu `ty`: MIR hợp lệ không bao giờ chiếu vào local nguyên/logic.
fn field(l: u32, ty: Ty) -> Place {
    Place {
        local: Local(l),
        projection: vec![PlaceElem::Field(0, ty)],
    }
}

/// Mọi `Assert` của thân: (loại, đã chứng minh?) theo thứ tự khối.
fn verdicts(b: &Body) -> Vec<(&'static str, bool)> {
    let out = check_body(b, &[], &Options::default());
    assert!(out.gave_up.is_none());
    let mut v = out.asserts;
    v.sort_unstable_by_key(|a| a.0);
    v.into_iter().map(|a| (a.1, a.2)).collect()
}

fn all_proven(b: &Body) -> bool {
    let v = verdicts(b);
    assert!(!v.is_empty(), "có Assert");
    v.iter().all(|a| a.1)
}

/// `x` (`_1`) là 1 nên `x + 1i8` không tràn.
const INT: &str = "ƒ g() → i8 ! ∅ { 3i8 } ƒ f() → i8 ! ∅ { μx ≔ 1i8; y ≔ g(); x + 1i8 }";
/// `b` (`_1`) đúng nên nhánh chia cho 0 không tới được.
const BOOL: &str =
    "ƒ g() → i8 ! ∅ { 3i8 } ƒ f() → i32 ! ∅ { μb ≔ true; y ≔ g(); ⎇ b { 0 } ⇝ { 1 / 0 } }";

fn set_call_dest(b: &mut Body, p: Place) {
    let dest = b
        .blocks
        .iter_mut()
        .find_map(|bb| match &mut bb.terminator.as_mut()?.kind {
            TerminatorKind::Call { dest, .. } => Some(dest),
            _ => None,
        })
        .expect("có Call");
    *dest = p;
}

#[test]
fn projected_call_destination_forgets_int_and_bool_locals() {
    for (src, ty) in [(INT, Ty::Int(IntTy::I8)), (BOOL, Ty::Bool)] {
        let mut b = body(src);
        assert!(all_proven(&b), "{src}");
        set_call_dest(&mut b, field(1, ty));
        assert!(!all_proven(&b), "Call ghi vào `_1.0` phải quên `_1`: {src}");
    }
}

#[test]
fn projected_wipe_forgets_int_and_bool_locals() {
    for (src, ty) in [(INT, Ty::Int(IntTy::I8)), (BOOL, Ty::Bool)] {
        let mut b = body(src);
        append(&mut b, 0, StatementKind::Wipe(field(1, ty)));
        assert!(!all_proven(&b), "Wipe `_1.0` phải quên `_1`: {src}");
    }
}

#[test]
fn whole_wipe_forgets_the_local() {
    let mut b = body(INT);
    append(&mut b, 0, StatementKind::Wipe(place(1)));
    assert!(!all_proven(&b), "Wipe `_1` phải quên `_1`");
}

/// Tham số bị gán hay bị mượn không ổn định.
#[test]
fn assigned_or_borrowed_parameters_are_not_stable() {
    let borrowed = body("ƒ f(n: u8) → u8 ! ∅ { r ≔ &n; *r }");
    assert_eq!(stable_params(&borrowed), Vec::<usize>::new(), "bị mượn");
    let mut assigned = body("ƒ f(n: u8) → u8 ! ∅ { μm ≔ 0u8; m ← m + 1u8; m }");
    let value = Operand::Const(Const::Int {
        bits: 3,
        ty: IntTy::U8,
    });
    prepend(
        &mut assigned,
        StatementKind::Assign(place(1), Rvalue::Use(value)),
    );
    assert_eq!(stable_params(&assigned), Vec::<usize>::new(), "bị gán");
}

fn place(l: u32) -> Place {
    Place {
        local: Local(l),
        projection: Vec::new(),
    }
}

#[test]
fn wiped_or_dead_parameters_are_not_stable() {
    let base = body("ƒ f(n: u8) → u8 ! ∅ { μm ≔ 0u8; m ← m + 1u8; m }");
    assert_eq!(stable_params(&base), vec![1]);
    for kind in [
        StatementKind::Wipe(place(1)),
        StatementKind::StorageLive(Local(1)),
        StatementKind::StorageDead(Local(1)),
    ] {
        let mut b = base.clone();
        prepend(&mut b, kind.clone());
        assert_eq!(stable_params(&b), Vec::<usize>::new(), "{kind:?}");
    }
}

/// Mọi phép gán `(đích, vế phải)` của thân, để sửa tay.
fn assigns(b: &mut Body) -> impl Iterator<Item = (&mut Place, &mut Rvalue)> {
    b.blocks
        .iter_mut()
        .flat_map(|bb| &mut bb.statements)
        .filter_map(|s| match &mut s.kind {
            StatementKind::Assign(p, rv) => Some((p, rv)),
            _ => None,
        })
}

fn int_const(bits: u128, ty: IntTy) -> Rvalue {
    Rvalue::Use(Operand::Const(Const::Int { bits, ty }))
}

#[test]
fn projected_assignment_forgets_int_and_bool_locals() {
    for (src, ty, value) in [
        (
            INT,
            Ty::Int(IntTy::I8),
            Operand::Const(Const::Int {
                bits: 5,
                ty: IntTy::I8,
            }),
        ),
        (BOOL, Ty::Bool, Operand::Const(Const::Bool(true))),
    ] {
        let mut b = body(src);
        assert!(all_proven(&b), "{src}");
        append(
            &mut b,
            0,
            StatementKind::Assign(field(1, ty), Rvalue::Use(value)),
        );
        assert!(!all_proven(&b), "gán `_1.0` phải quên `_1`: {src}");
    }
}

/// Ghi qua tham chiếu lát (gán, `Wipe`, đích `Call`) không đổi ĐỘ DÀI lát: `s[1]` vẫn chứng minh được.
#[test]
fn writes_through_a_slice_keep_its_length() {
    let src = "ƒ g() → i32 ! ∅ { 3 } ƒ f() → i32 ! ∅ { μa ≔ [1,2]; μs: &![i32] ≔ &!a; y ≔ g(); s[0usize] ← 5; s[1usize] }";
    let base = body(src);
    assert!(all_proven(&base), "{src}");
    // khối và đích của lần ghi `(*s)[_] = 5`
    let (bb, target) = base
        .blocks
        .iter()
        .enumerate()
        .find_map(|(i, bb)| {
            bb.statements.iter().find_map(|st| match &st.kind {
                StatementKind::Assign(p, _)
                    if matches!(p.projection.first(), Some(PlaceElem::Deref)) =>
                {
                    Some((i, p.clone()))
                }
                _ => None,
            })
        })
        .expect("có lần ghi qua lát");
    // `Wipe` đứng TRƯỚC khi độ dài được đọc lại cho `Assert` kế tiếp
    let mut wiped = base.clone();
    let source = wiped.blocks[bb].statements[0].source;
    let kind = StatementKind::Wipe(target.clone());
    wiped.blocks[bb]
        .statements
        .insert(0, Statement { kind, source });
    assert!(all_proven(&wiped), "Wipe qua lát");
    // `Wipe` cả local lát thì quên luôn độ dài
    let Some(PlaceElem::Deref) = target.projection.first() else {
        unreachable!()
    };
    let mut gone = base.clone();
    let source = gone.blocks[bb].statements[0].source;
    let kind = StatementKind::Wipe(place(target.local.0));
    gone.blocks[bb]
        .statements
        .insert(0, Statement { kind, source });
    assert!(!all_proven(&gone), "Wipe cả `s`");
    let mut called = base.clone();
    let dest = called
        .blocks
        .iter_mut()
        .find_map(|bb| match &mut bb.terminator.as_mut()?.kind {
            TerminatorKind::Call { dest, .. } => Some(dest),
            _ => None,
        })
        .expect("có Call");
    // `g()` chạy sau khi `s` đã gán: đích trở thành `(*s)[_]`
    *dest = target;
    assert!(all_proven(&called), "Call ghi qua lát");
}

/// Nguồn chỉ tới `ref_len` bằng lát; MIR cho phép ép `&[T; n]` thành `&[T]` bằng `Cast`/`Use`: độ dài là `n`.
#[test]
fn unsizing_an_array_reference_keeps_the_array_length() {
    let src = "ƒ f() → i32 ! ∅ { a ≔ [1,2]; r ≔ &a; s: &[i32] ≔ r; s[1usize] }";
    for cast in [false, true] {
        let mut b = body(src);
        // `r` (`_2`) kiểu `&[i32; 2]`, `s` (`_3`) kiểu `&[i32]`
        let slice = b.locals[3].ty.clone();
        let (_, rv) = assigns(&mut b)
            .find(|(p, _)| p.local == Local(3) && p.projection.is_empty())
            .expect("gán s");
        let from = Operand::Copy(place(2));
        *rv = if cast {
            Rvalue::Cast(from, slice)
        } else {
            Rvalue::Use(from)
        };
        assert!(all_proven(&b), "cast={cast}");
    }
}

/// MIR của nguồn luôn chặn số chia 0 bằng `Assert`; bỏ chặn đó, phép chia/dư cho hằng 0 KHÔNG được sinh sự kiện (sự kiện
/// `0·x ≤ a ≤ 0·x − 1` mâu thuẫn và "chứng minh" mọi thứ phía sau).
#[test]
fn division_by_a_zero_constant_yields_no_facts() {
    for (src, op) in [
        ("ƒ f() → i32 ! ∅ { x ≔ 7 / 1; x + 2147483647 }", BinOp::Div),
        ("ƒ f() → i32 ! ∅ { x ≔ 7 % 1; x + 2147483647 }", BinOp::Rem),
    ] {
        let mut b = body(src);
        let (_, rv) = assigns(&mut b)
            .find(|(_, rv)| matches!(rv, Rvalue::BinaryOp(o, ..) if *o == op))
            .expect("có phép chia");
        let Rvalue::BinaryOp(_, _, divisor) = rv else {
            unreachable!()
        };
        *divisor = Operand::Const(Const::Int {
            bits: 0,
            ty: IntTy::I32,
        });
        assert!(!all_proven(&b), "{src}");
    }
}

/// Ghi vào tạm bộ đôi của phép có kiểm (kết quả hay cờ tràn) làm mất nghĩa cũ của nó.
#[test]
fn writing_into_a_checked_result_forgets_it() {
    let src = "ƒ f() → i8 ! ∅ { x ≔ 1i8; y ≔ x + 1i8; y + 125i8 }";
    let base = body(src);
    assert!(all_proven(&base), "{src}");
    // tạm bộ đôi đầu tiên
    let pair = assigns(&mut base.clone())
        .find(|(_, rv)| matches!(rv, Rvalue::CheckedBinaryOp(..)))
        .map(|(p, _)| p.local)
        .expect("có CheckedAdd");
    let part = |i: u32, ty: Ty| Place {
        local: pair,
        projection: vec![PlaceElem::Field(i, ty)],
    };
    // cờ tràn bị ghi trước `Assert` của nó
    let mut flag = base.clone();
    append(
        &mut flag,
        0,
        StatementKind::Assign(
            part(1, Ty::Bool),
            Rvalue::Use(Operand::Const(Const::Bool(true))),
        ),
    );
    assert!(!verdicts(&flag)[0].1, "cờ tràn đã bị ghi đè");
    // kết quả bị ghi sau `Assert`, trước khi đọc
    let mut value = base.clone();
    let next = (1..value.blocks.len())
        .find(|&i| {
            value.blocks[i].statements.iter().any(|s| {
                matches!(&s.kind, StatementKind::Assign(_, Rvalue::Use(Operand::Copy(p) | Operand::Move(p))) if p.local == pair)
            })
        })
        .expect("khối đọc kết quả");
    let source = value.blocks[0].statements[0].source;
    value.blocks[next].statements.insert(
        0,
        Statement {
            kind: StatementKind::Assign(part(0, Ty::Int(IntTy::I8)), int_const(100, IntTy::I8)),
            source,
        },
    );
    assert!(!verdicts(&value)[1].1, "kết quả đã bị ghi đè");
}

/// Ứng viên hạng đã trượt ở một cạnh lùi KHÔNG được kiểm lại ở cạnh lùi khác (nếu kiểm lại, truy vấn thừa ăn vào
/// `max_queries` và có thể làm cả thân bỏ cuộc).
#[test]
fn a_rejected_rank_candidate_is_not_rechecked_on_other_back_edges() {
    let b = body("ƒ f() → () ! ∅ { μi ≔ 0u8; ⟳ i < 9u8 { i ← i + 1u8; ⎇ i == 3u8 { ⊡; } } }");
    let edges = retreating_edges(&b);
    assert_eq!(edges.len(), 2, "hai cạnh lùi: {edges:?}");
    let head = edges[0].1;
    assert_eq!(edges[1].1, head);
    let queries = |fs: Vec<Term>| {
        let rf = std::collections::BTreeMap::from([(head, fs)]);
        let (out, term) = check_body_term(&b, &[], &rf, &Options::default());
        assert!(out.gave_up.is_none());
        assert!(term.heads[0].rank.is_none());
        out.queries
    };
    // `i` tăng nên không phải hàm xếp hạng: một truy vấn "giảm" + một truy vấn "cạnh không khả thi", ở MỘT cạnh
    assert_eq!(queries(vec![Term::Var(1)]), queries(Vec::new()) + 2);
}

#[test]
fn unfinished_congruence_on_back_edge_is_not_an_invariant() {
    use gt_invcheck::cong;
    use gt_oblig::{I256, ir::Prop};

    // x = 0 lúc vào. Cạnh quay lại đặt x = 2, bác bỏ x ≡ 0 (mod 3).
    // Hai truy vấn đầu chứng minh lúc vào. Trên cạnh quay lại chỉ kịp
    // loại số dư 1 trước khi hết ngân sách, chưa kiểm số dư 2.
    let mut b = body("ƒ f(x: u8) → u8 ! ∅ { x }");
    prepend(
        &mut b,
        StatementKind::Assign(place(1), int_const(2, IntTy::U8)),
    );
    b.blocks[0].terminator.as_mut().unwrap().kind = TerminatorKind::Goto(gt_mir::ENTRY);
    let opts = Options {
        int_cuts: true,
        max_queries: 2,
        entry_assumptions: vec![Prop::Eq(Term::Var(1), Term::Int(I256::ZERO))],
        ..Options::default()
    };
    let out = check_body(&b, &[vec![cong(Term::Var(1), 3, 0)]], &opts);
    assert!(out.queries > opts.max_queries);
    assert_eq!(out.kept, 0);
}
