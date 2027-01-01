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
                name(&mut body, dest);
                for o in sides {
                    if let Operand::Copy(p) | Operand::Move(p) = o {
                        name(&mut body, p);
                    }
                }
                let first = BasicBlock(body.blocks.len() as u32);
                let second = BasicBlock(first.0 + 1);
                let never = BasicBlock(first.0 + 2);
                for (o, next) in [(x, second), (y, target)] {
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
