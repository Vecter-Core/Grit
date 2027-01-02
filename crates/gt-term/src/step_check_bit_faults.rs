//! Tiêm lỗi vào bộ soát phép bit (ADR-M8-41, ADR-M8-43): mọi chỗ hỏng trong bản viết lại, và mọi sửa đổi ở thân gốc làm cho chặn dưới
//! `1 ≤ band(a, −a)` hết đúng, đều phải bị bác.

use super::only_expands_bits;
use crate::bits::expand_bit_ops;
use crate::copy_check::common;
use gt_mir::{
    BasicBlock, BinOp, Body, BorrowId, BorrowKind, Const, Local, LocalKind, Operand, Place, Rvalue,
    Statement, StatementKind, TerminatorKind,
};
use gt_types::{IntTy, TypesOutput};

const SHR: &str =
    "ƒ f(n: u32) → u32 ! ∅ { μx ≔ n; ⟳ x > 0u32 { x ← shr(x, 3u32); } x }\nƒ main() ! ∅ { }\n";
const BAND: &str = "ƒ f(n: u32, m: u32) → u32 ! ∅ { μx ≔ n; ⟳ x > 0u32 { x ← band(x -% 1u32, m); } x }\nƒ main() ! ∅ { }\n";
const LOW_SUB: &str = "ƒ f(at: u32, j: u32) ! ∅ ⊳ at < 100u32 { μi ≔ at + 1u32; ⟳ i <= 1000u32 { i ← i + band(0u32 -% i, i); } }\nƒ main() ! ∅ { }\n";
const LOW_NOT: &str = "ƒ f(at: u32, j: u32) ! ∅ ⊳ at < 100u32 { μi ≔ at + 1u32; ⟳ i <= 1000u32 { i ← i + band(i, bnot(i) +% 1u32); } }\nƒ main() ! ∅ { }\n";

fn rewrite(src: &str) -> (TypesOutput, Body, Body) {
    let (t, m) = common::mir(src);
    assert!(
        m.report.diagnostics.is_empty(),
        "{:?}",
        common::mir_codes(&m)
    );
    let old = m
        .bodies
        .into_iter()
        .find(|b| b.key.ends_with("::f"))
        .expect("thân f");
    let new = expand_bit_ops(&t, &old).expect("có phép bit");
    assert!(
        only_expands_bits(&t, &old, &new),
        "bản viết lại đúng: {src}"
    );
    (t, old, new)
}

fn number(v: u128) -> Operand {
    Operand::Const(Const::Int {
        bits: v,
        ty: IntTy::U32,
    })
}

fn other(l: Local, locals: usize) -> Local {
    Local(((l.index() + 1) % locals) as u32)
}

