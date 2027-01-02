//! ADR-M8-47: bộ soát độc lập cho đệ quy. CHỈ từ chối thêm.
//!
//! Không dùng `analysis.rs` (M7), không dùng đồ thị gọi, nghĩa vụ hay cách đọc `↓` của M8. Nó tự làm bốn việc từ ngữ nghĩa:
//! 1. **Nhóm gọi nhau.** Cạnh từ mọi lời gọi trong MIR: gọi thẳng, phương thức trait (mọi impl và thân mặc định), giá trị hàm (mọi hàm bị lấy
//!    làm giá trị), `drop` người dùng của mọi phần của giá trị bị bỏ, và lời gọi trong thân hợp đồng. Hàm khai `{div}` được phép không dừng.
//! 2. **Độ đo.** Đọc thẳng biểu thức `↓` trong cây cú pháp, theo giá trị LÚC VÀO của tham số.
//! 3. **Giá trị tại lời gọi.** Chạy ký hiệu từng đường trong thân. Biến bị mượn `&!` trực tiếp thì mỗi lần đọc là một ẩn mới; đọc qua tham chiếu,
//!    trường, phần tử cũng là ẩn mới. Vòng lặp: quên mọi biến bị ghi, rồi chỉ giữ bất biến mà chính bộ soát chứng minh quy nạp được.
//! 4. **Chứng minh.** Mỗi lời gọi trong nhóm: độ đo của hàm được gọi `≥ 0` và `<` độ đo lúc vào; được `≤` nếu các cạnh `≤` không tạo chu trình.
//!    Bộ giải là khử Fourier–Motzkin riêng ở cuối tệp. Không chứng minh được thì coi là KHÔNG xác nhận.
//!
//! Giả định còn CHUNG với phần còn lại của compiler: MIR đúng nghĩa chương trình, và bảng `⊳`/`⊲` đã dịch (`ProgInfo::pre`/`post`).

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use gt_ast::{BinaryOp, Expr, ExprKind, Item, ItemKind, Lit, NodeId};
use gt_mir::{
    BinOp, Body, BodyKind, BorrowKind, Callee, Const, Local, LocalKind, MirOutput, Operand, Place,
    PlaceElem, Rvalue, StatementKind, TerminatorKind, UnOp,
};
use gt_oblig::analysis::{BOOL_BASE, LEN_BASE, ProgInfo};
use gt_oblig::ir::{Prop, Term};
use gt_resolve::Res;
use gt_types::{AdtKind, IntTy, ParamId, Ty, TypesOutput};

/// Một lời gọi (hay `drop`) trong nhóm đệ quy mà bộ soát không xác nhận được.
#[derive(Clone, Debug)]
pub struct Unconfirmed {
    pub node: NodeId,
    pub span: (u32, u32),
    pub why: &'static str,
}

/// Số khối tối đa được chạy ký hiệu cho một hàm; quá thì không xác nhận.
const STEPS: u32 = 20_000;
/// Số trạng thái riêng tối đa tại một khối (và tại đầu vòng) trước khi gộp.
const STATES: usize = 8;
const LOOP_STATES: usize = 2;
/// Ngân sách của bộ giải cho một lượt soát một hàm (số điều kiện đọc vào cộng số hàng bộ khử đi qua, tức đo theo thời gian). Vòng lồng sâu làm số lần
/// phân tích tăng theo cấp số nhân; hết ngân sách thì từ chối chứ không để `check` treo.
const WORK: u64 = 20_000_000;

// ---------------------------------------------------------------- nhóm gọi nhau

enum Site {
    /// gọi có đối số (thẳng hay qua trait): kiểm được độ đo
    Call,
    /// giá trị hàm, `drop` ngầm, hợp đồng: không có gì để giảm
    Hidden,
}

struct Edge {
    /// chỉ số instance
    from: usize,
    to: usize,
    node: NodeId,
    span: (u32, u32),
    site: Site,
}

fn drops_of(t: &TypesOutput, ty: &Ty, seen: &mut Vec<Ty>, out: &mut BTreeSet<NodeId>) {
    match ty {
        Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Str | Ty::Never | Ty::Ref(..) => {}
        // con trỏ thô và con trỏ hàm không sở hữu gì; `Owned<T>` được tính qua đối số kiểu `T`
        Ty::RawPtr(..) | Ty::Fn(..) => {}
        Ty::Tuple(v) => v.iter().for_each(|x| drops_of(t, x, seen, out)),
        Ty::Array(x, _) | Ty::Slice(x) => drops_of(t, x, seen, out),
        Ty::Adt(def, args) => {
            if seen.contains(ty) || seen.len() > 64 {
                // kiểu tự mở rộng: lấy hết cho chắc
                if seen.len() > 64 {
                    out.extend(t.db.user_drops.values().copied());
                }
                return;
            }
            seen.push(ty.clone());
            if let Some(n) = t.db.user_drops.get(def) {
                out.insert(*n);
            }
            args.iter().for_each(|x| drops_of(t, x, seen, out));
            if let Some(adt) = t.db.adts.get(def) {
                let fields: Vec<&Ty> = match &adt.kind {
                    AdtKind::Struct(fs) => fs.iter().map(|f| &f.ty).collect(),
                    AdtKind::Enum(vs) => vs.iter().flat_map(|v| v.fields.iter()).collect(),
                };
                for f in fields {
                    if !matches!(f, Ty::Param(_)) {
                        drops_of(t, f, seen, out);
                    }
                }
            }
        }
        Ty::Param(_) | Ty::Infer(_) | Ty::Err => {
            out.extend(t.db.user_drops.values().copied());
        }
    }
}

fn trait_targets(t: &TypesOutput, trait_def: gt_resolve::DefId, member: usize) -> Vec<NodeId> {
    let Some(tr) = t.db.traits.get(&trait_def) else {
        return Vec::new();
    };
    let Some(m) = tr.members.get(member) else {
        return Vec::new();
    };
    let mut out: Vec<NodeId> = Vec::new();
    for imp in &t.db.impls {
        if imp
            .trait_ref
            .as_ref()
            .is_some_and(|r| r.trait_def == trait_def)
        {
            out.extend(
                imp.members
                    .iter()
                    .filter(|x| x.name == m.name)
                    .map(|x| x.node),
            );
        }
    }
    if tr.defaults.contains(&m.node) {
        out.push(m.node);
    }
    out
}

/// Mọi toán hạng của một thân.
fn each_operand(b: &Body, f: &mut impl FnMut(&Operand)) {
    for bb in &b.blocks {
        for st in &bb.statements {
            if let StatementKind::Assign(_, rv) = &st.kind {
                match rv {
                    Rvalue::Use(o)
                    | Rvalue::Repeat(o, _)
                    | Rvalue::Cast(o, _)
                    | Rvalue::CastFits(o, _)
                    | Rvalue::UnaryOp(_, o) => f(o),
                    Rvalue::BinaryOp(_, a, c) | Rvalue::CheckedBinaryOp(_, a, c) => {
                        f(a);
                        f(c);
                    }
                    Rvalue::Aggregate(_, os) => os.iter().for_each(&mut *f),
                    Rvalue::Len(_) | Rvalue::Discriminant(_) | Rvalue::Ref(..) => {}
                }
            }
        }
        if let Some(TerminatorKind::Call { args, callee, .. }) =
            bb.terminator.as_ref().map(|x| &x.kind)
        {
            args.iter().for_each(&mut *f);
            if let Callee::Value(o) = callee {
                f(o);
            }
        }
    }
}

/// Kiểu của một đối số (theo thân gọi).
fn arg_ty(b: &Body, o: &Operand) -> Option<Ty> {
    match o {
        Operand::Copy(p) | Operand::Move(p) => type_of(b, p),
        Operand::Const(Const::Int { ty, .. }) => Some(Ty::Int(*ty)),
        Operand::Const(Const::FnItem { ty, .. }) => Some(ty.clone()),
        Operand::Const(Const::Bool(_)) => Some(Ty::Bool),
        Operand::Const(Const::Item { ty, .. }) => Some(ty.clone()),
        Operand::Const(_) => None,
    }
}

type Subst = BTreeMap<ParamId, Ty>;

fn subst(ty: &Ty, m: &Subst) -> Ty {
    let all = |v: &[Ty]| v.iter().map(|x| subst(x, m)).collect::<Vec<_>>();
    match ty {
        Ty::Param(p) => m.get(p).cloned().unwrap_or_else(|| ty.clone()),
        Ty::Tuple(v) => Ty::Tuple(all(v)),
        Ty::Array(x, n) => Ty::Array(Box::new(subst(x, m)), *n),
        Ty::Slice(x) => Ty::Slice(Box::new(subst(x, m))),
        Ty::Ref(u, x) => Ty::Ref(*u, Box::new(subst(x, m))),
        Ty::RawPtr(u, x) => Ty::RawPtr(*u, Box::new(subst(x, m))),
        Ty::Adt(d, v) => Ty::Adt(*d, all(v)),
        Ty::Fn(v, r, e) => Ty::Fn(all(v), Box::new(subst(r, m)), e.clone()),
        _ => ty.clone(),
    }
}

