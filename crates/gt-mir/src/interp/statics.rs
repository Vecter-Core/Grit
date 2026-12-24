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

    fn static_order(&self, root: &'a Body, args: Vec<Ty>) -> Result<Vec<&'a Body>, String> {
        let bodies: BTreeMap<_, _> = self.mir.bodies.iter().map(|b| (b.node, b)).collect();
        let (mut spawn, mut steps) = (false, 0);
        let mut deps = BTreeMap::new();
        let mut todo = self.static_uses(&bodies, root, args, &mut spawn, &mut steps)?;
        while let Some(n) = todo.pop_first() {
            if deps.contains_key(&n) {
                continue;
            }
            let b = bodies.get(&n).ok_or("thiếu thân biến tĩnh")?;
            let uses = self.static_uses(&bodies, b, vec![], &mut spawn, &mut steps)?;
            todo.extend(uses.iter().copied());
            deps.insert(n, uses);
        }
        if spawn && !deps.is_empty() {
            return Err(
                "backend thông dịch chưa hỗ trợ spawn với biến tĩnh ■. Hãy chạy với --backend=llvm"
                    .into(),
            );
        }
        let key = |n| bodies.get(&n).map(|b: &&Body| b.key.clone());
        let order = crate::static_order::static_init_order(&deps, key).map_err(|cycle| {
            let names: Vec<_> = cycle.into_iter().filter_map(key).collect();
            format!("vòng khởi tạo biến tĩnh {}", names.join(", "))
        })?;
        Ok(order
            .iter()
            .filter_map(|n| bodies.get(n).copied())
            .collect())
    }

    /// Static được nhắc bởi `root` và mọi hàm nó gọi hoặc dùng làm giá trị (không đi vào hàm khởi tạo của static khác). Không chạy thử nhánh.
    fn static_uses(
        &self,
        bodies: &BTreeMap<NodeId, &'a Body>,
        root: &'a Body,
        args: Vec<Ty>,
        spawn: &mut bool,
        steps: &mut usize,
    ) -> Result<BTreeSet<NodeId>, String> {
        let mut out = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut stack = vec![(root, args)];
        while let Some((b, args)) = stack.pop() {
            if !seen.insert((b.node, args.clone())) {
                continue;
            }
            *steps += 1;
            if *steps > 65536 {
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
            for (n, a) in edges {
                if let Some(&body) = bodies.get(&n) {
                    if body.kind == BodyKind::Static {
                        out.insert(n);
                    } else {
                        stack.push((body, a));
                    }
                } else {
                    let key = self
                        .mir
                        .keys
                        .get(&n)
                        .ok_or("thiếu khoá của hàm ngoài MIR")?;
                    *spawn |= key == "$prelude::spawn";
                }
            }
        }
        Ok(out)
    }
}