/// Mọi bản hỏng đúng một chỗ của những gì bản viết lại THÊM hay ĐỔI.
fn damaged(old: &Body, new: &Body) -> Vec<(String, Body)> {
    let mut out = Vec::new();
    let locals = new.locals.len();
    let blocks = new.blocks.len();
    for i in 0..blocks {
        if old.blocks.get(i) == new.blocks.get(i) {
            continue;
        }
        let mut push = |what: String, edit: &dyn Fn(&mut Body)| {
            let mut b = new.clone();
            edit(&mut b);
            if b != *new {
                out.push((format!("khối {i}: {what}"), b));
            }
        };
        let first_added = old.blocks.get(i).map_or(0, |b| b.statements.len());
        for k in first_added..new.blocks[i].statements.len() {
            push(format!("xoá câu {k}"), &|b| {
                b.blocks[i].statements.remove(k);
            });
            push(format!("đích câu {k}"), &|b| {
                if let StatementKind::Assign(p, _) = &mut b.blocks[i].statements[k].kind {
                    p.local = other(p.local, locals);
                }
            });
            for op in [BinOp::Lt, BinOp::Ge, BinOp::Ne, BinOp::Add] {
                push(format!("phép {op:?} ở câu {k}"), &|b| {
                    if let StatementKind::Assign(_, Rvalue::BinaryOp(o, ..)) =
                        &mut b.blocks[i].statements[k].kind
                    {
                        *o = op;
                    }
                });
            }
            for side in 0..2 {
                for wrong in [None, Some(0u128), Some(2), Some(9)] {
                    push(format!("vế {side} câu {k} thành {wrong:?}"), &|b| {
                        if let StatementKind::Assign(_, Rvalue::BinaryOp(_, l, r)) =
                            &mut b.blocks[i].statements[k].kind
                        {
                            let o = if side == 0 { l } else { r };
                            *o = match (wrong, &*o) {
                                (Some(v), _) => number(v),
                                (None, Operand::Copy(p) | Operand::Move(p)) => {
                                    Operand::Copy(Place {
                                        local: other(p.local, locals),
                                        projection: Vec::new(),
                                    })
                                }
                                (None, _) => number(7),
                            };
                        }
                    });
                }
            }
        }
        let statement = new.blocks[i].statements.last().cloned();
        if old.blocks.get(i).is_none()
            && let Some(st) = statement
        {
            push("thêm một câu".into(), &|b| {
                b.blocks[i].statements.push(st.clone());
            });
        }
        for to in 0..blocks as u32 {
            push(format!("đích Goto → {to}"), &|b| {
                if let Some(t) = &mut b.blocks[i].terminator {
                    match &mut t.kind {
                        TerminatorKind::Goto(x) => *x = BasicBlock(to),
                        TerminatorKind::Call {
                            target: Some(x), ..
                        } => *x = BasicBlock(to),
                        _ => {}
                    }
                }
            });
            for arm in 0..2 {
                push(format!("nhánh {arm} → {to}"), &|b| {
                    if let Some(t) = &mut b.blocks[i].terminator
                        && let TerminatorKind::SwitchInt {
                            targets, otherwise, ..
                        } = &mut t.kind
                    {
                        if arm == 0 {
                            targets[0].1 = BasicBlock(to);
                        } else {
                            *otherwise = BasicBlock(to);
                        }
                    }
                });
            }
        }
        push("giá trị rẽ nhánh".into(), &|b| {
            if let Some(t) = &mut b.blocks[i].terminator
                && let TerminatorKind::SwitchInt { targets, .. } = &mut t.kind
            {
                targets[0].0 = 1;
            }
        });
        push("thêm nhánh".into(), &|b| {
            if let Some(t) = &mut b.blocks[i].terminator
                && let TerminatorKind::SwitchInt {
                    targets, otherwise, ..
                } = &mut t.kind
            {
                targets.push((1, *otherwise));
            }
        });
        push("biến rẽ nhánh".into(), &|b| {
            if let Some(t) = &mut b.blocks[i].terminator
                && let TerminatorKind::SwitchInt { discr, .. } = &mut t.kind
                && let Operand::Copy(p) | Operand::Move(p) = discr
            {
                p.local = other(p.local, locals);
            }
        });
        push("Unreachable → Return".into(), &|b| {
            if let Some(t) = &mut b.blocks[i].terminator
                && matches!(t.kind, TerminatorKind::Unreachable)
            {
                t.kind = TerminatorKind::Return;
            }
        });
    }
    let mut extra = new.clone();
    extra.blocks.push(new.blocks[blocks - 1].clone());
    out.push(("khối thừa".into(), extra));
    out
}

#[test]
fn every_damaged_bit_rewrite_is_refused_adr_m8_41() {
    for src in [SHR, BAND, LOW_SUB, LOW_NOT] {
        let (t, old, new) = rewrite(src);
        let bad = damaged(&old, &new);
        assert!(bad.len() > 10, "{src}");
        for (what, b) in bad {
            assert!(!only_expands_bits(&t, &old, &b), "{what}\n{src}");
        }
    }
}

/// Khối gọi `band` trong thân gốc và khối đứng ngay trước nó.
fn band_site(old: &Body, new: &Body) -> (usize, usize) {
    let call = (0..old.blocks.len())
        .find(|&i| old.blocks[i] != new.blocks[i])
        .expect("khối gọi band");
    let before = (0..old.blocks.len())
        .find(|&p| {
            old.blocks[p]
                .terminator
                .as_ref()
                .is_some_and(|x| x.kind.successors().contains(&BasicBlock(call as u32)))
        })
        .expect("khối trước");
    (call, before)
}

fn local_named(b: &Body, name: &str) -> Local {
    let i = b
        .locals
        .iter()
        .position(|d| match &d.kind {
            LocalKind::User { name: n, .. } | LocalKind::Arg(Some(n)) => n == name,
            _ => false,
        })
        .expect("biến có tên");
    Local(i as u32)
}

/// Câu `đích = …` trong khối `block` làm ra số đối, kèm đích của nó.
fn negation_statement(b: &Body, block: usize) -> (usize, Local) {
    b.blocks[block]
        .statements
        .iter()
        .enumerate()
        .find_map(|(k, st)| match &st.kind {
            StatementKind::Assign(p, Rvalue::BinaryOp(BinOp::SubWrap | BinOp::AddWrap, ..)) => {
                Some((k, p.local))
            }
            _ => None,
        })
        .expect("câu tạo số đối")
}