/// Khớp một chiều: tham số kiểu của `pattern` nhận phần tương ứng của `actual`. `false` khi hai dạng không thể là một.
fn unify(pattern: &Ty, actual: &Ty, out: &mut Subst) -> bool {
    let each = |a: &[Ty], b: &[Ty], out: &mut Subst| {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| unify(x, y, out))
    };
    match (pattern, actual) {
        // kiểu thật chưa biết: có thể là bất cứ gì
        (_, Ty::Param(_) | Ty::Infer(_) | Ty::Err) => true,
        (Ty::Param(p), _) => out.entry(*p).or_insert_with(|| actual.clone()) == actual,
        (Ty::Tuple(a), Ty::Tuple(b)) => each(a, b, out),
        (Ty::Array(a, n), Ty::Array(b, k)) => n == k && unify(a, b, out),
        (Ty::Slice(a), Ty::Slice(b)) => unify(a, b, out),
        (Ty::Ref(u, a), Ty::Ref(w, b)) | (Ty::RawPtr(u, a), Ty::RawPtr(w, b)) => {
            u == w && unify(a, b, out)
        }
        (Ty::Adt(d, a), Ty::Adt(e, b)) => d == e && each(a, b, out),
        (Ty::Fn(a, r, _), Ty::Fn(b, q, _)) => each(a, b, out) && unify(r, q, out),
        _ => pattern == actual,
    }
}

fn depth(ty: &Ty) -> usize {
    let max = |v: &[Ty]| v.iter().map(depth).max().unwrap_or(0);
    1 + match ty {
        Ty::Tuple(v) | Ty::Adt(_, v) => max(v),
        Ty::Fn(v, r, _) => max(v).max(depth(r)),
        Ty::Array(x, _) | Ty::Slice(x) | Ty::Ref(_, x) | Ty::RawPtr(_, x) => depth(x),
        _ => 0,
    }
}

fn has_param(ty: &Ty) -> bool {
    match ty {
        Ty::Param(_) => true,
        Ty::Tuple(v) | Ty::Adt(_, v) => v.iter().any(has_param),
        Ty::Fn(v, r, _) => v.iter().any(has_param) || has_param(r),
        Ty::Array(x, _) | Ty::Slice(x) | Ty::Ref(_, x) | Ty::RawPtr(_, x) => has_param(x),
        _ => false,
    }
}

/// Đích của lời gọi trait khi kiểu `Self` là `this`. Không impl nào khớp ⇒ mọi đích.
fn trait_targets_for(
    t: &TypesOutput,
    trait_def: gt_resolve::DefId,
    member: usize,
    this: &Ty,
) -> Vec<NodeId> {
    let all = trait_targets(t, trait_def, member);
    if matches!(this, Ty::Param(_) | Ty::Infer(_) | Ty::Err) {
        return all;
    }
    let Some(m) =
        t.db.traits
            .get(&trait_def)
            .and_then(|tr| tr.members.get(member))
    else {
        return all;
    };
    let mut out = Vec::new();
    let mut found = false;
    for imp in &t.db.impls {
        if imp
            .trait_ref
            .as_ref()
            .is_some_and(|r| r.trait_def == trait_def)
            && unify(&imp.self_ty, this, &mut Subst::new())
        {
            found = true;
            let own: Vec<NodeId> = imp
                .members
                .iter()
                .filter(|x| x.name == m.name)
                .map(|x| x.node)
                .collect();
            // impl không viết thành viên này ⇒ thân mặc định
            if own.is_empty() {
                out.push(m.node);
            }
            out.extend(own);
        }
    }
    if found { out } else { all }
}

/// Số instance tối đa NGOÀI một instance cho mỗi hàm; quá (kiểu tự mở rộng) thì dựng đồ thị không phân biệt kiểu.
/// Đồ thị không phân biệt kiểu có nhiều nhất một instance mỗi đích nên hữu hạn, không cần giới hạn.
const INSTANCES: usize = 2_000;

/// Đồ thị gọi theo instance `(hàm, kiểu thay cho tham số)`. Kiểu thay được suy từ KIỂU THẬT của đối số và đích tại lời gọi.
/// `typed = false`: không phân biệt kiểu (mọi lời gọi trait nối tới mọi impl).
fn instances(t: &TypesOutput, m: &MirOutput, typed: bool) -> Option<(Vec<NodeId>, Vec<Edge>)> {
    let mut taken = BTreeSet::new();
    for b in &m.bodies {
        each_operand(b, &mut |o| {
            if let Operand::Const(Const::FnItem { node, .. }) = o {
                taken.insert(*node);
            }
        });
    }
    let mut of_node: BTreeMap<NodeId, Vec<&Body>> = BTreeMap::new();
    for b in &m.bodies {
        match b.kind {
            BodyKind::Fn => of_node.entry(b.node).or_default().push(b),
            BodyKind::Pre | BodyKind::Post => of_node.entry(b.sig_node).or_default().push(b),
            _ => {}
        }
    }
    let mut list: Vec<(NodeId, Subst)> = Vec::new();
    let mut index: BTreeMap<(NodeId, Subst), usize> = BTreeMap::new();
    let mut intern = |list: &mut Vec<(NodeId, Subst)>, n: NodeId, s: Subst| {
        *index.entry((n, s.clone())).or_insert_with(|| {
            list.push((n, s));
            list.len() - 1
        })
    };
    // gieo: hàm không generic trước; hàm generic không ai tới thì gieo sau, không biết kiểu
    for (n, bs) in &of_node {
        let generic = typed
            && bs.iter().any(|b| {
                b.locals
                    .iter()
                    .take(b.arg_count + 1)
                    .any(|d| has_param(&d.ty))
            });
        if !generic {
            intern(&mut list, *n, Subst::new());
        }
    }
    let mut out = Vec::new();
    let mut done = 0;
    // hàm đã có instance, và con trỏ gieo: mỗi thứ chỉ đi một lượt, không quét lại từ đầu
    let mut seen = BTreeSet::new();
    let mut scanned = 0;
    let mut seeds = of_node.keys();
    // instance từ đây trở đi chỉ tới được từ hàm generic không ai gọi: không bao giờ chạy với tham số kiểu còn trừu tượng
    let mut rigid = usize::MAX;
    loop {
        while done < list.len() {
            if typed && list.len() > of_node.len() + INSTANCES {
                return None;
            }
            let (from, map) = list[done].clone();
            let me = done;
            done += 1;
            for &b in of_node.get(&from).into_iter().flatten() {
                let contract = !matches!(b.kind, BodyKind::Fn);
                for bb in &b.blocks {
                    let Some(term) = &bb.terminator else { continue };
                    // (đích, tham số đã biết, có đối số để kiểm độ đo không)
                    let (targets, given, dest, direct): (Vec<NodeId>, Vec<Option<Ty>>, _, bool) =
                        match &term.kind {
                            TerminatorKind::Call {
                                callee, args, dest, ..
                            } => {
                                let given = args
                                    .iter()
                                    .map(|a| arg_ty(b, a).map(|x| subst(&x, &map)))
                                    .collect();
                                let dest = type_of(b, dest).map(|x| subst(&x, &map));
                                match callee {
                                    Callee::Fn { node, .. } => (vec![*node], given, dest, true),
                                    Callee::TraitMethod {
                                        trait_def,
                                        member,
                                        self_ty,
                                        ..
                                    } => {
                                        let this = subst(self_ty, &map);
                                        // gọi trait trên chính tham số trừu tượng đó: mọi kiểu thật đều được soát ở instance cụ thể.
                                        // Nối tới mọi impl ở đây dựng ra vòng không có thật (`W<T>` gọi `T` gọi `W<T>`).
                                        let to = if me >= rigid && matches!(this, Ty::Param(_)) {
                                            Vec::new()
                                        } else if typed {
                                            trait_targets_for(t, *trait_def, *member, &this)
                                        } else {
                                            trait_targets(t, *trait_def, *member)
                                        };
                                        (to, given, dest, true)
                                    }
                                    Callee::Value(_) => {
                                        (taken.iter().copied().collect(), Vec::new(), None, false)
                                    }
                                }
                            }
                            TerminatorKind::Drop { place, .. } if !t.db.user_drops.is_empty() => {
                                let mut set = BTreeSet::new();
                                match type_of(b, place).map(|x| subst(&x, &map)) {
                                    Some(ty) => drops_of(t, &ty, &mut Vec::new(), &mut set),
                                    None => set.extend(t.db.user_drops.values().copied()),
                                }
                                (set.into_iter().collect(), Vec::new(), None, false)
                            }
                            _ => continue,
                        };
                    for to in targets {
                        let mut next = Subst::new();
                        if typed
                            && let Some(callee) = of_node
                                .get(&to)
                                .into_iter()
                                .flatten()
                                .find(|x| matches!(x.kind, BodyKind::Fn))
                        {
                            for (i, actual) in given.iter().enumerate() {
                                if let (Some(actual), Some(d)) = (actual, callee.locals.get(i + 1))
                                {
                                    unify(&d.ty, actual, &mut next);
                                }
                            }
                            if let (Some(actual), Some(d)) = (&dest, callee.locals.first()) {
                                unify(&d.ty, actual, &mut next);
                            }
                            next.retain(|_, v| !has_param(v));
                            if next.values().any(|v| depth(v) > 8) {
                                return None;
                            }
                        }
                        let i = intern(&mut list, to, next);
                        out.push((
                            me,
                            i,
                            term.source.node,
                            (term.source.span.start, term.source.span.end),
                            direct && !contract,
                        ));
                    }
                }
            }
        }
        seen.extend(list[scanned..].iter().map(|x| x.0));
        scanned = list.len();
        let Some(n) = seeds.find(|n| !seen.contains(n)) else {
            break;
        };
        rigid = rigid.min(list.len());
        intern(&mut list, *n, Subst::new());
    }
    let nodes: Vec<NodeId> = list.iter().map(|x| x.0).collect();
    let edges = out
        .into_iter()
        .map(|(from, to, node, span, direct)| Edge {
            from,
            to,
            node,
            span,
            site: if direct { Site::Call } else { Site::Hidden },
        })
        .collect();
    Some((nodes, edges))
}

