//! ADR-M8-36 (FB-SIFT-1): sau phép nhân CÓ KIỂM TRA `k * x` (không dấu, hằng `k ≥ 1`), `x ≤ k * x`.
//!
//! Miền hiệu của M7 không biểu diễn được `2 * i`, nên từ `2*i+1 < m` không rút ra `i < m` (vòng đẩy xuống của đống nhị phân). Ở đây, chỉ cho
//! nghĩa vụ dừng: chèn ngay sau phép kiểm tràn một rẽ nhánh `x ≤ kết quả` mà nhánh sai là `Unreachable`. Điều kiện luôn đúng khi tới được
//! đó (tràn thì đã abort), nên rẽ nhánh chỉ thêm sự kiện, không bỏ đường chạy nào.

use gt_mir::{
    AssertKind, BasicBlock, BinOp, BlockData, Body, Const, Local, LocalDecl, LocalKind, Operand,
    Place, PlaceElem, Rvalue, Statement, StatementKind, Terminator, TerminatorKind,
};
use gt_resolve::LocalId;
use gt_types::Ty;

/// `x` của `k * x` / `x * k` với `k ≥ 1` và `x` là local trơn kiểu số không dấu.
fn scaled(b: &Body, l: &Operand, r: &Operand) -> Option<Local> {
    let (c, x) = match (l, r) {
        (Operand::Const(c), x) | (x, Operand::Const(c)) => (c, x),
        _ => return None,
    };
    let (Const::Int { bits, .. }, Operand::Copy(p) | Operand::Move(p)) = (c, x) else {
        return None;
    };
    let ty = &b.locals[p.local.index()].ty;
    let unsigned = matches!(ty, Ty::Int(i) if !i.signed());
    (*bits >= 1 && unsigned && p.projection.is_empty()).then_some(p.local)
}

/// Thân cho riêng M8; `None` khi không có phép nhân nào đủ điều kiện.
pub(crate) fn bound_products(b: &Body) -> Option<Body> {
    let mut body = b.clone();
    let mut changed = false;
    for i in 0..b.blocks.len() {
        let Some(term) = &b.blocks[i].terminator else {
            continue;
        };
        let TerminatorKind::Assert {
            cond: Operand::Copy(flag) | Operand::Move(flag),
            expected: false,
            kind: AssertKind::Overflow(BinOp::Mul, l, r),
            target,
        } = &term.kind
        else {
            continue;
        };
        let Some(x) = scaled(b, l, r) else {
            continue;
        };
        // kết quả của phép kiểm tra là trường 0 của cùng biến tạm có cờ tràn ở trường 1
        if !matches!(flag.projection.as_slice(), [PlaceElem::Field(1, _)]) {
            continue;
        }
        // M7 đặt tên cho tích ở phép chép đầu tiên của nó, nên rẽ nhánh đi ngay sau phép chép `y = tmp.0`
        let next = &b.blocks[target.0 as usize];
        let Some(copy) = next
            .statements
            .iter()
            .position(|st| !matches!(st.kind, StatementKind::StorageLive(_)))
        else {
            continue;
        };
        let StatementKind::Assign(y, Rvalue::Use(Operand::Copy(product) | Operand::Move(product))) =
            &next.statements[copy].kind
        else {
            continue;
        };
        let from_flag = product.local == flag.local
            && matches!(product.projection.as_slice(), [PlaceElem::Field(0, _)]);
        // `y` khác `x`: `x` còn nguyên giá trị đã nhân
        if !from_flag || !y.projection.is_empty() || y.local == x {
            continue;
        }
        let source = term.source;
        let holds = Local(body.locals.len() as u32);
        body.locals.push(LocalDecl {
            ty: Ty::Bool,
            regions: Vec::new(),
            kind: LocalKind::Temp,
            mutable: false,
            span: b.locals[x.index()].span,
        });
        let plain_place = |local| Place {
            local,
            projection: Vec::new(),
        };
        let whole = |local| Operand::Copy(plain_place(local));
        let stmt = |kind| Statement { kind, source };
        let guard = BasicBlock(body.blocks.len() as u32);
        let rest = BasicBlock(guard.0 + 1);
        let never = BasicBlock(guard.0 + 2);
        // Phép chép tích được thay bằng "y là một số nào đó với x ≤ y": M7 không giữ được sự kiện nào về `y` khi còn coi nó là `k * x`.
        // Bỏ bớt điều đã biết chỉ làm tập đường chạy rộng hơn.
        let mut first = next.statements[..copy].to_vec();
        first.push(stmt(StatementKind::StorageLive(y.local)));
        first.push(stmt(StatementKind::StorageLive(holds)));
        first.push(stmt(StatementKind::Assign(
            plain_place(holds),
            Rvalue::BinaryOp(BinOp::Le, whole(x), whole(y.local)),
        )));
        // M7 chỉ cấp biến miền cho tham số và biến người dùng: coi `y` là một biến có tên trong bản thân này
        if body.locals[y.local.index()].kind == LocalKind::Temp {
            body.locals[y.local.index()].kind = LocalKind::User {
                name: format!("tich{}", y.local.0),
                id: LocalId {
                    owner: b.node,
                    index: u32::MAX - y.local.0,
                },
            };
        }
        body.blocks.push(BlockData {
            statements: first,
            terminator: Some(Terminator {
                kind: TerminatorKind::SwitchInt {
                    discr: whole(holds),
                    targets: vec![(0, never)],
                    otherwise: rest,
                },
                source,
            }),
        });
        body.blocks.push(BlockData {
            statements: next.statements[copy + 1..].to_vec(),
            terminator: next.terminator.clone(),
        });
        body.blocks.push(BlockData {
            statements: Vec::new(),
            terminator: Some(Terminator {
                kind: TerminatorKind::Unreachable,
                source,
            }),
        });
        if let Some(Terminator {
            kind: TerminatorKind::Assert { target, .. },
            ..
        }) = &mut body.blocks[i].terminator
        {
            *target = guard;
        }
        // Điều kiện vòng so `y` rồi mới rẽ nhánh, sau `StorageDead(y)`: bỏ nó để sự kiện về `y` còn tới được chỗ rẽ
        let product_local = y.local;
        for bb in &mut body.blocks {
            bb.statements
                .retain(|st| st.kind != StatementKind::StorageDead(product_local));
        }
        changed = true;
    }
    changed.then_some(body)
}
