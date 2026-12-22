//! gt-glirllvm (ADR-P2-02, điều kiện (i); quyết định Opus B 2026-11-30): hạ GLIR → LLVM IR theo quy tắc 1:1 — mỗi lệnh GLIR là MỘT lệnh LLVM
//! (trừ `cmpxchg` = lệnh + `extractvalue 0`), mỗi khối GLIR là MỘT khối LLVM, mỗi slot là MỘT `alloca` ở khối vào. KHÔNG đọc MIR, KHÔNG biết
//! kiểu Grit, KHÔNG tối ưu: mọi quyết định ngữ nghĩa (bố cục, chốt abort, lời gọi runtime) đã nằm trong GLIR; bộ hạ chỉ chép.
//!
//! Đây là đường hạ THỨ HAI, song song `gt-codegen-llvm` (MIR → LLVM), CHỈ dùng trong test (gritc không gọi). Không chia mã với `lower.rs`:
//! `lower.rs` hạ thẳng từ MIR (≈ 4000 dòng, mọi quyết định ngữ nghĩa ở đó) còn ở đây chỉ còn phép chép ≈ vài trăm dòng — phần phải tin nhỏ nhất.
//!
//! Fail-closed: thứ không chép được 1:1 (tên lạ, `declare` ngoài bảng, bố cục GLIR ≠ `DataLayout` của LLVM, loại abort lạ…) ⇒ `Err`, không có module.
//! Chốt (d)-tương đương trên LLVM (Guard-post riêng backend): [`check_abort_cover`].
use gt_glir::{
    AtomicOrd, BinOp, CastOp, CmpPred, FBinOp, FCmpPred, FUnOp, Func, Inst, Opd, RmwOp, Term, Ty,
};
use gt_llvm::inkwell;
use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::basic_block::BasicBlock;
use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::intrinsics::Intrinsic;
use inkwell::module::{Linkage, Module};
use inkwell::targets::{
    CodeModel, FileType, InitializationConfig, RelocMode, Target, TargetData, TargetMachine,
};
use inkwell::types::{AsTypeRef, BasicMetadataTypeEnum, BasicType, BasicTypeEnum, FunctionType};
use inkwell::values::{
    BasicMetadataValueEnum, BasicValue, BasicValueEnum, CallSiteValue, FunctionValue, GlobalValue,
    InstructionOpcode, InstructionValue, IntValue, PhiValue, PointerValue, ValueKind,
};
use inkwell::{AddressSpace, AtomicOrdering, AtomicRMWBinOp, FloatPredicate, IntPredicate};
use inkwell::{OptimizationLevel, values::AnyValue};
use std::collections::{BTreeMap, BTreeSet};

type R<T> = Result<T, String>;

fn llvm<T, E: std::fmt::Display>(r: Result<T, E>) -> R<T> {
    r.map_err(|e| format!("LLVM: {e}"))
}

/// Bảng loại abort và `abort_code` nay nằm ở `gt-glir` (GL4, V4-42a: verifier GLIR đòi `Term::Abort(k)` có `k` trong bảng; MỘT nguồn bảng) —
/// `pub use` lại cùng tên nên API của `gt-glirllvm` giữ nguyên. Test `abort_kinds_match_codegen` vẫn đối chiếu với codegen và `gt-rt`.
pub use gt_glir::{ABORT_KINDS, abort_code};

/// Hàm runtime mà GLIR được `declare`, kèm lớp nghĩa vụ (`!gt.obl`) mà IR Guard đòi trên lời gọi (`None` = không nhạy cảm). Bảng ĐÓNG:
/// `declare` ngoài bảng ⇒ bộ hạ từ chối. Lớp ở đây do BẢNG quyết (GLIR chưa mang Obligation-ID — ADR-P2-02 CHƯA KIỂM), nên luật 3 của Guard
/// trên đường này chỉ kiểm "đúng bảng", không kiểm nguồn gốc nghĩa vụ.
const RUNTIME_DECLS: [(&str, Option<&str>); 27] = [
    ("gritrt_arena_new", Some("E0405")),
    ("gritrt_arena_alloc", Some("E0405")),
    ("gritrt_arena_reset", Some("E0405")),
    ("gritrt_utf8_valid", None),
    ("gritrt_heap_alloc", Some("E0401")),
    ("gritrt_heap_free", Some("E0401")),
    ("gritrt_secret_wipe", Some("D13")),
    ("gritrt_mutex_lock", Some("E0502")),
    ("gritrt_mutex_unlock", Some("E0502")),
    ("gritrt_bytes_eq", None),
    // ADR-P2-13 D1: `core::exit`; lớp `—` như `gt_guard::RUNTIME`
    ("gritrt_exit", None),
    // ADR-P2-13 đợt W1 (ra + đối số dòng lệnh): lớp `E0310` như `gt_guard::RUNTIME`
    ("gritrt_write_str", Some("E0310")),
    ("gritrt_ewrite_str", Some("E0310")),
    ("gritrt_write_u64", Some("E0310")),
    ("gritrt_ewrite_u64", Some("E0310")),
    ("gritrt_arg_count", Some("E0310")),
    ("gritrt_arg_ptr", Some("E0310")),
    ("gritrt_arg_len", Some("E0310")),
    // đợt W2 (vào): stdin, tệp chỉ-đọc, biến môi trường — cùng lớp `E0310` như `gt_guard::RUNTIME`
    ("gritrt_stdin_read", Some("E0310")),
    ("gritrt_fs_read", Some("E0310")),
    ("gritrt_fs_open", Some("E0310")),
    ("gritrt_file_len", Some("E0310")),
    ("gritrt_file_ptr", Some("E0310")),
    ("gritrt_env_var", Some("E0310")),
    // đợt W3 (ghi tệp trong hộp cát): cùng lớp `E0310` như `gt_guard::RUNTIME`
    ("gritrt_fs_write", Some("E0310")),
    // ADR-P2-13 §4.3 (spawn): lớp như `gt_guard::RUNTIME` (`gritrt_spawn` ⇒ E0501; `gritrt_alloc` không nhạy cảm)
    ("gritrt_alloc", None),
    ("gritrt_spawn", Some("E0501")),
];

/// Chữ ký ĐÚNG (tham số, kết quả) của từng hàm runtime trong `RUNTIME_DECLS` — như codegen LLVM phát (V3-36b: `declare` đúng tên nhưng sai chữ ký ⇒ từ chối).
fn runtime_sig(name: &str) -> Option<(Vec<gt_glir::Ty>, gt_glir::Ty)> {
    use gt_glir::Ty as G;
    let table: [(&str, Vec<G>, G); 26] = [
        ("gritrt_arena_new", Vec::new(), G::I32),
        ("gritrt_arena_alloc", vec![G::I32, G::I64, G::I64], G::Ptr),
        ("gritrt_arena_reset", vec![G::I32], G::Void),
        ("gritrt_utf8_valid", vec![G::Ptr, G::I64], G::I32),
        ("gritrt_heap_alloc", vec![G::I64, G::I64], G::Ptr),
        ("gritrt_heap_free", vec![G::Ptr, G::I64, G::I64], G::Void),
        ("gritrt_secret_wipe", vec![G::Ptr, G::I64], G::Void),
        ("gritrt_mutex_lock", vec![G::Ptr], G::Void),
        ("gritrt_mutex_unlock", vec![G::Ptr], G::Void),
        ("gritrt_exit", vec![G::I32], G::Void),
        ("gritrt_write_str", vec![G::Ptr, G::I64], G::Void),
        ("gritrt_ewrite_str", vec![G::Ptr, G::I64], G::Void),
        ("gritrt_write_u64", vec![G::I64], G::Void),
        ("gritrt_ewrite_u64", vec![G::I64], G::Void),
        ("gritrt_arg_count", Vec::new(), G::I64),
        ("gritrt_arg_ptr", vec![G::I64], G::Ptr),
        ("gritrt_arg_len", vec![G::I64], G::I64),
        ("gritrt_stdin_read", Vec::new(), G::I32),
        ("gritrt_fs_read", vec![G::Ptr, G::I64], G::I32),
        ("gritrt_fs_open", vec![G::Ptr, G::I64], G::I32),
        ("gritrt_file_len", vec![G::I32], G::I64),
        ("gritrt_file_ptr", vec![G::I32], G::Ptr),
        ("gritrt_env_var", vec![G::Ptr, G::I64], G::I32),
        (
            "gritrt_fs_write",
            vec![G::Ptr, G::I64, G::Ptr, G::I64],
            G::I32,
        ),
        ("gritrt_alloc", vec![G::I64], G::Ptr),
        ("gritrt_spawn", vec![G::Ptr, G::Ptr], G::Void),
    ];
    let bytes_eq = (
        "gritrt_bytes_eq",
        vec![G::Ptr, G::I64, G::Ptr, G::I64],
        G::I32,
    );
    table
        .into_iter()
        .chain(std::iter::once(bytes_eq))
        .find(|(n, _, _)| *n == name)
        .map(|(_, p, r)| (p, r))
}