/// Cùng một sửa đổi trên cả thân gốc lẫn bản viết lại (để khung hai bên vẫn khớp) phải làm bộ soát bác.
fn refused_when(t: &TypesOutput, old: &Body, new: &Body, what: &str, edit: impl Fn(&mut Body)) {
    let (mut a, mut b) = (old.clone(), new.clone());
    edit(&mut a);
    edit(&mut b);
    assert!(a != *old, "sửa đổi không đổi gì: {what}");
    assert!(!only_expands_bits(t, &a, &b), "{what}");
}

#[test]
fn a_low_bit_bound_whose_reason_is_gone_is_refused_fb_lowbit_1_2_3() {
    for src in [LOW_SUB, LOW_NOT] {
        let (t, old, new) = rewrite(src);
        let (call, before) = band_site(&old, &new);
        let i = local_named(&old, "i");
        let j = local_named(&old, "j");
        let (made_at, negated) = negation_statement(&old, call);
        let set = |b: &mut Body, block: usize, at: usize, l: Local| {
            let source = b.blocks[block].statements[0].source;
            b.blocks[block].statements.insert(
                at,
                Statement {
                    kind: StatementKind::Assign(
                        Place {
                            local: l,
                            projection: Vec::new(),
                        },
                        Rvalue::Use(number(0)),
                    ),
                    source,
                },
            );
        };
        // `a` bị ghi ở bất kỳ đâu trong hai khối
        for block in [call, before] {
            for at in 0..=old.blocks[block].statements.len() {
                if old.blocks[block].statements.is_empty() {
                    continue;
                }
                refused_when(
                    &t,
                    &old,
                    &new,
                    &format!("ghi a ở {block}:{at}\n{src}"),
                    |b| {
                        set(b, block, at, i);
                    },
                );
            }
        }
        // số đối bị ghi lại sau khi tạo
        for at in made_at + 1..=old.blocks[call].statements.len() {
            refused_when(
                &t,
                &old,
                &new,
                &format!("ghi số đối ở {at}\n{src}"),
                |b| {
                    set(b, call, at, negated);
                },
            );
        }
        // `a` hay số đối bị mượn ghi
        for l in [i, negated] {
            refused_when(&t, &old, &new, &format!("mượn {l:?}\n{src}"), |b| {
                let source = b.blocks[call].statements[0].source;
                let st = Statement {
                    kind: StatementKind::Assign(
                        Place {
                            local: j,
                            projection: Vec::new(),
                        },
                        Rvalue::Ref(
                            BorrowId(0),
                            BorrowKind::Unique,
                            Place {
                                local: l,
                                projection: Vec::new(),
                            },
                        ),
                    ),
                    source,
                };
                b.blocks[call].statements.push(st);
            });
        }
        // phép tạo số đối bị đổi
        let change = |b: &mut Body, f: &dyn Fn(&mut BinOp, &mut Operand, &mut Operand)| {
            if let StatementKind::Assign(_, Rvalue::BinaryOp(op, l, r)) =
                &mut b.blocks[call].statements[made_at].kind
            {
                f(op, l, r);
            }
        };
        for (name, op) in [
            ("phép +", BinOp::Add),
            ("phép &", BinOp::BitAnd),
            ("phép đảo", BinOp::AddSat),
        ] {
            refused_when(&t, &old, &new, &format!("{name}\n{src}"), |b| {
                change(b, &|o, _, _| *o = op);
            });
        }
        let sub = matches!(
            &old.blocks[call].statements[made_at].kind,
            StatementKind::Assign(_, Rvalue::BinaryOp(BinOp::SubWrap, ..))
        );
        refused_when(&t, &old, &new, &format!("sai hằng\n{src}"), |b| {
            change(b, &|_, l, r| {
                if sub { *l = number(1) } else { *r = number(2) }
            });
        });
        refused_when(&t, &old, &new, &format!("biến khác\n{src}"), |b| {
            change(b, &|_, l, r| {
                let o = if sub { r } else { l };
                *o = Operand::Copy(Place {
                    local: j,
                    projection: Vec::new(),
                });
            });
        });
        // `bnot` của biến khác, hay gọi hàm khác
        if !sub {
            refused_when(&t, &old, &new, &format!("bnot(j)\n{src}"), |b| {
                if let Some(x) = &mut b.blocks[before].terminator
                    && let TerminatorKind::Call { args, .. } = &mut x.kind
                {
                    args[0] = Operand::Copy(Place {
                        local: j,
                        projection: Vec::new(),
                    });
                }
            });
            refused_when(&t, &old, &new, &format!("bnot ghi vào a\n{src}"), |b| {
                if let Some(x) = &mut b.blocks[before].terminator
                    && let TerminatorKind::Call { dest, .. } = &mut x.kind
                {
                    dest.local = i;
                }
            });
        }
    }
}
