#![forbid(unsafe_code)]
//! Hiệu ứng (M8 nửa 1, ADR-026 §1; semantics §4): "khai báo ⊇ suy ra".
//!
//! Suy ra cho mỗi thân hàm = hợp của (a) hiệu ứng KHAI BÁO của mọi hàm được gọi — gọi trực tiếp (`Callee::Fn`), qua giá trị hàm
//! (hiệu ứng nằm trong kiểu `Ty::Fn`), hoặc qua phương thức trait (hiệu ứng khai báo trên thành viên trait) — và (b) KHÔNG suy `div` từ vòng vô hạn: điều kiện dừng (`termination`, E0701) sở hữu việc đó để không báo trùng. Vì mỗi hàm đã bị kiểm "khai báo ⊇ suy ra" nên dùng hiệu ứng KHAI BÁO của callee là đủ và truyền tới mọi tầng,
//! kể cả đệ quy tương hỗ (không cần điểm bất động).
//!
//! E0801: hiệu ứng suy ra ⊄ khai báo (kể cả hàm `∅`). E0802: chữ ký không tương thích về hiệu ứng — thành viên impl khai nhiều hiệu ứng
//! hơn thành viên trait, (hiệu ứng trong KIỂU hàm khớp chính xác và do bộ kiểm kiểu M4 bác bằng E0301 nên không cần kiểm lại ở đây). Không có đường lúc chạy: không chứng minh được ⇒ ĐỎ.
use gt_diag::{Code, Diagnostic, Diagnostics, Report};
use gt_mir::{BodyKind, Callee, Const, MirOutput, Operand, Rvalue, StatementKind, TerminatorKind};
use gt_span::Span;
use gt_types::{Ty, TypesOutput};
use std::collections::{BTreeMap, BTreeSet};

const LIMIT: usize = 200;

#[derive(Debug)]
pub struct EffectsOutput {
    pub report: Report,
    /// hiệu ứng suy ra của từng thân hàm (khoá `Body::key`), đã sắp
    pub inferred: BTreeMap<String, Vec<String>>,
}

fn mk(t: &TypesOutput, code: &str, node: gt_ast::NodeId, span: Span, msg: String) -> Diagnostic {
    let c = Code::parse(code).unwrap_or_else(|_| Code::parse("E9901").expect("E9901 hợp lệ"));
    Diagnostic::new(c, &t.file_name(node), span, msg)
}

fn fmt_set(s: &BTreeSet<String>) -> String {
    if s.is_empty() {
        "∅".to_string()
    } else {
        format!("{{{}}}", s.iter().cloned().collect::<Vec<_>>().join(", "))
    }
}

/// `declared` có chứa `e` không. `lock(L)` chỉ được che bởi đúng `lock(L)` (so khớp chuỗi).
fn covers(declared: &BTreeSet<String>, e: &str) -> bool {
    declared.contains(e)
}