/// Hàm vào của chương trình (như `emit_entry` của codegen): `gt_entry` gọi `main` của Grit (+ báo kết quả), `main` của C gọi `gritrt_start`.
#[derive(Clone, Debug)]
pub struct Entry {
    /// tên GLIR của `main` (không tham số)
    pub main: String,
    /// `Some(có dấu)`: gọi `gritrt_report_int(kết quả mở rộng lên i64, có dấu)` (kết quả `main` là số nguyên ≤ 64 bit hoặc `i1`)
    pub report: Option<bool>,
    /// gọi `gritrt_dev_checks()` trước `main` (hồ sơ dev của codegen)
    pub dev_checks: bool,
}

/// Metadata mà IR Guard (`gt_guard::check_module`) đòi: attestation + bảng instance + tên symbol của từng hàm.
#[derive(Clone, Debug, Default)]
pub struct GuardMeta {
    pub attestation: String,
    /// tên GLIR → (symbol, dạng đọc được); hàm GLIR KHÔNG có trong bảng ⇒ bộ hạ từ chối
    pub names: BTreeMap<String, (String, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct Opts {
    pub entry: Option<Entry>,
    pub guard: Option<GuardMeta>,
}

/// `TargetMachine` x86_64 của máy chủ (như codegen: CPU `generic`, -O0).
pub fn target_machine() -> R<TargetMachine> {
    Target::initialize_x86(&InitializationConfig::default());
    let triple = TargetMachine::get_default_triple();
    let target = llvm(Target::from_triple(&triple))?;
    target
        .create_target_machine(
            &triple,
            "generic",
            "",
            OptimizationLevel::None,
            RelocMode::Default,
            CodeModel::Default,
        )
        .ok_or_else(|| "không tạo được TargetMachine".to_string())
}

/// Object của module (sau `lower`).
pub fn emit_object(tm: &TargetMachine, m: &Module<'_>) -> R<Vec<u8>> {
    let buf = llvm(tm.write_to_memory_buffer(m, FileType::Object))?;
    Ok(buf.as_slice().to_vec())
}

struct Cx<'c, 'm> {
    ctx: &'c Context,
    module: Module<'c>,
    b: Builder<'c>,
    td: &'m TargetData,
    g: &'m gt_glir::Module,
    funcs: BTreeMap<String, FunctionValue<'c>>,
    globals: BTreeMap<String, GlobalValue<'c>>,
    names: Names<'c>,
    abort_fn: FunctionValue<'c>,
    obl_kind: u32,
    /// kiểu LLVM (LLVM gộp kiểu struct vô danh trùng cấu trúc ⇒ so con trỏ, rẻ) đã đối chiếu bố cục với `DataLayout`; KHÔNG khoá theo `Ty`:
    /// so `Ty` lồng sâu (mẫu `e0317_*`, 2^12 lá) ở mọi lệnh là bậc hai
    checked: BTreeSet<usize>,
}

fn noreturn(ctx: &Context) -> Attribute {
    ctx.create_enum_attribute(Attribute::get_named_enum_kind_id("noreturn"), 0)
}

/// Hạ cả module GLIR. Module GLIR PHẢI đã qua `gt_glir::verify` (bộ hạ kiểm lại ở đây: lỗi verifier ⇒ `Err`).
pub fn lower<'c>(
    ctx: &'c Context,
    tm: &TargetMachine,
    g: &gt_glir::Module,
    opts: &Opts,
) -> R<Module<'c>> {
    let errs = gt_glir::verify(g);
    if !errs.is_empty() {
        return Err(format!("GLIR không qua verifier: {}", errs.join("; ")));
    }
    // ADR-P2-13 §11 điểm 1(b): Guard miễn hàm hỗ trợ (`gt.tramp.<số>`, `gt_entry`, `main`) khỏi bảng instance THEO TÊN ⇒ một INSTANCE mang tên đó sẽ
    // lọt khỏi `!gt.instances`. Fail-closed: symbol instance không được mang tên hàm hỗ trợ (chỉ glirgen sinh `gt.tramp.<k>`, và không phải instance)
    if let Some(gm) = &opts.guard
        && let Some((_, (sym, _))) = gm
            .names
            .iter()
            .find(|(_, (s, _))| gt_glir::is_tramp_name(s) || s == "gt_entry" || s == "main")
    {
        return Err(format!(
            "symbol instance `{sym}` mang tên hàm hỗ trợ (`gt.tramp.<số>`/`gt_entry`/`main`)"
        ));
    }
    let module = ctx.create_module("grit");
    module.set_triple(&tm.get_triple());
    let td = tm.get_target_data();
    module.set_data_layout(&td.get_data_layout());
    let abort_ty = ctx.void_type().fn_type(&[ctx.i32_type().into()], false);
    let abort_fn = module.add_function("gritrt_abort", abort_ty, None);
    abort_fn.add_attribute(AttributeLoc::Function, noreturn(ctx));
    let mut cx = Cx {
        ctx,
        module,
        b: ctx.create_builder(),
        td: &td,
        g,
        funcs: BTreeMap::new(),
        globals: BTreeMap::new(),
        names: vec![(abort_fn.as_global_value(), "gritrt_abort".into())],
        abort_fn,
        obl_kind: ctx.get_kind_id("gt.obl"),
        checked: BTreeSet::new(),
    };
    for gl in &g.globals {
        let init = ctx.const_string(&gl.bytes, false);
        let v = cx.add_named_global(init.get_type(), format!("glir.g.{}", gl.name));
        v.set_initializer(&init);
        v.set_constant(true);
        v.set_linkage(Linkage::Private);
        v.set_alignment(1);
        cx.globals.insert(gl.name.clone(), v);
    }
    // static ghi được (ADR-P2-02 Q8): `global` riêng tư, ghi được, `zeroinitializer`, căn lề theo bố cục GLIR (`cx.ty` đối chiếu `DataLayout`);
    // khởi tạo do `gt_entry` (theo thứ tự `g.statics`), không phải giá trị đầu của global
    for st in &g.statics {
        let lt = cx.ty(&st.ty)?;
        let al = u32::try_from(gt_glir::layout::layout(&st.ty).align.max(1))
            .map_err(|_| format!("static `@{}`: căn lề quá lớn", st.name))?;
        let v = cx.add_named_global(lt, format!("glir.s.{}", st.name));
        v.set_initializer(&lt.const_zero());
        v.set_constant(false);
        v.set_linkage(Linkage::Private);
        v.set_alignment(al);
        if cx.globals.insert(st.name.clone(), v).is_some() {
            return Err(format!("static `@{}` trùng tên global", st.name));
        }
    }
    for d in &g.decls {
        if !RUNTIME_DECLS.iter().any(|(n, _)| *n == d.name) {
            return Err(format!(
                "`declare @{}` ngoài bảng runtime của bộ hạ",
                d.name
            ));
        }
        let sig_ok = match runtime_sig(&d.name) {
            Some((p, r)) => p == d.params && r == d.ret,
            None => false,
        };
        if !sig_ok {
            return Err(format!(
                "`declare @{}` sai chữ ký so với bảng runtime của bộ hạ",
                d.name
            ));
        }
        let ft = cx.fn_type(&d.params, &d.ret)?;
        let f = cx.add_named_fn(&d.name, ft);
        cx.funcs.insert(d.name.clone(), f);
    }
    for f in &g.funcs {
        let sym = match &opts.guard {
            // bước đệm `gt.tramp.<k>` (ADR-P2-13 §4.3): tên LLVM = tên GLIR; Guard coi là hàm hỗ trợ (`support_fn`), không phải instance
            Some(_) if gt_glir::is_tramp_name(&f.name) => f.name.clone(),
            Some(gm) => match gm.names.get(&f.name) {
                Some((s, _)) => s.clone(),
                None => return Err(format!("hàm GLIR `@{}` không có symbol", f.name)),
            },
            None => f.name.clone(),
        };
        // tên dành riêng: hàm vào (`gt_entry`, `main` của C — khi có `Entry`) và runtime — trùng ⇒ LLVM tự đổi tên hoặc gộp nhầm, nên từ chối
        if cx.module.get_function(&sym).is_some()
            || cx.module.get_global(&sym).is_some()
            || ((sym.starts_with("glir.") || sym.starts_with("gt."))
                && !gt_glir::is_tramp_name(&sym))
            || (opts.entry.is_some() && (sym == "gt_entry" || sym == "main"))
            || sym.starts_with("gritrt_")
            || sym.starts_with("llvm.")
        {
            return Err(format!("GL9 symbol `{sym}` trùng hoặc dành riêng"));
        }
        let ps: Vec<Ty> = f.params.iter().map(|(_, t)| t.clone()).collect();
        let ft = cx.fn_type(&ps, &f.ret)?;
        let lf = cx.add_named_fn(&sym, ft);
        cx.funcs.insert(f.name.clone(), lf);
    }
    for f in &g.funcs {
        cx.func(f)?;
    }
    if let Some(e) = &opts.entry {
        cx.entry(e)?;
    }
    if let Some(gm) = &opts.guard {
        cx.guard_meta(gm)?;
    }
    for name in g
        .globals
        .iter()
        .map(|gl| &gl.name)
        .chain(g.statics.iter().map(|st| &st.name))
    {
        cx.globals
            .get(name)
            .ok_or_else(|| format!("GL9 thiếu global `{name}`"))?;
    }
    check_module_names(&cx.module, &cx.names)?;
    if let Err(e) = cx.module.verify() {
        return Err(format!("LLVM verifier từ chối IR hạ từ GLIR: {e}"));
    }
    Ok(cx.module)
}