/// Thành phần liên thông mạnh (Kosaraju, không đệ quy): đỉnh → số thành phần.
fn components<K: Ord + Copy>(adj: &BTreeMap<K, BTreeSet<K>>) -> BTreeMap<K, usize> {
    let mut rev: BTreeMap<K, Vec<K>> = BTreeMap::new();
    let mut all: BTreeSet<K> = BTreeSet::new();
    for (a, bs) in adj {
        all.insert(*a);
        for b in bs {
            all.insert(*b);
            rev.entry(*b).or_default().push(*a);
        }
    }
    let next = |n: K| adj.get(&n).into_iter().flatten().copied();
    let mut order = Vec::new();
    let mut seen = BTreeSet::new();
    for &root in &all {
        if !seen.insert(root) {
            continue;
        }
        let mut stack = vec![(root, next(root).collect::<Vec<_>>())];
        while let Some((n, rest)) = stack.last_mut() {
            if let Some(m) = rest.pop() {
                if seen.insert(m) {
                    stack.push((m, next(m).collect()));
                }
            } else {
                order.push(*n);
                stack.pop();
            }
        }
    }
    let mut comp = BTreeMap::new();
    for (id, &root) in order.iter().rev().enumerate() {
        let mut stack = vec![root];
        while let Some(n) = stack.pop() {
            if comp.contains_key(&n) {
                continue;
            }
            comp.insert(n, id);
            stack.extend(rev.get(&n).into_iter().flatten().copied());
        }
    }
    comp
}

// ---------------------------------------------------------------- giá trị ký hiệu

/// `Σ hệ số · ẩn + k`.
#[derive(Clone, Debug, Default)]
struct Lin {
    t: BTreeMap<u32, i128>,
    k: i128,
}

impl Lin {
    fn num(k: i128) -> Lin {
        Lin {
            t: BTreeMap::new(),
            k,
        }
    }

    fn var(v: u32) -> Lin {
        Lin {
            t: BTreeMap::from([(v, 1)]),
            k: 0,
        }
    }

    /// `self + c · o`; `None` khi tràn `i128`.
    fn add(&self, o: &Lin, c: i128) -> Option<Lin> {
        let mut out = self.clone();
        out.k = out.k.checked_add(o.k.checked_mul(c)?)?;
        for (v, a) in &o.t {
            let e = out.t.entry(*v).or_insert(0);
            *e = e.checked_add(a.checked_mul(c)?)?;
            if *e == 0 {
                out.t.remove(v);
            }
        }
        Some(out)
    }

    fn constant(&self) -> Option<i128> {
        self.t.is_empty().then_some(self.k)
    }
}

#[derive(Clone, Debug)]
enum Cond {
    True,
    /// `≤ 0`
    Le(Lin),
    /// `= 0`
    Eq(Lin),
    Not(Box<Cond>),
    And(Vec<Cond>),
    Or(Vec<Cond>),
    /// không biết: không bao giờ được dùng làm bằng chứng
    Unknown,
}

fn no(c: Cond) -> Cond {
    Cond::Not(Box::new(c))
}

fn le(a: &Lin, b: &Lin) -> Cond {
    a.add(b, -1).map_or(Cond::Unknown, Cond::Le)
}

fn lt(a: &Lin, b: &Lin) -> Cond {
    a.add(b, -1)
        .and_then(|d| d.add(&Lin::num(1), 1))
        .map_or(Cond::Unknown, Cond::Le)
}

fn eq(a: &Lin, b: &Lin) -> Cond {
    a.add(b, -1).map_or(Cond::Unknown, Cond::Eq)
}

#[derive(Clone, Debug)]
enum Val {
    Int(Lin),
    Bool(Cond),
    /// độ dài của mảng hay lát (hoặc tham chiếu tới nó)
    Seq(Lin),
    /// kết quả phép có kiểm: (giá trị, điều kiện KHÔNG tràn)
    Checked(Lin, Cond),
    Other,
}

#[derive(Clone)]
struct State {
    env: BTreeMap<Local, Val>,
    path: Vec<Cond>,
    /// số điều kiện đầu của `path` đã biết là không mâu thuẫn nhau
    checked: usize,
}

fn range(ty: IntTy) -> (Option<i128>, Option<i128>) {
    match ty {
        IntTy::I8 => (Some(i8::MIN.into()), Some(i8::MAX.into())),
        IntTy::I16 => (Some(i16::MIN.into()), Some(i16::MAX.into())),
        IntTy::I32 => (Some(i32::MIN.into()), Some(i32::MAX.into())),
        IntTy::I64 | IntTy::Isize => (Some(i64::MIN.into()), Some(i64::MAX.into())),
        IntTy::I128 => (None, None),
        IntTy::U8 => (Some(0), Some(u8::MAX.into())),
        IntTy::U16 => (Some(0), Some(u16::MAX.into())),
        IntTy::U32 => (Some(0), Some(u32::MAX.into())),
        IntTy::U64 | IntTy::Usize => (Some(0), Some(u64::MAX.into())),
        IntTy::U128 => (Some(0), None),
    }
}

fn signed(ty: IntTy) -> bool {
    range(ty).0 != Some(0)
}

fn constant(bits: u128, ty: IntTy) -> Option<i128> {
    if !signed(ty) {
        return i128::try_from(bits).ok();
    }
    let width: u32 = match ty {
        IntTy::I8 => 8,
        IntTy::I16 => 16,
        IntTy::I32 => 32,
        IntTy::I64 | IntTy::Isize => 64,
        _ => 128,
    };
    let shift = 128 - width;
    Some((i128::from_ne_bytes(bits.to_ne_bytes()) << shift) >> shift)
}

fn in_range(l: &Lin, ty: IntTy) -> Cond {
    let (lo, hi) = range(ty);
    let mut v = Vec::new();
    if let Some(lo) = lo {
        v.push(le(&Lin::num(lo), l));
    } else {
        // `i128`: giá trị toán học của phép cộng có thể vượt kiểu
        v.push(Cond::Unknown);
    }
    v.push(hi.map_or(Cond::Unknown, |hi| le(l, &Lin::num(hi))));
    Cond::And(v)
}

fn type_of(b: &Body, p: &Place) -> Option<Ty> {
    let mut ty = b.locals.get(p.local.index())?.ty.clone();
    for e in &p.projection {
        ty = match (e, ty) {
            (PlaceElem::Deref, Ty::Ref(_, x)) => *x,
            (PlaceElem::Field(_, f), _) => f.clone(),
            (PlaceElem::Index(_), Ty::Array(x, _) | Ty::Slice(x)) => *x,
            (PlaceElem::Subslice { .. }, Ty::Array(x, _) | Ty::Slice(x)) => Ty::Slice(x),
            (PlaceElem::Downcast(_), t) => t,
            _ => return None,
        };
    }
    Some(ty)
}

/// Ẩn và miền của chúng.
#[derive(Default)]
struct Syms {
    bounds: Vec<(Option<i128>, Option<i128>)>,
}

impl Syms {
    fn new_in(&mut self, lo: Option<i128>, hi: Option<i128>) -> Lin {
        self.bounds.push((lo, hi));
        Lin::var(u32::try_from(self.bounds.len() - 1).unwrap_or(u32::MAX))
    }

    fn fresh(&mut self, ty: Option<&Ty>) -> Val {
        match ty {
            Some(Ty::Int(i)) => {
                let (lo, hi) = range(*i);
                Val::Int(self.new_in(lo, hi))
            }
            Some(Ty::Bool) => {
                let s = self.new_in(Some(0), Some(1));
                Val::Bool(eq(&s, &Lin::num(1)))
            }
            Some(Ty::Array(_, n)) => Val::Seq(Lin::num(i128::from(*n))),
            Some(Ty::Slice(_)) => Val::Seq(self.new_in(Some(0), Some(u64::MAX.into()))),
            Some(Ty::Ref(_, x)) if matches!(**x, Ty::Slice(_) | Ty::Array(..)) => {
                self.fresh(Some(x))
            }
            _ => Val::Other,
        }
    }
}

// ---------------------------------------------------------------- một thân

fn name_of(p: &gt_ast::Path) -> Option<&str> {
    match p.segments.as_slice() {
        [seg] => match &seg.kind {
            gt_ast::SegmentKind::Name(n) => Some(n),
            gt_ast::SegmentKind::SelfValue => Some("self"),
            gt_ast::SegmentKind::SelfType => None,
        },
        _ => None,
    }
}

struct Measure<'a> {
    expr: &'a Expr,
    /// tên tham số → local
    params: BTreeMap<&'a str, Local>,
}

struct Call {
    to: NodeId,
    node: NodeId,
    span: (u32, u32),
    strict: bool,
}

struct Walk<'a> {
    b: &'a Body,
    t: &'a TypesOutput,
    info: &'a ProgInfo,
    bodies: &'a BTreeMap<NodeId, &'a Body>,
    measures: &'a BTreeMap<NodeId, Measure<'a>>,
    /// giá trị các `□`/`■` số, do bộ tính hằng của MIR cho
    values: &'a BTreeMap<NodeId, Const>,
    /// (chỗ gọi, hàm được gọi) nằm trong một nhóm đệ quy
    inside: &'a BTreeSet<(NodeId, NodeId)>,
    syms: Syms,
    /// biến bị mượn `&!` trực tiếp: mỗi lần đọc là một ẩn mới
    volatile: BTreeSet<Local>,
    /// đầu vòng → các khối của vòng
    loops: BTreeMap<usize, BTreeSet<usize>>,
    /// khối → thứ tự tô-pô theo cạnh tiến
    order: Vec<usize>,
    /// độ đo của chính hàm, theo giá trị lúc vào
    own: Lin,
    /// Giá trị số (hay độ dài) của các tham số lúc vào.
    entry: Vec<Lin>,
    steps: u32,
    /// phần còn lại của `WORK`
    work: Cell<u64>,
    /// biến được dò bất biến vòng lặp (rỗng: không dò, mỗi vòng chỉ đi một lần)
    focus: &'a BTreeSet<Local>,
    /// bất biến còn đứng ở lần dò trước của cùng một lối vào vòng: lần sau chỉ dò lại chúng, nên vòng lồng không nhân số lượt
    warm: BTreeMap<Vec<(usize, usize)>, BTreeSet<CandKey>>,
    /// lối vào hiện tại: (đầu vòng, thứ tự trạng thái) của mọi vòng đang bao
    ctx: Vec<(usize, usize)>,
    calls: Vec<Call>,
    failed: Vec<Unconfirmed>,
}

