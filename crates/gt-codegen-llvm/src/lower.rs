//! Hạ MIR → LLVM IR. Mọi local là một `alloca` (dev profile, không tối ưu): đơn giản, đúng, dễ đối chiếu với thông dịch.
//!
//! Đơn hình hoá: mỗi (hàm, đối số kiểu cụ thể) là một hàm LLVM; mọi kiểu trong thân được thế tham số trước khi hạ.
//! Con trỏ béo (`&[T]`, `&str`) = `{ ptr, i64 }`. Enum = `{ i64 tag, [k x i64 hoặc i128] payload }`. `Mutex<T,L>` = `{ T, i64 khoá }`.
use crate::{CodegenError, abort_kind};
use gt_ast::NodeId;
use gt_llvm::inkwell;
use gt_mir::{
    AggregateKind, AssertKind, BinOp, Body, BodyKind, BorrowKind, Callee, Const, Local, Operand,
    Place, PlaceElem, Rvalue, StatementKind, TerminatorKind, UnOp,
};
use gt_types::{AdtDef, AdtKind, IntTy, Lang, ParamId, Ty, TypesOutput};
use inkwell::AddressSpace;
use inkwell::AtomicOrdering;
use inkwell::AtomicRMWBinOp;
use inkwell::IntPredicate;
use inkwell::OptimizationLevel;
use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::basic_block::BasicBlock;
use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::intrinsics::Intrinsic;
use inkwell::module::Module;
use inkwell::passes::PassBuilderOptions;
use inkwell::targets::{
    CodeModel, FileType, InitializationConfig, RelocMode, Target, TargetData, TargetMachine,
};
use inkwell::types::{
    AnyType, BasicMetadataTypeEnum, BasicType, BasicTypeEnum, FunctionType, IntType, StructType,
};
use inkwell::values::{
    BasicMetadataValueEnum, BasicValue, BasicValueEnum, FunctionValue, GlobalValue, IntValue,
    PointerValue,
};
use std::collections::{BTreeMap, BTreeSet};

type R<T> = Result<T, CodegenError>;

fn unsupported<T>(what: impl Into<String>) -> R<T> {
    Err(CodegenError::Unsupported(what.into()))
}

fn internal<T>(what: impl Into<String>) -> R<T> {
    Err(CodegenError::Internal(what.into()))
}

fn llvm<T, E: std::fmt::Display>(r: Result<T, E>) -> R<T> {
    r.map_err(|e| CodegenError::Internal(format!("LLVM: {e}")))
}

/// V4-38f / G12(b) (ADR §27.1(1), hợp đồng `docs/TCB_INTRINSICS.md`): đường hằng `■ [f64; N]` ghi ảnh bit `i64` rồi đọc lại bằng `load double`; điều đó chỉ đúng
/// khi `i64` và `f64` cùng kích thước, cùng căn lề và cùng thứ tự byte của đích. Hôm nay chỉ x86-64 (little-endian) được khởi tạo; hàm này làm điều kiện đó
/// FAIL-CLOSED thay vì ngầm định: đích khác little-endian hoặc kích thước/căn lề lệch ⇒ từ chối (không sinh object).
fn check_f64_bit_image_layout(td: &TargetData, ctx: &Context) -> R<()> {
    use inkwell::targets::ByteOrdering;
    if td.get_byte_ordering() != ByteOrdering::LittleEndian {
        return unsupported(
            "đích không phải little-endian: ảnh bit f64/i64 của `■ [f64; N]` chưa được hỗ trợ ở đích này (G12(b))",
        );
    }
    let (i, f) = (ctx.i64_type(), ctx.f64_type());
    let same = td.get_abi_size(&i) == 8
        && td.get_abi_size(&f) == 8
        && td.get_store_size(&i) == td.get_store_size(&f)
        && td.get_abi_alignment(&i) == td.get_abi_alignment(&f);
    if !same {
        return unsupported(
            "đích có f64 và i64 khác kích thước hoặc căn lề: ảnh bit `■ [f64; N]` không hợp lệ ở đích này (G12(b))",
        );
    }
    Ok(())
}

/// Tuỳ chọn biên dịch.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Gọi `gritrt_report_int` với kết quả `main` (số nguyên/bool) — chỉ để đối chiếu với thông dịch.
    pub report_result: bool,
    /// attestation (M9) của lần `check`; ghi vào `!gt.attest` và vào một hằng chuỗi của exe để IR Guard đối chiếu.
    pub attestation: String,
    /// CHÈN LỖI để kiểm IR Guard (`GRITC_FAULT=ir:…`): chỉ làm IR XẤU hơn ⇒ Guard phải từ chối; không bao giờ làm đầu ra tốt hơn.
    pub inject: Option<Inject>,
    /// hồ sơ: `Dev` (-O0, IR Guard kiểm đúng hình dạng) hoặc `Release` (danh sách trắng pass, ADR-036)
    pub opt: Opt,
    /// không cần [`Compiled::ir`] (để rỗng): in cả module ra chữ tốn thời gian và bộ nhớ trên module lớn
    pub omit_ir: bool,
}

/// Hồ sơ biên dịch (ADR-036).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Opt {
    #[default]
    Dev,
    /// THỬ NGHIỆM: danh sách trắng pass IR + Guard-post; backend O0
    Release,
    /// THỬ NGHIỆM (ứng viên, ADR-036 Q82): như `Release` nhưng `TargetMachine` ở `OptimizationLevel::Default` (tối ưu máy)
    ReleaseO2,
}

impl Opt {
    /// hồ sơ chạy bộ tối ưu IR + Guard-post?
    #[must_use]
    pub fn is_release(self) -> bool {
        matches!(self, Opt::Release | Opt::ReleaseO2)
    }
}

/// (`instcombine` đã THỬ và BỊ LOẠI: thêm cờ `nuw/nneg` và xoá abort của kiểm tra gập được — Guard-post từ chối cả 6 công cụ dogfood; ADR-036 §7.)
/// Danh sách TRẮNG pass tối ưu của hồ sơ `release` (ADR-036 §6): mỗi pass có lý do trong ADR; KHÔNG `default<O2>`, KHÔNG inline.
pub const RELEASE_PASSES: &str = "mem2reg,sroa,early-cse";

/// Lỗi cố ý chèn vào IR (chỉ để kiểm cổng).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inject {
    /// thêm một hàm có `unreachable` trần
    StrayUnreachable,
    /// bỏ metadata nghĩa vụ `!gt.obl` của thao tác nhạy cảm
    StripObligation,
    /// ghi attestation sai
    BadAttestation,
    /// thêm lời gọi tới một hàm `gritrt_*` KHÔNG có trong bảng runtime
    UnknownRuntimeCall,
    /// thêm lời gọi tới một hàm ngoài (không phải runtime/llvm)
    ExternalCall,
    /// định nghĩa thêm một hàm KHÔNG thuộc bảng instance (hàm lạ, vô hại về hành vi)
    RogueInstance,
    // ---- lỗi chèn SAU tối ưu (chỉ có tác dụng ở hồ sơ release; ADR-036 §6a): Guard-post phải từ chối ----
    /// xoá một lời gọi `gritrt_abort` (như thể bộ tối ưu xoá một kiểm tra)
    PostDropAbort,
    /// thêm lời gọi `llvm.fma.f64`
    PostFma,
    /// thêm `fadd` có cờ `contract` + `reassoc`
    PostFastMath,
    /// gắn thuộc tính hàm `unsafe-fp-math=true`
    PostFpAttr,
    /// thêm phép cộng có cờ `nsw`
    PostNsw,
    /// thêm `unreachable` trần
    PostUnreachable,
    /// thêm lời gọi `gritrt_spawn` KHÔNG mang `!gt.obl`
    PostUntaggedSpawn,
    // ---- lỗi chèn bộ khởi tạo global (V4-38e, Guard G12): TRƯỚC tối ưu (`ir:global-*`) hoặc SAU tối ưu (`post:global-*`) ----
    /// thêm một global có bộ khởi tạo xấu (trước tối ưu)
    Global(GlobalFault),
    /// như `Global` nhưng chèn sau tối ưu (chỉ có tác dụng ở hồ sơ release)
    PostGlobal(GlobalFault),
    // ---- lỗi chèn thuộc tính tham số/trả về TRƯỚC tối ưu (V4-38d, Guard G13): `GRITC_FAULT=ir:param-*|ir:ret-*` ----
    /// gắn thuộc tính tham số/trả về lên một hàm CÓ SẴN của Grit/runtime (không thêm hàm lạ: chỉ G13 được phép từ chối)
    Attr(AttrFault),
}

/// Dạng thuộc tính tham số/trả về xấu (V4-38d, Guard G13): chỉ để kiểm Guard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttrFault {
    /// `noalias` ở tham số `ptr` của `gritrt_start`
    ParamNoalias,
    /// `sret(i8)` ở tham số `ptr` của `gritrt_start`
    ParamSret,
    /// `byval(i8)` ở tham số `ptr` của `gritrt_start`
    ParamByval,
    /// `noundef` ở giá trị trả về của `main`
    RetNoundef,
}

/// Dạng bộ khởi tạo global xấu (V4-38e, Guard G12): chỉ để kiểm Guard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlobalFault {
    /// `@static.gt.fault = global ptr @gt_entry` (con trỏ hàm)
    FnPtr,
    /// `@static.gt.fault = global i64 ptrtoint (ptr @gt_entry to i64)` (biểu thức hằng)
    PtrToInt,
    /// `@gt.rogue = global i32 7` (tên lạ, bộ khởi tạo khác 0)
    RogueName,
    /// `@static.gt.fault = global i32 undef`
    Undef,
}

impl Inject {
    /// lỗi chèn sau tối ưu?
    #[must_use]
    pub fn is_post(self) -> bool {
        matches!(
            self,
            Inject::PostDropAbort
                | Inject::PostFma
                | Inject::PostFastMath
                | Inject::PostFpAttr
                | Inject::PostNsw
                | Inject::PostUnreachable
                | Inject::PostUntaggedSpawn
                | Inject::PostGlobal(_)
        )
    }
}

/// Kết quả: IR dạng chữ và object COFF.
#[derive(Debug, Clone)]
pub struct Compiled {
    pub ir: String,
    pub object: Vec<u8>,
    /// V4-38: trọng số ô lớn nhất của một giá trị SSA aggregate TRƯỚC tối ưu (bộ quét `ssa_aggregate_check`; ≤ `MAX_SSA_AGGREGATE_WEIGHT`)
    pub ssa_weight_pre: u64,
    /// như trên SAU `run_passes` (chỉ release*; `None` ở dev)
    pub ssa_weight_post: Option<u64>,
}

/// Giá trị f64 của văn bản literal số thực (bỏ `_`, bỏ hậu tố `f64`; `str::parse::<f64>` của Rust làm tròn ĐÚNG về gần nhất, giữ dấu `-` và `-0.0`).
/// MỘT nguồn mã hoá f64 cho `constant` và đường hằng `[f64; N]` (V4-38f, G12(b)): không có bước chuyển chữ→số thứ hai.
fn f64_lit(text: &str) -> Option<f64> {
    let t = text.replace('_', "");
    t.trim_end_matches("f64").parse::<f64>().ok()
}

/// Tìm `main` (cùng quy tắc với `gritc run`): thân hạng nhất `<tệp>::main`, không tham số.
fn find_main(bodies: &[Body]) -> R<&Body> {
    let c: Vec<&Body> = bodies
        .iter()
        .filter(|b| {
            b.kind == BodyKind::Fn
                && b.key.ends_with("::main")
                && b.key.matches("::").count() == 1
                && b.arg_count == 0
        })
        .collect();
    match c.as_slice() {
        [b] => Ok(b),
        [] => internal("không có hàm `main` không tham số ở cấp tệp"),
        _ => internal("có nhiều hàm `main`"),
    }
}

/// Một instance đơn hình hoá.
/// Struct nhiều ô lá hơn ngưỡng này được đặt tên trong IR (xem `struct_of`).
const NAMED_STRUCT_WEIGHT: u64 = 64;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Inst {
    node: NodeId,
    args: Vec<Ty>,
}

/// Hàm không có thân MIR mà backend tự hạ (lang item / runtime).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Intr {
    Abort,
    SliceLen,
    Spawn,
    AtomicNew,
    AtomicLoad,
    AtomicStore,
    AtomicSwap,
    AtomicFetchAdd,
    AtomicFetchSub,
    AtomicCas,
    MutexNew,
    MutexWith,
    CellNew,
    CellGet,
    CellSet,
    /// `root_fs()`/`root_env()`/… của prelude: giá trị năng lực gốc (struct rỗng về nghĩa; quyền do hiệu ứng `io` kiểm ở M8)
    RootCap,
    EnvArg,
    FsRead,
    FileLen,
    FileBytes,
    OutU64,
    OutStr,
    /// `Cap<Out>::write_bytes(&[u8])`: cùng hàm runtime với `write_str` (byte nguyên văn)
    OutBytes,
    /// phép bit u32 của prelude: band/bor/bxor/bnot/shl/shr/rotr/rotl
    Bit(BitOp),
    ArgCount,
    ErrU64,
    ErrStr,
    Exit,
    FsOpen,
    /// `Cap<In>::read_all` → `Result<File, IoError>` (Seed 1.0 G5)
    StdinReadAll,
    /// `Cap<Fs>::write` → `Result<(), IoError>` (Seed 1.0 G6)
    FsWrite,
    /// `str::as_bytes`: cùng biểu diễn con trỏ béo (Seed 1.0 G4)
    StrAsBytes,
    /// `Vec::truncate`: `len ← min(n, len)` (Seed 1.0 G3)
    VecTruncate,
    ArenaNew,
    ArenaAlloc,
    ArenaReset,
    VecNew,
    VecPush,
    VecReserve,
    TextNew,
    TextPushStr,
    TextPushChar,
    TextPushUtf8,
    TextFromUtf8,
    TextLen,
    TextView,
    StrSlice,
    F64Sqrt,
    F64ToI64,
    F64ToBits,
    F64FromBits,
    F64IsNan,
    VecLen,
    VecAsSlice,
    VecAsMutSlice,
    /// `Secret<T>` (ADR-P2-03): bọc / mở trường `v`
    SecretNew,
    SecretDeclassify,
    /// `Owned<T>` (ADR-C18 bước 2, TCB B5)
    OwnedNew,
    OwnedGet,
    OwnedIntoInner,
    /// Kiểm kê GĐ1 (2026-11-30, TCB A): `Option::is_some(&self)` (đọc thẻ), `Option::unwrap(self)` (thẻ phải là `Some`, kiểm lại ⇒ abort
    /// `precondition`), `Cap<Env>::var` (`gritrt_env_var` + bảng tệp), `Cap<Clock>::now` (`gritrt_clock_now`)
    OptIsSome,
    OptUnwrap,
    EnvVar,
    ClockNow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BitOp {
    And,
    Or,
    Xor,
    Not,
    Shl,
    Shr,
    Rotr,
    Rotl,
}

struct Cg<'ctx, 'a> {
    ctx: &'ctx Context,
    module: Module<'ctx>,
    builder: Builder<'ctx>,
    td: TargetData,
    t: &'a TypesOutput,
    bodies: &'a [Body],
    keys: &'a BTreeMap<NodeId, String>,
    funcs: BTreeMap<Inst, FunctionValue<'ctx>>,
    pending: Vec<Inst>,
    abort_fn: FunctionValue<'ctx>,
    nfuncs: usize,
    /// static: node → (global, kiểu)
    statics: BTreeMap<NodeId, (GlobalValue<'ctx>, Ty)>,
    static_order: Vec<NodeId>,
    /// V4-38e: static có bộ khởi tạo HẰNG (`const_array_init`): global đã mang giá trị từ lúc nạp, KHÔNG hàm init, KHÔNG gọi trong `gt_entry`
    const_statics: BTreeSet<NodeId>,
    /// instance đang được định nghĩa (để ghi cạnh gọi/giá trị hàm trong `get_fn`)
    cur: Option<Inst>,
    /// instance → các instance nó nhắc tới (gọi trực tiếp, giá trị hàm, `spawn`, …): đồ thị cho thứ tự khởi tạo static (FB-C21)
    inst_edges: BTreeMap<Inst, BTreeSet<Inst>>,
    /// instance → các static nó đọc/lấy bí danh
    inst_statics: BTreeMap<Inst, BTreeSet<NodeId>>,
    strings: BTreeMap<String, GlobalValue<'ctx>>,
    inject: Option<Inject>,
    tramps: BTreeMap<Ty, FunctionValue<'ctx>>,
    /// symbol ASCII → (instance, dạng đọc được): phát hiện va chạm băm và là nguồn của `!gt.instances`
    inst_names: BTreeMap<String, (Inst, String)>,
    /// V4-39: kiểu Grit → kiểu LLVM đã hạ, và bố cục `gt-layout` đã tính (kiểu "cây" 2^n lá chỉ có n kiểu phân biệt)
    ty_memo: std::cell::RefCell<BTreeMap<Ty, BasicTypeEnum<'ctx>>>,
    layout_memo: std::cell::RefCell<gt_layout::LayoutMemo>,
    /// V4-38: trọng số ô theo kiểu (trần đối tượng `gt_layout::MAX_OBJECT`)
    weight_memo: std::cell::RefCell<gt_layout::WeightMemo>,
    /// struct lớn đã đặt tên, khoá theo kiểu vô danh cùng trường (LLVM đã hợp nhất kiểu vô danh).
    named_structs: std::cell::RefCell<std::collections::HashMap<usize, StructType<'ctx>>>,
    /// V4-38c: trọng số ô của KIỂU LLVM (cùng hàm với bộ quét `ssa_agg`; khoá = con trỏ kiểu) — quyết định đường `memmove` cho giá trị `w > MAX_SSA_AGGREGATE_WEIGHT`
    llvm_weight_memo: std::cell::RefCell<std::collections::HashMap<usize, Option<u64>>>,
}

/// Biên dịch cả chương trình. Gọi SAU khi cổng phán quyết cho phép (xanh/vàng) — chính hàm này không kiểm lại M4–M9.
/// `bodies`: MIR SAU M7 (đã áp chế độ check); `keys`: tên đầy đủ theo NodeId (để nhận ra hàm prelude không có thân).
/// `guard`: IR Guard (gt-guard) — chạy SAU codegen, TRƯỚC khi phát object; trả danh sách vi phạm (rỗng = chấp nhận) ⇒ nếu có thì
/// `CodegenError::Guard` và KHÔNG có object.
pub fn compile(
    t: &TypesOutput,
    bodies: &[Body],
    keys: &BTreeMap<NodeId, String>,
    opts: &Options,
    guard: &dyn for<'c> Fn(&Module<'c>) -> Vec<String>,
    guard_post: &dyn for<'c> Fn(&Module<'c>) -> Vec<String>,
) -> R<Compiled> {
    Target::initialize_x86(&InitializationConfig::default());
    let triple = TargetMachine::get_default_triple();
    let target = llvm(Target::from_triple(&triple))?;
    let Some(tm) = target.create_target_machine(
        &triple,
        "generic",
        "",
        if opts.opt == Opt::ReleaseO2 {
            OptimizationLevel::Default
        } else {
            OptimizationLevel::None
        },
        RelocMode::Default,
        CodeModel::Default,
    ) else {
        return internal("không tạo được TargetMachine");
    };
    let ctx = Context::create();
    let module = ctx.create_module("grit");
    module.set_triple(&triple);
    let td = tm.get_target_data();
    check_f64_bit_image_layout(&td, &ctx)?;
    module.set_data_layout(&td.get_data_layout());
    let builder = ctx.create_builder();
    let abort_ty = ctx.void_type().fn_type(&[ctx.i32_type().into()], false);
    let abort_fn = module.add_function("gritrt_abort", abort_ty, None);
    abort_fn.add_attribute(AttributeLoc::Function, noreturn(&ctx));
    let mut cg = Cg {
        ctx: &ctx,
        module,
        builder,
        td,
        t,
        bodies,
        keys,
        funcs: BTreeMap::new(),
        pending: Vec::new(),
        abort_fn,
        nfuncs: 0,
        statics: BTreeMap::new(),
        static_order: Vec::new(),
        const_statics: BTreeSet::new(),
        cur: None,
        inst_edges: BTreeMap::new(),
        inst_statics: BTreeMap::new(),
        strings: BTreeMap::new(),
        inject: opts.inject,
        tramps: BTreeMap::new(),
        inst_names: BTreeMap::new(),
        ty_memo: std::cell::RefCell::new(BTreeMap::new()),
        layout_memo: std::cell::RefCell::new(gt_layout::LayoutMemo::new()),
        weight_memo: std::cell::RefCell::new(gt_layout::WeightMemo::new()),
        named_structs: std::cell::RefCell::new(std::collections::HashMap::new()),
        llvm_weight_memo: std::cell::RefCell::new(std::collections::HashMap::new()),
    };

    let main = find_main(bodies)?;
    let main_inst = Inst {
        node: main.node,
        args: Vec::new(),
    };
    let main_fn = cg.get_fn(&main_inst)?;
    // lặp tới khi hết hàng đợi VÀ mọi static đã có hàm khởi tạo
    let mut done_statics = 0;
    loop {
        while let Some(inst) = cg.pending.pop() {
            let body = cg.body_of(inst.node)?;
            cg.define_body(&inst, body)?;
        }
        if done_statics == cg.static_order.len() {
            break;
        }
        for i in done_statics..cg.static_order.len() {
            let node = cg.static_order[i];
            if cg.const_statics.contains(&node) {
                continue;
            }
            cg.get_fn(&Inst {
                node,
                args: Vec::new(),
            })?;
        }
        done_statics = cg.static_order.len();
    }
    cg.emit_entry(main, main_fn, opts)?;
    cg.emit_attestation(opts)?;
    if opts.inject == Some(Inject::StrayUnreachable) {
        let f = cg
            .module
            .add_function("gt.fault", ctx.void_type().fn_type(&[], false), None);
        let bb = ctx.append_basic_block(f, "bb0");
        cg.builder.position_at_end(bb);
        llvm(cg.builder.build_unreachable())?;
    }
    if opts.inject == Some(Inject::RogueInstance) {
        let f = cg
            .module
            .add_function("rogue.fn", ctx.void_type().fn_type(&[], false), None);
        let bb = ctx.append_basic_block(f, "bb0");
        cg.builder.position_at_end(bb);
        llvm(cg.builder.build_return(None))?;
    }
    if matches!(
        opts.inject,
        Some(Inject::UnknownRuntimeCall | Inject::ExternalCall)
    ) {
        let name = if opts.inject == Some(Inject::ExternalCall) {
            "system"
        } else {
            "gritrt_exec"
        };
        let ext = cg
            .module
            .add_function(name, ctx.void_type().fn_type(&[], false), None);
        let f = cg
            .module
            .add_function("gt.fault2", ctx.void_type().fn_type(&[], false), None);
        let bb = ctx.append_basic_block(f, "bb0");
        cg.builder.position_at_end(bb);
        llvm(cg.builder.build_call(ext, &[], ""))?;
        llvm(cg.builder.build_return(None))?;
    }
    if let Some(Inject::Global(k)) = opts.inject {
        inject_global(&cg, k)?;
    }
    if let Some(Inject::Attr(k)) = opts.inject {
        inject_attr(&cg, k)?;
    }
    // V4-38b (stack clash, ADR §23.2(1); Guard G10 đòi lại): MỌI hàm có thân mang `"probe-stack"="inline-asm"` ⇒ prologue chạm từng trang 4 KiB từ cao xuống
    // khi khung > 4 KiB (trang canh của luồng bị chạm TRƯỚC mọi ánh xạ kề). MỘT vòng trên module, SAU khi mọi hàm đã hạ và sau chèn lỗi trước-Guard,
    // để hàm thêm sau này tự được che (hàm thêm SAU vòng này bị Guard từ chối). Không `stack-probe-size` (mặc định 4096 = một trang canh glibc).
    let probe = ctx.create_string_attribute("probe-stack", "inline-asm");
    for f in cg.module.get_functions() {
        if f.count_basic_blocks() > 0 {
            f.add_attribute(AttributeLoc::Function, probe);
        }
    }
    let violations = guard(&cg.module);
    if !violations.is_empty() {
        return Err(CodegenError::Guard(violations));
    }
    // V4-38: trần chuyển aggregate theo giá trị, TRƯỚC mọi bước đắt (tối ưu, chọn lệnh); mọi hồ sơ như nhau
    let ssa_weight_pre = crate::ssa_agg::ssa_aggregate_check(&cg.module)?;
    let mut ssa_weight_post = None;
    if opts.opt.is_release() {
        cg.module
            .run_passes(RELEASE_PASSES, &tm, PassBuilderOptions::create())
            .map_err(|e| CodegenError::Internal(format!("bộ tối ưu: {e}")))?;
        if let Err(e) = cg.module.verify() {
            return internal(format!("IR sau tối ưu không hợp lệ: {e}"));
        }
        // V4-38: quét LẠI sau tối ưu (một pass có thể tạo giá trị aggregate mới trước khi chọn lệnh)
        ssa_weight_post = Some(crate::ssa_agg::ssa_aggregate_check(&cg.module)?);
        if let Some(k) = opts.inject.filter(|k| k.is_post()) {
            if let Inject::PostGlobal(g) = k {
                inject_global(&cg, g)?;
            }
            inject_post(&cg, k)?;
        }
        // GUARD-POST: kiểm IR SAU tối ưu (ADR-036 §6a); mọi vi phạm ⇒ từ chối, không sinh exe
        let post = guard_post(&cg.module);
        if !post.is_empty() {
            return Err(CodegenError::Guard(post));
        }
    }
    let ir = if opts.omit_ir {
        String::new()
    } else {
        cg.module.print_to_string().to_string()
    };
    let buf = llvm(tm.write_to_memory_buffer(&cg.module, FileType::Object))?;
    Ok(Compiled {
        ir,
        object: buf.as_slice().to_vec(),
        ssa_weight_pre,
        ssa_weight_post,
    })
}

/// V4-38d (Guard G13): gắn MỘT thuộc tính tham số/trả về lên hàm có sẵn; chỉ làm IR XẤU hơn.
fn inject_attr(cg: &Cg<'_, '_>, k: AttrFault) -> R<()> {
    let ctx = cg.ctx;
    let (fname, loc, attr) = match k {
        AttrFault::ParamNoalias => (
            "gritrt_start",
            AttributeLoc::Param(0),
            ctx.create_enum_attribute(Attribute::get_named_enum_kind_id("noalias"), 0),
        ),
        AttrFault::ParamSret => (
            "gritrt_start",
            AttributeLoc::Param(0),
            ctx.create_type_attribute(
                Attribute::get_named_enum_kind_id("sret"),
                ctx.i8_type().as_any_type_enum(),
            ),
        ),
        AttrFault::ParamByval => (
            "gritrt_start",
            AttributeLoc::Param(0),
            ctx.create_type_attribute(
                Attribute::get_named_enum_kind_id("byval"),
                ctx.i8_type().as_any_type_enum(),
            ),
        ),
        AttrFault::RetNoundef => (
            "main",
            AttributeLoc::Return,
            ctx.create_enum_attribute(Attribute::get_named_enum_kind_id("noundef"), 0),
        ),
    };
    let Some(f) = cg.module.get_function(fname) else {
        return internal(format!("inject_attr: thiếu hàm {fname}"));
    };
    f.add_attribute(loc, attr);
    Ok(())
}

/// V4-38e (Guard G12): thêm MỘT global có bộ khởi tạo xấu; chỉ làm IR XẤU hơn.
fn inject_global(cg: &Cg<'_, '_>, k: GlobalFault) -> R<()> {
    let ctx = cg.ctx;
    let Some(entry) = cg.module.get_function("gt_entry") else {
        return internal("inject_global: thiếu gt_entry");
    };
    let fp = entry.as_global_value().as_pointer_value();
    let g = match k {
        GlobalFault::FnPtr => cg.module.add_global(
            ctx.ptr_type(AddressSpace::default()),
            None,
            "static.gt.fault",
        ),
        GlobalFault::PtrToInt | GlobalFault::Undef => {
            cg.module
                .add_global(ctx.i64_type(), None, "static.gt.fault")
        }
        GlobalFault::RogueName => cg.module.add_global(ctx.i32_type(), None, "gt.rogue"),
    };
    match k {
        GlobalFault::FnPtr => g.set_initializer(&fp),
        GlobalFault::PtrToInt => g.set_initializer(&fp.const_to_int(ctx.i64_type())),
        GlobalFault::RogueName => g.set_initializer(&ctx.i32_type().const_int(7, false)),
        GlobalFault::Undef => g.set_initializer(&ctx.i64_type().get_undef()),
    }
    Ok(())
}