pub fn check_effects(t: &TypesOutput, m: &MirOutput) -> EffectsOutput {
    let mut bag = Diagnostics::new(LIMIT);
    let mut inferred_out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let levels = Levels::new(t, &mut bag);

    // ---- hiệu ứng suy ra từ thân hàm ----
    // FB-C37 (Gemini G-03b): MỌI thân đều phải được kiểm — `■`/`□`/`⊳`/`⊲` được chạy thật nên hiệu ứng và thứ tự khoá trong chúng cũng phải kiểm.
    // Chỉ thân `Fn` mang hiệu ứng khai báo; thân hằng/static/hợp đồng phải THUẦN (khai báo ∅).
    for b in &m.bodies {
        let is_fn = b.kind == BodyKind::Fn;
        let declared: BTreeSet<String> = if is_fn {
            let Some(sig) = t.db.sig_by_node(b.node) else {
                // thân Fn mà db không có chữ ký: db không nhất quán ⇒ KHÔNG được bỏ qua (hiệu ứng của thân sẽ không được kiểm) ⇒ ICE
                bag.push(mk(
                    t,
                    "E9901",
                    b.node,
                    b.span,
                    format!(
                        "không tìm thấy chữ ký của thân `{}`: không kiểm được hiệu ứng",
                        b.key
                    ),
                ));
                continue;
            };
            sig.effects.iter().cloned().collect()
        } else {
            BTreeSet::new()
        };
        // (hiệu ứng → nơi đầu tiên sinh ra nó, mô tả nguồn)
        let mut found: BTreeMap<String, (Span, String)> = BTreeMap::new();
        let mut add = |e: &str, span: Span, why: String| {
            found.entry(e.to_string()).or_insert((span, why));
        };
        for bb in &b.blocks {
            // khối không có terminator ⇒ MIR hỏng: KHÔNG được bỏ qua trong im lặng (sẽ mất hiệu ứng của lời gọi) ⇒ ICE (fail-closed)
            let Some(term) = &bb.terminator else {
                bag.push(mk(
                    t,
                    "E9901",
                    b.node,
                    b.span,
                    format!(
                        "khối không có terminator trong `{}`: không suy được hiệu ứng",
                        b.key
                    ),
                ));
                continue;
            };
            let TerminatorKind::Call { callee, args, .. } = &term.kind else {
                continue;
            };
            let span = term.source.span;
            match callee {
                Callee::Fn { node, generics } => {
                    let Some(cs) = t.db.sig_by_node(*node) else {
                        bag.push(mk(
                            t,
                            "E9901",
                            b.node,
                            span,
                            format!("không tìm thấy chữ ký của hàm được gọi trong `{}`", b.key),
                        ));
                        continue;
                    };
                    let cx = CallCx {
                        t,
                        b,
                        levels: &levels,
                        node: *node,
                        generics,
                        args,
                        span,
                    };
                    for e in call_effects(&cx, cs, &mut bag) {
                        add(&e, span, format!("lời gọi `{}`", cs.name));
                    }
                }
                Callee::TraitMethod {
                    trait_def, member, ..
                } => {
                    let Some(cs) = t
                        .db
                        .traits
                        .get(trait_def)
                        .and_then(|td| td.members.get(*member))
                    else {
                        bag.push(mk(
                            t,
                            "E9901",
                            b.node,
                            span,
                            format!("không tìm thấy thành viên trait được gọi trong `{}`", b.key),
                        ));
                        continue;
                    };
                    for e in &cs.effects {
                        add(e, span, format!("phương thức trait `{}`", cs.name));
                    }
                }
                Callee::Value(op) => match gt_mir::types::operand_ty(b, op) {
                    Some(Ty::Fn(_, _, effs)) => {
                        for e in &effs {
                            add(e, span, "lời gọi qua giá trị hàm".to_string());
                        }
                    }
                    other => bag.push(mk(
                        t,
                        "E9901",
                        b.node,
                        span,
                        format!(
                            "callee là giá trị không có kiểu hàm ({other:?}) trong `{}`: không suy được hiệu ứng",
                            b.key
                        ),
                    )),
                },
            }
        }
        if is_fn {
            inferred_out.insert(b.key.clone(), found.keys().cloned().collect());
        }
        for (e, (span, why)) in &found {
            if !covers(&declared, e) {
                bag.push(mk(
                    t,
                    "E0801",
                    b.node,
                    *span,
                    format!(
                        "`{}` khai báo hiệu ứng {} nhưng suy ra `{e}` ({why})",
                        b.key,
                        fmt_set(&declared)
                    ),
                ));
            }
        }
    }

    // ---- Q91: hợp đồng chỉ kiểm tra, không được tạo luồng ----
    let spawners = spawners(t, m);
    for b in &m.bodies {
        if !matches!(b.kind, BodyKind::Pre | BodyKind::Post) {
            continue;
        }
        if let Some(sp) = spawners.site(t, b) {
            bag.push(mk(
                t,
                "E0801",
                b.node,
                sp,
                "hợp đồng `⊳`/`⊲` không được tạo luồng: lời gọi này có thể tới `spawn`; hãy `spawn` trong thân hàm"
                    .to_string(),
            ));
        }
    }

    // ---- chữ ký: thành viên impl ⊆ thành viên trait ----
    for imp in &t.db.impls {
        let Some(tr) = &imp.trait_ref else { continue };
        let Some(td) = t.db.traits.get(&tr.trait_def) else {
            if let Some(m0) = imp.members.first() {
                bag.push(mk(
                    t,
                    "E9901",
                    m0.node,
                    m0.span,
                    "impl trỏ tới trait không có trong bảng: không kiểm được chữ ký hiệu ứng"
                        .to_string(),
                ));
            }
            continue;
        };
        for mem in &imp.members {
            let Some(tm) = td.members.iter().find(|x| x.name == mem.name) else {
                bag.push(mk(
                    t,
                    "E9901",
                    mem.node,
                    mem.span,
                    format!(
                        "thành viên impl `{}` không có trong trait: không kiểm được chữ ký hiệu ứng",
                        mem.name
                    ),
                ));
                continue;
            };
            let allowed: BTreeSet<String> = tm.effects.iter().cloned().collect();
            for e in &mem.effects {
                if !covers(&allowed, e) {
                    bag.push(mk(
                        t,
                        "E0802",
                        mem.node,
                        mem.span,
                        format!(
                            "thành viên impl `{}` khai hiệu ứng `{e}` mà thành viên trait chỉ cho phép {}",
                            mem.name,
                            fmt_set(&allowed)
                        ),
                    ));
                }
            }
        }
    }

    EffectsOutput {
        report: bag.finish(),
        inferred: inferred_out,
    }
}

