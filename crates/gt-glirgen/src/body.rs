//! Hạ MỘT thân MIR (`BodyKind::Fn`, hoặc thân hợp đồng `Pre`/`Post` được gọi tới; tập con vô hướng) sang hàm GLIR (ADR-P2-02 C3; thiết kế theo cố vấn Opus 2026-11-25).
//! Mỗi local MIR là một slot `$lN` có kiểu; mọi lần dùng là `load`, mọi lần ghi là `store` (khớp `alloca` của codegen LLVM; mem2reg để sau).
//! `Assert` ⇒ `condbr` tới khối đích hoặc một khối riêng chỉ chứa `abort <loại>` (một khối cho MỖI Assert). Mọi thứ ngoài tập con ⇒ `Unsupported(lý do)`.
//! Tập con: kiểu `Int`(≤ 64 bit)/`Bool`/`()`/tuple `(Int, Bool)`; `Use`, `BinaryOp`(số học bao quanh, so sánh, `BitAnd`, `Div/Rem`), `CheckedBinaryOp`(Add/Sub/Mul),
//! `UnaryOp`, `Cast` số nguyên/bool→số nguyên; `Goto`/`SwitchInt`/`Return`/`Assert`/`Unreachable`.
//! Thân generic hạ theo INSTANCE (một hàm GLIR cho mỗi `Instance{node,args}`; thân không generic = instance `args=[]`): `Lw::sub` thế tham số ở mọi
//! chỗ đọc `Ty` của MIR (KHÔNG sao chép thân); chỗ sót vẫn fail-closed vì `lower_ty` từ chối `Ty::Param`.
use crate::lower_ty;
use gt_glir::{
    AtomicOrd, BinOp as GB, Block, CastOp, CmpPred, FBinOp, FCmpPred, FUnOp, Func, Inst, Opd,
    RmwOp, Term, Ty as G,
};
use gt_mir::{
    AssertKind, BinOp, Body, BodyKind, BorrowKind, Const, Operand, Place, PlaceElem, Rvalue,
    StatementKind, TerminatorKind, UnOp,
};
use gt_types::{FloatTy, Instance, IntTy, Ty, TypeDb};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// Lý do (ngắn, ổn định) một thân chưa hạ được — dùng để đếm độ phủ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsupported(pub String);

type R<T> = Result<T, Unsupported>;

fn un<T>(why: impl Into<String>) -> R<T> {
    Err(Unsupported(why.into()))
}

/// instance → (tên GLIR, kiểu trả về Grit ĐÃ THẾ) nếu chữ ký (đã thế) nằm trong tập con, `None` nếu không — bộ nhớ đệm, điền dần khi gặp lời gọi.
pub type Sigs = BTreeMap<Instance, Option<(String, Ty)>>;

/// Ngữ cảnh chung khi hạ cả tập thân.
struct Ctx<'a> {
    db: &'a TypeDb,
    keys: &'a BTreeMap<gt_ast::NodeId, String>,
    defs: &'a [gt_resolve::Def],
    /// thân `Fn` theo nút
    bodies: BTreeMap<gt_ast::NodeId, &'a Body>,
    sigs: RefCell<Sigs>,
}

impl Ctx<'_> {
    /// chữ ký của instance nếu có thân MIR và chữ ký nằm trong tập con
    fn sig(&self, inst: &Instance) -> Option<(String, Ty)> {
        if let Some(s) = self.sigs.borrow().get(inst) {
            return s.clone();
        }
        let r = self.bodies.get(&inst.node).and_then(|b| {
            let ps = self.db.fn_params(b.sig_node);
            if ps.len() != inst.args.len()
                || inst.args.iter().any(|a| a.has_param() || a.has_infer())
            {
                return None;
            }
            let sub = |t: &Ty| subst_inst(t, &ps, &inst.args);
            (0..=b.arg_count)
                .all(|i| in_subset(self.db, &sub(&b.locals[i].ty)))
                .then(|| {
                    (
                        inst_name(&b.key, &inst.args, self.defs),
                        sub(&b.locals[0].ty),
                    )
                })
        });
        self.sigs.borrow_mut().insert(inst.clone(), r.clone());
        r
    }
}

/// Thế tham số kiểu của instance (`params[i]` ↦ `args[i]`) vào `ty` — đúng `subst_inst` của codegen LLVM.
fn subst_inst(ty: &Ty, params: &[gt_types::ParamId], args: &[Ty]) -> Ty {
    ty.subst(&|p| {
        params
            .iter()
            .position(|q| *q == p)
            .and_then(|i| args.get(i).cloned())
    })
}

/// Bước đệm (ADR-P2-13 §4.2) mà một thân cần cho MỘT instance worker `callee` (tên GLIR): chỗ `spawn` dùng toán hạng `fn @gt.tramp.of.<callee>` tạm,
/// đổi thành `gt.tramp.<k>` (k dày từ 0 theo thứ tự gặp đầu tiên) SAU điểm cố định của `lower_module` — khi đã biết thân nào còn sống.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Tramp {
    callee: String,
    /// kiểu GLIR của A (`None` = đơn vị: hộp cỡ 0, không nạp)
    a: Option<G>,
    /// `secret_used ∧ A chứa Secret` (vị từ FB-C41 của `trampoline` codegen)
    wipe: bool,
}

/// tên tạm của bước đệm trước khi đánh số (KHÔNG khớp `gt_glir::is_tramp_name`)
const TRAMP_PENDING: &str = "gt.tramp.of.";

struct Lw<'a> {
    cx: &'a Ctx<'a>,
    db: &'a TypeDb,
    body: &'a Body,
    /// tham số kiểu của thân (impl rồi hàm) và đối số của instance đang hạ
    params: Vec<gt_types::ParamId>,
    args: Vec<Ty>,
    /// kiểu ĐÃ THẾ của mọi local
    local_tys: Vec<Ty>,
    slots: BTreeMap<usize, G>,
    blocks: Vec<Block>,
    cur: Vec<Inst>,
    cur_name: String,
    tmp: u32,
    extra: u32,
    /// slot phụ (dựng con trỏ béo của chuỗi hằng…)
    aux_slots: Vec<(String, G)>,
    /// global (chuỗi hằng) mà thân này dùng
    globals: Vec<gt_glir::Global>,
    /// instance mà thân này gọi trực tiếp
    calls: Vec<Instance>,
    fn_refs: Vec<String>,
    /// local TẠM gán đúng một lần từ `Const::Item(static)` ⇒ BÍ DANH của static (ADR-P2-02 Q8; luật `prescan` của codegen LLVM)
    alias: BTreeMap<usize, gt_ast::NodeId>,
    /// static (nút) mà thân này nhắc tới (mọi chỗ: đọc, ghi, lấy địa chỉ)
    static_uses: Vec<gt_ast::NodeId>,
    /// bước đệm `spawn` mà thân này cần (mỗi instance worker một lần)
    tramps: Vec<Tramp>,
}

fn is_int_or_bool(t: &Ty) -> bool {
    match t {
        // 128 bit (2026-12-01): kiểu GLIR `i128`; nhân có kiểm 128 bit và Atomic 128 bit vẫn KHÔNG hạ (từ chối tại chỗ)
        Ty::Int(_) => true,
        Ty::Bool | Ty::Char | Ty::Never => true,
        _ => false,
    }
}

fn plain_struct(db: &TypeDb, def: &gt_resolve::DefId) -> bool {
    db.adts
        .get(def)
        .is_some_and(|a| matches!(a.kind, gt_types::AdtKind::Struct(_)) && a.lang.is_none())
}

/// `Arena` (lang, `{x: i32}` = tay cầm runtime): chỉ được tạo/dùng qua lời gọi runtime (`Arena::new/alloc/reset`)
fn is_arena(db: &TypeDb, t: &Ty) -> bool {
    matches!(t, Ty::Adt(def, args) if args.is_empty()
        && db.adts.get(def).is_some_and(|a| a.lang == Some(gt_types::Lang::Arena)))
}

/// `Cap<T>` (lang): giá trị chỉ là bằng chứng quyền (D29); `root_*` tạo giá trị ZERO (như `Intr::RootCap` của codegen)
fn is_cap(db: &TypeDb, t: &Ty) -> bool {
    matches!(t, Ty::Adt(def, _) if db.adts.get(def).is_some_and(|a| a.lang == Some(gt_types::Lang::Cap)))
}

/// `Secret<T>` (lang, `{v: T}`): chỉ tạo/mở qua `Secret::new/declassify`; xoá (D13) qua `Wipe`, `Return` và drop glue `Wipe`
fn is_secret(db: &TypeDb, t: &Ty) -> bool {
    matches!(t, Ty::Adt(def, _) if db.adts.get(def).is_some_and(|a| a.lang == Some(gt_types::Lang::Secret)))
}

fn is_lang(db: &TypeDb, t: &Ty, l: gt_types::Lang) -> bool {
    matches!(t, Ty::Adt(def, _) if db.adts.get(def).is_some_and(|a| a.lang == Some(l)))
}

/// Chỉ số biến thể HẰNG của toán hạng `AtomicOrdering` (như `prescan`/`ordering_arg` của codegen): local không phép chiếu, gán ĐÚNG một lần trong thân
/// bằng aggregate không trường của enum `AtomicOrdering`, không bị mượn `&!`, không là đích của lời gọi. Ngoài ra ⇒ `None` (không hạ: E0503 đòi tường minh).
fn ord_const(db: &TypeDb, body: &Body, o: &Operand) -> Option<AtomicOrd> {
    let (Operand::Copy(p) | Operand::Move(p)) = o else {
        return None;
    };
    if !p.projection.is_empty() {
        return None;
    }
    let ord_def = db.lang.get(&gt_types::Lang::AtomicOrdering).copied()?;
    let (mut n, mut v) = (0usize, None);
    for bd in &body.blocks {
        for st in &bd.statements {
            let StatementKind::Assign(q, rv) = &st.kind else {
                continue;
            };
            if let Rvalue::Ref(_, gt_mir::BorrowKind::Unique, bp) = rv
                && bp.local == p.local
            {
                n += 2;
            }
            if q.local == p.local {
                n += if q.projection.is_empty() { 1 } else { 2 };
                if let Rvalue::Aggregate(gt_mir::AggregateKind::Adt(d, k, _), ops) = rv
                    && ops.is_empty()
                    && *d == ord_def
                    && q.projection.is_empty()
                {
                    v = Some(*k);
                }
            }
        }
        if let Some(t) = &bd.terminator
            && let TerminatorKind::Call { dest, .. } = &t.kind
            && dest.local == p.local
        {
            n += 2;
        }
    }
    if n != 1 {
        return None;
    }
    Some(match v? {
        0 => AtomicOrd::Monotonic,
        1 => AtomicOrd::Acquire,
        2 => AtomicOrd::Release,
        3 => AtomicOrd::AcqRel,
        4 => AtomicOrd::SeqCst,
        _ => return None,
    })
}

/// `Cell<T>` (lang, `{v: T}`): chỉ đọc/ghi qua `Cell::new/get/set` (như `Intr::Cell*` của codegen: chèn/đọc/ghi trường 0)
fn is_cell(db: &TypeDb, t: &Ty) -> bool {
    matches!(t, Ty::Adt(def, _) if db.adts.get(def).is_some_and(|a| a.lang == Some(gt_types::Lang::Cell)))
}

/// `Vec<'a, T>` (lang, `{arena: &Arena, ptr: *μ T, len: usize, cap: usize}`): kiểu phần tử `T` (đọc từ trường `ptr` — không phụ thuộc cách
/// đối số lifetime nằm trong `args`); chỉ được tạo/dùng qua intrinsic `Vec::*` (như `Intr::Vec*` của codegen).
fn vec_elem(db: &TypeDb, t: &Ty) -> Option<Ty> {
    let Ty::Adt(def, args) = t else { return None };
    if db
        .adts
        .get(def)
        .is_none_or(|a| a.lang != Some(gt_types::Lang::Vec))
    {
        return None;
    }
    match crate::variant_fields(db, *def, args, 0).ok()?.as_slice() {
        [_, Ty::RawPtr(_, e), _, _] => Some((**e).clone()),
        _ => None,
    }
}

/// `Text<'a>` (lang, `{bytes: Vec<'a, u8>}`): kiểu trường `bytes` (chỉ tạo/dùng qua intrinsic `Text::*`, như `Intr::Text*` của codegen)
fn text_vec(db: &TypeDb, t: &Ty) -> Option<Ty> {
    let Ty::Adt(def, args) = t else { return None };
    if db
        .adts
        .get(def)
        .is_none_or(|a| a.lang != Some(gt_types::Lang::Text))
    {
        return None;
    }
    match crate::variant_fields(db, *def, args, 0).ok()?.as_slice() {
        [v] if vec_elem(db, v) == Some(Ty::Int(IntTy::U8)) => Some(v.clone()),
        _ => None,
    }
}

/// `Owned<T>` (lang, `{ptr: *μ T}`): kiểu `T` (chỉ tạo/dùng qua intrinsic `Owned::*` và drop glue `Free`, như codegen)
fn owned_elem(db: &TypeDb, t: &Ty) -> Option<Ty> {
    let Ty::Adt(def, args) = t else { return None };
    if db
        .adts
        .get(def)
        .is_none_or(|a| a.lang != Some(gt_types::Lang::Owned))
    {
        return None;
    }
    match crate::variant_fields(db, *def, args, 0).ok()?.as_slice() {
        [Ty::RawPtr(_, e)] => Some((**e).clone()),
        _ => None,
    }
}

/// Khai báo của hàm runtime mà GLIR được phép gọi: tên và chữ ký ĐÚNG như codegen LLVM phát (`gt-codegen-llvm` `Intr::Arena*`; bảng `RUNTIME`
/// của gt-guard). Tên ngoài bảng ⇒ `None` (không hạ).
#[must_use]
pub fn runtime_decl(name: &str) -> Option<gt_glir::Decl> {
    let (params, ret) = match name {
        "gritrt_arena_new" => (Vec::new(), G::I32),
        "gritrt_arena_alloc" => (vec![G::I32, G::I64, G::I64], G::Ptr),
        "gritrt_arena_reset" => (vec![G::I32], G::Void),
        "gritrt_utf8_valid" => (vec![G::Ptr, G::I64], G::I32),
        // ADR-P2-13 §13.2 S17: `&str ==` — hàm THUẦN (không I/O), chữ ký ĐÚNG như codegen (`BinOp::Eq/Ne` trên `&str`)
        "gritrt_bytes_eq" => (vec![G::Ptr, G::I64, G::Ptr, G::I64], G::I32),
        "gritrt_heap_alloc" => (vec![G::I64, G::I64], G::Ptr),
        "gritrt_heap_free" => (vec![G::Ptr, G::I64, G::I64], G::Void),
        "gritrt_secret_wipe" => (vec![G::Ptr, G::I64], G::Void),
        "gritrt_mutex_lock" | "gritrt_mutex_unlock" => (vec![G::Ptr], G::Void),
        // ADR-P2-13 D1: `core::exit(code: u32)` — `fn_type(i32) void` như `Intr::Exit` của codegen
        "gritrt_exit" => (vec![G::I32], G::Void),
        // ADR-P2-13 §3.1 đợt W1 (ra + đối số): chữ ký ĐÚNG như `Intr::Out*`/`Err*`/`EnvArg`/`ArgCount` của codegen
        "gritrt_write_str" | "gritrt_ewrite_str" => (vec![G::Ptr, G::I64], G::Void),
        "gritrt_write_u64" | "gritrt_ewrite_u64" => (vec![G::I64], G::Void),
        "gritrt_arg_count" => (Vec::new(), G::I64),
        "gritrt_arg_ptr" => (vec![G::I64], G::Ptr),
        "gritrt_arg_len" => (vec![G::I64], G::I64),
        // §3.1 đợt W2 (vào): stdin, tệp chỉ-đọc, biến môi trường — chữ ký ĐÚNG như `Intr::StdinReadAll/FsRead/FsOpen/FileLen/FileBytes/EnvVar` của codegen
        "gritrt_stdin_read" => (Vec::new(), G::I32),
        "gritrt_fs_read" | "gritrt_fs_open" | "gritrt_env_var" => (vec![G::Ptr, G::I64], G::I32),
        "gritrt_file_len" => (vec![G::I32], G::I64),
        "gritrt_file_ptr" => (vec![G::I32], G::Ptr),
        // §3.1 đợt W3 (ghi tệp): chữ ký ĐÚNG như `Intr::FsWrite` của codegen
        "gritrt_fs_write" => (vec![G::Ptr, G::I64, G::Ptr, G::I64], G::I32),
        // §4.2 `spawn`: hộp cấp bằng `gritrt_alloc(cỡ A)`, trao bằng `gritrt_spawn(fn @bước-đệm, hộp)` — chữ ký ĐÚNG như `Intr::Spawn` của codegen
        "gritrt_alloc" => (vec![G::I64], G::Ptr),
        "gritrt_spawn" => (vec![G::Ptr, G::Ptr], G::Void),
        _ => return None,
    };
    Some(gt_glir::Decl {
        name: name.to_string(),
        params,
        ret,
    })
}

/// Trần độ sâu đệ quy của `in_sub` (bảo vệ ngăn xếp): ≥ `MAX_INSTANCE_DEPTH` của đơn hình hoá cộng phần lồng của trường ADT — instance hợp lệ
/// sâu tới 64 mức (mẫu `e0317_*`: tuple lồng 12 mức) không bị từ chối chỉ vì độ sâu.
const SUBSET_MAX_DEPTH: u32 = 2 * gt_types::MAX_INSTANCE_DEPTH;
/// Ngân sách số nút kiểu mà MỘT lần kiểm `in_subset` được duyệt: chặn bùng nổ hàm mũ (ADT rộng lồng nhau `S{a: S', b: S'}`…) và mọi duyệt
/// vượt ngân sách (chu trình qua tham chiếu nay được `in_sub` đóng lại theo điểm bất động lớn nhất — ADR-P2-13 §13.2 S18; hết ngân sách ⇒ ngoài tập con, fail-closed).
const SUBSET_MAX_NODES: u32 = 4096;

fn in_subset(db: &TypeDb, t: &Ty) -> bool {
    let mut budget = SUBSET_MAX_NODES;
    in_sub(db, t, 0, &mut budget, &mut Walk::default())
}

/// Trạng thái duyệt của `in_sub` (ADR-P2-13 §13.2 S18): ngăn xếp các instance ADT đang được mở trường, cùng số cạnh `Ty::Ref` trên đường từ gốc tới
/// vị trí hiện tại. Mỗi phần tử ngăn xếp nhớ số cạnh `Ref` lúc mở nó.
#[derive(Default)]
struct Walk {
    stack: Vec<(Ty, u32)>,
    refs: u32,
}

/// `t` có nằm trong tập con GLIR không. Kiểu đệ quy qua tham chiếu (`⊔ L<'a> { Nil, Cons(u64, &'a L<'a>) }`) được xét theo ĐIỂM BẤT ĐỘNG LỚN NHẤT: gặp
/// lại một instance ADT đang mở trên ngăn xếp mà đoạn chu trình có ít nhất một cạnh `Ref` ⇒ `true` (giả thiết quy nạp ngược; mọi điều kiện khác của
/// các thành phần vẫn được kiểm vì phép kiểm là hội trên mọi kiểu tới được); gặp lại KHÔNG qua `Ref` (chu trình theo giá trị; cổng E0301 đã chặn) ⇒ `false`.
/// Chính đáng vì kiểu GLIR của `&T` là `ptr` bất kể `T` (`lower_ty` và `gt_layout::layout_of` KHÔNG đi vào pointee của `Ref`): bố cục của `T` chỉ cần
/// khi nạp/ghi qua con trỏ, lúc đó trường đệ quy lại là `Ref`. Trần độ sâu và ngân sách nút GIỮ (chống bùng nổ, fail-closed).
fn in_sub(db: &TypeDb, t: &Ty, depth: u32, budget: &mut u32, w: &mut Walk) -> bool {
    if depth > SUBSET_MAX_DEPTH || *budget == 0 {
        return false;
    }
    *budget -= 1;
    match t {
        Ty::Fn(ps, r, _) => ps
            .iter()
            .chain([r.as_ref()])
            .all(|t| in_sub(db, t, depth + 1, budget, w)),
        Ty::Tuple(v) => v.iter().all(|x| in_sub(db, x, depth + 1, budget, w)),
        Ty::Ref(_, inner) => {
            w.refs += 1;
            let ok = match &**inner {
                Ty::Str => true,
                Ty::Slice(e) => in_sub(db, e, depth + 1, budget, w),
                i => in_sub(db, i, depth + 1, budget, w),
            };
            w.refs -= 1;
            ok
        }
        Ty::Array(e, n) => *n <= 4096 && in_sub(db, e, depth + 1, budget, w),
        Ty::Adt(def, args) => {
            if is_arena(db, t) {
                return true;
            }
            if let Some(e) = vec_elem(db, t) {
                return in_sub(db, &e, depth + 1, budget, w);
            }
            if let Some(v) = text_vec(db, t) {
                return in_sub(db, &v, depth + 1, budget, w);
            }
            if let Some(e) = owned_elem(db, t) {
                return in_sub(db, &e, depth + 1, budget, w);
            }
            // `Atomic<T>` = `{T}` với T số nguyên (như `atomic_slot` của codegen); `Mutex<T, L>` = `{T, i64 khoá}` (`lower_ty`)
            if is_lang(db, t, gt_types::Lang::Atomic) {
                return crate::variant_fields(db, *def, args, 0)
                    .is_ok_and(|fs| matches!(fs.as_slice(), [Ty::Int(it)] if it.bits() <= 64));
            }
            let expands = is_cap(db, t)
                || is_cell(db, t)
                || is_secret(db, t)
                || is_lang(db, t, gt_types::Lang::Mutex)
                || plain_struct(db, def)
                || matches!(
                    db.adts.get(def).map(|a| &a.kind),
                    Some(gt_types::AdtKind::Enum(_))
                );
            if !expands {
                return false;
            }
            // instance đang mở trên ngăn xếp: chu trình. Có `Ref` trên đoạn chu trình ⇒ hợp lệ (điểm bất động lớn nhất); theo giá trị ⇒ ngoài tập con
            if let Some((_, r0)) = w.stack.iter().find(|(x, _)| x == t) {
                return w.refs > *r0;
            }
            w.stack.push((t.clone(), w.refs));
            let ok = if is_cap(db, t)
                || is_cell(db, t)
                || is_secret(db, t)
                || is_lang(db, t, gt_types::Lang::Mutex)
                || plain_struct(db, def)
            {
                crate::variant_fields(db, *def, args, 0)
                    .is_ok_and(|fs| fs.iter().all(|x| in_sub(db, x, depth + 1, budget, w)))
            } else {
                match db.adts.get(def).map(|a| &a.kind) {
                    Some(gt_types::AdtKind::Enum(vs)) => (0..vs.len()).all(|v| {
                        crate::variant_fields(db, *def, args, v)
                            .is_ok_and(|fs| fs.iter().all(|x| in_sub(db, x, depth + 1, budget, w)))
                    }),
                    _ => false,
                }
            };
            w.stack.pop();
            ok
        }
        // `f64` (ADR-P2-02 quyết định 2026-11-26: opcode `fbin`/`funop`/`fcmp`, cast `sitofp`/`uitofp`/`fptosi`/`bitcast`)
        Ty::Float(FloatTy::F64) => true,
        t => is_int_or_bool(t),
    }
}

/// Literal `f64` ⇒ mẫu bit: CÙNG quy tắc với codegen LLVM (`Const::Float`) và thông dịch MIR — bỏ `_`, bỏ hậu tố `f64`, `str::parse::<f64>` của Rust
/// (làm tròn ĐÚNG về gần nhất). Đọc lỗi ⇒ không hạ (fail-closed).
fn f64_literal(text: &str) -> Option<u64> {
    let t = text.replace('_', "");
    t.trim_end_matches("f64")
        .parse::<f64>()
        .ok()
        .map(f64::to_bits)
}

fn gint(it: IntTy) -> G {
    match it.bits() {
        8 => G::I8,
        16 => G::I16,
        32 => G::I32,
        64 => G::I64,
        _ => G::I128,
    }
}

fn gty(db: &TypeDb, t: &Ty) -> R<G> {
    if !in_subset(db, t) {
        return un(format!("kiểu {}", kind_name(t)));
    }
    lower_ty(db, t).map_err(Unsupported)
}

fn kind_name(t: &Ty) -> &'static str {
    match t {
        Ty::Int(_) => "int128",
        Ty::Float(_) => "float",
        Ty::Ref(..) | Ty::RawPtr(..) => "con trỏ",
        Ty::Adt(..) => "adt",
        Ty::Array(..) | Ty::Slice(_) | Ty::Str => "mảng/slice",
        Ty::Tuple(_) => "tuple",
        Ty::Fn(..) => "hàm",
        _ => "khác",
    }
}

fn is_unit(t: &Ty) -> bool {
    matches!(t, Ty::Tuple(v) if v.is_empty()) || matches!(t, Ty::Never)
}