/// Chèn lỗi SAU tối ưu để kiểm Guard-post (`GRITC_FAULT=post:…`): chỉ làm IR XẤU hơn.
fn inject_post(cg: &Cg<'_, '_>, k: Inject) -> R<()> {
    let ctx = cg.ctx;
    let new_fn = |name: &str| {
        let f = cg
            .module
            .add_function(name, ctx.void_type().fn_type(&[], false), None);
        // như mọi hàm có thân của codegen (V4-38b): hàm lỗi chèn chỉ làm IR XẤU ĐÚNG MỘT cách, không thêm vi phạm G10
        f.add_attribute(
            AttributeLoc::Function,
            ctx.create_string_attribute("probe-stack", "inline-asm"),
        );
        let bb = ctx.append_basic_block(f, "bb0");
        cg.builder.position_at_end(bb);
        f
    };
    match k {
        Inject::PostDropAbort => {
            for f in cg.module.get_functions() {
                for bb in f.get_basic_blocks() {
                    let mut cur = bb.get_first_instruction();
                    while let Some(i) = cur {
                        if i.get_opcode() == inkwell::values::InstructionOpcode::Call
                            && inkwell::values::CallSiteValue::try_from(i)
                                .ok()
                                .and_then(|c| c.get_called_fn_value())
                                .is_some_and(|c| c.get_name().to_bytes() == b"gritrt_abort")
                        {
                            i.erase_from_basic_block();
                            return Ok(());
                        }
                        cur = i.get_next_instruction();
                    }
                }
            }
            return internal("PostDropAbort: không có lời gọi gritrt_abort để xoá");
        }
        Inject::PostFma => {
            let f64t = ctx.f64_type();
            let Some(intr) = Intrinsic::find("llvm.fma") else {
                return internal("không thấy llvm.fma");
            };
            let Some(d) = intr.get_declaration(&cg.module, &[f64t.into()]) else {
                return internal("không khai báo được llvm.fma");
            };
            new_fn("gt.fault");
            let z = f64t.const_float(1.0);
            llvm(
                cg.builder
                    .build_call(d, &[z.into(), z.into(), z.into()], ""),
            )?;
            llvm(cg.builder.build_return(None))?;
        }
        Inject::PostFastMath => {
            let f64t = ctx.f64_type();
            let ft = f64t.fn_type(&[f64t.into(), f64t.into()], false);
            let func = cg.module.add_function("gt.fault", ft, None);
            func.add_attribute(
                AttributeLoc::Function,
                ctx.create_string_attribute("probe-stack", "inline-asm"),
            );
            let bb = ctx.append_basic_block(func, "bb0");
            cg.builder.position_at_end(bb);
            let (Some(a), Some(b)) = (func.get_nth_param(0), func.get_nth_param(1)) else {
                return internal("PostFastMath: thiếu tham số");
            };
            let r = llvm(cg.builder.build_float_add(
                a.into_float_value(),
                b.into_float_value(),
                "",
            ))?;
            if let Some(i) = r.as_instruction() {
                let _ = i.set_fast_math_flags(
                    inkwell::values::FastMathFlags::AllowContract
                        | inkwell::values::FastMathFlags::AllowReassoc,
                );
            }
            llvm(cg.builder.build_return(Some(&r)))?;
        }
        Inject::PostFpAttr => {
            let f = new_fn("gt.fault");
            f.add_attribute(
                AttributeLoc::Function,
                ctx.create_string_attribute("unsafe-fp-math", "true"),
            );
            llvm(cg.builder.build_return(None))?;
        }
        Inject::PostNsw => {
            let ft = ctx
                .i32_type()
                .fn_type(&[ctx.i32_type().into(), ctx.i32_type().into()], false);
            let func = cg.module.add_function("gt.fault", ft, None);
            func.add_attribute(
                AttributeLoc::Function,
                ctx.create_string_attribute("probe-stack", "inline-asm"),
            );
            let bb = ctx.append_basic_block(func, "bb0");
            cg.builder.position_at_end(bb);
            let (Some(a), Some(b)) = (func.get_nth_param(0), func.get_nth_param(1)) else {
                return internal("PostNsw: thiếu tham số");
            };
            let r = llvm(
                cg.builder
                    .build_int_nsw_add(a.into_int_value(), b.into_int_value(), ""),
            )?;
            llvm(cg.builder.build_return(Some(&r)))?;
        }
        Inject::PostUnreachable => {
            new_fn("gt.fault");
            llvm(cg.builder.build_unreachable())?;
        }
        Inject::PostUntaggedSpawn => {
            let sp =
                cg.module
                    .add_function("gritrt_spawn", ctx.void_type().fn_type(&[], false), None);
            new_fn("gt.fault");
            llvm(cg.builder.build_call(sp, &[], ""))?;
            llvm(cg.builder.build_return(None))?;
        }
        _ => {}
    }
    Ok(())
}

fn noreturn(ctx: &Context) -> Attribute {
    ctx.create_enum_attribute(Attribute::get_named_enum_kind_id("noreturn"), 0)
}

fn subst_inst(ty: &Ty, params: &[ParamId], args: &[Ty]) -> Ty {
    ty.subst(&|p| {
        params
            .iter()
            .position(|q| *q == p)
            .and_then(|i| args.get(i).cloned())
    })
}

/// Trạng thái riêng của một hàm đang hạ.
struct Fx<'ctx, 'b> {
    f: FunctionValue<'ctx>,
    body: &'b Body,
    params: Vec<ParamId>,
    args: Vec<Ty>,
    /// kiểu đã thế của mọi local
    local_tys: Vec<Ty>,
    locals: Vec<PointerValue<'ctx>>,
    blocks: Vec<BasicBlock<'ctx>>,
    traps: usize,
    /// local gán đúng một lần bằng aggregate không trường của `AtomicOrdering` ⇒ chỉ số biến thể (hằng lúc biên dịch)
    ord_consts: BTreeMap<usize, u32>,
    /// local tạm gán MỘT lần từ `Const::Item(static)` ⇒ là BÍ DANH của static (KHÔNG sao chép)
    static_alias: BTreeMap<usize, NodeId>,
    /// V4-38c: thân là hàm khởi tạo `■` GHI THẲNG vào global (kiểu `w > 1 024`, không chứa `Secret`): `_0` là bí danh của global, hàm kiểu `void()`
    static_init: bool,
    /// V4-38d D2: kiểu trả về `indirect` ⇒ tham số `ptr` ĐẦU TIÊN của hàm là đích trả về (hàm kiểu `void`); `Return` `memmove` `_0` vào đó
    ret_ptr: Option<PointerValue<'ctx>>,
}

/// V4-38d: nguồn lớn của một toán hạng (xem `big_source`): con trỏ + kiểu LLVM + kiểu Grit; `fresh` = `ptr` là `alloca` tạm mới do `big_source` dựng (kết quả `□`)
/// nên người dùng có thể dùng trực tiếp làm ô tạm, không cần `memmove` thêm một bản.
struct BigSrc<'ctx> {
    ptr: PointerValue<'ctx>,
    lt: BasicTypeEnum<'ctx>,
    ty: Ty,
    fresh: bool,
}

/// V4-38c: toán hạng của `aggregate` đã đọc: giá trị vô hướng/nhỏ, hoặc bản sao `memmove` trong `alloca` tạm (kiểu `w > 1 024`).
enum AggVal<'ctx> {
    Scalar(BasicValueEnum<'ctx>),
    Big(PointerValue<'ctx>, BasicTypeEnum<'ctx>),
}

/// Một chỗ đã tính: con trỏ tới ô nhớ + kiểu + (chỉ khi không kích thước) độ dài + biến thể đang xem.
struct PlaceVal<'ctx> {
    ptr: PointerValue<'ctx>,
    ty: Ty,
    meta: Option<IntValue<'ctx>>,
    variant: Option<u32>,
}