/// Đầu vòng → các khối của vòng.
type Loops = BTreeMap<usize, BTreeSet<usize>>;

/// Các vòng lặp theo cạnh lùi của phép duyệt sâu; `None` khi đồ thị không rút gọn được.
fn natural_loops(b: &Body) -> Option<(Loops, Vec<usize>)> {
    let succ: Vec<Vec<usize>> = b
        .blocks
        .iter()
        .map(|x| {
            x.terminator.as_ref().map_or_else(Vec::new, |t| {
                t.kind.successors().iter().map(|s| s.index()).collect()
            })
        })
        .collect();
    let n = succ.len();
    let mut color = vec![0u8; n];
    let mut latches: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut post = Vec::new();
    let mut stack = vec![(0usize, 0usize)];
    *color.get_mut(0)? = 1;
    while let Some((x, i)) = stack.pop() {
        if let Some(&y) = succ.get(x)?.get(i) {
            stack.push((x, i + 1));
            match *color.get(y)? {
                0 => {
                    color[y] = 1;
                    stack.push((y, 0));
                }
                1 => latches.entry(y).or_default().push(x),
                _ => {}
            }
        } else {
            color[x] = 2;
            post.push(x);
        }
    }
    let mut order = vec![0; n];
    for (i, &x) in post.iter().rev().enumerate() {
        order[x] = i;
    }
    let mut out = BTreeMap::new();
    for (head, ls) in latches {
        let mut body = BTreeSet::from([head]);
        let mut work = ls;
        while let Some(x) = work.pop() {
            if body.insert(x) {
                work.extend((0..n).filter(|&p| color[p] != 0 && succ[p].contains(&x)));
            }
        }
        // khối vào hàm nằm trong vòng mà không phải đầu vòng: vòng có hai lối vào
        if head != 0 && body.contains(&0) {
            return None;
        }
        out.insert(head, body);
    }
    Some((out, order))
}