impl Lw<'_> {
    /// thế tham số của instance vào một kiểu đọc từ MIR — PHẢI gọi ở mọi chỗ đọc `Ty` của thân (chỗ sót vẫn fail-closed: `lower_ty` từ chối `Ty::Param`)
    fn sub(&self, ty: &Ty) -> Ty {
        subst_inst(ty, &self.params, &self.args)
    }
    fn t(&mut self) -> String {
        self.tmp += 1;
        format!("t{}", self.tmp)
    }
    fn push(&mut self, i: Inst) {
        self.cur.push(i);
    }
    fn finish(&mut self, term: Term, next: Option<String>) {
        let name = next.unwrap_or_default();
        let insts = std::mem::take(&mut self.cur);
        let done = std::mem::replace(&mut self.cur_name, name);
        self.blocks.push(Block {
            name: done,
            insts,
            term,
        });
    }
    fn slot(&mut self, l: usize) -> R<String> {
        if !self.slots.contains_key(&l) {
            let ty = gty(self.db, &self.local_tys[l])?;
            self.slots.insert(l, ty);
        }
        Ok(format!("l{l}"))
    }
    /// con trỏ tới chỗ (slot, rồi chuỗi trường tuple/struct) + kiểu Grit của chỗ
    fn place(&mut self, p: &Place) -> R<(Opd, Ty)> {
        let (ptr, ty, meta) = self.place_m(p)?;
        if meta.is_some() {
            return un("chỗ không kích thước dùng như chỗ có kích thước");
        }
        Ok((ptr, ty))
    }
    /// như `place`, thêm `meta` (độ dài, i64) khi chỗ là slice/`str` (đứng sau `Deref` của con trỏ béo hoặc `Subslice`)
    fn place_m(&mut self, p: &Place) -> R<(Opd, Ty, Option<Opd>)> {
        let mut meta: Option<Opd> = None;
        let l = p.local.index();
        let mut cur_ty = self.local_tys[l].clone();
        let mut ptr;
        if let Some(sn) = self.alias.get(&l).copied() {
            // bí danh: chỗ thật là global của static
            let (g, sty) = self.static_ref(sn)?;
            ptr = g;
            cur_ty = sty;
        } else {
            ptr = Opd::Slot(self.slot(l)?);
        }
        let mut downcast: Option<u32> = None;
        for e in &p.projection {
            match e {
                PlaceElem::Field(i, fty) => {
                    let gt = if let Some(v) = downcast.take() {
                        // trường của biến thể `v`: nhìn vùng payload `[k × i64 hoặc i128]` như struct của biến thể (đúng cách codegen LLVM làm)
                        let Ty::Adt(def, args) = &cur_ty else {
                            return un("Downcast+Field trên kiểu không phải enum");
                        };
                        let fs = crate::variant_fields(self.db, *def, args, v as usize)
                            .map_err(Unsupported)?;
                        let gfs = fs.iter().map(|t| gty(self.db, t)).collect::<R<Vec<_>>>()?;
                        G::Struct(gfs)
                    } else {
                        if !matches!(cur_ty, Ty::Tuple(_) | Ty::Adt(..)) {
                            return un("trường của kiểu không phải tuple/struct");
                        }
                        if let Ty::Adt(def, _) = &cur_ty
                            && !plain_struct(self.db, def)
                        {
                            return un("trường của enum không qua Downcast");
                        }
                        gty(self.db, &cur_ty)?
                    };
                    let d = self.t();
                    self.push(Inst::FieldPtr {
                        d: d.clone(),
                        ty: gt,
                        ptr,
                        idx: *i,
                    });
                    ptr = Opd::Val(d);
                    cur_ty = self.sub(fty);
                }
                PlaceElem::Deref => {
                    let Ty::Ref(_, inner) = &cur_ty else {
                        return un("Deref của kiểu không phải tham chiếu");
                    };
                    let inner = (**inner).clone();
                    if matches!(inner, Ty::Str | Ty::Slice(_)) {
                        // con trỏ béo `{ptr, i64}`: dữ liệu ở trường 0, độ dài ở trường 1
                        let fat = gty(self.db, &cur_ty)?;
                        let (p0, p1) = (self.t(), self.t());
                        self.push(Inst::FieldPtr {
                            d: p0.clone(),
                            ty: fat.clone(),
                            ptr: ptr.clone(),
                            idx: 0,
                        });
                        self.push(Inst::FieldPtr {
                            d: p1.clone(),
                            ty: fat,
                            ptr,
                            idx: 1,
                        });
                        let (dp, ln) = (self.t(), self.t());
                        self.push(Inst::Load {
                            d: dp.clone(),
                            ty: G::Ptr,
                            ptr: Opd::Val(p0),
                        });
                        self.push(Inst::Load {
                            d: ln.clone(),
                            ty: G::I64,
                            ptr: Opd::Val(p1),
                        });
                        ptr = Opd::Val(dp);
                        meta = Some(Opd::Val(ln));
                        cur_ty = inner;
                        continue;
                    }
                    gty(self.db, &inner)?;
                    let d = self.t();
                    self.push(Inst::Load {
                        d: d.clone(),
                        ty: G::Ptr,
                        ptr,
                    });
                    ptr = Opd::Val(d);
                    cur_ty = inner;
                }
                PlaceElem::Index(il) => {
                    let elem = match &cur_ty {
                        Ty::Array(e, _) | Ty::Slice(e) => (**e).clone(),
                        _ => return un("Index của kiểu không phải mảng/slice"),
                    };
                    let ge = gty(self.db, &elem)?;
                    let (iv, _) = self.load(&Place::local(*il))?;
                    let d = self.t();
                    self.push(Inst::IndexPtr {
                        d: d.clone(),
                        elem: ge,
                        ptr,
                        idx: iv,
                    });
                    ptr = Opd::Val(d);
                    cur_ty = elem;
                    meta = None;
                }
                PlaceElem::Subslice { from, to } => {
                    let (elem, total) = match &cur_ty {
                        Ty::Array(e, n) => ((**e).clone(), Opd::Int(G::I64, i128::from(*n))),
                        Ty::Slice(e) => (
                            (**e).clone(),
                            meta.clone()
                                .ok_or(Unsupported("Subslice của slice không có độ dài".into()))?,
                        ),
                        _ => return un("Subslice của kiểu không phải mảng/slice"),
                    };
                    let ge = gty(self.db, &elem)?;
                    let (fv, _) = self.load(&Place::local(*from))?;
                    let end = match to {
                        Some(t) => self.load(&Place::local(*t))?.0,
                        None => total,
                    };
                    let d = self.t();
                    self.push(Inst::IndexPtr {
                        d: d.clone(),
                        elem: ge,
                        ptr,
                        idx: fv.clone(),
                    });
                    let len = self.bin(GB::Sub, &G::I64, end, fv);
                    ptr = Opd::Val(d);
                    meta = Some(len);
                    cur_ty = Ty::Slice(Box::new(elem));
                }
                PlaceElem::Downcast(v) => {
                    let Ty::Adt(..) = &cur_ty else {
                        return un("Downcast của kiểu không phải enum");
                    };
                    let ge = gty(self.db, &cur_ty)?;
                    let d = self.t();
                    self.push(Inst::FieldPtr {
                        d: d.clone(),
                        ty: ge,
                        ptr,
                        idx: 1,
                    });
                    ptr = Opd::Val(d);
                    downcast = Some(*v);
                }
            }
        }
        if downcast.is_some() {
            return un("Downcast không theo sau bởi Field");
        }
        Ok((ptr, cur_ty, meta))
    }
    fn load(&mut self, p: &Place) -> R<(Opd, Ty)> {
        let (ptr, ty) = self.place(p)?;
        let g = gty(self.db, &ty)?;
        let d = self.t();
        self.push(Inst::Load {
            d: d.clone(),
            ty: g,
            ptr,
        });
        Ok((Opd::Val(d), ty))
    }
    /// Có mutability bên trong (Atomic/Mutex/Cell…) — ĐÚNG luật `has_interior_mut` của codegen LLVM.
    fn has_interior_mut(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Adt(d, args) => {
                let Some(adt) = self.db.adts.get(d) else {
                    return true;
                };
                if adt.lang.is_some_and(gt_types::Lang::interior_mutable) {
                    return true;
                }
                let nvars = match &adt.kind {
                    gt_types::AdtKind::Struct(_) => 1,
                    gt_types::AdtKind::Enum(vs) => vs.len(),
                };
                (0..nvars).any(|v| {
                    crate::variant_fields(self.db, *d, args, v)
                        .is_ok_and(|fs| fs.iter().any(|t| self.has_interior_mut(t)))
                })
            }
            Ty::Tuple(v) => v.iter().any(|t| self.has_interior_mut(t)),
            Ty::Array(t, _) | Ty::Slice(t) => self.has_interior_mut(t),
            Ty::Param(_) | Ty::Infer(_) | Ty::Err => true,
            _ => false,
        }
    }
    /// Địa chỉ của static `node` (`Opd::Global`) + kiểu của nó; ghi nhận việc nhắc tới và xếp hàng hàm khởi tạo.
    fn static_ref(&mut self, node: gt_ast::NodeId) -> R<(Opd, Ty)> {
        let Some(b) = self
            .cx
            .bodies
            .get(&node)
            .copied()
            .filter(|b| b.kind == BodyKind::Static)
        else {
            return un("Const::Item: không có thân static (cần lower_module)");
        };
        let ty = b.return_ty().clone();
        if is_unit(&ty) {
            return un("static kiểu ()");
        }
        gty(self.db, &ty)?;
        let inst = Instance {
            node,
            args: Vec::new(),
        };
        if self.cx.sig(&inst).is_none() {
            return un("static có kiểu ngoài tập con");
        }
        if !self.static_uses.contains(&node) {
            self.static_uses.push(node);
        }
        self.calls.push(inst);
        Ok((Opd::Global(static_name(b)), ty))
    }
    /// `Const::Item` dùng như giá trị: `□` ⇒ GỌI hàm của thân const mỗi lần dùng; `■` không qua bí danh ⇒ `load` từ global (chỉ khi không có
    /// mutability bên trong).
    fn item_const(&mut self, node: gt_ast::NodeId, ty: &Ty) -> R<(Opd, Ty)> {
        let Some(b) = self.cx.bodies.get(&node).copied() else {
            return un("Const::Item: không có thân MIR (cần lower_module)");
        };
        let ty = self.sub(ty);
        match b.kind {
            BodyKind::Const => {
                let inst = Instance {
                    node,
                    args: Vec::new(),
                };
                let Some((name, rty)) = self.cx.sig(&inst) else {
                    return un("const có kiểu ngoài tập con");
                };
                self.calls.push(inst);
                if is_unit(&rty) {
                    self.push(Inst::Call {
                        d: None,
                        ret: G::Void,
                        callee: name,
                        args: Vec::new(),
                    });
                    return Ok((Opd::Int(G::I1, 0), ty));
                }
                let d = self.t();
                let g = gty(self.db, &rty)?;
                self.push(Inst::Call {
                    d: Some(d.clone()),
                    ret: g,
                    callee: name,
                    args: Vec::new(),
                });
                Ok((Opd::Val(d), ty))
            }
            BodyKind::Static => {
                if self.has_interior_mut(&ty) {
                    return un(
                        "sao chép giá trị của static có mutability bên trong (Atomic/Mutex/Cell)",
                    );
                }
                let (ptr, sty) = self.static_ref(node)?;
                let g = gty(self.db, &sty)?;
                let d = self.t();
                self.push(Inst::Load {
                    d: d.clone(),
                    ty: g,
                    ptr,
                });
                Ok((Opd::Val(d), ty))
            }
            _ => un("Const::Item không phải const/static"),
        }
    }
    fn operand(&mut self, o: &Operand) -> R<(Opd, Ty)> {
        match o {
            Operand::Copy(p) | Operand::Move(p) => {
                if self.alias.contains_key(&p.local.index()) {
                    let (_, ty) = self.place(p)?;
                    if self.has_interior_mut(&ty) {
                        // V3-10c (như codegen): sao chép bitwise Mutex/Atomic/Cell không nguyên tử
                        return un(
                            "sao chép giá trị của static có mutability bên trong (Atomic/Mutex/Cell)",
                        );
                    }
                }
                self.load(p)
            }
            Operand::Const(Const::Item { node, ty }) => self.item_const(*node, ty),
            Operand::Const(Const::Int { bits, ty }) => {
                let w = ty.bits();
                // 128 bit: `Opd::Int` mang i128 = mẫu bit bù hai (thông dịch/bộ hạ đều che theo độ rộng) — u128 > i128::MAX thành số âm
                let v = if w >= 128 {
                    *bits as i128
                } else if ty.signed() && (bits >> (w - 1)) & 1 == 1 {
                    (*bits as i128) - (1i128 << w)
                } else {
                    *bits as i128
                };
                Ok((Opd::Int(gint(*ty), v), Ty::Int(*ty)))
            }
            Operand::Const(Const::Bool(b)) => Ok((Opd::Int(G::I1, i128::from(*b)), Ty::Bool)),
            Operand::Const(Const::Float {
                text,
                ty: FloatTy::F64,
            }) => match f64_literal(text) {
                Some(b) => Ok((Opd::F64(b), Ty::Float(FloatTy::F64))),
                None => un("literal f64 không đọc được"),
            },
            Operand::Const(Const::Char(c)) => Ok((Opd::Int(G::I32, i128::from(*c)), Ty::Char)),
            Operand::Const(Const::Str(text)) => {
                // chuỗi hằng ⇒ global bất biến + con trỏ béo `{@global, len}` dựng trong slot phụ
                let bytes = text.as_bytes().to_vec();
                // V3-36a: chống va chạm băm — cùng tên nhưng khác nội dung ⇒ thêm hậu tố đếm cho tới khi trùng khớp nội dung hoặc chưa có
                let h = gt_types::fnv1a64(&bytes);
                let mut name = format!("s.{h:016x}");
                let mut k = 0u32;
                while self
                    .globals
                    .iter()
                    .any(|g| g.name == name && g.bytes != bytes)
                {
                    k += 1;
                    name = format!("s.{h:016x}.{k}");
                }
                if !self.globals.iter().any(|g| g.name == name) {
                    self.globals.push(gt_glir::Global {
                        name: name.clone(),
                        bytes: bytes.clone(),
                    });
                }
                let fat = G::Struct(vec![G::Ptr, G::I64]);
                self.extra += 1;
                let sname = format!("str{}", self.extra);
                self.aux_slots.push((sname.clone(), fat.clone()));
                let (p0, p1) = (self.t(), self.t());
                self.push(Inst::FieldPtr {
                    d: p0.clone(),
                    ty: fat.clone(),
                    ptr: Opd::Slot(sname.clone()),
                    idx: 0,
                });
                self.push(Inst::Store {
                    ty: G::Ptr,
                    val: Opd::Global(name),
                    ptr: Opd::Val(p0),
                });
                self.push(Inst::FieldPtr {
                    d: p1.clone(),
                    ty: fat.clone(),
                    ptr: Opd::Slot(sname.clone()),
                    idx: 1,
                });
                self.push(Inst::Store {
                    ty: G::I64,
                    val: Opd::Int(G::I64, bytes.len() as i128),
                    ptr: Opd::Val(p1),
                });
                let d = self.t();
                self.push(Inst::Load {
                    d: d.clone(),
                    ty: fat,
                    ptr: Opd::Slot(sname),
                });
                Ok((Opd::Val(d), Ty::Ref(false, Box::new(Ty::Str))))
            }
            // `()` không có biểu diễn: mọi chỗ ghi/truyền kiểu `()` đều bị bỏ qua (xem `store`, `Call`, `Aggregate`)
            Operand::Const(Const::Unit) => Ok((Opd::Int(G::I1, 0), Ty::Tuple(Vec::new()))),
            Operand::Const(Const::Float {
                ty: FloatTy::F32, ..
            }) => un("hằng không phải số nguyên/bool/()"),
            Operand::Const(Const::FnItem { node, generics, ty }) => {
                let inst = Instance {
                    node: *node,
                    args: generics.iter().map(|g| self.sub(g)).collect(),
                };
                let Some((name, _)) = self.cx.sig(&inst) else {
                    return un("hằng hàm ngoài tập con");
                };
                self.calls.push(inst);
                self.fn_refs.push(name.clone());
                Ok((Opd::Func(name), self.sub(ty)))
            }
        }
    }
    fn store(&mut self, dest: &Place, v: Opd, ty: &Ty) -> R<()> {
        if is_unit(ty) {
            return Ok(());
        }
        let (ptr, dty) = self.place(dest)?;
        if is_unit(&dty) {
            return Ok(());
        }
        let g = gty(self.db, &dty)?;
        self.push(Inst::Store { ty: g, val: v, ptr });
        Ok(())
    }
    fn bin(&mut self, op: GB, ty: &G, a: Opd, b: Opd) -> Opd {
        let d = self.t();
        self.push(Inst::Bin {
            d: d.clone(),
            op,
            ty: ty.clone(),
            a,
            b,
        });
        Opd::Val(d)
    }
    fn cmp(&mut self, pred: CmpPred, ty: &G, a: Opd, b: Opd) -> Opd {
        let d = self.t();
        self.push(Inst::ICmp {
            d: d.clone(),
            pred,
            ty: ty.clone(),
            a,
            b,
        });
        Opd::Val(d)
    }
    fn fbin(&mut self, op: FBinOp, a: Opd, b: Opd) -> Opd {
        let d = self.t();
        self.push(Inst::FBin {
            d: d.clone(),
            op,
            ty: G::F64,
            a,
            b,
        });
        Opd::Val(d)
    }
    fn fcmp(&mut self, pred: FCmpPred, a: Opd, b: Opd) -> Opd {
        let d = self.t();
        self.push(Inst::FCmp {
            d: d.clone(),
            pred,
            ty: G::F64,
            a,
            b,
        });
        Opd::Val(d)
    }
    fn fun(&mut self, op: FUnOp, v: Opd) -> Opd {
        let d = self.t();
        self.push(Inst::FUn {
            d: d.clone(),
            op,
            ty: G::F64,
            v,
        });
        Opd::Val(d)
    }
    fn cast(&mut self, op: CastOp, from: &G, v: Opd, to: &G) -> Opd {
        let d = self.t();
        self.push(Inst::Cast {
            d: d.clone(),
            op,
            from: from.clone(),
            v,
            to: to.clone(),
        });
        Opd::Val(d)
    }
    /// tay cầm `i32` của Arena mà `p` (kiểu `&Arena`/`&!Arena`) trỏ tới
    fn arena_handle(&mut self, p: Opd) -> Opd {
        let f = self.t();
        self.push(Inst::FieldPtr {
            d: f.clone(),
            ty: G::Struct(vec![G::I32]),
            ptr: p,
            idx: 0,
        });
        let h = self.t();
        self.push(Inst::Load {
            d: h.clone(),
            ty: G::I32,
            ptr: Opd::Val(f),
        });
        Opd::Val(h)
    }

    /// Lời gọi intrinsic runtime (callee KHÔNG có thân MIR) ⇒ `call @gritrt_*` tới một `declare` (đúng như codegen LLVM). `Ok(false)`: không phải intrinsic
    /// được hỗ trợ. Đối số được tính THEO THỨ TỰ trước khi gọi (như `vals` của codegen).
    fn runtime_call(
        &mut self,
        key: &str,
        generics: &[Ty],
        args: &[Operand],
        dest: &Place,
    ) -> R<bool> {
        match key {
            "$prelude::spawn" => self.spawn_op(generics, args)?,
            "$prelude::Arena::new" | "$prelude::Cap<Alloc>::arena" => {
                // `Cap<Alloc>::arena(&self)` = `Arena::new()` (codegen `Intr::ArenaNew`): người nhận chỉ được tính (bằng chứng quyền), không dùng
                let want = usize::from(key != "$prelude::Arena::new");
                if args.len() != want || !generics.is_empty() {
                    return un("Arena::new: sai số đối số");
                }
                if let Some(c) = args.first() {
                    let (_, tc) = self.operand(c)?;
                    if !matches!(&tc, Ty::Ref(_, i) if is_cap(self.db, i)) {
                        return un("Cap<Alloc>::arena: người nhận không phải &Cap");
                    }
                }
                let h = self.t();
                self.push(Inst::Call {
                    d: Some(h.clone()),
                    ret: G::I32,
                    callee: "gritrt_arena_new".into(),
                    args: Vec::new(),
                });
                let (ptr, dty) = self.place(dest)?;
                if !is_arena(self.db, &dty) {
                    return un("Arena::new: đích không phải Arena");
                }
                let f = self.t();
                self.push(Inst::FieldPtr {
                    d: f.clone(),
                    ty: G::Struct(vec![G::I32]),
                    ptr,
                    idx: 0,
                });
                self.push(Inst::Store {
                    ty: G::I32,
                    val: Opd::Val(h),
                    ptr: Opd::Val(f),
                });
            }
            "$prelude::Arena::alloc" => {
                let ([a, v], [t]) = (args, generics) else {
                    return un("Arena::alloc: sai số đối số");
                };
                let (pa, ta) = self.operand(a)?;
                if !matches!(&ta, Ty::Ref(_, i) if is_arena(self.db, i)) {
                    return un("Arena::alloc: người nhận không phải &Arena");
                }
                let (pv, _) = self.operand(v)?;
                let g = gty(self.db, t)?;
                let l = gt_glir::layout::layout(&g);
                let h = self.arena_handle(pa);
                let p = self.t();
                self.push(Inst::Call {
                    d: Some(p.clone()),
                    ret: G::Ptr,
                    callee: "gritrt_arena_alloc".into(),
                    args: vec![
                        h,
                        Opd::Int(G::I64, i128::from(l.size)),
                        Opd::Int(G::I64, i128::from(l.align.max(1))),
                    ],
                });
                if !is_unit(t) {
                    self.push(Inst::Store {
                        ty: g,
                        val: pv,
                        ptr: Opd::Val(p.clone()),
                    });
                }
                self.store(dest, Opd::Val(p), &Ty::Ref(false, Box::new(t.clone())))?;
            }
            "$prelude::Arena::reset" => {
                let [a] = args else {
                    return un("Arena::reset: sai số đối số");
                };
                let (pa, ta) = self.operand(a)?;
                if !matches!(&ta, Ty::Ref(true, i) if is_arena(self.db, i)) {
                    return un("Arena::reset: người nhận không phải &!Arena");
                }
                let h = self.arena_handle(pa);
                self.push(Inst::Call {
                    d: None,
                    ret: G::Void,
                    callee: "gritrt_arena_reset".into(),
                    args: vec![h],
                });
            }
            k if k.starts_with("$prelude::root_") => {
                if !args.is_empty() || !generics.is_empty() {
                    return un("root_*: sai số đối số");
                }
                let (ptr, dty) = self.place(dest)?;
                if !is_cap(self.db, &dty) {
                    return un("root_*: đích không phải Cap");
                }
                let g = gty(self.db, &dty)?;
                self.store_zero(ptr, &g)?;
            }
            k if matches!(
                k.strip_prefix("$prelude::"),
                Some("band" | "bor" | "bxor" | "bnot" | "shl" | "shr" | "rotl" | "rotr")
            ) =>
            {
                let name = &k["$prelude::".len()..];
                let mut vs = Vec::new();
                for a in args {
                    let (v, t) = self.operand(a)?;
                    if t != Ty::Int(IntTy::U32) {
                        return un("phép bit prelude trên kiểu không phải u32");
                    }
                    vs.push(v);
                }
                if !generics.is_empty() || vs.len() != if name == "bnot" { 1 } else { 2 } {
                    return un("phép bit prelude: sai số đối số");
                }
                let a = vs[0].clone();
                let g = G::I32;
                let r = match name {
                    "bnot" => self.bin(GB::Xor, &g, a, Opd::Int(G::I32, -1)),
                    "band" => self.bin(GB::And, &g, a, vs[1].clone()),
                    "bor" => self.bin(GB::Or, &g, a, vs[1].clone()),
                    "bxor" => self.bin(GB::Xor, &g, a, vs[1].clone()),
                    _ => {
                        // chốt riêng của codegen (`bit_op`: `n < 32` ⇒ abort `precondition`), ngoài Assert ⊳ ở chỗ gọi
                        let n = vs[1].clone();
                        let ok = self.cmp(CmpPred::Ult, &g, n.clone(), Opd::Int(G::I32, 32));
                        self.extra += 1;
                        let (good, bad) = (
                            format!("rt{}.ok", self.extra),
                            format!("rt{}.abort", self.extra),
                        );
                        self.finish(Term::CondBr(ok, good.clone(), bad.clone()), Some(bad));
                        self.finish(Term::Abort("precondition".into()), Some(good));
                        match name {
                            "shl" => self.bin(GB::Shl, &g, a, n),
                            "shr" => self.bin(GB::LShr, &g, a, n),
                            _ => {
                                // xoay = (a ≪ n) | (a ≫ ((32 − n) & 31)) (rotl), đối xứng cho rotr; n = 0 ⇒ a | a = a (không dịch ≥ 32)
                                let m = self.bin(GB::Sub, &g, Opd::Int(G::I32, 32), n.clone());
                                let m = self.bin(GB::And, &g, m, Opd::Int(G::I32, 31));
                                let (x, y) = if name == "rotl" {
                                    (
                                        self.bin(GB::Shl, &g, a.clone(), n),
                                        self.bin(GB::LShr, &g, a, m),
                                    )
                                } else {
                                    (
                                        self.bin(GB::LShr, &g, a.clone(), n),
                                        self.bin(GB::Shl, &g, a, m),
                                    )
                                };
                                self.bin(GB::Or, &g, x, y)
                            }
                        }
                    }
                };
                self.store(dest, r, &Ty::Int(IntTy::U32))?;
            }
            "$prelude::Cap<Out>::write_str"
            | "$prelude::Cap<Out>::write_bytes"
            | "$prelude::Cap<Out>::write_u64"
            | "$prelude::Cap<ErrOut>::write_str"
            | "$prelude::Cap<ErrOut>::write_u64"
            | "$prelude::Cap<Env>::arg"
            | "$prelude::Cap<Env>::arg_count"
            | "$prelude::Cap<Env>::var"
            | "$prelude::Cap<Fs>::read"
            | "$prelude::Cap<Fs>::open"
            | "$prelude::Cap<Fs>::write"
            | "$prelude::Cap<In>::read_all"
            | "$prelude::File::len"
            | "$prelude::File::bytes"
            | "$prelude::Host::fs" => self.io_op(key, generics, args, dest)?,
            "$prelude::Option<T0>::is_some" | "$prelude::Option<T0>::unwrap" => {
                self.option_op(key.ends_with("::unwrap"), args, dest)?;
            }
            k if k.starts_with("$prelude::Cell<") => {
                let m = k.rsplit("::").next().unwrap_or_default();
                let mut vs = Vec::new();
                for a in args {
                    vs.push(self.operand(a)?);
                }
                match (m, vs.as_slice()) {
                    ("new", [(v, tv)]) => {
                        let (ptr, dty) = self.place(dest)?;
                        if !is_cell(self.db, &dty) {
                            return un("Cell::new: đích không phải Cell");
                        }
                        let gc = gty(self.db, &dty)?;
                        if gc != G::Struct(vec![gty(self.db, tv)?]) {
                            return un("Cell::new: kiểu giá trị khác trường của Cell");
                        }
                        if !is_unit(tv) {
                            let f = self.t();
                            self.push(Inst::FieldPtr {
                                d: f.clone(),
                                ty: gc,
                                ptr,
                                idx: 0,
                            });
                            let gv = gty(self.db, tv)?;
                            self.push(Inst::Store {
                                ty: gv,
                                val: v.clone(),
                                ptr: Opd::Val(f),
                            });
                        }
                    }
                    ("get" | "set", [(p, Ty::Ref(_, inner)), rest @ ..])
                        if is_cell(self.db, inner) =>
                    {
                        let Ty::Adt(def, cargs) = &**inner else {
                            return un("Cell: người nhận lạ");
                        };
                        let [tv] = crate::variant_fields(self.db, *def, cargs, 0)
                            .map_err(Unsupported)?
                            .try_into()
                            .map_err(|_| Unsupported("Cell phải có đúng một trường".into()))?;
                        let gc = gty(self.db, inner)?;
                        let gv = gty(self.db, &tv)?;
                        let f = self.t();
                        self.push(Inst::FieldPtr {
                            d: f.clone(),
                            ty: gc,
                            ptr: p.clone(),
                            idx: 0,
                        });
                        match (m, rest) {
                            ("get", []) => {
                                if is_unit(&tv) {
                                    return Ok(true);
                                }
                                let d = self.t();
                                self.push(Inst::Load {
                                    d: d.clone(),
                                    ty: gv,
                                    ptr: Opd::Val(f),
                                });
                                self.store(dest, Opd::Val(d), &tv)?;
                            }
                            ("set", [(v, t2)]) if gty(self.db, t2)? == gv => {
                                if !is_unit(&tv) {
                                    self.push(Inst::Store {
                                        ty: gv,
                                        val: v.clone(),
                                        ptr: Opd::Val(f),
                                    });
                                }
                            }
                            _ => return un("Cell::get/set: sai đối số"),
                        }
                    }
                    _ => return un("Cell: thao tác/đối số lạ"),
                }
            }
            k if k.starts_with("$prelude::Atomic<") => {
                let m = k.rsplit("::").next().unwrap_or_default();
                self.atomic_op(m, generics, args, dest)?;
            }
            k if k.starts_with("$prelude::Mutex<") => {
                let m = k.rsplit("::").next().unwrap_or_default();
                self.mutex_op(m, args, dest)?;
            }
            k if k.starts_with("$prelude::f64::") || k.ends_with("core::f64_from_bits") => {
                let m = k.rsplit("::").next().unwrap_or_default();
                let mut vs = Vec::new();
                for a in args {
                    vs.push(self.operand(a)?);
                }
                if !generics.is_empty() {
                    return un("f64: đối số kiểu lạ");
                }
                self.f64_op(m, &vs, dest)?;
            }
            k if k.starts_with("$prelude::Text::")
                || matches!(k, "$prelude::str::slice" | "$prelude::str::as_bytes") =>
            {
                let m = k.rsplit("::").next().unwrap_or_default();
                let mut vs = Vec::new();
                for a in args {
                    vs.push(self.operand(a)?);
                }
                if !generics.is_empty() {
                    return un("Text/str: đối số kiểu lạ");
                }
                if k.starts_with("$prelude::str::") {
                    self.str_op(m, &vs, dest)?;
                } else {
                    self.text_op(m, &vs, dest)?;
                }
            }
            k if k.starts_with("$prelude::Secret<") => {
                let m = k.rsplit("::").next().unwrap_or_default();
                let [t] = generics else {
                    return un("Secret: sai số đối số kiểu");
                };
                // V3-14b (quyết định Opus 2026-12-01): `declassify` đọc trường 0 THẲNG từ chỗ nguồn (chỗ đó bị MIR `Wipe` sau move) — không chép
                // cả Secret vào ô phụ không bao giờ được xoá
                if m == "declassify" {
                    self.declassify_in_place(t, args, dest)?;
                } else {
                    let mut vs = Vec::new();
                    for a in args {
                        vs.push(self.operand(a)?);
                    }
                    self.secret_op(m, t, &vs, dest)?;
                }
            }
            k if k.starts_with("$prelude::Owned<") => {
                let m = k.rsplit("::").next().unwrap_or_default();
                let mut vs = Vec::new();
                for a in args {
                    vs.push(self.operand(a)?);
                }
                let [t] = generics else {
                    return un("Owned: sai số đối số kiểu");
                };
                self.owned_op(m, t, &vs, dest)?;
            }
            k if k.starts_with("$prelude::Vec<") => {
                let m = k.rsplit("::").next().unwrap_or_default();
                let mut vs = Vec::new();
                for a in args {
                    vs.push(self.operand(a)?);
                }
                if generics.len() != 1 {
                    return un("Vec: sai số đối số kiểu");
                }
                self.vec_op(m, &vs, dest)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// I/O qua capability, đợt W1 (ADR-P2-13 §3.1): `Cap<Out>::{write_str, write_bytes, write_u64}` ⇒ `gritrt_write_{str,u64}`, `Cap<ErrOut>::{write_str,
    /// write_u64}` ⇒ `gritrt_ewrite_*`, `Cap<Env>::arg_count` ⇒ `gritrt_arg_count`, `Cap<Env>::arg(i)` ⇒ `gritrt_arg_ptr(i)` rồi `gritrt_arg_len(i)` (đúng thứ tự
    /// của `Intr::EnvArg`; `i` ngoài khoảng ⇒ runtime abort ở lời gọi đầu). Mọi đối số (kể cả `&Cap`, bằng chứng quyền) được tính THEO THỨ TỰ trước lời gọi như `vals`
    /// của codegen; kiểu đối số được kiểm (sai ⇒ không hạ, fail-closed).
    fn io_op(&mut self, key: &str, generics: &[Ty], args: &[Operand], dest: &Place) -> R<()> {
        if !generics.is_empty() {
            return un("Cap I/O: đối số kiểu lạ");
        }
        let mut vs = Vec::new();
        for a in args {
            vs.push(self.operand(a)?);
        }
        // `Host::fs()` không có người nhận: tạo `Cap<Fs>` ZERO như `root_*`
        if key == "$prelude::Host::fs" {
            if !vs.is_empty() {
                return un("Host::fs: sai số đối số");
            }
            let (ptr, dty) = self.place(dest)?;
            if !is_cap(self.db, &dty) {
                return un("Host::fs: đích không phải Cap");
            }
            let g = gty(self.db, &dty)?;
            return self.store_zero(ptr, &g);
        }
        let Some((rcv, rest)) = vs.split_first() else {
            return un("Cap I/O: thiếu người nhận");
        };
        // `File::len/bytes(&File)`: tay cầm `i32` nằm ở con trỏ người nhận (như `Intr::FileLen/FileBytes`: nạp i32 rồi `file_len`, thêm `file_ptr`)
        if matches!(key, "$prelude::File::len" | "$prelude::File::bytes") {
            if !rest.is_empty()
                || !matches!(&rcv.1, Ty::Ref(_, i) if matches!(&**i, Ty::Adt(d, a) if a.is_empty() && plain_struct(self.db, d)))
            {
                return un("File: người nhận không phải &File");
            }
            let h = self.load_val(G::I32, rcv.0.clone());
            let Some(l) = self.io_call("gritrt_file_len", G::I64, vec![h.clone()]) else {
                return un("File::len: không có kết quả");
            };
            if key.ends_with("::len") {
                return self.store(dest, l, &Ty::Int(IntTy::Usize));
            }
            let Some(p) = self.io_call("gritrt_file_ptr", G::Ptr, vec![h]) else {
                return un("File::bytes: không có kết quả");
            };
            return self.store_fat(dest, p, l);
        }
        if !matches!(&rcv.1, Ty::Ref(_, i) if is_cap(self.db, i)) {
            return un("Cap I/O: người nhận không phải &Cap");
        }
        let u8s = Ty::Ref(false, Box::new(Ty::Slice(Box::new(Ty::Int(IntTy::U8)))));
        let strr = Ty::Ref(false, Box::new(Ty::Str));
        let call = |me: &mut Self, callee: &str, ret: G, a: Vec<Opd>| -> Option<Opd> {
            let d = (ret != G::Void).then(|| me.t());
            me.push(Inst::Call {
                d: d.clone(),
                ret,
                callee: callee.to_string(),
                args: a,
            });
            d.map(Opd::Val)
        };
        match (key, rest) {
            ("$prelude::Cap<Out>::write_str", [(s, t)]) if *t == strr => {
                let (p, n) = self.split_fat(s.clone());
                call(self, "gritrt_write_str", G::Void, vec![p, n]);
            }
            ("$prelude::Cap<Out>::write_bytes", [(s, t)]) if *t == u8s => {
                let (p, n) = self.split_fat(s.clone());
                call(self, "gritrt_write_str", G::Void, vec![p, n]);
            }
            ("$prelude::Cap<ErrOut>::write_str", [(s, t)]) if *t == strr => {
                let (p, n) = self.split_fat(s.clone());
                call(self, "gritrt_ewrite_str", G::Void, vec![p, n]);
            }
            ("$prelude::Cap<Out>::write_u64", [(n, Ty::Int(IntTy::U64))]) => {
                call(self, "gritrt_write_u64", G::Void, vec![n.clone()]);
            }
            ("$prelude::Cap<ErrOut>::write_u64", [(n, Ty::Int(IntTy::U64))]) => {
                call(self, "gritrt_ewrite_u64", G::Void, vec![n.clone()]);
            }
            ("$prelude::Cap<Env>::arg_count", []) => {
                let Some(c) = call(self, "gritrt_arg_count", G::I64, Vec::new()) else {
                    return un("arg_count: không có kết quả");
                };
                self.store(dest, c, &Ty::Int(IntTy::Usize))?;
            }
            ("$prelude::Cap<Env>::arg", [(i, Ty::Int(IntTy::Usize))]) => {
                let (Some(p), Some(n)) = (
                    call(self, "gritrt_arg_ptr", G::Ptr, vec![i.clone()]),
                    call(self, "gritrt_arg_len", G::I64, vec![i.clone()]),
                ) else {
                    return un("arg: không có kết quả");
                };
                self.store_fat(dest, p, n)?;
            }
            ("$prelude::Cap<Fs>::read", [(s, t)]) if *t == strr => {
                let (p, n) = self.split_fat(s.clone());
                let Some(h) = self.io_call("gritrt_fs_read", G::I32, vec![p, n]) else {
                    return un("Fs::read: không có kết quả");
                };
                let (ptr, dty) = self.place(dest)?;
                if !matches!(&dty, Ty::Adt(d, a) if a.is_empty() && plain_struct(self.db, d)) {
                    return un("Fs::read: đích không phải File");
                }
                let g = gty(self.db, &dty)?;
                let f0 = self.vec_field(&g, &ptr, 0);
                self.push(Inst::Store {
                    ty: G::I32,
                    val: h,
                    ptr: f0,
                });
            }
            ("$prelude::Cap<Fs>::open", [(s, t)]) if *t == strr => {
                let (p, n) = self.split_fat(s.clone());
                let Some(h) = self.io_call("gritrt_fs_open", G::I32, vec![p, n]) else {
                    return un("Fs::open: không có kết quả");
                };
                self.io_result(dest, h, true)?;
            }
            ("$prelude::Cap<Fs>::write", [(p, tp), (d, td)]) if *tp == strr && *td == u8s => {
                let (pp, pn) = self.split_fat(p.clone());
                let (dp, dn) = self.split_fat(d.clone());
                let Some(h) = self.io_call("gritrt_fs_write", G::I32, vec![pp, pn, dp, dn]) else {
                    return un("Fs::write: không có kết quả");
                };
                self.io_result(dest, h, false)?;
            }
            ("$prelude::Cap<In>::read_all", []) => {
                let Some(h) = self.io_call("gritrt_stdin_read", G::I32, Vec::new()) else {
                    return un("In::read_all: không có kết quả");
                };
                self.io_result(dest, h, true)?;
            }
            ("$prelude::Cap<Env>::var", [(s, t)]) if *t == strr => {
                let (p, n) = self.split_fat(s.clone());
                let Some(h) = self.io_call("gritrt_env_var", G::I32, vec![p, n]) else {
                    return un("Env::var: không có kết quả");
                };
                self.env_var_option(dest, h)?;
            }
            _ => return un(format!("{key}: đối số lạ")),
        }
        Ok(())
    }

    /// lời gọi hàm runtime; trả `Some(giá trị)` nếu `ret` không phải `void`
    fn io_call(&mut self, callee: &str, ret: G, a: Vec<Opd>) -> Option<Opd> {
        let d = (ret != G::Void).then(|| self.t());
        self.push(Inst::Call {
            d: d.clone(),
            ret,
            callee: callee.to_string(),
            args: a,
        });
        d.map(Opd::Val)
    }

    /// `Result<File, IoError>` (hoặc `Result<(), IoError>` khi `file_payload = false`) từ mã trả về `h` (như `io_result` của codegen): `h ≥ 0` ⇒ `Ok(File{h})`; `h < 0` ⇒ `Err(IoError)` với
    /// biến thể thứ `−(h+1)` (NotFound, Denied, Invalid, Other). Thẻ ở trường 0 (i64), tải trọng ở trường 1 — như `f64::to_i64`.
    fn io_result(&mut self, dest: &Place, h: Opd, file_payload: bool) -> R<()> {
        let (ptr, dty) = self.place(dest)?;
        let Ty::Adt(def, targs) = &dty else {
            return un("hàm I/O không trả Result");
        };
        let ge = gty(self.db, &dty)?;
        let variant = |me: &Self, v: usize| -> R<(G, Vec<Ty>)> {
            let fs = crate::variant_fields(me.db, *def, targs, v).map_err(Unsupported)?;
            let g = G::Struct(fs.iter().map(|t| gty(me.db, t)).collect::<R<Vec<_>>>()?);
            Ok((g, fs))
        };
        let ((okg, okf), (errg, errf)) = (variant(self, 0)?, variant(self, 1)?);
        let (Some(file_ty), Some(ioe_ty)) = (okf.first(), errf.first()) else {
            return un("Result<File, IoError>: biến thể thiếu trường");
        };
        let ioeg = gty(self.db, ioe_ty)?;
        // `file_payload = false` (`Cap<Fs>::write` ⇒ `Result<(), IoError>`): `Ok` chỉ có thẻ, không tải trọng (như `io_result` của codegen)
        let fileg = if file_payload {
            gty(self.db, file_ty)?
        } else {
            G::Struct(Vec::new())
        };
        let ok = self.cmp(CmpPred::Sge, &G::I32, h.clone(), Opd::Int(G::I32, 0));
        self.extra += 1;
        let k = self.extra;
        let (yes, no, end) = (
            format!("rt{k}.iok"),
            format!("rt{k}.ierr"),
            format!("rt{k}.iend"),
        );
        self.finish(Term::CondBr(ok, yes.clone(), no.clone()), Some(yes));
        let tag = self.vec_field(&ge, &ptr, 0);
        self.push(Inst::Store {
            ty: G::I64,
            val: Opd::Int(G::I64, 0),
            ptr: tag,
        });
        if file_payload {
            let pay = self.vec_field(&ge, &ptr, 1);
            let vp = self.vec_field(&okg, &pay, 0);
            let fp = self.vec_field(&fileg, &vp, 0);
            self.push(Inst::Store {
                ty: G::I32,
                val: h.clone(),
                ptr: fp,
            });
        }
        self.finish(Term::Br(end.clone()), Some(no));
        let tag = self.vec_field(&ge, &ptr, 0);
        self.push(Inst::Store {
            ty: G::I64,
            val: Opd::Int(G::I64, 1),
            ptr: tag,
        });
        let pay = self.vec_field(&ge, &ptr, 1);
        let ep = self.vec_field(&errg, &pay, 0);
        let etag = self.vec_field(&ioeg, &ep, 0);
        let neg = self.bin(GB::Sub, &G::I32, Opd::Int(G::I32, 0), h);
        let kk = self.bin(GB::Sub, &G::I32, neg, Opd::Int(G::I32, 1));
        let k64 = self.cast(CastOp::ZExt, &G::I32, kk, &G::I64);
        self.push(Inst::Store {
            ty: G::I64,
            val: k64,
            ptr: etag,
        });
        self.finish(Term::Br(end.clone()), Some(end));
        Ok(())
    }

    /// `Option<&str>` từ tay cầm `h` của `gritrt_env_var` (như `env_var_option` của codegen): `h ≥ 0` ⇒ `Some(file_ptr(h), file_len(h))` (độ dài gọi TRƯỚC con trỏ), ngược lại `None`.
    fn env_var_option(&mut self, dest: &Place, h: Opd) -> R<()> {
        let (ptr, dty) = self.place(dest)?;
        let Ty::Adt(def, targs) = &dty else {
            return un("Env::var không trả Option");
        };
        let ge = gty(self.db, &dty)?;
        let somef = crate::variant_fields(self.db, *def, targs, 1).map_err(Unsupported)?;
        let [view_ty] = somef.as_slice() else {
            return un("Option::Some phải chứa đúng một trường");
        };
        if !matches!(view_ty, Ty::Ref(_, i) if matches!(**i, Ty::Str)) {
            return un("Env::var: Some không chứa &str");
        }
        let somg = G::Struct(vec![gty(self.db, view_ty)?]);
        let fat = G::Struct(vec![G::Ptr, G::I64]);
        let ok = self.cmp(CmpPred::Sge, &G::I32, h.clone(), Opd::Int(G::I32, 0));
        self.extra += 1;
        let k = self.extra;
        let (yes, no, end) = (
            format!("rt{k}.esome"),
            format!("rt{k}.enone"),
            format!("rt{k}.eend"),
        );
        self.finish(Term::CondBr(ok, yes.clone(), no.clone()), Some(yes));
        let (Some(l), Some(p)) = (
            self.io_call("gritrt_file_len", G::I64, vec![h.clone()]),
            self.io_call("gritrt_file_ptr", G::Ptr, vec![h]),
        ) else {
            return un("Env::var: không có kết quả");
        };
        let tag = self.vec_field(&ge, &ptr, 0);
        self.push(Inst::Store {
            ty: G::I64,
            val: Opd::Int(G::I64, 1),
            ptr: tag,
        });
        let pay = self.vec_field(&ge, &ptr, 1);
        let vp = self.vec_field(&somg, &pay, 0);
        let f0 = self.vec_field(&fat, &vp, 0);
        self.push(Inst::Store {
            ty: G::Ptr,
            val: p,
            ptr: f0,
        });
        let f1 = self.vec_field(&fat, &vp, 1);
        self.push(Inst::Store {
            ty: G::I64,
            val: l,
            ptr: f1,
        });
        self.finish(Term::Br(end.clone()), Some(no));
        let tag = self.vec_field(&ge, &ptr, 0);
        self.push(Inst::Store {
            ty: G::I64,
            val: Opd::Int(G::I64, 0),
            ptr: tag,
        });
        self.finish(Term::Br(end.clone()), Some(end));
        Ok(())
    }

    /// `Atomic<T>::*` như `Intr::Atomic*` của codegen (T số nguyên ≤ 64 bit; thứ tự bộ nhớ phải là HẰNG — `ord_const`): `new` ghi trường 0;
    /// `load/store` ⇒ `atomicload/atomicstore`; `swap/fetch_add/fetch_sub` ⇒ `atomicrmw xchg/add/sub` (trả cũ); `compare_exchange(cur, new, s, f)` ⇒
    /// `cmpxchg` (trả cũ) + `Result<T,T>`: thẻ = cũ ≠ cur (Ok = 0, Err = 1), payload = cũ. Thứ tự không hợp lệ cho lệnh (load Release…) ⇒ không hạ.
    fn atomic_op(&mut self, m: &str, generics: &[Ty], args: &[Operand], dest: &Place) -> R<()> {
        let [t] = generics else {
            return un("Atomic: sai số đối số kiểu");
        };
        let Ty::Int(it) = t else {
            return un("Atomic<T>: T không phải số nguyên");
        };
        if it.bits() > 64 {
            return un("Atomic 128 bit");
        }
        let g = gint(*it);
        if m == "new" {
            let [v] = args else {
                return un("Atomic::new: sai số đối số");
            };
            let (v, _) = self.operand(v)?;
            let (ptr, dty) = self.place(dest)?;
            if !is_lang(self.db, &dty, gt_types::Lang::Atomic) {
                return un("Atomic::new: đích không phải Atomic");
            }
            let f = self.vec_field(&G::Struct(vec![g.clone()]), &ptr, 0);
            self.push(Inst::Store {
                ty: g,
                val: v,
                ptr: f,
            });
            return Ok(());
        }
        let Some(recv) = args.first() else {
            return un("Atomic: thiếu người nhận");
        };
        let (pa, ta) = self.operand(recv)?;
        if !matches!(&ta, Ty::Ref(_, i) if is_lang(self.db, i, gt_types::Lang::Atomic)) {
            return un("Atomic: người nhận không phải &Atomic");
        }
        let slot = self.vec_field(&G::Struct(vec![g.clone()]), &pa, 0);
        let ord = |i: usize| ord_const(self.db, self.body, args.get(i)?);
        let d = self.t();
        match (m, args.len()) {
            ("load", 2) => {
                let o = ord(1).ok_or_else(|| Unsupported("Atomic: thứ tự không hằng".into()))?;
                if matches!(o, AtomicOrd::Release | AtomicOrd::AcqRel) {
                    return un("atomicload Release/AcqRel");
                }
                self.push(Inst::AtomicLoad {
                    d: d.clone(),
                    ord: o,
                    ty: g,
                    ptr: slot,
                });
                self.store(dest, Opd::Val(d), t)
            }
            ("store", 3) => {
                let o = ord(2).ok_or_else(|| Unsupported("Atomic: thứ tự không hằng".into()))?;
                if matches!(o, AtomicOrd::Acquire | AtomicOrd::AcqRel) {
                    return un("atomicstore Acquire/AcqRel");
                }
                let (v, _) = self.operand(&args[1])?;
                self.push(Inst::AtomicStore {
                    ord: o,
                    ty: g,
                    val: v,
                    ptr: slot,
                });
                Ok(())
            }
            ("swap" | "fetch_add" | "fetch_sub", 3) => {
                let o = ord(2).ok_or_else(|| Unsupported("Atomic: thứ tự không hằng".into()))?;
                let (v, _) = self.operand(&args[1])?;
                let op = if m == "swap" {
                    RmwOp::Xchg
                } else if m == "fetch_add" {
                    RmwOp::Add
                } else {
                    RmwOp::Sub
                };
                self.push(Inst::AtomicRmw {
                    d: d.clone(),
                    op,
                    ord: o,
                    ty: g,
                    ptr: slot,
                    val: v,
                });
                self.store(dest, Opd::Val(d), t)
            }
            ("compare_exchange", 5) => {
                let (Some(s), Some(f)) = (ord(3), ord(4)) else {
                    return un("Atomic: thứ tự không hằng");
                };
                if matches!(f, AtomicOrd::Release | AtomicOrd::AcqRel) {
                    return un("cmpxchg: thứ tự thất bại Release/AcqRel");
                }
                let (cur, _) = self.operand(&args[1])?;
                let (new, _) = self.operand(&args[2])?;
                self.push(Inst::CmpXchg {
                    d: d.clone(),
                    succ: s,
                    fail: f,
                    ty: g.clone(),
                    ptr: slot,
                    cmp: cur.clone(),
                    new,
                });
                let (ptr, dty) = self.place(dest)?;
                // đích `Result<T, T>`: Ok(cũ) = biến thể 0 khi thành công, Err(cũ) = 1
                let Ty::Adt(rd, rargs) = &dty else {
                    return un("compare_exchange: đích không phải Result");
                };
                for v in 0..2 {
                    let fs = crate::variant_fields(self.db, *rd, rargs, v).map_err(Unsupported)?;
                    if fs.as_slice() != [t.clone()] {
                        return un("compare_exchange: Result<T, T> lạ");
                    }
                }
                let ge = gty(self.db, &dty)?;
                let ne = self.cmp(CmpPred::Ne, &g, Opd::Val(d.clone()), cur);
                let tag = self.cast(CastOp::ZExt, &G::I1, ne, &G::I64);
                let tp = self.vec_field(&ge, &ptr, 0);
                self.push(Inst::Store {
                    ty: G::I64,
                    val: tag,
                    ptr: tp,
                });
                let pay = self.vec_field(&ge, &ptr, 1);
                let vp = self.vec_field(&G::Struct(vec![g.clone()]), &pay, 0);
                self.push(Inst::Store {
                    ty: g,
                    val: Opd::Val(d),
                    ptr: vp,
                });
                Ok(())
            }
            _ => un(format!("Atomic::{m}: thao tác/đối số lạ")),
        }
    }

    /// `$prelude::spawn(f, a)` (ADR-P2-13 §4.2): `f` PHẢI là hằng hàm (`Const::FnItem`; `f` động ⇒ không hạ) với instance `I` có chữ ký `(A) → ()` trong tập con.
    /// Hạ: `%box = gritrt_alloc(cỡ A)` (A đơn vị ⇒ cỡ 0); `store A a, %box` (bỏ nếu đơn vị); `gritrt_spawn(fn @bước-đệm(I), %box)`; đích `()` không ghi.
    /// Bước đệm do `lower_module` phát (một mỗi instance); GLIR không có gọi gián tiếp nên địa chỉ hàm chỉ là đối số 0 của `gritrt_spawn` (G0113/G0114).
    fn spawn_op(&mut self, generics: &[Ty], args: &[Operand]) -> R<()> {
        let [
            Operand::Const(Const::FnItem {
                node, generics: fg, ..
            }),
            a,
        ] = args
        else {
            return un("spawn: f không phải hằng hàm");
        };
        let [ta] = generics else {
            return un("spawn: sai số đối số kiểu");
        };
        let inst = Instance {
            node: *node,
            args: fg.iter().map(|g| self.sub(g)).collect(),
        };
        let Some((name, rty)) = self.cx.sig(&inst) else {
            return un("spawn: hàm ngoài tập con");
        };
        // chữ ký của worker phải đúng `(A) → ()`: một tham số kiểu A (sau khi thế), không trả giá trị
        let Some(wb) = self.cx.bodies.get(node) else {
            return un("spawn: không có thân của worker");
        };
        let ps = self.db.fn_params(wb.sig_node);
        let wsub = |t: &Ty| subst_inst(t, &ps, &inst.args);
        if wb.arg_count != 1 || wsub(&wb.locals[1].ty) != *ta || !is_unit(&rty) {
            return un("spawn: worker không có chữ ký (A) → ()");
        }
        let (v, tv) = self.operand(a)?;
        if tv != *ta {
            return un("spawn: kiểu đối số khác A");
        }
        let unit = is_unit(ta);
        let ga = if unit { None } else { Some(gty(self.db, ta)?) };
        let size = ga.as_ref().map_or(0, |g| gt_glir::layout::layout(g).size);
        let bx = self.t();
        self.push(Inst::Call {
            d: Some(bx.clone()),
            ret: G::Ptr,
            callee: "gritrt_alloc".into(),
            args: vec![Opd::Int(G::I64, i128::from(size))],
        });
        if let Some(g) = &ga {
            self.push(Inst::Store {
                ty: g.clone(),
                val: v,
                ptr: Opd::Val(bx.clone()),
            });
        }
        self.push(Inst::Call {
            d: None,
            ret: G::Void,
            callee: "gritrt_spawn".into(),
            args: vec![Opd::Func(format!("{TRAMP_PENDING}{name}")), Opd::Val(bx)],
        });
        self.calls.push(inst);
        let t = Tramp {
            callee: name,
            a: ga,
            wipe: self.db.secret_used && self.db.contains_secret(ta),
        };
        if !self.tramps.contains(&t) {
            self.tramps.push(t);
        }
        Ok(())
    }

    /// `Mutex<T, L>::*` như `Intr::Mutex*` của codegen: `new(v)` ⇒ `{v, khoá = 0}`; `with(&m, f, a)` ⇒ `gritrt_mutex_lock(&khoá)`, gọi `f(&!m.v, a)`,
    /// `gritrt_mutex_unlock(&khoá)`. GLIR KHÔNG có gọi gián tiếp: `f` phải là HẰNG hàm (`Const::FnItem`) ⇒ gọi TRỰC TIẾP instance của nó (codegen gọi
    /// gián tiếp qua con trỏ hàm cùng đích); `f` là giá trị hàm động ⇒ không hạ (fail-closed).
    fn mutex_op(&mut self, m: &str, args: &[Operand], dest: &Place) -> R<()> {
        match (m, args) {
            ("new", [v]) => {
                let (v, tv) = self.operand(v)?;
                let (ptr, dty) = self.place(dest)?;
                if !is_lang(self.db, &dty, gt_types::Lang::Mutex) {
                    return un("Mutex::new: đích không phải Mutex");
                }
                let gm = gty(self.db, &dty)?;
                if !is_unit(&tv) {
                    let gv = gty(self.db, &tv)?;
                    let f0 = self.vec_field(&gm, &ptr, 0);
                    self.push(Inst::Store {
                        ty: gv,
                        val: v,
                        ptr: f0,
                    });
                }
                let f1 = self.vec_field(&gm, &ptr, 1);
                self.push(Inst::Store {
                    ty: G::I64,
                    val: Opd::Int(G::I64, 0),
                    ptr: f1,
                });
                Ok(())
            }
            (
                "with",
                [
                    recv,
                    Operand::Const(Const::FnItem { node, generics, .. }),
                    a,
                ],
            ) => {
                let (pm, tm) = self.operand(recv)?;
                let Ty::Ref(_, mty) = &tm else {
                    return un("Mutex::with: người nhận không phải &Mutex");
                };
                if !is_lang(self.db, mty, gt_types::Lang::Mutex) {
                    return un("Mutex::with: người nhận không phải &Mutex");
                }
                let gm = gty(self.db, mty)?;
                let inst = Instance {
                    node: *node,
                    args: generics.iter().map(|g| self.sub(g)).collect(),
                };
                let Some((name, rty)) = self.cx.sig(&inst) else {
                    return un("Mutex::with: hàm ngoài tập con");
                };
                self.calls.push(inst);
                let (av, ta) = self.operand(a)?;
                let lock = self.vec_field(&gm, &pm, 1);
                let val = self.vec_field(&gm, &pm, 0);
                self.push(Inst::Call {
                    d: None,
                    ret: G::Void,
                    callee: "gritrt_mutex_lock".into(),
                    args: vec![lock.clone()],
                });
                let mut cargs = vec![val];
                if !is_unit(&ta) {
                    cargs.push(av);
                }
                let r = if is_unit(&rty) {
                    self.push(Inst::Call {
                        d: None,
                        ret: G::Void,
                        callee: name,
                        args: cargs,
                    });
                    None
                } else {
                    let d = self.t();
                    self.push(Inst::Call {
                        d: Some(d.clone()),
                        ret: gty(self.db, &rty)?,
                        callee: name,
                        args: cargs,
                    });
                    Some(Opd::Val(d))
                };
                self.push(Inst::Call {
                    d: None,
                    ret: G::Void,
                    callee: "gritrt_mutex_unlock".into(),
                    args: vec![lock],
                });
                if let Some(r) = r {
                    self.store(dest, r, &rty)?;
                }
                Ok(())
            }
            _ => un(format!(
                "Mutex::{m}: thao tác/đối số lạ (f phải là hằng hàm)"
            )),
        }
    }

    /// `f64::{sqrt, is_nan, to_bits, to_i64}` và `core::f64_from_bits` như `Intr::F64*` của codegen: `sqrt` ⇒ `funop fsqrt`; `is_nan` ⇒ `fcmp uno x, x`;
    /// `to_bits`/`from_bits` ⇒ `bitcast`; `to_i64` ⇒ `Some(fptosi x)` CHỈ khi `−2^63 ≤ x < 2^63` (so sánh CÓ THỨ TỰ ⇒ NaN/±∞ ra `None`), không thì `None`.
    fn f64_op(&mut self, m: &str, vs: &[(Opd, Ty)], dest: &Place) -> R<()> {
        let f = Ty::Float(FloatTy::F64);
        match (m, vs) {
            ("sqrt", [(x, t)]) if *t == f => {
                let r = self.fun(FUnOp::Sqrt, x.clone());
                self.store(dest, r, &f)
            }
            ("is_nan", [(x, t)]) if *t == f => {
                let r = self.fcmp(FCmpPred::Uno, x.clone(), x.clone());
                self.store(dest, r, &Ty::Bool)
            }
            ("to_bits", [(x, t)]) if *t == f => {
                let r = self.cast(CastOp::BitCast, &G::F64, x.clone(), &G::I64);
                self.store(dest, r, &Ty::Int(IntTy::U64))
            }
            ("f64_from_bits", [(x, Ty::Int(IntTy::U64))]) => {
                let r = self.cast(CastOp::BitCast, &G::I64, x.clone(), &G::F64);
                self.store(dest, r, &f)
            }
            ("to_i64", [(x, t)]) if *t == f => {
                let (ptr, dty) = self.place(dest)?;
                // đích `Option<i64>`: biến thể 1 = `Some(i64)`
                let Ty::Adt(od, oargs) = &dty else {
                    return un("f64::to_i64: đích không phải Option");
                };
                let some = crate::variant_fields(self.db, *od, oargs, 1).map_err(Unsupported)?;
                if some.as_slice() != [Ty::Int(IntTy::I64)] {
                    return un("f64::to_i64: Some phải chứa đúng một i64");
                }
                let ge = gty(self.db, &dty)?;
                let ge_ = self.fcmp(
                    FCmpPred::Oge,
                    x.clone(),
                    Opd::F64((-9_223_372_036_854_775_808.0f64).to_bits()),
                );
                let lt = self.fcmp(
                    FCmpPred::Olt,
                    x.clone(),
                    Opd::F64(9_223_372_036_854_775_808.0f64.to_bits()),
                );
                let inr = self.bin(GB::And, &G::I1, ge_, lt);
                self.extra += 1;
                let k = self.extra;
                let (yes, no, end) = (
                    format!("rt{k}.some"),
                    format!("rt{k}.none"),
                    format!("rt{k}.end"),
                );
                self.finish(Term::CondBr(inr, yes.clone(), no.clone()), Some(yes));
                let tag = self.vec_field(&ge, &ptr, 0);
                self.push(Inst::Store {
                    ty: G::I64,
                    val: Opd::Int(G::I64, 1),
                    ptr: tag,
                });
                let pay = self.vec_field(&ge, &ptr, 1);
                let vp = self.vec_field(&G::Struct(vec![G::I64]), &pay, 0);
                let iv = self.cast(CastOp::FPToSI, &G::F64, x.clone(), &G::I64);
                self.push(Inst::Store {
                    ty: G::I64,
                    val: iv,
                    ptr: vp,
                });
                self.finish(Term::Br(end.clone()), Some(no));
                let tag = self.vec_field(&ge, &ptr, 0);
                self.push(Inst::Store {
                    ty: G::I64,
                    val: Opd::Int(G::I64, 0),
                    ptr: tag,
                });
                self.finish(Term::Br(end.clone()), Some(end));
                Ok(())
            }
            _ => un(format!("f64::{m}: thao tác/đối số lạ")),
        }
    }

    /// trường `idx` của `Vec` mà `p` trỏ tới (kiểu GLIR `gv` của Vec)
    fn vec_field(&mut self, gv: &G, p: &Opd, idx: u32) -> Opd {
        let d = self.t();
        self.push(Inst::FieldPtr {
            d: d.clone(),
            ty: gv.clone(),
            ptr: p.clone(),
            idx,
        });
        Opd::Val(d)
    }

    fn load_val(&mut self, ty: G, ptr: Opd) -> Opd {
        let d = self.t();
        self.push(Inst::Load {
            d: d.clone(),
            ty,
            ptr,
        });
        Opd::Val(d)
    }

    /// `ok` sai ⇒ khối riêng `abort <kind>` (chốt của codegen ngoài `Assert` của MIR, vd `guard(…, OVERFLOW)` của `Vec::push`)
    fn guard(&mut self, ok: Opd, kind: &str) {
        self.extra += 1;
        let (good, bad) = (
            format!("rt{}.ok", self.extra),
            format!("rt{}.abort", self.extra),
        );
        self.finish(Term::CondBr(ok, good.clone(), bad.clone()), Some(bad));
        self.finish(Term::Abort(kind.into()), Some(good));
    }

    /// `¬o` (i1); hằng thì gấp
    fn not_i1(&mut self, o: Opd) -> Opd {
        match o {
            Opd::Int(_, v) => Opd::Int(G::I1, (v & 1) ^ 1),
            o => self.bin(GB::Xor, &G::I1, o, Opd::Int(G::I1, 1)),
        }
    }

    /// `(a·b mod 2^64, tràn u64)` bằng nhân 128 bit (thay cho `llvm.umul.with.overflow.i64` của codegen)
    fn umul_ovf(&mut self, a: Opd, b: Opd) -> (Opd, Opd) {
        // hai hằng: gấp ngay như IRBuilder của LLVM, để nhánh abort chết ở cả hai phía của chốt đếm abort (FB-GLIR-RESERVE-1)
        if let (Opd::Int(_, x), Opd::Int(_, y)) = (&a, &b)
            && let (Ok(x), Ok(y)) = (u64::try_from(*x), u64::try_from(*y))
        {
            let (r, o) = x.overflowing_mul(y);
            return (
                Opd::Int(G::I64, i128::from(r)),
                Opd::Int(G::I1, i128::from(o)),
            );
        }
        let wa = self.cast(CastOp::ZExt, &G::I64, a, &G::I128);
        let wb = self.cast(CastOp::ZExt, &G::I64, b, &G::I128);
        let wm = self.bin(GB::Mul, &G::I128, wa, wb);
        let r = self.cast(CastOp::Trunc, &G::I128, wm.clone(), &G::I64);
        let back = self.cast(CastOp::ZExt, &G::I64, r.clone(), &G::I128);
        let o = self.cmp(CmpPred::Ne, &G::I128, back, wm);
        (r, o)
    }

    /// `vec_grow_to` của codegen: cấp khối MỚI `ncap·size` byte trong Arena của Vec (tràn ⇒ abort `overflow`), sao chép `len` phần tử cũ
    /// (VÒNG LẶP từng phần tử thay cho `memcpy`), rồi `ptr ← mới`, `cap ← ncap`.
    fn vec_grow_to(&mut self, gv: &G, base: &Opd, ncap: Opd, ge: &G, unit: bool) {
        let l = gt_glir::layout::layout(ge);
        let lp = self.vec_field(gv, base, 2);
        let len = self.load_val(G::I64, lp);
        let (bytes, o) = self.umul_ovf(ncap.clone(), Opd::Int(G::I64, i128::from(l.size)));
        let ok = self.not_i1(o);
        self.guard(ok, "overflow");
        let ap = self.vec_field(gv, base, 0);
        let ar = self.load_val(G::Ptr, ap);
        let h = self.arena_handle(ar);
        let np = self.t();
        self.push(Inst::Call {
            d: Some(np.clone()),
            ret: G::Ptr,
            callee: "gritrt_arena_alloc".into(),
            args: vec![h, bytes, Opd::Int(G::I64, i128::from(l.align.max(1)))],
        });
        let np = Opd::Val(np);
        let pp = self.vec_field(gv, base, 1);
        let old = self.load_val(G::Ptr, pp.clone());
        if !unit {
            // for i in 0..len { np[i] ← old[i] }
            self.extra += 1;
            let n = self.extra;
            let ctr = format!("vi{n}");
            self.aux_slots.push((ctr.clone(), G::I64));
            self.push(Inst::Store {
                ty: G::I64,
                val: Opd::Int(G::I64, 0),
                ptr: Opd::Slot(ctr.clone()),
            });
            let (head, body, exit) = (
                format!("rt{n}.cp"),
                format!("rt{n}.cpb"),
                format!("rt{n}.cpx"),
            );
            self.finish(Term::Br(head.clone()), Some(head.clone()));
            let i = self.load_val(G::I64, Opd::Slot(ctr.clone()));
            let c = self.cmp(CmpPred::Ult, &G::I64, i.clone(), len);
            self.finish(
                Term::CondBr(c, body, exit.clone()),
                Some(format!("rt{n}.cpb")),
            );
            let src = self.t();
            self.push(Inst::IndexPtr {
                d: src.clone(),
                elem: ge.clone(),
                ptr: old,
                idx: i.clone(),
            });
            let v = self.load_val(ge.clone(), Opd::Val(src));
            let dst = self.t();
            self.push(Inst::IndexPtr {
                d: dst.clone(),
                elem: ge.clone(),
                ptr: np.clone(),
                idx: i.clone(),
            });
            self.push(Inst::Store {
                ty: ge.clone(),
                val: v,
                ptr: Opd::Val(dst),
            });
            let i1 = self.bin(GB::Add, &G::I64, i, Opd::Int(G::I64, 1));
            self.push(Inst::Store {
                ty: G::I64,
                val: i1,
                ptr: Opd::Slot(ctr),
            });
            self.finish(Term::Br(head), Some(exit));
        }
        // B6 §30.6: như codegen, ghi 0 bộ đệm cũ trước khi bỏ nó
        if self.db.secret_used {
            self.wipe_vec_buffer(gv, base, l.size);
        }
        self.push(Inst::Store {
            ty: G::Ptr,
            val: np,
            ptr: pp,
        });
        let cp = self.vec_field(gv, base, 3);
        self.push(Inst::Store {
            ty: G::I64,
            val: ncap,
            ptr: cp,
        });
    }

    /// `wipe_vec_buffer` của codegen (B6 §30.6): `cap ≠ 0` ⇒ `gritrt_secret_wipe(ptr, cap·size)`
    fn wipe_vec_buffer(&mut self, gv: &G, base: &Opd, size: u64) {
        let cp = self.vec_field(gv, base, 3);
        let cap = self.load_val(G::I64, cp);
        let has = self.cmp(CmpPred::Ne, &G::I64, cap.clone(), Opd::Int(G::I64, 0));
        self.extra += 1;
        let k = self.extra;
        let (wipe, done) = (format!("rt{k}.wb"), format!("rt{k}.wbd"));
        self.finish(Term::CondBr(has, wipe.clone(), done.clone()), Some(wipe));
        let pp = self.vec_field(gv, base, 1);
        let p = self.load_val(G::Ptr, pp);
        let n = self.bin(GB::Mul, &G::I64, cap, Opd::Int(G::I64, i128::from(size)));
        self.push(Inst::Call {
            d: None,
            ret: G::Void,
            callee: "gritrt_secret_wipe".into(),
            args: vec![p, n],
        });
        self.finish(Term::Br(done.clone()), Some(done));
    }

    /// ghi `{arena, null, 0, 0}` vào Vec tại `ptr` (`Intr::VecNew`/`TextNew` của codegen: không cấp phát tới lần thêm đầu)
    fn vec_init(&mut self, gv: &G, ptr: &Opd, arena: Opd) {
        for (i, v) in [
            (0, arena),
            (1, Opd::Null),
            (2, Opd::Int(G::I64, 0)),
            (3, Opd::Int(G::I64, 0)),
        ] {
            let f = self.vec_field(gv, ptr, i);
            self.push(Inst::Store {
                ty: if i < 2 { G::Ptr } else { G::I64 },
                val: v,
                ptr: f,
            });
        }
    }

    /// `vec_extend` của codegen: thêm `n` byte từ `src` vào cuối `Vec<u8>` tại `base`: `len + n` tràn ⇒ abort `overflow`; `len + n > cap` ⇒ cấp khối
    /// mới `max(16, max(cap·2 (tràn ⇒ overflow), len + n))`; sao chép `n` byte (VÒNG LẶP thay cho `memcpy`); `len ← len + n`.
    fn vec_extend(&mut self, gv: &G, base: &Opd, src: Opd, n: Opd) {
        let lp = self.vec_field(gv, base, 2);
        let len = self.load_val(G::I64, lp.clone());
        let cp = self.vec_field(gv, base, 3);
        let cap = self.load_val(G::I64, cp);
        let sum = self.bin(GB::Add, &G::I64, len.clone(), n.clone());
        let ok = self.cmp(CmpPred::Uge, &G::I64, sum.clone(), len.clone());
        self.guard(ok, "overflow");
        let need = self.cmp(CmpPred::Ugt, &G::I64, sum.clone(), cap.clone());
        self.extra += 1;
        let k = self.extra;
        let (grow, copy) = (format!("rt{k}.ext"), format!("rt{k}.extc"));
        self.finish(Term::CondBr(need, grow.clone(), copy.clone()), Some(grow));
        let (dbl, o) = self.umul_ovf(cap, Opd::Int(G::I64, 2));
        let ok = self.not_i1(o);
        self.guard(ok, "overflow");
        let lt = self.cmp(CmpPred::Ult, &G::I64, dbl.clone(), sum.clone());
        let m1 = self.t();
        self.push(Inst::Select {
            d: m1.clone(),
            ty: G::I64,
            c: lt,
            a: sum.clone(),
            b: dbl,
        });
        let lt16 = self.cmp(
            CmpPred::Ult,
            &G::I64,
            Opd::Val(m1.clone()),
            Opd::Int(G::I64, 16),
        );
        let nc = self.t();
        self.push(Inst::Select {
            d: nc.clone(),
            ty: G::I64,
            c: lt16,
            a: Opd::Int(G::I64, 16),
            b: Opd::Val(m1),
        });
        self.vec_grow_to(gv, base, Opd::Val(nc), &G::I8, false);
        self.finish(Term::Br(copy.clone()), Some(copy));
        let pp = self.vec_field(gv, base, 1);
        let cur = self.load_val(G::Ptr, pp);
        // for i in 0..n { cur[len + i] ← src[i] }
        let ctr = format!("vx{k}");
        self.aux_slots.push((ctr.clone(), G::I64));
        self.push(Inst::Store {
            ty: G::I64,
            val: Opd::Int(G::I64, 0),
            ptr: Opd::Slot(ctr.clone()),
        });
        let (head, body, exit) = (
            format!("rt{k}.xh"),
            format!("rt{k}.xb"),
            format!("rt{k}.xx"),
        );
        self.finish(Term::Br(head.clone()), Some(head.clone()));
        let i = self.load_val(G::I64, Opd::Slot(ctr.clone()));
        let c = self.cmp(CmpPred::Ult, &G::I64, i.clone(), n);
        self.finish(Term::CondBr(c, body.clone(), exit.clone()), Some(body));
        let s = self.t();
        self.push(Inst::IndexPtr {
            d: s.clone(),
            elem: G::I8,
            ptr: src,
            idx: i.clone(),
        });
        let v = self.load_val(G::I8, Opd::Val(s));
        let at = self.bin(GB::Add, &G::I64, len, i.clone());
        let d = self.t();
        self.push(Inst::IndexPtr {
            d: d.clone(),
            elem: G::I8,
            ptr: cur,
            idx: at,
        });
        self.push(Inst::Store {
            ty: G::I8,
            val: v,
            ptr: Opd::Val(d),
        });
        let i1 = self.bin(GB::Add, &G::I64, i, Opd::Int(G::I64, 1));
        self.push(Inst::Store {
            ty: G::I64,
            val: i1,
            ptr: Opd::Slot(ctr),
        });
        self.finish(Term::Br(head), Some(exit));
        self.push(Inst::Store {
            ty: G::I64,
            val: sum,
            ptr: lp,
        });
    }

    /// `(ptr, len)` của con trỏ béo `v` (giá trị `{ptr, i64}`), qua một slot phụ
    fn split_fat(&mut self, v: Opd) -> (Opd, Opd) {
        let fat = G::Struct(vec![G::Ptr, G::I64]);
        self.extra += 1;
        let sname = format!("fat{}", self.extra);
        self.aux_slots.push((sname.clone(), fat.clone()));
        self.push(Inst::Store {
            ty: fat.clone(),
            val: v,
            ptr: Opd::Slot(sname.clone()),
        });
        let f0 = self.vec_field(&fat, &Opd::Slot(sname.clone()), 0);
        let p = self.load_val(G::Ptr, f0);
        let f1 = self.vec_field(&fat, &Opd::Slot(sname), 1);
        let n = self.load_val(G::I64, f1);
        (p, n)
    }

    /// ghi con trỏ béo `{p, n}` vào chỗ `dest` (kiểu `&str`/`&[u8]`)
    fn store_fat(&mut self, dest: &Place, p: Opd, n: Opd) -> R<()> {
        let (dptr, dty) = self.place(dest)?;
        if !matches!(&dty, Ty::Ref(_, s) if matches!(**s, Ty::Str | Ty::Slice(_))) {
            return un("đích không phải con trỏ béo");
        }
        let fat = gty(self.db, &dty)?;
        let f0 = self.vec_field(&fat, &dptr, 0);
        self.push(Inst::Store {
            ty: G::Ptr,
            val: p,
            ptr: f0,
        });
        let f1 = self.vec_field(&fat, &dptr, 1);
        self.push(Inst::Store {
            ty: G::I64,
            val: n,
            ptr: f1,
        });
        Ok(())
    }

    /// `utf8_valid` của codegen: `gritrt_utf8_valid(p, n) ≠ 0` (i1)
    fn utf8_valid(&mut self, p: Opd, n: Opd) -> Opd {
        let r = self.t();
        self.push(Inst::Call {
            d: Some(r.clone()),
            ret: G::I32,
            callee: "gritrt_utf8_valid".into(),
            args: vec![p, n],
        });
        self.cmp(CmpPred::Ne, &G::I32, Opd::Val(r), Opd::Int(G::I32, 0))
    }

    /// `Text::*` như `Intr::Text*` của codegen: Text = `{Vec<u8>}`; `new` ⇒ Vec rỗng; `push_str`/`push_utf8` (hợp lệ) ⇒ `vec_extend`;
    /// `push_char` ⇒ mã hoá UTF-8 1–4 byte vào bộ đệm `[4 × i8]` rồi `vec_extend`; `from_utf8` ⇒ `Some(Text{…})`/`None` theo `gritrt_utf8_valid`;
    /// `len`/`as_str`/`as_bytes` đọc trường của Vec.
    fn text_op(&mut self, m: &str, vs: &[(Opd, Ty)], dest: &Place) -> R<()> {
        match (m, vs) {
            ("new", [(a, ta)]) => {
                if !matches!(ta, Ty::Ref(_, i) if is_arena(self.db, i)) {
                    return un("Text::new: đối số không phải &Arena");
                }
                let (ptr, dty) = self.place(dest)?;
                let Some(vt) = text_vec(self.db, &dty) else {
                    return un("Text::new: đích không phải Text");
                };
                let (gt, gv) = (gty(self.db, &dty)?, gty(self.db, &vt)?);
                let vp = self.vec_field(&gt, &ptr, 0);
                self.vec_init(&gv, &vp, a.clone());
            }
            ("from_utf8", [(a, ta), (b, Ty::Ref(_, bs))])
                if **bs == Ty::Slice(Box::new(Ty::Int(IntTy::U8))) =>
            {
                if !matches!(ta, Ty::Ref(_, i) if is_arena(self.db, i)) {
                    return un("Text::from_utf8: đối số không phải &Arena");
                }
                let (ptr, dty) = self.place(dest)?;
                // đích `Option<Text>`: biến thể 1 = `Some(Text)`
                let Ty::Adt(od, oargs) = &dty else {
                    return un("Text::from_utf8: đích không phải Option");
                };
                let some = crate::variant_fields(self.db, *od, oargs, 1).map_err(Unsupported)?;
                let [tt] = some.as_slice() else {
                    return un("Text::from_utf8: Some phải có đúng một trường");
                };
                let Some(vt) = text_vec(self.db, tt) else {
                    return un("Text::from_utf8: Some không chứa Text");
                };
                let (ge, gt, gv) = (gty(self.db, &dty)?, gty(self.db, tt)?, gty(self.db, &vt)?);
                let (p, n) = self.split_fat(b.clone());
                let valid = self.utf8_valid(p.clone(), n.clone());
                self.extra += 1;
                let k = self.extra;
                let (yes, no, end) = (
                    format!("rt{k}.some"),
                    format!("rt{k}.none"),
                    format!("rt{k}.end"),
                );
                self.finish(Term::CondBr(valid, yes.clone(), no.clone()), Some(yes));
                let tag = self.vec_field(&ge, &ptr, 0);
                self.push(Inst::Store {
                    ty: G::I64,
                    val: Opd::Int(G::I64, 1),
                    ptr: tag,
                });
                let pay = self.vec_field(&ge, &ptr, 1);
                let tp = self.vec_field(&G::Struct(vec![gt.clone()]), &pay, 0);
                let vp = self.vec_field(&gt, &tp, 0);
                self.vec_init(&gv, &vp, a.clone());
                self.vec_extend(&gv, &vp, p, n);
                self.finish(Term::Br(end.clone()), Some(no));
                let tag = self.vec_field(&ge, &ptr, 0);
                self.push(Inst::Store {
                    ty: G::I64,
                    val: Opd::Int(G::I64, 0),
                    ptr: tag,
                });
                self.finish(Term::Br(end.clone()), Some(end));
            }
            (_, [(base, Ty::Ref(_, inner)), rest @ ..]) => {
                let Some(vt) = text_vec(self.db, inner) else {
                    return un("Text: người nhận không phải Text");
                };
                let (gt, gv) = (gty(self.db, inner)?, gty(self.db, &vt)?);
                let vp = self.vec_field(&gt, base, 0);
                match (m, rest) {
                    ("len", []) => {
                        let lp = self.vec_field(&gv, &vp, 2);
                        let len = self.load_val(G::I64, lp);
                        self.store(dest, len, &Ty::Int(IntTy::Usize))?;
                    }
                    ("as_str" | "as_bytes", []) => {
                        let pp = self.vec_field(&gv, &vp, 1);
                        let p = self.load_val(G::Ptr, pp);
                        let lp = self.vec_field(&gv, &vp, 2);
                        let len = self.load_val(G::I64, lp);
                        self.store_fat(dest, p, len)?;
                    }
                    ("push_str", [(s, Ty::Ref(_, st))]) if **st == Ty::Str => {
                        let (p, n) = self.split_fat(s.clone());
                        self.vec_extend(&gv, &vp, p, n);
                    }
                    ("push_utf8", [(s, Ty::Ref(_, st))])
                        if **st == Ty::Slice(Box::new(Ty::Int(IntTy::U8))) =>
                    {
                        let (p, n) = self.split_fat(s.clone());
                        let valid = self.utf8_valid(p.clone(), n.clone());
                        self.extra += 1;
                        let k = self.extra;
                        let (yes, done) = (format!("rt{k}.u8y"), format!("rt{k}.u8d"));
                        self.finish(
                            Term::CondBr(valid.clone(), yes.clone(), done.clone()),
                            Some(yes),
                        );
                        self.vec_extend(&gv, &vp, p, n);
                        self.finish(Term::Br(done.clone()), Some(done));
                        self.store(dest, valid, &Ty::Bool)?;
                    }
                    ("push_char", [(c, Ty::Char)]) => {
                        let (buf, n) = self.utf8_encode(c.clone());
                        self.vec_extend(&gv, &vp, buf, n);
                    }
                    _ => return un(format!("Text::{m}: thao tác/đối số lạ")),
                }
            }
            _ => return un(format!("Text::{m}: thao tác/đối số lạ")),
        }
        Ok(())
    }

    /// `text_push_char` của codegen: mã hoá `c` (i32, giá trị vô hướng hợp lệ) thành 1–4 byte UTF-8 trong slot phụ `[4 × i8]` bằng `select`
    /// (không nhánh); trả `(con trỏ bộ đệm, số byte: i64)`.
    fn utf8_encode(&mut self, c: Opd) -> (Opd, Opd) {
        let g = G::I32;
        let k = |v: i128| Opd::Int(G::I32, v);
        let l1 = self.cmp(CmpPred::Ult, &g, c.clone(), k(0x80));
        let l2 = self.cmp(CmpPred::Ult, &g, c.clone(), k(0x800));
        let l3 = self.cmp(CmpPred::Ult, &g, c.clone(), k(0x1_0000));
        let sel = |lw: &mut Self, cnd: Opd, a: Opd, b: Opd| -> Opd {
            let d = lw.t();
            lw.push(Inst::Select {
                d: d.clone(),
                ty: G::I32,
                c: cnd,
                a,
                b,
            });
            Opd::Val(d)
        };
        let n4 = sel(self, l3.clone(), k(3), k(4));
        let n3 = sel(self, l2.clone(), k(2), n4);
        let nn = sel(self, l1.clone(), k(1), n3);
        let hdr = |lw: &mut Self, s: i128, m: i128| -> Opd {
            let x = lw.bin(GB::LShr, &G::I32, c.clone(), k(s));
            lw.bin(GB::Or, &G::I32, x, k(m))
        };
        let h2 = hdr(self, 6, 0xC0);
        let h3 = hdr(self, 12, 0xE0);
        let h4 = hdr(self, 18, 0xF0);
        let t34 = sel(self, l3, h3, h4);
        let t = sel(self, l2, h2, t34);
        let b0 = sel(self, l1, c.clone(), t);
        let cont = |lw: &mut Self, s: i128| -> Opd {
            let x = if s == 0 {
                c.clone()
            } else {
                lw.bin(GB::LShr, &G::I32, c.clone(), k(s))
            };
            let x = lw.bin(GB::And, &G::I32, x, k(0x3F));
            lw.bin(GB::Or, &G::I32, x, k(0x80))
        };
        let (c0, c6, c12) = (cont(self, 0), cont(self, 6), cont(self, 12));
        let e2 = self.cmp(CmpPred::Eq, &g, nn.clone(), k(2));
        let e3 = self.cmp(CmpPred::Eq, &g, nn.clone(), k(3));
        let b1b = sel(self, e3.clone(), c6.clone(), c12);
        let b1 = sel(self, e2, c0.clone(), b1b);
        let b2 = sel(self, e3, c0.clone(), c6);
        let buf_ty = G::Array(Box::new(G::I8), 4);
        self.extra += 1;
        let buf = format!("u8buf{}", self.extra);
        self.aux_slots.push((buf.clone(), buf_ty));
        for (i, v) in [b0, b1, b2, c0].into_iter().enumerate() {
            let p = self.t();
            self.push(Inst::IndexPtr {
                d: p.clone(),
                elem: G::I8,
                ptr: Opd::Slot(buf.clone()),
                idx: Opd::Int(G::I64, i as i128),
            });
            let tb = self.cast(CastOp::Trunc, &G::I32, v, &G::I8);
            self.push(Inst::Store {
                ty: G::I8,
                val: tb,
                ptr: Opd::Val(p),
            });
        }
        let n64 = self.cast(CastOp::ZExt, &G::I32, nn, &G::I64);
        (Opd::Slot(buf), n64)
    }

    /// `str::slice` (`str_slice` của codegen): `from ≤ to ≤ len` và hai đầu ở BIÊN KÝ TỰ (`idx = len` hoặc byte tại `idx` không phải byte nối
    /// `10xxxxxx`); sai ⇒ abort `slice_range` (4 chốt như codegen). `str::as_bytes` ⇒ cùng con trỏ béo.
    fn str_op(&mut self, m: &str, vs: &[(Opd, Ty)], dest: &Place) -> R<()> {
        match (m, vs) {
            ("as_bytes", [(s, Ty::Ref(_, st))]) if **st == Ty::Str => {
                let (p, n) = self.split_fat(s.clone());
                self.store_fat(dest, p, n)
            }
            (
                "slice",
                [
                    (s, Ty::Ref(_, st)),
                    (from, Ty::Int(IntTy::Usize)),
                    (to, Ty::Int(IntTy::Usize)),
                ],
            ) if **st == Ty::Str => {
                let (p, n) = self.split_fat(s.clone());
                let c1 = self.cmp(CmpPred::Ule, &G::I64, from.clone(), to.clone());
                self.guard(c1, "slice_range");
                let c2 = self.cmp(CmpPred::Ule, &G::I64, to.clone(), n.clone());
                self.guard(c2, "slice_range");
                for idx in [from, to] {
                    let at_end = self.cmp(CmpPred::Eq, &G::I64, idx.clone(), n.clone());
                    self.extra += 1;
                    let k = self.extra;
                    let (chk, join, bad) = (
                        format!("rt{k}.bchk"),
                        format!("rt{k}.bok"),
                        format!("rt{k}.abort"),
                    );
                    self.finish(Term::CondBr(at_end, join.clone(), chk.clone()), Some(chk));
                    let bp = self.t();
                    self.push(Inst::IndexPtr {
                        d: bp.clone(),
                        elem: G::I8,
                        ptr: p.clone(),
                        idx: idx.clone(),
                    });
                    let byte = self.load_val(G::I8, Opd::Val(bp));
                    let masked = self.bin(GB::And, &G::I8, byte, Opd::Int(G::I8, 0xC0));
                    let ok = self.cmp(CmpPred::Ne, &G::I8, masked, Opd::Int(G::I8, 0x80));
                    self.finish(Term::CondBr(ok, join.clone(), bad.clone()), Some(bad));
                    self.finish(Term::Abort("slice_range".into()), Some(join));
                }
                let np = self.t();
                self.push(Inst::IndexPtr {
                    d: np.clone(),
                    elem: G::I8,
                    ptr: p,
                    idx: from.clone(),
                });
                let nl = self.bin(GB::Sub, &G::I64, to.clone(), from.clone());
                self.store_fat(dest, Opd::Val(np), nl)
            }
            _ => un(format!("str::{m}: thao tác/đối số lạ")),
        }
    }

    /// `gritrt_heap_alloc/free(…, size_of T, align_of T)` (bố cục GLIR của `T`, như `heap_alloc`/`heap_free` của codegen)
    fn heap_call(&mut self, name: &str, p: Option<Opd>, t: &Ty) -> R<Option<Opd>> {
        let l = gt_glir::layout::layout(&gty(self.db, t)?);
        let mut args: Vec<Opd> = p.into_iter().collect();
        args.extend([
            Opd::Int(G::I64, i128::from(l.size)),
            Opd::Int(G::I64, i128::from(l.align.max(1))),
        ]);
        if name == "gritrt_heap_alloc" {
            let d = self.t();
            self.push(Inst::Call {
                d: Some(d.clone()),
                ret: G::Ptr,
                callee: name.into(),
                args,
            });
            return Ok(Some(Opd::Val(d)));
        }
        self.push(Inst::Call {
            d: None,
            ret: G::Void,
            callee: name.into(),
            args,
        });
        Ok(None)
    }

    /// `gritrt_secret_wipe(p, size_of ty)` (như `secret_wipe` của codegen; ADR-P2-03)
    fn secret_wipe(&mut self, p: Opd, ty: &Ty) -> R<()> {
        let l = gt_glir::layout::layout(&gty(self.db, ty)?);
        self.push(Inst::Call {
            d: None,
            ret: G::Void,
            callee: "gritrt_secret_wipe".into(),
            args: vec![p, Opd::Int(G::I64, i128::from(l.size))],
        });
        Ok(())
    }

    /// `Option::is_some(&self)` / `Option::unwrap(self)` như `option_op` của codegen (TCB A, 2026-11-30; ADR-P2-13 §13.1): bố cục `{ i64 thẻ, payload }`,
    /// `Some` = biến thể 1. `is_some` ⇒ `load i64` thẻ qua con trỏ đối số, `icmp eq 1`. `unwrap` ⇒ chép giá trị vào ô tạm, đọc thẻ, KIỂM LẠI thẻ
    /// (`≠ 1` ⇒ `abort precondition`, phòng thủ như codegen dù M7 đã chứng minh), nạp trường 0 của biến thể `Some`, và (V3-14a, D13) khi
    /// `secret_used ∧ Option<T> chứa Secret` ⇒ `gritrt_secret_wipe(ô tạm, cỡ Option<T>)` SAU khi nạp. `T` đơn vị ⇒ không nạp/không ghi.
    fn option_op(&mut self, unwrap: bool, args: &[Operand], dest: &Place) -> R<()> {
        let [a] = args else {
            return un("Option::is_some/unwrap: sai số đối số");
        };
        let (v, ta) = self.operand(a)?;
        let (opt_ty, ptr) = if unwrap {
            let go = gty(self.db, &ta)?;
            self.extra += 1;
            let sname = format!("opt{}", self.extra);
            self.aux_slots.push((sname.clone(), go.clone()));
            self.push(Inst::Store {
                ty: go,
                val: v,
                ptr: Opd::Slot(sname.clone()),
            });
            (ta, Opd::Slot(sname))
        } else {
            let Ty::Ref(_, inner) = &ta else {
                return un("Option::is_some: người nhận không phải tham chiếu");
            };
            ((**inner).clone(), v)
        };
        let Ty::Adt(def, targs) = &opt_ty else {
            return un("Option::is_some/unwrap trên kiểu không phải Option");
        };
        let (none, some) = (
            crate::variant_fields(self.db, *def, targs, 0).map_err(Unsupported)?,
            crate::variant_fields(self.db, *def, targs, 1).map_err(Unsupported)?,
        );
        let [t] = some.as_slice() else {
            return un("Option::Some phải chứa đúng một trường");
        };
        if !none.is_empty() || targs.first() != Some(t) {
            return un("Option: bố cục lạ");
        }
        let ge = gty(self.db, &opt_ty)?;
        let tp = self.vec_field(&ge, &ptr, 0);
        let tag = self.load_val(G::I64, tp);
        let is_some = self.cmp(CmpPred::Eq, &G::I64, tag, Opd::Int(G::I64, 1));
        if !unwrap {
            return self.store(dest, is_some, &Ty::Bool);
        }
        self.guard(is_some, "precondition");
        let val = if is_unit(t) {
            None
        } else {
            let gt = gty(self.db, t)?;
            let pay = self.vec_field(&ge, &ptr, 1);
            let f0 = self.vec_field(&G::Struct(vec![gt.clone()]), &pay, 0);
            Some(self.load_val(gt, f0))
        };
        if self.db.secret_used && self.db.contains_secret(&opt_ty) {
            self.secret_wipe(ptr, &opt_ty)?;
        }
        if let Some(v) = val {
            self.store(dest, v, t)?;
        }
        Ok(())
    }

    /// `Owned<T>::*` như `Intr::Owned*` của codegen: `new(cap, v)` ⇒ `p = gritrt_heap_alloc(size, align)`, `*p ← v`, `Owned{p}`; `get`/`get_mut` ⇒
    /// trường `ptr`; `into_inner(self)` ⇒ nạp `*p`, (T chứa Secret ⇒ `gritrt_secret_wipe(p, size)`), `gritrt_heap_free(p, size, align)`.
    fn owned_op(&mut self, m: &str, t: &Ty, vs: &[(Opd, Ty)], dest: &Place) -> R<()> {
        let gt = gty(self.db, t)?;
        match (m, vs) {
            ("new", [(_, tc), (v, tv)]) => {
                if !matches!(tc, Ty::Ref(_, i) if is_cap(self.db, i)) || tv != t {
                    return un("Owned::new: đối số lạ");
                }
                let Some(p) = self.heap_call("gritrt_heap_alloc", None, t)? else {
                    return un("Owned::new: heap_alloc");
                };
                if !is_unit(t) {
                    self.push(Inst::Store {
                        ty: gt,
                        val: v.clone(),
                        ptr: p.clone(),
                    });
                }
                let (ptr, dty) = self.place(dest)?;
                if owned_elem(self.db, &dty).as_ref() != Some(t) {
                    return un("Owned::new: đích không phải Owned<T>");
                }
                let go = gty(self.db, &dty)?;
                let f = self.vec_field(&go, &ptr, 0);
                self.push(Inst::Store {
                    ty: G::Ptr,
                    val: p,
                    ptr: f,
                });
            }
            ("get" | "get_mut", [(p, Ty::Ref(_, inner))])
                if owned_elem(self.db, inner).as_ref() == Some(t) =>
            {
                let go = gty(self.db, inner)?;
                let f = self.vec_field(&go, p, 0);
                let hp = self.load_val(G::Ptr, f);
                self.store(dest, hp, &Ty::Ref(m == "get_mut", Box::new(t.clone())))?;
            }
            ("into_inner", [(o, to)]) if owned_elem(self.db, to).as_ref() == Some(t) => {
                let go = gty(self.db, to)?;
                self.extra += 1;
                let sname = format!("own{}", self.extra);
                self.aux_slots.push((sname.clone(), go.clone()));
                self.push(Inst::Store {
                    ty: go.clone(),
                    val: o.clone(),
                    ptr: Opd::Slot(sname.clone()),
                });
                let f = self.vec_field(&go, &Opd::Slot(sname), 0);
                let hp = self.load_val(G::Ptr, f);
                let v = if is_unit(t) {
                    None
                } else {
                    Some(self.load_val(gt, hp.clone()))
                };
                if self.db.secret_used && self.db.contains_secret(t) {
                    self.secret_wipe(hp.clone(), t)?;
                }
                self.heap_call("gritrt_heap_free", Some(hp), t)?;
                if let Some(v) = v {
                    self.store(dest, v, t)?;
                }
            }
            _ => return un(format!("Owned::{m}: thao tác/đối số lạ")),
        }
        Ok(())
    }

    fn indirect_call(
        &mut self,
        o: &Operand,
        args: &[Operand],
        dest: &Place,
        next: Option<gt_mir::BasicBlock>,
        bi: usize,
    ) -> R<()> {
        // Cg::call đọc đích trước mọi đối số. Với cạnh trở về, MIR đã đặt Wipe ở khối kế.
        let (target, ty) = self.operand(o)?;
        let Ty::Fn(ps, r, _) = ty else {
            return un("đích icall ngoài tập con");
        };
        let params = ps
            .iter()
            .filter(|p| !is_unit(p))
            .map(|p| gty(self.db, p))
            .collect::<R<Vec<_>>>()?;
        let ret = if is_unit(&r) {
            G::Void
        } else {
            gty(self.db, &r)?
        };
        let vals = if next.is_some() {
            self.read_args(args)?
        } else {
            self.read_args_then_wipe(bi, args)?
        };
        let d = (ret != G::Void).then(|| self.t());
        self.push(Inst::ICall {
            d: d.clone(),
            ret,
            params,
            target: Some(target),
            args: vals,
        });
        if let Some(tg) = next {
            if let Some(d) = d {
                self.store(dest, Opd::Val(d), &r)?;
            }
            self.finish(Term::Br(Self::block_name(tg.index())), None);
        } else {
            self.finish(Term::Abort("unreachable".into()), None);
        }
        Ok(())
    }

    fn read_args(&mut self, args: &[Operand]) -> R<Vec<Opd>> {
        let mut vals = Vec::new();
        for a in args {
            let (v, t) = self.operand(a)?;
            if !is_unit(&t) {
                vals.push(v);
            }
        }
        Ok(vals)
    }

    /// Lời gọi PHÂN KỲ (V3-14c / ROADMAP 10a): tính đối số THEO THỨ TỰ vào giá trị (bỏ `()`), RỒI xoá các chỗ do `gt_mir::secret::divergent_call_wipes` trả
    /// (cùng thứ tự; bí danh static không xoá, như `Wipe`). Đọc trước xoá: giá trị đã nạp vào SSA nên bản truyền đi không bị xoá theo.
    fn read_args_then_wipe(&mut self, bi: usize, args: &[Operand]) -> R<Vec<Opd>> {
        let vals = self.read_args(args)?;
        let bb = u32::try_from(bi).map_err(|_| Unsupported("quá nhiều khối".into()))?;
        let wipes =
            gt_mir::secret::divergent_call_wipes(self.body, self.db, gt_mir::BasicBlock(bb))
                .map_err(Unsupported)?;
        for p in &wipes {
            if self.alias.contains_key(&p.local.index()) {
                continue;
            }
            self.wipe_place(p)?;
        }
        Ok(vals)
    }

    /// `StatementKind::Wipe` (ADR-P2-03, như codegen): xoá chỗ nguồn sau move — CHỈ khi kiểu SAU KHI THẾ chứa Secret (`gritrt_secret_wipe`)
    fn wipe_place(&mut self, p: &Place) -> R<()> {
        let Some(pty) = gt_mir::types::place_ty(self.body, p) else {
            return un("Wipe: không biết kiểu chỗ");
        };
        let ty = self.sub(&pty);
        if !self.db.contains_secret(&ty) {
            return Ok(());
        }
        let (ptr, _) = self.place(p)?;
        self.secret_wipe(ptr, &ty)
    }

    /// `Secret<T>::new` như `Intr::SecretNew` của codegen: `new(v)` ⇒ `Secret{v}`. `declassify` ở `declassify_in_place` (V3-14b)
    fn secret_op(&mut self, m: &str, t: &Ty, vs: &[(Opd, Ty)], dest: &Place) -> R<()> {
        match (m, vs) {
            ("new", [(v, tv)]) if tv == t => {
                let (ptr, dty) = self.place(dest)?;
                if !is_secret(self.db, &dty) {
                    return un("Secret::new: đích không phải Secret");
                }
                if !is_unit(t) {
                    let gs = gty(self.db, &dty)?;
                    let f = self.vec_field(&gs, &ptr, 0);
                    let gt = gty(self.db, t)?;
                    self.push(Inst::Store {
                        ty: gt,
                        val: v.clone(),
                        ptr: f,
                    });
                }
            }
            _ => return un(format!("Secret::{m}: thao tác/đối số lạ")),
        }
        Ok(())
    }

    /// `Secret<T>::declassify(self)` (V3-14b): đối số phải là CHỖ; nạp trường 0 từ địa chỉ của chỗ đó vào `dest`. Đối số không phải chỗ ⇒
    /// `Unsupported` (fail-closed; `Secret` không có hằng).
    fn declassify_in_place(&mut self, t: &Ty, args: &[Operand], dest: &Place) -> R<()> {
        let [Operand::Copy(p) | Operand::Move(p)] = args else {
            return un("Secret::declassify: đối số không phải chỗ");
        };
        let (ptr, ts) = self.place(p)?;
        if !is_secret(self.db, &ts) {
            return un("Secret::declassify: đối số không phải Secret");
        }
        if is_unit(t) {
            return Ok(());
        }
        let gs = gty(self.db, &ts)?;
        let f = self.vec_field(&gs, &ptr, 0);
        let v = self.load_val(gty(self.db, t)?, f);
        self.store(dest, v, t)
    }

    /// Drop glue tại `ptr` (kiểu `ty`) — đúng `drop_glue_at` của codegen: `Call` ⇒ gọi `drop` người dùng (instance không đối số) rồi glue bên trong;
    /// `Free` ⇒ glue của `T` tại khối heap rồi `gritrt_heap_free`; `Wipe` ⇒ glue của trường `v` rồi `gritrt_secret_wipe` cả Secret; `Fields`/`Variants`
    /// (theo tag)/`Array` (vòng lặp) ⇒ đệ quy.
    fn drop_glue_at(&mut self, ptr: Opd, ty: &Ty, g: &gt_types::Glue) -> R<()> {
        use gt_types::Glue;
        match g {
            Glue::Nothing => Ok(()),
            Glue::Call(node, inner) => {
                let inst = Instance {
                    node: *node,
                    args: Vec::new(),
                };
                let Some((name, rty)) = self.cx.sig(&inst) else {
                    return un("drop: `drop` người dùng ngoài tập con");
                };
                if !is_unit(&rty) {
                    return un("drop: `drop` trả giá trị");
                }
                self.calls.push(inst);
                self.push(Inst::Call {
                    d: None,
                    ret: G::Void,
                    callee: name,
                    args: vec![ptr.clone()],
                });
                self.drop_glue_at(ptr, ty, inner)
            }
            Glue::Free(t, inner, wipe) => {
                if owned_elem(self.db, ty).as_ref() != Some(t) {
                    return un("drop glue: Free trên kiểu không phải Owned<T>");
                }
                let go = gty(self.db, ty)?;
                let f = self.vec_field(&go, &ptr, 0);
                let hp = self.load_val(G::Ptr, f);
                self.drop_glue_at(hp.clone(), t, inner)?;
                if *wipe {
                    self.secret_wipe(hp.clone(), t)?;
                }
                self.heap_call("gritrt_heap_free", Some(hp), t)?;
                Ok(())
            }
            Glue::Buffer(t) => {
                let (gv, ge) = (gty(self.db, ty)?, gty(self.db, t)?);
                let size = gt_glir::layout::layout(&ge).size;
                self.wipe_vec_buffer(&gv, &ptr, size);
                Ok(())
            }
            Glue::Wipe(inner) => {
                // `Secret<T> { v }`: glue của `v` (trường 0) rồi xoá cả Secret
                let Ty::Adt(_, args) = ty else {
                    return un("drop glue: Wipe trên kiểu không phải Secret");
                };
                if !inner.is_nothing() {
                    let Some(t) = args.first() else {
                        return un("drop glue: Secret thiếu đối số kiểu");
                    };
                    let gs = gty(self.db, ty)?;
                    let vp = self.vec_field(&gs, &ptr, 0);
                    self.drop_glue_at(vp, t, inner)?;
                }
                self.secret_wipe(ptr, ty)
            }
            Glue::Fields(fs) => {
                let gs = gty(self.db, ty)?;
                for (i, fty, fg) in fs {
                    let fp = self.vec_field(&gs, &ptr, *i);
                    self.drop_glue_at(fp, fty, fg)?;
                }
                Ok(())
            }
            Glue::Variants(vs) => {
                let Ty::Adt(def, args) = ty else {
                    return un("drop glue: biến thể trên kiểu không phải enum");
                };
                let ge = gty(self.db, ty)?;
                let tp = self.vec_field(&ge, &ptr, 0);
                let tag = self.load_val(G::I64, tp);
                self.extra += 1;
                let k = self.extra;
                let cont = format!("rt{k}.dcont");
                for (n, (vi, fs)) in vs.iter().enumerate() {
                    let (arm, next) = (format!("rt{k}.dv{n}"), format!("rt{k}.dn{n}"));
                    let c = self.cmp(
                        CmpPred::Eq,
                        &G::I64,
                        tag.clone(),
                        Opd::Int(G::I64, i128::from(*vi)),
                    );
                    self.finish(Term::CondBr(c, arm.clone(), next.clone()), Some(arm));
                    let pay = self.vec_field(&ge, &ptr, 1);
                    let vfs = crate::variant_fields(self.db, *def, args, *vi as usize)
                        .map_err(Unsupported)?;
                    let vst =
                        G::Struct(vfs.iter().map(|t| gty(self.db, t)).collect::<R<Vec<_>>>()?);
                    for (i, fty, fg) in fs {
                        let fp = self.vec_field(&vst, &pay, *i);
                        self.drop_glue_at(fp, fty, fg)?;
                    }
                    self.finish(Term::Br(cont.clone()), Some(next));
                }
                self.finish(Term::Br(cont.clone()), Some(cont));
                Ok(())
            }
            Glue::Array(n, ety, eg) => {
                let ge = gty(self.db, ety)?;
                self.extra += 1;
                let k = self.extra;
                let ctr = format!("di{k}");
                self.aux_slots.push((ctr.clone(), G::I64));
                self.push(Inst::Store {
                    ty: G::I64,
                    val: Opd::Int(G::I64, 0),
                    ptr: Opd::Slot(ctr.clone()),
                });
                let (head, body, exit) = (
                    format!("rt{k}.dah"),
                    format!("rt{k}.dab"),
                    format!("rt{k}.dax"),
                );
                self.finish(Term::Br(head.clone()), Some(head.clone()));
                let i = self.load_val(G::I64, Opd::Slot(ctr.clone()));
                let c = self.cmp(
                    CmpPred::Ult,
                    &G::I64,
                    i.clone(),
                    Opd::Int(G::I64, i128::from(*n)),
                );
                self.finish(Term::CondBr(c, body.clone(), exit.clone()), Some(body));
                let ep = self.t();
                self.push(Inst::IndexPtr {
                    d: ep.clone(),
                    elem: ge,
                    ptr,
                    idx: i.clone(),
                });
                self.drop_glue_at(Opd::Val(ep), ety, eg)?;
                let i1 = self.bin(GB::Add, &G::I64, i, Opd::Int(G::I64, 1));
                self.push(Inst::Store {
                    ty: G::I64,
                    val: i1,
                    ptr: Opd::Slot(ctr),
                });
                self.finish(Term::Br(head), Some(exit));
                Ok(())
            }
        }
    }

    /// `Vec<T>::*` như `Intr::Vec*` của codegen: `new` ⇒ `{arena, null, 0, 0}`; `len`/`as_slice`/`as_mut_slice` đọc trường; `truncate` ⇒
    /// `len ← min(n, len)`; `reserve(n)` ⇒ `n > cap` thì cấp đúng `n`; `push` ⇒ `len = cap` thì `cap·2` (tràn ⇒ abort `overflow`, tối thiểu 4) rồi ghi.
    fn vec_op(&mut self, m: &str, vs: &[(Opd, Ty)], dest: &Place) -> R<()> {
        if let ("new", [(a, ta)]) = (m, vs) {
            if !matches!(ta, Ty::Ref(_, i) if is_arena(self.db, i)) {
                return un("Vec::new: đối số không phải &Arena");
            }
            let (ptr, dty) = self.place(dest)?;
            if vec_elem(self.db, &dty).is_none() {
                return un("Vec::new: đích không phải Vec");
            }
            let gv = gty(self.db, &dty)?;
            self.vec_init(&gv, &ptr, a.clone());
            return Ok(());
        }
        let [(base, Ty::Ref(_, inner)), rest @ ..] = vs else {
            return un("Vec: người nhận không phải tham chiếu");
        };
        let Some(elem) = vec_elem(self.db, inner) else {
            return un("Vec: người nhận không phải Vec");
        };
        let gv = gty(self.db, inner)?;
        let ge = gty(self.db, &elem)?;
        let unit = is_unit(&elem);
        match (m, rest) {
            ("len", []) => {
                let lp = self.vec_field(&gv, base, 2);
                let len = self.load_val(G::I64, lp);
                self.store(dest, len, &Ty::Int(IntTy::Usize))?;
            }
            ("as_slice" | "as_mut_slice", []) => {
                let pp = self.vec_field(&gv, base, 1);
                let p = self.load_val(G::Ptr, pp);
                let lp = self.vec_field(&gv, base, 2);
                let len = self.load_val(G::I64, lp);
                let (dptr, dty) = self.place(dest)?;
                if !matches!(&dty, Ty::Ref(_, s) if **s == Ty::Slice(Box::new(elem.clone()))) {
                    return un("Vec::as_slice: đích không phải &[T]");
                }
                let fat = gty(self.db, &dty)?;
                for (i, (t, v)) in [(G::Ptr, p), (G::I64, len)].into_iter().enumerate() {
                    let f = self.vec_field(&fat, &dptr, i as u32);
                    self.push(Inst::Store {
                        ty: t,
                        val: v,
                        ptr: f,
                    });
                }
            }
            ("truncate", [(n, Ty::Int(IntTy::Usize))]) => {
                let lp = self.vec_field(&gv, base, 2);
                let len = self.load_val(G::I64, lp.clone());
                let c = self.cmp(CmpPred::Ult, &G::I64, n.clone(), len.clone());
                let d = self.t();
                self.push(Inst::Select {
                    d: d.clone(),
                    ty: G::I64,
                    c,
                    a: n.clone(),
                    b: len,
                });
                self.push(Inst::Store {
                    ty: G::I64,
                    val: Opd::Val(d),
                    ptr: lp,
                });
            }
            ("reserve", [(n, Ty::Int(IntTy::Usize))]) => {
                let cp = self.vec_field(&gv, base, 3);
                let cap = self.load_val(G::I64, cp);
                let need = self.cmp(CmpPred::Ugt, &G::I64, n.clone(), cap);
                self.extra += 1;
                let (grow, done) = (
                    format!("rt{}.rsv", self.extra),
                    format!("rt{}.rsvd", self.extra),
                );
                self.finish(Term::CondBr(need, grow.clone(), done.clone()), Some(grow));
                self.vec_grow_to(&gv, base, n.clone(), &ge, unit);
                self.finish(Term::Br(done.clone()), Some(done));
            }
            ("push", [(x, tx)]) if gty(self.db, tx)? == ge => {
                let lp = self.vec_field(&gv, base, 2);
                let len = self.load_val(G::I64, lp.clone());
                let cp = self.vec_field(&gv, base, 3);
                let cap = self.load_val(G::I64, cp);
                let full = self.cmp(CmpPred::Eq, &G::I64, len.clone(), cap.clone());
                self.extra += 1;
                let (grow, store) = (
                    format!("rt{}.grow", self.extra),
                    format!("rt{}.store", self.extra),
                );
                self.finish(Term::CondBr(full, grow.clone(), store.clone()), Some(grow));
                let (dbl, o) = self.umul_ovf(cap, Opd::Int(G::I64, 2));
                let ok = self.not_i1(o);
                self.guard(ok, "overflow");
                let small = self.cmp(CmpPred::Ult, &G::I64, dbl.clone(), Opd::Int(G::I64, 4));
                let nc = self.t();
                self.push(Inst::Select {
                    d: nc.clone(),
                    ty: G::I64,
                    c: small,
                    a: Opd::Int(G::I64, 4),
                    b: dbl,
                });
                self.vec_grow_to(&gv, base, Opd::Val(nc), &ge, unit);
                self.finish(Term::Br(store.clone()), Some(store));
                if !unit {
                    let pp = self.vec_field(&gv, base, 1);
                    let cur = self.load_val(G::Ptr, pp);
                    let slot = self.t();
                    self.push(Inst::IndexPtr {
                        d: slot.clone(),
                        elem: ge.clone(),
                        ptr: cur,
                        idx: len.clone(),
                    });
                    self.push(Inst::Store {
                        ty: ge,
                        val: x.clone(),
                        ptr: Opd::Val(slot),
                    });
                }
                let nl = self.bin(GB::Add, &G::I64, len, Opd::Int(G::I64, 1));
                self.push(Inst::Store {
                    ty: G::I64,
                    val: nl,
                    ptr: lp,
                });
            }
            _ => return un(format!("Vec::{m}: thao tác/đối số lạ")),
        }
        Ok(())
    }

    /// ghi 0 vào mọi lá số nguyên của `g` tại `ptr` (giá trị `Cap` zero); kiểu khác ⇒ không hạ
    fn store_zero(&mut self, ptr: Opd, g: &G) -> R<()> {
        match g {
            G::Struct(fs) => {
                for (i, f) in fs.iter().enumerate() {
                    let d = self.t();
                    self.push(Inst::FieldPtr {
                        d: d.clone(),
                        ty: g.clone(),
                        ptr: ptr.clone(),
                        idx: i as u32,
                    });
                    self.store_zero(Opd::Val(d), f)?;
                }
                Ok(())
            }
            t if t.is_int() => {
                self.push(Inst::Store {
                    ty: t.clone(),
                    val: Opd::Int(t.clone(), 0),
                    ptr,
                });
                Ok(())
            }
            _ => un("giá trị zero của kiểu không phải struct số nguyên"),
        }
    }

    fn block_name(b: usize) -> String {
        format!("bb{b}")
    }

    fn rvalue(&mut self, dest: &Place, rv: &Rvalue) -> R<()> {
        if dest.projection.is_empty() && self.alias.contains_key(&dest.local.index()) {
            // bí danh: KHÔNG sao chép static
            return Ok(());
        }
        match rv {
            Rvalue::Use(o) => {
                let (v, ty) = self.operand(o)?;
                self.store(dest, v, &ty)
            }
            Rvalue::BinaryOp(op, a, b) => {
                let (va, ta) = self.operand(a)?;
                let (vb, _) = self.operand(b)?;
                let (r, rty) = self.binop(*op, &ta, va, vb)?;
                self.store(dest, r, &rty)
            }
            Rvalue::CheckedBinaryOp(op, a, b) => {
                let (va, ta) = self.operand(a)?;
                let (vb, _) = self.operand(b)?;
                let Ty::Int(it) = ta else {
                    return un("checked trên kiểu không nguyên");
                };
                let (r, ovf) = self.checked(*op, it, va, vb)?;
                let (ptr, _) = self.place(dest)?;
                let tup = G::Struct(vec![gint(it), G::I1]);
                let f0 = self.t();
                self.push(Inst::FieldPtr {
                    d: f0.clone(),
                    ty: tup.clone(),
                    ptr: ptr.clone(),
                    idx: 0,
                });
                self.push(Inst::Store {
                    ty: gint(it),
                    val: r,
                    ptr: Opd::Val(f0),
                });
                let f1 = self.t();
                self.push(Inst::FieldPtr {
                    d: f1.clone(),
                    ty: tup,
                    ptr,
                    idx: 1,
                });
                self.push(Inst::Store {
                    ty: G::I1,
                    val: ovf,
                    ptr: Opd::Val(f1),
                });
                Ok(())
            }
            Rvalue::UnaryOp(op, o) => {
                let (v, ty) = self.operand(o)?;
                let g = gty(self.db, &ty)?;
                let r = match (op, &ty) {
                    (UnOp::Not, Ty::Bool) => self.bin(GB::Xor, &G::I1, v, Opd::Int(G::I1, 1)),
                    (UnOp::Not, Ty::Int(_)) => self.bin(GB::Xor, &g, v, Opd::Int(g.clone(), -1)),
                    (UnOp::Neg, Ty::Int(_)) => self.bin(GB::Sub, &g, Opd::Int(g.clone(), 0), v),
                    (UnOp::Neg, Ty::Float(FloatTy::F64)) => self.fun(FUnOp::Neg, v),
                    _ => return un("UnaryOp trên kiểu lạ"),
                };
                self.store(dest, r, &ty)
            }
            Rvalue::Cast(o, to) => {
                let to = &self.sub(to);
                let (v, from) = self.operand(o)?;
                // số nguyên → f64: `sitofp`/`uitofp` như codegen (mất chính xác ngoài |x| ≤ 2^53 đã chặn bởi `Assert CastLossy` của MIR); f64 → f64: giữ
                match (&from, to) {
                    (Ty::Int(fi), Ty::Float(FloatTy::F64)) if fi.bits() <= 64 => {
                        let op = if fi.signed() {
                            CastOp::SIToFP
                        } else {
                            CastOp::UIToFP
                        };
                        let r = self.cast(op, &gint(*fi), v, &G::F64);
                        return self.store(dest, r, to);
                    }
                    (Ty::Float(FloatTy::F64), Ty::Float(FloatTy::F64)) => {
                        return self.store(dest, v, to);
                    }
                    _ => {}
                }
                // `u8 as char` (như `cast` của codegen): mọi u8 là giá trị vô hướng hợp lệ ⇒ nới không dấu lên i32
                if !matches!(
                    (&from, to),
                    (Ty::Int(_) | Ty::Bool | Ty::Char, Ty::Int(_)) | (Ty::Int(IntTy::U8), Ty::Char)
                ) {
                    return un("Cast ngoài int/bool→int, u8→char");
                }
                if let Ty::Int(it) = to
                    && it.bits() > 64
                {
                    return un("Cast tới 128 bit");
                }
                let (gf, gt) = (gty(self.db, &from)?, gty(self.db, to)?);
                let (bf, bt) = (gf.bits().unwrap_or(0), gt.bits().unwrap_or(0));
                let signed_from = matches!(from, Ty::Int(it) if it.signed());
                let r = if bt == bf {
                    v
                } else if bt < bf {
                    self.cast(CastOp::Trunc, &gf, v, &gt)
                } else {
                    self.cast(
                        if signed_from {
                            CastOp::SExt
                        } else {
                            CastOp::ZExt
                        },
                        &gf,
                        v,
                        &gt,
                    )
                };
                self.store(dest, r, to)
            }
            Rvalue::CastFits(o, to) => {
                let to = &self.sub(to);
                // `ép x as T` không mất thông tin ⇔ (đi-về qua T cho lại x) VÀ (cùng dấu giá trị khi hai kiểu khác dấu); xem `cast_fits` của codegen
                let (v, from) = self.operand(o)?;
                let one = Opd::Int(G::I1, 1);
                if matches!(from, Ty::Bool) || matches!((&from, to), (Ty::Int(IntTy::U8), Ty::Char))
                {
                    return self.store(dest, one, &Ty::Bool);
                }
                // số nguyên → f64 CHÍNH XÁC ⇔ |x| ≤ 2^53 (như `cast_fits` của codegen): ≤ 32 bit luôn đúng; có dấu: (x + 2^53) ≤ 2^54 KHÔNG dấu
                // (bao quanh 64 bit); không dấu: x ≤ 2^53
                if let (Ty::Int(fi), Ty::Float(FloatTy::F64)) = (&from, to) {
                    if fi.bits() > 64 {
                        return un("CastFits 128 bit");
                    }
                    if fi.bits() <= 32 {
                        return self.store(dest, one, &Ty::Bool);
                    }
                    let lim = 1i128 << 53;
                    let ok = if fi.signed() {
                        let sh = self.bin(GB::Add, &G::I64, v, Opd::Int(G::I64, lim));
                        self.cmp(CmpPred::Ule, &G::I64, sh, Opd::Int(G::I64, lim * 2))
                    } else {
                        self.cmp(CmpPred::Ule, &G::I64, v, Opd::Int(G::I64, lim))
                    };
                    return self.store(dest, ok, &Ty::Bool);
                }
                let (Ty::Int(fi), Ty::Int(ti)) = (&from, to) else {
                    return un("CastFits ngoài int→int");
                };
                let (gf, gt) = (gint(*fi), gint(*ti));
                let ext = |s: bool| if s { CastOp::SExt } else { CastOp::ZExt };
                let conv = |lw: &mut Self, v: Opd, a: &G, sa: bool, b: &G| -> Opd {
                    let (ba, bb) = (a.bits().unwrap_or(0), b.bits().unwrap_or(0));
                    if ba == bb {
                        v
                    } else if bb < ba {
                        lw.cast(CastOp::Trunc, a, v, b)
                    } else {
                        lw.cast(ext(sa), a, v, b)
                    }
                };
                let y = conv(self, v.clone(), &gf, fi.signed(), &gt);
                let z = conv(self, y.clone(), &gt, ti.signed(), &gf);
                let mut ok = self.cmp(CmpPred::Eq, &gf, v.clone(), z);
                if fi.signed() != ti.signed() {
                    let negx = if fi.signed() {
                        self.cmp(CmpPred::Slt, &gf, v, Opd::Int(gf.clone(), 0))
                    } else {
                        Opd::Int(G::I1, 0)
                    };
                    let negy = if ti.signed() {
                        self.cmp(CmpPred::Slt, &gt, y, Opd::Int(gt.clone(), 0))
                    } else {
                        Opd::Int(G::I1, 0)
                    };
                    let same = self.cmp(CmpPred::Eq, &G::I1, negx, negy);
                    ok = self.bin(GB::And, &G::I1, ok, same);
                }
                self.store(dest, ok, &Ty::Bool)
            }
            Rvalue::Aggregate(gt_mir::AggregateKind::Array(_), ops) => {
                let (ptr, dty) = self.place(dest)?;
                let Ty::Array(elem, _) = &dty else {
                    return un("Aggregate mảng vào kiểu không phải mảng");
                };
                let elem = (**elem).clone();
                let ge = gty(self.db, &elem)?;
                // V3-11: đọc HẾT toán hạng trước khi ghi phần tử nào của đích (`a ← [a[1], a[0]]`)
                let mut vals = Vec::with_capacity(ops.len());
                for o in ops {
                    vals.push(self.operand(o)?.0);
                }
                for (i, v) in vals.into_iter().enumerate() {
                    if is_unit(&elem) {
                        continue;
                    }
                    let p = self.t();
                    self.push(Inst::IndexPtr {
                        d: p.clone(),
                        elem: ge.clone(),
                        ptr: ptr.clone(),
                        idx: Opd::Int(G::I64, i as i128),
                    });
                    self.push(Inst::Store {
                        ty: ge.clone(),
                        val: v,
                        ptr: Opd::Val(p),
                    });
                }
                Ok(())
            }
            Rvalue::Aggregate(kind, ops) => {
                let kind = &match kind {
                    gt_mir::AggregateKind::Adt(def, v, args) => gt_mir::AggregateKind::Adt(
                        *def,
                        *v,
                        args.iter().map(|a| self.sub(a)).collect(),
                    ),
                    k => k.clone(),
                };
                // V3-11: đọc HẾT toán hạng trước khi ghi tag/trường nào của đích (`p ← (p.1, p.0)`)
                let mut vals: Vec<Option<Opd>> = Vec::with_capacity(ops.len());
                for o in ops {
                    vals.push(Some(self.operand(o)?.0));
                }
                let (ptr, dty) = self.place(dest)?;
                let (field_tys, tag): (Vec<Ty>, Option<u32>) = match (kind, &dty) {
                    (gt_mir::AggregateKind::Tuple, Ty::Tuple(v)) => (v.clone(), None),
                    (gt_mir::AggregateKind::Adt(def, 0, args), Ty::Adt(..))
                        if plain_struct(self.db, def) =>
                    {
                        (
                            crate::variant_fields(self.db, *def, args, 0).map_err(Unsupported)?,
                            None,
                        )
                    }
                    (gt_mir::AggregateKind::Adt(def, v, args), Ty::Adt(..))
                        if !plain_struct(self.db, def) =>
                    {
                        (
                            crate::variant_fields(self.db, *def, args, *v as usize)
                                .map_err(Unsupported)?,
                            Some(*v),
                        )
                    }
                    _ => return un("Aggregate ngoài tuple/struct/enum"),
                };
                if field_tys.len() != ops.len() {
                    return un("Aggregate sai số trường");
                }
                // enum: ghi tag `i64` rồi nhìn vùng payload như struct của biến thể; struct/tuple: chính chỗ đích
                let (cptr, cty) = if let Some(v) = tag {
                    let ge = gty(self.db, &dty)?;
                    let tp = self.t();
                    self.push(Inst::FieldPtr {
                        d: tp.clone(),
                        ty: ge.clone(),
                        ptr: ptr.clone(),
                        idx: 0,
                    });
                    self.push(Inst::Store {
                        ty: G::I64,
                        val: Opd::Int(G::I64, i128::from(v)),
                        ptr: Opd::Val(tp),
                    });
                    let pp = self.t();
                    self.push(Inst::FieldPtr {
                        d: pp.clone(),
                        ty: ge,
                        ptr,
                        idx: 1,
                    });
                    let gfs = field_tys
                        .iter()
                        .map(|t| gty(self.db, t))
                        .collect::<R<Vec<_>>>()?;
                    (Opd::Val(pp), G::Struct(gfs))
                } else {
                    (ptr, gty(self.db, &dty)?)
                };
                for (i, ft) in field_tys.iter().enumerate() {
                    if is_unit(ft) {
                        continue;
                    }
                    let Some(v) = vals[i].take() else {
                        return un("Aggregate: toán hạng đã dùng");
                    };
                    let fp = self.t();
                    self.push(Inst::FieldPtr {
                        d: fp.clone(),
                        ty: cty.clone(),
                        ptr: cptr.clone(),
                        idx: i as u32,
                    });
                    let g = gty(self.db, ft)?;
                    self.push(Inst::Store {
                        ty: g,
                        val: v,
                        ptr: Opd::Val(fp),
                    });
                }
                Ok(())
            }
            Rvalue::Ref(_, _, place) => {
                let (ptr, pty, meta) = self.place_m(place)?;
                let (dptr, dty) = self.place(dest)?;
                gty(self.db, &dty)?;
                if matches!(pty, Ty::Str | Ty::Slice(_)) {
                    // tham chiếu tới chỗ không kích thước ⇒ con trỏ béo `{ptr, len}`
                    let Some(len) = meta else {
                        return un("Ref tới slice không có độ dài");
                    };
                    let fat = gty(self.db, &dty)?;
                    let (p0, p1) = (self.t(), self.t());
                    self.push(Inst::FieldPtr {
                        d: p0.clone(),
                        ty: fat.clone(),
                        ptr: dptr.clone(),
                        idx: 0,
                    });
                    self.push(Inst::Store {
                        ty: G::Ptr,
                        val: ptr,
                        ptr: Opd::Val(p0),
                    });
                    self.push(Inst::FieldPtr {
                        d: p1.clone(),
                        ty: fat,
                        ptr: dptr,
                        idx: 1,
                    });
                    self.push(Inst::Store {
                        ty: G::I64,
                        val: len,
                        ptr: Opd::Val(p1),
                    });
                    return Ok(());
                }
                // địa chỉ của chỗ chính là con trỏ: ghi vào chỗ đích kiểu `&T`
                self.push(Inst::Store {
                    ty: G::Ptr,
                    val: ptr,
                    ptr: dptr,
                });
                Ok(())
            }
            Rvalue::Discriminant(place) => {
                let (ptr, ty) = self.place(place)?;
                let Ty::Adt(..) = &ty else {
                    return un("Discriminant của kiểu không phải enum");
                };
                let ge = gty(self.db, &ty)?;
                let f = self.t();
                self.push(Inst::FieldPtr {
                    d: f.clone(),
                    ty: ge,
                    ptr,
                    idx: 0,
                });
                let d = self.t();
                self.push(Inst::Load {
                    d: d.clone(),
                    ty: G::I64,
                    ptr: Opd::Val(f),
                });
                self.store(dest, Opd::Val(d), &Ty::Int(IntTy::Usize))
            }
            Rvalue::Len(place) => {
                let (_, ty, meta) = self.place_m(place)?;
                let len = match (ty, meta) {
                    (Ty::Array(_, n), _) => Opd::Int(G::I64, i128::from(n)),
                    (Ty::Slice(_) | Ty::Str, Some(m)) => m,
                    _ => return un("Len của kiểu không phải mảng/slice"),
                };
                self.store(dest, len, &Ty::Int(IntTy::Usize))
            }
            Rvalue::Repeat(o, n) => {
                let (ptr, dty) = self.place(dest)?;
                let Ty::Array(elem, _) = &dty else {
                    return un("Repeat vào kiểu không phải mảng");
                };
                let elem = (**elem).clone();
                let (v, _) = self.operand(o)?;
                if is_unit(&elem) {
                    return Ok(());
                }
                let ge = gty(self.db, &elem)?;
                if *n > 64 {
                    // ADR-P2-13 §13.2 S16: n > 64 ⇒ VÒNG đúng hình `repeat` của codegen (ô đếm `i64` ← 0; `rep.cond`: `icmp ult i, n`;
                    // `rep.body`: `indexptr` + `store v` + `i ← i + 1`; `rep.end`); n ≤ 64 giữ trải phẳng bên dưới
                    self.extra += 1;
                    let k = self.extra;
                    let ctr = format!("rp{k}");
                    self.aux_slots.push((ctr.clone(), G::I64));
                    self.push(Inst::Store {
                        ty: G::I64,
                        val: Opd::Int(G::I64, 0),
                        ptr: Opd::Slot(ctr.clone()),
                    });
                    let (cond, body, end) = (
                        format!("rt{k}.rcond"),
                        format!("rt{k}.rbody"),
                        format!("rt{k}.rend"),
                    );
                    self.finish(Term::Br(cond.clone()), Some(cond.clone()));
                    let i = self.load_val(G::I64, Opd::Slot(ctr.clone()));
                    let lt = self.cmp(
                        CmpPred::Ult,
                        &G::I64,
                        i.clone(),
                        Opd::Int(G::I64, i128::from(*n)),
                    );
                    self.finish(Term::CondBr(lt, body.clone(), end.clone()), Some(body));
                    let p = self.t();
                    self.push(Inst::IndexPtr {
                        d: p.clone(),
                        elem: ge.clone(),
                        ptr: ptr.clone(),
                        idx: i.clone(),
                    });
                    self.push(Inst::Store {
                        ty: ge,
                        val: v,
                        ptr: Opd::Val(p),
                    });
                    let next = self.bin(GB::Add, &G::I64, i, Opd::Int(G::I64, 1));
                    self.push(Inst::Store {
                        ty: G::I64,
                        val: next,
                        ptr: Opd::Slot(ctr),
                    });
                    self.finish(Term::Br(cond), Some(end));
                    return Ok(());
                }
                for i in 0..*n {
                    let p = self.t();
                    self.push(Inst::IndexPtr {
                        d: p.clone(),
                        elem: ge.clone(),
                        ptr: ptr.clone(),
                        idx: Opd::Int(G::I64, i128::from(i)),
                    });
                    self.push(Inst::Store {
                        ty: ge.clone(),
                        val: v.clone(),
                        ptr: Opd::Val(p),
                    });
                }
                Ok(())
            }
        }
    }

    fn binop(&mut self, op: BinOp, ta: &Ty, a: Opd, b: Opd) -> R<(Opd, Ty)> {
        if *ta == Ty::Float(FloatTy::F64) {
            // như codegen: `fadd/fsub/fmul/fdiv` (không cờ), so sánh có thứ tự `o*`, `!=` = `une`
            let arith = |o| (Some(o), None);
            let rel = |p| (None, Some(p));
            let (ar, cp) = match op {
                BinOp::Add => arith(FBinOp::Add),
                BinOp::Sub => arith(FBinOp::Sub),
                BinOp::Mul => arith(FBinOp::Mul),
                BinOp::Div => arith(FBinOp::Div),
                BinOp::Lt => rel(FCmpPred::Olt),
                BinOp::Le => rel(FCmpPred::Ole),
                BinOp::Gt => rel(FCmpPred::Ogt),
                BinOp::Ge => rel(FCmpPred::Oge),
                BinOp::Eq => rel(FCmpPred::Oeq),
                BinOp::Ne => rel(FCmpPred::Une),
                _ => return un("BinaryOp f64 lạ"),
            };
            return Ok(match (ar, cp) {
                (Some(o), _) => (self.fbin(o, a, b), ta.clone()),
                (None, Some(p)) => (self.fcmp(p, a, b), Ty::Bool),
                (None, None) => return un("BinaryOp f64 lạ"),
            });
        }
        // `&str == &str` / `!=` (FB-C13; ADR-P2-13 §13.2 S17): như codegen — `gritrt_bytes_eq(ap, an, bp, bn) → i32` rồi `icmp ne 0` (`Eq`) / `icmp eq 0` (`Ne`)
        if matches!(op, BinOp::Eq | BinOp::Ne)
            && matches!(ta, Ty::Ref(false, inner) if matches!(**inner, Ty::Str))
        {
            let (ap, an) = self.split_fat(a);
            let (bp, bn) = self.split_fat(b);
            let Some(r) = self.io_call("gritrt_bytes_eq", G::I32, vec![ap, an, bp, bn]) else {
                return un("&str ==: không có kết quả");
            };
            let pred = if op == BinOp::Eq {
                CmpPred::Ne
            } else {
                CmpPred::Eq
            };
            return Ok((self.cmp(pred, &G::I32, r, Opd::Int(G::I32, 0)), Ty::Bool));
        }
        let (g, signed) = match ta {
            Ty::Int(it) => (gint(*it), it.signed()),
            Ty::Bool => (G::I1, false),
            Ty::Char => (G::I32, false),
            _ => return un("BinaryOp trên kiểu không nguyên"),
        };
        let pick = |s: CmpPred, u: CmpPred| if signed { s } else { u };
        let (r, rty) = match op {
            BinOp::Add | BinOp::AddWrap => (self.bin(GB::Add, &g, a, b), ta.clone()),
            BinOp::Sub | BinOp::SubWrap => (self.bin(GB::Sub, &g, a, b), ta.clone()),
            BinOp::Mul | BinOp::MulWrap => (self.bin(GB::Mul, &g, a, b), ta.clone()),
            BinOp::Div => (
                self.bin(if signed { GB::SDiv } else { GB::UDiv }, &g, a, b),
                ta.clone(),
            ),
            BinOp::Rem => (
                self.bin(if signed { GB::SRem } else { GB::URem }, &g, a, b),
                ta.clone(),
            ),
            BinOp::BitAnd => (self.bin(GB::And, &g, a, b), ta.clone()),
            BinOp::Eq => (self.cmp(CmpPred::Eq, &g, a, b), Ty::Bool),
            BinOp::Ne => (self.cmp(CmpPred::Ne, &g, a, b), Ty::Bool),
            BinOp::Lt => (
                self.cmp(pick(CmpPred::Slt, CmpPred::Ult), &g, a, b),
                Ty::Bool,
            ),
            BinOp::Le => (
                self.cmp(pick(CmpPred::Sle, CmpPred::Ule), &g, a, b),
                Ty::Bool,
            ),
            BinOp::Gt => (
                self.cmp(pick(CmpPred::Sgt, CmpPred::Ugt), &g, a, b),
                Ty::Bool,
            ),
            BinOp::Ge => (
                self.cmp(pick(CmpPred::Sge, CmpPred::Uge), &g, a, b),
                Ty::Bool,
            ),
            BinOp::AddSat | BinOp::SubSat | BinOp::MulSat => return un("phép bão hoà"),
        };
        Ok((r, rty))
    }

    /// `(kết quả bao quanh, có tràn: i1)` bằng công thức tường minh (không intrinsic).
    fn checked(&mut self, op: BinOp, it: IntTy, a: Opd, b: Opd) -> R<(Opd, Opd)> {
        let g = gint(it);
        let signed = it.signed();
        let zero = Opd::Int(g.clone(), 0);
        match op {
            BinOp::Add => {
                let r = self.bin(GB::Add, &g, a.clone(), b.clone());
                let o = if signed {
                    let x = self.bin(GB::Xor, &g, a, r.clone());
                    let y = self.bin(GB::Xor, &g, b, r.clone());
                    let z = self.bin(GB::And, &g, x, y);
                    self.cmp(CmpPred::Slt, &g, z, zero)
                } else {
                    self.cmp(CmpPred::Ult, &g, r.clone(), a)
                };
                Ok((r, o))
            }
            BinOp::Sub => {
                let r = self.bin(GB::Sub, &g, a.clone(), b.clone());
                let o = if signed {
                    let x = self.bin(GB::Xor, &g, a.clone(), b);
                    let y = self.bin(GB::Xor, &g, a, r.clone());
                    let z = self.bin(GB::And, &g, x, y);
                    self.cmp(CmpPred::Slt, &g, z, zero)
                } else {
                    self.cmp(CmpPred::Ult, &g, a, b)
                };
                Ok((r, o))
            }
            BinOp::Mul => {
                let wide = match it.bits() {
                    8 => G::I16,
                    16 => G::I32,
                    32 => G::I64,
                    // nhân i128 trên x86_64 LLVM hạ tại chỗ (không gọi `__multi3`/`__muloti4`); công thức như các độ rộng nhỏ
                    64 => G::I128,
                    _ => return un("nhân có kiểm 128 bit"),
                };
                let ext = if signed { CastOp::SExt } else { CastOp::ZExt };
                let wa = self.cast(ext, &g, a.clone(), &wide);
                let wb = self.cast(ext, &g, b.clone(), &wide);
                let wm = self.bin(GB::Mul, &wide, wa, wb);
                let r = self.cast(CastOp::Trunc, &wide, wm.clone(), &g);
                let back = self.cast(ext, &g, r.clone(), &wide);
                let o = self.cmp(CmpPred::Ne, &wide, back, wm);
                Ok((r, o))
            }
            _ => un("CheckedBinaryOp ngoài Add/Sub/Mul"),
        }
    }

    fn terminator(&mut self, bi: usize, t: &TerminatorKind) -> R<()> {
        match t {
            TerminatorKind::Goto(b) => self.finish(Term::Br(Self::block_name(b.index())), None),
            TerminatorKind::Return => {
                let rty = self.local_tys[0].clone();
                if is_unit(&rty) {
                    self.finish(Term::Ret(None), None);
                } else {
                    let (v, ty) = self.load(&Place::local(gt_mir::Local(0)))?;
                    let g = gty(self.db, &ty)?;
                    // ADR-P2-03 (như codegen): `_0` chứa Secret — giá trị đã nạp; xoá bản trong ô nhớ trước khi trả về
                    if self.db.secret_used && self.db.contains_secret(&ty) {
                        let s = self.slot(0)?;
                        self.secret_wipe(Opd::Slot(s), &ty)?;
                    }
                    self.finish(Term::Ret(Some((g, v))), None);
                }
            }
            TerminatorKind::Unreachable => self.finish(Term::Abort("unreachable".into()), None),
            TerminatorKind::SwitchInt {
                discr,
                targets,
                otherwise,
            } => {
                let (d, ty) = self.operand(discr)?;
                let g = gty(self.db, &ty)?;
                if !g.is_int() {
                    return un("SwitchInt trên kiểu không nguyên");
                }
                for (k, (val, tgt)) in targets.iter().enumerate() {
                    let c = self.cmp(
                        CmpPred::Eq,
                        &g,
                        d.clone(),
                        Opd::Int(g.clone(), *val as i128),
                    );
                    let next = format!("bb{bi}.sw{k}");
                    self.finish(
                        Term::CondBr(c, Self::block_name(tgt.index()), next.clone()),
                        Some(next),
                    );
                }
                self.finish(Term::Br(Self::block_name(otherwise.index())), None);
            }
            TerminatorKind::Assert {
                cond,
                expected,
                kind,
                target,
            } => {
                let (c, _) = self.operand(cond)?;
                if let AssertKind::CastLossy { .. } = kind {
                    // vẫn hạ được: chỉ cần `cond`
                }
                self.extra += 1;
                let bad = format!("bb{bi}.abort{}", self.extra);
                let tgt = Self::block_name(target.index());
                let term = if *expected {
                    Term::CondBr(c, tgt, bad.clone())
                } else {
                    Term::CondBr(c, bad.clone(), tgt)
                };
                self.finish(term, Some(bad));
                self.finish(Term::Abort(kind.name().to_string()), None);
            }
            TerminatorKind::Call {
                callee,
                args,
                dest,
                target,
                ..
            } => {
                // intrinsic `len` của slice/`str`: đọc trường độ dài của con trỏ béo (không có thân MIR)
                if let gt_mir::Callee::Fn { node, .. } = callee
                    && matches!(
                        self.cx.keys.get(node).map(String::as_str),
                        Some("$prelude::[T0]::len" | "$prelude::str::len")
                    )
                    && args.len() == 1
                    && let Some(tg) = target
                {
                    let (v, _) = self.operand(&args[0])?;
                    let fat = G::Struct(vec![G::Ptr, G::I64]);
                    self.extra += 1;
                    let sname = format!("len{}", self.extra);
                    self.aux_slots.push((sname.clone(), fat.clone()));
                    self.push(Inst::Store {
                        ty: fat.clone(),
                        val: v,
                        ptr: Opd::Slot(sname.clone()),
                    });
                    let f1 = self.t();
                    self.push(Inst::FieldPtr {
                        d: f1.clone(),
                        ty: fat,
                        ptr: Opd::Slot(sname),
                        idx: 1,
                    });
                    let l = self.t();
                    self.push(Inst::Load {
                        d: l.clone(),
                        ty: G::I64,
                        ptr: Opd::Val(f1),
                    });
                    self.store(dest, Opd::Val(l), &Ty::Int(IntTy::Usize))?;
                    self.finish(Term::Br(Self::block_name(tg.index())), None);
                    return Ok(());
                }
                if let gt_mir::Callee::Fn { node, generics } = callee
                    && !self.cx.bodies.contains_key(node)
                    && let Some(key) = self.cx.keys.get(node)
                {
                    // V3-14c / ROADMAP 10a: lời gọi phân kỳ (`target: None`) tới hàm không thân MIR: `core::abort` (loại abort `abort`, như `Intr::Abort`
                    // của codegen và thông dịch MIR) và `core::exit` (ADR-P2-13 D1: `call @gritrt_exit(i32)` rồi bẫy `unreachable` như `trap.*` sau
                    // `gritrt_exit` của codegen); hàm không thân khác ⇒ `Unsupported` có đếm.
                    let Some(tg) = target else {
                        if key.ends_with("core::exit") {
                            let vals = self.read_args_then_wipe(bi, args)?;
                            let [code] = vals.as_slice() else {
                                return un("core::exit: cần đúng một đối số");
                            };
                            self.push(Inst::Call {
                                d: None,
                                ret: G::Void,
                                callee: "gritrt_exit".to_string(),
                                args: vec![code.clone()],
                            });
                            self.finish(Term::Abort("unreachable".into()), None);
                            return Ok(());
                        }
                        if !key.ends_with("core::abort") {
                            return un("Call không trở về");
                        }
                        self.read_args_then_wipe(bi, args)?;
                        self.finish(Term::Abort("abort".into()), None);
                        return Ok(());
                    };
                    let gs: Vec<Ty> = generics.iter().map(|g| self.sub(g)).collect();
                    if self.runtime_call(key, &gs, args, dest)? {
                        self.finish(Term::Br(Self::block_name(tg.index())), None);
                        return Ok(());
                    }
                }
                let inst = match callee {
                    gt_mir::Callee::Fn { node, generics } => Instance {
                        node: *node,
                        args: generics.iter().map(|g| self.sub(g)).collect(),
                    },
                    gt_mir::Callee::TraitMethod {
                        trait_def,
                        member,
                        self_ty,
                        generics,
                    } => {
                        // đơn hình hoá: thế tham số của instance đang hạ rồi phân giải NGAY bằng bảng impl (một nguồn với codegen/thông dịch MIR)
                        let st = self.sub(self_ty);
                        let ga: Vec<Ty> = generics.iter().map(|g| self.sub(g)).collect();
                        if st.has_param() || st.has_infer() {
                            return un("TraitMethod trên kiểu chưa thế");
                        }
                        let Some((node, all)) =
                            self.db.resolve_trait_method(*trait_def, *member, &st, &ga)
                        else {
                            return un("TraitMethod không phân giải được");
                        };
                        Instance { node, args: all }
                    }
                    gt_mir::Callee::Value(o) => {
                        return self.indirect_call(o, args, dest, *target, bi);
                    }
                };
                let Some((name, rty)) = self.cx.sig(&inst) else {
                    return un(format!(
                        "Call tới hàm ngoài tập con: {}",
                        self.cx.keys.get(&inst.node).map_or("?", |k| k.as_str())
                    ));
                };
                self.calls.push(inst);
                let Some(tg) = target else {
                    // lời gọi PHÂN KỲ (V3-14c / 10a): đọc đối số, xoá chỗ nguồn Secret (ĐÚNG `gt_mir::secret::divergent_call_wipes`, như codegen và
                    // thông dịch MIR), gọi, rồi bẫy `unreachable` nếu callee vẫn trả về (như `trap_block(UNREACHABLE)` của codegen)
                    let vals = self.read_args_then_wipe(bi, args)?;
                    self.push(Inst::Call {
                        d: None,
                        ret: G::Void,
                        callee: name,
                        args: vals,
                    });
                    self.finish(Term::Abort("unreachable".into()), None);
                    return Ok(());
                };
                let vals = self.read_args(args)?;
                if is_unit(&rty) {
                    self.push(Inst::Call {
                        d: None,
                        ret: G::Void,
                        callee: name,
                        args: vals,
                    });
                } else {
                    let d = self.t();
                    let g = gty(self.db, &rty)?;
                    self.push(Inst::Call {
                        d: Some(d.clone()),
                        ret: g,
                        callee: name,
                        args: vals,
                    });
                    self.store(dest, Opd::Val(d), &rty)?;
                }
                self.finish(Term::Br(Self::block_name(tg.index())), None);
            }
            TerminatorKind::Drop { place, target }
                if self.alias.contains_key(&place.local.index()) =>
            {
                // V3-10a: bí danh của static — không chạy Drop lên global
                self.finish(Term::Br(Self::block_name(target.index())), None)
            }
            TerminatorKind::Drop { place, target } => {
                // drop glue: MỘT nguồn sự thật `TypeDb::drop_glue` (như codegen LLVM và thông dịch MIR); glue rỗng (vd `T` thế bằng kiểu số) ⇒ chỉ nhảy
                let Some(pty) = gt_mir::types::place_ty(self.body, place) else {
                    return un("Drop: không biết kiểu chỗ");
                };
                let ty = self.sub(&pty);
                if ty.has_param() || ty.has_infer() {
                    return un("Drop trên kiểu chưa thế");
                }
                let g = self
                    .db
                    .drop_glue(&ty)
                    .map_err(|e| Unsupported(format!("drop glue: {e}")))?;
                if !g.is_nothing() {
                    // như codegen: glue có việc chỉ trên thân ĐÃ elaboration (cờ drop nằm trong MIR)
                    if !self.body.drops_elaborated {
                        return un("Drop có glue trên thân chưa elaboration");
                    }
                    let (ptr, pty2) = self.place(place)?;
                    if pty2 != ty {
                        return un("Drop: kiểu chỗ lệch");
                    }
                    self.drop_glue_at(ptr, &ty, &g)?;
                }
                self.finish(Term::Br(Self::block_name(target.index())), None)
            }
        }
        Ok(())
    }
}

/// Hạ một thân `Fn` không generic. Trả hàm GLIR (chưa verify) hoặc lý do chưa hạ được.
pub fn lower_body(db: &TypeDb, body: &Body) -> R<Func> {
    let keys = BTreeMap::new();
    let cx = Ctx {
        db,
        keys: &keys,
        defs: &[],
        bodies: BTreeMap::new(),
        sigs: RefCell::new(Sigs::new()),
    };
    let inst = Instance {
        node: body.node,
        args: Vec::new(),
    };
    let (f, globals, _, _, tramps, _) = lower_inst(&cx, body, &inst)?;
    if !tramps.is_empty() {
        return un("thân dùng spawn: cần lower_module (bước đệm)");
    }
    if !globals.is_empty() {
        return un("thân dùng chuỗi hằng: cần lower_module");
    }
    Ok(f)
}

/// Tên hàm GLIR từ khoá thân MIR: ký tự ngoài `[A-Za-z0-9_.]` đổi thành `_`; nếu có đổi thì thêm hậu tố băm khoá để KHÔNG trùng tên.
#[must_use]
pub fn glir_name(key: &str) -> String {
    let clean: String = key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean == key {
        clean
    } else {
        format!(
            "{clean}.{:06x}",
            gt_types::fnv1a64(key.as_bytes()) & 0xff_ffff
        )
    }
}

/// Tên hàm GLIR của một instance: không đối số kiểu ⇒ `glir_name(key)`; có ⇒ `glir_name(key)` + `.` + băm 64 bit của khoá CHUẨN
/// (đúng phần băm của `gt_types::instance_name`, nên hai instance khác nhau không trùng tên).
#[must_use]
pub fn inst_name(key: &str, args: &[Ty], defs: &[gt_resolve::Def]) -> String {
    if args.is_empty() {
        return glir_name(key);
    }
    let (sym, _) = gt_types::instance_name(key, args, defs);
    let hash = sym.rsplit('.').next().unwrap_or_default();
    format!("{}.{hash}", glir_name(key))
}

/// Kết quả hạ cả tập thân.
pub struct Lowered {
    pub module: gt_glir::Module,
    /// tên hàm GLIR → instance, cho MỌI hàm INSTANCE trong `module` (KHÔNG gồm bước đệm `gt.tramp.<k>` — hàm hỗ trợ, không phải instance; xem `tramps`)
    pub funcs: BTreeMap<String, Instance>,
    /// bước đệm `spawn` (ADR-P2-13 §4.2): tên `gt.tramp.<k>` → instance worker mà nó gọi
    pub tramps: BTreeMap<String, Instance>,
    /// instance không hạ được: (khoá thân, instance, lý do)
    pub bad: Vec<(String, Instance, Unsupported)>,
    /// khoá các thân `Fn` generic không có instance nào (không hạ)
    pub no_instance: Vec<String>,
    /// NGUYÊN NHÂN GỐC của từng instance trong `bad` (ADR-P2-02 (i′) vế 4, ROADMAP 0d #8): đi theo cạnh "callee không hạ được" tới
    /// instance bị loại TRỰC TIẾP (lý do riêng) rồi lấy lý do đó; chỉ để báo cáo/đo, không ảnh hưởng đầu ra hạ.
    pub root_cause: BTreeMap<Instance, String>,
}

/// worker mà một `call @gritrt_spawn(fn @gt.tramp.of.<worker>, …)` (tên tạm, trước khi đánh số) sẽ chạy
fn pending_target(i: &Inst) -> Option<&str> {
    match i {
        Inst::Call { callee, args, .. } if callee == "gritrt_spawn" => match args.first() {
            Some(Opd::Func(n)) => n.strip_prefix(TRAMP_PENDING),
            _ => None,
        },
        _ => None,
    }
}

/// Hạ cả tập thân: hàm nào gọi (trực tiếp) hàm cùng tập con thì được hạ kèm lời gọi; hàm gọi tới hàm không hạ được bị loại (lặp tới điểm cố định).
#[must_use]
pub fn lower_module(t: &gt_types::TypesOutput, mir: &gt_mir::MirOutput) -> Lowered {
    let db = &t.db;
    let fns: Vec<&Body> = mir
        .bodies
        .iter()
        .filter(|b| b.kind == BodyKind::Fn)
        .collect();
    let cx = Ctx {
        db,
        keys: &mir.keys,
        defs: &t.resolve.defs,
        // thân hợp đồng `⊳`/`⊲` (M7 chèn lời gọi tới chúng tại điểm gọi — FB-P2-03): hạ theo nhu cầu như hàm thường (codegen LLVM cũng vậy)
        bodies: mir
            .bodies
            .iter()
            .filter(|b| {
                matches!(
                    b.kind,
                    BodyKind::Fn
                        | BodyKind::Pre
                        | BodyKind::Post
                        | BodyKind::Const
                        | BodyKind::Static
                )
            })
            .map(|b| (b.node, b))
            .collect(),
        sigs: RefCell::new(Sigs::new()),
    };
    let mut ok: BTreeMap<String, (Instance, Func)> = BTreeMap::new();
    let mut bad: Vec<(String, Instance, Unsupported)> = Vec::new();
    let mut globals: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    // static mà từng hàm (theo tên GLIR) nhắc tới
    let mut refs = BTreeMap::<String, Vec<String>>::new();
    let mut fn_uses: BTreeMap<String, Vec<gt_ast::NodeId>> = BTreeMap::new();
    // bước đệm `spawn` theo tên GLIR của worker (một instance worker ⇒ một bước đệm; đổi tên tạm → `gt.tramp.<k>` sau điểm cố định)
    let mut tramp_specs: BTreeMap<String, Tramp> = BTreeMap::new();
    // FB-G2-04: tên GLIR trùng giữa hai instance khác nhau (va chạm băm 24 bit của `glir_name`) ⇒ loại CẢ HAI (fail-closed; lời gọi theo tên
    // sẽ trỏ nhầm thân), không ghi đè im lặng
    let mut clash: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    // gốc: thân không generic (instance args=[]) và mọi instance của bảng M4; thêm theo nhu cầu các instance được gọi (vd hàm generic của
    // prelude — không có trong bảng M4), như hàng đợi `pending` của codegen LLVM
    let mut seen: std::collections::BTreeSet<Instance> = std::collections::BTreeSet::new();
    let mut queue: std::collections::VecDeque<Instance> = std::collections::VecDeque::new();
    for b in &fns {
        if db.fn_params(b.sig_node).is_empty() {
            queue.push_back(Instance {
                node: b.node,
                args: Vec::new(),
            });
        }
    }
    queue.extend(
        t.instances
            .iter()
            .filter(|i| !i.args.is_empty() && cx.bodies.contains_key(&i.node))
            .cloned(),
    );
    // M4 ghi node chữ ký, GLIR cần node của chính thân hợp đồng.
    for b in mir
        .bodies
        .iter()
        .filter(|b| matches!(b.kind, BodyKind::Pre | BodyKind::Post))
    {
        queue.extend(
            t.prelude_contract_instances
                .iter()
                .filter(|i| i.node == b.sig_node)
                .map(|i| Instance {
                    node: b.node,
                    args: i.args.clone(),
                }),
        );
    }
    while let Some(inst) = queue.pop_front() {
        if !seen.insert(inst.clone()) {
            continue;
        }
        let Some(b) = cx.bodies.get(&inst.node).copied() else {
            continue;
        };
        if seen.len() > 2 * gt_types::MAX_PROGRAM_INSTANCES {
            bad.push((
                b.key.clone(),
                inst,
                Unsupported("quá nhiều instance".into()),
            ));
            continue;
        }
        if inst
            .args
            .iter()
            .any(|a| a.depth() > gt_types::MAX_INSTANCE_DEPTH)
        {
            bad.push((
                b.key.clone(),
                inst,
                Unsupported("instance lồng quá sâu".into()),
            ));
            continue;
        }
        match lower_inst(&cx, b, &inst) {
            Ok((f, gs, calls, uses, tramps, fn_refs)) => {
                queue.extend(calls.into_iter().filter(|c| !seen.contains(c)));
                let conflict = gs
                    .iter()
                    .any(|g| globals.get(&g.name).is_some_and(|x| *x != g.bytes));
                if conflict {
                    bad.push((
                        b.key.clone(),
                        inst,
                        Unsupported("global trùng tên khác nội dung".into()),
                    ));
                    continue;
                }
                if clash.contains(&f.name) || ok.contains_key(&f.name) {
                    if let Some((pi, _)) = ok.remove(&f.name) {
                        let key = cx
                            .bodies
                            .get(&pi.node)
                            .map_or(f.name.clone(), |b| b.key.clone());
                        bad.push((key, pi, Unsupported("tên GLIR trùng".into())));
                    }
                    clash.insert(f.name.clone());
                    bad.push((b.key.clone(), inst, Unsupported("tên GLIR trùng".into())));
                    continue;
                }
                for g in gs {
                    globals.insert(g.name, g.bytes);
                }
                refs.insert(f.name.clone(), fn_refs);
                fn_uses.insert(f.name.clone(), uses);
                for t in tramps {
                    tramp_specs.entry(t.callee.clone()).or_insert(t);
                }
                ok.insert(f.name.clone(), (inst, f));
            }
            Err(u) => bad.push((b.key.clone(), inst, u)),
        }
    }
    // Điểm cố định: hàm bị loại nếu gọi hàm không hạ được HOẶC nhắc static không dùng được (hàm khởi tạo không hạ được, hoặc nằm trong vòng
    // khởi tạo). Thứ tự khởi tạo (ADR-P2-02 Q8): phụ thuộc BẮC CẦU trước — tính độc lập với codegen, trên GLIR đã hạ (mọi chỗ nhắc ⇒ phụ
    // thuộc, đúng hợp đồng G0112); duyệt theo tên static ⇒ tất định. Vòng ⇒ mọi static trên vòng bị loại (fail-closed).
    let init_of = |n: &gt_ast::NodeId| {
        cx.bodies
            .get(n)
            .map(|b| inst_name(&b.key, &[], &t.resolve.defs))
    };
    let mut unavail: std::collections::BTreeSet<gt_ast::NodeId> = std::collections::BTreeSet::new();
    // cạnh bị loại vì callee (tên hàm bị loại → tên callee thiếu đầu tiên), chỉ để tính `root_cause`
    let mut blocked_by: BTreeMap<String, String> = BTreeMap::new();
    // V4-16(b): exe trực tiếp chỉ dựng (và khởi tạo static của) hàm TỚI ĐƯỢC từ `main`; GLIR hạ mọi hàm gốc nên một static chỉ được nhắc trong hàm
    // chết bị kéo vào `statics` và abort trước `main`. Cùng quy tắc tìm `main` với `gt_codegen_llvm::find_main` (đúng MỘT thân `<tệp>::main`, không tham số).
    // Không có `main` duy nhất (thư viện/test hạ từng phần) hoặc `main` không hạ được ⇒ giữ hành vi cũ (mọi hàm là gốc).
    let main_name: Option<String> = {
        let mut c = fns.iter().filter(|b| {
            b.key.ends_with("::main") && b.key.matches("::").count() == 1 && b.arg_count == 0
        });
        match (c.next(), c.next()) {
            (Some(b), None) => Some(inst_name(&b.key, &[], &t.resolve.defs)),
            _ => None,
        }
    };
    let order: Vec<gt_ast::NodeId> = loop {
        let names: std::collections::BTreeSet<String> = ok.keys().cloned().collect();
        // static sống = được nhắc bởi hàm tới được từ `main` (bắc cầu qua lời gọi, bước đệm spawn và hàm khởi tạo của static sống)
        let live: Option<std::collections::BTreeSet<gt_ast::NodeId>> =
            main_name.as_ref().filter(|m| names.contains(*m)).map(|m| {
                let mut live = std::collections::BTreeSet::new();
                let mut seen_fn: std::collections::BTreeSet<String> =
                    std::collections::BTreeSet::new();
                let mut stack = vec![m.clone()];
                while let Some(n) = stack.pop() {
                    if !seen_fn.insert(n.clone()) {
                        continue;
                    }
                    let Some((_, f)) = ok.get(&n) else { continue };
                    stack.extend(refs.get(&n).into_iter().flatten().cloned());
                    for d in fn_uses.get(&n).into_iter().flatten() {
                        if live.insert(*d)
                            && let Some(i) = init_of(d)
                        {
                            stack.push(i);
                        }
                    }
                    for i in f.blocks.iter().flat_map(|b| &b.insts) {
                        if let Inst::Call { callee, .. } = i {
                            stack.push(callee.clone());
                        }
                        if let Some(c) = pending_target(i) {
                            stack.push(c.to_string());
                        }
                    }
                }
                live
            });
        let avail = |n: &gt_ast::NodeId| {
            !unavail.contains(n)
                && init_of(n).is_some_and(|i| names.contains(&i))
                && live.as_ref().is_none_or(|l| l.contains(n))
        };
        let drop: Vec<(String, &str)> = ok
            .values()
            .filter_map(|(_, f)| {
                let missing = refs
                    .get(&f.name)
                    .into_iter()
                    .flatten()
                    .any(|c| !names.contains(c))
                    || f.blocks.iter().flat_map(|b| &b.insts).any(|i| {
                        matches!(i, Inst::Call { callee, .. }
                            if !names.contains(callee) && runtime_decl(callee).is_none())
                            || pending_target(i).is_some_and(|c| !names.contains(c))
                    });
                if missing {
                    return Some((f.name.clone(), "callee không hạ được"));
                }
                fn_uses
                    .get(&f.name)
                    .is_some_and(|u| u.iter().any(|n| !avail(n)))
                    .then(|| (f.name.clone(), "nhắc static không dùng được"))
            })
            .collect();
        if !drop.is_empty() {
            for (n, why) in drop {
                if why == "callee không hạ được"
                    && let Some((_, f)) = ok.get(&n)
                    && let Some(c) = f
                        .blocks
                        .iter()
                        .flat_map(|b| &b.insts)
                        .find_map(|i| match i {
                            Inst::Call { callee, .. }
                                if !names.contains(callee) && runtime_decl(callee).is_none() =>
                            {
                                Some(callee.clone())
                            }
                            i => pending_target(i)
                                .filter(|c| !names.contains(*c))
                                .map(str::to_string),
                        })
                        .or_else(|| refs.get(&n)?.iter().find(|c| !names.contains(*c)).cloned())
                {
                    blocked_by.insert(n.clone(), c);
                }
                // static không dùng được: cạnh tới hàm khởi tạo của nó (để `root_cause` đi tiếp tới lý do khởi tạo không hạ được)
                if why == "nhắc static không dùng được"
                    && let Some(i) = fn_uses
                        .get(&n)
                        .and_then(|u| u.iter().find(|x| !avail(x)))
                        .and_then(init_of)
                {
                    blocked_by.insert(n.clone(), i);
                }
                if let Some((inst, _)) = ok.remove(&n) {
                    let key = cx.bodies.get(&inst.node).map_or(n, |b| b.key.clone());
                    bad.push((key, inst, Unsupported(why.into())));
                }
            }
            continue;
        }
        // static được dùng bởi ít nhất một hàm còn lại
        let key_of =
            |n: &gt_ast::NodeId| cx.bodies.get(n).map(|b| static_name(b)).unwrap_or_default();
        let used: std::collections::BTreeSet<(String, gt_ast::NodeId)> = ok
            .keys()
            .filter_map(|f| fn_uses.get(f))
            .flatten()
            .map(|n| (key_of(n), *n))
            .collect();
        // phụ thuộc của từng static: static nhắc bởi mọi hàm tới được từ hàm khởi tạo của nó
        let deps = |s: &gt_ast::NodeId| -> std::collections::BTreeSet<(String, gt_ast::NodeId)> {
            let mut out = std::collections::BTreeSet::new();
            let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
            let mut stack: Vec<String> = init_of(s).into_iter().collect();
            while let Some(n) = stack.pop() {
                if !seen.insert(n.clone()) {
                    continue;
                }
                let Some((_, f)) = ok.get(&n) else { continue };
                stack.extend(refs.get(&n).into_iter().flatten().cloned());
                for d in fn_uses.get(&n).into_iter().flatten() {
                    out.insert((key_of(d), *d));
                }
                for i in f.blocks.iter().flat_map(|b| &b.insts) {
                    if let Inst::Call { callee, .. } = i {
                        stack.push(callee.clone());
                    }
                    // cạnh gọi ẩn của `gritrt_spawn(fn @bước-đệm, …)` ⇒ worker (như G0112 của verifier)
                    if let Some(c) = pending_target(i) {
                        stack.push(c.to_string());
                    }
                }
            }
            out
        };
        fn visit(
            n: &(String, gt_ast::NodeId),
            deps: &dyn Fn(&gt_ast::NodeId) -> std::collections::BTreeSet<(String, gt_ast::NodeId)>,
            state: &mut BTreeMap<gt_ast::NodeId, bool>,
            path: &mut Vec<gt_ast::NodeId>,
            out: &mut Vec<gt_ast::NodeId>,
        ) -> Result<(), Vec<gt_ast::NodeId>> {
            match state.get(&n.1) {
                Some(true) => return Ok(()),
                Some(false) => {
                    let at = path.iter().position(|x| *x == n.1).unwrap_or(0);
                    return Err(path[at..].to_vec());
                }
                None => {}
            }
            state.insert(n.1, false);
            path.push(n.1);
            for d in deps(&n.1) {
                visit(&d, deps, state, path, out)?;
            }
            path.pop();
            state.insert(n.1, true);
            out.push(n.1);
            Ok(())
        }
        let mut state = BTreeMap::new();
        let mut out = Vec::new();
        let mut cyc = Vec::new();
        for n in &used {
            if let Err(c) = visit(n, &deps, &mut state, &mut Vec::new(), &mut out) {
                cyc = c;
                break;
            }
        }
        if cyc.is_empty() {
            break out;
        }
        unavail.extend(cyc);
    };
    // Bước đệm `spawn` (ADR-P2-13 §4.2): đánh số `gt.tramp.<k>` (k dày từ 0) theo thứ tự gặp đầu tiên — hàm theo tên GLIR, lệnh theo thứ tự — chỉ trong các
    // hàm CÒN SỐNG sau điểm cố định (hàm bị loại không để lại bước đệm mồ côi). Một bước đệm mỗi instance worker.
    let mut tramp_of: BTreeMap<String, String> = BTreeMap::new();
    let mut tramp_order: Vec<String> = Vec::new();
    for (_, f) in ok.values() {
        for i in f.blocks.iter().flat_map(|b| &b.insts) {
            if let Some(w) = pending_target(i)
                && !tramp_of.contains_key(w)
            {
                tramp_of.insert(w.to_string(), format!("gt.tramp.{}", tramp_order.len()));
                tramp_order.push(w.to_string());
            }
        }
    }
    for (_, f) in ok.values_mut() {
        for i in f.blocks.iter_mut().flat_map(|b| &mut b.insts) {
            let Inst::Call { callee, args, .. } = i else {
                continue;
            };
            if callee != "gritrt_spawn" {
                continue;
            }
            if let Some(Opd::Func(n)) = args.first_mut()
                && let Some(k) = n.strip_prefix(TRAMP_PENDING).and_then(|w| tramp_of.get(w))
            {
                *n = k.clone();
            }
        }
    }
    // Thân bước đệm ĐÚNG hình §4.2 (test `glir_spawn.rs` kiểm từng lệnh): `load A` từ hộp (bỏ nếu A đơn vị) → [`gritrt_secret_wipe(hộp, cỡ A)` iff `Tramp::wipe`,
    // vị từ FB-C41] → `call @worker(a)` → `ret void`. Thiếu spec (không xảy ra) ⇒ tên tạm còn lại ⇒ verifier từ chối (G0113/G0114), không phát bước đệm giả.
    let tramp_funcs: Vec<Func> = tramp_order
        .iter()
        .filter_map(|w| {
            let t = tramp_specs.get(w)?;
            let blk = Opd::Val("blk".to_string());
            let mut insts = Vec::new();
            let mut args = Vec::new();
            if let Some(g) = &t.a {
                insts.push(Inst::Load {
                    d: "a".into(),
                    ty: g.clone(),
                    ptr: blk.clone(),
                });
                if t.wipe {
                    insts.push(Inst::Call {
                        d: None,
                        ret: G::Void,
                        callee: "gritrt_secret_wipe".into(),
                        args: vec![
                            blk,
                            Opd::Int(G::I64, i128::from(gt_glir::layout::layout(g).size)),
                        ],
                    });
                }
                args.push(Opd::Val("a".into()));
            }
            insts.push(Inst::Call {
                d: None,
                ret: G::Void,
                callee: t.callee.clone(),
                args,
            });
            Some(Func {
                name: tramp_of.get(w)?.clone(),
                params: vec![("blk".into(), G::Ptr)],
                ret: G::Void,
                slots: Vec::new(),
                blocks: vec![Block {
                    name: "entry".into(),
                    insts,
                    term: Term::Ret(None),
                }],
            })
        })
        .collect();
    let tramps: BTreeMap<String, Instance> = tramp_order
        .iter()
        .filter_map(|w| Some((tramp_of.get(w)?.clone(), ok.get(w)?.0.clone())))
        .collect();
    // `declare` cho MỌI hàm runtime mà các hàm còn lại (và bước đệm) gọi (theo tên, tất định)
    let decls: Vec<gt_glir::Decl> = ok
        .values()
        .map(|(_, f)| f)
        .chain(tramp_funcs.iter())
        .flat_map(|f| f.blocks.iter().flat_map(|b| &b.insts))
        .filter_map(|i| match i {
            Inst::Call { callee, .. } if !ok.contains_key(callee) => Some(callee.clone()),
            _ => None,
        })
        .collect::<std::collections::BTreeSet<_>>()
        .iter()
        .filter_map(|n| runtime_decl(n))
        .collect();
    let seen_nodes: std::collections::BTreeSet<gt_ast::NodeId> =
        seen.iter().map(|i| i.node).collect();
    let funcs = ok
        .iter()
        .map(|(n, (i, _))| (n.clone(), i.clone()))
        .collect();
    let root_cause = {
        let name_of = |key: &str, inst: &Instance| inst_name(key, &inst.args, &t.resolve.defs);
        // lý do của instance bị loại, theo tên hàm GLIR (lần ghi đầu: lý do riêng có trước các lý do lan truyền, vì `bad` đẩy theo thứ tự)
        let mut own: BTreeMap<String, String> = BTreeMap::new();
        for (k, i, u) in &bad {
            if u.0 != "callee không hạ được" {
                own.entry(name_of(k, i)).or_insert_with(|| u.0.clone());
            }
        }
        bad.iter()
            .map(|(k, i, u)| {
                let mut cur = name_of(k, i);
                let mut hops = 0usize;
                while let Some(n) = blocked_by.get(&cur) {
                    cur.clone_from(n);
                    hops += 1;
                    if hops > bad.len() {
                        break;
                    }
                }
                let root = own.get(&cur).cloned().unwrap_or_else(|| u.0.clone());
                (i.clone(), root)
            })
            .collect()
    };
    Lowered {
        module: gt_glir::Module {
            globals: globals
                .into_iter()
                .map(|(name, bytes)| gt_glir::Global { name, bytes })
                .collect(),
            // static ghi được (ADR-P2-02 Q8): theo thứ tự khởi tạo (phụ thuộc bắc cầu trước)
            statics: order
                .iter()
                .filter_map(|n| {
                    let b = cx.bodies.get(n)?;
                    Some(gt_glir::Static {
                        name: static_name(b),
                        ty: gty(db, b.return_ty()).ok()?,
                        init: inst_name(&b.key, &[], &t.resolve.defs),
                    })
                })
                .collect(),
            decls,
            funcs: ok
                .into_values()
                .map(|(_, f)| f)
                .chain(tramp_funcs)
                .collect(),
        },
        funcs,
        tramps,
        bad,
        no_instance: fns
            .iter()
            .filter(|b| !seen_nodes.contains(&b.node))
            .map(|b| b.key.clone())
            .collect(),
        root_cause,
    }
}

/// Kết quả hạ một instance: (hàm, global dùng tới, instance được gọi, node static dùng tới, bước đệm `spawn` cần).
type LoweredInst = (
    Func,
    Vec<gt_glir::Global>,
    Vec<Instance>,
    Vec<gt_ast::NodeId>,
    Vec<Tramp>,
    Vec<String>,
);

/// Hạ thân `body` theo instance `inst`: (hàm, global dùng tới, instance được gọi trực tiếp).
fn lower_inst(cx: &Ctx<'_>, body: &Body, inst: &Instance) -> R<LoweredInst> {
    let db = cx.db;
    if !matches!(
        body.kind,
        BodyKind::Fn | BodyKind::Pre | BodyKind::Post | BodyKind::Const | BodyKind::Static
    ) {
        return un("không phải thân Fn/hợp đồng/const/static");
    }
    let params = db.fn_params(body.sig_node);
    if params.len() != inst.args.len() {
        return un("số đối số kiểu của instance không khớp số tham số");
    }
    let local_tys: Vec<Ty> = body
        .locals
        .iter()
        .map(|l| subst_inst(&l.ty, &params, &inst.args))
        .collect();
    let mut lw = Lw {
        cx,
        db,
        body,
        params,
        args: inst.args.clone(),
        local_tys,
        slots: BTreeMap::new(),
        blocks: Vec::new(),
        cur: Vec::new(),
        cur_name: "entry".into(),
        tmp: 0,
        extra: 0,
        aux_slots: Vec::new(),
        globals: Vec::new(),
        calls: Vec::new(),
        fn_refs: Vec::new(),
        alias: scan_alias(cx, body),
        static_uses: Vec::new(),
        tramps: Vec::new(),
    };
    // V4-16(a): codegen LLVM tạo global + hàm khởi tạo cho MỌI bí danh static ngay ở `prescan` (kể cả khi giá trị bị vứt: `BAD;`) ⇒ static ấy được
    // khởi tạo háo hức trước `main`. Static ngoài tập con ⇒ loại hàm: hạ tiếp là mất khởi tạo (FB-GLIR-STATIC-1)
    let aliased: Vec<gt_ast::NodeId> = lw.alias.values().copied().collect();
    for n in aliased {
        lw.static_ref(n)?;
    }
    // tham số: store vào slot ở khối vào
    let mut params = Vec::new();
    for i in 1..=body.arg_count {
        let ty = lw.local_tys[i].clone();
        if is_unit(&ty) {
            continue;
        }
        let g = gty(db, &ty)?;
        params.push((format!("p{i}"), g.clone()));
        let s = lw.slot(i)?;
        lw.push(Inst::Store {
            ty: g,
            val: Opd::Val(format!("p{i}")),
            ptr: Opd::Slot(s),
        });
    }
    let ret = if is_unit(&lw.local_tys[0]) {
        G::Void
    } else {
        gty(db, &lw.local_tys[0])?
    };
    lw.finish(Term::Br("bb0".into()), Some("bb0".into()));
    for (bi, bd) in body.blocks.iter().enumerate() {
        if bi > 0 {
            lw.cur_name = Lw::block_name(bi);
        }
        for s in &bd.statements {
            match &s.kind {
                StatementKind::Assign(p, rv) => lw.rvalue(p, rv)?,
                StatementKind::StorageLive(_)
                | StatementKind::StorageDead(_)
                | StatementKind::FakeRead(..)
                | StatementKind::Nop => {}
                // V3-10b: bí danh của static — không xoá global
                StatementKind::Wipe(p) if lw.alias.contains_key(&p.local.index()) => {}
                StatementKind::Wipe(p) => lw.wipe_place(p)?,
            }
        }
        let Some(t) = &bd.terminator else {
            return un("khối thiếu terminator");
        };
        lw.terminator(bi, &t.kind)?;
    }
    let mut slots: Vec<(String, G)> = lw
        .slots
        .iter()
        .map(|(l, t)| (format!("l{l}"), t.clone()))
        .collect();
    slots.sort_by(|a, b| a.0.cmp(&b.0));
    slots.extend(lw.aux_slots.iter().cloned());
    slots.sort_by(|a, b| a.0.cmp(&b.0));
    Ok((
        Func {
            name: inst_name(&body.key, &inst.args, cx.defs),
            params,
            ret,
            slots,
            blocks: lw.blocks,
        },
        lw.globals,
        lw.calls,
        lw.static_uses,
        lw.tramps,
        lw.fn_refs,
    ))
}

/// Tên GLIR của static: `st.` + tên hàm của thân (không bao giờ trùng tên hàm — khoá hàm bắt đầu bằng `main::`/`$prelude::`) .
fn static_name(b: &Body) -> String {
    format!("st.{}", glir_name(&b.key))
}

/// BÍ DANH static: CHÉP NGUYÊN luật `prescan` của codegen LLVM (`lower.rs`, FB-C22/V3-09): local TẠM gán ĐÚNG MỘT LẦN (không `&!` lên nó/thành phần
/// của nó, không ghi vào thành phần, không là đích `Call`) từ `Use(Const::Item(static))`.
fn scan_alias(cx: &Ctx<'_>, body: &Body) -> BTreeMap<usize, gt_ast::NodeId> {
    let mut assigns: BTreeMap<usize, usize> = BTreeMap::new();
    let mut stat: BTreeMap<usize, gt_ast::NodeId> = BTreeMap::new();
    for bd in &body.blocks {
        for s in &bd.statements {
            let StatementKind::Assign(p, rv) = &s.kind else {
                continue;
            };
            if let Rvalue::Ref(_, BorrowKind::Unique, bp) = rv {
                *assigns.entry(bp.local.index()).or_insert(0) += 2;
            }
            if p.projection.is_empty() {
                *assigns.entry(p.local.index()).or_insert(0) += 1;
                if let Rvalue::Use(Operand::Const(Const::Item { node, .. })) = rv
                    && cx
                        .bodies
                        .get(node)
                        .is_some_and(|b| b.kind == BodyKind::Static)
                {
                    stat.insert(p.local.index(), *node);
                }
            } else {
                *assigns.entry(p.local.index()).or_insert(0) += 2;
            }
        }
        if let Some(t) = &bd.terminator
            && let TerminatorKind::Call { dest, .. } = &t.kind
        {
            *assigns.entry(dest.local.index()).or_insert(0) += 2;
        }
    }
    stat.into_iter()
        .filter(|(l, _)| {
            assigns.get(l) == Some(&1) && matches!(body.locals[*l].kind, gt_mir::LocalKind::Temp)
        })
        .collect()
}

/// Kiểm (d) của ADR-P2-02 (cố vấn Opus): với mỗi loại abort `k`, số khối `Abort(k)` TỚI ĐƯỢC trong GLIR ≥ số `Assert` loại `k` (cộng `Unreachable`
/// ⇒ `unreachable`) TỚI ĐƯỢC trong MIR. Đóng giới hạn Guard "không đếm được Assert đã bị xoá khi hạ". Trả lỗi dạng `G0501: …`.
#[must_use]
pub fn check_abort_cover(body: &Body, f: &Func) -> Vec<String> {
    let mut mir: BTreeMap<String, usize> = BTreeMap::new();
    let n = body.blocks.len();
    let mut seen = vec![false; n];
    let mut stack = vec![0usize];
    while let Some(i) = stack.pop() {
        if i >= n || std::mem::replace(&mut seen[i], true) {
            continue;
        }
        let Some(t) = &body.blocks[i].terminator else {
            continue;
        };
        match &t.kind {
            TerminatorKind::Assert { kind, .. } => {
                *mir.entry(kind.name().to_string()).or_default() += 1
            }
            TerminatorKind::Unreachable => *mir.entry("unreachable".to_string()).or_default() += 1,
            _ => {}
        }
        stack.extend(t.kind.successors().iter().map(|b| b.index()));
    }
    let idx: BTreeMap<&str, usize> = f
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (b.name.as_str(), i))
        .collect();
    let mut glir: BTreeMap<String, usize> = BTreeMap::new();
    let mut seen = vec![false; f.blocks.len()];
    let mut stack = vec![0usize];
    while let Some(i) = stack.pop() {
        if i >= f.blocks.len() || std::mem::replace(&mut seen[i], true) {
            continue;
        }
        match &f.blocks[i].term {
            Term::Abort(k) => *glir.entry(k.clone()).or_default() += 1,
            Term::Br(t) => stack.extend(idx.get(t.as_str()).copied()),
            // FB-G2-04: điều kiện HẰNG chỉ đi một nhánh (một `Assert` hạ thành `condbr i1 1, ok, abort` không được tính là còn chốt)
            Term::CondBr(Opd::Int(_, v), a, b) => {
                stack.extend(idx.get(if v & 1 == 1 { a } else { b }.as_str()).copied())
            }
            Term::CondBr(_, a, b) => {
                stack.extend([a, b].iter().filter_map(|t| idx.get(t.as_str()).copied()))
            }
            Term::Ret(_) => {}
        }
    }
    mir.iter()
        .filter(|(k, c)| glir.get(*k).copied().unwrap_or(0) < **c)
        .map(|(k, c)| {
            format!(
                "G0501: @{}: loại abort `{k}`: MIR có {c} Assert tới được, GLIR chỉ {} khối Abort",
                f.name,
                glir.get(k).copied().unwrap_or(0)
            )
        })
        .collect()
}
