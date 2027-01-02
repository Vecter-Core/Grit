//! ADR-M8-41: cho riêng nghĩa vụ dừng, hai phép bit của prelude được nói rõ bằng ngôn ngữ mà M7 hiểu:
//! `d = shr(a, n)` với hằng `1 ≤ n < 32` thành đúng `d = a / 2^n`; sau `d = band(a, b)` thêm hai rẽ nhánh `d ≤ a`, `d ≤ b` mà nhánh sai là
//! `Unreachable` (luôn đúng với phép AND không dấu). Không dựa vào tên: chỉ hàm khai trong prelude.

use gt_mir::{
    BasicBlock, BinOp, BlockData, Body, Callee, Const, Local, LocalDecl, LocalKind, Operand, Place,
    Rvalue, Statement, StatementKind, Terminator, TerminatorKind,
};
use gt_resolve::LocalId;
use gt_types::{IntTy, Ty, TypesOutput};

#[derive(Clone, Copy)]
enum Bit {
    And,
    Shr,
}

fn prelude_bit(t: &TypesOutput, callee: &Callee) -> Option<Bit> {
    let Callee::Fn { node, .. } = callee else {
        return None;
    };
    if t.file_name(*node) != "<prelude>" {
        return None;
    }
    match t.fn_keys.get(node)?.as_str() {
        "$prelude::band" => Some(Bit::And),
        "$prelude::shr" => Some(Bit::Shr),
        _ => None,
    }
}

/// M7 chỉ cấp biến miền cho tham số và biến người dùng: coi biến tạm là một biến có tên trong bản thân này.
fn name(body: &mut Body, o: &Place) {
    let owner = body.node;
    let decl = &mut body.locals[o.local.index()];
    if decl.kind == LocalKind::Temp {
        decl.kind = LocalKind::User {
            name: format!("bit{}", o.local.0),
            id: LocalId {
                owner,
                index: u32::MAX - o.local.0,
            },
        };
    }
}

/// Biến gốc của toán hạng: chính nó, hay biến mà một biến tạm chép lại VÀ không bị ghi nữa từ lúc chép tới hết `chain`
/// (các khối thẳng hàng theo thứ tự chạy). Biến bị ghi sau lúc chép thì tạm giữ giá trị cũ: `None` (FB-LOWBIT-3).
fn root(b: &Body, chain: &[usize], o: &Operand) -> Option<Local> {
    let (Operand::Copy(p) | Operand::Move(p)) = o else {
        return None;
    };
    if !p.projection.is_empty() {
        return None;
    }
    // mọi phép ghi theo thứ tự chạy, kèm biến được chép nguyên nếu có; đích lời gọi cũng là một phép ghi
    let mut writes: Vec<(Local, Option<Local>)> = Vec::new();
    for &k in chain {
        let bb = b.blocks.get(k)?;
        for st in &bb.statements {
            if let StatementKind::Assign(p, rv) = &st.kind {
                let from = match rv {
                    Rvalue::Use(Operand::Copy(q) | Operand::Move(q))
                        if p.projection.is_empty() && q.projection.is_empty() =>
                    {
                        Some(q.local)
                    }
                    _ => None,
                };
                writes.push((p.local, from));
            }
        }
        // lời gọi ở khối cuối là chỗ DÙNG toán hạng, không đứng trước nó
        if Some(&k) != chain.last()
            && let Some(TerminatorKind::Call { dest, .. }) = bb.terminator.as_ref().map(|t| &t.kind)
        {
            writes.push((dest.local, None));
        }
    }
    let mut l = p.local;
    let mut until = writes.len();
    for _ in 0..4 {
        if b.locals.get(l.index())?.kind != LocalKind::Temp {
            break;
        }
        let Some(at) = writes[..until].iter().rposition(|(d, _)| *d == l) else {
            break;
        };
        let Some(from) = writes[at].1 else {
            break;
        };
        if writes[at + 1..].iter().any(|(d, _)| *d == from) {
            return None;
        }
        (l, until) = (from, at);
    }
    Some(l)
}

fn value<'b>(b: &'b Body, blocks: &[usize], l: Local) -> Option<&'b Rvalue> {
    blocks.iter().find_map(|&i| {
        b.blocks
            .get(i)?
            .statements
            .iter()
            .find_map(|st| match &st.kind {
                StatementKind::Assign(p, rv) if p.local == l && p.projection.is_empty() => Some(rv),
                _ => None,
            })
    })
}