impl Walk<'_> {
    fn local_ty(&self, l: Local) -> Option<&Ty> {
        self.b.locals.get(l.index()).map(|d| &d.ty)
    }

    fn read_local(&mut self, s: &mut State, l: Local) -> Val {
        let ty = self.local_ty(l).cloned();
        if self.volatile.contains(&l) {
            return self.syms.fresh(ty.as_ref());
        }
        if let Some(v) = s.env.get(&l) {
            return v.clone();
        }
        let v = self.syms.fresh(ty.as_ref());
        s.env.insert(l, v.clone());
        v
    }

    fn read(&mut self, s: &mut State, p: &Place) -> Val {
        let fin = type_of(self.b, p);
        let mut cur = self.read_local(s, p.local);
        for (i, e) in p.projection.iter().enumerate() {
            let ty = type_of(
                self.b,
                &Place {
                    local: p.local,
                    projection: p.projection[..=i].to_vec(),
                },
            );
            cur = match (e, cur) {
                // tham chiếu tới mảng/lát giữ độ dài: lát không đổi được độ dài qua phần tử
                (PlaceElem::Deref, Val::Seq(n)) => Val::Seq(n),
                (PlaceElem::Field(0, _), Val::Checked(v, _)) => Val::Int(v),
                (PlaceElem::Field(1, _), Val::Checked(_, ok)) => Val::Bool(no(ok)),
                (PlaceElem::Subslice { from, to }, Val::Seq(n)) => {
                    let from = self.read_local(s, *from);
                    let end = match to {
                        Some(to) => self.read_local(s, *to),
                        None => Val::Int(n),
                    };
                    match (from, end) {
                        (Val::Int(a), Val::Int(z)) => z
                            .add(&a, -1)
                            .map_or_else(|| self.syms.fresh(ty.as_ref()), Val::Seq),
                        _ => self.syms.fresh(ty.as_ref()),
                    }
                }
                _ => self.syms.fresh(ty.as_ref()),
            };
        }
        match (&fin, cur) {
            (Some(Ty::Array(_, n)), _) => Val::Seq(Lin::num(i128::from(*n))),
            (_, v) => v,
        }
    }

    fn operand(&mut self, s: &mut State, o: &Operand) -> Val {
        match o {
            Operand::Copy(p) | Operand::Move(p) => self.read(s, p),
            Operand::Const(Const::Int { bits, ty }) => match constant(*bits, *ty) {
                Some(k) => Val::Int(Lin::num(k)),
                None => self.syms.fresh(Some(&Ty::Int(*ty))),
            },
            Operand::Const(Const::Bool(b)) => {
                Val::Bool(if *b { Cond::True } else { no(Cond::True) })
            }
            Operand::Const(Const::Item { node, ty }) => match self.values.get(node) {
                Some(v @ (Const::Int { .. } | Const::Bool(_))) => {
                    let v = Operand::Const(v.clone());
                    self.operand(s, &v)
                }
                _ => self.syms.fresh(Some(ty)),
            },
            Operand::Const(_) => Val::Other,
        }
    }

    fn op_ty(&self, o: &Operand) -> Option<Ty> {
        match o {
            Operand::Copy(p) | Operand::Move(p) => type_of(self.b, p),
            Operand::Const(Const::Int { ty, .. }) => Some(Ty::Int(*ty)),
            Operand::Const(Const::Item { ty, .. }) => Some(ty.clone()),
            Operand::Const(_) => None,
        }
    }

    /// Giá trị toán học của `a op b`, kèm các điều kiện đi theo ẩn mới (thương, số dư).
    fn exact(&mut self, s: &mut State, op: BinOp, a: &Lin, b: &Lin, ty: IntTy) -> Option<Lin> {
        use BinOp as O;
        match op {
            O::Add | O::AddWrap | O::AddSat => a.add(b, 1),
            O::Sub | O::SubWrap | O::SubSat => a.add(b, -1),
            O::Mul | O::MulWrap | O::MulSat => {
                if let Some(c) = b.constant() {
                    Lin::num(0).add(a, c)
                } else {
                    Lin::num(0).add(b, a.constant()?)
                }
            }
            // chia cắt về 0: `a = b·q + r`, `|r| < |b|`, `r` cùng dấu với `a`. Phép chia cho 0 đã dừng chương trình trước đó.
            O::Div | O::Rem => {
                let (lo, hi) = range(ty);
                let q = self.syms.new_in(lo, hi);
                let r = self.syms.new_in(lo, hi);
                let zero = Lin::num(0);
                // số chia âm thì không nói gì
                if !signed(ty) || self.prove(s, &le(&Lin::num(1), b)) {
                    if let Some(c) = b.constant() {
                        s.path.push(eq(a, &Lin::num(0).add(&q, c)?.add(&r, 1)?));
                    }
                    s.path.push(lt(&r, b));
                    s.path.push(lt(&zero.add(b, -1)?, &r));
                    if !signed(ty) || self.prove(s, &le(&zero, a)) {
                        s.path.push(le(&zero, &r));
                        s.path.push(le(&r, a));
                        s.path.push(le(&zero, &q));
                        s.path.push(le(&q, a));
                        // số chia không phải hằng nhưng ≥ 2 thì thương không quá nửa
                        if b.constant().is_none() && self.prove(s, &le(&Lin::num(2), b)) {
                            s.path.push(le(&Lin::num(0).add(&q, 2)?, a));
                        }
                    } else if self.prove(s, &le(a, &zero)) {
                        s.path.push(le(a, &r));
                        s.path.push(le(&r, &zero));
                        s.path.push(le(a, &q));
                        s.path.push(le(&q, &zero));
                    }
                }
                Some(if op == O::Div { q } else { r })
            }
            _ => None,
        }
    }

    fn rvalue(&mut self, s: &mut State, rv: &Rvalue, dest: Option<&Ty>) -> Val {
        use BinOp as O;
        match rv {
            Rvalue::Use(o) => self.operand(s, o),
            Rvalue::UnaryOp(UnOp::Not, o) => match self.operand(s, o) {
                Val::Bool(c) => Val::Bool(no(c)),
                _ => self.syms.fresh(dest),
            },
            Rvalue::BinaryOp(op, x, y) => {
                let (a, b) = (self.operand(s, x), self.operand(s, y));
                let ity = self.op_ty(x);
                match (a, b) {
                    (Val::Int(a), Val::Int(b)) => match op {
                        O::Eq => Val::Bool(eq(&a, &b)),
                        O::Ne => Val::Bool(no(eq(&a, &b))),
                        O::Lt => Val::Bool(lt(&a, &b)),
                        O::Le => Val::Bool(le(&a, &b)),
                        O::Gt => Val::Bool(lt(&b, &a)),
                        O::Ge => Val::Bool(le(&b, &a)),
                        _ => {
                            let Some(Ty::Int(ty)) = ity else {
                                return self.syms.fresh(dest);
                            };
                            let out = self.syms.fresh(dest);
                            let (Some(e), Val::Int(r)) = (self.exact(s, *op, &a, &b, ty), &out)
                            else {
                                return out;
                            };
                            let fits = in_range(&e, ty);
                            // tràn (bọc vòng hay bão hoà) thì không biết gì về kết quả; không thêm `∨` để khỏi tách nhánh
                            if matches!(op, O::Div | O::Rem) || self.prove(s, &fits) {
                                s.path.push(eq(r, &e));
                            } else if *op == O::SubSat && !signed(ty) {
                                if self.prove(s, &le(&a, &b)) {
                                    s.path.push(eq(r, &Lin::num(0)));
                                } else {
                                    s.path.push(le(&e, r));
                                    s.path.push(le(r, &a));
                                }
                            }
                            out
                        }
                    },
                    (Val::Bool(a), Val::Bool(b)) if *op == O::BitAnd => {
                        Val::Bool(Cond::And(vec![a, b]))
                    }
                    _ => self.syms.fresh(dest),
                }
            }
            Rvalue::CheckedBinaryOp(op, x, y) => {
                let (a, b) = (self.operand(s, x), self.operand(s, y));
                let Some(Ty::Int(ty)) = self.op_ty(x) else {
                    return Val::Other;
                };
                let Val::Int(r) = self.syms.fresh(Some(&Ty::Int(ty))) else {
                    return Val::Other;
                };
                let (Val::Int(a), Val::Int(b)) = (a, b) else {
                    return Val::Checked(r, Cond::Unknown);
                };
                match self.exact(s, *op, &a, &b, ty) {
                    Some(e) => {
                        Val::Checked(r.clone(), Cond::And(vec![in_range(&e, ty), eq(&r, &e)]))
                    }
                    None => Val::Checked(r, Cond::Unknown),
                }
            }
            Rvalue::Cast(o, to) => match (self.operand(s, o), to) {
                (Val::Int(a), Ty::Int(ty)) => {
                    let out = self.syms.fresh(dest);
                    if let Val::Int(r) = &out
                        && self.prove(s, &in_range(&a, *ty))
                    {
                        s.path.push(eq(r, &a));
                    }
                    out
                }
                (Val::Seq(n), _) => Val::Seq(n),
                _ => self.syms.fresh(dest),
            },
            Rvalue::CastFits(o, to) => match (self.operand(s, o), to) {
                (Val::Int(a), Ty::Int(ty)) => Val::Bool(in_range(&a, *ty)),
                _ => self.syms.fresh(dest),
            },
            Rvalue::Len(p) | Rvalue::Ref(_, _, p) => match self.read(s, p) {
                Val::Seq(n) if matches!(rv, Rvalue::Len(_)) => Val::Int(n),
                Val::Seq(n) => Val::Seq(n),
                _ => self.syms.fresh(dest),
            },
            Rvalue::Aggregate(gt_mir::AggregateKind::Array(_), os) => {
                Val::Seq(Lin::num(i128::try_from(os.len()).unwrap_or(0)))
            }
            Rvalue::Repeat(_, n) => Val::Seq(Lin::num(i128::from(*n))),
            Rvalue::UnaryOp(..) | Rvalue::Discriminant(_) | Rvalue::Aggregate(..) => {
                self.syms.fresh(dest)
            }
        }
    }

    /// Độ đo của `to` trên các giá trị `args` (đối số thứ i ↔ local i của hàm được gọi).
    fn measure(&mut self, s: &mut State, to: NodeId, args: &[Val]) -> Option<Lin> {
        let m = self.measures.get(&to)?;
        let callee = *self.bodies.get(&to)?;
        self.eval(s, m, callee, m.expr, args)
    }

    fn eval(
        &mut self,
        s: &mut State,
        m: &Measure<'_>,
        callee: &Body,
        e: &Expr,
        args: &[Val],
    ) -> Option<Lin> {
        let arg = |l: Local| args.get(l.index().checked_sub(1)?);
        match &e.kind {
            ExprKind::Lit(Lit {
                kind: gt_ast::LitKind::Int(text),
                negative,
                ..
            }) => {
                let n = i128::try_from(gt_types::int_literal_value(text)?.0).ok()?;
                Some(Lin::num(if *negative { -n } else { n }))
            }
            ExprKind::Path(p) => {
                if let Some(Res::Def(d)) = self.t.resolve.uses.get(&p.id) {
                    let node = self.t.defs().get(d.index())?.node;
                    return match self.values.get(&node)? {
                        Const::Int { bits, ty } => constant(*bits, *ty).map(Lin::num),
                        _ => None,
                    };
                }
                match arg(*m.params.get(name_of(p)?)?)? {
                    Val::Int(l) => Some(l.clone()),
                    _ => None,
                }
            }
            ExprKind::Call { callee: f, args: a } if a.is_empty() => {
                let ExprKind::Field { base, name } = &f.kind else {
                    return None;
                };
                if !matches!(name, gt_ast::FieldName::Named(i) if i.name == "len") {
                    return None;
                }
                let ExprKind::Path(p) = &base.kind else {
                    return None;
                };
                let l = *m.params.get(name_of(p)?)?;
                // chỉ `len` của mảng/lát, không phải phương thức `len` người dùng
                let ty = &callee.locals.get(l.index())?.ty;
                if !matches!(ty, Ty::Ref(_, x) if matches!(**x, Ty::Slice(_) | Ty::Array(..))) {
                    return None;
                }
                match arg(l)? {
                    Val::Seq(n) => Some(n.clone()),
                    _ => None,
                }
            }
            ExprKind::Binary { op, lhs, rhs } => {
                let a = self.eval(s, m, callee, lhs, args)?;
                let b = self.eval(s, m, callee, rhs, args)?;
                match op {
                    BinaryOp::Add => a.add(&b, 1),
                    BinaryOp::Sub => a.add(&b, -1),
                    BinaryOp::Mul => match (a.constant(), b.constant()) {
                        (_, Some(c)) => Lin::num(0).add(&a, c),
                        (Some(c), _) => Lin::num(0).add(&b, c),
                        _ => None,
                    },
                    _ => None,
                }
            }
            ExprKind::Cast { expr, .. } => {
                let a = self.eval(s, m, callee, expr, args)?;
                let Some(Ty::Int(ty)) = self.t.types.get(&e.id) else {
                    return None;
                };
                self.prove(s, &in_range(&a, *ty)).then_some(a)
            }
            _ => None,
        }
    }

    fn prove(&self, s: &State, goal: &Cond) -> bool {
        let mut all = s.path.clone();
        all.push(no(goal.clone()));
        solve::unsat(&all, &self.syms.bounds, &self.work)
    }

    /// `⊳`/`⊲` đã dịch, thế giá trị vào. Phần không dịch được thành `Unknown`.
    fn contract(&self, p: &Prop, vals: &BTreeMap<u32, Val>) -> Cond {
        let term = |x: &Term| self.term(x, vals);
        let cmp = |a: &Term, b: &Term, f: fn(&Lin, &Lin) -> Cond| match (term(a), term(b)) {
            (Some(a), Some(b)) => f(&a, &b),
            _ => Cond::Unknown,
        };
        match p {
            Prop::True => Cond::True,
            Prop::False => no(Cond::True),
            Prop::Le(a, b) => cmp(a, b, le),
            Prop::Lt(a, b) => cmp(a, b, lt),
            Prop::Eq(a, b) => cmp(a, b, eq),
            Prop::Ne(a, b) => match cmp(a, b, eq) {
                Cond::Unknown => Cond::Unknown,
                c => no(c),
            },
            Prop::And(v) => Cond::And(v.iter().map(|x| self.contract(x, vals)).collect()),
            Prop::Or(v) => Cond::Or(v.iter().map(|x| self.contract(x, vals)).collect()),
            Prop::Not(x) => no(self.contract(x, vals)),
            Prop::Atom(v) => match v.checked_sub(BOOL_BASE).and_then(|i| vals.get(&i)) {
                Some(Val::Bool(c)) => c.clone(),
                _ => Cond::Unknown,
            },
            // lượng từ, vị từ hay dạng mới: không dùng làm bằng chứng
            _ => Cond::Unknown,
        }
    }

    fn term(&self, x: &Term, vals: &BTreeMap<u32, Val>) -> Option<Lin> {
        match x {
            Term::Int(v) => v.to_i128().map(Lin::num),
            Term::Var(v) => {
                if let Some(i) = v.checked_sub(LEN_BASE).filter(|i| *i < LEN_BASE) {
                    match vals.get(&i)? {
                        Val::Seq(n) => Some(n.clone()),
                        _ => None,
                    }
                } else {
                    match vals.get(v)? {
                        Val::Int(l) => Some(l.clone()),
                        _ => None,
                    }
                }
            }
            Term::Add(a, b) => self.term(a, vals)?.add(&self.term(b, vals)?, 1),
            Term::Sub(a, b) => self.term(a, vals)?.add(&self.term(b, vals)?, -1),
            Term::Neg(a) => Lin::num(0).add(&self.term(a, vals)?, -1),
            Term::Mul(a, b) => {
                let (a, b) = (self.term(a, vals)?, self.term(b, vals)?);
                match (a.constant(), b.constant()) {
                    (_, Some(c)) => Lin::num(0).add(&a, c),
                    (Some(c), _) => Lin::num(0).add(&b, c),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// `p` được ghi: nơi bị ghi quên giá trị cũ. Ghi qua `Deref` chỉ đụng chỗ đã mượn `&!` (đã là `volatile`).
    fn write(&mut self, s: &mut State, p: &Place, v: Val) {
        if p.projection.is_empty() {
            s.env.insert(p.local, v);
        } else if !p.has_deref() {
            s.env.remove(&p.local);
        }
    }

    fn call(
        &mut self,
        s: &mut State,
        node: NodeId,
        span: (u32, u32),
        callee: &Callee,
        args: &[Operand],
        dest: &Place,
    ) {
        let vals: Vec<Val> = args.iter().map(|a| self.operand(s, a)).collect();
        let targets = match callee {
            Callee::Fn { node, .. } => vec![*node],
            Callee::TraitMethod {
                trait_def, member, ..
            } => trait_targets(self.t, *trait_def, *member),
            // giá trị hàm trong nhóm bị bác ở `unconfirmed` qua cạnh ẩn
            Callee::Value(_) => Vec::new(),
        };
        for to in targets {
            if !self.inside.contains(&(node, to)) {
                continue;
            }
            let Some(next) = self.measure(s, to, &vals) else {
                self.failed.push(Unconfirmed {
                    node,
                    span,
                    why: "không đọc được `↓` của hàm được gọi trên các đối số",
                });
                continue;
            };
            let nonneg = self.prove(s, &le(&Lin::num(0), &next));
            let strict = self.prove(s, &lt(&next, &self.own.clone()));
            if nonneg && (strict || self.prove(s, &le(&next, &self.own.clone()))) {
                self.calls.push(Call {
                    to,
                    node,
                    span,
                    strict,
                });
            } else {
                self.failed.push(Unconfirmed {
                    node,
                    span,
                    why: "không chứng minh được `↓` của hàm được gọi vừa ≥ 0 vừa không lớn hơn lúc vào",
                });
            }
        }
        let ty = type_of(self.b, dest);
        let mut out = self.syms.fresh(ty.as_ref());
        if let Callee::Fn { node: f, .. } = callee {
            let prelude_len = self.t.file_name(*f) == "<prelude>"
                && self
                    .info
                    .keys
                    .get(f)
                    .is_some_and(|k| k.starts_with("$prelude::[") && k.ends_with("]::len"));
            if let (true, [Val::Seq(n)]) = (prelude_len, vals.as_slice()) {
                out = Val::Int(n.clone());
            }
            if let Some(cps) = self.info.post.get(f) {
                let callee_body = self.bodies.get(f).copied();
                for cp in cps {
                    let Some(p) = &cp.prop else { continue };
                    let mut map = BTreeMap::new();
                    for (i, v) in vals.iter().enumerate() {
                        let i = i + 1;
                        // tham số `μ` có thể đã đổi trong hàm được gọi: không thế
                        let fixed = callee_body
                            .and_then(|b| b.locals.get(i))
                            .is_some_and(|d| !d.mutable);
                        if fixed {
                            map.insert(u32::try_from(i).unwrap_or(0), v.clone());
                        }
                    }
                    map.insert(u32::try_from(cp.arg_count).unwrap_or(0), out.clone());
                    let c = self.contract(p, &map);
                    s.path.push(c);
                }
            }
        }
        self.write(s, dest, out);
    }

    /// Chạy một khối từ trạng thái `s`; trả các khối kế tiếp còn tới được.
    fn block(&mut self, x: usize, mut s: State) -> Vec<(usize, State)> {
        let Some(bb) = self.b.blocks.get(x) else {
            return Vec::new();
        };
        for st in &bb.statements {
            match &st.kind {
                StatementKind::Assign(dst, rv) => {
                    let ty = type_of(self.b, dst);
                    let v = self.rvalue(&mut s, rv, ty.as_ref());
                    self.write(&mut s, dst, v);
                }
                StatementKind::Wipe(p) => {
                    self.write(&mut s, p, Val::Other);
                    s.env.remove(&p.local);
                }
                StatementKind::StorageLive(l) => {
                    s.env.remove(l);
                }
                StatementKind::FakeRead(..)
                | StatementKind::StorageDead(_)
                | StatementKind::Nop => {}
            }
        }
        let Some(term) = &bb.terminator else {
            return Vec::new();
        };
        let nexts: Vec<(usize, State)> = match &term.kind {
            TerminatorKind::Goto(n) => vec![(n.index(), s)],
            TerminatorKind::Drop { target, .. } => vec![(target.index(), s)],
            TerminatorKind::Return | TerminatorKind::Unreachable => return Vec::new(),
            TerminatorKind::Assert {
                cond,
                expected,
                target,
                ..
            } => {
                if let Val::Bool(c) = self.operand(&mut s, cond) {
                    s.path.push(if *expected { c } else { no(c) });
                }
                vec![(target.index(), s)]
            }
            TerminatorKind::Call {
                callee,
                args,
                dest,
                target,
                ..
            } => {
                let at = (term.source.span.start, term.source.span.end);
                self.call(&mut s, term.source.node, at, callee, args, dest);
                match target {
                    Some(n) => vec![(n.index(), s)],
                    None => return Vec::new(),
                }
            }
            TerminatorKind::SwitchInt {
                discr,
                targets,
                otherwise,
            } => {
                let v = self.operand(&mut s, discr);
                let ty = self.op_ty(discr);
                let mut rest = s.clone();
                let mut out = Vec::new();
                for (value, to) in targets {
                    let c = match (&v, &ty) {
                        (Val::Bool(c), _) if *value == 0 => no(c.clone()),
                        (Val::Bool(c), _) => c.clone(),
                        (Val::Int(l), Some(Ty::Int(i))) => {
                            constant(*value, *i).map_or(Cond::Unknown, |k| eq(l, &Lin::num(k)))
                        }
                        _ => Cond::Unknown,
                    };
                    let mut taken = s.clone();
                    rest.path.push(match c {
                        Cond::Unknown => Cond::Unknown,
                        ref c => no(c.clone()),
                    });
                    taken.path.push(c);
                    out.push((to.index(), taken));
                }
                out.push((otherwise.index(), rest));
                out
            }
        };
        nexts
            .into_iter()
            // đường chắc chắn không tới được thì không cần kiểm
            .filter_map(|(to, mut s)| self.reachable(&mut s).then_some((to, s)))
            .collect()
    }

    /// Đường còn có thể đi tới không. Phần đã kiểm không mâu thuẫn, nên chỉ cần xét các điều kiện mới cùng mọi điều kiện dính
    /// ẩn với chúng: phần không chung ẩn nào không thể góp vào mâu thuẫn.
    fn reachable(&self, s: &mut State) -> bool {
        let from = s.checked.min(s.path.len());
        if from == s.path.len() {
            return true;
        }
        let dead = solve::unsat(&linked(&s.path, from), &self.syms.bounds, &self.work);
        s.checked = s.path.len();
        !dead
    }

    /// Gộp các trạng thái cùng tới một khối: giữ giả thiết chung; biến khác nhau thành ẩn mới, kèm cận nào mọi đường đều chứng minh được.
    fn join(&mut self, mut states: Vec<State>) -> State {
        let Some(mut out) = states.pop() else {
            return State {
                env: BTreeMap::new(),
                path: Vec::new(),
                checked: 0,
            };
        };
        if states.is_empty() {
            return out;
        }
        let text: Vec<BTreeSet<String>> = states
            .iter()
            .map(|s| s.path.iter().map(|c| format!("{c:?}")).collect())
            .collect();
        let first = out.clone();
        out.path
            .retain(|c| text.iter().all(|t| t.contains(&format!("{c:?}"))));
        out.checked = 0;
        states.push(first);
        let keys: Vec<Local> = states[0].env.keys().copied().collect();
        for l in keys {
            let values: Vec<Option<String>> = states
                .iter()
                .map(|s| s.env.get(&l).map(|v| format!("{v:?}")))
                .collect();
            if values.windows(2).all(|w| w[0] == w[1]) {
                continue;
            }
            out.env.remove(&l);
            let all: Option<Vec<Lin>> = states
                .iter()
                .map(|s| match s.env.get(&l) {
                    Some(Val::Int(x) | Val::Seq(x)) => Some(x.clone()),
                    _ => None,
                })
                .collect();
            let Some(all) = all else { continue };
            let ty = self.local_ty(l).cloned();
            let (Val::Int(new) | Val::Seq(new)) = self.syms.fresh(ty.as_ref()) else {
                continue;
            };
            // cận ứng viên: từng giá trị, và từng giá trị ± 1
            let mut seen = BTreeSet::new();
            let mut capped = false;
            for c in &all {
                if !seen.insert(format!("{c:?}")) || seen.len() > 4 {
                    continue;
                }
                if states
                    .iter()
                    .zip(&all)
                    .all(|(s, v)| self.prove(s, &le(v, c)))
                {
                    out.path.push(le(&new, c));
                    capped = true;
                }
                if states
                    .iter()
                    .zip(&all)
                    .all(|(s, v)| self.prove(s, &le(c, v)))
                {
                    out.path.push(le(c, &new));
                }
            }
            // các giá trị khác nhau có thể không so được với nhau (`n - 1`, `n / 2`, `0`): thử thêm tham số lúc vào làm cận
            // chỉ khi chưa có cận trên nào
            let entry = if capped {
                Vec::new()
            } else {
                self.entry.clone()
            };
            for p in entry {
                for c in p.add(&Lin::num(1), -1).into_iter().chain([p.clone()]) {
                    if states
                        .iter()
                        .zip(&all)
                        .all(|(s, v)| self.prove(s, &le(v, &c)))
                    {
                        out.path.push(le(&new, &c));
                        break;
                    }
                }
            }
            let v = if matches!(states[0].env.get(&l), Some(Val::Seq(_))) {
                Val::Seq(new)
            } else {
                Val::Int(new)
            };
            out.env.insert(l, v);
        }
        out.env
            .retain(|l, _| states.iter().all(|s| s.env.contains_key(l)));
        out
    }

    /// Chạy một vùng (cả thân, hay thân vòng `head`) từ `start`, theo thứ tự tô-pô của cạnh tiến. Trả (trạng thái quay lại `head`,
    /// các lối ra khỏi vùng).
    fn region(
        &mut self,
        head: Option<usize>,
        start: usize,
        s: State,
    ) -> (Vec<State>, Vec<(usize, State)>) {
        let mut back = Vec::new();
        let mut exits = Vec::new();
        let mut pending: BTreeMap<usize, (usize, Vec<State>)> = BTreeMap::new();
        pending.insert(
            self.order.get(start).copied().unwrap_or(0),
            (start, vec![s]),
        );
        while let Some((_, (x, mut states))) = pending.pop_first() {
            let inner = Some(x) != head && self.loops.contains_key(&x);
            let limit = if inner { LOOP_STATES } else { STATES };
            if states.len() > limit {
                states = vec![self.join(states)];
            }
            for (nth, s) in states.into_iter().enumerate() {
                if self.steps == 0 || self.work.get() == 0 {
                    self.steps = 0;
                    return (back, exits);
                }
                self.steps -= 1;
                let next = if inner {
                    self.ctx.push((x, nth));
                    let next = self.enter_loop(x, s);
                    self.ctx.pop();
                    next
                } else {
                    self.block(x, s)
                };
                for (y, st) in next {
                    if Some(y) == head {
                        back.push(st);
                    } else if head
                        .is_some_and(|h| self.loops.get(&h).is_none_or(|l| !l.contains(&y)))
                    {
                        exits.push((y, st));
                    } else {
                        pending
                            .entry(self.order.get(y).copied().unwrap_or(0))
                            .or_insert_with(|| (y, Vec::new()))
                            .1
                            .push(st);
                    }
                }
            }
        }
        (back, exits)
    }

    /// Vòng tại `head`: trả các lối ra khỏi vòng.
    fn enter_loop(&mut self, head: usize, mut entry: State) -> Vec<(usize, State)> {
        let Some(body) = self.loops.get(&head).cloned() else {
            return Vec::new();
        };
        let mut written = BTreeSet::new();
        for &i in &body {
            let Some(bb) = self.b.blocks.get(i) else {
                continue;
            };
            for st in &bb.statements {
                match &st.kind {
                    StatementKind::Assign(p, _) | StatementKind::Wipe(p) if !p.has_deref() => {
                        written.insert(p.local);
                    }
                    _ => {}
                }
            }
            if let Some(TerminatorKind::Call { dest, .. }) = bb.terminator.as_ref().map(|t| &t.kind)
                && !dest.has_deref()
            {
                written.insert(dest.local);
            }
        }
        // ứng viên bất biến: so biến số bị ghi với giá trị lúc vào vòng, với các biến khác, và với tham số
        let ints: Vec<Local> = written
            .iter()
            .copied()
            .filter(|l| matches!(self.local_ty(*l), Some(Ty::Int(_))) && !self.volatile.contains(l))
            .filter(|l| entry.env.contains_key(l) && self.focus.contains(l))
            .collect();
        let bounds: Vec<Local> = (1..self.b.locals.len())
            .map(|i| Local(u32::try_from(i).unwrap_or(0)))
            .filter(|l| !written.contains(l) && !self.volatile.contains(l))
            .filter(|l| entry.env.contains_key(l) && self.focus.contains(l))
            .collect();
        let mut cands: Vec<(Local, Bound, bool)> = Vec::new();
        for &v in &ints {
            if let Some(Val::Int(at)) = entry.env.get(&v) {
                cands.push((v, Bound::Value(at.clone(), v), true));
                cands.push((v, Bound::Value(at.clone(), v), false));
            }
            for &w in ints.iter().filter(|w| **w != v) {
                cands.push((v, Bound::Local(w), true));
            }
            for &w in &bounds {
                match entry.env.get(&w) {
                    Some(Val::Int(l) | Val::Seq(l)) if !l.t.is_empty() => {
                        cands.push((v, Bound::Value(l.clone(), w), true));
                        cands.push((v, Bound::Value(l.clone(), w), false));
                    }
                    _ => {}
                }
            }
        }
        cands.truncate(64);
        if let Some(kept) = self.warm.get(&self.ctx) {
            cands.retain(|c| kept.contains(&cand_key(c)));
        }
        cands.retain(|c| {
            let goal = candidate(c, &entry);
            self.prove(&entry, &goal)
        });
        for l in &written {
            entry.env.remove(l);
        }
        // ẩn mới cho mọi biến bị ghi, dùng chung giữa giả định và chương trình
        for &l in &ints {
            self.read_local(&mut entry, l);
        }
        loop {
            let mut s = entry.clone();
            s.path.extend(cands.iter().map(|c| candidate(c, &entry)));
            let (calls, failed) = (self.calls.len(), self.failed.len());
            let (back, exits) = self.region(Some(head), head, s);
            if self.steps == 0 {
                return Vec::new();
            }
            let before = cands.len();
            cands.retain(|c| {
                back.iter().all(|st| {
                    let goal = candidate(c, st);
                    self.prove(st, &goal)
                })
            });
            if cands.len() == before {
                self.warm
                    .insert(self.ctx.clone(), cands.iter().map(cand_key).collect());
                return exits;
            }
            // vòng thử này dùng bất biến sai: bỏ kết quả của nó
            self.calls.truncate(calls);
            self.failed.truncate(failed);
        }
    }
}

#[derive(Clone)]
enum Bound {
    /// giá trị lúc vào vòng của biến đi kèm
    Value(Lin, Local),
    Local(Local),
}

type CandKey = (Local, Local, bool, bool);

fn cand_key((v, b, below): &(Local, Bound, bool)) -> CandKey {
    match b {
        Bound::Value(_, w) => (*v, *w, true, *below),
        Bound::Local(w) => (*v, *w, false, *below),
    }
}

/// `v ≤ cận` (hay `v ≥ cận`) trong trạng thái `s`.
fn candidate((v, b, below): &(Local, Bound, bool), s: &State) -> Cond {
    let get = |l: &Local| match s.env.get(l) {
        Some(Val::Int(x)) => Some(x.clone()),
        _ => None,
    };
    let bound = match b {
        Bound::Value(x, _) => Some(x.clone()),
        Bound::Local(w) => get(w),
    };
    match (get(v), bound) {
        (Some(a), Some(b)) if *below => le(&a, &b),
        (Some(a), Some(b)) => le(&b, &a),
        _ => Cond::Unknown,
    }
}

// ---------------------------------------------------------------- cả chương trình

fn fns_of<'a>(items: &'a [Item], out: &mut BTreeMap<NodeId, &'a gt_ast::FnItem>) {
    for it in items {
        match &it.kind {
            ItemKind::Fn(f) => {
                out.insert(it.id, f);
            }
            ItemKind::Impl(i) => {
                for m in &i.members {
                    out.insert(m.id, &m.func);
                }
            }
            ItemKind::Trait(t) => {
                for m in &t.members {
                    if let Some(f) = &m.default {
                        out.insert(m.id, f);
                    }
                }
            }
            ItemKind::Mod(m) => fns_of(&m.items, out),
            _ => {}
        }
    }
}

/// Mọi lời gọi trong một nhóm đệ quy mà bộ soát không xác nhận được. Chương trình không đệ quy ⇒ rỗng.
#[must_use]
pub fn unconfirmed(t: &TypesOutput, m: &MirOutput, info: &ProgInfo) -> Vec<Unconfirmed> {
    let bodies: BTreeMap<NodeId, &Body> = m
        .bodies
        .iter()
        .filter(|b| b.kind == BodyKind::Fn)
        .map(|b| (b.node, b))
        .collect();
    let values = gt_mir::const_values(m, t);
    let may_diverge = |n: NodeId| {
        t.db.sig_by_node(n)
            .is_some_and(|s| s.effects.iter().any(|e| e == "div"))
    };
    let typed = instances(t, m, true);
    let Some((nodes, all)) = typed.or_else(|| instances(t, m, false)) else {
        let Some(first) = m.bodies.first() else {
            return Vec::new();
        };
        return vec![Unconfirmed {
            node: first.node,
            span: (0, 0),
            why: "đồ thị gọi quá lớn để soát",
        }];
    };
    let div = |i: usize| may_diverge(nodes[i]);
    let mut adj: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for e in &all {
        if !div(e.from) && !div(e.to) {
            adj.entry(e.from).or_default().insert(e.to);
        }
    }
    let comp = components(&adj);
    let cyclic: Vec<&Edge> = all
        .iter()
        .filter(|e| !div(e.from) && !div(e.to))
        .filter(|e| comp.get(&e.from) == comp.get(&e.to))
        .collect();
    let mut out = Vec::new();
    if cyclic.is_empty() {
        return out;
    }
    let mut asts = BTreeMap::new();
    for p in &t.resolve.programs {
        fns_of(&p.items, &mut asts);
    }
    // `from`/`to` luôn là chỉ số hợp lệ trong `nodes`
    let at = |i: usize| nodes[i];
    let members: BTreeSet<NodeId> = cyclic.iter().flat_map(|e| [at(e.from), at(e.to)]).collect();
    let recursive: BTreeSet<(NodeId, NodeId)> = cyclic.iter().map(|e| (e.node, at(e.to))).collect();
    let mut measures = BTreeMap::new();
    for n in &members {
        let (Some(f), Some(b)) = (asts.get(n), bodies.get(n)) else {
            continue;
        };
        let Some(c) = f
            .sig
            .contracts
            .iter()
            .find(|c| c.kind == gt_ast::ContractKind::Variant)
        else {
            continue;
        };
        let params = (1..=b.arg_count)
            .filter_map(|i| match &b.locals.get(i)?.kind {
                LocalKind::Arg(Some(name)) => Some((name.as_str(), Local(u32::try_from(i).ok()?))),
                _ => None,
            })
            .collect();
        measures.insert(
            *n,
            Measure {
                expr: &c.expr,
                params,
            },
        );
    }
    for e in &cyclic {
        if matches!(e.site, Site::Hidden) {
            out.push(Unconfirmed {
                node: e.node,
                span: e.span,
                why: "lời gọi ẩn (giá trị hàm, `drop` ngầm hay hợp đồng) nằm trong nhóm đệ quy",
            });
        }
    }
    // cạnh chỉ `≤`: (từ, tới, chỗ gọi)
    let mut weak: Vec<(NodeId, NodeId, NodeId, (u32, u32))> = Vec::new();
    for &f in &members {
        let sites: Vec<&&Edge> = cyclic
            .iter()
            .filter(|e| at(e.from) == f && matches!(e.site, Site::Call))
            .collect();
        if sites.is_empty() {
            continue;
        }
        let mut refuse = |why: &'static str| {
            out.extend(sites.iter().map(|e| Unconfirmed {
                node: e.node,
                span: e.span,
                why,
            }));
        };
        let (Some(b), Some(_)) = (bodies.get(&f).copied(), measures.get(&f)) else {
            refuse("hàm gọi không có `↓` đọc được");
            continue;
        };
        let Some((loops, order)) = natural_loops(b) else {
            refuse("đồ thị khối không rút gọn được");
            continue;
        };
        let volatile: BTreeSet<Local> = b
            .blocks
            .iter()
            .flat_map(|bb| &bb.statements)
            .filter_map(|st| match &st.kind {
                StatementKind::Assign(_, Rvalue::Ref(_, BorrowKind::Unique, p))
                    if !p.has_deref() =>
                {
                    Some(p.local)
                }
                _ => None,
            })
            .collect();
        let walk =
            |focus: &BTreeSet<Local>| -> Result<(Vec<Unconfirmed>, Vec<Call>), &'static str> {
                let mut w = Walk {
                    b,
                    t,
                    info,
                    bodies: &bodies,
                    measures: &measures,
                    values: &values,
                    inside: &recursive,
                    syms: Syms::default(),
                    volatile: volatile.clone(),
                    loops: loops.clone(),
                    order: order.clone(),
                    own: Lin::num(0),
                    entry: Vec::new(),
                    steps: STEPS,
                    work: Cell::new(WORK),
                    focus,
                    warm: BTreeMap::new(),
                    ctx: Vec::new(),
                    calls: Vec::new(),
                    failed: Vec::new(),
                };
                let mut s = State {
                    env: BTreeMap::new(),
                    path: Vec::new(),
                    checked: 0,
                };
                let entry: Vec<Val> = (1..=b.arg_count)
                    .map(|i| {
                        let l = Local(u32::try_from(i).unwrap_or(0));
                        // giá trị LÚC VÀO, kể cả khi tham số sau đó bị ghi
                        let v = w.syms.fresh(b.locals.get(i).map(|d| &d.ty));
                        s.env.insert(l, v.clone());
                        v
                    })
                    .collect();
                if info.assume_pre.contains(&f) {
                    let map: BTreeMap<u32, Val> = entry
                        .iter()
                        .enumerate()
                        .map(|(i, v)| (u32::try_from(i + 1).unwrap_or(0), v.clone()))
                        .collect();
                    for cp in info.pre.get(&f).into_iter().flatten() {
                        if let Some(p) = &cp.prop {
                            let c = w.contract(p, &map);
                            s.path.push(c);
                        }
                    }
                }
                // cận trên cho phép gộp đường: giá trị số (hay độ dài) của tham số lúc vào
                w.entry = entry
                    .iter()
                    .filter_map(|v| match v {
                        Val::Int(x) | Val::Seq(x) => Some(x.clone()),
                        _ => None,
                    })
                    .collect();
                let Some(own) = w.measure(&mut s, f, &entry) else {
                    return Err("không đọc được `↓` của hàm gọi");
                };
                w.own = own;
                w.region(None, 0, s);
                if w.steps == 0 || w.work.get() == 0 {
                    return Err(
                        "hết ngân sách của bộ soát đệ quy vì thân hàm quá phức tạp để soát (quá nhiều lời gọi đệ quy, rẽ nhánh hay vòng lặp lồng nhau): tách bớt ra hàm riêng, hoặc gộp các lời gọi lặp lại vào một vòng lặp",
                    );
                }
                Ok((w.failed, w.calls))
            };
        let settled =
            |r: &(Vec<Unconfirmed>, Vec<Call>)| r.0.is_empty() && r.1.iter().all(|c| c.strict);
        // ba lượt, lượt sau chỉ chạy khi lượt trước chưa đủ: không bất biến; bất biến của những biến chảy vào đối số lời gọi;
        // bất biến của mọi biến
        let every: BTreeSet<Local> = (0..b.locals.len())
            .map(|i| Local(u32::try_from(i).unwrap_or(0)))
            .collect();
        let found = match walk(&BTreeSet::new()) {
            Ok(r) if settled(&r) => Ok(r),
            first => match walk(&call_inputs(b)) {
                Ok(r) if settled(&r) => Ok(r),
                _ => match (walk(&every), first) {
                    (Ok(r), _) => Ok(r),
                    (Err(_), Ok(r)) if r.0.is_empty() => Ok(r),
                    (Err(why), _) => Err(why),
                },
            },
        };
        let (mut failed, calls) = match found {
            Ok(r) => r,
            Err(why) => {
                refuse(why);
                continue;
            }
        };
        out.append(&mut failed);
        weak.extend(
            calls
                .iter()
                .filter(|c| !c.strict)
                .map(|c| (f, c.to, c.node, c.span)),
        );
    }
    let mut kept: BTreeMap<NodeId, BTreeSet<NodeId>> = BTreeMap::new();
    for (a, b, ..) in &weak {
        kept.entry(*a).or_default().insert(*b);
    }
    let cycle = components(&kept);
    for (a, b, node, span) in weak {
        if cycle.get(&a) == cycle.get(&b) {
            out.push(Unconfirmed {
                node,
                span,
                why: "các lời gọi giữ nguyên `↓` tạo thành chu trình",
            });
        }
    }
    out
}