impl<'c> Cx<'c, '_> {
    fn add_named_fn(&mut self, name: &str, ty: FunctionType<'c>) -> FunctionValue<'c> {
        let f = self.module.add_function(name, ty, None);
        self.names.push((f.as_global_value(), name.into()));
        f
    }

    fn add_named_global(&mut self, ty: impl BasicType<'c>, name: String) -> GlobalValue<'c> {
        let v = self.module.add_global(ty, None, &name);
        self.names.push((v, name));
        v
    }

    fn ty(&mut self, t: &Ty) -> R<BasicTypeEnum<'c>> {
        let ctx = self.ctx;
        let lt: BasicTypeEnum<'c> = match t {
            Ty::I1 => ctx.bool_type().into(),
            Ty::I8 => ctx.i8_type().into(),
            Ty::I16 => ctx.i16_type().into(),
            Ty::I32 => ctx.i32_type().into(),
            Ty::I64 => ctx.i64_type().into(),
            Ty::I128 => ctx.i128_type().into(),
            Ty::F64 => ctx.f64_type().into(),
            Ty::Ptr => ctx.ptr_type(AddressSpace::default()).into(),
            Ty::Void => return Err("`void` ở chỗ cần kiểu giá trị".into()),
            Ty::Struct(fs) => {
                let mut v = Vec::with_capacity(fs.len());
                for f in fs {
                    v.push(self.ty(f)?);
                }
                ctx.struct_type(&v, false).into()
            }
            Ty::Array(e, n) => {
                let n = u32::try_from(*n).map_err(|_| "mảng quá dài cho LLVM".to_string())?;
                self.ty(e)?.array_type(n).into()
            }
        };
        self.check_layout(t, lt)?;
        Ok(lt)
    }

    /// Bố cục GLIR (`gt_glir::layout`, thứ mà thông dịch GLIR và `IndexPtr`/`FieldPtr` dùng) PHẢI bằng `DataLayout` của LLVM: cỡ, căn lề và
    /// offset từng trường. Lệch ⇒ từ chối (không để LLVM tự tính địa chỉ khác GLIR).
    fn check_layout(&mut self, t: &Ty, lt: BasicTypeEnum<'c>) -> R<()> {
        let key = lt.as_type_ref() as usize;
        if self.checked.contains(&key) {
            return Ok(());
        }
        let l = gt_glir::layout::layout(t);
        let (sz, al) = (
            self.td.get_abi_size(&lt),
            u64::from(self.td.get_abi_alignment(&lt)),
        );
        if (sz, al) != (l.size, l.align) {
            return Err(format!(
                "bố cục GLIR {t:?} = ({}, {}) ≠ LLVM ({sz}, {al})",
                l.size, l.align
            ));
        }
        if let (Ty::Struct(fs), BasicTypeEnum::StructType(st)) = (t, lt) {
            for i in 0..fs.len() {
                let i = u32::try_from(i).map_err(|_| "struct quá nhiều trường".to_string())?;
                let ours = gt_glir::layout::field_offset(t, i);
                let theirs = self.td.offset_of_element(&st, i);
                if ours != theirs {
                    return Err(format!(
                        "offset trường {i} của {t:?}: GLIR {ours:?} ≠ LLVM {theirs:?}"
                    ));
                }
            }
        }
        self.checked.insert(key);
        Ok(())
    }

    fn fn_type(&mut self, ps: &[Ty], ret: &Ty) -> R<FunctionType<'c>> {
        let mut args: Vec<BasicMetadataTypeEnum<'c>> = Vec::with_capacity(ps.len());
        for p in ps {
            args.push(self.ty(p)?.into());
        }
        Ok(match ret {
            Ty::Void => self.ctx.void_type().fn_type(&args, false),
            t => self.ty(t)?.fn_type(&args, false),
        })
    }

    fn int_const(&mut self, t: &Ty, v: i128) -> R<IntValue<'c>> {
        let Some(bits) = t.bits() else {
            return Err(format!("hằng nguyên kiểu {t:?}"));
        };
        let it = self.ty(t)?.into_int_type();
        let mask = if bits == 128 {
            u128::MAX
        } else {
            (1u128 << bits) - 1
        };
        let u = (v as u128) & mask;
        let lo = u as u64;
        let hi = (u >> 64) as u64;
        Ok(if bits <= 64 {
            it.const_int(lo, false)
        } else {
            it.const_int_arbitrary_precision(&[lo, hi])
        })
    }

    fn tag(&self, i: Option<InstructionValue<'c>>, class: &str) -> R<()> {
        let Some(i) = i else {
            return Err("thao tác nhạy cảm không phải lệnh".into());
        };
        let node = self
            .ctx
            .metadata_node(&[self.ctx.metadata_string(class).into()]);
        llvm(i.set_metadata(node, self.obl_kind))
    }

    fn func(&mut self, f: &Func) -> R<()> {
        let lf = self.funcs[&f.name];
        let n = f.blocks.len();
        let idx: BTreeMap<&str, usize> = f
            .blocks
            .iter()
            .enumerate()
            .map(|(i, b)| (b.name.as_str(), i))
            .collect();
        let succ = |i: usize| -> Vec<usize> {
            match &f.blocks[i].term {
                Term::Br(t) => vec![idx[t.as_str()]],
                Term::CondBr(_, a, b) => vec![idx[a.as_str()], idx[b.as_str()]],
                Term::Ret(_) | Term::Abort(_) => vec![],
            }
        };
        // thứ tự hậu-duyệt ngược (RPO) từ khối 0: định nghĩa trội luôn được hạ trước chỗ dùng; khối không tới được KHÔNG hạ
        let mut seen = vec![false; n];
        let mut post = Vec::with_capacity(n);
        let mut stack: Vec<(usize, usize)> = vec![(0, 0)];
        seen[0] = true;
        while let Some((b, k)) = stack.pop() {
            let ss = succ(b);
            if k < ss.len() {
                stack.push((b, k + 1));
                let s = ss[k];
                if !seen[s] {
                    seen[s] = true;
                    stack.push((s, 0));
                }
            } else {
                post.push(b);
            }
        }
        post.reverse();
        // khối LLVM theo THỨ TỰ GLIR (như codegen theo thứ tự MIR); `alloca` đứng đầu khối vào GLIR (không có tiền nhiệm, G0106) —
        // hình dạng như khối `alloca` của codegen, không thêm khối
        let mut bbs: Vec<Option<BasicBlock<'c>>> = vec![None; n];
        let mut reach = vec![false; n];
        for &i in &post {
            reach[i] = true;
        }
        // khối `Abort` (khối `trap.*`) đặt SAU mọi khối khác, theo thứ tự GLIR — như codegen nối khối `trap.N` vào cuối hàm. Thứ tự khối
        // không có ngữ nghĩa; chọn để IR so được với đường trực tiếp (đo trùng sau chuẩn hoá).
        for traps in [false, true] {
            for (i, b) in f.blocks.iter().enumerate() {
                let is_trap = matches!(b.term, Term::Abort(_));
                if !reach[i] || is_trap != traps {
                    continue;
                }
                let name = if is_trap {
                    format!("trap.{}", b.name)
                } else {
                    format!("g.{}", b.name)
                };
                bbs[i] = Some(self.ctx.append_basic_block(lf, &name));
            }
        }
        let first = bbs[0].ok_or_else(|| "khối vào".to_string())?;
        self.b.position_at_end(first);
        let mut vals: BTreeMap<String, BasicValueEnum<'c>> = BTreeMap::new();
        for (k, (p, _)) in f.params.iter().enumerate() {
            let k = u32::try_from(k).map_err(|_| "quá nhiều tham số".to_string())?;
            let v = lf
                .get_nth_param(k)
                .ok_or_else(|| "thiếu tham số".to_string())?;
            vals.insert(p.clone(), v);
        }
        let mut slots: BTreeMap<String, PointerValue<'c>> = BTreeMap::new();
        for (s, t) in &f.slots {
            let lt = self.ty(t)?;
            let p = llvm(self.b.build_alloca(lt, &format!("s.{s}")))?;
            slots.insert(s.clone(), p);
        }
        let mut phis: Vec<(PhiValue<'c>, &[(Opd, String)])> = Vec::new();
        // khối LLVM CUỐI của mỗi khối GLIR (chia 128 bit tách khối giữa chừng): cạnh phi đến từ khối cuối
        let mut ends: Vec<Option<BasicBlock<'c>>> = bbs.clone();
        for &i in &post {
            let b = &f.blocks[i];
            let bb = bbs[i].ok_or_else(|| "khối".to_string())?;
            self.b.position_at_end(bb);
            for inst in &b.insts {
                if let Inst::Phi { d, ty, ins } = inst {
                    let lt = self.ty(ty)?;
                    let phi = llvm(self.b.build_phi(lt, d))?;
                    vals.insert(d.clone(), phi.as_basic_value());
                    phis.push((phi, ins));
                } else {
                    self.inst(inst, &mut vals, &slots)?;
                }
            }
            ends[i] = self.b.get_insert_block();
            match &b.term {
                Term::Br(t) => {
                    llvm(
                        self.b
                            .build_unconditional_branch(self.target(&bbs, &idx, t)?),
                    )?;
                }
                Term::CondBr(c, t, e) => {
                    let c = self.opd(c, &vals, &slots)?;
                    let BasicValueEnum::IntValue(c) = c else {
                        return Err("condbr: điều kiện không phải i1".into());
                    };
                    let (t, e) = (self.target(&bbs, &idx, t)?, self.target(&bbs, &idx, e)?);
                    llvm(self.b.build_conditional_branch(c, t, e))?;
                }
                Term::Ret(None) => {
                    llvm(self.b.build_return(None))?;
                }
                Term::Ret(Some((_, v))) => {
                    let v = self.opd(v, &vals, &slots)?;
                    llvm(self.b.build_return(Some(&v)))?;
                }
                Term::Abort(k) => {
                    let Some(code) = abort_code(k) else {
                        return Err(format!("loại abort lạ `{k}`"));
                    };
                    let kv = self.ctx.i32_type().const_int(code, false);
                    let call = llvm(self.b.build_call(self.abort_fn, &[kv.into()], ""))?;
                    call.add_attribute(AttributeLoc::Function, noreturn(self.ctx));
                    llvm(self.b.build_unreachable())?;
                }
            }
        }
        // điền phi SAU khi mọi khối đã hạ (giá trị qua cạnh lùi); bỏ cạnh từ khối không tới được (khối đó không được hạ)
        for (phi, ins) in phis {
            for (o, from) in ins {
                let Some(&pi) = idx.get(from.as_str()) else {
                    return Err(format!("phi: khối `{from}` không tồn tại"));
                };
                let Some(pb) = ends[pi] else { continue };
                let v = self.opd(o, &vals, &slots)?;
                phi.add_incoming(&[(&v as &dyn BasicValue<'c>, pb)]);
            }
        }
        Ok(())
    }

    /// Chia/lấy dư 128 bit bằng dịch-trừ 128 vòng (cùng thuật toán `divrem128` của `gt-codegen-llvm`): `b ≠ 0`, không `MIN / -1` (GLIR đã chặn).
    /// Có dấu: chia trên trị tuyệt đối, thương âm nếu hai dấu khác nhau, dư cùng dấu số bị chia.
    fn divrem128(
        &mut self,
        want_rem: bool,
        signed: bool,
        a: IntValue<'c>,
        b: IntValue<'c>,
    ) -> R<IntValue<'c>> {
        let t = a.get_type();
        let i32t = self.ctx.i32_type();
        let zero = t.const_zero();
        let bd = &self.b;
        let (ua, ub, a_neg, b_neg) = if signed {
            let an = llvm(bd.build_int_compare(IntPredicate::SLT, a, zero, "d128.an"))?;
            let bn = llvm(bd.build_int_compare(IntPredicate::SLT, b, zero, "d128.bn"))?;
            let na = llvm(bd.build_int_neg(a, "d128.na"))?;
            let nb = llvm(bd.build_int_neg(b, "d128.nb"))?;
            let ua = llvm(bd.build_select(an, na, a, "d128.ua"))?.into_int_value();
            let ub = llvm(bd.build_select(bn, nb, b, "d128.ub"))?.into_int_value();
            (ua, ub, Some(an), Some(bn))
        } else {
            (a, b, None, None)
        };
        let pre = bd
            .get_insert_block()
            .ok_or_else(|| "divrem128: không có khối".to_string())?;
        let f = pre
            .get_parent()
            .ok_or_else(|| "divrem128: khối không thuộc hàm".to_string())?;
        let head = self.ctx.append_basic_block(f, "d128.head");
        let body = self.ctx.append_basic_block(f, "d128.body");
        let done = self.ctx.append_basic_block(f, "d128.done");
        llvm(bd.build_unconditional_branch(head))?;
        bd.position_at_end(head);
        let n = llvm(bd.build_phi(i32t, "d128.n"))?;
        let q = llvm(bd.build_phi(t, "d128.q"))?;
        let r = llvm(bd.build_phi(t, "d128.r"))?;
        let (nv, qv, rv) = (
            n.as_basic_value().into_int_value(),
            q.as_basic_value().into_int_value(),
            r.as_basic_value().into_int_value(),
        );
        let more = llvm(bd.build_int_compare(
            IntPredicate::ULT,
            nv,
            i32t.const_int(128, false),
            "d128.more",
        ))?;
        llvm(bd.build_conditional_branch(more, body, done))?;
        bd.position_at_end(body);
        let sh32 = llvm(bd.build_int_sub(i32t.const_int(127, false), nv, "d128.sh32"))?;
        let sh = llvm(bd.build_int_z_extend(sh32, t, "d128.sh"))?;
        let one = t.const_int(1, false);
        let bit = llvm(bd.build_and(
            llvm(bd.build_right_shift(ua, sh, false, "d128.sr"))?,
            one,
            "d128.bit",
        ))?;
        let carry = llvm(bd.build_right_shift(rv, t.const_int(127, false), false, "d128.carry"))?;
        let r1 = llvm(bd.build_or(
            llvm(bd.build_left_shift(rv, one, "d128.rs"))?,
            bit,
            "d128.r1",
        ))?;
        let c_set = llvm(bd.build_int_compare(IntPredicate::NE, carry, zero, "d128.cs"))?;
        let r_ge = llvm(bd.build_int_compare(IntPredicate::UGE, r1, ub, "d128.ge"))?;
        let ge = llvm(bd.build_or(c_set, r_ge, "d128.sub"))?;
        let r_sub = llvm(bd.build_int_sub(r1, ub, "d128.rsub"))?;
        let r2 = llvm(bd.build_select(ge, r_sub, r1, "d128.r2"))?.into_int_value();
        let ge_i = llvm(bd.build_int_z_extend(ge, t, "d128.gei"))?;
        let q2 = llvm(bd.build_or(
            llvm(bd.build_left_shift(qv, one, "d128.qs"))?,
            ge_i,
            "d128.q2",
        ))?;
        let n2 = llvm(bd.build_int_add(nv, i32t.const_int(1, false), "d128.n2"))?;
        let body_end = bd
            .get_insert_block()
            .ok_or_else(|| "divrem128: mất khối".to_string())?;
        llvm(bd.build_unconditional_branch(head))?;
        n.add_incoming(&[(&i32t.const_zero(), pre), (&n2, body_end)]);
        q.add_incoming(&[(&zero, pre), (&q2, body_end)]);
        r.add_incoming(&[(&zero, pre), (&r2, body_end)]);
        bd.position_at_end(done);
        let mag = if want_rem { rv } else { qv };
        if let (Some(an), Some(bn)) = (a_neg, b_neg) {
            let neg_res = if want_rem {
                an
            } else {
                llvm(bd.build_xor(an, bn, "d128.sx"))?
            };
            let nm = llvm(bd.build_int_neg(mag, "d128.nm"))?;
            return Ok(llvm(bd.build_select(neg_res, nm, mag, "d128.res"))?.into_int_value());
        }
        Ok(mag)
    }

    fn target(
        &self,
        bbs: &[Option<BasicBlock<'c>>],
        idx: &BTreeMap<&str, usize>,
        t: &str,
    ) -> R<BasicBlock<'c>> {
        idx.get(t)
            .and_then(|i| bbs[*i])
            .ok_or_else(|| format!("đích nhánh `{t}` chưa hạ"))
    }

    fn opd(
        &mut self,
        o: &Opd,
        vals: &BTreeMap<String, BasicValueEnum<'c>>,
        slots: &BTreeMap<String, PointerValue<'c>>,
    ) -> R<BasicValueEnum<'c>> {
        Ok(match o {
            Opd::Val(v) => *vals
                .get(v)
                .ok_or_else(|| format!("`%{v}` chưa định nghĩa khi hạ"))?,
            Opd::Slot(s) => slots
                .get(s)
                .ok_or_else(|| format!("slot `${s}` chưa khai báo"))?
                .as_basic_value_enum(),
            Opd::Int(t, v) => self.int_const(t, *v)?.into(),
            Opd::Global(g) => self
                .globals
                .get(g)
                .ok_or_else(|| format!("global `@{g}` chưa khai báo"))?
                .as_pointer_value()
                .into(),
            Opd::Null => self
                .ctx
                .ptr_type(AddressSpace::default())
                .const_null()
                .into(),
            // `fn @t` (ADR-P2-13 §4.1(g)/§4.3): địa chỉ hàm người dùng (ADR-P2-14) hoặc bước đệm của spawn
            Opd::Func(f) => self
                .funcs
                .get(f)
                .ok_or_else(|| format!("`fn @{f}`: hàm chưa khai báo khi hạ"))?
                .as_global_value()
                .as_pointer_value()
                .into(),
            // `APFloat(double)` giữ đúng mẫu bit (cả NaN): test `f64_constants_keep_their_bits`
            Opd::F64(bits) => self
                .ctx
                .f64_type()
                .const_float(f64::from_bits(*bits))
                .into(),
        })
    }

    fn int(
        &mut self,
        o: &Opd,
        vals: &BTreeMap<String, BasicValueEnum<'c>>,
        slots: &BTreeMap<String, PointerValue<'c>>,
    ) -> R<IntValue<'c>> {
        match self.opd(o, vals, slots)? {
            BasicValueEnum::IntValue(i) => Ok(i),
            other => Err(format!("cần số nguyên, có {other:?}")),
        }
    }

    fn ptr(
        &mut self,
        o: &Opd,
        vals: &BTreeMap<String, BasicValueEnum<'c>>,
        slots: &BTreeMap<String, PointerValue<'c>>,
    ) -> R<PointerValue<'c>> {
        match self.opd(o, vals, slots)? {
            BasicValueEnum::PointerValue(p) => Ok(p),
            other => Err(format!("cần ptr, có {other:?}")),
        }
    }

    fn float(
        &mut self,
        o: &Opd,
        vals: &BTreeMap<String, BasicValueEnum<'c>>,
        slots: &BTreeMap<String, PointerValue<'c>>,
    ) -> R<inkwell::values::FloatValue<'c>> {
        match self.opd(o, vals, slots)? {
            BasicValueEnum::FloatValue(x) => Ok(x),
            other => Err(format!("cần f64, có {other:?}")),
        }
    }

    #[allow(unsafe_code)]
    fn gep(
        &self,
        elem: BasicTypeEnum<'c>,
        ptr: PointerValue<'c>,
        idx: IntValue<'c>,
    ) -> R<PointerValue<'c>> {
        // SAFETY: `IndexPtr` của GLIR CÓ ngữ nghĩa `inbounds` (thông dịch GLIR: kết quả ra ngoài vùng [0, cỡ] ⇒ `Ub`, `null + 0` giữ null) nên
        // `getelementptr inbounds` không thêm giả định nào ngoài ngữ nghĩa GLIR; chốt biên nằm trong GLIR (khối `Abort`). Cỡ phần tử LLVM = cỡ GLIR
        // (đã đối chiếu ở `check_layout`).
        llvm(unsafe { self.b.build_in_bounds_gep(elem, ptr, &[idx], "ip") })
    }

    fn ord(o: AtomicOrd) -> AtomicOrdering {
        match o {
            AtomicOrd::Monotonic => AtomicOrdering::Monotonic,
            AtomicOrd::Acquire => AtomicOrdering::Acquire,
            AtomicOrd::Release => AtomicOrdering::Release,
            AtomicOrd::AcqRel => AtomicOrdering::AcquireRelease,
            AtomicOrd::SeqCst => AtomicOrdering::SequentiallyConsistent,
        }
    }

    /// thứ tự + căn lề = cỡ (như `mark_atomic` của codegen) cho load/store nguyên tử; gắn `!gt.obl E0503`
    fn atomic_mark(&mut self, i: Option<InstructionValue<'c>>, ord: AtomicOrd, t: &Ty) -> R<()> {
        let Some(i) = i else {
            return Err("thao tác nguyên tử không phải lệnh".into());
        };
        llvm(i.set_atomic_ordering(Self::ord(ord)))?;
        let sz = gt_glir::layout::layout(t).size;
        llvm(i.set_alignment(u32::try_from(sz).map_err(|_| "cỡ nguyên tử".to_string())?))?;
        self.tag(Some(i), "E0503")
    }

    fn inst(
        &mut self,
        inst: &Inst,
        vals: &mut BTreeMap<String, BasicValueEnum<'c>>,
        slots: &BTreeMap<String, PointerValue<'c>>,
    ) -> R<()> {
        let (d, v): (&str, BasicValueEnum<'c>) = match inst {
            Inst::Bin { d, op, ty, a, b: y } => {
                self.ty(ty)?;
                let (x, y) = (self.int(a, vals, slots)?, self.int(y, vals, slots)?);
                if x.get_type().get_bit_width() == 128
                    && matches!(op, BinOp::UDiv | BinOp::SDiv | BinOp::URem | BinOp::SRem)
                {
                    // 128 bit: chia dài inline như `gt-codegen-llvm` (không `__udivti3`/`__divti3` của compiler-rt ⇒ không thêm thành phần liên kết).
                    // Tiền điều kiện của GLIR (chia 0, MIN/-1 là `Ub`) do GLIR chặn trước lệnh.
                    let want_rem = matches!(op, BinOp::URem | BinOp::SRem);
                    let signed = matches!(op, BinOp::SDiv | BinOp::SRem);
                    let r = self.divrem128(want_rem, signed, x, y)?;
                    vals.insert(d.to_string(), r.into());
                    return Ok(());
                }
                let b = &self.b;
                let r = match op {
                    BinOp::Add => b.build_int_add(x, y, d),
                    BinOp::Sub => b.build_int_sub(x, y, d),
                    BinOp::Mul => b.build_int_mul(x, y, d),
                    BinOp::UDiv => b.build_int_unsigned_div(x, y, d),
                    BinOp::SDiv => b.build_int_signed_div(x, y, d),
                    BinOp::URem => b.build_int_unsigned_rem(x, y, d),
                    BinOp::SRem => b.build_int_signed_rem(x, y, d),
                    BinOp::And => b.build_and(x, y, d),
                    BinOp::Or => b.build_or(x, y, d),
                    BinOp::Xor => b.build_xor(x, y, d),
                    BinOp::Shl => b.build_left_shift(x, y, d),
                    BinOp::LShr => b.build_right_shift(x, y, false, d),
                    BinOp::AShr => b.build_right_shift(x, y, true, d),
                };
                (d, llvm(r)?.into())
            }
            Inst::ICmp {
                d,
                pred,
                ty,
                a,
                b: y,
            } => {
                let p = match pred {
                    CmpPred::Eq => IntPredicate::EQ,
                    CmpPred::Ne => IntPredicate::NE,
                    CmpPred::Ult => IntPredicate::ULT,
                    CmpPred::Ule => IntPredicate::ULE,
                    CmpPred::Ugt => IntPredicate::UGT,
                    CmpPred::Uge => IntPredicate::UGE,
                    CmpPred::Slt => IntPredicate::SLT,
                    CmpPred::Sle => IntPredicate::SLE,
                    CmpPred::Sgt => IntPredicate::SGT,
                    CmpPred::Sge => IntPredicate::SGE,
                };
                let r = if *ty == Ty::Ptr {
                    let (x, y) = (self.ptr(a, vals, slots)?, self.ptr(y, vals, slots)?);
                    llvm(self.b.build_int_compare(p, x, y, d))?
                } else {
                    let (x, y) = (self.int(a, vals, slots)?, self.int(y, vals, slots)?);
                    llvm(self.b.build_int_compare(p, x, y, d))?
                };
                (d, r.into())
            }
            Inst::FBin { d, op, a, b: y, .. } => {
                let (x, y) = (self.float(a, vals, slots)?, self.float(y, vals, slots)?);
                let b = &self.b;
                let r = match op {
                    FBinOp::Add => b.build_float_add(x, y, d),
                    FBinOp::Sub => b.build_float_sub(x, y, d),
                    FBinOp::Mul => b.build_float_mul(x, y, d),
                    FBinOp::Div => b.build_float_div(x, y, d),
                };
                (d, llvm(r)?.into())
            }
            Inst::FUn { d, op, v, .. } => {
                let x = self.float(v, vals, slots)?;
                let r: BasicValueEnum<'c> = match op {
                    FUnOp::Neg => llvm(self.b.build_float_neg(x, d))?.into(),
                    FUnOp::Sqrt => {
                        let intr = Intrinsic::find("llvm.sqrt")
                            .ok_or_else(|| "không có intrinsic llvm.sqrt".to_string())?;
                        let decl = intr
                            .get_declaration(&self.module, &[self.ctx.f64_type().into()])
                            .ok_or_else(|| "không khai báo được llvm.sqrt".to_string())?;
                        let c = llvm(self.b.build_call(decl, &[x.into()], d))?;
                        basic(c)?
                    }
                };
                (d, r)
            }
            Inst::FCmp {
                d, pred, a, b: y, ..
            } => {
                let (x, y) = (self.float(a, vals, slots)?, self.float(y, vals, slots)?);
                let p = match pred {
                    FCmpPred::Oeq => FloatPredicate::OEQ,
                    FCmpPred::Olt => FloatPredicate::OLT,
                    FCmpPred::Ole => FloatPredicate::OLE,
                    FCmpPred::Ogt => FloatPredicate::OGT,
                    FCmpPred::Oge => FloatPredicate::OGE,
                    FCmpPred::Une => FloatPredicate::UNE,
                    FCmpPred::Uno => FloatPredicate::UNO,
                };
                (d, llvm(self.b.build_float_compare(p, x, y, d))?.into())
            }
            Inst::AtomicLoad { d, ord, ty, ptr } => {
                let lt = self.ty(ty)?;
                let p = self.ptr(ptr, vals, slots)?;
                let v = llvm(self.b.build_load(lt, p, d))?;
                self.atomic_mark(v.as_instruction_value(), *ord, ty)?;
                (d, v)
            }
            Inst::AtomicStore { ord, ty, val, ptr } => {
                let x = self.opd(val, vals, slots)?;
                let p = self.ptr(ptr, vals, slots)?;
                let st = llvm(self.b.build_store(p, x))?;
                self.atomic_mark(Some(st), *ord, ty)?;
                return Ok(());
            }
            Inst::AtomicRmw {
                d,
                op,
                ord,
                ptr,
                val,
                ..
            } => {
                let p = self.ptr(ptr, vals, slots)?;
                let x = self.int(val, vals, slots)?;
                let o = match op {
                    RmwOp::Xchg => AtomicRMWBinOp::Xchg,
                    RmwOp::Add => AtomicRMWBinOp::Add,
                    RmwOp::Sub => AtomicRMWBinOp::Sub,
                };
                let r = llvm(self.b.build_atomicrmw(o, p, x, Self::ord(*ord)))?;
                self.tag(r.as_instruction(), "E0503")?;
                (d, r.into())
            }
            Inst::CmpXchg {
                d,
                succ,
                fail,
                ptr,
                cmp,
                new,
                ..
            } => {
                let p = self.ptr(ptr, vals, slots)?;
                let (c, n) = (self.int(cmp, vals, slots)?, self.int(new, vals, slots)?);
                let r = llvm(
                    self.b
                        .build_cmpxchg(p, c, n, Self::ord(*succ), Self::ord(*fail)),
                )?;
                self.tag(r.as_instruction(), "E0503")?;
                let old = llvm(self.b.build_extract_value(r, 0, d))?;
                (d, old)
            }
            Inst::Select { d, c, a, b: y, .. } => {
                let c = self.int(c, vals, slots)?;
                let (x, y) = (self.opd(a, vals, slots)?, self.opd(y, vals, slots)?);
                (d, llvm(self.b.build_select(c, x, y, d))?)
            }
            Inst::Cast {
                d, op, v, to, from, ..
            } => {
                self.ty(from)?;
                let lt = self.ty(to)?;
                let r: BasicValueEnum<'c> = match op {
                    CastOp::ZExt | CastOp::SExt | CastOp::Trunc => {
                        let x = self.int(v, vals, slots)?;
                        let it = lt.into_int_type();
                        let r = if *op == CastOp::ZExt {
                            self.b.build_int_z_extend(x, it, d)
                        } else if *op == CastOp::SExt {
                            self.b.build_int_s_extend(x, it, d)
                        } else {
                            self.b.build_int_truncate(x, it, d)
                        };
                        llvm(r)?.into()
                    }
                    CastOp::SIToFP => {
                        let x = self.int(v, vals, slots)?;
                        llvm(self.b.build_signed_int_to_float(x, lt.into_float_type(), d))?.into()
                    }
                    CastOp::UIToFP => {
                        let x = self.int(v, vals, slots)?;
                        llvm(
                            self.b
                                .build_unsigned_int_to_float(x, lt.into_float_type(), d),
                        )?
                        .into()
                    }
                    CastOp::FPToSI => {
                        let x = self.float(v, vals, slots)?;
                        llvm(self.b.build_float_to_signed_int(x, lt.into_int_type(), d))?.into()
                    }
                    CastOp::BitCast => {
                        let x = self.opd(v, vals, slots)?;
                        llvm(self.b.build_bit_cast(x, lt, d))?
                    }
                };
                (d, r)
            }
            Inst::Load { d, ty, ptr } => {
                let lt = self.ty(ty)?;
                let p = self.ptr(ptr, vals, slots)?;
                (d, llvm(self.b.build_load(lt, p, d))?)
            }
            Inst::Store { ty, val, ptr } => {
                self.ty(ty)?;
                let x = self.opd(val, vals, slots)?;
                let p = self.ptr(ptr, vals, slots)?;
                llvm(self.b.build_store(p, x))?;
                return Ok(());
            }
            Inst::FieldPtr { d, ty, ptr, idx } => {
                let lt = self.ty(ty)?;
                let p = self.ptr(ptr, vals, slots)?;
                let r = llvm(self.b.build_struct_gep(lt, p, *idx, d))?;
                (d, r.into())
            }
            Inst::IndexPtr { d, elem, ptr, idx } => {
                let lt = self.ty(elem)?;
                let p = self.ptr(ptr, vals, slots)?;
                let i = self.int(idx, vals, slots)?;
                (d, self.gep(lt, p, i)?.into())
            }
            Inst::ICall {
                d,
                ret,
                params,
                target,
                args,
            } => {
                let sig = self.fn_type(params, ret)?;
                let target = target.as_ref().ok_or("icall thiếu đích")?;
                let ptr = self.ptr(target, vals, slots)?;
                let mut av = Vec::with_capacity(args.len());
                for a in args {
                    av.push(self.opd(a, vals, slots)?.into());
                }
                let call =
                    llvm(
                        self.b
                            .build_indirect_call(sig, ptr, &av, d.as_deref().unwrap_or("")),
                    )?;
                match d {
                    Some(d) => (d, basic(call)?),
                    None => return Ok(()),
                }
            }
            Inst::Call {
                d,
                ret,
                callee,
                args,
            } => {
                let f = *self
                    .funcs
                    .get(callee)
                    .ok_or_else(|| format!("gọi `@{callee}` chưa khai báo"))?;
                if *ret != Ty::Void {
                    self.ty(ret)?;
                }
                let mut av: Vec<BasicMetadataValueEnum<'c>> = Vec::with_capacity(args.len());
                for a in args {
                    av.push(self.opd(a, vals, slots)?.into());
                }
                let name = match d {
                    Some(d) => d.as_str(),
                    None => "",
                };
                let c = llvm(self.b.build_call(f, &av, name))?;
                if let Some((_, class)) = RUNTIME_DECLS.iter().find(|(n, _)| n == callee)
                    && let Some(class) = class
                {
                    self.tag(call_inst(c), class)?;
                }
                match d {
                    Some(d) => (d, basic(c)?),
                    None => return Ok(()),
                }
            }
            Inst::Phi { .. } => return Err("phi giữa khối (verifier phải chặn)".into()),
        };
        if vals.insert(d.to_string(), v).is_some() {
            return Err(format!("`%{d}` định nghĩa hai lần"));
        }
        Ok(())
    }

    fn entry(&mut self, e: &Entry) -> R<()> {
        let ctx = self.ctx;
        let main_g = self
            .g
            .funcs
            .iter()
            .find(|f| f.name == e.main)
            .ok_or_else(|| format!("không có hàm main `@{}`", e.main))?;
        if !main_g.params.is_empty() {
            return Err("main có tham số".into());
        }
        let main_fn = self.funcs[&e.main];
        let entry = self.add_named_fn("gt_entry", ctx.void_type().fn_type(&[], false));
        let bb = ctx.append_basic_block(entry, "entry");
        self.b.position_at_end(bb);
        if e.dev_checks {
            let f = self.add_named_fn("gritrt_dev_checks", ctx.void_type().fn_type(&[], false));
            llvm(self.b.build_call(f, &[], ""))?;
        }
        // khởi tạo static MỘT lần, theo thứ tự của module, TRƯỚC main (như `emit_entry` của codegen)
        for st in &self.g.statics {
            let f = *self
                .funcs
                .get(&st.init)
                .ok_or_else(|| format!("static `@{}`: thiếu hàm khởi tạo", st.name))?;
            let gv = *self
                .globals
                .get(&st.name)
                .ok_or_else(|| format!("static `@{}` chưa khai báo", st.name))?;
            let v = basic(llvm(self.b.build_call(f, &[], "sinit"))?)?;
            llvm(self.b.build_store(gv.as_pointer_value(), v))?;
        }
        let r = llvm(self.b.build_call(main_fn, &[], "main"))?;
        if let Some(signed) = e.report {
            let i64t = ctx.i64_type();
            let rep = self.add_named_fn(
                "gritrt_report_int",
                ctx.void_type()
                    .fn_type(&[i64t.into(), ctx.i32_type().into()], false),
            );
            let BasicValueEnum::IntValue(iv) = basic(r)? else {
                return Err("main không trả số nguyên".into());
            };
            let bits = iv.get_type().get_bit_width();
            if bits > 64 {
                return Err("báo kết quả main rộng hơn 64 bit".into());
            }
            let signed = signed && bits > 1;
            let w = if bits == 64 {
                iv
            } else if signed {
                llvm(self.b.build_int_s_extend(iv, i64t, "w"))?
            } else {
                llvm(self.b.build_int_z_extend(iv, i64t, "w"))?
            };
            let s = ctx.i32_type().const_int(u64::from(signed), false);
            llvm(self.b.build_call(rep, &[w.into(), s.into()], ""))?;
        }
        llvm(self.b.build_return(None))?;
        let i32t = ctx.i32_type();
        let start = self.add_named_fn(
            "gritrt_start",
            i32t.fn_type(&[ctx.ptr_type(AddressSpace::default()).into()], false),
        );
        let cmain = self.add_named_fn("main", i32t.fn_type(&[], false));
        let bb = ctx.append_basic_block(cmain, "entry");
        self.b.position_at_end(bb);
        let r = llvm(self.b.build_call(
            start,
            &[entry.as_global_value().as_pointer_value().into()],
            "r",
        ))?;
        let rv = basic(r)?;
        llvm(self.b.build_return(Some(&rv)))?;
        Ok(())
    }

    fn guard_meta(&mut self, gm: &GuardMeta) -> R<()> {
        let ctx = self.ctx;
        let node = ctx.metadata_node(&[ctx.metadata_string(&gm.attestation).into()]);
        llvm(self.module.add_global_metadata("gt.attest", &node))?;
        let mut entries = Vec::new();
        // bước đệm không vào bảng instance (Guard: `!gt.instances` phải = tập instance đã định nghĩa, không kể hàm hỗ trợ)
        for f in self
            .g
            .funcs
            .iter()
            .filter(|f| !gt_glir::is_tramp_name(&f.name))
        {
            let (sym, readable) = &gm.names[&f.name];
            entries.push(ctx.metadata_string(&format!("{sym}={readable}")).into());
        }
        let inodes = ctx.metadata_node(&entries);
        llvm(self.module.add_global_metadata("gt.instances", &inodes))?;
        let init = ctx.const_string(gm.attestation.as_bytes(), true);
        let g = self.add_named_global(init.get_type(), "gt.attestation".into());
        g.set_initializer(&init);
        g.set_constant(true);
        Ok(())
    }
}