/// Lời gọi `band` ở khối `i`: `neg` có phải `0 − a` (`0 -% a`, hay `bnot(a) +% 1`) tính ngay tại đó, `a` không bị gán ở giữa.
fn negation_of(t: &TypesOutput, b: &Body, i: usize, neg: &Operand, a: &Operand) -> bool {
    let before: Vec<usize> = (0..b.blocks.len())
        .filter(|&p| {
            b.blocks[p]
                .terminator
                .as_ref()
                .is_some_and(|x| x.kind.successors().iter().any(|s| s.index() == i))
        })
        .collect();
    // hai khối thẳng hàng, theo thứ tự chạy: khối trước duy nhất (nếu có) rồi khối gọi
    let mut chain = vec![i];
    if let [p] = before.as_slice() {
        chain.insert(0, *p);
    }
    let (Some(x), Some(n)) = (root(b, &chain, a), root(b, &chain, neg)) else {
        return false;
    };
    let assigns = |l: Local| value(b, &chain, l).is_some();
    // ghi qua tham chiếu không hiện thành câu gán: biến bị mượn thì không tin câu gán (FB-LOWBIT-1)
    let borrowed = |l: Local| {
        b.blocks.iter().flat_map(|bb| &bb.statements).any(
            |st| matches!(&st.kind, StatementKind::Assign(_, Rvalue::Ref(_, _, q)) if q.local == l),
        )
    };
    if assigns(x) || borrowed(x) || borrowed(n) {
        return false;
    }
    // phép gán CUỐI trong khối gọi mới là giá trị lúc gọi
    let made = b.blocks[i]
        .statements
        .iter()
        .rev()
        .find_map(|st| match &st.kind {
            StatementKind::Assign(p, rv) if p.local == n && p.projection.is_empty() => Some(rv),
            _ => None,
        });
    match made {
        Some(Rvalue::BinaryOp(BinOp::SubWrap, Operand::Const(Const::Int { bits: 0, .. }), y)) => {
            root(b, &chain, y) == Some(x)
        }
        Some(Rvalue::BinaryOp(
            BinOp::AddWrap,
            Operand::Copy(c) | Operand::Move(c),
            Operand::Const(Const::Int { bits: 1, .. }),
        )) => {
            let [p, _] = chain.as_slice() else {
                return false;
            };
            matches!(
                b.blocks[*p].terminator.as_ref().map(|x| &x.kind),
                Some(TerminatorKind::Call { callee, args, dest, .. })
                    if dest.projection.is_empty()
                        && dest.local == c.local
                        // kết quả `bnot` phải còn nguyên tới `+% 1`, và lời gọi không ghi đè `a` (FB-LOWBIT-2)
                        && dest.local != x
                        && !assigns(dest.local)
                        && !borrowed(dest.local)
                        && matches!(callee, Callee::Fn { node, .. } if t.file_name(*node) == "<prelude>"
                            && t.fn_keys.get(node).is_some_and(|k| k == "$prelude::bnot"))
                        && matches!(args.as_slice(), [y] if root(b, &chain, y) == Some(x))
            )
        }
        _ => false,
    }
}