/// Biến chảy vào đối số của một lời gọi nào đó, đi ngược qua các phép gán.
fn call_inputs(b: &Body) -> BTreeSet<Local> {
    let mut seen = BTreeSet::new();
    for bb in &b.blocks {
        if let Some(TerminatorKind::Call { args, .. }) = bb.terminator.as_ref().map(|t| &t.kind) {
            seen.extend(args.iter().filter_map(local_of));
        }
    }
    loop {
        let before = seen.len();
        for st in b.blocks.iter().flat_map(|bb| &bb.statements) {
            if let StatementKind::Assign(p, rv) = &st.kind
                && seen.contains(&p.local)
            {
                match rv {
                    Rvalue::Use(o) | Rvalue::Cast(o, _) | Rvalue::UnaryOp(_, o) => {
                        seen.extend(local_of(o));
                    }
                    Rvalue::BinaryOp(_, x, y) | Rvalue::CheckedBinaryOp(_, x, y) => {
                        seen.extend(local_of(x));
                        seen.extend(local_of(y));
                    }
                    Rvalue::Len(q) => {
                        seen.insert(q.local);
                    }
                    // chỉ chọn biến để thử trước: thiếu thì lượt "mọi biến" xét tiếp
                    Rvalue::Repeat(..)
                    | Rvalue::Ref(..)
                    | Rvalue::CastFits(..)
                    | Rvalue::Discriminant(_)
                    | Rvalue::Aggregate(..) => {}
                }
            }
        }
        if seen.len() == before {
            return seen;
        }
    }
}