fn basic(c: CallSiteValue<'_>) -> R<BasicValueEnum<'_>> {
    match c.try_as_basic_value() {
        ValueKind::Basic(v) => Ok(v),
        ValueKind::Instruction(_) => Err("lời gọi không trả giá trị".into()),
    }
}

fn call_inst(c: CallSiteValue<'_>) -> Option<InstructionValue<'_>> {
    match c.try_as_basic_value() {
        ValueKind::Basic(v) => v.as_instruction_value(),
        ValueKind::Instruction(i) => Some(i),
    }
}

/// Hằng loại abort của một `call @gritrt_abort(k)` (không phải hằng ⇒ `None`).
fn abort_arg(i: &InstructionValue<'_>) -> Option<u64> {
    if let Some(inkwell::values::Operand::Value(BasicValueEnum::IntValue(v))) = i.get_operand(0) {
        v.get_zero_extended_constant()
    } else {
        None
    }
}

fn callee(i: &InstructionValue<'_>) -> Option<String> {
    if i.get_opcode() != InstructionOpcode::Call {
        return None;
    }
    match CallSiteValue::try_from(*i) {
        Ok(c) => Some(
            c.get_called_fn_value()?
                .get_name()
                .to_string_lossy()
                .into_owned(),
        ),
        Err(()) => None,
    }
}

/// GUARD-POST RIÊNG BACKEND GLIR→LLVM, chốt (d)-tương đương (ADR-P2-02 điều kiện (ii)): với MỖI hàm GLIR `f` (symbol `sym(f)`) và MỖI loại abort `k`,
/// số lời gọi `gritrt_abort(k)` trong hàm LLVM ≥ số khối `Abort(k)` TỚI ĐƯỢC trong `f` (lỗi hạ làm mất một chốt ⇒ vi phạm); mọi `gritrt_abort` có đối số
/// HẰNG; tập hàm LLVM có thân = tập hàm GLIR (+ `gt_entry`/`main` khi người gọi khai `has_entry`). Độc lập với bộ hạ: chỉ đọc hai module. Rỗng = chấp nhận.
#[must_use]
pub fn check_abort_cover(
    g: &gt_glir::Module,
    m: &Module<'_>,
    sym: &dyn Fn(&str) -> String,
    has_entry: bool,
) -> Vec<String> {
    let mut v = Vec::new();
    let mut want_defined: BTreeSet<String> = g.funcs.iter().map(|f| sym(&f.name)).collect();
    // V3-36c: kỳ vọng "có hàm vào" do NGƯỜI GỌI khai (từ `Opts.entry`), không suy từ chính module đang kiểm
    if has_entry {
        want_defined.insert("gt_entry".into());
        want_defined.insert("main".into());
    }
    let defined: BTreeSet<String> = m
        .get_functions()
        .filter(|f| f.count_basic_blocks() > 0)
        .map(|f| f.get_name().to_string_lossy().into_owned())
        .collect();
    if defined != want_defined {
        v.push(format!(
            "tập hàm LLVM {defined:?} ≠ tập hàm GLIR {want_defined:?}"
        ));
    }
    for f in &g.funcs {
        let s = sym(&f.name);
        let mut want: BTreeMap<u64, usize> = BTreeMap::new();
        let reach = reachable(f);
        for (bi, b) in f.blocks.iter().enumerate() {
            if let Term::Abort(k) = &b.term
                && reach[bi]
            {
                match abort_code(k) {
                    Some(c) => *want.entry(c).or_default() += 1,
                    None => v.push(format!("{s}: loại abort lạ `{k}` trong GLIR")),
                }
            }
        }
        let Some(lf) = m.get_function(&s) else {
            v.push(format!("{s}: không có trong module LLVM"));
            continue;
        };
        let mut got: BTreeMap<u64, usize> = BTreeMap::new();
        // FB-P2-06: chỉ khối LLVM TỚI ĐƯỢC (nhánh trên hằng đi một phía) — khối abort còn nhưng chết (bộ hạ làm hằng điều kiện chốt) không tính
        for bb in llvm_reachable(lf) {
            let mut cur = bb.get_first_instruction();
            while let Some(i) = cur {
                if callee(&i).as_deref() == Some("gritrt_abort") {
                    match abort_arg(&i) {
                        Some(k) => *got.entry(k).or_default() += 1,
                        None => v.push(format!(
                            "{s}: gritrt_abort với loại không phải hằng: {}",
                            i.print_to_string()
                        )),
                    }
                }
                cur = i.get_next_instruction();
            }
        }
        for (k, n) in &want {
            let have = match got.get(k) {
                Some(h) => *h,
                None => 0,
            };
            if have < *n {
                v.push(format!(
                    "{s}: {n} khối Abort loại {k} trong GLIR nhưng chỉ {have} lời gọi gritrt_abort({k}) trong LLVM"
                ));
            }
        }
    }
    v
}

/// giá trị hằng của điều kiện `condbr` nếu IRBuilder sẽ gấp nó: hằng `i1`, hoặc `%c` định nghĩa bởi `icmp` hai toán hạng hằng (nguyên, hoặc
/// `null` với `eq`/`ne`). Mọi thứ khác ⇒ `None` (không gấp).
fn const_cond(f: &Func, c: &Opd) -> Option<bool> {
    match c {
        Opd::Int(Ty::I1, v) => Some(v & 1 == 1),
        Opd::Val(name) => f
            .blocks
            .iter()
            .flat_map(|b| b.insts.iter())
            .find_map(|i| match i {
                Inst::ICmp { d, pred, ty, a, b } if d == name => match (a, b) {
                    (Opd::Int(_, x), Opd::Int(_, y)) => {
                        let w = ty.bits()?;
                        let m = if w >= 128 {
                            u128::MAX
                        } else {
                            (1u128 << w) - 1
                        };
                        let (ux, uy) = ((*x as u128) & m, (*y as u128) & m);
                        let sx = |u: u128| -> i128 {
                            if w < 128 && (u >> (w - 1)) & 1 == 1 {
                                (u as i128) - (1i128 << w)
                            } else {
                                u as i128
                            }
                        };
                        let (ix, iy) = (sx(ux), sx(uy));
                        Some(match pred {
                            CmpPred::Eq => ux == uy,
                            CmpPred::Ne => ux != uy,
                            CmpPred::Ult => ux < uy,
                            CmpPred::Ule => ux <= uy,
                            CmpPred::Ugt => ux > uy,
                            CmpPred::Uge => ux >= uy,
                            CmpPred::Slt => ix < iy,
                            CmpPred::Sle => ix <= iy,
                            CmpPred::Sgt => ix > iy,
                            CmpPred::Sge => ix >= iy,
                        })
                    }
                    (Opd::Null, Opd::Null) => match pred {
                        CmpPred::Eq => Some(true),
                        CmpPred::Ne => Some(false),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            }),
        _ => None,
    }
}

/// khối LLVM tới được từ khối vào; `br i1 <hằng>` chỉ đi nhánh được chọn (toán hạng của `br` có điều kiện: [điều kiện, đích SAI, đích ĐÚNG]).
fn llvm_reachable<'c>(lf: FunctionValue<'c>) -> Vec<BasicBlock<'c>> {
    use inkwell::values::Operand;
    let Some(entry) = lf.get_first_basic_block() else {
        return Vec::new();
    };
    let mut seen: Vec<BasicBlock<'c>> = Vec::new();
    let mut st = vec![entry];
    while let Some(b) = st.pop() {
        if seen.contains(&b) {
            continue;
        }
        seen.push(b);
        let Some(t) = b.get_terminator() else {
            continue;
        };
        let n = t.get_num_operands();
        let blocks: Vec<BasicBlock<'c>> = (0..n)
            .filter_map(|k| match t.get_operand(k) {
                Some(Operand::Block(bb)) => Some(bb),
                _ => None,
            })
            .collect();
        if t.get_opcode() == InstructionOpcode::Br
            && n == 3
            && blocks.len() == 2
            && let Some(Operand::Value(BasicValueEnum::IntValue(c))) = t.get_operand(0)
            && let Some(v) = c.get_zero_extended_constant()
        {
            st.push(if v & 1 == 1 { blocks[1] } else { blocks[0] });
            continue;
        }
        st.extend(blocks);
    }
    seen
}

/// khối tới được từ khối 0 (gấp hằng tối thiểu ở `condbr`, xem [`const_cond`])
fn reachable(f: &Func) -> Vec<bool> {
    let idx: BTreeMap<&str, usize> = f
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (b.name.as_str(), i))
        .collect();
    let mut r = vec![false; f.blocks.len()];
    let mut st = vec![0usize];
    while let Some(i) = st.pop() {
        if i >= r.len() || std::mem::replace(&mut r[i], true) {
            continue;
        }
        let ts: Vec<&String> = match &f.blocks[i].term {
            Term::Br(t) => vec![t],
            // FB-P2-06: gấp hằng TỐI THIỂU, đúng thứ IRBuilder của LLVM gấp khi hạ 1:1 (hằng `i1`, `icmp` hai toán hạng hằng) — để chốt chết HỢP
            // LỆ không bị đòi; gấp yếu hơn LLVM ⇒ báo giả (an toàn), mạnh hơn ⇒ chỉ bỏ chốt chết theo ngữ nghĩa GLIR
            Term::CondBr(c, a, b) => match const_cond(f, c) {
                Some(true) => vec![a],
                Some(false) => vec![b],
                None => vec![a, b],
            },
            Term::Ret(_) | Term::Abort(_) => vec![],
        };
        for t in ts {
            if let Some(j) = idx.get(t.as_str()) {
                st.push(*j);
            }
        }
    }
    r
}

type Names<'c> = Vec<(GlobalValue<'c>, String)>;