/// Cấp khoá của các kiểu đánh dấu (`#level("n")`), khoá theo TÊN NGẮN (chuỗi trong hiệu ứng `lock(Tên)` do người dùng viết).
struct Levels {
    by_name: BTreeMap<String, u64>,
}

impl Levels {
    fn new(t: &TypesOutput, bag: &mut Diagnostics) -> Levels {
        let mut by_name: BTreeMap<String, u64> = BTreeMap::new();
        for (d, adt) in &t.db.adts {
            let Some(l) = adt.level else { continue };
            let def = &t.defs()[d.index()];
            let short = def.path.rsplit("::").next().unwrap_or("").to_string();
            if let Some(old) = by_name.insert(short.clone(), l)
                && old != l
            {
                bag.push(mk(
                    t,
                    "E0502",
                    def.node,
                    def.name_span,
                    format!("hai kiểu cấp khoá cùng tên `{short}` với cấp khác nhau ({old} và {l}): hiệu ứng `lock({short})` mơ hồ"),
                ));
            }
        }
        Levels { by_name }
    }
}

/// Tập hàm có thể tới `spawn` (hiệu ứng `detach`), đóng bắc cầu trên đồ thị lời gọi.
struct Spawners {
    nodes: BTreeSet<gt_ast::NodeId>,
    /// có hàm như vậy được lấy làm giá trị ở đâu đó trong chương trình
    as_value: bool,
}

/// Các hàm được lấy làm giá trị trong `b`.
fn fn_values(b: &gt_mir::Body) -> Vec<gt_ast::NodeId> {
    let mut ops: Vec<&Operand> = Vec::new();
    for bb in &b.blocks {
        for s in &bb.statements {
            let StatementKind::Assign(_, rv) = &s.kind else {
                continue;
            };
            match rv {
                Rvalue::Use(o)
                | Rvalue::Repeat(o, _)
                | Rvalue::Cast(o, _)
                | Rvalue::CastFits(o, _)
                | Rvalue::UnaryOp(_, o) => ops.push(o),
                Rvalue::BinaryOp(_, a, c) | Rvalue::CheckedBinaryOp(_, a, c) => ops.extend([a, c]),
                Rvalue::Aggregate(_, v) => ops.extend(v),
                Rvalue::Ref(..) | Rvalue::Len(_) | Rvalue::Discriminant(_) => {}
            }
        }
        if let Some(TerminatorKind::Call { callee, args, .. }) =
            bb.terminator.as_ref().map(|t| &t.kind)
        {
            ops.extend(args);
            if let Callee::Value(o) = callee {
                ops.push(o);
            }
        }
    }
    ops.into_iter()
        .filter_map(|o| match o {
            Operand::Const(Const::FnItem { node, .. }) => Some(*node),
            Operand::Const(_) | Operand::Copy(_) | Operand::Move(_) => None,
        })
        .collect()
}

fn spawners(t: &TypesOutput, m: &MirOutput) -> Spawners {
    let mut s = Spawners {
        nodes: BTreeSet::new(),
        as_value: false,
    };
    let values: Vec<_> = m.bodies.iter().flat_map(fn_values).collect();
    // thành viên trait lấy làm giá trị: không biết impl nào ⇒ coi như có thể tạo luồng khi chương trình có hàm tạo luồng
    let trait_value = values.iter().any(|n| {
        t.db.traits
            .values()
            .any(|d| d.members.iter().any(|x| x.node == *n))
    });
    loop {
        let more: Vec<_> = m
            .bodies
            .iter()
            .filter(|b| b.kind == BodyKind::Fn && !s.nodes.contains(&b.node))
            .filter(|b| s.site(t, b).is_some())
            .map(|b| b.node)
            .collect();
        if more.is_empty() {
            return s;
        }
        s.nodes.extend(more);
        s.as_value = trait_value || values.iter().any(|n| s.nodes.contains(n));
    }
}

