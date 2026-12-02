#![forbid(unsafe_code)]
//! Memory ordering của atomics (M8 nửa 2, ADR-027 §4): E0503.
//!
//! Mọi thao tác của `Atomic<T>` nhận `AtomicOrdering` TƯỜNG MINH (không tham số mặc định ⇒ thiếu là lỗi arity thường). Ở đây kiểm:
//! (1) đối số ordering phải truy ngược được về MỘT biến thể viết thẳng (`AtomicOrdering::Acquire`, hoặc biến cục bộ gán đúng một lần từ nó);
//! không truy được ⇒ E0503 (fail-closed: không đoán); (2) tổ hợp hợp lệ: `load` ∈ {Relaxed, Acquire, SeqCst}; `store` ∈ {Relaxed, Release,
//! SeqCst}; `compare_exchange`: thứ tự thất bại ∈ {Relaxed, Acquire, SeqCst} và không mạnh hơn thứ tự thành công. Kiểm ở MIR để mọi cú pháp
//! gọi (`a.load(o)`, `Atomic::load(&a, o)`) cùng đi qua một chỗ.
use gt_diag::{Code, Diagnostic, Diagnostics};
use gt_mir::{
    AggregateKind, Body, BorrowKind, Callee, Const, Local, MirOutput, Operand, Rvalue,
    StatementKind, TerminatorKind,
};
use gt_span::Span;
use gt_types::{Lang, Ty, TypesOutput};

/// Chỉ số biến thể theo khai báo: Relaxed, Acquire, Release, AcqRel, SeqCst.
const NAMES: [&str; 5] = ["Relaxed", "Acquire", "Release", "AcqRel", "SeqCst"];

fn mk(t: &TypesOutput, node: gt_ast::NodeId, span: Span, msg: String) -> Diagnostic {
    let c = Code::parse("E0503").unwrap_or_else(|_| Code::parse("E9901").expect("E9901 hợp lệ"));
    Diagnostic::new(c, &t.file_name(node), span, msg)
}

/// Truy ngược một toán hạng về chỉ số biến thể `AtomicOrdering` (qua tối đa vài lần sao chép, mỗi local chỉ gán MỘT lần).
fn variant_of(b: &Body, op: &Operand, ord_def: gt_resolve::DefId, depth: u32) -> Option<u32> {
    if depth > 8 {
        return None;
    }
    let (Operand::Copy(p) | Operand::Move(p)) = op else {
        return None;
    };
    if !p.projection.is_empty() {
        return None;
    }
    let l: Local = p.local;
    // V3-17: tham số (local 1..=arg_count) mang giá trị do NGƯỜI GỌI truyền; một phép gán sau đó (`o ← Acquire`) không phải định nghĩa duy nhất
    // của nó ⇒ không truy ngược được về biến thể viết thẳng.
    if (1..=b.arg_count).contains(&l.index()) {
        return None;
    }
    let mut found: Option<&Rvalue> = None;
    for bb in &b.blocks {
        for s in &bb.statements {
            if let StatementKind::Assign(_, Rvalue::Ref(_, BorrowKind::Unique, bp)) = &s.kind
                && bp.local == l
            {
                // `&!l`: có thể bị gán lại qua tham chiếu ⇒ không truy ngược được về biến thể viết thẳng (FB-C22)
                return None;
            }
            if let StatementKind::Assign(dst, rv) = &s.kind
                && dst.local == l
            {
                if !dst.projection.is_empty() || found.is_some() {
                    return None;
                }
                found = Some(rv);
            }
        }
        // gán qua đích của lời gọi cũng là một định nghĩa khác
        if let Some(TerminatorKind::Call { dest, .. }) = bb.terminator.as_ref().map(|t| &t.kind)
            && dest.local == l
        {
            return None;
        }
    }
    match found? {
        Rvalue::Aggregate(AggregateKind::Adt(d, idx, _), ops)
            if *d == ord_def && ops.is_empty() =>
        {
            Some(*idx)
        }
        Rvalue::Use(o) => variant_of(b, o, ord_def, depth + 1),
        _ => None,
    }
}

/// `node` là thành viên của một `impl` có `Self = Atomic<_>`?
fn is_atomic_member(t: &TypesOutput, node: gt_ast::NodeId) -> bool {
    t.db.impls.iter().any(|i| {
        i.members.iter().any(|mm| mm.node == node)
            && matches!(&i.self_ty, Ty::Adt(d, _) if t.db.adts.get(d).and_then(|a| a.lang) == Some(Lang::Atomic))
    })
}

/// Mọi toán hạng một câu lệnh/terminator có thể mang (để tìm `Const::FnItem`).
fn operands_of<'b>(kind: &'b StatementKind, out: &mut Vec<&'b Operand>) {
    if let StatementKind::Assign(_, rv) = kind {
        match rv {
            Rvalue::Use(o)
            | Rvalue::Repeat(o, _)
            | Rvalue::Cast(o, _)
            | Rvalue::CastFits(o, _)
            | Rvalue::UnaryOp(_, o) => out.push(o),
            Rvalue::BinaryOp(_, a, b) | Rvalue::CheckedBinaryOp(_, a, b) => {
                out.push(a);
                out.push(b);
            }
            Rvalue::Aggregate(_, ops) => out.extend(ops.iter()),
            Rvalue::Ref(..) | Rvalue::Len(_) | Rvalue::Discriminant(_) => {}
        }
    }
}

