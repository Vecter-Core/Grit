//! Khởi tạo háo hức từ gốc đang chạy. Không kéo static chỉ dùng trong hàm chết.
use super::*;

impl<'a> Interp<'a> {
    pub(super) fn start(
        &mut self,
        b: &'a Body,
        args: Vec<V>,
        env: (Vec<ParamId>, Vec<Ty>),
    ) -> Outcome {
        if self.mir.bodies.iter().any(|x| x.kind == BodyKind::Static) {
            let order = match self.static_order(b, env.1.clone()) {
                Ok(v) => v,
                Err(e) => return Outcome::Bug(e),
            };
            for init in order {
                if self.statics.contains_key(&init.node) {
                    continue;
                }
                match self.run(init, vec![]) {
                    Outcome::Value(value) => {
                        let slot = self.frames[0].locals.len();
                        self.frames[0].locals.push(value);
                        self.statics.insert(init.node, slot);
                    }
                    stop => return stop,
                }
            }
        }
        self.run_env(b, args, env)
    }

    // DFS hậu thứ tự như LLVM trực tiếp. Duyệt cả FnItem, không chạy thử nhánh.
    fn static_order(&self, root: &'a Body, args: Vec<Ty>) -> Result<Vec<&'a Body>, String> {
        let bodies: BTreeMap<_, _> = self.mir.bodies.iter().map(|b| (b.node, b)).collect();
        let mut order = Vec::new();
        let mut active = Vec::new();
        let mut stack = vec![(root, args, false)];
        let mut spawn = false;
        // Mỗi initializer có bao đóng riêng, kể cả khi dùng chung hàm với main.
        let mut seen = BTreeSet::new();
        while let Some((b, args, finish)) = stack.pop() {
            if finish {
                active.pop();
                order.push(b);
                continue;
            }
            if b.kind == BodyKind::Static {
                if order.iter().any(|x: &&Body| x.node == b.node) {
                    continue;
                }
                if active.contains(&b.node) {
                    return Err(format!("vòng khởi tạo biến tĩnh {}", b.key));
                }
                active.push(b.node);
                stack.push((b, vec![], true));
            }
            if !seen.insert((active.last().copied(), b.node, args.clone())) {
                continue;
            }
            if seen.len() > 65536 {
                return Err("quá nhiều instance khi tìm biến tĩnh".into());
            }
            let (ps, _) = self.fn_env(b.sig_node, vec![]);
            let sub = |t: &Ty| {
                t.subst(&|p| {
                    ps.iter()
                        .position(|q| *q == p)
                        .and_then(|i| args.get(i).cloned())
                })
            };
            let mut edges = Vec::new();
            for bb in &b.blocks {
                let mut ops = Vec::new();
                for s in &bb.statements {
                    if let StatementKind::Assign(_, rv) = &s.kind {
                        ops.extend(validate::rvalue_operands(rv).0);
                    }
                }
                match &bb.terminator.as_ref().ok_or("thiếu terminator")?.kind {
                    TerminatorKind::Call { callee, args, .. } => {
                        ops.extend(args);
                        match callee {
                            Callee::Fn { node, generics } => {
                                edges.push((*node, generics.iter().map(sub).collect()))
                            }
                            Callee::Value(o) => ops.push(o),
                            Callee::TraitMethod {
                                trait_def,
                                member,
                                self_ty,
                                generics,
                            } => {
                                let db = &self.types.ok_or("gọi trait cần bảng kiểu")?.db;
                                edges.push(
                                    db.resolve_trait_method(
                                        *trait_def,
                                        *member,
                                        &sub(self_ty),
                                        &generics.iter().map(sub).collect::<Vec<_>>(),
                                    )
                                    .ok_or("không phân giải được trait")?,
                                );
                            }
                        }
                    }
                    TerminatorKind::Drop { place, .. } => {
                        if let Some(t) = self.types {
                            let ty = types::place_ty(b, place).ok_or("thiếu kiểu drop")?;
                            let mut calls = vec![];
                            t.db.drop_glue(&sub(&ty))
                                .map_err(|e| format!("drop glue: {e}"))?
                                .calls(&mut calls);
                            edges.extend(calls.into_iter().map(|n| (n, vec![])));
                        }
                    }
                    TerminatorKind::SwitchInt { discr, .. } => ops.push(discr),
                    TerminatorKind::Assert { cond, .. } => ops.push(cond),
                    TerminatorKind::Return
                    | TerminatorKind::Unreachable
                    | TerminatorKind::Goto(_) => {}
                }
                for op in ops {
                    match op {
                        Operand::Const(Const::Item { node, .. }) => edges.push((*node, vec![])),
                        Operand::Const(Const::FnItem { node, generics, .. }) => {
                            edges.push((*node, generics.iter().map(sub).collect()))
                        }
                        Operand::Copy(_)
                        | Operand::Move(_)
                        | Operand::Const(
                            Const::Int { .. }
                            | Const::Float { .. }
                            | Const::Bool(_)
                            | Const::Char(_)
                            | Const::Str(_)
                            | Const::Unit,
                        ) => {}
                    }
                }
            }
            for (n, a) in edges.into_iter().rev() {
                if let Some(&body) = bodies.get(&n) {
                    stack.push((body, a, false));
                } else {
                    let key = self
                        .mir
                        .keys
                        .get(&n)
                        .ok_or("thiếu khoá của hàm ngoài MIR")?;
                    spawn |= key == "$prelude::spawn";
                }
            }
        }
        if spawn && !order.is_empty() {
            return Err(
                "backend thông dịch chưa hỗ trợ spawn với biến tĩnh ■. Hãy chạy với --backend=llvm"
                    .into(),
            );
        }
        Ok(order)
    }
}