impl Spawners {
    /// Nơi đầu tiên trong `b` có thể tới `spawn`. Đích không biết tĩnh thì xấp xỉ TRÊN: gọi qua trait ⇒ mọi impl của trait đó; gọi qua giá trị
    /// hàm ⇒ mọi hàm được lấy làm giá trị; `Drop` ⇒ mọi impl `Drop`.
    fn site(&self, t: &TypesOutput, b: &gt_mir::Body) -> Option<Span> {
        let impl_spawns = |tr: gt_resolve::DefId, name: Option<&str>| {
            t.db.impls
                .iter()
                .filter(|i| i.trait_ref.as_ref().is_some_and(|r| r.trait_def == tr))
                .flat_map(|i| &i.members)
                .any(|x| name.is_none_or(|n| x.name == n) && self.nodes.contains(&x.node))
        };
        b.blocks.iter().find_map(|bb| {
            let term = bb.terminator.as_ref()?;
            let hit = match &term.kind {
                TerminatorKind::Call { callee, .. } => match callee {
                    Callee::Fn { node, .. } => {
                        self.nodes.contains(node)
                            || t.db
                                .sig_by_node(*node)
                                .is_some_and(|c| c.effects.iter().any(|e| e == "detach"))
                    }
                    Callee::TraitMethod {
                        trait_def, member, ..
                    } => {
                        let td = t.db.traits.get(trait_def);
                        let name = td.and_then(|d| d.members.get(*member)).map(|x| &*x.name);
                        impl_spawns(*trait_def, name)
                    }
                    Callee::Value(_) => self.as_value,
                },
                TerminatorKind::Drop { .. } => {
                    t.db.lang
                        .get(&gt_types::Lang::Drop)
                        .is_some_and(|d| impl_spawns(*d, None))
                }
                _ => false,
            };
            hit.then_some(term.source.span)
        })
    }
}

struct CallCx<'a> {
    t: &'a TypesOutput,
    b: &'a gt_mir::Body,
    levels: &'a Levels,
    node: gt_ast::NodeId,
    generics: &'a [Ty],
    args: &'a [gt_mir::Operand],
    span: Span,
}

/// Cấp tên ngắn của một hiệu ứng `lock(Tên)`.
fn lock_name(e: &str) -> Option<&str> {
    e.strip_prefix("lock(")?.strip_suffix(')')
}

/// Hiệu ứng của một lời gọi hàm (ADR-027 §3): hiệu ứng khai báo của callee, với
/// - marker `poly`: thêm hiệu ứng của mọi đối số kiểu hàm; `detach` (spawn): như `poly` nhưng BỎ `lock(*)` (worker không chạy lồng trong khoá);
/// - `lock(L)` của thành viên `Mutex`: thay `L` bằng tên kiểu cấp khoá của lời gọi; thứ tự khoá (E0502) được kiểm tại `Mutex::with`.
fn call_effects(cx: &CallCx<'_>, cs: &gt_types::FnSigInfo, bag: &mut Diagnostics) -> Vec<String> {
    let t = cx.t;
    let imp =
        t.db.impls
            .iter()
            .find(|i| i.members.iter().any(|m| m.node == cx.node));
    let mutex_lock = imp.and_then(|i| match &i.self_ty {
        Ty::Adt(d, a) if t.db.adts.get(d).and_then(|x| x.lang) == Some(gt_types::Lang::Mutex) => {
            // tham số cấp khoá = đối số kiểu thứ hai của `Mutex<T, L>`
            let Some(Ty::Param(pl)) = a.get(1) else {
                return None;
            };
            let pos = i.generics.iter().position(|g| g.id == *pl)?;
            cx.generics.get(pos).cloned()
        }
        _ => None,
    });
    let mut out: Vec<String> = Vec::new();
    for e in &cs.effects {
        match e.as_str() {
            "poly" | "detach" => {
                for a in cx.args {
                    if let Some(Ty::Fn(_, _, effs)) = gt_mir::types::operand_ty(cx.b, a) {
                        for x in effs {
                            if e == "detach" && lock_name(&x).is_some() {
                                continue;
                            }
                            out.push(x);
                        }
                    }
                }
            }
            x if lock_name(x).is_some() && mutex_lock.is_some() => {
                let lvl = match &mutex_lock {
                    // FB-LOCK-NAME: hiệu ứng mang tên ngắn, nên phải kiểm `#level` trên CHÍNH kiểu này, không phải trên kiểu trùng tên
                    Some(Ty::Adt(d, _)) if t.db.adts.get(d).is_some_and(|x| x.level.is_some()) => {
                        let short = t.defs()[d.index()]
                            .path
                            .rsplit("::")
                            .next()
                            .unwrap_or("")
                            .to_string();
                        Some(short)
                    }
                    _ => None,
                };
                match lvl {
                    Some(short) => {
                        out.push(format!("lock({short})"));
                        if cs.name == "with" {
                            check_lock_order(cx, &short, bag);
                        }
                    }
                    None => {
                        let mut d = mk(
                            t,
                            "E0502",
                            cx.b.node,
                            cx.span,
                            "cấp khoá của `Mutex` phải là một kiểu cụ thể có thuộc tính `#level(\"n\")` (không phải tham số kiểu)".to_string(),
                        );
                        if let Some(Ty::Adt(id, _)) = &mutex_lock
                            && let Some(adt) = t.db.adts.get(id)
                            && adt.extra_level_args
                        {
                            let name = &t.defs()[id.index()].path;
                            d.notes.push(format!(
                                "`#level` chỉ nhận một đối số. Chọn một cấp duy nhất cho `{name}`."
                            ));
                        }
                        bag.push(d);
                    }
                }
            }
            x => out.push(x.to_string()),
        }
    }
    out
}