/// FAIL_OPEN_AUDIT S-E: kiểm ordering chỉ thấy lời gọi TRỰC TIẾP (`Callee::Fn`). Phương thức của `Atomic` dùng làm GIÁ TRỊ hàm rồi gọi qua biến/đối số
/// (`Callee::Value`) lách hoàn toàn kiểm ordering ⇒ TỪ CHỐI mọi `Const::FnItem` trỏ tới phương thức của `Atomic` (fail-closed: không phân giải được đích thì không tin).
fn check_atomic_fn_values(t: &TypesOutput, b: &Body, bag: &mut Diagnostics) {
    for bb in &b.blocks {
        let mut ops: Vec<(&Operand, Span)> = Vec::new();
        for s in &bb.statements {
            let mut v = Vec::new();
            operands_of(&s.kind, &mut v);
            ops.extend(v.into_iter().map(|o| (o, s.source.span)));
        }
        if let Some(term) = &bb.terminator {
            let sp = term.source.span;
            match &term.kind {
                TerminatorKind::Call { callee, args, .. } => {
                    if let Callee::Value(o) = callee {
                        ops.push((o, sp));
                    }
                    ops.extend(args.iter().map(|o| (o, sp)));
                }
                TerminatorKind::SwitchInt { discr, .. } => ops.push((discr, sp)),
                TerminatorKind::Assert { cond, .. } => ops.push((cond, sp)),
                _ => {}
            }
        }
        for (o, sp) in ops {
            if let Operand::Const(Const::FnItem { node, .. }) = o
                && is_atomic_member(t, *node)
            {
                bag.push(mk(
                    t,
                    b.node,
                    sp,
                    "phương thức của `Atomic` không được dùng làm giá trị hàm (không kiểm được memory ordering ở lời gọi gián tiếp); gọi trực tiếp `a.load(AtomicOrdering::…)`"
                        .to_string(),
                ));
            }
        }
    }
}

pub fn check_orderings(t: &TypesOutput, m: &MirOutput, bag: &mut Diagnostics) {
    let Some(&ord_def) = t.db.lang.get(&Lang::AtomicOrdering) else {
        return;
    };
    // FB-C37 (Gemini G-03): mọi thân (Fn, Static, Const, Pre, Post) đều được chạy thật nên đều phải được kiểm
    for b in &m.bodies {
        check_atomic_fn_values(t, b, bag);
        for bb in &b.blocks {
            let Some(term) = &bb.terminator else { continue };
            let TerminatorKind::Call {
                callee: Callee::Fn { node, .. },
                args,
                ..
            } = &term.kind
            else {
                continue;
            };
            let span = term.source.span;
            let Some(imp) =
                t.db.impls
                    .iter()
                    .find(|i| i.members.iter().any(|mm| mm.node == *node))
            else {
                continue;
            };
            let is_atomic = matches!(&imp.self_ty, Ty::Adt(d, _) if t.db.adts.get(d).and_then(|a| a.lang) == Some(Lang::Atomic));
            if !is_atomic {
                continue;
            }
            let Some(sig) = t.db.sig_by_node(*node) else {
                continue;
            };
            let off = usize::from(sig.self_kind.is_some());
            // các tham số kiểu `AtomicOrdering` (vị trí trong danh sách đối số)
            let mut ords: Vec<(usize, Option<u32>)> = Vec::new();
            for (i, p) in sig.params.iter().enumerate() {
                if matches!(p, Ty::Adt(d, _) if *d == ord_def) {
                    let v = args.get(i + off).and_then(|a| variant_of(b, a, ord_def, 0));
                    ords.push((i, v));
                }
            }
            let mut bad = false;
            for (_, v) in &ords {
                if v.is_none() {
                    bad = true;
                    bag.push(mk(
                        t,
                        b.node,
                        span,
                        format!(
                            "đối số memory ordering của `{}` phải viết thẳng là một biến thể (`AtomicOrdering::Acquire`…), không tính toán được",
                            sig.name
                        ),
                    ));
                }
            }
            if bad {
                continue;
            }
            let name = |v: u32| NAMES.get(v as usize).copied().unwrap_or("?");
            let o = |k: usize| ords.get(k).and_then(|x| x.1).unwrap_or(4);
            let problem: Option<String> = match sig.name.as_str() {
                "load" if matches!(o(0), 2 | 3) => Some(format!(
                    "`load` không nhận ordering `{}` (chỉ Relaxed, Acquire, SeqCst)",
                    name(o(0))
                )),
                "store" if matches!(o(0), 1 | 3) => Some(format!(
                    "`store` không nhận ordering `{}` (chỉ Relaxed, Release, SeqCst)",
                    name(o(0))
                )),
                "compare_exchange" => {
                    let (s, f) = (o(0), o(1));
                    if matches!(f, 2 | 3) {
                        Some(format!(
                            "thứ tự thất bại của `compare_exchange` không được là `{}` (chỉ Relaxed, Acquire, SeqCst)",
                            name(f)
                        ))
                    } else if f == 4 && s != 4 {
                        Some("thứ tự thất bại `SeqCst` đòi thứ tự thành công `SeqCst`".to_string())
                    } else if f == 1 && !matches!(s, 1 | 3 | 4) {
                        Some(format!(
                            "thứ tự thất bại `Acquire` mạnh hơn thứ tự thành công `{}`",
                            name(s)
                        ))
                    } else {
                        None
                    }
                }
                _ => None,
            };
            if let Some(msg) = problem {
                bag.push(mk(t, b.node, span, msg));
            }
        }
    }
}
