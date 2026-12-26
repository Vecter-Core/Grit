//! Bộ thu thập instance (đơn hình hoá LAZY, ADR-018 §1): hàng đợi từ các gốc không generic; KHÔNG sao chép thân hàm.
use crate::check::CallRec;
use crate::collect::{Env, FnBody};
use crate::ty::{ParamId, Ty};
use gt_ast::NodeId;
use std::collections::{BTreeMap, BTreeSet};

/// Ngưỡng độ lồng kiểu của tham số instance (đệ quy đa hình → E0312).
pub const MAX_INSTANCE_DEPTH: u32 = 64;
/// Trần số nút kiểu của MỘT đối số instance: đệ quy đa hình nhân đôi kiểu (`f(&(x, x))`) cạn bộ nhớ rất lâu trước khi chạm
/// [`MAX_INSTANCE_DEPTH`].
pub(crate) const MAX_INSTANCE_NODES: u32 = 100_000;
/// Trần TỔNG số nút kiểu của mọi instance: mỗi instance dưới trần riêng nhưng hàng nghìn instance mang kiểu lớn vẫn cạn bộ nhớ.
const MAX_PROGRAM_TYPE_NODES: u64 = 2_000_000;
/// Cận TỔNG số instance của một chương trình (khác ngưỡng độ sâu: chặn cả chương trình KHÔNG đệ quy nhưng lồng tham số kiểu để nổ
/// số instance). Vượt ⇒ ĐỎ E0317.
pub const MAX_PROGRAM_INSTANCES: usize = 10_000;

/// Một instance: hàm/thành viên (NodeId) + tham số kiểu cụ thể (generics của impl rồi của hàm).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Instance {
    pub node: NodeId,
    pub args: Vec<Ty>,
}