/// Thân cho riêng M8; `None` khi không có phép bit nào đủ điều kiện.
pub(crate) fn expand_bit_ops(t: &TypesOutput, b: &Body) -> Option<Body> {
    let mut body = b.clone();
    let mut changed = false;
    for i in 0..b.blocks.len() {
        let Some(Terminator {
            kind:
                TerminatorKind::Call {
                    callee,
                    args,
                    dest,
                    target: Some(target),
                    ..
                },
            source,
        }) = &b.blocks[i].terminator
        else {
            continue;
        };
        let (Some(op), [x, y], true) = (
            prelude_bit(t, callee),
            args.as_slice(),
            dest.projection.is_empty(),
        ) else {
            continue;
        };
        let (source, target) = (*source, *target);
        let stmt = |kind| Statement { kind, source };
        let read = |o: &Operand| match o {
            Operand::Move(p) => Operand::Copy(p.clone()),
            o => o.clone(),
        };
        match op {
            Bit::Shr => {
                let Operand::Const(Const::Int {
                    bits: n @ 1..=31, ..
                }) = y
                else {
                    continue;
                };
                let half = Operand::Const(Const::Int {
                    bits: 1u128 << n,
                    ty: IntTy::U32,
                });
                name(&mut body, dest);
                body.blocks[i].statements.push(stmt(StatementKind::Assign(
                    dest.clone(),
                    Rvalue::BinaryOp(BinOp::Div, x.clone(), half),
                )));
                body.blocks[i].terminator = Some(Terminator {
                    kind: TerminatorKind::Goto(target),
                    source,
                });
            }
            Bit::And => {
                // `d` trùng một toán hạng thì sau lời gọi toán hạng đã mang giá trị mới: không nói được gì
                let sides = [x, y];
                if sides.iter().any(|o| {
                    matches!(o, Operand::Copy(p) | Operand::Move(p) if p.local == dest.local || !p.projection.is_empty())
                }) {
                    continue;
                }
                // bit thấp nhất: `band(a, -a) ≥ 1` khi `a ≥ 1`
                let low = [(x, y), (y, x)]
                    .into_iter()
                    .find(|(a, neg)| negation_of(t, b, i, neg, a))
                    .map(|(a, _)| a);
                name(&mut body, dest);
                for o in sides {
                    if let Operand::Copy(p) | Operand::Move(p) = o {
                        name(&mut body, p);
                    }
                }
                let first = BasicBlock(body.blocks.len() as u32);
                let second = BasicBlock(first.0 + 1);
                let never = BasicBlock(first.0 + 2);
                let guard = BasicBlock(first.0 + 3);
                let positive = BasicBlock(first.0 + 4);
                let last = if low.is_some() { guard } else { target };
                for (o, next) in [(x, second), (y, last)] {
                    let holds = Place {
                        local: Local(body.locals.len() as u32),
                        projection: Vec::new(),
                    };
                    body.locals.push(LocalDecl {
                        ty: Ty::Bool,
                        regions: Vec::new(),
                        kind: LocalKind::Temp,
                        mutable: false,
                        span: b.locals[dest.local.index()].span,
                    });
                    body.blocks.push(BlockData {
                        statements: vec![stmt(StatementKind::Assign(
                            holds.clone(),
                            Rvalue::BinaryOp(BinOp::Le, Operand::Copy(dest.clone()), read(o)),
                        ))],
                        terminator: Some(Terminator {
                            kind: TerminatorKind::SwitchInt {
                                discr: Operand::Copy(holds),
                                targets: vec![(0, never)],
                                otherwise: next,
                            },
                            source,
                        }),
                    });
                }
                body.blocks.push(BlockData {
                    statements: Vec::new(),
                    terminator: Some(Terminator {
                        kind: TerminatorKind::Unreachable,
                        source,
                    }),
                });
                if let Some(a) = low {
                    let one = Operand::Const(Const::Int {
                        bits: 1,
                        ty: IntTy::U32,
                    });
                    // `1 ≤ a` sai ⇒ đi thẳng; đúng ⇒ thử `1 ≤ d`, nhánh sai không tới được
                    for (right, no, yes) in [
                        (read(a), target, positive),
                        (Operand::Copy(dest.clone()), never, target),
                    ] {
                        let holds = Place {
                            local: Local(body.locals.len() as u32),
                            projection: Vec::new(),
                        };
                        body.locals.push(LocalDecl {
                            ty: Ty::Bool,
                            regions: Vec::new(),
                            kind: LocalKind::Temp,
                            mutable: false,
                            span: b.locals[dest.local.index()].span,
                        });
                        body.blocks.push(BlockData {
                            statements: vec![stmt(StatementKind::Assign(
                                holds.clone(),
                                Rvalue::BinaryOp(BinOp::Le, one.clone(), right),
                            ))],
                            terminator: Some(Terminator {
                                kind: TerminatorKind::SwitchInt {
                                    discr: Operand::Copy(holds),
                                    targets: vec![(0, no)],
                                    otherwise: yes,
                                },
                                source,
                            }),
                        });
                    }
                }
                if let Some(Terminator {
                    kind: TerminatorKind::Call { target, .. },
                    ..
                }) = &mut body.blocks[i].terminator
                {
                    *target = Some(first);
                }
            }
        }
        changed = true;
    }
    changed.then_some(body)
}