impl<'ctx, 'a> Cg<'ctx, 'a> {
    fn body_of(&self, node: NodeId) -> R<&'a Body> {
        let bodies: &'a [Body] = self.bodies;
        match bodies.iter().find(|b| b.node == node) {
            Some(b) => Ok(b),
            None => internal(format!("thiếu thân MIR cho node {node:?}")),
        }
    }

    fn has_body(&self, node: NodeId) -> bool {
        self.bodies.iter().any(|b| b.node == node)
    }

    fn int_type(&self, it: IntTy) -> IntType<'ctx> {
        self.iw(it.bits())
    }

    /// Số nguyên `bits` bit; `bits` luôn ≥ 1 (mọi kiểu số nguyên của Grit rộng ≥ 8 bit, bool = 1).
    fn iw(&self, bits: u32) -> IntType<'ctx> {
        let n = std::num::NonZeroU32::new(bits).expect("độ rộng số nguyên > 0");
        self.ctx
            .custom_width_int_type(n)
            .expect("độ rộng số nguyên hợp lệ")
    }

    fn i64t(&self) -> IntType<'ctx> {
        self.ctx.i64_type()
    }

    fn unit_type(&self) -> BasicTypeEnum<'ctx> {
        self.ctx.struct_type(&[], false).into()
    }

    fn ptr_type(&self) -> inkwell::types::PointerType<'ctx> {
        self.ctx.ptr_type(AddressSpace::default())
    }

    fn fat_type(&self) -> StructType<'ctx> {
        self.ctx
            .struct_type(&[self.ptr_type().into(), self.i64t().into()], false)
    }

    fn is_unsized(ty: &Ty) -> bool {
        matches!(ty, Ty::Str | Ty::Slice(_))
    }

    fn adt_subst(adt: &AdtDef, args: &[Ty], ty: &Ty) -> Ty {
        ty.subst(&|p| {
            adt.generics
                .iter()
                .position(|g| g.id == p)
                .and_then(|i| args.get(i).cloned())
        })
    }

    /// Kiểu của các trường của một biến thể (struct: biến thể 0) sau khi thế đối số.
    fn variant_fields(&self, def: gt_resolve::DefId, args: &[Ty], v: u32) -> R<Vec<Ty>> {
        let Some(adt) = self.t.db.adts.get(&def) else {
            return internal("ADT không có trong db");
        };
        if adt.generics.len() != args.len() {
            return internal("số đối số kiểu của ADT không khớp");
        }
        let raw: Vec<&Ty> = match &adt.kind {
            AdtKind::Struct(fs) => fs.iter().map(|f| &f.ty).collect(),
            AdtKind::Enum(vs) => match vs.get(v as usize) {
                Some(var) => var.fields.iter().collect(),
                None => return internal("biến thể không tồn tại"),
            },
        };
        Ok(raw.iter().map(|t| Self::adt_subst(adt, args, t)).collect())
    }

    fn variant_struct(&self, def: gt_resolve::DefId, args: &[Ty], v: u32) -> R<StructType<'ctx>> {
        let fs = self
            .variant_fields(def, args, v)?
            .iter()
            .map(|t| self.lower_ty(t))
            .collect::<R<Vec<_>>>()?;
        Ok(self.struct_of(&fs))
    }

    /// Kiểu struct của các trường `fs`. Struct LỚN được đặt tên (mỗi danh sách trường một lần): kiểu vô danh in lặp lại toàn bộ cấu trúc ở mọi
    /// chỗ, nên `P<P<…>>` hai trường sinh IR văn bản cỡ 2^tầng (IR Guard và băm chứng thực đọc IR văn bản) và `build` treo (FB-BIGTY-1).
    fn struct_of(&self, fs: &[BasicTypeEnum<'ctx>]) -> StructType<'ctx> {
        let anon = self.ctx.struct_type(fs, false);
        // Lớn, hoặc không đếm được số lá (`None`): đặt tên.
        let w = crate::ssa_agg::weight(anon.into(), &mut self.llvm_weight_memo.borrow_mut());
        if matches!(w, Some(w) if w <= NAMED_STRUCT_WEIGHT) {
            return anon;
        }
        let key = gt_llvm::inkwell::types::AsTypeRef::as_type_ref(&anon) as usize;
        if let Some(t) = self.named_structs.borrow().get(&key) {
            return *t;
        }
        let n = self.named_structs.borrow().len();
        let t = self.ctx.opaque_struct_type(&format!("gt.big.{n}"));
        t.set_body(fs, false);
        self.named_structs.borrow_mut().insert(key, t);
        t
    }

    /// Kiểu LLVM của một kiểu Grit ĐÃ CỤ THỂ. Gặp thứ chưa hỗ trợ ⇒ `Unsupported`.
    /// ADR-P2-02 bước 1: bản dựng debug ĐỐI CHIẾU cỡ/căn lề `DataLayout` của LLVM với `gt-layout` (Rust thuần) cho MỌI kiểu được hạ; lệch ⇒ ICE.
    fn lower_ty(&self, ty: &Ty) -> R<BasicTypeEnum<'ctx>> {
        if let Some(t) = self.ty_memo.borrow().get(ty) {
            return Ok(*t);
        }
        // V4-38 (ADR §21.1(2)): trần đối tượng — cỡ byte VÀ số ô ≤ `MAX_OBJECT`, MỌI hồ sơ, TRƯỚC khi hạ (kiểu quá lớn không bao giờ tới LLVM)
        gt_layout::check_object(
            &self.t.db,
            ty,
            &mut self.layout_memo.borrow_mut(),
            &mut self.weight_memo.borrow_mut(),
        )
        .or_else(unsupported)?;
        let lt = self.lower_ty_raw(ty)?;
        if cfg!(debug_assertions) {
            // `layout_of` lỗi ở đây (sau `check_object`) nghĩa là hai bên bất đồng về tính hạ được ⇒ ICE như lệch cỡ (fail-closed)
            let want =
                match gt_layout::layout_of_memo(&self.t.db, ty, &mut self.layout_memo.borrow_mut())
                {
                    Ok(w) => w,
                    Err(e) => {
                        return internal(format!(
                            "gt-layout từ chối kiểu `{ty:?}` mà codegen hạ được: {e}"
                        ));
                    }
                };
            let got = (
                self.td.get_abi_size(&lt),
                u64::from(self.td.get_abi_alignment(&lt)),
            );
            if got != (want.size, want.align) {
                return internal(format!(
                    "gt-layout lệch DataLayout của LLVM với `{ty:?}`: LLVM (cỡ, căn lề) = {got:?}, gt-layout = ({}, {})",
                    want.size, want.align
                ));
            }
        }
        self.ty_memo.borrow_mut().insert(ty.clone(), lt);
        Ok(lt)
    }

    fn lower_ty_raw(&self, ty: &Ty) -> R<BasicTypeEnum<'ctx>> {
        Ok(match ty {
            Ty::Int(it) => self.int_type(*it).into(),
            Ty::Bool => self.ctx.bool_type().into(),
            Ty::Char => self.ctx.i32_type().into(),
            Ty::Never => self.unit_type(),
            Ty::Tuple(v) => {
                let fs = v.iter().map(|t| self.lower_ty(t)).collect::<R<Vec<_>>>()?;
                self.struct_of(&fs).into()
            }
            Ty::Array(e, n) => {
                let n = u32::try_from(*n).or_else(|_| unsupported("mảng quá lớn"))?;
                self.lower_ty(e)?.array_type(n).into()
            }
            Ty::Ref(_, inner) | Ty::RawPtr(_, inner) => {
                if Self::is_unsized(inner) {
                    self.fat_type().into()
                } else {
                    self.ptr_type().into()
                }
            }
            Ty::Fn(..) => self.ptr_type().into(),
            Ty::Adt(def, args) => {
                let Some(adt) = self.t.db.adts.get(def) else {
                    return internal("ADT không có trong db");
                };
                match (&adt.kind, adt.lang) {
                    (AdtKind::Struct(_), Some(Lang::Mutex)) => {
                        let fs = self.variant_fields(*def, args, 0)?;
                        let [t0] = fs.as_slice() else {
                            return internal("Mutex phải có đúng một trường");
                        };
                        // { T, khoá 8 byte } — trường `v` giữ chỉ số 0
                        self.ctx
                            .struct_type(&[self.lower_ty(t0)?, self.i64t().into()], false)
                            .into()
                    }
                    (AdtKind::Struct(_), _) => self.variant_struct(*def, args, 0)?.into(),
                    (AdtKind::Enum(vs), _) => {
                        let mut payload = gt_layout::EnumPayload::default();
                        for v in 0..vs.len() {
                            let st = self.variant_struct(*def, args, v as u32)?;
                            payload
                                .include(gt_layout::Layout {
                                    size: self.td.get_abi_size(&st),
                                    align: u64::from(self.td.get_abi_alignment(&st)),
                                })
                                .map_err(CodegenError::Unsupported)?;
                        }
                        let cell = if payload.wide() {
                            self.ctx.i128_type()
                        } else {
                            self.i64t()
                        };
                        let k = u32::try_from(payload.count())
                            .or_else(|_| unsupported("enum quá lớn"))?;
                        self.ctx
                            .struct_type(&[self.i64t().into(), cell.array_type(k).into()], false)
                            .into()
                    }
                }
            }
            Ty::Float(gt_types::FloatTy::F64) => self.ctx.f64_type().into(),
            Ty::Float(_) => return unsupported("f32"),
            Ty::Str | Ty::Slice(_) => return unsupported("kiểu không kích thước đứng riêng"),
            Ty::Param(_) | Ty::Infer(_) => return unsupported("tham số kiểu chưa được thế"),
            Ty::Err => return internal("Ty::Err sau cổng"),
        })
    }

    /// V4-38d D2 (ADR §26.3(1)): kiểu `w > 1 024` ô KHÔNG chứa `Secret` ⇒ truyền/trả bằng `ptr` TRẦN (quy ước gián tiếp), trả `Some(kiểu LLVM)`. Kiểu chứa `Secret` GIỮ quy ước
    /// theo giá trị (bộ quét `ssa_agg` exit 3): vế xoá `_0`/bản sao tạm ở ranh giới của B6 không đổi nghĩa. MỘT vị từ cho chữ ký, callee, caller, `□`.
    fn indirect(&self, ty: &Ty) -> R<Option<BasicTypeEnum<'ctx>>> {
        let Some(lt) = self.big_lt_of(ty)? else {
            return Ok(None);
        };
        Ok((!self.t.db.contains_secret(ty)).then_some(lt))
    }

    /// MỘT chỗ duy nhất dựng kiểu hàm Grit (thân hàm, `□`/`■`, con trỏ hàm, bước đệm, `Mutex::with`): tham số `indirect` ⇒ `ptr`; trả về `indirect` ⇒ tham số `ptr` ĐẦU TIÊN
    /// (đích trả về) + kiểu trả về `void`. Kiểu không lớn ⇒ cho ĐÚNG kết quả cũ (IR chương trình đang nhận trùng byte).
    fn fn_type(&self, params: &[Ty], ret: &Ty) -> R<FunctionType<'ctx>> {
        let ps = params
            .iter()
            .map(|t| {
                if self.indirect(t)?.is_some() {
                    Ok(BasicMetadataTypeEnum::from(self.ptr_type()))
                } else {
                    self.lower_ty(t).map(BasicMetadataTypeEnum::from)
                }
            })
            .collect::<R<Vec<_>>>()?;
        if self.indirect(ret)?.is_some() {
            let mut all = vec![BasicMetadataTypeEnum::from(self.ptr_type())];
            all.extend(ps);
            return Ok(self.ctx.void_type().fn_type(&all, false));
        }
        Ok(self.lower_ty(ret)?.fn_type(&ps, false))
    }

    /// V4-38d: chữ ký có tham số/trả về `indirect` không (cho chỗ KHÔNG hỗ trợ quy ước gián tiếp: `spawn`, `Mutex::with`) ⇒ `unsupported` tường minh trước khi dựng lời gọi.
    fn sig_has_indirect(&self, params: &[Ty], ret: &Ty) -> R<bool> {
        for t in params {
            if self.indirect(t)?.is_some() {
                return Ok(true);
            }
        }
        Ok(self.indirect(ret)?.is_some())
    }

    /// V4-38d: kiểm kiểu hàm LLVM khớp các đối số đã dựng (ngoại lệ `ptr` đầu nếu trả gián tiếp) — lệch ⇒ ICE sạch thay vì IR sai kiểu.
    fn check_call_sig(
        ft: FunctionType<'ctx>,
        ret_ptr: bool,
        vals: &[BasicValueEnum<'ctx>],
    ) -> R<()> {
        let pts = ft.get_param_types();
        let off = usize::from(ret_ptr);
        if ft.get_return_type().is_none() != ret_ptr || pts.len() != vals.len() + off {
            return internal("V4-38d: chữ ký hàm không khớp quy ước gián tiếp của lời gọi");
        }
        for (i, v) in vals.iter().enumerate() {
            if pts[i + off] != BasicMetadataTypeEnum::from(v.get_type()) {
                return internal("V4-38d: kiểu đối số không khớp chữ ký hàm");
            }
        }
        Ok(())
    }

    /// Thứ tự tham số kiểu của một thân: generics của impl (nếu thành viên) rồi của hàm.
    fn params_of(&self, node: NodeId) -> Vec<ParamId> {
        self.t.db.fn_params(node)
    }

    /// Khai báo (lần đầu) một instance có thân MIR và xếp hàng để định nghĩa.
    fn get_fn(&mut self, inst: &Inst) -> R<FunctionValue<'ctx>> {
        if let Some(c) = &self.cur {
            self.inst_edges
                .entry(c.clone())
                .or_default()
                .insert(inst.clone());
        }
        if let Some(f) = self.funcs.get(inst) {
            return Ok(*f);
        }
        let body = self.body_of(inst.node)?;
        let params = self.params_of(body.sig_node);
        if params.len() != inst.args.len() {
            return unsupported(format!(
                "`{}`: số đối số kiểu ({}) không khớp số tham số ({}) — có thể là thành viên trait/mặc định",
                body.key,
                inst.args.len(),
                params.len()
            ));
        }
        let sub = |ty: &Ty| subst_inst(ty, &params, &inst.args);
        let ft = match body.kind {
            // thân hợp đồng `⊳`/`⊲` là hàm thuần (tham số của hàm [+ result]) → bool: hạ như hàm thường
            BodyKind::Fn | BodyKind::Pre | BodyKind::Post => {
                let ps: Vec<Ty> = (1..=body.arg_count)
                    .map(|i| sub(&body.locals[i].ty))
                    .collect();
                self.fn_type(&ps, &sub(body.return_ty()))?
            }
            // V4-38c: init `■` ghi thẳng vào global (kiểu lớn, không Secret) ⇒ `void()`; `gt_entry` không `store`
            BodyKind::Static if self.direct_static(body)? => {
                self.ctx.void_type().fn_type(&[], false)
            }
            BodyKind::Const | BodyKind::Static => self.fn_type(&[], &sub(body.return_ty()))?,
        };
        let (name, readable) = gt_types::instance_name(&body.key, &inst.args, &self.t.resolve.defs);
        if let Some((other, _)) = self.inst_names.get(&name)
            && other != inst
        {
            return internal(format!(
                "va chạm tên symbol `{name}` giữa hai instance khác nhau"
            ));
        }
        self.inst_names
            .insert(name.clone(), (inst.clone(), readable));
        self.nfuncs += 1;
        let f = self.module.add_function(&name, ft, None);
        self.funcs.insert(inst.clone(), f);
        self.pending.push(inst.clone());
        Ok(f)
    }

    fn emit_entry(&mut self, main: &Body, main_fn: FunctionValue<'ctx>, opts: &Options) -> R<()> {
        let entry_ty = self.ctx.void_type().fn_type(&[], false);
        let entry = self.module.add_function("gt_entry", entry_ty, None);
        let bb = self.ctx.append_basic_block(entry, "entry");
        self.builder.position_at_end(bb);
        // hồ sơ dev: BẬT kiểm động Arena của gt-rt (`arena_overlap`; hợp đồng H2). Release/release-o2 KHÔNG kiểm (bằng chứng chỉ ở dev).
        if opts.opt == Opt::Dev {
            let ft = self.ctx.void_type().fn_type(&[], false);
            let f = self.rt_fn("gritrt_dev_checks", ft);
            llvm(self.builder.build_call(f, &[], ""))?;
        }
        // khởi tạo static (theo thứ tự phụ thuộc) TRƯỚC main
        for node in self.static_init_order()? {
            if self.const_statics.contains(&node) {
                // V4-38e: global đã mang bộ khởi tạo hằng; không có hàm init
                continue;
            }
            let g = self.statics[&node].0;
            let f = self.funcs[&Inst {
                node,
                args: Vec::new(),
            }];
            let call = llvm(self.builder.build_call(f, &[], "sinit"))?;
            if self.direct_static(self.body_of(node)?)? {
                // V4-38c: hàm khởi tạo đã ghi thẳng vào global
                continue;
            }
            let Some(v) = call.try_as_basic_value().basic() else {
                return internal("hàm khởi tạo static không trả giá trị");
            };
            llvm(self.builder.build_store(g.as_pointer_value(), v))?;
        }
        // `main` trả tổng hợp lớn cũng theo quy ước `fn_type`: ô đích là tham số đầu (FB-LOWX-1)
        let args = match self.indirect(main.return_ty())? {
            Some(t) => vec![llvm(self.builder.build_alloca(t, "main_ret"))?.into()],
            None => Vec::new(),
        };
        let r = llvm(self.builder.build_call(main_fn, &args, "main"))?;
        if opts.report_result {
            let value = r.try_as_basic_value().basic();
            let rep_ty = self
                .ctx
                .void_type()
                .fn_type(&[self.i64t().into(), self.ctx.i32_type().into()], false);
            let rep = self.module.add_function("gritrt_report_int", rep_ty, None);
            match main.return_ty() {
                Ty::Int(it) => {
                    let Some(BasicValueEnum::IntValue(iv)) = value else {
                        return internal("main không trả giá trị số nguyên");
                    };
                    if it.bits() > 64 {
                        return unsupported("báo kết quả main rộng hơn 64 bit");
                    }
                    let w = if it.signed() {
                        llvm(
                            self.builder
                                .build_int_s_extend_or_bit_cast(iv, self.i64t(), "w"),
                        )?
                    } else {
                        llvm(
                            self.builder
                                .build_int_z_extend_or_bit_cast(iv, self.i64t(), "w"),
                        )?
                    };
                    let s = self.ctx.i32_type().const_int(u64::from(it.signed()), false);
                    llvm(self.builder.build_call(rep, &[w.into(), s.into()], ""))?;
                }
                Ty::Bool => {
                    let Some(BasicValueEnum::IntValue(iv)) = value else {
                        return internal("main không trả bool");
                    };
                    let w = llvm(self.builder.build_int_z_extend(iv, self.i64t(), "w"))?;
                    let s = self.ctx.i32_type().const_zero();
                    llvm(self.builder.build_call(rep, &[w.into(), s.into()], ""))?;
                }
                t if t.is_unit() => {}
                other => return unsupported(format!("báo kết quả main kiểu {other:?}")),
            }
        }
        llvm(self.builder.build_return(None))?;

        let i32t = self.ctx.i32_type();
        let start_ty = i32t.fn_type(&[self.ptr_type().into()], false);
        let start = self.module.add_function("gritrt_start", start_ty, None);
        let cmain = self
            .module
            .add_function("main", i32t.fn_type(&[], false), None);
        let bb = self.ctx.append_basic_block(cmain, "entry");
        self.builder.position_at_end(bb);
        let r = llvm(self.builder.build_call(
            start,
            &[entry.as_global_value().as_pointer_value().into()],
            "r",
        ))?;
        let Some(rv) = r.try_as_basic_value().basic() else {
            return internal("gritrt_start không trả giá trị");
        };
        llvm(self.builder.build_return(Some(&rv)))?;
        Ok(())
    }

    /// Ghi: instance đang định nghĩa đọc `node` (static).
    fn note_static_ref(&mut self, node: NodeId) {
        if let Some(c) = &self.cur {
            self.inst_statics.entry(c.clone()).or_default().insert(node);
        }
    }

    /// Các static mà initializer của `s` đọc, BẮC CẦU qua mọi instance nó (có thể) gọi hoặc dùng làm giá trị hàm (FB-C21).
    fn static_deps(&self, s: NodeId) -> BTreeSet<NodeId> {
        let start = Inst {
            node: s,
            args: Vec::new(),
        };
        let mut seen: BTreeSet<Inst> = BTreeSet::new();
        let mut stack = vec![start];
        let mut deps = BTreeSet::new();
        while let Some(i) = stack.pop() {
            if !seen.insert(i.clone()) {
                continue;
            }
            if let Some(ds) = self.inst_statics.get(&i) {
                deps.extend(ds.iter().copied());
            }
            if let Some(es) = self.inst_edges.get(&i) {
                stack.extend(es.iter().cloned());
            }
        }
        deps
    }

    /// Thứ tự khởi tạo static (§16, `gt_mir::static_order`). Vòng ⇒ từ chối.
    fn static_init_order(&self) -> R<Vec<NodeId>> {
        let deps: BTreeMap<NodeId, BTreeSet<NodeId>> = self
            .static_order
            .iter()
            .map(|n| (*n, self.static_deps(*n)))
            .collect();
        gt_mir::static_order::static_init_order(&deps, |n| self.keys.get(&n).cloned()).or_else(
            |cycle| {
                let names: Vec<_> = cycle
                    .iter()
                    .map(|n| self.keys.get(n).cloned().unwrap_or_else(|| format!("{n:?}")))
                    .collect();
                unsupported(format!(
                    "vòng phụ thuộc khởi tạo giữa các static (qua lời gọi hàm trong initializer): `{}`",
                    names.join("`, `")
                ))
            },
        )
    }

    /// `!gt.attest` (module) + hằng chuỗi `gt.attestation` trong exe (để đối chiếu sau này).
    fn emit_attestation(&mut self, opts: &Options) -> R<()> {
        let att = if opts.inject == Some(Inject::BadAttestation) {
            "tampered".to_string()
        } else {
            opts.attestation.clone()
        };
        let node = self
            .ctx
            .metadata_node(&[self.ctx.metadata_string(&att).into()]);
        llvm(self.module.add_global_metadata("gt.attest", &node))?;
        // `!gt.instances`: bảng ánh xạ ngược symbol ASCII → dạng đọc được (sắp theo symbol ⇒ tất định)
        let entries: Vec<_> = self
            .inst_names
            .iter()
            .map(|(sym, (_, readable))| {
                self.ctx
                    .metadata_string(&format!("{sym}={readable}"))
                    .into()
            })
            .collect();
        let inodes = self.ctx.metadata_node(&entries);
        llvm(self.module.add_global_metadata("gt.instances", &inodes))?;
        let init = self.ctx.const_string(opts.attestation.as_bytes(), true);
        let g = self
            .module
            .add_global(init.get_type(), None, "gt.attestation");
        g.set_initializer(&init);
        g.set_constant(true);
        Ok(())
    }

    /// Gắn lớp nghĩa vụ (`!gt.obl`) cho một thao tác nhạy cảm (IR Guard đòi có).
    fn tag_obl(&self, inst: Option<inkwell::values::InstructionValue<'ctx>>, class: &str) -> R<()> {
        if self.inject == Some(Inject::StripObligation) {
            return Ok(());
        }
        let Some(inst) = inst else {
            return internal("thao tác nhạy cảm không phải lệnh");
        };
        let node = self
            .ctx
            .metadata_node(&[self.ctx.metadata_string(class).into()]);
        llvm(inst.set_metadata(node, self.ctx.get_kind_id("gt.obl")))
    }

    fn define_body(&mut self, inst: &Inst, body: &'a Body) -> R<()> {
        let f = self.funcs[inst];
        let params = self.params_of(body.sig_node);
        let local_tys: Vec<Ty> = body
            .locals
            .iter()
            .map(|l| subst_inst(&l.ty, &params, &inst.args))
            .collect();
        let fx = Fx {
            f,
            body,
            params,
            args: inst.args.clone(),
            local_tys,
            locals: Vec::new(),
            blocks: Vec::new(),
            traps: 0,
            ord_consts: BTreeMap::new(),
            static_alias: BTreeMap::new(),
            static_init: false,
            ret_ptr: None,
        };
        self.cur = Some(inst.clone());
        let r = self.define_body_inner(fx, f, body);
        self.cur = None;
        r
    }

    fn define_body_inner(
        &mut self,
        mut fx: Fx<'ctx, 'a>,
        f: FunctionValue<'ctx>,
        body: &'a Body,
    ) -> R<()> {
        self.prescan(&mut fx)?;
        if self.direct_static(body)? {
            // V4-38c: `_0` của hàm khởi tạo là chính global của static (không có ô nhớ riêng, không `load`/`ret` giá trị)
            fx.static_alias.insert(0, body.node);
            fx.static_init = true;
            self.static_global(body.node)?;
        }
        let entry = self.ctx.append_basic_block(f, "alloca");
        self.builder.position_at_end(entry);
        for i in 0..body.locals.len() {
            if fx.static_alias.contains_key(&i) {
                // bí danh: không cần ô nhớ riêng (chỗ thật là global của static)
                fx.locals.push(self.ptr_type().const_null());
                continue;
            }
            let ty = self.lower_ty(&fx.local_tys[i])?;
            let p = llvm(self.builder.build_alloca(ty, &format!("l{i}")))?;
            fx.locals.push(p);
        }
        // V4-38d D2: trả về `indirect` (và không phải init ghi-thẳng) ⇒ tham số `ptr` ĐẦU TIÊN là đích trả về; mọi tham số dịch sang phải một vị trí
        let ret_ind = !fx.static_init && self.indirect(&fx.local_tys[0])?.is_some();
        if ret_ind {
            let Some(rp) = f.get_nth_param(0) else {
                return internal("thiếu tham số đích trả về");
            };
            fx.ret_ptr = Some(rp.into_pointer_value());
        }
        if matches!(body.kind, BodyKind::Fn | BodyKind::Pre | BodyKind::Post) {
            for i in 0..body.arg_count {
                let Some(arg) =
                    f.get_nth_param(u32::try_from(i + usize::from(ret_ind)).unwrap_or(u32::MAX))
                else {
                    return internal("thiếu tham số hàm");
                };
                // V4-38d D2: tham số `indirect` đến bằng `ptr` ⇒ `memmove` vào ô local của callee (thay `store`); mọi `Wipe`/drop/ghi của MIR áp lên local này như cũ
                if let Some(lt) = self.indirect(&fx.local_tys[i + 1])? {
                    self.memmove(fx.locals[i + 1], arg.into_pointer_value(), lt)?;
                } else {
                    llvm(self.builder.build_store(fx.locals[i + 1], arg))?;
                }
            }
        }
        for i in 0..body.blocks.len() {
            fx.blocks
                .push(self.ctx.append_basic_block(f, &format!("bb{i}")));
        }
        llvm(self.builder.build_unconditional_branch(fx.blocks[0]))?;
        for (i, bd) in body.blocks.iter().enumerate() {
            self.builder.position_at_end(fx.blocks[i]);
            for s in &bd.statements {
                match &s.kind {
                    StatementKind::Assign(p, rv) => self.assign(&mut fx, p, rv)?,
                    StatementKind::Wipe(p) => self.wipe_place(&fx, p)?,
                    StatementKind::StorageLive(_)
                    | StatementKind::StorageDead(_)
                    | StatementKind::FakeRead(..)
                    | StatementKind::Nop => {}
                }
            }
            let Some(term) = &bd.terminator else {
                return internal("khối MIR thiếu terminator");
            };
            // V3-14c (QĐ-1): chỗ bị move vào lời gọi PHÂN KỲ — luật một chỗ ở `gt_mir::secret` (cùng thông dịch MIR)
            let Ok(bb) = u32::try_from(i) else {
                return internal("quá nhiều khối");
            };
            let dw = match gt_mir::secret::divergent_call_wipes(
                fx.body,
                &self.t.db,
                gt_mir::BasicBlock(bb),
            ) {
                Ok(v) => v,
                Err(e) => return internal(e),
            };
            self.terminator(&mut fx, &term.kind, &dw)?;
        }
        Ok(())
    }

    /// ADR-P2-03: xoá chỗ nguồn sau move — chỉ khi kiểu SAU KHI THẾ chứa Secret; bí danh của static bất biến thì không xoá global (V3-10b).
    fn wipe_place(&mut self, fx: &Fx<'ctx, '_>, p: &Place) -> R<()> {
        if fx.static_alias.contains_key(&p.local.index()) {
            return Ok(());
        }
        if let Some(pty) = gt_mir::types::place_ty(fx.body, p) {
            let ty = Self::sub(fx, &pty);
            if self.t.db.contains_secret(&ty) {
                let pv = self.place(fx, p)?;
                self.secret_wipe(pv.ptr, &ty)?;
            }
            Ok(())
        } else {
            internal(format!("Wipe: kiểu của {p:?}"))
        }
    }

    /// Quét thân: (a) local gán một lần bằng `AtomicOrdering::X` ⇒ hằng; (b) local TẠM gán một lần từ `Const::Item(static)` ⇒ bí danh.
    fn prescan(&mut self, fx: &mut Fx<'ctx, 'a>) -> R<()> {
        let body = fx.body;
        let mut assigns: BTreeMap<usize, usize> = BTreeMap::new();
        let ord_def = self.t.db.lang.get(&Lang::AtomicOrdering).copied();
        let mut ord: BTreeMap<usize, u32> = BTreeMap::new();
        let mut stat: BTreeMap<usize, NodeId> = BTreeMap::new();
        for bd in &body.blocks {
            for s in &bd.statements {
                let StatementKind::Assign(p, rv) = &s.kind else {
                    continue;
                };
                if let Rvalue::Ref(_, BorrowKind::Unique, bp) = rv {
                    // mượn `&!` một local (hay thành phần của nó): có thể bị ghi qua tham chiếu ⇒ KHÔNG còn là hằng/bí danh (FB-C22)
                    *assigns.entry(bp.local.index()).or_insert(0) += 2;
                }
                if p.projection.is_empty() {
                    *assigns.entry(p.local.index()).or_insert(0) += 1;
                    match rv {
                        Rvalue::Aggregate(AggregateKind::Adt(d, v, _), ops)
                            if ops.is_empty() && Some(*d) == ord_def =>
                        {
                            ord.insert(p.local.index(), *v);
                        }
                        Rvalue::Use(Operand::Const(Const::Item { node, .. }))
                            if self
                                .bodies
                                .iter()
                                .any(|b| b.node == *node && b.kind == BodyKind::Static) =>
                        {
                            stat.insert(p.local.index(), *node);
                        }
                        _ => {}
                    }
                } else {
                    // ghi vào một thành phần: không còn là "gán đúng một lần"
                    *assigns.entry(p.local.index()).or_insert(0) += 2;
                }
            }
            if let Some(t) = &bd.terminator
                && let TerminatorKind::Call { dest, .. } = &t.kind
            {
                *assigns.entry(dest.local.index()).or_insert(0) += 2;
            }
        }
        for (l, v) in ord {
            if assigns.get(&l) == Some(&1) {
                fx.ord_consts.insert(l, v);
            }
        }
        for (l, node) in stat {
            let is_temp = matches!(body.locals[l].kind, gt_mir::LocalKind::Temp);
            if assigns.get(&l) == Some(&1) && is_temp {
                fx.static_alias.insert(l, node);
                self.static_global(node)?;
                self.note_static_ref(node);
            }
        }
        Ok(())
    }

    /// Global của một static (tạo lần đầu, xếp hàng hàm khởi tạo).
    fn static_global(&mut self, node: NodeId) -> R<GlobalValue<'ctx>> {
        if let Some((g, _)) = self.statics.get(&node) {
            return Ok(*g);
        }
        let body = self.body_of(node)?;
        let ty = body.return_ty().clone();
        let lt = self.lower_ty(&ty)?;
        let name = format!("static.{}", body.key);
        let init = self.const_array_init(body)?;
        // V4-38f (G12(b)): `[f64; N]` ⇒ bộ khởi tạo `[N x i64]` ảnh bit; kiểu GIÁ TRỊ của global lấy theo bộ khởi tạo, mọi truy cập vẫn theo `lower_ty` (con trỏ mờ)
        let g = self
            .module
            .add_global(init.map_or(lt, |i| i.get_type()), None, &name);
        match init {
            Some(init) => {
                // V4-38e (ADR §25.2): static liệt kê toàn hằng ⇒ bộ khởi tạo hằng; Guard G12 kiểm lại bằng API LLVM
                g.set_initializer(&init);
                self.const_statics.insert(node);
            }
            None => g.set_initializer(&lt.const_zero()),
        }
        self.statics.insert(node, (g, ty));
        self.static_order.push(node);
        Ok(g)
    }

    /// Khối `trap.N`: `call @gritrt_abort(kind)` rồi `unreachable` — chỗ DUY NHẤT sinh `unreachable` (ADR-029 §3).
    fn trap_block(&mut self, fx: &mut Fx<'ctx, '_>, kind: u64) -> R<BasicBlock<'ctx>> {
        let here = self.builder.get_insert_block();
        let bb = self
            .ctx
            .append_basic_block(fx.f, &format!("trap.{}", fx.traps));
        fx.traps += 1;
        self.builder.position_at_end(bb);
        let k = self.ctx.i32_type().const_int(kind, false);
        let call = llvm(self.builder.build_call(self.abort_fn, &[k.into()], ""))?;
        call.add_attribute(AttributeLoc::Function, noreturn(self.ctx));
        llvm(self.builder.build_unreachable())?;
        if let Some(h) = here {
            self.builder.position_at_end(h);
        }
        Ok(bb)
    }

    /// `if !cond { abort(kind) }` rồi tiếp tục ở khối `ok`.
    fn guard(&mut self, fx: &mut Fx<'ctx, '_>, ok_cond: IntValue<'ctx>, kind: u64) -> R<()> {
        let trap = self.trap_block(fx, kind)?;
        let ok = self.ctx.append_basic_block(fx.f, "guard.ok");
        llvm(self.builder.build_conditional_branch(ok_cond, ok, trap))?;
        self.builder.position_at_end(ok);
        Ok(())
    }

    // ---------------------------------------------------------------- chỗ (place) và toán hạng

    #[allow(unsafe_code)]
    fn gep(
        &self,
        elem: BasicTypeEnum<'ctx>,
        ptr: PointerValue<'ctx>,
        idx: &[IntValue<'ctx>],
    ) -> R<PointerValue<'ctx>> {
        // SAFETY: mọi chỉ số đi vào đây đã được MIR kiểm bằng `Assert` (`Index`/`Subslice`; FB-C20: kiểm lại ngay trước chỗ dùng hoãn), hoặc là hằng của bố cục.
        // LƯU Ý: IR Guard KHÔNG đối chiếu số `Assert` biên của MIR với `gritrt_abort` trong IR (docs/KNOWN_LIMITATIONS "Ghi nhận từ đọc mã đối kháng");
        // bằng chứng kiểm biên còn nguyên ở dev đến từ đối chiếu dev≡thông dịch (test llvm_diff*), không từ Guard.
        llvm(unsafe { self.builder.build_in_bounds_gep(elem, ptr, idx, "gep") })
    }

    fn sub(fx: &Fx<'ctx, '_>, ty: &Ty) -> Ty {
        subst_inst(ty, &fx.params, &fx.args)
    }

    /// Địa chỉ ô nhớ của một local (bí danh static ⇒ global của static; V3-09).
    fn local_ptr(&mut self, fx: &Fx<'ctx, '_>, l: usize) -> R<PointerValue<'ctx>> {
        if let Some(node) = fx.static_alias.get(&l) {
            return Ok(self.static_global(*node)?.as_pointer_value());
        }
        Ok(fx.locals[l])
    }

    fn place(&mut self, fx: &Fx<'ctx, '_>, p: &Place) -> R<PlaceVal<'ctx>> {
        let mut pv = PlaceVal {
            ptr: fx.locals[p.local.index()],
            ty: fx.local_tys[p.local.index()].clone(),
            meta: None,
            variant: None,
        };
        if let Some(node) = fx.static_alias.get(&p.local.index()) {
            // bí danh: chỗ thật là global của static
            pv.ptr = self.static_global(*node)?.as_pointer_value();
            pv.ty = self.body_of(*node)?.return_ty().clone();
        }
        for e in &p.projection {
            match e {
                PlaceElem::Deref => {
                    let (inner, unsized_) = match &pv.ty {
                        Ty::Ref(_, i) | Ty::RawPtr(_, i) => ((**i).clone(), Self::is_unsized(i)),
                        other => return internal(format!("Deref trên {other:?}")),
                    };
                    if unsized_ {
                        let fat = llvm(self.builder.build_load(self.fat_type(), pv.ptr, "fat"))?;
                        let fv = fat.into_struct_value();
                        let ptr = llvm(self.builder.build_extract_value(fv, 0, "p"))?;
                        let len = llvm(self.builder.build_extract_value(fv, 1, "n"))?;
                        pv.ptr = ptr.into_pointer_value();
                        pv.meta = Some(len.into_int_value());
                    } else {
                        let v = llvm(self.builder.build_load(self.ptr_type(), pv.ptr, "deref"))?;
                        pv.ptr = v.into_pointer_value();
                        pv.meta = None;
                    }
                    pv.ty = inner;
                    pv.variant = None;
                }
                PlaceElem::Field(i, fty) => {
                    let fty = Self::sub(fx, fty);
                    match (&pv.ty, pv.variant) {
                        (Ty::Adt(def, args), Some(v)) => {
                            let (def, args) = (*def, args.clone());
                            let et = self.lower_ty(&pv.ty)?.into_struct_type();
                            let payload =
                                llvm(self.builder.build_struct_gep(et, pv.ptr, 1, "pay"))?;
                            let vs = self.variant_struct(def, &args, v)?;
                            pv.ptr = llvm(self.builder.build_struct_gep(vs, payload, *i, "vf"))?;
                        }
                        _ => {
                            let BasicTypeEnum::StructType(st) = self.lower_ty(&pv.ty)? else {
                                return internal("Field trên kiểu không phải struct");
                            };
                            pv.ptr = llvm(self.builder.build_struct_gep(st, pv.ptr, *i, "fld"))?;
                        }
                    }
                    pv.ty = fty;
                    pv.variant = None;
                    pv.meta = None;
                }
                PlaceElem::Index(l) => {
                    let lp = self.local_ptr(fx, l.index())?;
                    let idx =
                        llvm(self.builder.build_load(self.i64t(), lp, "idx"))?.into_int_value();
                    match pv.ty.clone() {
                        Ty::Array(elem, _) => {
                            let at = self.lower_ty(&pv.ty)?;
                            pv.ptr = self.gep(at, pv.ptr, &[self.i64t().const_zero(), idx])?;
                            pv.ty = *elem;
                        }
                        Ty::Slice(elem) => {
                            let et = self.lower_ty(&elem)?;
                            pv.ptr = self.gep(et, pv.ptr, &[idx])?;
                            pv.ty = *elem;
                            pv.meta = None;
                        }
                        other => return unsupported(format!("chỉ số trên {other:?}")),
                    }
                }
                PlaceElem::Downcast(v) => pv.variant = Some(*v),
                PlaceElem::Subslice { from, to } => {
                    let (elem, len) = match pv.ty.clone() {
                        Ty::Array(e, n) => (*e, self.i64t().const_int(n, false)),
                        Ty::Slice(e) => match pv.meta {
                            Some(m) => (*e, m),
                            None => return internal("slice không có độ dài"),
                        },
                        other => return unsupported(format!("Subslice trên {other:?}")),
                    };
                    let fp = self.local_ptr(fx, from.index())?;
                    let f =
                        llvm(self.builder.build_load(self.i64t(), fp, "from"))?.into_int_value();
                    let t = match to {
                        Some(l) => {
                            let tp = self.local_ptr(fx, l.index())?;
                            llvm(self.builder.build_load(self.i64t(), tp, "to"))?.into_int_value()
                        }
                        None => len,
                    };
                    let et = self.lower_ty(&elem)?;
                    pv.ptr = self.gep(et, pv.ptr, &[f])?;
                    pv.meta = Some(llvm(self.builder.build_int_sub(t, f, "sublen"))?);
                    pv.ty = Ty::Slice(Box::new(elem));
                }
            }
        }
        Ok(pv)
    }

    fn load_place(&mut self, pv: &PlaceVal<'ctx>) -> R<BasicValueEnum<'ctx>> {
        if Self::is_unsized(&pv.ty) {
            return unsupported("đọc giá trị không kích thước");
        }
        let lt = self.lower_ty(&pv.ty)?;
        llvm(self.builder.build_load(lt, pv.ptr, "ld"))
    }

    fn operand(&mut self, fx: &mut Fx<'ctx, '_>, o: &Operand) -> R<(BasicValueEnum<'ctx>, Ty)> {
        match o {
            Operand::Copy(p) | Operand::Move(p) => {
                let pv = self.place(fx, p)?;
                if fx.static_alias.contains_key(&p.local.index()) && self.has_interior_mut(&pv.ty) {
                    // V3-10c: sao chép bitwise một static có mutability bên trong (Mutex/Atomic/Cell) không nguyên tử
                    return unsupported(
                        "sao chép giá trị của static có mutability bên trong (Atomic/Mutex/Cell)",
                    );
                }
                let v = self.load_place(&pv)?;
                Ok((v, pv.ty))
            }
            Operand::Const(c) => self.constant(fx, c),
        }
    }

    fn const_int(&self, it: IntType<'ctx>, bits: u128) -> IntValue<'ctx> {
        let lo = bits as u64;
        let hi = (bits >> 64) as u64;
        if it.get_bit_width() <= 64 {
            it.const_int(lo, false)
        } else {
            it.const_int_arbitrary_precision(&[lo, hi])
        }
    }

    fn string_global(&mut self, s: &str) -> GlobalValue<'ctx> {
        if let Some(g) = self.strings.get(s) {
            return *g;
        }
        let init = self.ctx.const_string(s.as_bytes(), false);
        let g = self.module.add_global(
            init.get_type(),
            None,
            &format!("str.{}", self.strings.len()),
        );
        g.set_initializer(&init);
        g.set_constant(true);
        g.set_unnamed_addr(true);
        self.strings.insert(s.to_string(), g);
        g
    }

    /// Hằng vô hướng `Int`/`Bool`/`Char` ⇒ giá trị LLVM + kiểu Grit (MỘT nguồn mã hoá cho `constant` và `const_array_init`; không cần `Fx`/builder).
    fn scalar_const(&self, c: &Const) -> Option<(BasicValueEnum<'ctx>, Ty)> {
        Some(match c {
            Const::Int { bits, ty } => (
                self.const_int(self.int_type(*ty), *bits).into(),
                Ty::Int(*ty),
            ),
            Const::Bool(b) => (
                self.ctx.bool_type().const_int(u64::from(*b), false).into(),
                Ty::Bool,
            ),
            Const::Char(ch) => (
                self.ctx.i32_type().const_int(u64::from(*ch), false).into(),
                Ty::Char,
            ),
            // mọi hằng khác KHÔNG phải vô hướng nguyên ⇒ không khớp (liệt kê tường minh: thêm biến thể `Const` mới ⇒ lỗi biên dịch, không rơi lặng lẽ)
            Const::Float { .. }
            | Const::Str(_)
            | Const::Unit
            | Const::FnItem { .. }
            | Const::Item { .. } => return None,
        })
    }

    /// V4-38e (ADR §25.2): thân của `■` kiểu `w > 1 024` không Secret (`direct_static`) có hình ĐÚNG MỘT khối `_0 = Aggregate(Array, ops); Return`
    /// (một local, một lệnh, không `Assert`/`Call`), mọi `ops[i]` là `Int`/`Bool`/`Char` cùng kiểu phần tử, đủ `n` phần tử ⇒ mảng hằng LLVM.
    /// Không khớp ⇒ `None` (đường V4-38c cũ: hàm init + ghi thẳng).
    fn const_array_init(&mut self, body: &Body) -> R<Option<BasicValueEnum<'ctx>>> {
        if !self.direct_static(body)? {
            return Ok(None);
        }
        let Ty::Array(elem, n) = body.return_ty().clone() else {
            return Ok(None);
        };
        let [bd] = body.blocks.as_slice() else {
            return Ok(None);
        };
        if body.locals.len() != 1
            || bd.statements.len() != 1
            || !matches!(
                bd.terminator.as_ref().map(|t| &t.kind),
                Some(TerminatorKind::Return)
            )
        {
            return Ok(None);
        }
        let StatementKind::Assign(p, Rvalue::Aggregate(AggregateKind::Array(ety), ops)) =
            &bd.statements[0].kind
        else {
            return Ok(None);
        };
        if p.local.index() != 0
            || !p.projection.is_empty()
            || *ety != *elem
            || ops.len() as u64 != n
        {
            return Ok(None);
        }
        if matches!(*elem, Ty::Float(gt_types::FloatTy::F64)) {
            // V4-38f (G12(b), ADR §27.1(1)): `[f64; N]` toàn hằng HỮU HẠN ⇒ `[N x i64]` chứa ảnh bit `f64::to_bits` (bộ khởi tạo vẫn là số nguyên thuần cho Guard G12);
            // giá trị lấy bằng CHÍNH `f64_lit` của `constant`; NaN/±inf hoặc phần tử không phải `Const::Float` f64 ⇒ đường V4-38c cũ.
            let i64t = self.i64t();
            let mut bits: Vec<IntValue<'ctx>> = Vec::with_capacity(ops.len());
            for op in ops {
                let Operand::Const(Const::Float {
                    text,
                    ty: gt_types::FloatTy::F64,
                }) = op
                else {
                    return Ok(None);
                };
                let Some(x) = f64_lit(text) else {
                    return Ok(None);
                };
                if !x.is_finite() {
                    return Ok(None);
                }
                bits.push(i64t.const_int(x.to_bits(), false));
            }
            return Ok(Some(i64t.const_array(&bits).into()));
        }
        let BasicTypeEnum::IntType(et) = self.lower_ty(&elem)? else {
            return Ok(None);
        };
        let mut vals: Vec<IntValue<'ctx>> = Vec::with_capacity(ops.len());
        for op in ops {
            let Operand::Const(c) = op else {
                return Ok(None);
            };
            let Some((BasicValueEnum::IntValue(iv), cty)) = self.scalar_const(c) else {
                return Ok(None);
            };
            if cty != *elem || iv.get_type() != et {
                return Ok(None);
            }
            vals.push(iv);
        }
        Ok(Some(et.const_array(&vals).into()))
    }

    fn constant(&mut self, fx: &mut Fx<'ctx, '_>, c: &Const) -> R<(BasicValueEnum<'ctx>, Ty)> {
        Ok(match c {
            Const::Int { .. } | Const::Bool(_) | Const::Char(_) => match self.scalar_const(c) {
                Some(x) => x,
                None => return internal("hằng vô hướng không hạ được"),
            },
            Const::Unit => (self.unit_type().const_zero(), Ty::unit()),
            Const::Str(s) => {
                let g = self.string_global(s);
                let fat = self.fat_type().get_undef();
                let fat =
                    llvm(
                        self.builder
                            .build_insert_value(fat, g.as_pointer_value(), 0, "s0"),
                    )?;
                let len = self.i64t().const_int(s.len() as u64, false);
                let fat = llvm(self.builder.build_insert_value(fat, len, 1, "s1"))?;
                (fat.as_basic_value_enum(), Ty::Ref(false, Box::new(Ty::Str)))
            }
            Const::FnItem { node, generics, ty } => {
                let args: Vec<Ty> = generics.iter().map(|g| Self::sub(fx, g)).collect();
                if !self.has_body(*node) {
                    return unsupported("giá trị hàm không có thân MIR (hàm của lang/runtime)");
                }
                let f = self.get_fn(&Inst { node: *node, args })?;
                (
                    f.as_global_value().as_pointer_value().into(),
                    Self::sub(fx, ty),
                )
            }
            Const::Item { node, ty } => {
                let ty = Self::sub(fx, ty);
                let body = self.body_of(*node)?;
                match body.kind {
                    BodyKind::Const => {
                        // V4-38d D2: `□` lớn không-Secret trả gián tiếp (`big_source`); tới đây ở vị trí KHÔNG phải chỗ→chỗ/đối số/phần tử ⇒ không hỗ trợ (exit 3 tường minh)
                        if self.indirect(&ty)?.is_some() {
                            return unsupported(
                                "`□` lớn (> 1 024 ô) ở vị trí giá trị khác chỗ→chỗ/đối số/phần tử (V4-38d)",
                            );
                        }
                        let f = self.get_fn(&Inst {
                            node: *node,
                            args: Vec::new(),
                        })?;
                        let c = llvm(self.builder.build_call(f, &[], "const"))?;
                        let Some(v) = c.try_as_basic_value().basic() else {
                            return internal("const không trả giá trị");
                        };
                        (v, ty)
                    }
                    BodyKind::Static => {
                        // dùng giá trị của static không qua bí danh: CHỈ cho kiểu không có mutability bên trong (đọc một bản sao)
                        if self.has_interior_mut(&ty) {
                            return unsupported(
                                "sao chép giá trị của static có mutability bên trong (Atomic/Mutex/Cell)",
                            );
                        }
                        let g = self.static_global(*node)?;
                        self.note_static_ref(*node);
                        let lt = self.lower_ty(&ty)?;
                        let v = llvm(self.builder.build_load(lt, g.as_pointer_value(), "sld"))?;
                        (v, ty)
                    }
                    _ => return internal("Const::Item không phải const/static"),
                }
            }
            Const::Float { text, ty } => {
                if !matches!(ty, gt_types::FloatTy::F64) {
                    return unsupported("f32");
                }
                // `str::parse::<f64>` của Rust làm tròn ĐÚNG về gần nhất; `const_float` nhận đúng giá trị f64 đó (không cần `unsafe`)
                let Some(x) = f64_lit(text) else {
                    return internal(format!("literal số thực lạ `{text}`"));
                };
                (self.ctx.f64_type().const_float(x).into(), Ty::Float(*ty))
            }
        })
    }

    fn has_interior_mut(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Adt(d, args) => {
                let Some(adt) = self.t.db.adts.get(d) else {
                    return true;
                };
                if adt.lang.is_some_and(Lang::interior_mutable) {
                    return true;
                }
                let nvars = match &adt.kind {
                    AdtKind::Struct(_) => 1,
                    AdtKind::Enum(vs) => vs.len(),
                };
                (0..nvars).any(|v| {
                    self.variant_fields(*d, args, v as u32)
                        .is_ok_and(|fs| fs.iter().any(|t| self.has_interior_mut(t)))
                })
            }
            Ty::Tuple(v) => v.iter().any(|t| self.has_interior_mut(t)),
            Ty::Array(t, _) | Ty::Slice(t) => self.has_interior_mut(t),
            Ty::Param(_) | Ty::Infer(_) | Ty::Err => true,
            _ => false,
        }
    }

    // ---------------------------------------------------------------- câu lệnh

    fn assign(&mut self, fx: &mut Fx<'ctx, '_>, dest: &Place, rv: &Rvalue) -> R<()> {
        // V4-38c: `_0` của hàm khởi tạo ghi-thẳng là bí danh của global nhưng PHẢI được ghi (không phải "sao chép static")
        let init_ret = fx.static_init && dest.local.index() == 0;
        if dest.projection.is_empty()
            && fx.static_alias.contains_key(&dest.local.index())
            && !init_ret
        {
            // bí danh: KHÔNG sao chép static
            return Ok(());
        }
        // V4-38c (ADR §23.5(2)): `dest ← src` chỗ→chỗ của kiểu `w > 1 024` ⇒ `llvm.memmove`, không qua giá trị SSA. Quyết định CHỈ theo kiểu (không phát lệnh nào trước khi
        // chắc chắn dùng đường mới) nên chương trình đang được nhận có IR không đổi.
        if let Rvalue::Use(o) = rv
            && self.big_use(fx, dest, o)?
        {
            return Ok(());
        }
        match rv {
            Rvalue::Aggregate(kind, ops) => {
                let dp = self.place(fx, dest)?;
                return self.aggregate(fx, dest, dp.ptr, &dp.ty, kind, ops);
            }
            Rvalue::Repeat(op, n) => {
                let dp = self.place(fx, dest)?;
                return self.repeat(fx, dp.ptr, &dp.ty, op, *n);
            }
            _ => {}
        }
        let v = self.rvalue(fx, rv)?;
        let dp = self.place(fx, dest)?;
        llvm(self.builder.build_store(dp.ptr, v))?;
        Ok(())
    }

    fn aggregate(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        dest: &Place,
        dp: PointerValue<'ctx>,
        dty: &Ty,
        kind: &AggregateKind,
        ops: &[Operand],
    ) -> R<()> {
        let ct = self.lower_ty(dty)?;
        // V3-11: đọc HẾT toán hạng trước khi ghi bất kỳ trường nào của đích (đích có thể là nguồn: `p ← (p.1, p.0)`)
        // V4-38c (ADR §23.5(3)): toán hạng `w > 1 024` được `memmove` vào một `alloca` TẠM (khối đầu) ở vòng đọc này, rồi mới `memmove` từ tạm vào đích ở vòng ghi
        let mut vals = Vec::with_capacity(ops.len());
        for op in ops {
            if let Some(src) = self.big_source(fx, op)? {
                if src.fresh {
                    vals.push(AggVal::Big(src.ptr, src.lt));
                } else if self.t.db.contains_secret(&src.ty) {
                    // FB-SEC-2 (vế xoá B6): `agg.tmp` không có trong MIR nên không điểm xoá nào phủ nó. Nguồn và đích là hai local khác nhau, không qua `Deref`
                    // ⇒ rời nhau: chép thẳng nguồn → đích ở vòng ghi. Không chứng minh được thì từ chối, không để lại bản sao chưa xoá.
                    if !Self::disjoint_locals(dest, op) {
                        return unsupported(
                            "dựng giá trị từ phần tử lớn (> 1 024 ô) chứa Secret mà đích có thể chồng lên nguồn",
                        );
                    }
                    vals.push(AggVal::Big(src.ptr, src.lt));
                } else {
                    let tmp = self.entry_alloca(fx, src.lt, "agg.tmp")?;
                    self.memmove(tmp, src.ptr, src.lt)?;
                    vals.push(AggVal::Big(tmp, src.lt));
                }
            } else {
                vals.push(AggVal::Scalar(self.operand(fx, op)?.0));
            }
        }
        // (con trỏ gốc của các trường, kiểu struct chứa chúng)
        let (base, st): (PointerValue<'ctx>, Option<StructType<'ctx>>) = match kind {
            AggregateKind::Tuple => (dp, Some(ct.into_struct_type())),
            AggregateKind::Array(_) => (dp, None),
            AggregateKind::Adt(def, var, args) => {
                let args: Vec<Ty> = args.iter().map(|a| Self::sub(fx, a)).collect();
                let Some(adt) = self.t.db.adts.get(def) else {
                    return internal("ADT không có trong db");
                };
                match &adt.kind {
                    AdtKind::Struct(_) => (dp, Some(ct.into_struct_type())),
                    AdtKind::Enum(_) => {
                        let et = ct.into_struct_type();
                        let tag = llvm(self.builder.build_struct_gep(et, dp, 0, "tag"))?;
                        llvm(
                            self.builder
                                .build_store(tag, self.i64t().const_int(u64::from(*var), false)),
                        )?;
                        let pay = llvm(self.builder.build_struct_gep(et, dp, 1, "pay"))?;
                        (pay, Some(self.variant_struct(*def, &args, *var)?))
                    }
                }
            }
        };
        for (i, v) in vals.into_iter().enumerate() {
            let slot = match (kind, st) {
                (AggregateKind::Array(_), _) => {
                    let ix = self.i64t().const_int(i as u64, false);
                    self.gep(ct, base, &[self.i64t().const_zero(), ix])?
                }
                (_, Some(st)) => llvm(self.builder.build_struct_gep(
                    st,
                    base,
                    u32::try_from(i).unwrap_or(u32::MAX),
                    "agg",
                ))?,
                _ => return internal("Aggregate trên kiểu không khớp"),
            };
            match v {
                AggVal::Scalar(v) => {
                    llvm(self.builder.build_store(slot, v))?;
                }
                AggVal::Big(tmp, lt) => self.memmove(slot, tmp, lt)?,
            }
        }
        Ok(())
    }

    /// Toán hạng là chỗ của một local KHÁC local đích, và cả hai không đi qua `Deref` ⇒ hai vùng nhớ rời nhau.
    fn disjoint_locals(dest: &Place, op: &Operand) -> bool {
        let (Operand::Copy(p) | Operand::Move(p)) = op else {
            return false;
        };
        let direct = |p: &Place| !p.projection.iter().any(|e| matches!(e, PlaceElem::Deref));
        p.local != dest.local && direct(p) && direct(dest)
    }

    /// V4-38c: kiểu LLVM `lt` có trọng số ô > `MAX_SSA_AGGREGATE_WEIGHT` (cùng hàm `weight` với bộ quét `ssa_agg`; tràn `u64` ⇒ coi là lớn).
    fn is_big_lt(&self, lt: BasicTypeEnum<'ctx>) -> bool {
        crate::ssa_agg::weight(lt, &mut self.llvm_weight_memo.borrow_mut())
            .is_none_or(|w| w > gt_layout::MAX_SSA_AGGREGATE_WEIGHT)
    }

    /// V4-38c: kiểu Grit đã cụ thể có hạ thành kiểu LLVM `w > 1 024` không (hạ kiểu KHÔNG phát lệnh). Kiểu không kích thước ⇒ `false`.
    fn big_lt_of(&self, ty: &Ty) -> R<Option<BasicTypeEnum<'ctx>>> {
        if Self::is_unsized(ty) {
            return Ok(None);
        }
        let lt = self.lower_ty(ty)?;
        Ok(self.is_big_lt(lt).then_some(lt))
    }

    /// V4-38c (G11): `llvm.memmove(dst, src, size_of lt)`. Căn lề 1 (bảo thủ: không khẳng định gì về căn lề của chỗ); `memmove` cho phép chồng lấn
    /// (V3-11 `p ← (p.1, p.0)`, tự gán `z ← z`) nên không cần chứng minh nguồn/đích rời nhau. Chép đúng `size_of` byte — cùng tập byte `load`/`store` kiểu đó đã chép.
    fn memmove(
        &self,
        dst: PointerValue<'ctx>,
        src: PointerValue<'ctx>,
        lt: BasicTypeEnum<'ctx>,
    ) -> R<()> {
        let size = self.i64t().const_int(self.td.get_abi_size(&lt), false);
        llvm(self.builder.build_memmove(dst, 1, src, 1, size))?;
        Ok(())
    }

    /// V4-38c: toán hạng là chỗ (Copy/Move) có kiểu `w > 1 024` ⇒ `(con trỏ nguồn, kiểu LLVM)`, ngược lại `None` (không phát lệnh nào).
    fn big_operand(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        op: &Operand,
    ) -> R<Option<(PointerValue<'ctx>, BasicTypeEnum<'ctx>)>> {
        let (Operand::Copy(p) | Operand::Move(p)) = op else {
            return Ok(None);
        };
        let Some(pty) = gt_mir::types::place_ty(fx.body, p) else {
            return Ok(None);
        };
        let Some(lt) = self.big_lt_of(&Self::sub(fx, &pty))? else {
            return Ok(None);
        };
        let pv = self.place(fx, p)?;
        if fx.static_alias.contains_key(&p.local.index()) && self.has_interior_mut(&pv.ty) {
            // V3-10c: như `operand()`
            return unsupported(
                "sao chép giá trị của static có mutability bên trong (Atomic/Mutex/Cell)",
            );
        }
        Ok(Some((pv.ptr, lt)))
    }

    /// V4-38d: nguồn LỚN của một toán hạng (`w > 1 024`): (1) chỗ (Copy/Move); (2) giá trị của một `■`; (3) giá trị của một `□` KHÔNG chứa `Secret` — hàm const được GỌI vào một
    /// `alloca` TẠM MỚI qua quy ước trả gián tiếp (mỗi lần dùng một lần gọi: ngữ nghĩa "tính lại mỗi lần dùng" giữ nguyên; `fresh`). Còn lại `None` (không phát lệnh nào).
    fn big_source(&mut self, fx: &mut Fx<'ctx, '_>, op: &Operand) -> R<Option<BigSrc<'ctx>>> {
        match op {
            Operand::Copy(p) | Operand::Move(p) => {
                let Some(pty) = gt_mir::types::place_ty(fx.body, p) else {
                    return Ok(None);
                };
                let ty = Self::sub(fx, &pty);
                Ok(self.big_operand(fx, op)?.map(|(ptr, lt)| BigSrc {
                    ptr,
                    lt,
                    ty,
                    fresh: false,
                }))
            }
            Operand::Const(Const::Item { node, ty }) => {
                let ty = Self::sub(fx, ty);
                let kind = self.body_of(*node)?.kind;
                if kind == BodyKind::Static {
                    let Some(lt) = self.big_lt_of(&ty)? else {
                        return Ok(None);
                    };
                    if self.has_interior_mut(&ty) {
                        return unsupported(
                            "sao chép giá trị của static có mutability bên trong (Atomic/Mutex/Cell)",
                        );
                    }
                    let g = self.static_global(*node)?;
                    self.note_static_ref(*node);
                    Ok(Some(BigSrc {
                        ptr: g.as_pointer_value(),
                        lt,
                        ty,
                        fresh: false,
                    }))
                } else if kind == BodyKind::Const {
                    let Some(lt) = self.indirect(&ty)? else {
                        return Ok(None);
                    };
                    let f = self.get_fn(&Inst {
                        node: *node,
                        args: Vec::new(),
                    })?;
                    let tmp = self.entry_alloca(fx, lt, "const.tmp")?;
                    llvm(self.builder.build_call(f, &[tmp.into()], ""))?;
                    Ok(Some(BigSrc {
                        ptr: tmp,
                        lt,
                        ty,
                        fresh: true,
                    }))
                } else {
                    Ok(None)
                }
            }
            Operand::Const(_) => Ok(None),
        }
    }

    /// V4-38c: `dest ← Use(o)` với kiểu `w > 1 024`: `o` là chỗ (Copy/Move) HOẶC giá trị của một `■` (khởi tạo static từ static khác) ⇒ `memmove` và trả `true`;
    /// kiểu nhỏ / toán hạng khác ⇒ `false` (đường cũ, không phát lệnh). `□` lớn KHÔNG vào đây (mỗi lần dùng là một lần trả giá trị: V4-38d).
    fn big_use(&mut self, fx: &mut Fx<'ctx, '_>, dest: &Place, o: &Operand) -> R<bool> {
        match o {
            Operand::Copy(_) | Operand::Move(_) => {
                let Some(dty) = gt_mir::types::place_ty(fx.body, dest) else {
                    return Ok(false);
                };
                let Some(lt) = self.big_lt_of(&Self::sub(fx, &dty))? else {
                    return Ok(false);
                };
                let Some((sp, _)) = self.big_operand(fx, o)? else {
                    return internal("V4-38c: toán hạng lớn không phải chỗ");
                };
                let dp = self.place(fx, dest)?;
                self.memmove(dp.ptr, sp, lt)?;
                Ok(true)
            }
            Operand::Const(Const::Item { .. }) => {
                // `■` lớn (V4-38c) hoặc `□` lớn không-Secret (V4-38d D2: gọi hàm const vào tạm rồi `memmove` — KHÔNG biến `□` thành global)
                let Some(src) = self.big_source(fx, o)? else {
                    return Ok(false);
                };
                let dp = self.place(fx, dest)?;
                self.memmove(dp.ptr, src.ptr, src.lt)?;
                Ok(true)
            }
            Operand::Const(_) => Ok(false),
        }
    }

    /// V4-38c (ADR §23.5(4)): `■` có kiểu `w > 1 024` và KHÔNG chứa `Secret` ⇒ hàm khởi tạo ghi thẳng vào global. Static chứa `Secret` GIỮ đường cũ (vẫn exit 3 qua
    /// bộ quét): nếu `_0` là bí danh của global thì nhánh xoá `_0` ở `Return` sẽ xoá CHÍNH static (B6).
    fn direct_static(&self, body: &Body) -> R<bool> {
        if body.kind != BodyKind::Static {
            return Ok(false);
        }
        let ty = body.return_ty();
        Ok(self.big_lt_of(ty)?.is_some() && !self.t.db.contains_secret(ty))
    }

    fn repeat(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        dp: PointerValue<'ctx>,
        dty: &Ty,
        op: &Operand,
        n: u64,
    ) -> R<()> {
        let at = self.lower_ty(dty)?;
        // V4-38d D1 (ADR §26.4): phần tử `w > 1 024` KHÔNG chứa `Secret` ⇒ `memmove` MỘT lần vào `alloca` TẠM trước vòng (đích có thể chứa nguồn: `a ← [a[1]; 2]`), rồi trong
        // vòng `memmove(slot_i ← tạm)`; không có giá trị SSA lớn. Kiểu chứa `Secret` (vế xoá B6) và kiểu nhỏ giữ đường cũ (kiểu lớn chứa Secret ⇒ bộ quét exit 3).
        let big_src = match dty {
            Ty::Array(et, _) if !self.t.db.contains_secret(et) => self.big_source(fx, op)?,
            _ => None,
        };
        let (v, tmp) = match big_src {
            Some(src) if src.fresh => (None, Some((src.ptr, src.lt))),
            Some(src) => {
                let tmp = self.entry_alloca(fx, src.lt, "rep.tmp")?;
                self.memmove(tmp, src.ptr, src.lt)?;
                (None, Some((tmp, src.lt)))
            }
            None => (Some(self.operand(fx, op)?.0), None),
        };
        let i64t = self.i64t();
        let counter = self.entry_alloca(fx, i64t.into(), "rep.i")?;
        llvm(self.builder.build_store(counter, i64t.const_zero()))?;
        let cond = self.ctx.append_basic_block(fx.f, "rep.cond");
        let body = self.ctx.append_basic_block(fx.f, "rep.body");
        let end = self.ctx.append_basic_block(fx.f, "rep.end");
        llvm(self.builder.build_unconditional_branch(cond))?;
        self.builder.position_at_end(cond);
        let i = llvm(self.builder.build_load(i64t, counter, "i"))?.into_int_value();
        let lt = llvm(self.builder.build_int_compare(
            IntPredicate::ULT,
            i,
            i64t.const_int(n, false),
            "lt",
        ))?;
        llvm(self.builder.build_conditional_branch(lt, body, end))?;
        self.builder.position_at_end(body);
        let slot = self.gep(at, dp, &[i64t.const_zero(), i])?;
        match (v, tmp) {
            (Some(v), _) => {
                llvm(self.builder.build_store(slot, v))?;
            }
            (None, Some((tmp, lt))) => self.memmove(slot, tmp, lt)?,
            (None, None) => return internal("repeat: không có giá trị phần tử"),
        }
        let next = llvm(
            self.builder
                .build_int_add(i, i64t.const_int(1, false), "next"),
        )?;
        llvm(self.builder.build_store(counter, next))?;
        llvm(self.builder.build_unconditional_branch(cond))?;
        self.builder.position_at_end(end);
        Ok(())
    }

    fn rvalue(&mut self, fx: &mut Fx<'ctx, '_>, rv: &Rvalue) -> R<BasicValueEnum<'ctx>> {
        match rv {
            Rvalue::Use(o) => Ok(self.operand(fx, o)?.0),
            Rvalue::Ref(_, _, p) => {
                let pv = self.place(fx, p)?;
                if Self::is_unsized(&pv.ty) {
                    let Some(len) = pv.meta else {
                        return internal("mượn chỗ không kích thước mà không có độ dài");
                    };
                    let fat = self.fat_type().get_undef();
                    let fat = llvm(self.builder.build_insert_value(fat, pv.ptr, 0, "f0"))?;
                    let fat = llvm(self.builder.build_insert_value(fat, len, 1, "f1"))?;
                    Ok(fat.as_basic_value_enum())
                } else {
                    Ok(pv.ptr.into())
                }
            }
            Rvalue::Len(p) => {
                let pv = self.place(fx, p)?;
                match pv.ty {
                    Ty::Array(_, n) => Ok(self.i64t().const_int(n, false).into()),
                    Ty::Slice(_) | Ty::Str => match pv.meta {
                        Some(m) => Ok(m.into()),
                        None => internal("slice không có độ dài"),
                    },
                    other => unsupported(format!("Len của {other:?}")),
                }
            }
            Rvalue::Cast(o, to) => {
                let (v, from) = self.operand(fx, o)?;
                let to = Self::sub(fx, to);
                self.cast(v, &from, &to)
            }
            Rvalue::CastFits(o, to) => {
                let (v, from) = self.operand(fx, o)?;
                let to = Self::sub(fx, to);
                self.cast_fits(v, &from, &to)
            }
            Rvalue::UnaryOp(op, o) => {
                let (v, ty) = self.operand(fx, o)?;
                if let (UnOp::Neg, Ty::Float(_), BasicValueEnum::FloatValue(fv)) = (op, &ty, v) {
                    return Ok(llvm(self.builder.build_float_neg(fv, "fneg"))?.into());
                }
                let iv = v.into_int_value();
                match (op, &ty) {
                    (UnOp::Not, Ty::Bool) => Ok(llvm(self.builder.build_not(iv, "not"))?.into()),
                    (UnOp::Neg, Ty::Int(_)) => {
                        Ok(llvm(self.builder.build_int_neg(iv, "neg"))?.into())
                    }
                    _ => unsupported(format!("phép một ngôi {op:?} trên {ty:?}")),
                }
            }
            Rvalue::BinaryOp(op, a, b) => {
                let (x, ty) = self.operand(fx, a)?;
                let (y, _) = self.operand(fx, b)?;
                self.binop(fx, *op, x, y, &ty)
            }
            Rvalue::CheckedBinaryOp(op, a, b) => {
                let (x, ty) = self.operand(fx, a)?;
                let (y, _) = self.operand(fx, b)?;
                self.checked(*op, x, y, &ty)
            }
            Rvalue::Discriminant(p) => {
                let pv = self.place(fx, p)?;
                let et = self.lower_ty(&pv.ty)?.into_struct_type();
                let tag = llvm(self.builder.build_struct_gep(et, pv.ptr, 0, "tag"))?;
                llvm(self.builder.build_load(self.i64t(), tag, "disc"))
            }
            Rvalue::Aggregate(..) | Rvalue::Repeat(..) => {
                internal("Aggregate/Repeat đi đường riêng")
            }
        }
    }

    fn signed_of(ty: &Ty) -> R<bool> {
        match ty {
            Ty::Int(it) => Ok(it.signed()),
            Ty::Bool | Ty::Char => Ok(false),
            other => unsupported(format!("phép số học trên {other:?}")),
        }
    }

    fn binop(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        op: BinOp,
        x: BasicValueEnum<'ctx>,
        y: BasicValueEnum<'ctx>,
        ty: &Ty,
    ) -> R<BasicValueEnum<'ctx>> {
        if let (BasicValueEnum::FloatValue(a), BasicValueEnum::FloatValue(b)) = (x, y) {
            // IEEE-754 thuần: KHÔNG cờ fast-math (IR Guard cấm), không có Assert tràn/chia 0 cho số thực
            let r: BasicValueEnum<'ctx> = match op {
                BinOp::Add => llvm(self.builder.build_float_add(a, b, "fadd"))?.into(),
                BinOp::Sub => llvm(self.builder.build_float_sub(a, b, "fsub"))?.into(),
                BinOp::Mul => llvm(self.builder.build_float_mul(a, b, "fmul"))?.into(),
                BinOp::Div => llvm(self.builder.build_float_div(a, b, "fdiv"))?.into(),
                BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne => {
                    let pred = match op {
                        BinOp::Lt => inkwell::FloatPredicate::OLT,
                        BinOp::Le => inkwell::FloatPredicate::OLE,
                        BinOp::Gt => inkwell::FloatPredicate::OGT,
                        BinOp::Ge => inkwell::FloatPredicate::OGE,
                        BinOp::Eq => inkwell::FloatPredicate::OEQ,
                        _ => inkwell::FloatPredicate::UNE,
                    };
                    llvm(self.builder.build_float_compare(pred, a, b, "fcmp"))?.into()
                }
                other => return unsupported(format!("phép {other:?} trên số thực")),
            };
            return Ok(r);
        }
        // `&str == &str` / `!=` (FB-C13): độ dài + từng byte, ở runtime (`gritrt_bytes_eq`, thuần, chỉ đọc)
        if let (BasicValueEnum::StructValue(_), BasicValueEnum::StructValue(_)) = (x, y)
            && matches!(op, BinOp::Eq | BinOp::Ne)
            && matches!(ty, Ty::Ref(false, inner) if matches!(**inner, Ty::Str))
        {
            let (ap, an) = self.split_fat(x)?;
            let (bp, bn) = self.split_fat(y)?;
            let i32t = self.ctx.i32_type();
            let ft = i32t.fn_type(
                &[
                    self.ptr_type().into(),
                    self.i64t().into(),
                    self.ptr_type().into(),
                    self.i64t().into(),
                ],
                false,
            );
            let f = self.rt_fn("gritrt_bytes_eq", ft);
            let r = self
                .call_basic(f, &[ap.into(), an.into(), bp.into(), bn.into()])?
                .into_int_value();
            let pred = if op == BinOp::Eq {
                IntPredicate::NE
            } else {
                IntPredicate::EQ
            };
            let c = llvm(
                self.builder
                    .build_int_compare(pred, r, i32t.const_zero(), "seq"),
            )?;
            return Ok(c.into());
        }
        let (BasicValueEnum::IntValue(a), BasicValueEnum::IntValue(b)) = (x, y) else {
            return unsupported(format!("phép hai ngôi {op:?} trên {ty:?}"));
        };
        let signed = Self::signed_of(ty)?;
        let v: IntValue<'ctx> = match op {
            BinOp::Add | BinOp::AddWrap => llvm(self.builder.build_int_add(a, b, "add"))?,
            BinOp::Sub | BinOp::SubWrap => llvm(self.builder.build_int_sub(a, b, "sub"))?,
            // 128 bit (Kiểm kê GĐ1, Q-A7): x86-64 hạ `mul i128` TẠI CHỖ (không gọi `__multi3`; đo LLVM 18/20, triple Linux và
            // windows-msvc). Bộ liên kết từ chối ký hiệu thiếu ⇒ nếu một đích khác cần thư viện thì `build` ĐỎ, không chạy sai.
            BinOp::Mul | BinOp::MulWrap => llvm(self.builder.build_int_mul(a, b, "mul"))?,
            BinOp::Div | BinOp::Rem => {
                let bits = a.get_type().get_bit_width();
                // LLVM: chia 0 và MIN / -1 là UB ⇒ chặn tại chỗ như MỘT LỚP PHÒNG THỦ, dù MIR đã có Assert (D3).
                let zero = a.get_type().const_zero();
                let nz = llvm(
                    self.builder
                        .build_int_compare(IntPredicate::NE, b, zero, "nz"),
                )?;
                self.guard(
                    fx,
                    nz,
                    if op == BinOp::Rem {
                        abort_kind::REM_ZERO
                    } else {
                        abort_kind::DIV_ZERO
                    },
                )?;
                if signed {
                    let min = if bits > 64 {
                        // 128 bit: 2^127 = {thấp: 0, cao: 1 << 63}
                        a.get_type()
                            .const_int_arbitrary_precision(&[0, 1u64 << (bits - 65)])
                    } else {
                        a.get_type().const_int(1u64 << (bits - 1), false)
                    };
                    let minus1 = a.get_type().const_all_ones();
                    let is_min =
                        llvm(
                            self.builder
                                .build_int_compare(IntPredicate::EQ, a, min, "ismin"),
                        )?;
                    let is_m1 =
                        llvm(
                            self.builder
                                .build_int_compare(IntPredicate::EQ, b, minus1, "ism1"),
                        )?;
                    let bad = llvm(self.builder.build_and(is_min, is_m1, "bad"))?;
                    let ok = llvm(self.builder.build_not(bad, "okd"))?;
                    self.guard(fx, ok, abort_kind::OVERFLOW)?;
                }
                if bits > 64 {
                    // 128 bit: chia dài INLINE (không `__udivti3`/`__divti3` của compiler-rt: không thêm thành phần liên kết, không thêm hàm định nghĩa
                    // ngoài `!gt.instances` cho Guard).
                    return Ok(self.divrem128(fx, op == BinOp::Rem, signed, a, b)?.into());
                }
                match (op, signed) {
                    (BinOp::Div, true) => llvm(self.builder.build_int_signed_div(a, b, "sdiv"))?,
                    (BinOp::Div, false) => llvm(self.builder.build_int_unsigned_div(a, b, "udiv"))?,
                    (_, true) => llvm(self.builder.build_int_signed_rem(a, b, "srem"))?,
                    (_, false) => llvm(self.builder.build_int_unsigned_rem(a, b, "urem"))?,
                }
            }
            BinOp::AddSat | BinOp::SubSat => {
                let name = format!(
                    "llvm.{}{}.sat",
                    if signed { 's' } else { 'u' },
                    if op == BinOp::AddSat { "add" } else { "sub" }
                );
                self.call_intrinsic(&name, a, b)?.into_int_value()
            }
            // `*|` (Kiểm kê GĐ1, Q-A7): `{s,u}mul.with.overflow` (đã dùng cho phép nhân có kiểm) rồi chọn: tràn ⇒ cận cùng dấu với kết quả
            // TOÁN HỌC (không dấu: MAX; có dấu: dấu(a) ≠ dấu(b) ⇒ MIN, ngược lại MAX); không tràn ⇒ tích. Không thêm lời gọi runtime.
            BinOp::MulSat => {
                let pair = self
                    .call_intrinsic(
                        &format!("llvm.{}mul.with.overflow", if signed { 's' } else { 'u' }),
                        a,
                        b,
                    )?
                    .into_struct_value();
                let prod = llvm(self.builder.build_extract_value(pair, 0, "mp"))?.into_int_value();
                let ovf = llvm(self.builder.build_extract_value(pair, 1, "mo"))?.into_int_value();
                let t = a.get_type();
                let ones = t.const_all_ones();
                let sat = if signed {
                    let max = llvm(self.builder.build_right_shift(
                        ones,
                        t.const_int(1, false),
                        false,
                        "smax",
                    ))?;
                    let min = llvm(self.builder.build_not(max, "smin"))?;
                    let zero = t.const_zero();
                    let an =
                        llvm(
                            self.builder
                                .build_int_compare(IntPredicate::SLT, a, zero, "an"),
                        )?;
                    let bn =
                        llvm(
                            self.builder
                                .build_int_compare(IntPredicate::SLT, b, zero, "bn"),
                        )?;
                    let neg = llvm(self.builder.build_xor(an, bn, "neg"))?;
                    llvm(self.builder.build_select(neg, min, max, "sat"))?.into_int_value()
                } else {
                    ones
                };
                llvm(self.builder.build_select(ovf, sat, prod, "msat"))?.into_int_value()
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let pred = match (op, signed) {
                    (BinOp::Eq, _) => IntPredicate::EQ,
                    (BinOp::Ne, _) => IntPredicate::NE,
                    (BinOp::Lt, true) => IntPredicate::SLT,
                    (BinOp::Lt, false) => IntPredicate::ULT,
                    (BinOp::Le, true) => IntPredicate::SLE,
                    (BinOp::Le, false) => IntPredicate::ULE,
                    (BinOp::Gt, true) => IntPredicate::SGT,
                    (BinOp::Gt, false) => IntPredicate::UGT,
                    (_, true) => IntPredicate::SGE,
                    (_, false) => IntPredicate::UGE,
                };
                llvm(self.builder.build_int_compare(pred, a, b, "cmp"))?
            }
            BinOp::BitAnd => llvm(self.builder.build_and(a, b, "and"))?,
        };
        Ok(v.into())
    }

    /// Chia/lấy dư 128 bit bằng thuật toán dịch-trừ (restoring) 128 vòng, viết thẳng vào hàm hiện tại. Tiền điều kiện (đã chặn ở `binop`):
    /// `b ≠ 0` và không phải `MIN / -1`. Có dấu: chia trên trị tuyệt đối (`MIN` ⇒ 2^127 đúng ở miền không dấu), thương âm nếu hai dấu khác nhau,
    /// dư cùng dấu số bị chia (khớp `i128::wrapping_div/rem` của Rust).
    fn divrem128(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        want_rem: bool,
        signed: bool,
        a: IntValue<'ctx>,
        b: IntValue<'ctx>,
    ) -> R<IntValue<'ctx>> {
        let t = a.get_type();
        let i32t = self.ctx.i32_type();
        let zero = t.const_zero();
        let (ua, ub, a_neg, b_neg) = if signed {
            let an = llvm(
                self.builder
                    .build_int_compare(IntPredicate::SLT, a, zero, "d128.an"),
            )?;
            let bn = llvm(
                self.builder
                    .build_int_compare(IntPredicate::SLT, b, zero, "d128.bn"),
            )?;
            let na = llvm(self.builder.build_int_neg(a, "d128.na"))?;
            let nb = llvm(self.builder.build_int_neg(b, "d128.nb"))?;
            let ua = llvm(self.builder.build_select(an, na, a, "d128.ua"))?.into_int_value();
            let ub = llvm(self.builder.build_select(bn, nb, b, "d128.ub"))?.into_int_value();
            (ua, ub, Some(an), Some(bn))
        } else {
            (a, b, None, None)
        };
        let pre = self
            .builder
            .get_insert_block()
            .ok_or_else(|| CodegenError::Internal("divrem128 không có khối".into()))?;
        let head = self.ctx.append_basic_block(fx.f, "d128.head");
        let body = self.ctx.append_basic_block(fx.f, "d128.body");
        let done = self.ctx.append_basic_block(fx.f, "d128.done");
        llvm(self.builder.build_unconditional_branch(head))?;
        self.builder.position_at_end(head);
        let n = llvm(self.builder.build_phi(i32t, "d128.n"))?;
        let q = llvm(self.builder.build_phi(t, "d128.q"))?;
        let r = llvm(self.builder.build_phi(t, "d128.r"))?;
        let (nv, qv, rv) = (
            n.as_basic_value().into_int_value(),
            q.as_basic_value().into_int_value(),
            r.as_basic_value().into_int_value(),
        );
        let more = llvm(self.builder.build_int_compare(
            IntPredicate::ULT,
            nv,
            i32t.const_int(128, false),
            "d128.more",
        ))?;
        llvm(self.builder.build_conditional_branch(more, body, done))?;
        self.builder.position_at_end(body);
        let sh32 = llvm(
            self.builder
                .build_int_sub(i32t.const_int(127, false), nv, "d128.sh32"),
        )?;
        let sh = llvm(self.builder.build_int_z_extend(sh32, t, "d128.sh"))?;
        let one = t.const_int(1, false);
        let bit = llvm(self.builder.build_and(
            llvm(self.builder.build_right_shift(ua, sh, false, "d128.sr"))?,
            one,
            "d128.bit",
        ))?;
        let carry =
            llvm(
                self.builder
                    .build_right_shift(rv, t.const_int(127, false), false, "d128.carry"),
            )?;
        let r1 = llvm(self.builder.build_or(
            llvm(self.builder.build_left_shift(rv, one, "d128.rs"))?,
            bit,
            "d128.r1",
        ))?;
        let c_set = llvm(
            self.builder
                .build_int_compare(IntPredicate::NE, carry, zero, "d128.cs"),
        )?;
        let r_ge = llvm(
            self.builder
                .build_int_compare(IntPredicate::UGE, r1, ub, "d128.ge"),
        )?;
        let ge = llvm(self.builder.build_or(c_set, r_ge, "d128.sub"))?;
        let r_sub = llvm(self.builder.build_int_sub(r1, ub, "d128.rsub"))?;
        let r2 = llvm(self.builder.build_select(ge, r_sub, r1, "d128.r2"))?.into_int_value();
        let ge_i = llvm(self.builder.build_int_z_extend(ge, t, "d128.gei"))?;
        let q2 = llvm(self.builder.build_or(
            llvm(self.builder.build_left_shift(qv, one, "d128.qs"))?,
            ge_i,
            "d128.q2",
        ))?;
        let n2 = llvm(
            self.builder
                .build_int_add(nv, i32t.const_int(1, false), "d128.n2"),
        )?;
        let body_end = self
            .builder
            .get_insert_block()
            .ok_or_else(|| CodegenError::Internal("divrem128 mất khối".into()))?;
        llvm(self.builder.build_unconditional_branch(head))?;
        n.add_incoming(&[(&i32t.const_zero(), pre), (&n2, body_end)]);
        q.add_incoming(&[(&zero, pre), (&q2, body_end)]);
        r.add_incoming(&[(&zero, pre), (&r2, body_end)]);
        self.builder.position_at_end(done);
        let mag = if want_rem { rv } else { qv };
        if let (Some(an), Some(bn)) = (a_neg, b_neg) {
            let neg_res = if want_rem {
                an
            } else {
                llvm(self.builder.build_xor(an, bn, "d128.sx"))?
            };
            let nm = llvm(self.builder.build_int_neg(mag, "d128.nm"))?;
            return Ok(
                llvm(self.builder.build_select(neg_res, nm, mag, "d128.res"))?.into_int_value(),
            );
        }
        Ok(mag)
    }

    fn call_intrinsic(
        &self,
        name: &str,
        a: IntValue<'ctx>,
        b: IntValue<'ctx>,
    ) -> R<BasicValueEnum<'ctx>> {
        let Some(intr) = Intrinsic::find(name) else {
            return internal(format!("không có intrinsic {name}"));
        };
        let Some(decl) = intr.get_declaration(&self.module, &[a.get_type().into()]) else {
            return internal(format!("không khai báo được {name}"));
        };
        let call = llvm(self.builder.build_call(decl, &[a.into(), b.into()], "i"))?;
        match call.try_as_basic_value().basic() {
            Some(v) => Ok(v),
            None => internal("intrinsic không trả giá trị"),
        }
    }

    fn checked(
        &mut self,
        op: BinOp,
        x: BasicValueEnum<'ctx>,
        y: BasicValueEnum<'ctx>,
        ty: &Ty,
    ) -> R<BasicValueEnum<'ctx>> {
        let (BasicValueEnum::IntValue(a), BasicValueEnum::IntValue(b)) = (x, y) else {
            return unsupported("phép kiểm tràn trên kiểu không phải số nguyên");
        };
        let signed = Self::signed_of(ty)?;
        let which = match op {
            BinOp::Add => "add",
            BinOp::Sub => "sub",
            // 128 bit: `{s,u}mul.with.overflow.i128` hạ TẠI CHỖ trên x86-64 (không `__muloti4`; đo LLVM 18/20) — Kiểm kê GĐ1, Q-A7
            BinOp::Mul => "mul",
            other => return unsupported(format!("phép kiểm tràn {other:?}")),
        };
        let name = format!(
            "llvm.{}{which}.with.overflow",
            if signed { 's' } else { 'u' }
        );
        self.call_intrinsic(&name, a, b)
    }

    fn int_bits_signed(ty: &Ty) -> Option<(u32, bool)> {
        match ty {
            Ty::Int(it) => Some((it.bits(), it.signed())),
            Ty::Bool => Some((1, false)),
            Ty::Char => Some((32, false)),
            _ => None,
        }
    }

    fn cast(&mut self, v: BasicValueEnum<'ctx>, from: &Ty, to: &Ty) -> R<BasicValueEnum<'ctx>> {
        // ép `&[T; N]` → `&[T]` (unsize): con trỏ béo { ptr, N }
        if let (Ty::Ref(_, a), Ty::Ref(_, b)) = (from, to)
            && let (Ty::Array(ea, n), Ty::Slice(eb)) = (&**a, &**b)
            && ea == eb
        {
            let fat = self.fat_type().get_undef();
            let fat = llvm(
                self.builder
                    .build_insert_value(fat, v.into_pointer_value(), 0, "u0"),
            )?;
            let len = self.i64t().const_int(*n, false);
            let fat = llvm(self.builder.build_insert_value(fat, len, 1, "u1"))?;
            return Ok(fat.as_basic_value_enum());
        }
        // số nguyên → f64: `sitofp`/`uitofp` (chính xác khi |x| ≤ 2^53; ngoài miền MIR đã có Assert CastLossy trước đó)
        if let (Ty::Int(fi), Ty::Float(gt_types::FloatTy::F64)) = (from, to) {
            let iv = v.into_int_value();
            let f64t = self.ctx.f64_type();
            return Ok(if fi.signed() {
                llvm(self.builder.build_signed_int_to_float(iv, f64t, "sitofp"))?.into()
            } else {
                llvm(self.builder.build_unsigned_int_to_float(iv, f64t, "uitofp"))?.into()
            });
        }
        if let (Ty::Float(gt_types::FloatTy::F64), Ty::Float(gt_types::FloatTy::F64)) = (from, to) {
            return Ok(v);
        }
        // `u8 as char`: mọi u8 là một giá trị vô hướng hợp lệ (U+0000…U+00FF) ⇒ nới không dấu lên 32 bit
        if matches!((from, to), (Ty::Int(IntTy::U8), Ty::Char)) {
            return Ok(llvm(self.builder.build_int_z_extend(
                v.into_int_value(),
                self.ctx.i32_type(),
                "u8char",
            ))?
            .into());
        }
        // `u32 → char`: CHỈ M5 sinh (biến đếm của `⟳ c in` trên `char`, luôn là giá trị vô hướng); mã người dùng là E0301. Cùng là i32
        if matches!((from, to), (Ty::Int(IntTy::U32), Ty::Char)) {
            return Ok(v);
        }
        let (Some((fb, fs)), Ty::Int(ti)) = (Self::int_bits_signed(from), to) else {
            return unsupported(format!("ép kiểu {from:?} → {to:?}"));
        };
        let iv = v.into_int_value();
        let tt = self.int_type(*ti);
        let tb = ti.bits();
        let r = if tb < fb {
            llvm(self.builder.build_int_truncate(iv, tt, "trunc"))?
        } else if tb > fb {
            if fs {
                llvm(self.builder.build_int_s_extend(iv, tt, "sext"))?
            } else {
                llvm(self.builder.build_int_z_extend(iv, tt, "zext"))?
            }
        } else {
            iv
        };
        Ok(r.into())
    }

    /// `x as T` không mất thông tin ⇔ sau khi nới cả `x` và `x as T` lên cùng độ rộng (theo dấu của riêng từng giá trị) thì bằng nhau.
    fn cast_fits(
        &mut self,
        v: BasicValueEnum<'ctx>,
        from: &Ty,
        to: &Ty,
    ) -> R<BasicValueEnum<'ctx>> {
        if matches!((from, to), (Ty::Int(IntTy::U8), Ty::Char)) {
            return Ok(self.ctx.bool_type().const_int(1, false).into()); // luôn đủ chỗ
        }
        // số nguyên → f64 CHÍNH XÁC ⇔ |x| ≤ 2^53 (D1): i64/u64/isize/usize cần kiểm; ≤ 32 bit luôn đúng
        if let (Ty::Int(fi), Ty::Float(gt_types::FloatTy::F64)) = (from, to) {
            let iv = v.into_int_value();
            if fi.bits() <= 32 {
                return Ok(self.ctx.bool_type().const_int(1, false).into());
            }
            // FB-V3-22b: hằng cùng kiểu với `x` (i64 HOẶC i128) — trước đây luôn `i64` ⇒ verifier từ chối `add i128 %x, i64 …`
            let i64t = iv.get_type();
            let lim = 1u64 << 53;
            let ok = if fi.signed() {
                // (x + 2^53) <= 2^54 theo so sánh KHÔNG dấu
                let shifted = llvm(self.builder.build_int_add(
                    iv,
                    i64t.const_int(lim, false),
                    "sh",
                ))?;
                llvm(self.builder.build_int_compare(
                    IntPredicate::ULE,
                    shifted,
                    i64t.const_int(lim * 2, false),
                    "fits",
                ))?
            } else {
                llvm(self.builder.build_int_compare(
                    IntPredicate::ULE,
                    iv,
                    i64t.const_int(lim, false),
                    "fits",
                ))?
            };
            return Ok(ok.into());
        }
        let (Some((fb, fs)), Ty::Int(ti)) = (Self::int_bits_signed(from), to) else {
            return unsupported(format!("kiểm ép kiểu {from:?} → {to:?}"));
        };
        if matches!(from, Ty::Bool) {
            return Ok(self.ctx.bool_type().const_int(1, false).into());
        }
        let y = self.cast(v, from, to)?.into_int_value();
        let w = self.iw(fb.max(ti.bits()) + 1);
        let xw = if fs {
            llvm(self.builder.build_int_s_extend(v.into_int_value(), w, "xw"))?
        } else {
            llvm(self.builder.build_int_z_extend(v.into_int_value(), w, "xw"))?
        };
        let yw = if ti.signed() {
            llvm(self.builder.build_int_s_extend(y, w, "yw"))?
        } else {
            llvm(self.builder.build_int_z_extend(y, w, "yw"))?
        };
        Ok(llvm(
            self.builder
                .build_int_compare(IntPredicate::EQ, xw, yw, "fits"),
        )?
        .into())
    }

    // ---------------------------------------------------------------- terminator

    fn terminator(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        k: &TerminatorKind,
        divergent_wipes: &[Place],
    ) -> R<()> {
        match k {
            TerminatorKind::Goto(b) => {
                llvm(
                    self.builder
                        .build_unconditional_branch(fx.blocks[b.index()]),
                )?;
            }
            TerminatorKind::Drop { place, target }
                if fx.static_alias.contains_key(&place.local.index()) =>
            {
                // V3-10a: bí danh của static bất biến — không chạy Drop lên global
                llvm(
                    self.builder
                        .build_unconditional_branch(fx.blocks[target.index()]),
                )?;
            }
            TerminatorKind::Drop { place, target } => {
                // drop glue (ADR-C18): một nguồn sự thật `TypeDb::drop_glue` với thông dịch; không có `drop` người dùng ⇒ chỉ nhảy
                if self.t.db.glue_possible() {
                    let Some(pty) = gt_mir::types::place_ty(fx.body, place) else {
                        return internal(format!("drop: kiểu của {place:?}"));
                    };
                    let ty = Self::sub(fx, &pty);
                    let glue = match self.t.db.drop_glue(&ty) {
                        Ok(g) => g,
                        Err(e) => return internal(format!("drop glue: {e}")),
                    };
                    if !glue.is_nothing() {
                        if !fx.body.drops_elaborated {
                            return internal(format!(
                                "drop glue có `drop` người dùng trên thân chưa elaboration `{}`",
                                fx.body.key
                            ));
                        }
                        let pv = self.place(fx, place)?;
                        self.drop_glue_at(fx, pv.ptr, &ty, &glue)?;
                    }
                }
                llvm(
                    self.builder
                        .build_unconditional_branch(fx.blocks[target.index()]),
                )?;
            }
            TerminatorKind::Return if fx.static_init => {
                // V4-38c: hàm khởi tạo ghi-thẳng: giá trị đã nằm trong global, không `load`/`ret` giá trị (static không chứa Secret ⇒ không có gì để xoá)
                llvm(self.builder.build_return(None))?;
            }
            TerminatorKind::Return if fx.ret_ptr.is_some() => {
                // V4-38d D2: trả `indirect` — kiểu KHÔNG chứa Secret (vị từ `indirect`) nên không có gì để xoá ở `_0`; `memmove` vào đích rồi `ret void`
                let (Some(rp), Some(lt)) = (fx.ret_ptr, self.indirect(&fx.local_tys[0])?) else {
                    return internal("V4-38d: Return gián tiếp thiếu đích/kiểu");
                };
                if self.t.db.contains_secret(&fx.local_tys[0]) {
                    return internal("V4-38d: trả gián tiếp kiểu chứa Secret");
                }
                self.memmove(rp, fx.locals[0], lt)?;
                llvm(self.builder.build_return(None))?;
            }
            TerminatorKind::Return => {
                let lt = self.lower_ty(&fx.local_tys[0])?;
                let v = llvm(self.builder.build_load(lt, fx.locals[0], "ret"))?;
                // ADR-P2-03: `_0` chứa Secret — giá trị đã nạp vào thanh ghi; xoá bản trong ô nhớ trước khi trả về
                let rty = fx.local_tys[0].clone();
                if self.t.db.secret_used && self.t.db.contains_secret(&rty) {
                    self.secret_wipe(fx.locals[0], &rty)?;
                }
                llvm(self.builder.build_return(Some(&v)))?;
            }
            TerminatorKind::Unreachable => {
                let trap = self.trap_block(fx, abort_kind::UNREACHABLE)?;
                llvm(self.builder.build_unconditional_branch(trap))?;
            }
            TerminatorKind::SwitchInt {
                discr,
                targets,
                otherwise,
            } => {
                let (v, _) = self.operand(fx, discr)?;
                let BasicValueEnum::IntValue(iv) = v else {
                    return internal("SwitchInt trên giá trị không phải số nguyên");
                };
                let cases: Vec<(IntValue<'ctx>, BasicBlock<'ctx>)> = targets
                    .iter()
                    .map(|(k, b)| (self.const_int(iv.get_type(), *k), fx.blocks[b.index()]))
                    .collect();
                // `bool` có một ca: phát `br i1` để `early-cse` biết điều kiện đúng hay sai trong từng nhánh (nó không đọc `switch`)
                match cases.as_slice() {
                    [(k, to)] if iv.get_type().get_bit_width() == 1 => {
                        let other = fx.blocks[otherwise.index()];
                        let (yes, no) = if k.is_null() {
                            (other, *to)
                        } else {
                            (*to, other)
                        };
                        llvm(self.builder.build_conditional_branch(iv, yes, no))?;
                    }
                    _ => {
                        llvm(
                            self.builder
                                .build_switch(iv, fx.blocks[otherwise.index()], &cases),
                        )?;
                    }
                }
            }
            TerminatorKind::Assert {
                cond,
                expected,
                kind,
                target,
            } => {
                let (v, _) = self.operand(fx, cond)?;
                let BasicValueEnum::IntValue(iv) = v else {
                    return internal("Assert trên giá trị không phải bool");
                };
                let trap = self.trap_block(fx, Self::assert_kind(kind))?;
                let ok = fx.blocks[target.index()];
                let (t, f) = if *expected { (ok, trap) } else { (trap, ok) };
                llvm(self.builder.build_conditional_branch(iv, t, f))?;
            }
            TerminatorKind::Call {
                callee,
                args,
                dest,
                target,
                ..
            } => self.call(fx, callee, args, dest, *target, divergent_wipes)?,
        }
        Ok(())
    }

    fn assert_kind(k: &AssertKind) -> u64 {
        match k {
            AssertKind::Overflow(..) => abort_kind::OVERFLOW,
            AssertKind::OverflowNeg(_) => abort_kind::OVERFLOW_NEG,
            AssertKind::DivisionByZero(_) => abort_kind::DIV_ZERO,
            AssertKind::RemainderByZero(_) => abort_kind::REM_ZERO,
            AssertKind::IndexOutOfBounds { .. } => abort_kind::BOUNDS,
            AssertKind::SliceRange { .. } => abort_kind::SLICE_RANGE,
            AssertKind::CastLossy { .. } => abort_kind::CAST_LOSSY,
            AssertKind::Precondition => abort_kind::PRECONDITION,
            AssertKind::Postcondition => abort_kind::POSTCONDITION,
            AssertKind::Invariant => abort_kind::INVARIANT,
            AssertKind::Fuel => abort_kind::FUEL,
        }
    }

    fn intr_of(key: &str) -> Option<Intr> {
        let m = key.rsplit("::").next().unwrap_or("");
        if key.ends_with("core::abort") {
            return Some(Intr::Abort);
        }
        if key == "$prelude::[T0]::len" {
            return Some(Intr::SliceLen);
        }
        if key == "$prelude::spawn" {
            return Some(Intr::Spawn);
        }
        // `Host::fs()` là nguồn gốc như `root_fs()` (D29; LANGUAGE_REFERENCE): cùng giá trị zero (Kiểm kê GĐ1 2026-11-30)
        if key.starts_with("$prelude::root_") || key == "$prelude::Host::fs" {
            return Some(Intr::RootCap);
        }
        if let Some(m) = key.strip_prefix("$prelude::Text::") {
            return match m {
                "new" => Some(Intr::TextNew),
                "push_str" => Some(Intr::TextPushStr),
                "push_char" => Some(Intr::TextPushChar),
                "push_utf8" => Some(Intr::TextPushUtf8),
                "from_utf8" => Some(Intr::TextFromUtf8),
                "len" => Some(Intr::TextLen),
                "as_str" | "as_bytes" => Some(Intr::TextView),
                _ => None,
            };
        }
        if key.ends_with("core::f64_from_bits") {
            return Some(Intr::F64FromBits);
        }
        if let Some(m) = key.strip_prefix("$prelude::f64::") {
            return match m {
                "sqrt" => Some(Intr::F64Sqrt),
                "to_i64" => Some(Intr::F64ToI64),
                "to_bits" => Some(Intr::F64ToBits),
                "is_nan" => Some(Intr::F64IsNan),
                _ => None,
            };
        }
        if key == "$prelude::str::len" {
            return Some(Intr::SliceLen);
        }
        if key == "$prelude::str::slice" {
            return Some(Intr::StrSlice);
        }
        if key == "$prelude::str::as_bytes" {
            return Some(Intr::StrAsBytes);
        }
        if key.starts_with("$prelude::Vec<") {
            return match m {
                "new" => Some(Intr::VecNew),
                "push" => Some(Intr::VecPush),
                "reserve" => Some(Intr::VecReserve),
                "len" => Some(Intr::VecLen),
                "as_slice" => Some(Intr::VecAsSlice),
                "as_mut_slice" => Some(Intr::VecAsMutSlice),
                "truncate" => Some(Intr::VecTruncate),
                _ => None,
            };
        }
        if key.starts_with("$prelude::Secret<") {
            return match m {
                "new" => Some(Intr::SecretNew),
                "declassify" => Some(Intr::SecretDeclassify),
                _ => None,
            };
        }
        if key.starts_with("$prelude::Owned<") {
            return match m {
                "new" => Some(Intr::OwnedNew),
                "get" | "get_mut" => Some(Intr::OwnedGet),
                "into_inner" => Some(Intr::OwnedIntoInner),
                _ => None,
            };
        }
        if key.contains("Cap<Out>") && m == "write_bytes" {
            return Some(Intr::OutBytes);
        }
        if let Some(op) = key.strip_prefix("$prelude::").and_then(|n| match n {
            "band" => Some(BitOp::And),
            "bor" => Some(BitOp::Or),
            "bxor" => Some(BitOp::Xor),
            "bnot" => Some(BitOp::Not),
            "shl" => Some(BitOp::Shl),
            "shr" => Some(BitOp::Shr),
            "rotr" => Some(BitOp::Rotr),
            "rotl" => Some(BitOp::Rotl),
            _ => None,
        }) {
            return Some(Intr::Bit(op));
        }
        if key == "$prelude::Option<T0>::is_some" {
            return Some(Intr::OptIsSome);
        }
        if key == "$prelude::Option<T0>::unwrap" {
            return Some(Intr::OptUnwrap);
        }
        if key == "$prelude::Cap<Env>::var" {
            return Some(Intr::EnvVar);
        }
        if key == "$prelude::Cap<Clock>::now" {
            return Some(Intr::ClockNow);
        }
        if key.contains("Cap<Env>") && m == "arg_count" {
            return Some(Intr::ArgCount);
        }
        if key.contains("Cap<ErrOut>") && m == "write_u64" {
            return Some(Intr::ErrU64);
        }
        if key.contains("Cap<ErrOut>") && m == "write_str" {
            return Some(Intr::ErrStr);
        }
        if key.contains("Cap<Env>") && m == "arg" {
            return Some(Intr::EnvArg);
        }
        if key.contains("Cap<Fs>") && m == "read" {
            return Some(Intr::FsRead);
        }
        if key.ends_with("core::exit") {
            return Some(Intr::Exit);
        }
        if key.contains("Cap<Fs>") && m == "open" {
            return Some(Intr::FsOpen);
        }
        if key.contains("Cap<Fs>") && m == "write" {
            return Some(Intr::FsWrite);
        }
        if key.contains("Cap<In>") && m == "read_all" {
            return Some(Intr::StdinReadAll);
        }
        if key.contains("Arena") && m == "new" || key.contains("Cap<Alloc>") && m == "arena" {
            return Some(Intr::ArenaNew);
        }
        if key.contains("Arena") && m == "alloc" {
            return Some(Intr::ArenaAlloc);
        }
        if key.contains("Arena") && m == "reset" {
            return Some(Intr::ArenaReset);
        }
        if key.contains("File") && m == "len" {
            return Some(Intr::FileLen);
        }
        if key.contains("File") && m == "bytes" {
            return Some(Intr::FileBytes);
        }
        if key.contains("Cap<Out>") && m == "write_u64" {
            return Some(Intr::OutU64);
        }
        if key.contains("Cap<Out>") && m == "write_str" {
            return Some(Intr::OutStr);
        }
        let is = |n: &str| key.contains(n);
        Some(match (m, is("Atomic"), is("Mutex"), is("Cell")) {
            ("new", true, _, _) => Intr::AtomicNew,
            ("load", true, _, _) => Intr::AtomicLoad,
            ("store", true, _, _) => Intr::AtomicStore,
            ("swap", true, _, _) => Intr::AtomicSwap,
            ("fetch_add", true, _, _) => Intr::AtomicFetchAdd,
            ("fetch_sub", true, _, _) => Intr::AtomicFetchSub,
            ("compare_exchange", true, _, _) => Intr::AtomicCas,
            ("new", _, true, _) => Intr::MutexNew,
            ("with", _, true, _) => Intr::MutexWith,
            ("new", _, _, true) => Intr::CellNew,
            ("get", _, _, true) => Intr::CellGet,
            ("set", _, _, true) => Intr::CellSet,
            _ => return None,
        })
    }

    /// V4-38d D2: danh sách đối số LLVM của lời gọi hàm Grit: chèn `ptr` đích trả về ĐẦU TIÊN nếu `ft` trả `void` (trả gián tiếp; `ret_tmp` ← tạm mới), kiểm `ft` khớp
    /// các đối số đã dựng (lệch ⇒ ICE sạch). Không phát lệnh nào cho kiểu trả về không lớn.
    fn grit_call_args(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        ft: FunctionType<'ctx>,
        dest: &Place,
        vals: &[BasicValueEnum<'ctx>],
        ret_tmp: &mut Option<(PointerValue<'ctx>, BasicTypeEnum<'ctx>)>,
    ) -> R<Vec<BasicMetadataValueEnum<'ctx>>> {
        let ret_ind = ft.get_return_type().is_none();
        Self::check_call_sig(ft, ret_ind, vals)?;
        let mut mv: Vec<BasicMetadataValueEnum<'ctx>> = Vec::with_capacity(vals.len() + 1);
        if ret_ind {
            let Some(dty) = gt_mir::types::place_ty(fx.body, dest) else {
                return internal("V4-38d: kiểu đích lời gọi");
            };
            let Some(lt) = self.indirect(&Self::sub(fx, &dty))? else {
                return internal("V4-38d: hàm trả void mà kiểu đích không phải gián tiếp");
            };
            let tmp = self.entry_alloca(fx, lt, "ret.tmp")?;
            *ret_tmp = Some((tmp, lt));
            mv.push(tmp.into());
        }
        mv.extend(vals.iter().map(|v| BasicMetadataValueEnum::from(*v)));
        Ok(mv)
    }

    fn call(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        callee: &Callee,
        args: &[Operand],
        dest: &Place,
        target: Option<gt_mir::BasicBlock>,
        divergent_wipes: &[Place],
    ) -> R<()> {
        // V4-04: callee là giá trị (`h.t.0(h)`) có thể nằm TRONG chỗ sắp bị xoá (V3-14c) ⇒ nạp vào giá trị SSA TRƯỚC khi xoá (callee rồi đối số, §3a, như thông dịch MIR)
        let callee_value = match callee {
            Callee::Value(o) => Some(self.operand(fx, o)?),
            _ => None,
        };
        let mut vals: Vec<BasicValueEnum<'ctx>> = Vec::new();
        let mut tys: Vec<Ty> = Vec::new();
        // V4-38d D2: callee Grit có thân (hàm, con trỏ hàm, phương thức trait) ⇒ đối số `indirect` đi bằng `ptr` tới `alloca` TẠM MỚI (đã đầy ở vòng đọc này, TRƯỚC xoá phân kỳ:
        // thứ tự callee → đối số → xoá → `call` giữ nguyên; V3-11/V4-04). Intrinsic (không thân) giữ đường theo giá trị (giá trị lớn ⇒ bộ quét exit 3).
        let grit_callee = match callee {
            Callee::Fn { node, .. } => self.has_body(*node),
            Callee::Value(_) | Callee::TraitMethod { .. } => true,
        };
        for a in args {
            if grit_callee && let Some(src) = self.big_source(fx, a)? {
                if self.t.db.contains_secret(&src.ty) {
                    // kiểu lớn chứa Secret: giữ theo giá trị (exit 3 qua bộ quét; vế B6 không đổi). `big_source` của `□` đã loại Secret nên `src` chỉ là chỗ/`■`
                    let (v, t) = self.operand(fx, a)?;
                    vals.push(v);
                    tys.push(t);
                } else {
                    let tmp = if src.fresh {
                        src.ptr
                    } else {
                        let tmp = self.entry_alloca(fx, src.lt, "arg.tmp")?;
                        self.memmove(tmp, src.ptr, src.lt)?;
                        tmp
                    };
                    vals.push(tmp.into());
                    tys.push(src.ty);
                }
                continue;
            }
            let (v, t) = self.operand(fx, a)?;
            vals.push(v);
            tys.push(t);
        }
        // V3-14c: lời gọi phân kỳ không có cạnh trở về ⇒ xoá chỗ nguồn SAU khi đã đọc đối số vào giá trị SSA, TRƯỚC `call`
        for p in divergent_wipes {
            self.wipe_place(fx, p)?;
        }
        // V4-38d D2: trả `indirect` ⇒ `alloca` TẠM MỚI làm đích (KHÔNG truyền thẳng `dest`: bí danh `x ← f(&x)`/đích chồng đối số chưa chứng minh được là không xảy ra),
        // `memmove(dest ← tạm)` SAU `call`. Quyết định theo kiểu hàm LLVM của callee (void ⇔ trả gián tiếp, do `fn_type` dựng) nên caller/callee nhất quán theo xây dựng.
        let mut ret_tmp: Option<(PointerValue<'ctx>, BasicTypeEnum<'ctx>)> = None;
        let result: Option<BasicValueEnum<'ctx>> = match callee {
            Callee::Fn { node, generics } => {
                let gargs: Vec<Ty> = generics.iter().map(|g| Self::sub(fx, g)).collect();
                if self.has_body(*node) {
                    let f = self.get_fn(&Inst {
                        node: *node,
                        args: gargs,
                    })?;
                    let mv = self.grit_call_args(fx, f.get_type(), dest, &vals, &mut ret_tmp)?;
                    let c = llvm(self.builder.build_call(f, &mv, "call"))?;
                    c.try_as_basic_value().basic()
                } else {
                    // QĐ-7 (1): intrinsic nhận cả CHỖ MIR (`args`), mà chỗ đã bị xoá ở trên ⇒ intrinsic phân kỳ nhận đối số có thể chứa
                    // Secret sẽ đọc số 0. Hôm nay không tới được (`core::abort(&str)`, `core::exit(u32)`) ⇒ fail-closed, không đoán
                    if !divergent_wipes.is_empty() {
                        return internal(
                            "intrinsic phân kỳ nhận đối số có thể chứa Secret — chưa có hợp đồng",
                        );
                    }
                    let key = self.keys.get(node).cloned().unwrap_or_default();
                    let Some(intr) = Self::intr_of(&key) else {
                        return unsupported(format!("hàm không có thân MIR: {key}"));
                    };
                    let dest_ty = self.place(fx, dest)?.ty;
                    self.intrinsic(fx, intr, &key, &gargs, args, &vals, &tys, &dest_ty)?
                }
            }
            Callee::Value(_) => {
                let Some((fv, fty)) = callee_value else {
                    return internal("gọi giá trị: callee chưa nạp");
                };
                let Ty::Fn(ps, r, _) = &fty else {
                    return internal("gọi giá trị không phải hàm");
                };
                let ft = self.fn_type(ps, r)?;
                let mv = self.grit_call_args(fx, ft, dest, &vals, &mut ret_tmp)?;
                let c = llvm(self.builder.build_indirect_call(
                    ft,
                    fv.into_pointer_value(),
                    &mv,
                    "icall",
                ))?;
                c.try_as_basic_value().basic()
            }
            Callee::TraitMethod {
                trait_def,
                member,
                self_ty,
                generics,
            } => {
                // đơn hình hoá: thế tham số của instance đang hạ rồi phân giải NGAY bằng bảng impl (ADR-032 §2); không có impl khớp
                // dù M4 đã kiểm ràng buộc ⇒ ICE (E9901), không đoán
                let st = Self::sub(fx, self_ty);
                let gargs: Vec<Ty> = generics.iter().map(|g| Self::sub(fx, g)).collect();
                let Some((node, all)) = self
                    .t
                    .db
                    .resolve_trait_method(*trait_def, *member, &st, &gargs)
                else {
                    return internal(format!(
                        "E9901: không phân giải được phương thức trait trên `{st:?}` (M4 đã đảm bảo impl tồn tại)"
                    ));
                };
                if !self.has_body(node) {
                    return unsupported("phương thức trait của impl không có thân MIR");
                }
                let f = self.get_fn(&Inst { node, args: all })?;
                let mv = self.grit_call_args(fx, f.get_type(), dest, &vals, &mut ret_tmp)?;
                let c = llvm(self.builder.build_call(f, &mv, "tcall"))?;
                c.try_as_basic_value().basic()
            }
        };
        match target {
            Some(t) => {
                if let Some(v) = result {
                    let dp = self.place(fx, dest)?;
                    llvm(self.builder.build_store(dp.ptr, v))?;
                }
                if let Some((tmp, lt)) = ret_tmp {
                    let dp = self.place(fx, dest)?;
                    self.memmove(dp.ptr, tmp, lt)?;
                }
                llvm(
                    self.builder
                        .build_unconditional_branch(fx.blocks[t.index()]),
                )?;
            }
            None => {
                // callee trả `!`: nếu vì lý do nào đó nó VẪN trả về thì abort, không chạy tiếp vào hành vi không xác định
                let trap = self.trap_block(fx, abort_kind::UNREACHABLE)?;
                llvm(self.builder.build_unconditional_branch(trap))?;
            }
        }
        Ok(())
    }

    /// Phát drop glue (ADR-C18) cho giá trị kiểu `ty` ở `ptr`: `drop` người dùng của chính kiểu (gọi với `&!self` = `ptr`) RỒI các trường theo
    /// thứ tự khai báo; enum: chọn theo thẻ, chỉ biến thể đang có; mảng: từng phần tử theo chỉ số tăng (vòng lặp IR, không trải phẳng).
    fn drop_glue_at(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        ptr: PointerValue<'ctx>,
        ty: &Ty,
        g: &gt_types::Glue,
    ) -> R<()> {
        use gt_types::Glue;
        match g {
            Glue::Nothing => Ok(()),
            Glue::Call(node, inner) => {
                if !self.has_body(*node) {
                    return internal("drop: `drop` người dùng không có thân MIR");
                }
                let f = self.get_fn(&Inst {
                    node: *node,
                    args: Vec::new(),
                })?;
                llvm(self.builder.build_call(f, &[ptr.into()], "drop"))?;
                self.drop_glue_at(fx, ptr, ty, inner)
            }
            Glue::Free(t, inner, wipe) => {
                // `ptr` trỏ tới `Owned { ptr }`: glue của `T` tại khối heap rồi trả khối
                let Ty::Adt(_, args) = ty else {
                    return internal("drop glue: Free trên kiểu không phải Owned");
                };
                let st = self.owned_struct(args)?;
                let pp = llvm(self.builder.build_struct_gep(st, ptr, 0, "down.p"))?;
                let hp = llvm(self.builder.build_load(self.ptr_type(), pp, "down"))?
                    .into_pointer_value();
                self.drop_glue_at(fx, hp, t, inner)?;
                if *wipe {
                    self.secret_wipe(hp, t)?;
                }
                self.heap_free(hp, t)
            }
            Glue::Buffer(t) => {
                let vt = self.vec_struct(std::slice::from_ref(t))?;
                let elem = self.lower_ty(t)?;
                let size = self.td.get_abi_size(&elem);
                self.wipe_vec_buffer(fx, vt, ptr, size)
            }
            Glue::Wipe(inner) => {
                // `Secret<T> { v }`: glue của `v` rồi xoá cả Secret
                let BasicTypeEnum::StructType(st) = self.lower_ty(ty)? else {
                    return internal("drop glue: Secret không phải struct");
                };
                if let Ty::Adt(_, args) = ty
                    && let Some(t) = args.first()
                    && !inner.is_nothing()
                {
                    let vp = llvm(self.builder.build_struct_gep(st, ptr, 0, "sv"))?;
                    self.drop_glue_at(fx, vp, t, inner)?;
                }
                self.secret_wipe(ptr, ty)
            }
            Glue::Fields(fs) => {
                let BasicTypeEnum::StructType(st) = self.lower_ty(ty)? else {
                    return internal("drop glue: trường trên kiểu không phải struct");
                };
                for (i, fty, fg) in fs {
                    let fp = llvm(self.builder.build_struct_gep(st, ptr, *i, "dfld"))?;
                    self.drop_glue_at(fx, fp, fty, fg)?;
                }
                Ok(())
            }
            Glue::Variants(vs) => {
                let Ty::Adt(def, args) = ty else {
                    return internal("drop glue: biến thể trên kiểu không phải enum");
                };
                let (def, args) = (*def, args.clone());
                let et = self.lower_ty(ty)?.into_struct_type();
                let tagp = llvm(self.builder.build_struct_gep(et, ptr, 0, "dtag"))?;
                let tag =
                    llvm(self.builder.build_load(self.i64t(), tagp, "dtagv"))?.into_int_value();
                let cont = self.ctx.append_basic_block(fx.f, "drop.cont");
                let mut arms = Vec::new();
                for (vi, _) in vs {
                    let bb = self.ctx.append_basic_block(fx.f, "drop.variant");
                    arms.push((self.i64t().const_int(u64::from(*vi), false), bb));
                }
                llvm(self.builder.build_switch(tag, cont, &arms))?;
                for ((vi, fs), (_, bb)) in vs.iter().zip(arms) {
                    self.builder.position_at_end(bb);
                    let payload = llvm(self.builder.build_struct_gep(et, ptr, 1, "dpay"))?;
                    let vst = self.variant_struct(def, &args, *vi)?;
                    for (i, fty, fg) in fs {
                        let fp = llvm(self.builder.build_struct_gep(vst, payload, *i, "dvf"))?;
                        self.drop_glue_at(fx, fp, fty, fg)?;
                    }
                    llvm(self.builder.build_unconditional_branch(cont))?;
                }
                self.builder.position_at_end(cont);
                Ok(())
            }
            Glue::Array(n, ety, eg) => {
                let at = self.lower_ty(ty)?;
                let i64t = self.i64t();
                let Some(pre) = self.builder.get_insert_block() else {
                    return internal("drop glue: không có khối hiện tại");
                };
                let head = self.ctx.append_basic_block(fx.f, "drop.arr.head");
                let body = self.ctx.append_basic_block(fx.f, "drop.arr.body");
                let exit = self.ctx.append_basic_block(fx.f, "drop.arr.exit");
                llvm(self.builder.build_unconditional_branch(head))?;
                self.builder.position_at_end(head);
                let phi = llvm(self.builder.build_phi(i64t, "di"))?;
                let i = phi.as_basic_value().into_int_value();
                let more = llvm(self.builder.build_int_compare(
                    IntPredicate::ULT,
                    i,
                    i64t.const_int(*n, false),
                    "dmore",
                ))?;
                llvm(self.builder.build_conditional_branch(more, body, exit))?;
                self.builder.position_at_end(body);
                let ep = self.gep(at, ptr, &[i64t.const_zero(), i])?;
                self.drop_glue_at(fx, ep, ety, eg)?;
                let next = llvm(
                    self.builder
                        .build_int_add(i, i64t.const_int(1, false), "dnext"),
                )?;
                let Some(body_end) = self.builder.get_insert_block() else {
                    return internal("drop glue: mất khối thân vòng");
                };
                llvm(self.builder.build_unconditional_branch(head))?;
                phi.add_incoming(&[(&i64t.const_zero(), pre), (&next, body_end)]);
                self.builder.position_at_end(exit);
                Ok(())
            }
        }
    }

    // ---------------------------------------------------------------- lang item / runtime

    /// Chỉ số biến thể hằng của đối số `AtomicOrdering` thứ `i` (phải là local gán một lần bằng `AtomicOrdering::X`).
    fn ordering_arg(&self, fx: &Fx<'ctx, '_>, args: &[Operand], i: usize) -> R<AtomicOrdering> {
        let v = match args.get(i) {
            Some(Operand::Copy(p) | Operand::Move(p)) if p.projection.is_empty() => {
                fx.ord_consts.get(&p.local.index()).copied()
            }
            _ => None,
        };
        let Some(v) = v else {
            return unsupported(
                "thứ tự bộ nhớ không phải hằng lúc biên dịch (E0503 đòi tường minh)",
            );
        };
        Ok(match v {
            0 => AtomicOrdering::Monotonic,
            1 => AtomicOrdering::Acquire,
            2 => AtomicOrdering::Release,
            3 => AtomicOrdering::AcquireRelease,
            4 => AtomicOrdering::SequentiallyConsistent,
            _ => return internal("biến thể AtomicOrdering lạ"),
        })
    }

    fn atomic_slot(&self, recv: BasicValueEnum<'ctx>, ty: &Ty) -> R<PointerValue<'ctx>> {
        let Ty::Int(_) = ty else {
            return unsupported(format!("Atomic<{ty:?}> (chỉ số nguyên; bool chưa hỗ trợ)"));
        };
        let BasicValueEnum::PointerValue(p) = recv else {
            return internal("người nhận Atomic không phải con trỏ");
        };
        Ok(p) // trường `v` là trường 0 của struct {T} ⇒ cùng địa chỉ
    }

    #[allow(clippy::too_many_arguments)]
    fn intrinsic(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        intr: Intr,
        key: &str,
        gargs: &[Ty],
        args: &[Operand],
        vals: &[BasicValueEnum<'ctx>],
        tys: &[Ty],
        dest_ty: &Ty,
    ) -> R<Option<BasicValueEnum<'ctx>>> {
        match intr {
            Intr::RootCap => Ok(Some(self.lower_ty(dest_ty)?.const_zero())),
            Intr::Exit => {
                let ft = self
                    .ctx
                    .void_type()
                    .fn_type(&[self.ctx.i32_type().into()], false);
                let f = self.rt_fn("gritrt_exit", ft);
                f.add_attribute(AttributeLoc::Function, noreturn(self.ctx));
                let c = llvm(self.builder.build_call(f, &[vals[0].into()], ""))?;
                c.add_attribute(AttributeLoc::Function, noreturn(self.ctx));
                Ok(None)
            }
            Intr::ArenaNew => {
                let ft = self.ctx.i32_type().fn_type(&[], false);
                let f = self.rt_fn("gritrt_arena_new", ft);
                let c = llvm(self.builder.build_call(f, &[], "an"))?;
                let Some(h) = c.try_as_basic_value().basic() else {
                    return internal("gritrt_arena_new không trả giá trị");
                };
                self.tag_obl(h.as_instruction_value(), "E0405")?;
                let a = self.lower_ty(dest_ty)?.into_struct_type().get_undef();
                let a = llvm(self.builder.build_insert_value(a, h, 0, "arena"))?;
                Ok(Some(a.as_basic_value_enum()))
            }
            Intr::ArenaAlloc => {
                let Some(t) = gargs.first() else {
                    return internal("Arena::alloc thiếu đối số kiểu");
                };
                let lt = self.lower_ty(t)?;
                let size = self.td.get_abi_size(&lt);
                let align = u64::from(self.td.get_abi_alignment(&lt)).max(1);
                let i32t = self.ctx.i32_type();
                let h = llvm(
                    self.builder
                        .build_load(i32t, vals[0].into_pointer_value(), "ah"),
                )?;
                let ft = self.ptr_type().fn_type(
                    &[i32t.into(), self.i64t().into(), self.i64t().into()],
                    false,
                );
                let f = self.rt_fn("gritrt_arena_alloc", ft);
                let c = llvm(self.builder.build_call(
                    f,
                    &[
                        h.into(),
                        self.i64t().const_int(size, false).into(),
                        self.i64t().const_int(align, false).into(),
                    ],
                    "aa",
                ))?;
                let Some(p) = c.try_as_basic_value().basic() else {
                    return internal("gritrt_arena_alloc không trả giá trị");
                };
                self.tag_obl(p.as_instruction_value(), "E0405")?;
                llvm(self.builder.build_store(p.into_pointer_value(), vals[1]))?;
                Ok(Some(p))
            }
            Intr::ArenaReset => {
                let i32t = self.ctx.i32_type();
                let h = llvm(
                    self.builder
                        .build_load(i32t, vals[0].into_pointer_value(), "ah"),
                )?;
                let ft = self.ctx.void_type().fn_type(&[i32t.into()], false);
                let f = self.rt_fn("gritrt_arena_reset", ft);
                let c = llvm(self.builder.build_call(f, &[h.into()], ""))?;
                self.tag_obl(c.try_as_basic_value().instruction(), "E0405")?;
                Ok(Some(self.unit_type().const_zero()))
            }
            Intr::F64Sqrt => {
                let f64t = self.ctx.f64_type();
                let Some(intr) = Intrinsic::find("llvm.sqrt") else {
                    return internal("không có intrinsic llvm.sqrt");
                };
                let Some(decl) = intr.get_declaration(&self.module, &[f64t.into()]) else {
                    return internal("không khai báo được llvm.sqrt");
                };
                let c = llvm(self.builder.build_call(decl, &[vals[0].into()], "sqrt"))?;
                Ok(c.try_as_basic_value().basic())
            }
            Intr::F64ToBits => Ok(Some(llvm(self.builder.build_bit_cast(
                vals[0],
                self.i64t(),
                "bits",
            ))?)),
            Intr::F64FromBits => Ok(Some(llvm(self.builder.build_bit_cast(
                vals[0],
                self.ctx.f64_type(),
                "fromb",
            ))?)),
            Intr::F64IsNan => {
                let x = vals[0].into_float_value();
                Ok(Some(
                    llvm(self.builder.build_float_compare(
                        inkwell::FloatPredicate::UNO,
                        x,
                        x,
                        "isnan",
                    ))?
                    .as_basic_value_enum(),
                ))
            }
            Intr::F64ToI64 => {
                // Some(trunc x) nếu -2^63 ≤ x < 2^63 (so sánh CÓ THỨ TỰ ⇒ NaN và ±∞ ra ngoài); ngược lại None. fptosi chỉ chạy trong miền (không poison).
                let Ty::Adt(od, targs) = dest_ty else {
                    return internal("f64::to_i64 không trả Option");
                };
                let x = vals[0].into_float_value();
                let f64t = self.ctx.f64_type();
                let lo = f64t.const_float(-9_223_372_036_854_775_808.0);
                let hi = f64t.const_float(9_223_372_036_854_775_808.0);
                let ge = llvm(self.builder.build_float_compare(
                    inkwell::FloatPredicate::OGE,
                    x,
                    lo,
                    "ge",
                ))?;
                let lt = llvm(self.builder.build_float_compare(
                    inkwell::FloatPredicate::OLT,
                    x,
                    hi,
                    "lt",
                ))?;
                let inr = llvm(self.builder.build_and(ge, lt, "inr"))?;
                let et = self.lower_ty(dest_ty)?.into_struct_type();
                let tmp = self.entry_alloca(fx, et.into(), "to_i64.res")?;
                let somb = self.ctx.append_basic_block(fx.f, "toi.some");
                let nonb = self.ctx.append_basic_block(fx.f, "toi.none");
                let end = self.ctx.append_basic_block(fx.f, "toi.end");
                llvm(self.builder.build_conditional_branch(inr, somb, nonb))?;
                self.builder.position_at_end(somb);
                let tag = llvm(self.builder.build_struct_gep(et, tmp, 0, "tag"))?;
                llvm(
                    self.builder
                        .build_store(tag, self.i64t().const_int(1, false)),
                )?;
                let pay = llvm(self.builder.build_struct_gep(et, tmp, 1, "pay"))?;
                let v1 = self.variant_struct(*od, targs, 1)?;
                let f0 = llvm(self.builder.build_struct_gep(v1, pay, 0, "val"))?;
                let iv = llvm(
                    self.builder
                        .build_float_to_signed_int(x, self.i64t(), "fptosi"),
                )?;
                llvm(self.builder.build_store(f0, iv))?;
                llvm(self.builder.build_unconditional_branch(end))?;
                self.builder.position_at_end(nonb);
                let tag = llvm(self.builder.build_struct_gep(et, tmp, 0, "tag"))?;
                llvm(self.builder.build_store(tag, self.i64t().const_zero()))?;
                llvm(self.builder.build_unconditional_branch(end))?;
                self.builder.position_at_end(end);
                Ok(Some(llvm(self.builder.build_load(et, tmp, "to_i64.v"))?))
            }
            Intr::TextNew => {
                // Text { bytes: Vec { arena, null, 0, 0 } }
                let tt = self.lower_ty(dest_ty)?.into_struct_type();
                let vt = self.vec_struct(&[Ty::Int(IntTy::U8)])?;
                let vecv = vt.get_undef();
                let vecv = llvm(self.builder.build_insert_value(vecv, vals[0], 0, "v.arena"))?;
                let null = self.ptr_type().const_null();
                let vecv = llvm(self.builder.build_insert_value(vecv, null, 1, "v.ptr"))?;
                let z = self.i64t().const_zero();
                let vecv = llvm(self.builder.build_insert_value(vecv, z, 2, "v.len"))?;
                let vecv = llvm(self.builder.build_insert_value(vecv, z, 3, "v.cap"))?;
                let t = tt.get_undef();
                let t = llvm(self.builder.build_insert_value(t, vecv, 0, "text"))?;
                Ok(Some(t.as_basic_value_enum()))
            }
            Intr::TextPushStr => {
                let (p, n) = self.split_fat(vals[1])?;
                self.vec_extend(fx, vals[0].into_pointer_value(), p, n)?;
                Ok(Some(self.unit_type().const_zero()))
            }
            Intr::TextPushChar => {
                self.text_push_char(fx, vals[0].into_pointer_value(), vals[1].into_int_value())?;
                Ok(Some(self.unit_type().const_zero()))
            }
            Intr::TextPushUtf8 => {
                let (p, n) = self.split_fat(vals[1])?;
                let valid = self.utf8_valid(p, n)?;
                let yes = self.ctx.append_basic_block(fx.f, "utf8.yes");
                let done = self.ctx.append_basic_block(fx.f, "utf8.done");
                llvm(self.builder.build_conditional_branch(valid, yes, done))?;
                self.builder.position_at_end(yes);
                self.vec_extend(fx, vals[0].into_pointer_value(), p, n)?;
                llvm(self.builder.build_unconditional_branch(done))?;
                self.builder.position_at_end(done);
                Ok(Some(valid.as_basic_value_enum()))
            }
            Intr::TextFromUtf8 => {
                let (p, n) = self.split_fat(vals[1])?;
                let valid = self.utf8_valid(p, n)?;
                let Ty::Adt(od, targs) = dest_ty else {
                    return internal("Text::from_utf8 không trả Option");
                };
                let et = self.lower_ty(dest_ty)?.into_struct_type();
                let tmp = self.entry_alloca(fx, et.into(), "from_utf8.res")?;
                let somb = self.ctx.append_basic_block(fx.f, "utf8.some");
                let nonb = self.ctx.append_basic_block(fx.f, "utf8.none");
                let end = self.ctx.append_basic_block(fx.f, "utf8.end");
                llvm(self.builder.build_conditional_branch(valid, somb, nonb))?;
                // Some(Text { Vec { arena, null, 0, 0 } + nội dung })
                self.builder.position_at_end(somb);
                let tag = llvm(self.builder.build_struct_gep(et, tmp, 0, "tag"))?;
                llvm(
                    self.builder
                        .build_store(tag, self.i64t().const_int(1, false)),
                )?;
                let pay = llvm(self.builder.build_struct_gep(et, tmp, 1, "pay"))?;
                let v1 = self.variant_struct(*od, targs, 1)?;
                let tp = llvm(self.builder.build_struct_gep(v1, pay, 0, "text"))?;
                let vt = self.vec_struct(&[Ty::Int(IntTy::U8)])?;
                let ap = llvm(self.builder.build_struct_gep(vt, tp, 0, "arena.p"))?;
                llvm(self.builder.build_store(ap, vals[0]))?;
                let pp = llvm(self.builder.build_struct_gep(vt, tp, 1, "ptr.p"))?;
                llvm(self.builder.build_store(pp, self.ptr_type().const_null()))?;
                let lp = llvm(self.builder.build_struct_gep(vt, tp, 2, "len.p"))?;
                llvm(self.builder.build_store(lp, self.i64t().const_zero()))?;
                let cp = llvm(self.builder.build_struct_gep(vt, tp, 3, "cap.p"))?;
                llvm(self.builder.build_store(cp, self.i64t().const_zero()))?;
                self.vec_extend(fx, tp, p, n)?;
                llvm(self.builder.build_unconditional_branch(end))?;
                // None
                self.builder.position_at_end(nonb);
                let tag = llvm(self.builder.build_struct_gep(et, tmp, 0, "tag"))?;
                llvm(self.builder.build_store(tag, self.i64t().const_zero()))?;
                llvm(self.builder.build_unconditional_branch(end))?;
                self.builder.position_at_end(end);
                Ok(Some(llvm(self.builder.build_load(et, tmp, "from_utf8.v"))?))
            }
            Intr::TextLen => {
                let vt = self.vec_struct(&[Ty::Int(IntTy::U8)])?;
                let base = vals[0].into_pointer_value();
                let lp = llvm(self.builder.build_struct_gep(vt, base, 2, "len.p"))?;
                Ok(Some(llvm(self.builder.build_load(self.i64t(), lp, "len"))?))
            }
            Intr::TextView => {
                let vt = self.vec_struct(&[Ty::Int(IntTy::U8)])?;
                let base = vals[0].into_pointer_value();
                let pp = llvm(self.builder.build_struct_gep(vt, base, 1, "ptr.p"))?;
                let p =
                    llvm(self.builder.build_load(self.ptr_type(), pp, "ptr"))?.into_pointer_value();
                let lp = llvm(self.builder.build_struct_gep(vt, base, 2, "len.p"))?;
                let n = llvm(self.builder.build_load(self.i64t(), lp, "len"))?.into_int_value();
                self.fat_value(p, n)
            }
            Intr::StrSlice => self.str_slice(fx, vals),
            Intr::SecretNew => {
                let s = self.lower_ty(dest_ty)?.into_struct_type().get_undef();
                let s = llvm(self.builder.build_insert_value(s, vals[0], 0, "secret"))?;
                Ok(Some(s.as_basic_value_enum()))
            }
            Intr::SecretDeclassify => Ok(Some(llvm(self.builder.build_extract_value(
                vals[0].into_struct_value(),
                0,
                "declassified",
            ))?)),
            Intr::OwnedNew => {
                let Some(t) = gargs.first() else {
                    return internal("Owned::new thiếu đối số kiểu");
                };
                let p = self.heap_alloc(t)?;
                llvm(self.builder.build_store(p, vals[1]))?;
                let o = self.lower_ty(dest_ty)?.into_struct_type().get_undef();
                let o = llvm(self.builder.build_insert_value(o, p, 0, "owned"))?;
                Ok(Some(o.as_basic_value_enum()))
            }
            Intr::OwnedGet => {
                // `&self`/`&!self` ⇒ con trỏ tới `Owned { ptr }`; tham chiếu trả về = `ptr`
                let st = self.owned_struct(gargs)?;
                let pp = llvm(self.builder.build_struct_gep(
                    st,
                    vals[0].into_pointer_value(),
                    0,
                    "own.p",
                ))?;
                Ok(Some(llvm(self.builder.build_load(
                    self.ptr_type(),
                    pp,
                    "own",
                ))?))
            }
            Intr::OwnedIntoInner => {
                let Some(t) = gargs.first() else {
                    return internal("Owned::into_inner thiếu đối số kiểu");
                };
                let p = llvm(self.builder.build_extract_value(
                    vals[0].into_struct_value(),
                    0,
                    "own",
                ))?
                .into_pointer_value();
                let v = llvm(self.builder.build_load(self.lower_ty(t)?, p, "own.v"))?;
                // FB-C41 (Gemini G-04): giá trị đã nạp vào thanh ghi; xoá bản Secret còn trong khối heap trước khi trả cho allocator
                if self.t.db.secret_used && self.t.db.contains_secret(t) {
                    self.secret_wipe(p, t)?;
                }
                self.heap_free(p, t)?;
                Ok(Some(v))
            }
            Intr::VecNew => {
                // Vec { arena: &!Arena, ptr: null, len: 0, cap: 0 } — không cấp phát cho tới `push` đầu tiên
                let vt = self.lower_ty(dest_ty)?.into_struct_type();
                let v = vt.get_undef();
                let v = llvm(self.builder.build_insert_value(v, vals[0], 0, "v.arena"))?;
                let null = self.ptr_type().const_null();
                let v = llvm(self.builder.build_insert_value(v, null, 1, "v.ptr"))?;
                let z = self.i64t().const_zero();
                let v = llvm(self.builder.build_insert_value(v, z, 2, "v.len"))?;
                let v = llvm(self.builder.build_insert_value(v, z, 3, "v.cap"))?;
                Ok(Some(v.as_basic_value_enum()))
            }
            Intr::VecLen => {
                let vt = self.vec_struct(gargs)?;
                let base = vals[0].into_pointer_value();
                let lp = llvm(self.builder.build_struct_gep(vt, base, 2, "len.p"))?;
                Ok(Some(llvm(self.builder.build_load(self.i64t(), lp, "len"))?))
            }
            Intr::VecAsSlice | Intr::VecAsMutSlice => {
                let vt = self.vec_struct(gargs)?;
                let base = vals[0].into_pointer_value();
                let pp = llvm(self.builder.build_struct_gep(vt, base, 1, "ptr.p"))?;
                let p =
                    llvm(self.builder.build_load(self.ptr_type(), pp, "ptr"))?.into_pointer_value();
                let lp = llvm(self.builder.build_struct_gep(vt, base, 2, "len.p"))?;
                let n = llvm(self.builder.build_load(self.i64t(), lp, "len"))?.into_int_value();
                self.fat_value(p, n)
            }
            Intr::VecPush => self.vec_push(fx, gargs, vals),
            Intr::VecReserve => self.vec_reserve(fx, gargs, vals),
            Intr::FsOpen => {
                let (p, n) = self.split_fat(vals[1])?;
                let i32t = self.ctx.i32_type();
                let ft = i32t.fn_type(&[self.ptr_type().into(), self.i64t().into()], false);
                let f = self.rt_fn("gritrt_fs_open", ft);
                let h = self.call_basic(f, &[p.into(), n.into()])?.into_int_value();
                self.io_result(fx, dest_ty, h, true).map(Some)
            }
            Intr::StdinReadAll => {
                let ft = self.ctx.i32_type().fn_type(&[], false);
                let f = self.rt_fn("gritrt_stdin_read", ft);
                let h = self.call_basic(f, &[])?.into_int_value();
                self.io_result(fx, dest_ty, h, true).map(Some)
            }
            Intr::FsWrite => {
                let (p, n) = self.split_fat(vals[1])?;
                let (d, dn) = self.split_fat(vals[2])?;
                let i32t = self.ctx.i32_type();
                let ft = i32t.fn_type(
                    &[
                        self.ptr_type().into(),
                        self.i64t().into(),
                        self.ptr_type().into(),
                        self.i64t().into(),
                    ],
                    false,
                );
                let f = self.rt_fn("gritrt_fs_write", ft);
                let h = self
                    .call_basic(f, &[p.into(), n.into(), d.into(), dn.into()])?
                    .into_int_value();
                self.io_result(fx, dest_ty, h, false).map(Some)
            }
            Intr::StrAsBytes => Ok(Some(vals[0])),
            Intr::VecTruncate => {
                let vt = self.vec_struct(gargs)?;
                let base = vals[0].into_pointer_value();
                let n = vals[1].into_int_value();
                let len_p = llvm(self.builder.build_struct_gep(vt, base, 2, "len.p"))?;
                let len =
                    llvm(self.builder.build_load(self.i64t(), len_p, "len"))?.into_int_value();
                let shorter =
                    llvm(
                        self.builder
                            .build_int_compare(IntPredicate::ULT, n, len, "shorter"),
                    )?;
                let nl = llvm(self.builder.build_select(shorter, n, len, "nlen"))?;
                llvm(self.builder.build_store(len_p, nl))?;
                Ok(Some(self.unit_type().const_zero()))
            }
            Intr::EnvArg => {
                let i64t = self.i64t();
                let ptr_ty = self.ptr_type().fn_type(&[i64t.into()], false);
                let len_ty = i64t.fn_type(&[i64t.into()], false);
                let (fp, fl) = (
                    self.rt_fn("gritrt_arg_ptr", ptr_ty),
                    self.rt_fn("gritrt_arg_len", len_ty),
                );
                let a = vals[1].into_int_value();
                let p = self.call_basic(fp, &[a.into()])?;
                let l = self.call_basic(fl, &[a.into()])?;
                self.fat_value(p.into_pointer_value(), l.into_int_value())
            }
            Intr::FsRead => {
                let (p, n) = self.split_fat(vals[1])?;
                let i32t = self.ctx.i32_type();
                let ft = i32t.fn_type(&[self.ptr_type().into(), self.i64t().into()], false);
                let f = self.rt_fn("gritrt_fs_read", ft);
                let h = self.call_basic(f, &[p.into(), n.into()])?;
                let file = self.lower_ty(dest_ty)?.into_struct_type().get_undef();
                let file = llvm(self.builder.build_insert_value(file, h, 0, "file"))?;
                Ok(Some(file.as_basic_value_enum()))
            }
            Intr::FileLen | Intr::FileBytes => {
                let i32t = self.ctx.i32_type();
                let h = llvm(
                    self.builder
                        .build_load(i32t, vals[0].into_pointer_value(), "fh"),
                )?;
                let len_ty = self.i64t().fn_type(&[i32t.into()], false);
                let fl = self.rt_fn("gritrt_file_len", len_ty);
                let l = self.call_basic(fl, &[h.into()])?;
                if intr == Intr::FileLen {
                    return Ok(Some(l));
                }
                let ptr_ty = self.ptr_type().fn_type(&[i32t.into()], false);
                let fp = self.rt_fn("gritrt_file_ptr", ptr_ty);
                let p = self.call_basic(fp, &[h.into()])?;
                self.fat_value(p.into_pointer_value(), l.into_int_value())
            }
            Intr::OptIsSome | Intr::OptUnwrap => self.option_op(fx, intr, tys, vals).map(Some),
            Intr::EnvVar => {
                let (p, n) = self.split_fat(vals[1])?;
                let i32t = self.ctx.i32_type();
                let ft = i32t.fn_type(&[self.ptr_type().into(), self.i64t().into()], false);
                let f = self.rt_fn("gritrt_env_var", ft);
                let h = self.call_basic(f, &[p.into(), n.into()])?.into_int_value();
                self.env_var_option(fx, dest_ty, h).map(Some)
            }
            Intr::ClockNow => {
                let ft = self.i64t().fn_type(&[], false);
                let f = self.rt_fn("gritrt_clock_now", ft);
                Ok(Some(self.call_basic(f, &[])?))
            }
            Intr::ArgCount => {
                let ft = self.i64t().fn_type(&[], false);
                let f = self.rt_fn("gritrt_arg_count", ft);
                Ok(Some(self.call_basic(f, &[])?))
            }
            Intr::ErrU64 => {
                let ft = self.ctx.void_type().fn_type(&[self.i64t().into()], false);
                let f = self.rt_fn("gritrt_ewrite_u64", ft);
                let c = llvm(self.builder.build_call(f, &[vals[1].into()], ""))?;
                self.tag_obl(c.try_as_basic_value().instruction(), "E0310")?;
                Ok(Some(self.unit_type().const_zero()))
            }
            Intr::ErrStr => {
                let (p, n) = self.split_fat(vals[1])?;
                let ft = self
                    .ctx
                    .void_type()
                    .fn_type(&[self.ptr_type().into(), self.i64t().into()], false);
                let f = self.rt_fn("gritrt_ewrite_str", ft);
                let c = llvm(self.builder.build_call(f, &[p.into(), n.into()], ""))?;
                self.tag_obl(c.try_as_basic_value().instruction(), "E0310")?;
                Ok(Some(self.unit_type().const_zero()))
            }
            Intr::OutU64 => {
                let ft = self.ctx.void_type().fn_type(&[self.i64t().into()], false);
                let f = self.rt_fn("gritrt_write_u64", ft);
                let c = llvm(self.builder.build_call(f, &[vals[1].into()], ""))?;
                self.tag_obl(c.try_as_basic_value().instruction(), "E0310")?;
                Ok(Some(self.unit_type().const_zero()))
            }
            Intr::Bit(op) => self.bit_op(fx, op, vals).map(Some),
            Intr::OutStr | Intr::OutBytes => {
                let (p, n) = self.split_fat(vals[1])?;
                let ft = self
                    .ctx
                    .void_type()
                    .fn_type(&[self.ptr_type().into(), self.i64t().into()], false);
                let f = self.rt_fn("gritrt_write_str", ft);
                let c = llvm(self.builder.build_call(f, &[p.into(), n.into()], ""))?;
                self.tag_obl(c.try_as_basic_value().instruction(), "E0310")?;
                Ok(Some(self.unit_type().const_zero()))
            }
            Intr::Abort => {
                let k = self.ctx.i32_type().const_int(abort_kind::EXPLICIT, false);
                let c = llvm(self.builder.build_call(self.abort_fn, &[k.into()], ""))?;
                c.add_attribute(AttributeLoc::Function, noreturn(self.ctx));
                Ok(None)
            }
            Intr::SliceLen => {
                let fv = vals[0].into_struct_value();
                Ok(Some(llvm(self.builder.build_extract_value(fv, 1, "len"))?))
            }
            Intr::AtomicNew | Intr::MutexNew | Intr::CellNew => {
                let [v] = vals else {
                    return internal(format!("{key}: sai số đối số"));
                };
                // kết quả: struct {v} (Mutex: {v, khoá=0})
                let Some(def) = self.adt_of_intr(intr) else {
                    return internal("không thấy lang item");
                };
                let rty = Ty::Adt(def, gargs.to_vec());
                let ct = self.lower_ty(&rty)?.into_struct_type();
                let s = ct.get_undef();
                let s = llvm(self.builder.build_insert_value(s, *v, 0, "n0"))?;
                let s = if intr == Intr::MutexNew {
                    llvm(
                        self.builder
                            .build_insert_value(s, self.i64t().const_zero(), 1, "n1"),
                    )?
                } else {
                    s
                };
                Ok(Some(s.as_basic_value_enum()))
            }
            Intr::AtomicLoad => {
                let ty = gargs.first().cloned().unwrap_or_else(Ty::unit);
                let p = self.atomic_slot(vals[0], &ty)?;
                let ord = self.ordering_arg(fx, args, 1)?;
                if matches!(
                    ord,
                    AtomicOrdering::Release | AtomicOrdering::AcquireRelease
                ) {
                    return unsupported("load nguyên tử với Release/AcqRel (không hợp lệ)");
                }
                let lt = self.lower_ty(&ty)?;
                let v = llvm(self.builder.build_load(lt, p, "aload"))?;
                self.mark_atomic(v.as_instruction_value(), ord, &ty)?;
                self.tag_obl(v.as_instruction_value(), "E0503")?;
                Ok(Some(v))
            }
            Intr::AtomicStore => {
                let ty = gargs.first().cloned().unwrap_or_else(Ty::unit);
                let p = self.atomic_slot(vals[0], &ty)?;
                let ord = self.ordering_arg(fx, args, 2)?;
                if matches!(
                    ord,
                    AtomicOrdering::Acquire | AtomicOrdering::AcquireRelease
                ) {
                    return unsupported("store nguyên tử với Acquire/AcqRel (không hợp lệ)");
                }
                let st = llvm(self.builder.build_store(p, vals[1]))?;
                self.mark_atomic(Some(st), ord, &ty)?;
                self.tag_obl(Some(st), "E0503")?;
                Ok(Some(self.unit_type().const_zero()))
            }
            Intr::AtomicSwap | Intr::AtomicFetchAdd | Intr::AtomicFetchSub => {
                let ty = gargs.first().cloned().unwrap_or_else(Ty::unit);
                let p = self.atomic_slot(vals[0], &ty)?;
                let ord = self.ordering_arg(fx, args, 2)?;
                let op = match intr {
                    Intr::AtomicSwap => AtomicRMWBinOp::Xchg,
                    Intr::AtomicFetchAdd => AtomicRMWBinOp::Add,
                    _ => AtomicRMWBinOp::Sub,
                };
                let old = llvm(
                    self.builder
                        .build_atomicrmw(op, p, vals[1].into_int_value(), ord),
                )?;
                self.tag_obl(old.as_instruction(), "E0503")?;
                Ok(Some(old.into()))
            }
            Intr::AtomicCas => {
                let ty = gargs.first().cloned().unwrap_or_else(Ty::unit);
                let p = self.atomic_slot(vals[0], &ty)?;
                let succ = self.ordering_arg(fx, args, 3)?;
                let fail = self.ordering_arg(fx, args, 4)?;
                if matches!(
                    fail,
                    AtomicOrdering::Release | AtomicOrdering::AcquireRelease
                ) {
                    return unsupported(
                        "compare_exchange: thứ tự thất bại Release/AcqRel (không hợp lệ)",
                    );
                }
                let r = llvm(self.builder.build_cmpxchg(
                    p,
                    vals[1].into_int_value(),
                    vals[2].into_int_value(),
                    succ,
                    fail,
                ))?;
                self.tag_obl(r.as_instruction(), "E0503")?;
                let old = llvm(self.builder.build_extract_value(r, 0, "old"))?;
                let ok = llvm(self.builder.build_extract_value(r, 1, "ok"))?.into_int_value();
                // Result<T,T>: Ok = biến thể 0, Err = biến thể 1; payload = giá trị cũ
                let failed = llvm(self.builder.build_not(ok, "failed"))?;
                let tag = llvm(self.builder.build_int_z_extend(failed, self.i64t(), "tag"))?;
                let result_def = self
                    .t
                    .db
                    .adts
                    .values()
                    .find(|a| self.is_result(a))
                    .map(|a| a.def);
                let Some(rd) = result_def else {
                    return internal("không thấy enum Result của prelude");
                };
                let targs = vec![ty.clone(), ty.clone()];
                let rty = Ty::Adt(rd, targs.clone());
                let et = self.lower_ty(&rty)?.into_struct_type();
                let tmp = self.entry_alloca(fx, et.into(), "cas.res")?;
                let tp = llvm(self.builder.build_struct_gep(et, tmp, 0, "tag"))?;
                llvm(self.builder.build_store(tp, tag))?;
                let pay = llvm(self.builder.build_struct_gep(et, tmp, 1, "pay"))?;
                // cả Ok(T) lẫn Err(T) đều có trường 0 = T ở cùng vị trí ⇒ dùng bố cục biến thể 0
                let vs = self.variant_struct(rd, &targs, 0)?;
                let f0 = llvm(self.builder.build_struct_gep(vs, pay, 0, "f0"))?;
                llvm(self.builder.build_store(f0, old))?;
                Ok(Some(llvm(self.builder.build_load(et, tmp, "cas.v"))?))
            }
            Intr::MutexWith => {
                // with(&self, f, a): khoá thật qua gt-rt; f(&!T, Arg) → R
                let recv = vals[0].into_pointer_value();
                let mty = match &tys[0] {
                    Ty::Ref(_, inner) => (**inner).clone(),
                    other => return internal(format!("Mutex::with trên {other:?}")),
                };
                let mt = self.lower_ty(&mty)?.into_struct_type();
                let lock = llvm(self.builder.build_struct_gep(mt, recv, 1, "lock"))?;
                let val = llvm(self.builder.build_struct_gep(mt, recv, 0, "val"))?;
                let lk_ty = self
                    .ctx
                    .void_type()
                    .fn_type(&[self.ptr_type().into()], false);
                let lockf = self.rt_fn("gritrt_mutex_lock", lk_ty);
                let unlockf = self.rt_fn("gritrt_mutex_unlock", lk_ty);
                let lc = llvm(self.builder.build_call(lockf, &[lock.into()], ""))?;
                self.tag_obl(lc.try_as_basic_value().instruction(), "E0502")?;
                let Ty::Fn(ps, r, _) = &tys[1] else {
                    return internal("Mutex::with: đối số f không phải hàm");
                };
                if self.sig_has_indirect(ps, r)? {
                    return unsupported(
                        "Mutex::with với đối số hoặc kết quả lớn (> 1 024 ô) chưa hỗ trợ (V4-38d)",
                    );
                }
                let ft = self.fn_type(ps, r)?;
                let c = llvm(self.builder.build_indirect_call(
                    ft,
                    vals[1].into_pointer_value(),
                    &[val.into(), vals[2].into()],
                    "with",
                ))?;
                let uc = llvm(self.builder.build_call(unlockf, &[lock.into()], ""))?;
                self.tag_obl(uc.try_as_basic_value().instruction(), "E0502")?;
                Ok(c.try_as_basic_value().basic())
            }
            Intr::CellGet => {
                let Some(Ty::Ref(_, inner)) = tys.first() else {
                    return internal("Cell::get: người nhận lạ");
                };
                let ct = self.lower_ty(inner)?.into_struct_type();
                let Some(vt) = ct.get_field_type_at_index(0) else {
                    return internal("Cell không có trường");
                };
                Ok(Some(llvm(self.builder.build_load(
                    vt,
                    vals[0].into_pointer_value(),
                    "cget",
                ))?))
            }
            Intr::CellSet => {
                llvm(
                    self.builder
                        .build_store(vals[0].into_pointer_value(), vals[1]),
                )?;
                Ok(Some(self.unit_type().const_zero()))
            }
            Intr::Spawn => {
                // spawn(f, a): hộp {f, a} trên heap của runtime; luồng thật chạy bước đệm gọi f(a)
                let a_ty = tys[1].clone();
                // V4-38d (ADR §26.3(5)): đối số/trả về lớn KHÔNG có quy ước gián tiếp ở bước đệm ⇒ exit 3 TƯỜNG MINH trước khi dựng gì (không để lệch chữ ký thành lỗi LLVM)
                if let Ty::Fn(ps, r, _) = &tys[0]
                    && (self.big_lt_of(&a_ty)?.is_some() || self.sig_has_indirect(ps, r)?)
                {
                    return unsupported(
                        "spawn với đối số hoặc kết quả lớn (> 1 024 ô) chưa hỗ trợ (V4-38d); dùng tham chiếu `&` hoặc `Vec`",
                    );
                }
                let tramp = self.trampoline(&a_ty, &tys[0])?;
                let bt = self
                    .ctx
                    .struct_type(&[self.ptr_type().into(), self.lower_ty(&a_ty)?], false);
                let size = self.i64t().const_int(self.td.get_abi_size(&bt), false);
                let alloc_ty = self.ptr_type().fn_type(&[self.i64t().into()], false);
                let alloc = self.rt_fn("gritrt_alloc", alloc_ty);
                let blk = llvm(self.builder.build_call(alloc, &[size.into()], "blk"))?;
                let Some(blk) = blk.try_as_basic_value().basic() else {
                    return internal("gritrt_alloc không trả giá trị");
                };
                let blk = blk.into_pointer_value();
                let fp = llvm(self.builder.build_struct_gep(bt, blk, 0, "bf"))?;
                llvm(self.builder.build_store(fp, vals[0]))?;
                let ap = llvm(self.builder.build_struct_gep(bt, blk, 1, "ba"))?;
                llvm(self.builder.build_store(ap, vals[1]))?;
                let sp_ty = self
                    .ctx
                    .void_type()
                    .fn_type(&[self.ptr_type().into(), self.ptr_type().into()], false);
                let spawn = self.rt_fn("gritrt_spawn", sp_ty);
                let sc = llvm(self.builder.build_call(
                    spawn,
                    &[
                        tramp.as_global_value().as_pointer_value().into(),
                        blk.into(),
                    ],
                    "",
                ))?;
                self.tag_obl(sc.try_as_basic_value().instruction(), "E0501")?;
                Ok(Some(self.unit_type().const_zero()))
            }
        }
    }

    /// Phép bit u32 (Q9). Dịch/xoay: `n < 32` là TIỀN ĐIỀU KIỆN do M7 kiểm (chứng minh hoặc Assert lúc chạy); codegen vẫn tự kiểm lại
    /// (phòng thủ như chia cho 0): `n ≥ 32` ⇒ abort `precondition`, KHÔNG để LLVM sinh poison.
    fn bit_op(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        op: BitOp,
        vals: &[BasicValueEnum<'ctx>],
    ) -> R<BasicValueEnum<'ctx>> {
        let a = vals[0].into_int_value();
        let b = |i: usize| vals[i].into_int_value();
        let r = match op {
            BitOp::And => llvm(self.builder.build_and(a, b(1), "band"))?,
            BitOp::Or => llvm(self.builder.build_or(a, b(1), "bor"))?,
            BitOp::Xor => llvm(self.builder.build_xor(a, b(1), "bxor"))?,
            BitOp::Not => llvm(self.builder.build_not(a, "bnot"))?,
            BitOp::Shl | BitOp::Shr | BitOp::Rotr | BitOp::Rotl => {
                let n = b(1);
                let lim = n.get_type().const_int(32, false);
                let ok = llvm(
                    self.builder
                        .build_int_compare(IntPredicate::ULT, n, lim, "shamt"),
                )?;
                self.guard(fx, ok, abort_kind::PRECONDITION)?;
                match op {
                    BitOp::Shl => llvm(self.builder.build_left_shift(a, n, "shl"))?,
                    BitOp::Shr => llvm(self.builder.build_right_shift(a, n, false, "shr"))?,
                    _ => {
                        let name = if op == BitOp::Rotr {
                            "llvm.fshr"
                        } else {
                            "llvm.fshl"
                        };
                        let Some(intr) = Intrinsic::find(name) else {
                            return internal(format!("không có intrinsic {name}"));
                        };
                        let Some(decl) = intr.get_declaration(&self.module, &[a.get_type().into()])
                        else {
                            return internal(format!("không khai báo được {name}"));
                        };
                        let c = llvm(self.builder.build_call(
                            decl,
                            &[a.into(), a.into(), n.into()],
                            "rot",
                        ))?;
                        match c.try_as_basic_value().basic() {
                            Some(v) => v.into_int_value(),
                            None => return internal("fsh không trả giá trị"),
                        }
                    }
                }
            }
        };
        Ok(r.into())
    }

    /// gọi hàm runtime có giá trị trả về
    fn call_basic(
        &self,
        f: FunctionValue<'ctx>,
        args: &[BasicMetadataValueEnum<'ctx>],
    ) -> R<BasicValueEnum<'ctx>> {
        let c = llvm(self.builder.build_call(f, args, "rt"))?;
        match c.try_as_basic_value().basic() {
            Some(v) => {
                // mọi hàm runtime có giá trị trả về dùng qua đây là I/O qua `Cap` ⇒ lớp E0310 (IR Guard đòi)
                self.tag_obl(v.as_instruction_value(), "E0310")?;
                Ok(v)
            }
            None => internal("hàm runtime không trả giá trị"),
        }
    }

    fn fat_value(
        &self,
        p: PointerValue<'ctx>,
        n: IntValue<'ctx>,
    ) -> R<Option<BasicValueEnum<'ctx>>> {
        let fat = self.fat_type().get_undef();
        let fat = llvm(self.builder.build_insert_value(fat, p, 0, "f0"))?;
        let fat = llvm(self.builder.build_insert_value(fat, n, 1, "f1"))?;
        Ok(Some(fat.as_basic_value_enum()))
    }

    /// tách con trỏ béo `{ptr, len}`
    fn split_fat(&self, v: BasicValueEnum<'ctx>) -> R<(PointerValue<'ctx>, IntValue<'ctx>)> {
        let BasicValueEnum::StructValue(sv) = v else {
            return internal("đối số kỳ vọng con trỏ béo");
        };
        let p = llvm(self.builder.build_extract_value(sv, 0, "p"))?;
        let n = llvm(self.builder.build_extract_value(sv, 1, "n"))?;
        Ok((p.into_pointer_value(), n.into_int_value()))
    }

    fn is_result(&self, a: &AdtDef) -> bool {
        let name = &self.t.defs()[a.def.index()].path;
        name.ends_with("Result") && matches!(&a.kind, AdtKind::Enum(v) if v.len() == 2)
    }

    fn adt_of_intr(&self, intr: Intr) -> Option<gt_resolve::DefId> {
        let l = match intr {
            Intr::AtomicNew => Lang::Atomic,
            Intr::MutexNew => Lang::Mutex,
            _ => Lang::Cell,
        };
        self.t.db.lang.get(&l).copied()
    }

    /// `gritrt_secret_wipe(ptr, size_of ty)` (ADR-P2-03; lớp IR Guard D13): ghi 0 volatile trong runtime (thư viện tĩnh riêng ⇒ O2 không loại được).
    fn secret_wipe(&mut self, ptr: PointerValue<'ctx>, ty: &Ty) -> R<()> {
        let lt = self.lower_ty(ty)?;
        let size = self.td.get_abi_size(&lt);
        let n = self.i64t().const_int(size, false);
        self.secret_wipe_bytes(ptr, n)
    }

    fn secret_wipe_bytes(&mut self, ptr: PointerValue<'ctx>, n: IntValue<'ctx>) -> R<()> {
        let ft = self
            .ctx
            .void_type()
            .fn_type(&[self.ptr_type().into(), self.i64t().into()], false);
        let f = self.rt_fn("gritrt_secret_wipe", ft);
        let c = llvm(self.builder.build_call(f, &[ptr.into(), n.into()], ""))?;
        self.tag_obl(c.try_as_basic_value().instruction(), "D13")
    }

    /// B6 §30.6: ghi 0 bộ đệm `[ptr, cap·size)` của Vec tại `base`, nếu có (`cap ≠ 0`; `cap = 0` ⇔ `ptr` null, chưa cấp).
    /// `cap·size` không tràn: đã kiểm ở lần cấp bộ đệm đó.
    fn wipe_vec_buffer(
        &mut self,
        fx: &Fx<'ctx, '_>,
        vt: StructType<'ctx>,
        base: PointerValue<'ctx>,
        size: u64,
    ) -> R<()> {
        let i64t = self.i64t();
        let ptr_p = llvm(self.builder.build_struct_gep(vt, base, 1, "wb.ptr.p"))?;
        let cap_p = llvm(self.builder.build_struct_gep(vt, base, 3, "wb.cap.p"))?;
        let cap = llvm(self.builder.build_load(i64t, cap_p, "wb.cap"))?.into_int_value();
        let has = llvm(self.builder.build_int_compare(
            IntPredicate::NE,
            cap,
            i64t.const_zero(),
            "wb.has",
        ))?;
        let wipe = self.ctx.append_basic_block(fx.f, "wb.wipe");
        let done = self.ctx.append_basic_block(fx.f, "wb.done");
        llvm(self.builder.build_conditional_branch(has, wipe, done))?;
        self.builder.position_at_end(wipe);
        let p =
            llvm(self.builder.build_load(self.ptr_type(), ptr_p, "wb.ptr"))?.into_pointer_value();
        let n = llvm(
            self.builder
                .build_int_mul(cap, i64t.const_int(size, false), "wb.bytes"),
        )?;
        self.secret_wipe_bytes(p, n)?;
        llvm(self.builder.build_unconditional_branch(done))?;
        self.builder.position_at_end(done);
        Ok(())
    }

    /// kiểu LLVM của `Owned<T>` với `gargs = [T]` (bố cục `{ ptr }`)
    fn owned_struct(&self, gargs: &[Ty]) -> R<StructType<'ctx>> {
        let Some(def) = self.t.db.lang.get(&Lang::Owned).copied() else {
            return internal("thiếu lang item `owned`");
        };
        Ok(self
            .lower_ty(&Ty::Adt(def, gargs.to_vec()))?
            .into_struct_type())
    }

    /// `gritrt_heap_alloc(size_of T, align_of T)` (TCB B5; lớp E0401). Hết bộ nhớ ⇒ runtime abort `heap_exhausted`.
    fn heap_alloc(&mut self, t: &Ty) -> R<PointerValue<'ctx>> {
        let lt = self.lower_ty(t)?;
        let size = self.td.get_abi_size(&lt);
        let align = u64::from(self.td.get_abi_alignment(&lt)).max(1);
        let i64t = self.i64t();
        let ft = self.ptr_type().fn_type(&[i64t.into(), i64t.into()], false);
        let f = self.rt_fn("gritrt_heap_alloc", ft);
        let c = llvm(self.builder.build_call(
            f,
            &[
                i64t.const_int(size, false).into(),
                i64t.const_int(align, false).into(),
            ],
            "heap",
        ))?;
        let Some(p) = c.try_as_basic_value().basic() else {
            return internal("gritrt_heap_alloc không trả giá trị");
        };
        self.tag_obl(p.as_instruction_value(), "E0401")?;
        Ok(p.into_pointer_value())
    }

    /// `gritrt_heap_free(p, size_of T, align_of T)` (TCB B5; lớp E0401): CHỈ gọi ở `into_inner` và drop glue của `Owned` (đúng một lần nhờ M6 + cờ drop).
    fn heap_free(&mut self, p: PointerValue<'ctx>, t: &Ty) -> R<()> {
        let lt = self.lower_ty(t)?;
        let size = self.td.get_abi_size(&lt);
        let align = u64::from(self.td.get_abi_alignment(&lt)).max(1);
        let i64t = self.i64t();
        let ft = self
            .ctx
            .void_type()
            .fn_type(&[self.ptr_type().into(), i64t.into(), i64t.into()], false);
        let f = self.rt_fn("gritrt_heap_free", ft);
        let c = llvm(self.builder.build_call(
            f,
            &[
                p.into(),
                i64t.const_int(size, false).into(),
                i64t.const_int(align, false).into(),
            ],
            "",
        ))?;
        self.tag_obl(c.try_as_basic_value().instruction(), "E0401")
    }

    /// kiểu LLVM của `Vec<'a, T>` với `gargs = [T]`
    fn vec_struct(&self, gargs: &[Ty]) -> R<StructType<'ctx>> {
        let Some(def) = self.t.db.lang.get(&Lang::Vec).copied() else {
            return internal("thiếu lang item `vec`");
        };
        Ok(self
            .lower_ty(&Ty::Adt(def, gargs.to_vec()))?
            .into_struct_type())
    }

    /// Cấp khối MỚI đủ `ncap` phần tử trong Arena của Vec, sao chép `len` phần tử cũ, cập nhật `ptr/cap` (dùng chung cho `push` và
    /// `reserve`). `ncap·size` tràn ⇒ abort `overflow`; hết Arena ⇒ abort `arena_exhausted` (runtime). Gọi khi `ncap > cap`.
    fn vec_grow_to(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        vt: StructType<'ctx>,
        base: PointerValue<'ctx>,
        ncap: IntValue<'ctx>,
        size: u64,
        align: u32,
    ) -> R<()> {
        let i64t = self.i64t();
        let ptr_p = llvm(self.builder.build_struct_gep(vt, base, 1, "ptr.p"))?;
        let len_p = llvm(self.builder.build_struct_gep(vt, base, 2, "len.p"))?;
        let cap_p = llvm(self.builder.build_struct_gep(vt, base, 3, "cap.p"))?;
        let len = llvm(self.builder.build_load(i64t, len_p, "len"))?.into_int_value();
        let sz = i64t.const_int(size, false);
        let by = self
            .call_intrinsic("llvm.umul.with.overflow", ncap, sz)?
            .into_struct_value();
        let by_v = llvm(self.builder.build_extract_value(by, 0, "bytes"))?.into_int_value();
        let by_o = llvm(self.builder.build_extract_value(by, 1, "bytes.o"))?.into_int_value();
        let ok = llvm(self.builder.build_not(by_o, "bytes.ok"))?;
        self.guard(fx, ok, abort_kind::OVERFLOW)?;
        // handle của Arena: Vec.arena -> &!Arena -> { i32 }
        let ar_p = llvm(self.builder.build_struct_gep(vt, base, 0, "arena.p"))?;
        let ar =
            llvm(self.builder.build_load(self.ptr_type(), ar_p, "arena"))?.into_pointer_value();
        let i32t = self.ctx.i32_type();
        let h = llvm(self.builder.build_load(i32t, ar, "ah"))?;
        let ft = self
            .ptr_type()
            .fn_type(&[i32t.into(), i64t.into(), i64t.into()], false);
        let f = self.rt_fn("gritrt_arena_alloc", ft);
        let c = llvm(self.builder.build_call(
            f,
            &[
                h.into(),
                by_v.into(),
                i64t.const_int(u64::from(align), false).into(),
            ],
            "va",
        ))?;
        let Some(np) = c.try_as_basic_value().basic() else {
            return internal("gritrt_arena_alloc không trả giá trị");
        };
        self.tag_obl(np.as_instruction_value(), "E0405")?;
        let np = np.into_pointer_value();
        let old =
            llvm(self.builder.build_load(self.ptr_type(), ptr_p, "old"))?.into_pointer_value();
        // len ≤ cap và cap*size không tràn (đã kiểm ở lần cấp trước) ⇒ len*size không tràn
        let used = llvm(self.builder.build_int_mul(len, sz, "used"))?;
        self.memcpy_nonempty(fx, np, align, old, align, used)?;
        // B6 §30.6: nội dung có thể sẽ vào `Secret`; bộ đệm cũ không còn ai trỏ tới sau dòng này nên phải ghi 0 ngay (`&!self` ⇒ không còn mượn)
        if self.t.db.secret_used {
            self.wipe_vec_buffer(fx, vt, base, size)?;
        }
        llvm(self.builder.build_store(ptr_p, np))?;
        llvm(self.builder.build_store(cap_p, ncap))?;
        Ok(())
    }

    /// V3-23: `llvm.memcpy` với con trỏ `null` là UB ngay cả khi độ dài 0 ⇒ chỉ chép khi `len != 0`
    fn memcpy_nonempty(
        &mut self,
        fx: &Fx<'ctx, '_>,
        dst: PointerValue<'ctx>,
        da: u32,
        src: PointerValue<'ctx>,
        sa: u32,
        len: IntValue<'ctx>,
    ) -> R<()> {
        let nz = llvm(self.builder.build_int_compare(
            IntPredicate::NE,
            len,
            len.get_type().const_zero(),
            "cpy.nz",
        ))?;
        let doit = self.ctx.append_basic_block(fx.f, "cpy.do");
        let done = self.ctx.append_basic_block(fx.f, "cpy.done");
        llvm(self.builder.build_conditional_branch(nz, doit, done))?;
        self.builder.position_at_end(doit);
        llvm(self.builder.build_memcpy(dst, da, src, sa, len))?;
        llvm(self.builder.build_unconditional_branch(done))?;
        self.builder.position_at_end(done);
        Ok(())
    }

    /// alloca ở khối ĐẦU của hàm (không phình ngăn xếp khi nằm trong vòng lặp)
    fn entry_alloca(
        &self,
        fx: &Fx<'ctx, '_>,
        ty: BasicTypeEnum<'ctx>,
        name: &str,
    ) -> R<PointerValue<'ctx>> {
        let here = self.builder.get_insert_block();
        let Some(entry) = fx.f.get_first_basic_block() else {
            return internal("hàm không có khối đầu");
        };
        match entry.get_first_instruction() {
            Some(i) => self.builder.position_before(&i),
            None => self.builder.position_at_end(entry),
        }
        let a = llvm(self.builder.build_alloca(ty, name))?;
        if let Some(h) = here {
            self.builder.position_at_end(h);
        }
        Ok(a)
    }

    /// `gritrt_utf8_valid(p, n) != 0` (kiểm RFC 3629 bằng `std::str::from_utf8` ở runtime)
    fn utf8_valid(&mut self, p: PointerValue<'ctx>, n: IntValue<'ctx>) -> R<IntValue<'ctx>> {
        let i32t = self.ctx.i32_type();
        let ft = i32t.fn_type(&[self.ptr_type().into(), self.i64t().into()], false);
        let f = self.rt_fn("gritrt_utf8_valid", ft);
        let c = llvm(self.builder.build_call(f, &[p.into(), n.into()], "u8v"))?;
        let Some(r) = c.try_as_basic_value().basic() else {
            return internal("gritrt_utf8_valid không trả giá trị");
        };
        llvm(self.builder.build_int_compare(
            IntPredicate::NE,
            r.into_int_value(),
            i32t.const_zero(),
            "valid",
        ))
    }

    /// Thêm `n` byte từ `src` vào cuối `Vec<u8>` ở `base`: `len + n` tràn ⇒ abort `overflow`; cần chỗ thì cấp khối mới (≥ gấp đôi, ≥ 16).
    fn vec_extend(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        base: PointerValue<'ctx>,
        src: PointerValue<'ctx>,
        n: IntValue<'ctx>,
    ) -> R<()> {
        let vt = self.vec_struct(&[Ty::Int(IntTy::U8)])?;
        let i64t = self.i64t();
        let len_p = llvm(self.builder.build_struct_gep(vt, base, 2, "len.p"))?;
        let cap_p = llvm(self.builder.build_struct_gep(vt, base, 3, "cap.p"))?;
        let ptr_p = llvm(self.builder.build_struct_gep(vt, base, 1, "ptr.p"))?;
        let len = llvm(self.builder.build_load(i64t, len_p, "len"))?.into_int_value();
        let cap = llvm(self.builder.build_load(i64t, cap_p, "cap"))?.into_int_value();
        let sum = self
            .call_intrinsic("llvm.uadd.with.overflow", len, n)?
            .into_struct_value();
        let sum_v = llvm(self.builder.build_extract_value(sum, 0, "sum"))?.into_int_value();
        let sum_o = llvm(self.builder.build_extract_value(sum, 1, "sum.o"))?.into_int_value();
        let ok = llvm(self.builder.build_not(sum_o, "sum.ok"))?;
        self.guard(fx, ok, abort_kind::OVERFLOW)?;
        let need = llvm(
            self.builder
                .build_int_compare(IntPredicate::UGT, sum_v, cap, "need"),
        )?;
        let grow = self.ctx.append_basic_block(fx.f, "ext.grow");
        let copy = self.ctx.append_basic_block(fx.f, "ext.copy");
        llvm(self.builder.build_conditional_branch(need, grow, copy))?;
        self.builder.position_at_end(grow);
        let dbl = self
            .call_intrinsic("llvm.umul.with.overflow", cap, i64t.const_int(2, false))?
            .into_struct_value();
        let dbl_v = llvm(self.builder.build_extract_value(dbl, 0, "dbl"))?.into_int_value();
        let dbl_o = llvm(self.builder.build_extract_value(dbl, 1, "dbl.o"))?.into_int_value();
        let ok = llvm(self.builder.build_not(dbl_o, "dbl.ok"))?;
        self.guard(fx, ok, abort_kind::OVERFLOW)?;
        let lt = llvm(
            self.builder
                .build_int_compare(IntPredicate::ULT, dbl_v, sum_v, "lt"),
        )?;
        let m1 = llvm(self.builder.build_select(lt, sum_v, dbl_v, "m1"))?.into_int_value();
        let sixteen = i64t.const_int(16, false);
        let lt16 = llvm(
            self.builder
                .build_int_compare(IntPredicate::ULT, m1, sixteen, "lt16"),
        )?;
        let ncap = llvm(self.builder.build_select(lt16, sixteen, m1, "ncap"))?.into_int_value();
        self.vec_grow_to(fx, vt, base, ncap, 1, 1)?;
        llvm(self.builder.build_unconditional_branch(copy))?;
        self.builder.position_at_end(copy);
        let cur =
            llvm(self.builder.build_load(self.ptr_type(), ptr_p, "cur"))?.into_pointer_value();
        let i8t: BasicTypeEnum<'ctx> = self.ctx.i8_type().into();
        let dst = self.gep(i8t, cur, &[len])?;
        self.memcpy_nonempty(fx, dst, 1, src, 1, n)?;
        llvm(self.builder.build_store(len_p, sum_v))?;
        Ok(())
    }

    /// `Text::push_char`: mã hoá UTF-8 (1–4 byte) vào bộ đệm 4 byte rồi `vec_extend`. `char` của Grit luôn là giá trị vô hướng hợp lệ (literal
    /// hoặc `u8 as char`).
    fn text_push_char(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        base: PointerValue<'ctx>,
        c: IntValue<'ctx>,
    ) -> R<()> {
        let i32t = self.ctx.i32_type();
        let i8t = self.ctx.i8_type();
        let k = |v: u64| i32t.const_int(v, false);
        let b = &self.builder;
        let lt = |v: u64, n: &str| llvm(b.build_int_compare(IntPredicate::ULT, c, k(v), n));
        let (l1, l2, l3) = (lt(0x80, "l1")?, lt(0x800, "l2")?, lt(0x1_0000, "l3")?);
        let sel = |cnd: IntValue<'ctx>, a: IntValue<'ctx>, d: IntValue<'ctx>, n: &str| {
            llvm(b.build_select(cnd, a, d, n)).map(BasicValueEnum::into_int_value)
        };
        let n4 = sel(l3, k(3), k(4), "n4")?;
        let n3 = sel(l2, k(2), n4, "n3")?;
        let nn = sel(l1, k(1), n3, "n")?;
        let shr = |x: IntValue<'ctx>, s: u64, n: &str| llvm(b.build_right_shift(x, k(s), false, n));
        let and = |x: IntValue<'ctx>, m: u64, n: &str| llvm(b.build_and(x, k(m), n));
        let or = |x: IntValue<'ctx>, m: u64, n: &str| llvm(b.build_or(x, k(m), n));
        // byte đầu
        let h2 = or(shr(c, 6, "s6")?, 0xC0, "h2")?;
        let h3 = or(shr(c, 12, "s12")?, 0xE0, "h3")?;
        let h4 = or(shr(c, 18, "s18")?, 0xF0, "h4")?;
        let b0 = {
            let t = sel(l2, h2, sel(l3, h3, h4, "t34")?, "t234")?;
            sel(l1, c, t, "b0")?
        };
        // các byte nối: 0x80 | 6 bit
        let cont = |x: IntValue<'ctx>, s: u64, n: &str| -> R<IntValue<'ctx>> {
            let sh = if s == 0 { x } else { shr(x, s, "cs")? };
            or(and(sh, 0x3F, "cm")?, 0x80, n)
        };
        let (c0, c6, c12) = (cont(c, 0, "c0")?, cont(c, 6, "c6")?, cont(c, 12, "c12")?);
        let eq = |v: u64, n: &str| llvm(b.build_int_compare(IntPredicate::EQ, nn, k(v), n));
        let (e2, e3) = (eq(2, "e2")?, eq(3, "e3")?);
        // b1: n=2 → c0; n=3 → c6; n=4 → c12
        let b1 = sel(e2, c0, sel(e3, c6, c12, "b1b")?, "b1")?;
        // b2: n=3 → c0; n=4 → c6
        let b2 = sel(e3, c0, c6, "b2")?;
        let b3 = c0;
        let buf_ty = i8t.array_type(4);
        let buf = self.entry_alloca(fx, buf_ty.into(), "u8buf")?;
        let tr = |x: IntValue<'ctx>, n: &str| llvm(self.builder.build_int_truncate(x, i8t, n));
        for (i, v) in [b0, b1, b2, b3].into_iter().enumerate() {
            let slot = self.gep(i8t.into(), buf, &[self.i64t().const_int(i as u64, false)])?;
            let t = tr(v, "tb")?;
            llvm(self.builder.build_store(slot, t))?;
        }
        let n64 = llvm(self.builder.build_int_z_extend(nn, self.i64t(), "n64"))?;
        self.vec_extend(fx, base, buf, n64)
    }

    /// `str::slice(from, to)`: `from ≤ to ≤ len` và cả hai đầu ở BIÊN KÝ TỰ (byte đó không phải byte nối `10xxxxxx`); sai ⇒ abort `slice_range`.
    fn str_slice(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        vals: &[BasicValueEnum<'ctx>],
    ) -> R<Option<BasicValueEnum<'ctx>>> {
        let [fat, from, to] = vals else {
            return internal("str::slice: sai số đối số");
        };
        let (p, n) = self.split_fat(*fat)?;
        let (from, to) = (from.into_int_value(), to.into_int_value());
        let c1 = llvm(
            self.builder
                .build_int_compare(IntPredicate::ULE, from, to, "f<=t"),
        )?;
        self.guard(fx, c1, abort_kind::SLICE_RANGE)?;
        let c2 = llvm(
            self.builder
                .build_int_compare(IntPredicate::ULE, to, n, "t<=n"),
        )?;
        self.guard(fx, c2, abort_kind::SLICE_RANGE)?;
        for idx in [from, to] {
            let at_end = llvm(
                self.builder
                    .build_int_compare(IntPredicate::EQ, idx, n, "at_end"),
            )?;
            let before = self
                .builder
                .get_insert_block()
                .ok_or_else(|| CodegenError::Internal("không có khối hiện tại".to_string()))?;
            let chk = self.ctx.append_basic_block(fx.f, "bound.chk");
            let join = self.ctx.append_basic_block(fx.f, "bound.join");
            llvm(self.builder.build_conditional_branch(at_end, join, chk))?;
            self.builder.position_at_end(chk);
            let i8t: BasicTypeEnum<'ctx> = self.ctx.i8_type().into();
            let bp = self.gep(i8t, p, &[idx])?;
            let byte =
                llvm(self.builder.build_load(self.ctx.i8_type(), bp, "byte"))?.into_int_value();
            let masked = llvm(self.builder.build_and(
                byte,
                self.ctx.i8_type().const_int(0xC0, false),
                "m",
            ))?;
            let ok2 = llvm(self.builder.build_int_compare(
                IntPredicate::NE,
                masked,
                self.ctx.i8_type().const_int(0x80, false),
                "isbound",
            ))?;
            let chk_end = self
                .builder
                .get_insert_block()
                .ok_or_else(|| CodegenError::Internal("không có khối hiện tại".to_string()))?;
            llvm(self.builder.build_unconditional_branch(join))?;
            self.builder.position_at_end(join);
            let phi = llvm(self.builder.build_phi(self.ctx.bool_type(), "ok"))?;
            phi.add_incoming(&[
                (&self.ctx.bool_type().const_int(1, false), before),
                (&ok2, chk_end),
            ]);
            self.guard(
                fx,
                phi.as_basic_value().into_int_value(),
                abort_kind::SLICE_RANGE,
            )?;
        }
        let i8t: BasicTypeEnum<'ctx> = self.ctx.i8_type().into();
        let np = self.gep(i8t, p, &[from])?;
        let nl = llvm(self.builder.build_int_sub(to, from, "slen"))?;
        self.fat_value(np, nl)
    }

    /// `Vec::reserve(&!self, n)`: bảo đảm `cap ≥ n` bằng MỘT lần cấp khối (không gấp đôi); `n ≤ cap` thì không làm gì.
    fn vec_reserve(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        gargs: &[Ty],
        vals: &[BasicValueEnum<'ctx>],
    ) -> R<Option<BasicValueEnum<'ctx>>> {
        let [vp, n] = vals else {
            return internal("Vec::reserve: sai số đối số");
        };
        let Some(et) = gargs.first() else {
            return internal("Vec::reserve thiếu đối số kiểu");
        };
        let vt = self.vec_struct(gargs)?;
        let elem = self.lower_ty(et)?;
        let size = self.td.get_abi_size(&elem);
        let align = self.td.get_abi_alignment(&elem).max(1);
        let base = vp.into_pointer_value();
        let cap_p = llvm(self.builder.build_struct_gep(vt, base, 3, "cap.p"))?;
        let cap = llvm(self.builder.build_load(self.i64t(), cap_p, "cap"))?.into_int_value();
        let need = llvm(self.builder.build_int_compare(
            IntPredicate::UGT,
            n.into_int_value(),
            cap,
            "need",
        ))?;
        let grow = self.ctx.append_basic_block(fx.f, "vec.reserve");
        let done = self.ctx.append_basic_block(fx.f, "vec.reserved");
        llvm(self.builder.build_conditional_branch(need, grow, done))?;
        self.builder.position_at_end(grow);
        self.vec_grow_to(fx, vt, base, n.into_int_value(), size, align)?;
        llvm(self.builder.build_unconditional_branch(done))?;
        self.builder.position_at_end(done);
        Ok(Some(self.unit_type().const_zero()))
    }

    /// `Vec::push` (TCB, docs/TCB_INTRINSICS.md): tăng trưởng gấp đôi (tối thiểu 4) bằng cách cấp khối MỚI trong Arena rồi `memcpy`;
    /// tràn `cap*2` hoặc `cap*size` ⇒ abort `overflow`; hết Arena ⇒ abort `arena_exhausted` (từ runtime). Bất biến: `len ≤ cap`,
    /// `[0,len)` đã khởi tạo, `ptr` thuộc Arena còn sống (M6 giữ `&!Arena` độc quyền).
    fn vec_push(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        gargs: &[Ty],
        vals: &[BasicValueEnum<'ctx>],
    ) -> R<Option<BasicValueEnum<'ctx>>> {
        let [vp, x] = vals else {
            return internal("Vec::push: sai số đối số");
        };
        let Some(et) = gargs.first() else {
            return internal("Vec::push thiếu đối số kiểu");
        };
        let vt = self.vec_struct(gargs)?;
        let elem = self.lower_ty(et)?;
        let size = self.td.get_abi_size(&elem);
        let align = self.td.get_abi_alignment(&elem).max(1);
        let i64t = self.i64t();
        let base = vp.into_pointer_value();
        let ptr_p = llvm(self.builder.build_struct_gep(vt, base, 1, "ptr.p"))?;
        let len_p = llvm(self.builder.build_struct_gep(vt, base, 2, "len.p"))?;
        let cap_p = llvm(self.builder.build_struct_gep(vt, base, 3, "cap.p"))?;
        let len = llvm(self.builder.build_load(i64t, len_p, "len"))?.into_int_value();
        let cap = llvm(self.builder.build_load(i64t, cap_p, "cap"))?.into_int_value();
        let full = llvm(
            self.builder
                .build_int_compare(IntPredicate::EQ, len, cap, "full"),
        )?;
        let grow = self.ctx.append_basic_block(fx.f, "vec.grow");
        let store = self.ctx.append_basic_block(fx.f, "vec.store");
        llvm(self.builder.build_conditional_branch(full, grow, store))?;
        // ---- tăng trưởng
        self.builder.position_at_end(grow);
        let two = i64t.const_int(2, false);
        let dbl = self
            .call_intrinsic("llvm.umul.with.overflow", cap, two)?
            .into_struct_value();
        let dbl_v = llvm(self.builder.build_extract_value(dbl, 0, "dbl"))?.into_int_value();
        let dbl_o = llvm(self.builder.build_extract_value(dbl, 1, "dbl.o"))?.into_int_value();
        let ok = llvm(self.builder.build_not(dbl_o, "dbl.ok"))?;
        self.guard(fx, ok, abort_kind::OVERFLOW)?;
        let four = i64t.const_int(4, false);
        let is_small =
            llvm(
                self.builder
                    .build_int_compare(IntPredicate::ULT, dbl_v, four, "small"),
            )?;
        let ncap = llvm(self.builder.build_select(is_small, four, dbl_v, "ncap"))?.into_int_value();
        self.vec_grow_to(fx, vt, base, ncap, size, align)?;
        llvm(self.builder.build_unconditional_branch(store))?;
        // ---- ghi phần tử và tăng len
        self.builder.position_at_end(store);
        let cur =
            llvm(self.builder.build_load(self.ptr_type(), ptr_p, "cur"))?.into_pointer_value();
        let slot = self.gep(elem, cur, &[len])?;
        llvm(self.builder.build_store(slot, *x))?;
        let nl = llvm(
            self.builder
                .build_int_add(len, i64t.const_int(1, false), "len1"),
        )?;
        llvm(self.builder.build_store(len_p, nl))?;
        Ok(Some(self.unit_type().const_zero()))
    }

    /// Dựng `Result<X, IoError>` từ mã trả về `h` của hàm runtime I/O: `h ≥ 0` ⇒ `Ok` (`X` = `File { x: h }` nếu `file_payload`, ngược lại `()`),
    /// `h < 0` ⇒ `Err(IoError)` với biến thể thứ `-(h+1)` (NotFound, Denied, Invalid, Other).
    /// `Option::is_some(&self)` / `Option::unwrap(self)` (TCB A, 2026-11-30). Bố cục enum `{ i64 thẻ, payload }`, `Some` = biến thể 1
    /// (thứ tự khai báo `⊔ Option<T> { None, Some(T) }` của prelude là hợp đồng). `unwrap` KIỂM LẠI thẻ (phòng thủ như `shl`): M7 đã chứng
    /// minh `⊳ self.is_some()` hoặc chèn `Assert` lúc chạy, nên `None` không tới được đây trừ khi lỗi TCB ⇒ abort `precondition`.
    fn option_op(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        intr: Intr,
        tys: &[Ty],
        vals: &[BasicValueEnum<'ctx>],
    ) -> R<BasicValueEnum<'ctx>> {
        let (opt_ty, ptr) = match (intr, tys.first(), vals.first()) {
            (Intr::OptIsSome, Some(Ty::Ref(_, inner)), Some(v)) => {
                ((**inner).clone(), v.into_pointer_value())
            }
            (Intr::OptUnwrap, Some(t), Some(v)) => {
                let et = self.lower_ty(t)?;
                let tmp = self.entry_alloca(fx, et, "opt.tmp")?;
                llvm(self.builder.build_store(tmp, *v))?;
                (t.clone(), tmp)
            }
            _ => return internal("Option::is_some/unwrap: đối số không đúng dạng"),
        };
        let Ty::Adt(def, targs) = &opt_ty else {
            return internal("Option::is_some/unwrap trên kiểu không phải Option");
        };
        let et = self.lower_ty(&opt_ty)?.into_struct_type();
        let tag_p = llvm(self.builder.build_struct_gep(et, ptr, 0, "opt.tag"))?;
        let tag = llvm(self.builder.build_load(self.i64t(), tag_p, "opt.disc"))?.into_int_value();
        let is_some = llvm(self.builder.build_int_compare(
            IntPredicate::EQ,
            tag,
            self.i64t().const_int(1, false),
            "opt.some",
        ))?;
        if intr == Intr::OptIsSome {
            return Ok(is_some.into());
        }
        self.guard(fx, is_some, abort_kind::PRECONDITION)?;
        let pay = llvm(self.builder.build_struct_gep(et, ptr, 1, "opt.pay"))?;
        let vs = self.variant_struct(*def, targs, 1)?;
        let f0 = llvm(self.builder.build_struct_gep(vs, pay, 0, "opt.v"))?;
        let Some(t) = targs.first() else {
            return internal("Option thiếu đối số kiểu");
        };
        let lt = self.lower_ty(t)?;
        let val = llvm(self.builder.build_load(lt, f0, "opt.val"))?;
        // V3-14a (D13): `unwrap` chép `Option<T>` vào ô tạm `opt.tmp`; giá trị đã nạp vào thanh ghi ⇒ xoá bản Secret còn trên ngăn xếp
        if intr == Intr::OptUnwrap && self.t.db.secret_used && self.t.db.contains_secret(&opt_ty) {
            self.secret_wipe(ptr, &opt_ty)?;
        }
        Ok(val)
    }

    /// `Cap<Env>::var` → `Option<&str>`: tay cầm `h ≥ 0` ⇒ `Some(khung nhìn bảng tệp h)`, ngược lại `None` (TCB A, 2026-11-30).
    fn env_var_option(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        dest_ty: &Ty,
        h: IntValue<'ctx>,
    ) -> R<BasicValueEnum<'ctx>> {
        let i32t = self.ctx.i32_type();
        let Ty::Adt(od, targs) = dest_ty else {
            return internal("Cap<Env>::var không trả Option");
        };
        let et = self.lower_ty(dest_ty)?.into_struct_type();
        let tmp = self.entry_alloca(fx, et.into(), "env.res")?;
        let ok = llvm(self.builder.build_int_compare(
            IntPredicate::SGE,
            h,
            i32t.const_zero(),
            "env.has",
        ))?;
        let someb = self.ctx.append_basic_block(fx.f, "env.some");
        let noneb = self.ctx.append_basic_block(fx.f, "env.none");
        let end = self.ctx.append_basic_block(fx.f, "env.end");
        llvm(self.builder.build_conditional_branch(ok, someb, noneb))?;
        self.builder.position_at_end(someb);
        let len_ty = self.i64t().fn_type(&[i32t.into()], false);
        let fl = self.rt_fn("gritrt_file_len", len_ty);
        let l = self.call_basic(fl, &[h.into()])?;
        let ptr_ty = self.ptr_type().fn_type(&[i32t.into()], false);
        let fp = self.rt_fn("gritrt_file_ptr", ptr_ty);
        let p = self.call_basic(fp, &[h.into()])?;
        let Some(view) = self.fat_value(p.into_pointer_value(), l.into_int_value())? else {
            return internal("Cap<Env>::var: không dựng được &str");
        };
        let tag = llvm(self.builder.build_struct_gep(et, tmp, 0, "tag"))?;
        llvm(
            self.builder
                .build_store(tag, self.i64t().const_int(1, false)),
        )?;
        let pay = llvm(self.builder.build_struct_gep(et, tmp, 1, "pay"))?;
        let v1 = self.variant_struct(*od, targs, 1)?;
        let f0 = llvm(self.builder.build_struct_gep(v1, pay, 0, "somef"))?;
        llvm(self.builder.build_store(f0, view))?;
        llvm(self.builder.build_unconditional_branch(end))?;
        self.builder.position_at_end(noneb);
        let tag = llvm(self.builder.build_struct_gep(et, tmp, 0, "tag"))?;
        llvm(self.builder.build_store(tag, self.i64t().const_zero()))?;
        llvm(self.builder.build_unconditional_branch(end))?;
        self.builder.position_at_end(end);
        llvm(self.builder.build_load(et, tmp, "env.opt"))
    }

    fn io_result(
        &mut self,
        fx: &mut Fx<'ctx, '_>,
        dest_ty: &Ty,
        h: IntValue<'ctx>,
        file_payload: bool,
    ) -> R<BasicValueEnum<'ctx>> {
        let i32t = self.ctx.i32_type();
        let Ty::Adt(rd, targs) = dest_ty else {
            return internal("hàm I/O không trả Result");
        };
        let et = self.lower_ty(dest_ty)?.into_struct_type();
        let tmp = self.entry_alloca(fx, et.into(), "io.res")?;
        let ok =
            llvm(
                self.builder
                    .build_int_compare(IntPredicate::SGE, h, i32t.const_zero(), "isok"),
            )?;
        let okb = self.ctx.append_basic_block(fx.f, "io.ok");
        let errb = self.ctx.append_basic_block(fx.f, "io.err");
        let end = self.ctx.append_basic_block(fx.f, "io.end");
        llvm(self.builder.build_conditional_branch(ok, okb, errb))?;
        // Ok(..)
        self.builder.position_at_end(okb);
        let tag = llvm(self.builder.build_struct_gep(et, tmp, 0, "tag"))?;
        llvm(self.builder.build_store(tag, self.i64t().const_zero()))?;
        if file_payload {
            let pay = llvm(self.builder.build_struct_gep(et, tmp, 1, "pay"))?;
            let v0 = self.variant_struct(*rd, targs, 0)?;
            let f0 = llvm(self.builder.build_struct_gep(v0, pay, 0, "okf"))?;
            let file_ty = self.lower_ty(&targs[0])?.into_struct_type();
            let fx0 = llvm(self.builder.build_struct_gep(file_ty, f0, 0, "fx"))?;
            llvm(self.builder.build_store(fx0, h))?;
        }
        llvm(self.builder.build_unconditional_branch(end))?;
        // Err(IoError)
        self.builder.position_at_end(errb);
        let tag = llvm(self.builder.build_struct_gep(et, tmp, 0, "tag"))?;
        llvm(
            self.builder
                .build_store(tag, self.i64t().const_int(1, false)),
        )?;
        let pay = llvm(self.builder.build_struct_gep(et, tmp, 1, "pay"))?;
        let v1 = self.variant_struct(*rd, targs, 1)?;
        let f1 = llvm(self.builder.build_struct_gep(v1, pay, 0, "errf"))?;
        let ioe_ty = self.lower_ty(&targs[1])?.into_struct_type();
        let etag = llvm(self.builder.build_struct_gep(ioe_ty, f1, 0, "etag"))?;
        let neg = llvm(self.builder.build_int_neg(h, "neg"))?;
        let k = llvm(
            self.builder
                .build_int_sub(neg, i32t.const_int(1, false), "k"),
        )?;
        let k64 = llvm(self.builder.build_int_z_extend(k, self.i64t(), "k64"))?;
        llvm(self.builder.build_store(etag, k64))?;
        llvm(self.builder.build_unconditional_branch(end))?;
        self.builder.position_at_end(end);
        llvm(self.builder.build_load(et, tmp, "io.v"))
    }

    fn rt_fn(&mut self, name: &str, ty: FunctionType<'ctx>) -> FunctionValue<'ctx> {
        match self.module.get_function(name) {
            Some(f) => f,
            None => self.module.add_function(name, ty, None),
        }
    }

    fn mark_atomic(
        &self,
        inst: Option<inkwell::values::InstructionValue<'ctx>>,
        ord: AtomicOrdering,
        ty: &Ty,
    ) -> R<()> {
        let Some(inst) = inst else {
            return internal("thao tác nguyên tử không phải lệnh");
        };
        llvm(inst.set_atomic_ordering(ord))?;
        let sz = self.td.get_abi_size(&self.lower_ty(ty)?);
        llvm(inst.set_alignment(u32::try_from(sz).unwrap_or(8)))?;
        Ok(())
    }

    /// Bước đệm theo kiểu đối số: `void tramp(ptr blk)` đọc {f, a} rồi gọi `f(a)`.
    fn trampoline(&mut self, a_ty: &Ty, f_ty: &Ty) -> R<FunctionValue<'ctx>> {
        if let Some(t) = self.tramps.get(a_ty) {
            return Ok(*t);
        }
        let Ty::Fn(ps, r, _) = f_ty else {
            return internal("spawn: f không phải hàm");
        };
        if self.sig_has_indirect(ps, r)? {
            return unsupported("spawn với đối số hoặc kết quả lớn chưa hỗ trợ (V4-38d)");
        }
        let ft = self.fn_type(ps, r)?;
        let at = self.lower_ty(a_ty)?;
        let bt = self.ctx.struct_type(&[self.ptr_type().into(), at], false);
        let fnty = self
            .ctx
            .void_type()
            .fn_type(&[self.ptr_type().into()], false);
        let f = self
            .module
            .add_function(&format!("gt.tramp.{}", self.tramps.len()), fnty, None);
        let here = self.builder.get_insert_block();
        let bb = self.ctx.append_basic_block(f, "entry");
        self.builder.position_at_end(bb);
        let Some(blk) = f.get_nth_param(0) else {
            return internal("thiếu tham số bước đệm");
        };
        let blk = blk.into_pointer_value();
        let fp = llvm(self.builder.build_struct_gep(bt, blk, 0, "bf"))?;
        let fv = llvm(self.builder.build_load(self.ptr_type(), fp, "f"))?;
        let ap = llvm(self.builder.build_struct_gep(bt, blk, 1, "ba"))?;
        let av = llvm(self.builder.build_load(at, ap, "a"))?;
        // FB-C41 (Gemini G-04): hộp heap của spawn không được giải phóng trước khi tiến trình kết thúc ⇒ xoá bản Secret ngay sau khi nạp
        if self.t.db.secret_used && self.t.db.contains_secret(a_ty) {
            self.secret_wipe(ap, a_ty)?;
        }
        llvm(
            self.builder
                .build_indirect_call(ft, fv.into_pointer_value(), &[av.into()], ""),
        )?;
        llvm(self.builder.build_return(None))?;
        if let Some(h) = here {
            self.builder.position_at_end(h);
        }
        self.tramps.insert(a_ty.clone(), f);
        Ok(f)
    }
}