fn check_module_names<'c>(module: &Module<'c>, names: &Names<'c>) -> R<()> {
    // GL9: kiểm trên chính giá trị vừa tạo, tra theo tên có thể trả về đối tượng khác.
    let mut known = std::collections::HashSet::with_capacity(names.len());
    for &(value, ref expected) in names {
        let actual = value.get_name();
        if actual.to_bytes() != expected.as_bytes() {
            return Err(format!("GL9 LLVM đổi tên `{expected}` thành {actual:?}"));
        }
        known.insert(value);
    }
    for f in module.get_functions() {
        if known.contains(&f.as_global_value()) {
            continue;
        }
        if !f.get_name().to_bytes().starts_with(b"llvm.") || f.count_basic_blocks() != 0 {
            return Err(format!("GL9 hàm chưa ghi tên {:?}", f.get_name()));
        }
    }
    // Không dùng build_global_string(_ptr), nên không có hằng ẩn danh được miễn.
    for v in module.get_globals() {
        if !known.contains(&v) {
            return Err(format!("GL9 global chưa ghi tên {:?}", v.get_name()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    /// ADR-P2-13 D1: mọi hàm trong bảng `declare` của bộ hạ nằm trong bảng runtime của Guard VÀ cùng lớp nghĩa vụ; mỗi hàm có chữ ký.
    #[test]
    fn runtime_decls_are_a_subset_of_the_guard_table_with_the_same_class() {
        for (name, class) in super::RUNTIME_DECLS {
            let guard = gt_guard::RUNTIME.iter().find(|(n, _)| *n == name);
            assert_eq!(guard.map(|(_, c)| *c), Some(class), "{name}");
            assert!(super::runtime_sig(name).is_some(), "{name}: thiếu chữ ký");
        }
    }
}

#[cfg(test)]
mod name_tests {
    use super::*;

    /// Phòng thủ — không tới được từ nguồn Grit (D0 không thấy symbol vi phạm).
    #[test]
    fn untracked_values_v4_28() {
        let ctx = Context::create();
        let ty = ctx.void_type().fn_type(&[], false);
        let names = Names::new();
        let rejects = |m: &Module<'_>| {
            assert!(
                check_module_names(m, &names)
                    .unwrap_err()
                    .starts_with("GL9")
            )
        };
        let m = ctx.create_module("global");
        m.add_global(ctx.i8_type(), None, "extra");
        rejects(&m);
        let m = ctx.create_module("mixed");
        let known = m.add_function("known", ty, None);
        m.add_function("extra", ty, None);
        let tracked = vec![(known.as_global_value(), "known".into())];
        assert!(
            check_module_names(&m, &tracked)
                .unwrap_err()
                .starts_with("GL9")
        );
        let m = ctx.create_module("function");
        m.add_function("extra", ty, None);
        rejects(&m);
        let m = ctx.create_module("intrinsic");
        let f = m.add_function("llvm.trap", ty, None);
        check_module_names(&m, &names).unwrap();
        ctx.append_basic_block(f, "entry");
        rejects(&m);
    }
}