impl Env<'_> {
    pub(crate) fn collect_instances(
        &mut self,
        bodies: &[FnBody<'_>],
        contracts: &[crate::BodyRef],
    ) -> (Vec<Instance>, Vec<Instance>) {
        let mut prelude = BTreeSet::new();
        let generic_contracts: BTreeMap<_, _> = contracts
            .iter()
            .map(|b| (b.node, self.db.fn_params(b.node).len()))
            .filter(|(_, arity)| *arity > 0)
            .collect();
        // thứ tự tham số của mỗi hàm
        let mut params: BTreeMap<NodeId, Vec<ParamId>> = BTreeMap::new();
        let mut roots: Vec<NodeId> = Vec::new();
        for f in bodies {
            if f.body.is_none() || self.is_prelude(f.node.file()) {
                continue;
            }
            let mut ps: Vec<ParamId> = Vec::new();
            ps.extend(self.body_header(f).0.iter().map(|g| g.id));
            ps.extend(f.sig.generics.iter().map(|g| g.id));
            if ps.is_empty() {
                roots.push(f.node);
            }
            params.insert(f.node, ps);
        }
        // `□`/`■`: thân không generic cũng chứa lời gọi (generic) cần instance (FB-V3-22 t16); không vào bảng instance.
        let const_roots: Vec<NodeId> = self
            .items
            .iter()
            .filter(|(n, info)| {
                !self.is_prelude(n.file())
                    && matches!(
                        info.item.kind,
                        gt_ast::ItemKind::Const(_) | gt_ast::ItemKind::Static(_)
                    )
            })
            .map(|(n, _)| *n)
            .collect();
        for n in &const_roots {
            params.insert(*n, Vec::new());
        }
        let calls = std::mem::take(&mut self.out_calls);
        let mut by_caller: BTreeMap<NodeId, Vec<&CallRec>> = BTreeMap::new();
        for c in &calls {
            by_caller.entry(c.caller).or_default().push(c);
        }
        let mut seen: BTreeSet<Instance> = BTreeSet::new();
        let mut queue: Vec<Instance> = Vec::new();
        for r in roots {
            let i = Instance {
                node: r,
                args: Vec::new(),
            };
            if seen.insert(i.clone()) {
                queue.push(i);
            }
        }
        for n in const_roots {
            queue.push(Instance {
                node: n,
                args: Vec::new(),
            });
        }
        let mut reported: BTreeSet<NodeId> = BTreeSet::new();
        let mut capped = false;
        let mut type_nodes = 0u64;
        while let Some(inst) = queue.pop() {
            let Some(ps) = params.get(&inst.node).cloned() else {
                continue;
            };
            let sub = |t: &Ty| -> Ty {
                t.subst(&|p| {
                    ps.iter()
                        .position(|q| *q == p)
                        .and_then(|i| inst.args.get(i).cloned())
                })
            };
            // Đối số của instance đã qua trần nên luôn đếm được.
            let sizes: Vec<Option<u32>> =
                inst.args.iter().map(|a| a.nodes_within(u32::MAX)).collect();
            let size_of = |p: ParamId| {
                for (q, n) in ps.iter().zip(&sizes) {
                    if *q == p
                        && let Some(n) = n
                    {
                        return *n;
                    }
                }
                1
            };
            for c in by_caller.get(&inst.node).cloned().unwrap_or_default() {
                // Đo TRƯỚC khi dựng: `(x, x, …, x)` nhân số phần tử với cỡ kiểu của `x`.
                let fits = c
                    .args
                    .iter()
                    .chain(c.trait_method.as_ref().map(|t| &t.2))
                    .try_fold(0u64, |sum, t| {
                        t.subst_nodes_within(&size_of, MAX_INSTANCE_NODES)
                            .map(|n| sum + u64::from(n))
                            .filter(|s| *s <= MAX_PROGRAM_TYPE_NODES)
                    })
                    .is_some();
                let (callee, args) = if fits {
                    let args: Vec<Ty> = c.args.iter().map(sub).collect();
                    match (&c.callee, &c.trait_method) {
                        (Some(n), _) => (*n, args),
                        (None, Some((td, mi, st))) => {
                            let st = sub(st);
                            if st.has_param() || st.has_infer() {
                                continue;
                            }
                            let Some(r) = self.db.resolve_trait_method(*td, *mi, &st, &args) else {
                                continue;
                            };
                            r
                        }
                        _ => continue,
                    }
                } else {
                    match c.callee {
                        Some(n) => (n, Vec::new()),
                        None => (inst.node, Vec::new()),
                    }
                };
                let mut nodes = 0u64;
                let too_big = !fits
                    || args
                        .iter()
                        .any(|a| match a.nodes_within(MAX_INSTANCE_NODES) {
                            Some(n) => {
                                nodes += u64::from(n);
                                a.depth() > MAX_INSTANCE_DEPTH
                            }
                            None => true,
                        });
                if too_big {
                    if reported.insert(callee) {
                        let name = bodies
                            .iter()
                            .find(|b| b.node == callee)
                            .map_or("?".to_string(), |b| b.key.clone());
                        let idx = self.err(
                            "E0312",
                            callee,
                            bodies.iter().find(|b| b.node == callee).map_or(gt_span::Span::new(0, 0), |b| b.sig.span),
                            format!("đệ quy đa hình: `{name}` sinh instance lồng sâu hơn {MAX_INSTANCE_DEPTH} mức hoặc có kiểu quá {MAX_INSTANCE_NODES} nút (vô hạn instance)"),
                        );
                        if let Some(i) = idx
                            && callee == inst.node
                            && args.iter().zip(&inst.args).any(
                                |(a, prev)| matches!(a, Ty::Array(inner, _) if inner.as_ref() == prev),
                            )
                        {
                            self.diags[i].notes.push(format!("Lời gọi đệ quy `{name}` bọc thêm một lớp mảng. Giữ nguyên kiểu đối số và bảo đảm có điểm dừng."));
                        }
                    }
                    continue;
                }
                let ni = Instance { node: callee, args };
                if generic_contracts.get(&callee) == Some(&ni.args.len())
                    && !ni.args.iter().any(|a| a.has_param() || a.has_infer())
                {
                    if prelude.insert(ni) {
                        type_nodes += nodes;
                    }
                } else if params.contains_key(&callee) && seen.insert(ni.clone()) {
                    type_nodes += nodes;
                    queue.push(ni);
                }
                if seen.len() + prelude.len() > MAX_PROGRAM_INSTANCES
                    || type_nodes > MAX_PROGRAM_TYPE_NODES
                {
                    let at = bodies
                        .iter()
                        .find(|b| b.node == callee)
                        .map_or(gt_span::Span::new(0, 0), |b| b.sig.span);
                    let idx = self.err(
                        "E0317",
                        callee,
                        at,
                        format!("chương trình sinh quá {MAX_PROGRAM_INSTANCES} instance sau đơn hình hoá, hoặc kiểu của các instance cộng lại quá {MAX_PROGRAM_TYPE_NODES} nút (bùng nổ tổ hợp kiểu)"),
                    );
                    if let Some(i) = idx
                        && let Some(calls) = by_caller.get(&inst.node)
                    {
                        let siblings = calls
                            .iter()
                            .filter(|c| c.callee == Some(callee))
                            .collect::<Vec<_>>();
                        if let [a, b] = siblings.as_slice()
                            && let ([Ty::Tuple(x)], [Ty::Tuple(y)]) =
                                (a.args.as_slice(), b.args.as_slice())
                            && let ([p, Ty::Int(m)], [q, Ty::Int(n)]) = (x.as_slice(), y.as_slice())
                            && p == q
                            && p.has_param()
                            && m != n
                        {
                            self.diags[i].notes.push(format!("Hai lời gọi cùng tầng tạo hai kiểu bộ với `{}` và `{}`. Dùng chung kiểu nếu có thể hoặc giảm số tầng generic.", m.name(), n.name()));
                        }
                    }
                    capped = true;
                    break;
                }
            }
            if capped {
                break;
            }
        }
        self.out_calls = calls;
        (seen.into_iter().collect(), prelude.into_iter().collect())
    }
}

/// Tên instance cho IR: `symbol` TOÀN ASCII (`[A-Za-z0-9_.]`) = phần đọc được đã làm sạch + `.` + băm FNV-1a 64 bit (16 hex) của khoá
/// CHUẨN; `readable` là dạng đọc được (có thể chứa Unicode) — nằm trong metadata `!gt.instances` (ADR-032 phụ lục A, Q69).
#[must_use]
pub fn instance_name(key: &str, args: &[Ty], defs: &[gt_resolve::Def]) -> (String, String) {
    let list = |f: &dyn Fn(&Ty) -> String| args.iter().map(f).collect::<Vec<_>>().join(", ");
    let readable = if args.is_empty() {
        key.to_string()
    } else {
        format!("{key}<{}>", list(&|t| t.render(defs)))
    };
    let canon = format!("{key}<{}>", list(&|t| t.canon(defs)));
    let mut clean: String = readable
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    clean.truncate(80);
    (
        format!("{clean}.{:016x}", fnv1a64(canon.as_bytes())),
        readable,
    )
}

/// FNV-1a 64 bit (tự cài: `DefaultHasher` không bảo đảm ổn định giữa các bản Rust).
#[must_use]
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}