fn local_of(o: &Operand) -> Option<Local> {
    match o {
        Operand::Copy(p) | Operand::Move(p) => Some(p.local),
        Operand::Const(_) => None,
    }
}

/// `path[from..]` và mọi điều kiện trước đó chung ẩn với chúng (trực tiếp hay qua điều kiện khác), giữ nguyên thứ tự.
fn linked(path: &[Cond], from: usize) -> Vec<Cond> {
    let vars: Vec<BTreeSet<u32>> = path
        .iter()
        .map(|c| {
            let mut v = BTreeSet::new();
            syms_of(c, &mut v);
            v
        })
        .collect();
    // điều kiện không có ẩn nào (hằng sai) cũng phải giữ
    let mut keep: Vec<bool> = vars
        .iter()
        .enumerate()
        .map(|(i, v)| i >= from || v.is_empty())
        .collect();
    let mut seen: BTreeSet<u32> = vars.iter().skip(from).flatten().copied().collect();
    let mut grew = true;
    while grew {
        grew = false;
        for (k, v) in keep.iter_mut().zip(&vars) {
            if !*k && v.iter().any(|x| seen.contains(x)) {
                *k = true;
                seen.extend(v.iter().copied());
                grew = true;
            }
        }
    }
    path.iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(c, _)| c.clone())
        .collect()
}

fn syms_of(c: &Cond, out: &mut BTreeSet<u32>) {
    match c {
        Cond::True | Cond::Unknown => {}
        Cond::Le(l) | Cond::Eq(l) => out.extend(l.t.keys().copied()),
        Cond::Not(x) => syms_of(x, out),
        Cond::And(v) | Cond::Or(v) => v.iter().for_each(|x| syms_of(x, out)),
    }
}

#[path = "rec_solve.rs"]
mod solve;