/// Thứ tự khoá tăng nghiêm ngặt (ADR-027 §3): mọi `lock(L')` trong hiệu ứng của hàm `f` truyền vào `Mutex::with` phải có cấp > cấp(L).
fn check_lock_order(cx: &CallCx<'_>, held: &str, bag: &mut Diagnostics) {
    let t = cx.t;
    let Some(&hl) = cx.levels.by_name.get(held) else {
        bag.push(mk(
            t,
            "E0502",
            cx.b.node,
            cx.span,
            format!("kiểu cấp khoá `{held}` thiếu thuộc tính `#level(\"n\")`"),
        ));
        return;
    };
    // tham số hàm `f` là đối số hàm đầu tiên sau người nhận
    let Some(Ty::Fn(_, _, effs)) =
        cx.args
            .iter()
            .skip(1)
            .find_map(|a| match gt_mir::types::operand_ty(cx.b, a) {
                Some(f @ Ty::Fn(..)) => Some(f),
                _ => None,
            })
    else {
        // không xác định được hàm đối số của `with` ⇒ KHÔNG kiểm được thứ tự khoá: từ chối (không im lặng chấp nhận)
        bag.push(mk(
            t,
            "E9901",
            cx.b.node,
            cx.span,
            "không xác định được hàm đối số của `Mutex::with`: không kiểm được thứ tự khoá"
                .to_string(),
        ));
        return;
    };
    // ADR-P2-12 (QĐ-2 2026-12-02): không `div` trong vùng giữ khoá — vùng giữ khoá phải có thân DỪNG thì mỗi khoá được nhả sau hữu hạn bước
    // (cùng thứ tự cấp tăng nghiêm ngặt ⇒ không chu trình chờ). `effs` đã bắc cầu (hàm trung gian, giá trị hàm, `spawn` worker `div` — `detach` giữ `div`).
    if effs.iter().any(|e| e == "div") {
        bag.push(mk(
            t,
            "E0502",
            cx.b.node,
            cx.span,
            format!("giữ khoá `{held}` trong khi hàm bên trong có thể không dừng (`div`): vùng giữ khoá phải dừng (ADR-P2-12); chờ ngoài `with` rồi mới lấy khoá, hoặc `spawn` worker ngoài `with`"),
        ));
    }
    for e in &effs {
        let Some(inner) = lock_name(e) else { continue };
        match cx.levels.by_name.get(inner) {
            Some(&il) if il > hl => {}
            Some(&il) => bag.push(mk(
                t,
                "E0502",
                cx.b.node,
                cx.span,
                format!("thứ tự khoá: đang giữ `{held}` (cấp {hl}) mà hàm bên trong lấy `{inner}` (cấp {il}); phải lấy khoá theo cấp TĂNG NGHIÊM NGẶT"),
            )),
            None => bag.push(mk(
                t,
                "E0502",
                cx.b.node,
                cx.span,
                format!("kiểu cấp khoá `{inner}` thiếu thuộc tính `#level(\"n\")`"),
            )),
        }
    }
}