#[allow(dead_code)]
fn _assert_traits(_: &dyn BasicValue<'_>, _: Local) {}

/// Kiểm kê GĐ1 (ROADMAP 1.1, 2026-11-30): backend có đường hạ cho hàm prelude KHÔNG thân MIR mang khoá `key` (`$prelude::…`) không.
/// Chỉ để test quét prelude (`crates/gt-driver/tests/prelude_lowered.rs`): khai báo mới mà không hạ ⇒ test đỏ, không chờ `build` mã 3.
#[must_use]
pub fn lowers_prelude_fn(key: &str) -> bool {
    Cg::intr_of(key).is_some()
}

/// Tập symbol mà IR ĐƯỢC PHÉP định nghĩa (IR Guard đối chiếu, ADR-032 phụ lục A): tính ĐỘC LẬP với việc hạ, từ bảng instance của M4
/// (`TypesOutput.instances`) và các thân MIR (thân hợp đồng ánh về hàm của nó qua `sig_node`). Đã sắp, không trùng.
#[must_use]
pub fn expected_instances(t: &TypesOutput, bodies: &[Body]) -> Vec<String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    for b in bodies {
        if matches!(b.kind, BodyKind::Const | BodyKind::Static) {
            // `□`/`■` không generic: không nằm trong bảng instance, luôn đúng một instance không đối số
            out.insert(gt_types::instance_name(&b.key, &[], &t.resolve.defs).0);
            continue;
        }
        let instances = if t.file_name(b.sig_node) == "<prelude>" {
            // Intrinsic không có symbol hàm. Chỉ thân hợp đồng được phép.
            if !matches!(b.kind, BodyKind::Pre | BodyKind::Post) {
                continue;
            }
            if t.db.fn_params(b.sig_node).is_empty() {
                out.insert(gt_types::instance_name(&b.key, &[], &t.resolve.defs).0);
                continue;
            }
            &t.prelude_contract_instances
        } else {
            &t.instances
        };
        for i in instances.iter().filter(|i| i.node == b.sig_node) {
            out.insert(gt_types::instance_name(&b.key, &i.args, &t.resolve.defs).0);
        }
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkwell::targets::TargetData;

    #[test]
    fn f64_bit_image_needs_little_endian_target_v4_38f() {
        let le = TargetData::create("e-m:e-i64:64-f80:128-n8:16:32:64-S128");
        assert!(
            check_f64_bit_image_layout(&le, &Context::create()).is_ok(),
            "x86-64 little-endian phải được chấp nhận"
        );
        let be = TargetData::create("E-m:e-i64:64-n32:64-S128");
        assert!(
            check_f64_bit_image_layout(&be, &Context::create()).is_err(),
            "big-endian phải bị từ chối (fail-closed)"
        );
    }
}
