//! IR Guard (ADR-029 §6): mỗi luật có test CHẤP NHẬN và test TỪ CHỐI trên IR dựng tay ("IR bị sửa tay bị từ chối").
use gt_guard::{ATTEST_KEY, GuardInput, INSTANCES_KEY, OBL_KIND, check_module};
use gt_llvm::inkwell::AtomicOrdering;
use gt_llvm::inkwell::AtomicRMWBinOp;
use gt_llvm::inkwell::attributes::{Attribute, AttributeLoc};
use gt_llvm::inkwell::builder::Builder;
use gt_llvm::inkwell::context::Context;
use gt_llvm::inkwell::module::Module;
use gt_llvm::inkwell::values::{BasicValue, FunctionValue, InstructionValue};

const ATT: &str = "att-1234";

struct W<'c> {
    ctx: &'c Context,
    m: Module<'c>,
    b: Builder<'c>,
    abort: FunctionValue<'c>,
    /// tên hàm đã định nghĩa qua `func` (tập cho phép và nội dung `!gt.instances` mặc định của harness)
    names: std::cell::RefCell<Vec<String>>,
    /// V4-38b (G10): trước khi kiểm, thêm `"probe-stack"="inline-asm"` cho mọi hàm có thân chưa có thuộc tính đó (như codegen thật). Các test G10
    /// (`*_v4_38b`) đặt `false` để kiểm IR NGUYÊN VĂN.
    probe: bool,
}

fn world<'a>(ctx: &'a Context, noreturn: bool, attest: Option<&str>) -> W<'a> {
    let m = ctx.create_module("t");
    let b = ctx.create_builder();
    let abort = m.add_function(
        "gritrt_abort",
        ctx.void_type().fn_type(&[ctx.i32_type().into()], false),
        None,
    );
    if noreturn {
        abort.add_attribute(
            AttributeLoc::Function,
            ctx.create_enum_attribute(Attribute::get_named_enum_kind_id("noreturn"), 0),
        );
    }
    if let Some(a) = attest {
        let node = ctx.metadata_node(&[ctx.metadata_string(a).into()]);
        m.add_global_metadata(ATTEST_KEY, &node).expect("metadata");
    }
    W {
        ctx,
        m,
        b,
        abort,
        names: std::cell::RefCell::new(Vec::new()),
        probe: true,
    }
}

/// Thêm `"probe-stack"="inline-asm"` vào mọi hàm CÓ THÂN chưa mang thuộc tính `probe-stack` (đúng việc vòng V4-38b ở `compile`).
fn add_probe(w: &W<'_>) {
    if !w.probe {
        return;
    }
    let attr = w.ctx.create_string_attribute("probe-stack", "inline-asm");
    for f in w.m.get_functions() {
        let has = f
            .attributes(AttributeLoc::Function)
            .iter()
            .any(|a| a.is_string() && a.get_string_kind_id().to_bytes() == b"probe-stack");
        if f.count_basic_blocks() > 0 && !has {
            f.add_attribute(AttributeLoc::Function, attr);
        }
    }
}

impl<'c> W<'c> {
    fn func(&self, name: &str) -> FunctionValue<'c> {
        let f = self
            .m
            .add_function(name, self.ctx.void_type().fn_type(&[], false), None);
        let bb = self.ctx.append_basic_block(f, "bb0");
        self.b.position_at_end(bb);
        self.names.borrow_mut().push(name.to_string());
        f
    }

    /// khối `trap.0` đúng mẫu: call abort + unreachable
    fn good_trap(&self, f: FunctionValue<'c>) {
        let t = self.ctx.append_basic_block(f, "trap.0");
        self.b.position_at_end(t);
        self.b
            .build_call(
                self.abort,
                &[self.ctx.i32_type().const_int(1, false).into()],
                "",
            )
            .expect("call");
        self.b.build_unreachable().expect("unreachable");
    }

    fn tag(&self, inst: InstructionValue<'c>, class: &str) {
        let node = self
            .ctx
            .metadata_node(&[self.ctx.metadata_string(class).into()]);
        inst.set_metadata(node, self.ctx.get_kind_id(OBL_KIND))
            .expect("set");
    }

    /// ghi `!gt.instances` đúng theo các hàm đã tạo (test muốn lệch thì dùng `check_with`)
    fn check(&self) -> Vec<String> {
        let names = self.names.borrow().clone();
        let entries: Vec<_> = names
            .iter()
            .map(|n| self.ctx.metadata_string(&format!("{n}={n}")).into())
            .collect();
        self.m
            .add_global_metadata(INSTANCES_KEY, &self.ctx.metadata_node(&entries))
            .expect("metadata");
        self.check_with(&names)
    }

    /// kiểm với tập cho phép tuỳ ý (không thêm metadata)
    fn check_with(&self, allowed: &[String]) -> Vec<String> {
        add_probe(self);
        check_module(
            &self.m,
            &GuardInput {
                attestation: ATT,
                instances: allowed,
            },
        )
    }
}

/// hoàn tất hàm hợp lệ: entry → ret, cộng một khối trap đúng mẫu (mồ côi nhưng verifier cho phép)
fn finish_ok<'a>(w: &W<'a>, f: FunctionValue<'a>) {
    w.good_trap(f);
    let e = f.get_first_basic_block().expect("entry");
    w.b.position_at_end(e);
    w.b.build_return(None).expect("ret");
}

fn has(v: &[String], needle: &str) -> bool {
    v.iter().any(|s| s.contains(needle))
}

#[test]
fn accepts_well_formed_module() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    finish_ok(&w, f);
    assert_eq!(w.check(), Vec::<String>::new());
}

#[test]
fn rejects_wrong_or_missing_attestation() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some("khac"));
    let f = w.func("f");
    finish_ok(&w, f);
    assert!(has(&w.check(), "attestation lệch"), "{:?}", w.check());
    let ctx2 = Context::create();
    let w2 = world(&ctx2, true, None);
    let f2 = w2.func("f");
    finish_ok(&w2, f2);
    assert!(
        has(&w2.check(), "thiếu metadata !gt.attest"),
        "{:?}",
        w2.check()
    );
}

#[test]
fn rejects_stray_unreachable() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let _f = w.func("f");
    w.b.build_unreachable().expect("u"); // trong khối bb0, không phải trap.*
    assert!(has(&w.check(), "không đúng mẫu abort"), "{:?}", w.check());
}

#[test]
fn rejects_unreachable_in_trap_block_without_abort_call() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    let t = ctx.append_basic_block(f, "trap.0");
    w.b.build_unconditional_branch(t).expect("br");
    w.b.position_at_end(t);
    w.b.build_unreachable().expect("u"); // tên đúng nhưng KHÔNG có call abort ngay trước
    assert!(has(&w.check(), "không đúng mẫu abort"), "{:?}", w.check());
}

#[test]
fn rejects_abort_without_noreturn() {
    let ctx = Context::create();
    let w = world(&ctx, false, Some(ATT)); // gritrt_abort KHÔNG noreturn
    let f = w.func("f");
    finish_ok(&w, f);
    assert!(has(&w.check(), "không đúng mẫu abort"), "{:?}", w.check());
}

#[test]
fn atomic_operations_need_matching_obligation() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    let i64t = ctx.i64_type();
    let slot = w.b.build_alloca(i64t, "x").expect("alloca");
    let rmw =
        w.b.build_atomicrmw(
            AtomicRMWBinOp::Add,
            slot,
            i64t.const_int(1, false),
            AtomicOrdering::Release,
        )
        .expect("rmw");
    let inst = rmw.as_instruction().expect("inst");
    finish_ok(&w, f);
    assert!(has(&w.check(), "thiếu metadata !gt.obl"), "{:?}", w.check());
    w.tag(inst, "E0501"); // sai lớp
    assert!(has(&w.check(), "cần `E0503`"), "{:?}", w.check());
    w.tag(inst, "E0503");
    assert_eq!(w.check(), Vec::<String>::new());
}

#[test]
fn plain_load_store_are_not_sensitive_but_atomic_ones_are() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    let i64t = ctx.i64_type();
    let slot = w.b.build_alloca(i64t, "x").expect("alloca");
    w.b.build_store(slot, i64t.const_zero()).expect("store"); // thường: không cần metadata
    let ld = w.b.build_load(i64t, slot, "l").expect("load");
    finish_ok(&w, f);
    assert_eq!(w.check(), Vec::<String>::new());
    // biến load thành atomic ⇒ nhạy cảm
    let li = ld.as_instruction_value().expect("i");
    li.set_atomic_ordering(AtomicOrdering::Acquire)
        .expect("ord");
    li.set_alignment(8).expect("al");
    assert!(has(&w.check(), "thiếu metadata !gt.obl"), "{:?}", w.check());
}

#[test]
fn runtime_calls_need_their_class() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    let ptr = ctx.ptr_type(Default::default());
    let spawn = w.m.add_function(
        "gritrt_spawn",
        ctx.void_type().fn_type(&[ptr.into(), ptr.into()], false),
        None,
    );
    let lock = w.m.add_function(
        "gritrt_mutex_lock",
        ctx.void_type().fn_type(&[ptr.into()], false),
        None,
    );
    let p = ptr.const_null();
    let c1 = w.b.build_call(spawn, &[p.into(), p.into()], "").expect("c");
    let c2 = w.b.build_call(lock, &[p.into()], "").expect("c");
    finish_ok(&w, f);
    let v = w.check();
    assert_eq!(
        v.iter()
            .filter(|s| s.contains("thiếu metadata !gt.obl"))
            .count(),
        2,
        "{v:?}"
    );
    w.tag(c1.try_as_basic_value().expect_instruction("call"), "E0501");
    w.tag(c2.try_as_basic_value().expect_instruction("call"), "E0502");
    assert_eq!(w.check(), Vec::<String>::new());
}

/// FAIL_OPEN_AUDIT G1: gọi `gritrt_*` qua CON TRỎ (lời gọi gián tiếp) làm `callee_name` trả `None` ⇒ luật "lớp nghĩa vụ" và "đích mọi lời gọi" không chạy.
/// Quy tắc mới: địa chỉ của hàm `gritrt_*` chỉ được dùng làm đích gọi TRỰC TIẾP (không lưu, không truyền làm đối số, không gọi gián tiếp).
#[test]
fn runtime_function_addresses_may_only_be_called_directly() {
    let ctx = Context::create();
    // (1) lưu địa chỉ rồi gọi gián tiếp một hàm nhạy cảm (đọc tệp) không mang !gt.obl
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    let ptr = ctx.ptr_type(Default::default());
    let i64t = ctx.i64_type();
    let fs_read_ty = ctx.i32_type().fn_type(&[ptr.into(), i64t.into()], false);
    let fs_read = w.m.add_function("gritrt_fs_read", fs_read_ty, None);
    let slot = w.b.build_alloca(ptr, "slot").expect("alloca");
    w.b.build_store(slot, fs_read.as_global_value().as_pointer_value())
        .expect("store");
    let fp =
        w.b.build_load(ptr, slot, "fp")
            .expect("load")
            .into_pointer_value();
    w.b.build_indirect_call(
        fs_read_ty,
        fp,
        &[ptr.const_null().into(), i64t.const_zero().into()],
        "",
    )
    .expect("indirect");
    finish_ok(&w, f);
    let v = w.check();
    assert!(
        has(&v, "gritrt_fs_read"),
        "gọi gián tiếp hàm runtime bị CHẤP NHẬN: {v:?}"
    );

    // (2) chỉ lưu địa chỉ (không gọi) cũng bị từ chối
    let ctx2 = Context::create();
    let w = world(&ctx2, true, Some(ATT));
    let f = w.func("f");
    let ptr = ctx2.ptr_type(Default::default());
    let alloc = w.m.add_function(
        "gritrt_alloc",
        ptr.fn_type(&[ctx2.i64_type().into()], false),
        None,
    );
    let slot = w.b.build_alloca(ptr, "slot").expect("alloca");
    w.b.build_store(slot, alloc.as_global_value().as_pointer_value())
        .expect("store");
    finish_ok(&w, f);
    let v = w.check();
    assert!(
        has(&v, "gritrt_alloc"),
        "lưu địa chỉ hàm runtime bị CHẤP NHẬN: {v:?}"
    );

    // (3) đối chứng: gọi TRỰC TIẾP hàm không nhạy cảm (gritrt_alloc, lớp None) vẫn được chấp nhận
    let ctx3 = Context::create();
    let w = world(&ctx3, true, Some(ATT));
    let f = w.func("f");
    let ptr = ctx3.ptr_type(Default::default());
    let alloc = w.m.add_function(
        "gritrt_alloc",
        ptr.fn_type(&[ctx3.i64_type().into()], false),
        None,
    );
    w.b.build_call(alloc, &[ctx3.i64_type().const_int(16, false).into()], "")
        .expect("call");
    finish_ok(&w, f);
    assert_eq!(w.check(), Vec::<String>::new());
}

#[test]
fn rejects_poison_flags_but_allows_plain_arithmetic_and_gep() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    let i32t = ctx.i32_type();
    let a = w.b.build_alloca(i32t, "a").expect("a");
    let x = w.b.build_load(i32t, a, "x").expect("x").into_int_value();
    let st = ctx.struct_type(&[i32t.into(), i32t.into()], false);
    let g = w.b.build_alloca(st, "g").expect("g");
    let _ = w.b.build_struct_gep(st, g, 1, "f").expect("gep");
    let s = w.b.build_int_add(x, x, "plain").expect("add");
    finish_ok(&w, f);
    assert_eq!(
        w.check(),
        Vec::<String>::new(),
        "cộng thường + GEP phải được chấp nhận"
    );
    // thêm một phép cộng có `nsw` vào cuối khối entry (trước ret): dựng lại vị trí
    let e = f.get_first_basic_block().expect("entry");
    let ret = e.get_terminator().expect("ret");
    w.b.position_before(&ret);
    let _ = w.b.build_int_nsw_add(s, s, "wrapless").expect("nsw");
    let v = w.check();
    assert!(has(&v, "cờ sinh poison/UB `nsw`"), "{v:?}");
}

/// FB-9: `nuw` trên phép CỘNG vẫn bị từ chối (chỉ cụm `getelementptr inbounds nuw` của biểu thức hằng được miễn)
#[test]
fn nuw_on_arithmetic_is_still_rejected() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    let i32t = ctx.i32_type();
    let a = w.b.build_alloca(i32t, "a").expect("a");
    let x = w.b.build_load(i32t, a, "x").expect("x").into_int_value();
    let _ = w.b.build_int_nuw_add(x, x, "nuwadd").expect("nuw");
    finish_ok(&w, f);
    let v = w.check();
    assert!(has(&v, "cờ sinh poison/UB `nuw`"), "{v:?}");
}

#[test]
fn rejects_unverifiable_ir() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let _f = w.func("f"); // khối bb0 không có terminator ⇒ verifier từ chối
    assert!(has(&w.check(), "LLVM verifier từ chối"), "{:?}", w.check());
}

/// Đột biến #1 (lib.rs:29 `condition → false`) KHÔNG bị test này giết và là TƯƠNG ĐƯƠNG theo hướng chấp nhận (xem KNOWN_LIMITATIONS "gt-guard"):
/// dạng chữ chỉ cho ra `@tên(` ở lệnh `call`/`invoke`; `invoke` là terminator nên không thể đứng ngay trước `unreachable` trong cùng khối.
/// Test này khoá hành vi mong muốn: `unreachable` sau một lệnh không phải call (dù nhắc `@gritrt_abort`) bị từ chối.
#[test]
fn unreachable_after_a_non_call_mentioning_abort_is_rejected() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    let t = ctx.append_basic_block(f, "trap.0");
    w.b.build_unconditional_branch(t).expect("br");
    w.b.position_at_end(t);
    let slot =
        w.b.build_alloca(ctx.ptr_type(Default::default()), "s")
            .expect("alloca");
    // lệnh KHÔNG phải call nhưng có `@gritrt_abort` trong dạng chữ
    w.b.build_store(slot, w.abort.as_global_value().as_pointer_value())
        .expect("store");
    w.b.build_unreachable().expect("u");
    let v = w.check();
    assert!(has(&v, "không đúng mẫu abort"), "{v:?}");
}

/// Đột biến sống sót #2 (lib.rs:158 `condition → false`): `llvm.assume` phải bị cấm (cho phép tối ưu viên suy luận từ giả định tự khẳng định).
#[test]
fn rejects_llvm_assume() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    let assume = gt_llvm::inkwell::intrinsics::Intrinsic::find("llvm.assume")
        .expect("intrinsic")
        .get_declaration(&w.m, &[])
        .expect("decl");
    w.b.build_call(assume, &[ctx.bool_type().const_int(1, false).into()], "")
        .expect("call");
    finish_ok(&w, f);
    let v = w.check();
    assert!(has(&v, "`llvm.assume` bị cấm"), "{v:?}");
}

/// FAIL_OPEN_AUDIT G1.5: an arbitrary LLVM intrinsic can encode poison via an
/// immediate flag. The Guard must accept only the intrinsic families emitted
/// by this code generator, even when the LLVM verifier accepts the call.
#[test]
fn rejects_non_allowlisted_llvm_intrinsic_with_poison_flag() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    let abs = gt_llvm::inkwell::intrinsics::Intrinsic::find("llvm.abs")
        .expect("intrinsic")
        .get_declaration(&w.m, &[ctx.i32_type().into()])
        .expect("decl");
    w.b.build_call(
        abs,
        &[
            ctx.i32_type().const_int(1, false).into(),
            ctx.bool_type().const_int(1, false).into(),
        ],
        "abs",
    )
    .expect("call");
    finish_ok(&w, f);
    let v = w.check();
    assert!(has(&v, "LLVM intrinsic ngoài danh sách cho phép"), "{v:?}");
}

fn declare<'c>(w: &W<'c>, name: &str, params: usize) -> FunctionValue<'c> {
    let ptr = w.ctx.ptr_type(Default::default());
    let ps: Vec<_> = (0..params).map(|_| ptr.into()).collect();
    w.m.add_function(name, w.ctx.void_type().fn_type(&ps, false), None)
}

/// Lớp I/O (E0310): mọi lời gọi runtime I/O qua `Cap` phải mang `!gt.obl = E0310`; thiếu hoặc sai lớp ⇒ từ chối.
#[test]
fn io_runtime_calls_need_the_capability_class() {
    for name in [
        "gritrt_arg_ptr",
        "gritrt_arg_len",
        "gritrt_fs_read",
        "gritrt_file_len",
        "gritrt_file_ptr",
        "gritrt_write_u64",
        "gritrt_write_str",
    ] {
        let ctx = Context::create();
        let w = world(&ctx, true, Some(ATT));
        let f = w.func("f");
        let callee = declare(&w, name, 0);
        let c = w.b.build_call(callee, &[], "").expect("call");
        finish_ok(&w, f);
        let inst = c.try_as_basic_value().expect_instruction("call");
        assert!(
            has(&w.check(), "thiếu metadata !gt.obl") && has(&w.check(), "`E0310`"),
            "{name}: {:?}",
            w.check()
        );
        w.tag(inst, "E0502"); // sai lớp
        assert!(has(&w.check(), "cần `E0310`"), "{name}: {:?}", w.check());
        w.tag(inst, "E0310");
        assert_eq!(w.check(), Vec::<String>::new(), "{name}");
    }
}

/// Bảng runtime đóng: `gritrt_*` lạ và hàm ngoài (FFI) bị từ chối; `llvm.*`, hàm có thân, và runtime không nhạy cảm thì được.
#[test]
fn unknown_runtime_and_external_calls_are_rejected_known_ones_accepted() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    let unknown = declare(&w, "gritrt_exec", 0);
    w.b.build_call(unknown, &[], "").expect("call");
    let ext = declare(&w, "system", 1);
    let p = ctx.ptr_type(Default::default()).const_null();
    w.b.build_call(ext, &[p.into()], "").expect("call");
    finish_ok(&w, f);
    let v = w.check();
    assert!(has(&v, "`gritrt_exec` không thuộc lớp nào"), "{v:?}");
    assert!(has(&v, "hàm ngoài `system`"), "{v:?}");

    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("g");
    for name in ["gritrt_start", "gritrt_report_int", "gritrt_alloc"] {
        let c = declare(&w, name, 0);
        w.b.build_call(c, &[], "").expect("call");
    }
    let defined = w.m.add_function(
        "callee_with_body",
        ctx.void_type().fn_type(&[], false),
        None,
    );
    w.names.borrow_mut().push("callee_with_body".to_string());
    let bb = ctx.append_basic_block(defined, "bb0");
    let here = w.b.get_insert_block().expect("blk");
    w.b.position_at_end(bb);
    w.b.build_return(None).expect("ret");
    w.b.position_at_end(here);
    w.b.build_call(defined, &[], "").expect("call");
    let i32t = ctx.i32_type();
    let intr = gt_llvm::inkwell::intrinsics::Intrinsic::find("llvm.uadd.with.overflow")
        .expect("intrinsic")
        .get_declaration(&w.m, &[i32t.into()])
        .expect("decl");
    w.b.build_call(
        intr,
        &[i32t.const_zero().into(), i32t.const_zero().into()],
        "",
    )
    .expect("call");
    finish_ok(&w, f);
    assert_eq!(w.check(), Vec::<String>::new());
}

/// FB-2 (hồi quy): tên hàm có ký tự không ASCII (`h⊲0` — hợp đồng) phải được nhận ra là hàm CÓ THÂN trong module; trước đây Guard so tên theo
/// dạng chữ đã thoát của LLVM nên từ chối nhầm lời gọi hợp lệ. Ngược lại hàm CHỈ KHAI BÁO tên Unicode vẫn bị từ chối.
#[test]
fn unicode_named_functions_are_resolved_by_api_not_by_printed_text() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    let defined =
        w.m.add_function("main::h⊲0#3", ctx.void_type().fn_type(&[], false), None);
    let bb = ctx.append_basic_block(defined, "bb0");
    let here = w.b.get_insert_block().expect("blk");
    w.b.position_at_end(bb);
    w.b.build_return(None).expect("ret");
    w.b.position_at_end(here);
    w.b.build_call(defined, &[], "").expect("call");
    finish_ok(&w, f);
    w.names.borrow_mut().push("main::h⊲0#3".to_string());
    // lời gọi tới hàm Unicode CÓ THÂN được nhận ra bằng API (không còn báo "lời gọi hàm ngoài"); riêng TÊN không ASCII bị luật
    // symbol từ chối (Q69: codegen không bao giờ sinh tên như vậy nữa)
    let v = w.check();
    assert!(!has(&v, "lời gọi hàm ngoài"), "{v:?}");
    assert!(has(&v, "không phải ASCII"), "{v:?}");

    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    let ext =
        w.m.add_function("hàm_ngoài⊳1", ctx.void_type().fn_type(&[], false), None);
    w.b.build_call(ext, &[], "").expect("call");
    finish_ok(&w, f);
    let v = w.check();
    assert!(has(&v, "lời gọi hàm ngoài `hàm_ngoài⊳1`"), "{v:?}");
}

#[test]
fn rejects_function_outside_instance_table() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    finish_ok(&w, f);
    let g = w.func("rogue");
    finish_ok(&w, g);
    // metadata liệt kê cả hai, nhưng bảng của M4 chỉ cho `f`
    let entries: Vec<_> = ["f", "rogue"]
        .iter()
        .map(|n| ctx.metadata_string(&format!("{n}={n}")).into())
        .collect();
    w.m.add_global_metadata(INSTANCES_KEY, &ctx.metadata_node(&entries))
        .expect("md");
    let v = w.check_with(&["f".to_string()]);
    assert!(has(&v, "không thuộc bảng instance"), "{v:?}");
}

#[test]
fn rejects_non_ascii_function_name() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("h⊲0");
    finish_ok(&w, f);
    let v = w.check();
    assert!(has(&v, "không phải ASCII"), "{v:?}");
}

#[test]
fn rejects_instances_metadata_that_disagrees_with_the_ir() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    finish_ok(&w, f);
    // metadata nói `g` mà IR định nghĩa `f`
    let node = ctx.metadata_node(&[ctx.metadata_string("g=g").into()]);
    w.m.add_global_metadata(INSTANCES_KEY, &node).expect("md");
    let v = w.check_with(&["f".to_string(), "g".to_string()]);
    assert!(has(&v, "!gt.instances lệch IR"), "{v:?}");
    // thiếu hẳn metadata cũng bị từ chối
    let ctx2 = Context::create();
    let w2 = world(&ctx2, true, Some(ATT));
    let f2 = w2.func("f");
    finish_ok(&w2, f2);
    let v2 = w2.check_with(&["f".to_string()]);
    assert!(has(&v2, "!gt.instances lệch IR"), "{v2:?}");
}

#[test]
fn rejects_module_without_any_instance() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let v = w.check();
    assert!(has(&v, "không định nghĩa instance nào"), "{v:?}");
}

#[test]
fn entry_function_is_allowed_outside_the_table() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    finish_ok(&w, f);
    let node = ctx.metadata_node(&[ctx.metadata_string("f=f").into()]);
    w.m.add_global_metadata(INSTANCES_KEY, &node).expect("md");
    let e = w.func("gt_entry");
    finish_ok(&w, e);
    // `gt_entry` KHÔNG nằm trong tập cho phép lẫn metadata mà vẫn được chấp nhận
    assert_eq!(w.check_with(&["f".to_string()]), Vec::<String>::new());
}

/// Hàm hỗ trợ do codegen sinh: `main` của C và `gt.tramp.<số>` được chấp nhận ngoài bảng instance; dạng gần giống thì không.
#[test]
fn support_functions_are_accepted_only_in_their_exact_forms() {
    let build = |extra: &[&str]| -> Vec<String> {
        let ctx = Context::create();
        let w = world(&ctx, true, Some(ATT));
        let f = w.func("f");
        finish_ok(&w, f);
        let node = ctx.metadata_node(&[ctx.metadata_string("f=f").into()]);
        w.m.add_global_metadata(INSTANCES_KEY, &node).expect("md");
        for n in extra {
            let g = w.func(n);
            finish_ok(&w, g);
        }
        w.check_with(&["f".to_string()])
    };
    assert_eq!(
        build(&["main", "gt.tramp.0", "gt.tramp.12"]),
        Vec::<String>::new()
    );
    for bad in [
        "gt.tramp.",
        "gt.trampX",
        "gt.tramp.1x",
        "gt.tramp",
        "Main",
        "gt_entry2",
    ] {
        let v = build(&[bad]);
        assert!(has(&v, "không thuộc bảng instance"), "{bad}: {v:?}");
    }
}

/// Tên hàm chỉ KHAI BÁO (runtime/llvm) cũng phải toàn ASCII; ký tự `-`, khoảng trắng, `$`, dấu nháy bị từ chối.
#[test]
fn symbol_charset_is_strict() {
    for bad in ["a-b", "a b", "a$b", "a\"b", ""] {
        let ctx = Context::create();
        let w = world(&ctx, true, Some(ATT));
        let f = w.func("f");
        finish_ok(&w, f);
        if !bad.is_empty() {
            w.m.add_function(bad, ctx.void_type().fn_type(&[], false), None);
        }
        let v = w.check();
        if bad.is_empty() {
            assert!(!has(&v, "không phải ASCII"), "{v:?}");
        } else {
            assert!(has(&v, "không phải ASCII"), "{bad}: {v:?}");
        }
    }
    // ký tự hợp lệ: chữ, số, `_`, `.`
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("Ab_9.z");
    finish_ok(&w, f);
    assert_eq!(w.check(), Vec::<String>::new());
}

// ---------------------------------------------------------------------------------------------------------------------------------
// GUARD-POST (ADR-036 §6a): `check_post` = mọi luật của `check_module` + không giảm số `gritrt_abort` theo (hàm, loại) + không FMA/thuộc tính FP.
// ---------------------------------------------------------------------------------------------------------------------------------
use gt_guard::{PreFacts, check_post, pre_facts};

fn trap_kind<'a>(w: &W<'a>, f: FunctionValue<'a>, name: &str, kind: u64) {
    let t = w.ctx.append_basic_block(f, name);
    w.b.position_at_end(t);
    w.b.build_call(
        w.abort,
        &[w.ctx.i32_type().const_int(kind, false).into()],
        "",
    )
    .expect("call");
    w.b.build_unreachable().expect("unreachable");
}

/// gắn `!gt.instances` đúng theo các hàm đã tạo
fn add_instances(w: &W<'_>) {
    let names = w.names.borrow().clone();
    let entries: Vec<_> = names
        .iter()
        .map(|n| w.ctx.metadata_string(&format!("{n}={n}")).into())
        .collect();
    w.m.add_global_metadata(INSTANCES_KEY, &w.ctx.metadata_node(&entries))
        .expect("metadata");
}

/// hàm `f` có các khối trap theo (tên, loại) rồi ret ở entry; đã gắn `!gt.instances`
fn module_with_traps<'a>(ctx: &'a Context, traps: &[(&str, u64)]) -> W<'a> {
    let w = world(ctx, true, Some(ATT));
    let f = w.func("f");
    for (n, k) in traps {
        trap_kind(&w, f, n, *k);
    }
    let e = f.get_first_basic_block().expect("entry");
    w.b.position_at_end(e);
    w.b.build_return(None).expect("ret");
    add_instances(&w);
    w
}

fn post(w: &W<'_>, pre: &PreFacts) -> Vec<String> {
    add_probe(w);
    let names = w.names.borrow().clone();
    check_post(
        &w.m,
        &GuardInput {
            attestation: ATT,
            instances: &names,
        },
        pre,
    )
}

/// đặt con trỏ dựng trước lệnh `ret` của entry của `f`
fn before_ret(w: &W<'_>, name: &str) {
    let f = w.m.get_function(name).expect("hàm");
    let ret = f
        .get_first_basic_block()
        .expect("entry")
        .get_terminator()
        .expect("ret");
    w.b.position_before(&ret);
}

#[test]
fn post_accepts_equal_or_more_aborts_per_function_and_kind() {
    let c0 = Context::create();
    let before = module_with_traps(&c0, &[("trap.0", 1), ("trap.1", 2)]);
    let pre = pre_facts(&before.m);
    assert_eq!(post(&before, &pre), Vec::<String>::new());
    let c1 = Context::create();
    let more = module_with_traps(&c1, &[("trap.0", 1), ("trap.1", 2), ("trap.2", 2)]);
    assert_eq!(
        post(&more, &pre),
        Vec::<String>::new(),
        "thêm abort không phải vi phạm"
    );
}

#[test]
fn post_rejects_fewer_aborts_of_a_kind_even_if_another_kind_compensates() {
    let c0 = Context::create();
    let before = module_with_traps(&c0, &[("trap.0", 1), ("trap.1", 2)]);
    let pre = pre_facts(&before.m);
    // mất một abort loại 2
    let c1 = Context::create();
    let fewer = module_with_traps(&c1, &[("trap.0", 1)]);
    let v = post(&fewer, &pre);
    assert!(has(&v, "loại 2 giảm 1 → 0"), "{v:?}");
    // bù bằng một abort loại khác: số tổng không đổi nhưng VẪN bị từ chối (đếm theo loại)
    let c2 = Context::create();
    let swapped = module_with_traps(&c2, &[("trap.0", 1), ("trap.1", 3)]);
    let v = post(&swapped, &pre);
    assert!(has(&v, "loại 2 giảm 1 → 0"), "{v:?}");
    // chuyển abort sang hàm khác: bị từ chối (đếm theo hàm)
    let c3 = Context::create();
    let w = world(&c3, true, Some(ATT));
    let f = w.func("f");
    let g = w.func("g");
    trap_kind(&w, g, "trap.0", 1);
    trap_kind(&w, g, "trap.1", 2);
    for fv in [f, g] {
        w.b.position_at_end(fv.get_first_basic_block().expect("entry"));
        w.b.build_return(None).expect("ret");
    }
    add_instances(&w);
    let v = post(&w, &pre);
    assert!(
        has(&v, "f: số lời gọi gritrt_abort loại 1 giảm 1 → 0"),
        "{v:?}"
    );
}

/// GUARD-02 (R11b, GÓI 3 S2.a) — GIỚI HẠN THIẾT KẾ ĐÃ XÁC NHẬN bằng IR dựng tay: Guard-post đếm LỜI GỌI `gritrt_abort` theo (hàm, loại), KHÔNG xét khả năng
/// tới được. Nếu bộ tối ưu gập điều kiện kiểm thành hằng (`br i1 true`) mà để lại khối trap không còn ai nhảy tới, số lời gọi không đổi ⇒ Guard-post chấp nhận
/// dù kiểm tra đã vô hiệu. Với danh sách pass hiện hành (`mem2reg,sroa,early-cse`: không pass nào xoá cạnh tới trap một cách sai) và bằng chứng hành vi
/// dev≡release (`release_traps`, bẫy abort ba hồ sơ) đây KHÔNG đạt tới được từ `gritc`; test này KHOÁ hành vi hiện tại làm tài liệu sống. Nếu Guard được
/// siết (đòi mỗi trap còn cạnh tới) thì test này PHẢI được đổi sang chiều ngược lại, kèm FB.
#[test]
fn known_limitation_guard02_post_counts_abort_calls_not_reachable_ones() {
    // trước tối ưu: entry rẽ nhánh theo một điều kiện chưa biết; nhánh sai đi vào trap
    let c0 = Context::create();
    let w0 = world(&c0, true, Some(ATT));
    let f0 = w0.func("f");
    let cond_g = w0.m.add_global(c0.bool_type(), None, "static.cond");
    cond_g.set_initializer(&c0.bool_type().const_int(1, false));
    let ok0 = c0.append_basic_block(f0, "ok");
    trap_kind(&w0, f0, "trap.0", 1);
    let trap0 = f0.get_last_basic_block().expect("trap");
    w0.b.position_at_end(f0.get_first_basic_block().expect("entry"));
    let c =
        w0.b.build_load(c0.bool_type(), cond_g.as_pointer_value(), "c")
            .expect("load")
            .into_int_value();
    w0.b.build_conditional_branch(c, ok0, trap0).expect("br");
    w0.b.position_at_end(ok0);
    w0.b.build_return(None).expect("ret");
    add_instances(&w0);
    let pre = pre_facts(&w0.m);
    assert_eq!(post(&w0, &pre), Vec::<String>::new());
    // sau "tối ưu": điều kiện bị gập thành hằng true ⇒ trap KHÔNG còn tới được, nhưng vẫn còn trong hàm
    let c1 = Context::create();
    let w1 = world(&c1, true, Some(ATT));
    let f1 = w1.func("f");
    let ok1 = c1.append_basic_block(f1, "ok");
    trap_kind(&w1, f1, "trap.0", 1);
    let trap1 = f1.get_last_basic_block().expect("trap");
    w1.b.position_at_end(f1.get_first_basic_block().expect("entry"));
    w1.b.build_conditional_branch(c1.bool_type().const_int(1, false), ok1, trap1)
        .expect("br");
    w1.b.position_at_end(ok1);
    w1.b.build_return(None).expect("ret");
    add_instances(&w1);
    assert_eq!(
        post(&w1, &pre),
        Vec::<String>::new(),
        "GUARD-02: hành vi hiện tại — số lời gọi abort không đổi nên Guard-post chấp nhận dù trap không còn tới được"
    );
}

#[test]
fn post_rejects_fma_fp_attributes_and_contract_flags() {
    for intr in ["llvm.fma.f64", "llvm.fmuladd.f64"] {
        let c = Context::create();
        let w = module_with_traps(&c, &[("trap.0", 1)]);
        let pre = pre_facts(&w.m);
        assert_eq!(post(&w, &pre), Vec::<String>::new());
        let f64t = c.f64_type();
        let ty = f64t.fn_type(&[f64t.into(), f64t.into(), f64t.into()], false);
        let d = w.m.add_function(intr, ty, None);
        before_ret(&w, "f");
        let z = f64t.const_float(1.0);
        w.b.build_call(d, &[z.into(), z.into(), z.into()], "")
            .expect("call");
        let v = post(&w, &pre);
        assert!(has(&v, "hợp nhất nhân-cộng"), "{intr}: {v:?}");
    }
    // từng thuộc tính hàm FP không an toàn
    for key in [
        "unsafe-fp-math",
        "no-nans-fp-math",
        "no-infs-fp-math",
        "no-signed-zeros-fp-math",
        "approx-func-fp-math",
        "less-precise-fpmad",
    ] {
        let c = Context::create();
        let w = module_with_traps(&c, &[("trap.0", 1)]);
        let pre = pre_facts(&w.m);
        w.m.get_function("f").expect("f").add_attribute(
            AttributeLoc::Function,
            c.create_string_attribute(key, "true"),
        );
        let v = post(&w, &pre);
        assert!(has(&v, &format!("`{key}`")), "{key}: {v:?}");
    }
    // thuộc tính chuỗi vô hại (ví dụ target-cpu) KHÔNG bị từ chối
    let c = Context::create();
    let w = module_with_traps(&c, &[("trap.0", 1)]);
    let pre = pre_facts(&w.m);
    w.m.get_function("f").expect("f").add_attribute(
        AttributeLoc::Function,
        c.create_string_attribute("target-cpu", "generic"),
    );
    assert_eq!(post(&w, &pre), Vec::<String>::new());
}

#[test]
fn post_rejects_each_fast_math_flag_on_float_ops() {
    use gt_llvm::inkwell::values::FastMathFlags;
    for (flag, tok) in [
        (FastMathFlags::AllowContract, "contract"),
        (FastMathFlags::AllowReassoc, "reassoc"),
        (FastMathFlags::AllowReciprocal, "arcp"),
        (FastMathFlags::NoNaNs, "nnan"),
        (FastMathFlags::NoInfs, "ninf"),
        (FastMathFlags::NoSignedZeros, "nsz"),
        (FastMathFlags::ApproxFunc, "afn"),
    ] {
        let c = Context::create();
        let w = module_with_traps(&c, &[("trap.0", 1)]);
        let pre = pre_facts(&w.m);
        let f64t = c.f64_type();
        before_ret(&w, "f");
        let p = w.b.build_alloca(f64t, "p").expect("p");
        let l = w.b.build_load(f64t, p, "l").expect("l").into_float_value();
        let r = w.b.build_float_add(l, l, "r").expect("fadd");
        assert_eq!(
            post(&w, &pre),
            Vec::<String>::new(),
            "{tok}: fadd thường phải được chấp nhận"
        );
        r.as_instruction()
            .expect("inst")
            .set_fast_math_flags(flag)
            .expect("flags");
        let v = post(&w, &pre);
        assert!(
            has(&v, &format!("cờ sinh poison/UB `{tok}`")),
            "{tok}: {v:?}"
        );
    }
}

/// Dựng `W` từ IR dạng chữ (cho lệnh mà trình dựng của inkwell không có: `invoke` trên LLVM 20, `callbr`). Hàm `f` là instance duy nhất.
fn world_from_text<'a>(ctx: &'a Context, text: &str) -> W<'a> {
    use gt_llvm::inkwell::memory_buffer::MemoryBuffer;
    let m = ctx
        .create_module_from_ir(MemoryBuffer::create_from_memory_range_copy(
            text.as_bytes(),
            "t",
        ))
        .unwrap_or_else(|e| {
            panic!(
                "IR chữ không phân tích được: {e}
{text}"
            )
        });
    let node = ctx.metadata_node(&[ctx.metadata_string(ATT).into()]);
    m.add_global_metadata(ATTEST_KEY, &node).expect("metadata");
    let abort = m.get_function("gritrt_abort").expect("gritrt_abort");
    W {
        ctx,
        m,
        b: ctx.create_builder(),
        abort,
        names: std::cell::RefCell::new(vec!["f".to_string()]),
        probe: true,
    }
}

/// FAIL_OPEN_AUDIT G1 (luật 3c): `invoke` KHÔNG qua `callee_name` nên tránh luật "đích mọi lời gọi" (ở đây gọi một hàm ngoài chỉ khai báo) ⇒ phải bị CẤM thẳng.
#[test]
fn invoke_is_rejected_even_when_its_target_would_otherwise_be_flagged() {
    let ctx = Context::create();
    let w = world_from_text(
        &ctx,
        r#"
declare void @gritrt_abort(i32) noreturn
declare i32 @__gxx_personality_v0(...)
declare void @ngoai()
define void @f() personality ptr @__gxx_personality_v0 {
bb0:
  invoke void @ngoai() to label %ok unwind label %lp
ok:
  ret void
lp:
  %e = landingpad { ptr, i32 } cleanup
  resume { ptr, i32 } %e
}
"#,
    );
    let v = w.check();
    assert!(has(&v, "`invoke`/`callbr` bị cấm"), "{v:?}");
}

#[test]
fn callbr_is_rejected() {
    let ctx = Context::create();
    let w = world_from_text(
        &ctx,
        r#"
declare void @gritrt_abort(i32) noreturn
define void @f() {
bb0:
  callbr void asm sideeffect "", "!i"() to label %ok [label %other]
ok:
  ret void
other:
  ret void
}
"#,
    );
    let v = w.check();
    assert!(has(&v, "`invoke`/`callbr` bị cấm"), "{v:?}");
}

/// G1 (hướng ĐỘT BIẾN `&&` → `||`): địa chỉ của hàm runtime làm ĐỐI SỐ của chính lời gọi tới nó cũng là dùng ngoài vai trò đích.
#[test]
fn runtime_function_address_as_an_argument_of_its_own_call_is_rejected() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    let ptr = ctx.ptr_type(Default::default());
    let i64t = ctx.i64_type();
    let valid = w.m.add_function(
        "gritrt_utf8_valid",
        ctx.i32_type().fn_type(&[ptr.into(), i64t.into()], false),
        None,
    );
    w.b.build_call(
        valid,
        &[
            valid.as_global_value().as_pointer_value().into(),
            i64t.const_zero().into(),
        ],
        "r",
    )
    .expect("call");
    finish_ok(&w, f);
    let v = w.check();
    assert!(has(&v, "gritrt_utf8_valid"), "{v:?}");
}

/// Đối chứng: gọi TRỰC TIẾP hàm runtime trả số nguyên / void / con trỏ vẫn được chấp nhận (mọi loại người dùng của địa chỉ hàm).
#[test]
fn direct_calls_of_runtime_functions_returning_int_void_and_pointer_are_accepted() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    let ptr = ctx.ptr_type(Default::default());
    let i64t = ctx.i64_type();
    let valid = w.m.add_function(
        "gritrt_utf8_valid",
        ctx.i32_type().fn_type(&[ptr.into(), i64t.into()], false),
        None,
    );
    w.b.build_call(
        valid,
        &[ptr.const_null().into(), i64t.const_zero().into()],
        "r",
    )
    .expect("call");
    let report = w.m.add_function(
        "gritrt_report_int",
        ctx.void_type().fn_type(&[i64t.into()], false),
        None,
    );
    w.b.build_call(report, &[i64t.const_zero().into()], "")
        .expect("call");
    let alloc =
        w.m.add_function("gritrt_alloc", ptr.fn_type(&[i64t.into()], false), None);
    w.b.build_call(alloc, &[i64t.const_int(8, false).into()], "p")
        .expect("call");
    finish_ok(&w, f);
    assert_eq!(w.check(), Vec::<String>::new());
}

/// G1 (đột biến "chỉ xét lần dùng ĐẦU TIÊN"): địa chỉ hàm runtime vừa được gọi trực tiếp vừa bị lưu — dù thứ tự nào trong danh sách dùng, lần dùng sai phải bị bắt.
#[test]
fn a_bad_use_is_caught_wherever_it_sits_among_the_uses_of_a_runtime_address() {
    for store_first in [true, false] {
        let ctx = Context::create();
        let w = world(&ctx, true, Some(ATT));
        let f = w.func("f");
        let ptr = ctx.ptr_type(Default::default());
        let i64t = ctx.i64_type();
        let alloc =
            w.m.add_function("gritrt_alloc", ptr.fn_type(&[i64t.into()], false), None);
        let slot = w.b.build_alloca(ptr, "slot").expect("alloca");
        let call = |tag: &str| {
            w.b.build_call(alloc, &[i64t.const_int(8, false).into()], tag)
                .expect("call");
        };
        if store_first {
            w.b.build_store(slot, alloc.as_global_value().as_pointer_value())
                .expect("store");
            call("a");
            call("b");
        } else {
            call("a");
            call("b");
            w.b.build_store(slot, alloc.as_global_value().as_pointer_value())
                .expect("store");
        }
        finish_ok(&w, f);
        let v = w.check();
        assert!(has(&v, "gritrt_alloc"), "store_first={store_first}: {v:?}");
    }
}

/// FB-C27 (đọc mã đối kháng nhóm E, E-4/FAIL_OPEN_AUDIT guard:57): luật địa chỉ chỉ áp cho `gritrt_*`; một khai báo NGOÀI khác (vd `@system`) có địa chỉ được lưu rồi
/// gọi gián tiếp thì không bị luật "đích mọi lời gọi". Quy tắc đúng: địa chỉ của MỌI hàm chỉ khai báo (trừ `llvm.*`) chỉ được dùng làm đích gọi trực tiếp.
#[test]
fn external_declarations_may_only_be_called_directly_fb_c27() {
    let ctx = Context::create();
    let w = world(&ctx, true, Some(ATT));
    let f = w.func("f");
    let ptr = ctx.ptr_type(Default::default());
    let sys_ty = ctx.i32_type().fn_type(&[ptr.into()], false);
    let sys = w.m.add_function("system", sys_ty, None);
    let slot = w.b.build_alloca(ptr, "slot").expect("alloca");
    w.b.build_store(slot, sys.as_global_value().as_pointer_value())
        .expect("store");
    let fp =
        w.b.build_load(ptr, slot, "fp")
            .expect("load")
            .into_pointer_value();
    w.b.build_indirect_call(sys_ty, fp, &[ptr.const_null().into()], "")
        .expect("indirect");
    finish_ok(&w, f);
    let v = w.check();
    assert!(
        has(&v, "system"),
        "địa chỉ của khai báo ngoài bị dùng gián tiếp mà được CHẤP NHẬN: {v:?}"
    );
}

/// R11b (GUARD-01, 2026-11-17): danh sách trắng intrinsic LLVM phải ĐÓNG với MỌI họ có thể sinh poison/UB hoặc đổi ngữ nghĩa mà `verifier` vẫn chấp nhận:
/// `ctlz/cttz` với cờ `is_zero_poison`, `abs`, `bswap`, `ctpop`, `bitreverse`, `fabs`, `minnum`, `memset`, `expect`, `trap`, `ptrmask`, `objectsize`, `is.constant`,
/// `umul.fix`, `smul.fix.sat`, `sdiv.fix`. Mỗi họ ở một module riêng; Guard phải báo "LLVM intrinsic ngoài danh sách cho phép" (HOẶC luật chuyên biệt như `assume`).
#[test]
fn every_unlisted_llvm_intrinsic_family_is_rejected() {
    let cases: [(&str, &str, &str); 15] = [
        (
            "llvm.ctlz.i32",
            "i32 (i32, i1)",
            "i32 @llvm.ctlz.i32(i32 0, i1 true)",
        ),
        (
            "llvm.cttz.i32",
            "i32 (i32, i1)",
            "i32 @llvm.cttz.i32(i32 0, i1 true)",
        ),
        (
            "llvm.abs.i32",
            "i32 (i32, i1)",
            "i32 @llvm.abs.i32(i32 -2147483648, i1 true)",
        ),
        ("llvm.bswap.i32", "i32 (i32)", "i32 @llvm.bswap.i32(i32 1)"),
        ("llvm.ctpop.i32", "i32 (i32)", "i32 @llvm.ctpop.i32(i32 1)"),
        (
            "llvm.bitreverse.i32",
            "i32 (i32)",
            "i32 @llvm.bitreverse.i32(i32 1)",
        ),
        (
            "llvm.fabs.f64",
            "double (double)",
            "double @llvm.fabs.f64(double 1.0)",
        ),
        (
            "llvm.minnum.f64",
            "double (double, double)",
            "double @llvm.minnum.f64(double 1.0, double 2.0)",
        ),
        (
            "llvm.memset.p0.i64",
            "void (ptr, i8, i64, i1)",
            "void @llvm.memset.p0.i64(ptr null, i8 0, i64 0, i1 false)",
        ),
        (
            "llvm.expect.i32",
            "i32 (i32, i32)",
            "i32 @llvm.expect.i32(i32 1, i32 1)",
        ),
        ("llvm.trap", "void ()", "void @llvm.trap()"),
        (
            "llvm.ptrmask.p0.i64",
            "ptr (ptr, i64)",
            "ptr @llvm.ptrmask.p0.i64(ptr null, i64 -1)",
        ),
        (
            "llvm.is.constant.i32",
            "i1 (i32)",
            "i1 @llvm.is.constant.i32(i32 1)",
        ),
        (
            "llvm.umul.fix.i32",
            "i32 (i32, i32, i32)",
            "i32 @llvm.umul.fix.i32(i32 1, i32 1, i32 0)",
        ),
        (
            "llvm.smul.fix.sat.i32",
            "i32 (i32, i32, i32)",
            "i32 @llvm.smul.fix.sat.i32(i32 1, i32 1, i32 0)",
        ),
    ];
    for (name, sig, call) in cases {
        let ctx = Context::create();
        let (ret, args) = sig.split_once(" (").expect("chữ ký");
        let text = format!(
            "declare void @gritrt_abort(i32) noreturn\ndeclare {ret} @{name}({})\ndefine void @f() {{\nbb0:\n  %r = call {call}\n  ret void\n}}\n",
            args.trim_end_matches(')')
        );
        let text = if ret == "void" {
            text.replace("%r = call", "call")
        } else {
            text
        };
        let w = world_from_text(&ctx, &text);
        let v = w.check();
        assert!(
            has(&v, "LLVM intrinsic ngoài danh sách cho phép"),
            "{name}: {v:?}\n{text}"
        );
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// V3-22 (kiểm toán Gemini V3, 2026-12-01): Guard vừa THIẾU chặn (`call asm`, `module asm`, biến toàn cục `llvm.*`, alias/ifunc,
// `inttoptr` trước tối ưu, thuộc tính `denormal-fp-math`/`fp-contract`, thuộc tính chuỗi trước tối ưu) vừa BÁO GIẢ (khớp từ khoá cờ
// trong TÊN symbol: `■ fast`), và `.into_metadata_value()` panic trên metadata không phải chuỗi. FB-V3-22.

const HDR: &str = "declare void @gritrt_abort(i32) noreturn\n";

fn text_check(ir: &str) -> Vec<String> {
    let ctx = Context::create();
    let w = world_from_text(&ctx, &format!("{HDR}{ir}"));
    w.check()
}

fn text_post(ir: &str) -> Vec<String> {
    let ctx = Context::create();
    let w = world_from_text(&ctx, &format!("{HDR}{ir}"));
    add_instances(&w);
    let pre = pre_facts(&w.m);
    post(&w, &pre)
}

/// Như [`text_check`] nhưng KHÔNG tự thêm `probe-stack` (kiểm IR nguyên văn: các test G10).
fn raw_check(ir: &str) -> Vec<String> {
    let ctx = Context::create();
    let mut w = world_from_text(&ctx, &format!("{HDR}{ir}"));
    w.probe = false;
    w.check()
}

/// Như [`text_post`] nhưng KHÔNG tự thêm `probe-stack`.
fn raw_post(ir: &str) -> Vec<String> {
    let ctx = Context::create();
    let mut w = world_from_text(&ctx, &format!("{HDR}{ir}"));
    w.probe = false;
    add_instances(&w);
    let pre = pre_facts(&w.m);
    post(&w, &pre)
}

/// `call asm` không có hàm đích (`callee_name` = None) nên lọt luật "đích mọi lời gọi": phải bị cấm ở cả Guard trước và sau tối ưu.
#[test]
fn inline_asm_call_is_rejected_v3_22() {
    let ir =
        "define void @f() {\nbb0:\n  call void asm sideeffect \"nop\", \"\"()\n  ret void\n}\n";
    for v in [text_check(ir), text_post(ir)] {
        assert!(has(&v, "inline asm"), "{v:?}");
    }
}

/// Đối chứng: gọi GIÁN TIẾP qua con trỏ hàm (tham số hoặc giá trị nạp) — dạng codegen phát cho giá trị hàm của Grit — vẫn được chấp nhận.
#[test]
fn indirect_calls_through_values_are_still_accepted_v3_22() {
    let ir = "define void @f(ptr %p) {\nbb0:\n  call void %p()\n  %s = alloca ptr\n  store ptr %p, ptr %s\n  %q = load ptr, ptr %s\n  call void %q()\n  ret void\n}\n";
    assert_eq!(text_check(ir), Vec::<String>::new());
    assert_eq!(text_post(ir), Vec::<String>::new());
}

#[test]
fn module_level_inline_asm_is_rejected_v3_22() {
    let ir = "module asm \".globl gt_x\"\ndefine void @f() {\nbb0:\n  ret void\n}\n";
    for v in [text_check(ir), text_post(ir)] {
        assert!(has(&v, "module asm"), "{v:?}");
    }
}

/// `@llvm.global_ctors`/`dtors` chạy mã TRƯỚC/SAU `main` (ngoài `gt_entry`); `llvm.used`/`llvm.compiler.used` giữ symbol sống: mọi biến toàn cục `llvm.*` bị cấm.
#[test]
fn llvm_special_globals_are_rejected_v3_22() {
    let ctor = "[1 x { i32, ptr, ptr }] [{ i32, ptr, ptr } { i32 65535, ptr @f, ptr null }]";
    for (name, def) in [
        ("llvm.global_ctors", format!("appending global {ctor}")),
        ("llvm.global_dtors", format!("appending global {ctor}")),
        (
            "llvm.used",
            "appending global [1 x ptr] [ptr @f], section \"llvm.metadata\"".to_string(),
        ),
        (
            "llvm.compiler.used",
            "appending global [1 x ptr] [ptr @f], section \"llvm.metadata\"".to_string(),
        ),
    ] {
        let ir = format!("@{name} = {def}\ndefine void @f() {{\nbb0:\n  ret void\n}}\n");
        for v in [text_check(&ir), text_post(&ir)] {
            assert!(has(&v, &format!("`{name}`")), "{name}: {v:?}");
        }
    }
}

/// alias/ifunc: codegen không phát; ifunc chạy hàm phân giải lúc NẠP chương trình (trước `main`).
#[test]
fn aliases_and_ifuncs_are_rejected_v3_22() {
    let alias = "@a = alias void (), ptr @f\ndefine void @f() {\nbb0:\n  ret void\n}\n";
    let ifunc = "@i = ifunc void (), ptr @f\ndefine ptr @f() {\nbb0:\n  ret ptr null\n}\n";
    for ir in [alias, ifunc] {
        for v in [text_check(ir), text_post(ir)] {
            assert!(has(&v, "alias/ifunc"), "{ir}: {v:?}");
        }
    }
    // đối chứng: biến toàn cục thường (kể cả tên chứa `alias`/`ifunc`) được chấp nhận
    let ok = "@\"static.g\" = internal global i64 1\n@\"static.m::alias\" = global i64 0\n@\"static.ifunc\" = constant i64 2\ndefine void @f() {\nbb0:\n  ret void\n}\n";
    assert_eq!(text_check(ok), Vec::<String>::new());
    assert_eq!(text_post(ok), Vec::<String>::new());
}

/// `inttoptr` (tạo con trỏ không nguồn gốc): codegen KHÔNG BAO GIỜ phát ⇒ cấm ở Guard TRƯỚC tối ưu (lệnh, biểu thức hằng trong toán hạng,
/// bộ khởi tạo biến toàn cục). SAU tối ưu được phép: SROA của LLVM 20 tự sinh `inttoptr` khi tách payload enum (đo: 4/115 chương trình
/// `tests/pass` có `main` ở `release-o2`); bộ tối ưu đã nằm trong TCB (ADR-036).
#[test]
fn inttoptr_is_rejected_before_optimisation_only_v3_22() {
    let inst = "define void @f() {\nbb0:\n  %p = inttoptr i64 8 to ptr\n  store i8 0, ptr %p\n  ret void\n}\n";
    let cexpr =
        "define void @f() {\nbb0:\n  store i8 0, ptr inttoptr (i64 8 to ptr)\n  ret void\n}\n";
    let glob = "@g = global ptr inttoptr (i64 8 to ptr)\ndefine void @f() {\nbb0:\n  ret void\n}\n";
    // V4-38e (G12): bộ khởi tạo global chứa `inttoptr` bị cấm Ở CẢ HAI giai đoạn (global không thuộc họ cho phép và không phải dữ liệu số nguyên thuần)
    let v = text_check(glob);
    assert!(has(&v, "`inttoptr`") && has(&v, "G12"), "{glob}: {v:?}");
    assert!(has(&text_post(glob), "G12"), "{glob}");
    for ir in [inst, cexpr] {
        let v = text_check(ir);
        assert!(has(&v, "`inttoptr`"), "{ir}: {v:?}");
        assert_eq!(text_post(ir), Vec::<String>::new(), "{ir}");
    }
    // đối chứng (giết đột biến "không bỏ chuỗi" của `strip_names`): từ khoá chỉ nằm trong CHUỖI (`c"…"`) hay TÊN không phải lệnh.
    // (L17-D3 G14: trước đây chuỗi đặt ở `section "…"`; `section` nay bị cấm ⇒ chuyển sang bộ khởi tạo chuỗi `str.*`.)
    let quoted = "@str.q = constant [13 x i8] c\"inttoptr fast\"\n@\"static.inttoptr\" = global i64 1\ndefine void @f() {\nbb0:\n  ret void\n}\n";
    assert_eq!(text_check(quoted), Vec::<String>::new());
}

/// Thuộc tính hàm số thực không an toàn: thêm `denormal-fp-math`, `denormal-fp-math-f32`, `fp-contract`; áp ở CẢ Guard trước tối ưu.
#[test]
fn unsafe_fp_function_attributes_are_rejected_before_and_after_optimisation_v3_22() {
    for key in [
        "unsafe-fp-math",
        "no-nans-fp-math",
        "no-infs-fp-math",
        "no-signed-zeros-fp-math",
        "approx-func-fp-math",
        "less-precise-fpmad",
        "denormal-fp-math",
        "denormal-fp-math-f32",
        "fp-contract",
    ] {
        let val = if key.starts_with("denormal") {
            "preserve-sign,preserve-sign"
        } else if key == "fp-contract" {
            "fast"
        } else {
            "true"
        };
        let ir = format!(
            "define void @f() #0 {{\nbb0:\n  ret void\n}}\nattributes #0 = {{ \"{key}\"=\"{val}\" }}\n"
        );
        for v in [text_check(&ir), text_post(&ir)] {
            assert!(
                has(&v, &format!("thuộc tính hàm số thực không an toàn `{key}`")),
                "{key}: {v:?}"
            );
        }
    }
}

/// Trước tối ưu: codegen không phát thuộc tính hàm dạng chuỗi nào ⇒ danh sách cho phép RỖNG (thuộc tính lạ = từ chối). Sau tối ưu vẫn
/// chấp nhận thuộc tính chuỗi vô hại (xem `post_rejects_fma_fp_attributes_and_contract_flags`).
#[test]
fn string_function_attributes_are_rejected_before_optimisation_v3_22() {
    let ir = "define void @f() #0 {\nbb0:\n  ret void\n}\nattributes #0 = { \"target-cpu\"=\"generic\" }\n";
    let v = text_check(ir);
    assert!(has(&v, "thuộc tính hàm dạng chuỗi `target-cpu`"), "{v:?}");
    assert_eq!(text_post(ir), Vec::<String>::new());
}

/// `.into_metadata_value()` panic khi toán hạng metadata không phải chuỗi (`!{i32 1}`): Guard phải TỪ CHỐI (E1101), không sập.
#[test]
fn non_string_metadata_operands_are_rejected_without_panicking_v3_22() {
    let obl = "define void @f() {\nbb0:\n  %a = alloca i32\n  %x = load atomic i32, ptr %a seq_cst, align 4, !gt.obl !0\n  ret void\n}\n!0 = !{i32 1}\n";
    let v = text_check(obl);
    assert!(has(&v, "thiếu metadata !gt.obl"), "{v:?}");
    let attest = "!gt.attest = !{!0}\n!0 = !{i32 7}\ndefine void @f() {\nbb0:\n  ret void\n}\n";
    let v = text_check(attest);
    assert!(has(&v, "attestation lệch"), "{v:?}");
    let inst = "!gt.instances = !{!0}\n!0 = !{i32 3}\ndefine void @f() {\nbb0:\n  ret void\n}\n";
    let v = text_check(inst);
    assert!(has(&v, "!gt.instances lệch"), "{v:?}");
}

/// Báo giả cg06: tên symbol/biến/khối/kiểu trùng từ khoá cờ (`fast`, `nsw`, `exact`, `contract`, `samesign`, `nuw`, `disjoint`, `nneg`)
/// KHÔNG phải cờ. Trước sửa: "cờ sinh poison/UB `fast`" trên `store ... ptr @"static.m::fast"`.
#[test]
fn flag_keywords_inside_names_are_not_flags_v3_22() {
    let ir = "%\"contract\" = type { i64 }\n@\"static.m::fast\" = global i64 1\n@nsw = global i64 0\n\
              define void @f() {\nexact:\n  %fast = load i64, ptr @\"static.m::fast\"\n  %samesign = load i64, ptr @nsw\n  \
              %nuw = add i64 %fast, %samesign\n  store i64 %nuw, ptr @\"static.m::fast\"\n  %disjoint = alloca %\"contract\"\n  \
              br label %nneg\nnneg:\n  ret void\n}\n";
    assert_eq!(text_check(ir), Vec::<String>::new());
    assert_eq!(text_post(ir), Vec::<String>::new());
}

/// Cờ đọc QUA API LLVM (không qua chữ) — thông điệp "cờ sinh poison/UB `X` trong"; cờ LLVM-C 20 chưa có API (`samesign`, `uitofp nneg`)
/// do lưới quét chữ đã bỏ tên bắt, thông điệp "(quét chữ)".
#[test]
fn poison_flags_are_read_through_the_api_v3_22() {
    let head = "define void @f(i32 %x, double %d, i8 %b) {\nbb0:\n";
    for (inst, tok) in [
        ("%r = add nsw i32 %x, %x", "nsw"),
        ("%r = sub nuw i32 %x, %x", "nuw"),
        ("%r = shl nsw i32 %x, 1", "nsw"),
        ("%r = trunc nuw i32 %x to i8", "nuw"),
        ("%r = sdiv exact i32 %x, 2", "exact"),
        ("%r = lshr exact i32 %x, 1", "exact"),
        ("%r = zext nneg i8 %b to i32", "nneg"),
        ("%r = or disjoint i32 %x, 1", "disjoint"),
        ("%r = fadd nnan double %d, %d", "nnan"),
        ("%r = fmul ninf double %d, %d", "ninf"),
        ("%r = fsub nsz double %d, %d", "nsz"),
        ("%r = fdiv arcp double %d, %d", "arcp"),
        ("%r = fadd contract double %d, %d", "contract"),
        ("%r = fadd reassoc double %d, %d", "reassoc"),
        ("%r = fadd afn double %d, %d", "afn"),
        ("%r = fcmp nnan olt double %d, %d", "nnan"),
    ] {
        let ir = format!("{head}  {inst}\n  ret void\n}}\n");
        for v in [text_check(&ir), text_post(&ir)] {
            assert!(
                has(&v, &format!("cờ sinh poison/UB `{tok}` trong")),
                "{inst}: {v:?}"
            );
        }
    }
    for (inst, tok) in [
        ("%r = icmp samesign ult i32 %x, 7", "samesign"),
        ("%r = uitofp nneg i32 %x to double", "nneg"),
    ] {
        let ir = format!("{head}  {inst}\n  ret void\n}}\n");
        for v in [text_check(&ir), text_post(&ir)] {
            assert!(
                has(&v, &format!("cờ sinh poison/UB `{tok}` (quét chữ)")),
                "{inst}: {v:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// V4-38b (stack clash, ADR §23.2): luật G10 — mọi hàm CÓ THÂN phải mang `"probe-stack"="inline-asm"` (trước VÀ sau tối ưu); cấm tắt/nới probe
// (`no-stack-arg-probe`, `stack-probe-size`); G7 chỉ cho phép ĐÚNG cặp `probe-stack=inline-asm`. Hàm chỉ khai báo không bị đòi.
// Thông điệp vi phạm mang tiền tố `G10` để test bám đúng luật (không bám G7).

/// IR một hàm `@f` có thân với đúng chuỗi thuộc tính `attrs` (rỗng = không nhóm thuộc tính).
fn probe_fn(attrs: &str) -> String {
    if attrs.is_empty() {
        "define void @f() {\nbb0:\n  ret void\n}\n".to_string()
    } else {
        format!("define void @f() #0 {{\nbb0:\n  ret void\n}}\nattributes #0 = {{ {attrs} }}\n")
    }
}

/// Đúng: `probe-stack=inline-asm` ⇒ chấp nhận ở CẢ HAI giai đoạn (trước sửa: G7 từ chối ⇒ ĐỎ).
#[test]
fn function_with_inline_probe_is_accepted_v4_38b() {
    let ir = probe_fn("\"probe-stack\"=\"inline-asm\"");
    assert_eq!(raw_check(&ir), Vec::<String>::new());
    assert_eq!(raw_post(&ir), Vec::<String>::new());
}

/// Thiếu `probe-stack` trên hàm có thân ⇒ từ chối trước VÀ sau tối ưu (trước sửa: chấp nhận ⇒ ĐỎ).
#[test]
fn function_without_probe_stack_is_rejected_before_and_after_optimisation_v4_38b() {
    let ir = probe_fn("");
    for (when, v) in [("trước", raw_check(&ir)), ("sau", raw_post(&ir))] {
        assert!(has(&v, "G10"), "{when} tối ưu: {v:?}");
    }
    // hàm có thuộc tính khác nhưng không có probe-stack: vẫn thiếu
    let ir = probe_fn("nounwind");
    for (when, v) in [("trước", raw_check(&ir)), ("sau", raw_post(&ir))] {
        assert!(has(&v, "G10"), "{when} tối ưu (nounwind): {v:?}");
    }
}

/// Giá trị khác `inline-asm` (tên hàm probe = lời gọi ở mức máy mà Guard không thấy) ⇒ từ chối trước VÀ sau tối ưu.
#[test]
fn probe_stack_with_any_other_value_is_rejected_v4_38b() {
    for val in ["__probestack", "inline-asm ", "", "Inline-Asm"] {
        let ir = probe_fn(&format!("\"probe-stack\"=\"{val}\""));
        for (when, v) in [("trước", raw_check(&ir)), ("sau", raw_post(&ir))] {
            assert!(has(&v, "G10"), "{when} tối ưu, giá trị `{val}`: {v:?}");
        }
    }
}

/// Tắt/nới probe ngay cả khi `probe-stack=inline-asm` còn đó ⇒ từ chối trước VÀ sau tối ưu.
#[test]
fn disabling_or_loosening_the_probe_is_rejected_v4_38b() {
    for extra in [
        "\"no-stack-arg-probe\"",
        "\"no-stack-arg-probe\"=\"true\"",
        "\"stack-probe-size\"=\"1048576\"",
        "\"stack-probe-size\"=\"4096\"",
    ] {
        let ir = probe_fn(&format!("\"probe-stack\"=\"inline-asm\" {extra}"));
        for (when, v) in [("trước", raw_check(&ir)), ("sau", raw_post(&ir))] {
            assert!(has(&v, "G10"), "{when} tối ưu, {extra}: {v:?}");
        }
    }
}

/// G7 vẫn cấm MỌI khoá chuỗi khác trước tối ưu (danh sách cho phép chỉ gồm đúng cặp probe-stack); sau tối ưu thuộc tính vô hại vẫn được.
#[test]
fn other_string_attributes_are_still_rejected_before_optimisation_v4_38b() {
    let ir = probe_fn("\"probe-stack\"=\"inline-asm\" \"foo\"=\"bar\"");
    let v = raw_check(&ir);
    assert!(has(&v, "thuộc tính hàm dạng chuỗi `foo`"), "{v:?}");
    assert!(
        !has(&v, "`probe-stack`"),
        "cặp probe-stack bị G7 báo: {v:?}"
    );
    assert_eq!(raw_post(&ir), Vec::<String>::new());
}

/// Hàm CHỈ KHAI BÁO (runtime/intrinsic; thân do rustc dựng) không bị đòi probe-stack.
#[test]
fn declarations_are_not_required_to_carry_probe_stack_v4_38b() {
    let ir = format!(
        "declare void @ngoai()\n{}",
        probe_fn("\"probe-stack\"=\"inline-asm\"")
    );
    for v in [raw_check(&ir), raw_post(&ir)] {
        assert!(!has(&v, "G10"), "{v:?}");
    }
}

/// Khoá GIẢ (`probe-stack-x`, `probe-stack-size`…) KHÔNG được tính là `probe-stack`: hàm chỉ mang khoá giả vẫn THIẾU probe ở cả hai giai đoạn
/// (giết đột biến "khớp theo tiền tố": G10 bị thoả nhầm và G7 không báo khoá lạ).
#[test]
fn lookalike_probe_stack_key_is_rejected_v4_38b() {
    for key in ["probe-stack-x", "probe-stack-size", "xprobe-stack"] {
        let ir = probe_fn(&format!("\"{key}\"=\"inline-asm\""));
        for (when, v) in [("trước", raw_check(&ir)), ("sau", raw_post(&ir))] {
            assert!(
                has(&v, "G10") && has(&v, "thiếu"),
                "{when} tối ưu, khoá `{key}`: {v:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// V4-38c (ADR §23.5(2), §23.6(5)): luật G11 — danh sách cho phép intrinsic thêm ĐÚNG `llvm.memmove.p0.p0.i64` (trước VÀ sau tối ưu). Codegen chỉ phát nó cho
// sao chép aggregate > 1 024 ô (chọn `memmove` thay `memcpy` để không cần chứng minh nguồn/đích rời nhau). Mọi họ/độ rộng khác vẫn bị từ chối.

fn memmove_ir(decl: &str, call: &str) -> String {
    format!(
        "declare void @{decl}\ndefine void @f(ptr %a, ptr %b) {{\nbb0:\n  call void @{call}\n  ret void\n}}\n"
    )
}

/// `llvm.memmove.p0.p0.i64` ⇒ chấp nhận ở CẢ HAI giai đoạn (trước sửa: "LLVM intrinsic ngoài danh sách cho phép" ⇒ ĐỎ).
#[test]
fn memmove_p0_p0_i64_is_accepted_before_and_after_optimisation_v4_38c() {
    let ir = memmove_ir(
        "llvm.memmove.p0.p0.i64(ptr, ptr, i64, i1)",
        "llvm.memmove.p0.p0.i64(ptr %a, ptr %b, i64 4096, i1 false)",
    );
    assert_eq!(text_check(&ir), Vec::<String>::new());
    assert_eq!(text_post(&ir), Vec::<String>::new());
}

/// Biến thể khác của họ `memmove`/`memcpy`/`memset` KHÔNG được thêm ké: `i32`, địa chỉ khác `p0`, `memcpy.inline`, `memset`, `memcpy` độ rộng khác (cả hai giai đoạn).
#[test]
fn other_mem_intrinsic_variants_stay_rejected_v4_38c() {
    let cases: [(&str, &str); 4] = [
        (
            "llvm.memmove.p0.p0.i32(ptr, ptr, i32, i1)",
            "llvm.memmove.p0.p0.i32(ptr %a, ptr %b, i32 8, i1 false)",
        ),
        (
            "llvm.memmove.p1.p0.i64(ptr addrspace(1), ptr, i64, i1)",
            "llvm.memmove.p1.p0.i64(ptr addrspace(1) null, ptr %b, i64 8, i1 false)",
        ),
        (
            "llvm.memcpy.inline.p0.p0.i64(ptr, ptr, i64, i1)",
            "llvm.memcpy.inline.p0.p0.i64(ptr %a, ptr %b, i64 8, i1 false)",
        ),
        (
            "llvm.memcpy.p0.p0.i32(ptr, ptr, i32, i1)",
            "llvm.memcpy.p0.p0.i32(ptr %a, ptr %b, i32 8, i1 false)",
        ),
    ];
    for (decl, call) in cases {
        let ir = memmove_ir(decl, call);
        for (when, v) in [("trước", text_check(&ir)), ("sau", text_post(&ir))] {
            assert!(
                has(&v, "LLVM intrinsic ngoài danh sách cho phép"),
                "{when} tối ưu, {decl}: {v:?}"
            );
        }
    }
}

// ---- V4-38e (G12): bộ khởi tạo global ----

const F_DEF: &str = "define void @f() {\nbb0:\n  ret void\n}\n";

/// Mỗi mục chấp nhận ở CẢ HAI giai đoạn (dữ liệu thuần; chuỗi `str.*`; `gt.attestation`; global khác chỉ khởi tạo bằng 0).
#[test]
fn g12_accepts_pure_integer_data_and_zero_initialisers_v4_38e() {
    for g in [
        "@static.a = global [4 x i8] c\"\\01\\02\\03\\04\"",
        "@static.b = global [3 x i32] [i32 1, i32 -2, i32 3]",
        "@static.c = global [2 x i128] [i128 -1, i128 170141183460469231731687303715884105727]",
        "@static.d = global [2 x i1] [i1 true, i1 false]",
        "@static.e = global i64 -9223372036854775808",
        "@static.z = global [4 x i8] zeroinitializer",
        "@str.0 = constant [3 x i8] c\"abc\"",
        "@gt.attestation = constant [3 x i8] c\"att\"",
        "@other.x = global i32 0",
    ] {
        let ir = format!("{g}\n{F_DEF}");
        assert_eq!(text_check(&ir), Vec::<String>::new(), "trước tối ưu: {g}");
        assert_eq!(text_post(&ir), Vec::<String>::new(), "sau tối ưu: {g}");
    }
}

/// Mỗi mục bị từ chối ở CẢ HAI giai đoạn bằng luật G12: con trỏ/hàm/biểu thức hằng/`undef`/`poison`/tên lạ khác 0/struct.
#[test]
fn g12_rejects_non_data_initialisers_v4_38e() {
    for g in [
        "@static.a = global ptr @f",
        "@static.b = global i64 ptrtoint (ptr @f to i64)",
        "@static.c = global [1 x i64] [i64 ptrtoint (ptr @f to i64)]",
        "@static.d = global [1 x ptr] [ptr @f]",
        "@static.e = global [4 x i8] undef",
        "@static.f = global i32 undef",
        "@static.g = global i32 poison",
        "@static.h = global [2 x i32] [i32 1, i32 undef]",
        "@static.i = global { i32 } { i32 1 }",
        "@static.j = global i64 sub (i64 ptrtoint (ptr @f to i64), i64 1)",
        "@gt.rogue = global i32 7",
        "@rogue2 = global [2 x i8] c\"ab\"",
        "@gt.attestation = global ptr @f",
    ] {
        let ir = format!("{g}\n{F_DEF}");
        let (pre, post) = (text_check(&ir), text_post(&ir));
        assert!(has(&pre, "G12"), "trước tối ưu, {g}: {pre:?}");
        assert!(has(&post, "G12"), "sau tối ưu, {g}: {post:?}");
    }
}

/// `str.*`/`gt.attestation` có bộ khởi tạo khác 0 PHẢI là `constant` (G12); `llvm.*` chỉ do G3 báo (G12 không báo trùng).
#[test]
fn g12_requires_constant_for_string_families_and_leaves_llvm_globals_to_g3_v4_38e() {
    for g in [
        "@str.0 = global [3 x i8] c\"abc\"",
        "@gt.attestation = global [3 x i8] c\"att\"",
    ] {
        let ir = format!("{g}\n{F_DEF}");
        let (pre, post) = (text_check(&ir), text_post(&ir));
        assert!(
            has(&pre, "G12") && has(&post, "G12"),
            "{g}: {pre:?} / {post:?}"
        );
    }
    let ir = format!("@llvm.used = appending global [1 x ptr] [ptr @f]\n{F_DEF}");
    let (pre, post) = (text_check(&ir), text_post(&ir));
    assert!(
        has(&pre, "biến toàn cục đặc biệt") && !has(&pre, "G12"),
        "{pre:?}"
    );
    assert!(
        has(&post, "biến toàn cục đặc biệt") && !has(&post, "G12"),
        "{post:?}"
    );
}

/// V4-38e4: chuỗi `glir.g.*` của đường GLIR→LLVM (`private constant`, dữ liệu nguyên) được chấp nhận ở CẢ HAI giai đoạn.
#[test]
fn g12_accepts_glir_string_family_with_integer_data_v4_38e4() {
    for g in [
        "@glir.g.s.x = private constant [3 x i8] c\"abc\", align 1",
        "@glir.g.s.af63dc4c8601ec8c = private constant [2 x i8] c\"\\00\\01\", align 1",
        "@glir.g.s.n = private constant [2 x i32] [i32 1, i32 2]",
    ] {
        let ir = format!("{g}\n{F_DEF}");
        assert_eq!(text_check(&ir), Vec::<String>::new(), "trước tối ưu: {g}");
        assert_eq!(text_post(&ir), Vec::<String>::new(), "sau tối ưu: {g}");
    }
}

/// V4-38e4: cùng họ `glir.g.*` nhưng không phải `constant` hoặc bộ khởi tạo không là dữ liệu nguyên thuần ⇒ vẫn G12 (không nới điều kiện).
#[test]
fn g12_still_rejects_glir_family_with_pointers_or_non_constant_v4_38e4() {
    for g in [
        "@glir.g.s.a = private constant ptr @f",
        "@glir.g.s.b = private constant i64 ptrtoint (ptr @f to i64)",
        "@glir.g.s.c = private constant [1 x ptr] [ptr @f]",
        "@glir.g.s.d = private constant [4 x i8] undef",
        "@glir.g.s.e = private constant i32 poison",
        "@glir.g.s.f = private constant { i32 } { i32 1 }",
        "@glir.g.s.g = private global [3 x i8] c\"abc\"",
        "@glir.s.h = private global [3 x i8] c\"abc\"",
        "@glir.s.i = private constant [3 x i8] c\"abc\"",
        "@glir.x.j = private constant [3 x i8] c\"abc\"",
    ] {
        let ir = format!("{g}\n{F_DEF}");
        let (pre, post) = (text_check(&ir), text_post(&ir));
        assert!(has(&pre, "G12"), "trước tối ưu, {g}: {pre:?}");
        assert!(has(&post, "G12"), "sau tối ưu, {g}: {post:?}");
    }
}

// ---- V4-38d (G13): thuộc tính tham số/trả về ----

/// G13 chấp nhận: hàm KHÔNG có thuộc tính tham số/trả về (kể cả tham số `ptr` trần — quy ước gián tiếp D2) và khai báo `llvm.*` do LLVM tự gắn thuộc tính.
#[test]
fn g13_accepts_bare_params_and_llvm_intrinsic_declarations_v4_38d() {
    for ir in [
        "define void @f(ptr %p, i64 %n) {\nbb0:\n  ret void\n}\n",
        "define void @f(ptr %ret, ptr %a, i64 %n) {\nbb0:\n  call void @llvm.memmove.p0.p0.i64(ptr align 1 %ret, ptr align 1 %a, i64 8, i1 false)\n  ret void\n}\ndeclare void @llvm.memmove.p0.p0.i64(ptr nocapture writeonly, ptr nocapture readonly, i64, i1 immarg)\n",
        "declare void @llvm.memcpy.p0.p0.i64(ptr noalias nocapture writeonly, ptr noalias nocapture readonly, i64, i1 immarg)\ndefine void @f() {\nbb0:\n  ret void\n}\n",
        "define i32 @f() {\nbb0:\n  ret i32 0\n}\n",
    ] {
        assert_eq!(text_check(ir), Vec::<String>::new(), "trước tối ưu: {ir}");
        assert_eq!(text_post(ir), Vec::<String>::new(), "sau tối ưu: {ir}");
    }
}

/// G13 từ chối TRƯỚC tối ưu mọi thuộc tính ở tham số/trả về của hàm không-`llvm.*`; SAU tối ưu KHÔNG kiểm (LLVM tự suy đúng).
#[test]
fn g13_rejects_param_and_return_attributes_before_optimisation_only_v4_38d() {
    for (what, ir) in [
        (
            "noalias",
            "define void @f(ptr noalias %p) {\nbb0:\n  ret void\n}\n",
        ),
        (
            "sret",
            "define void @f(ptr sret(i64) %p) {\nbb0:\n  ret void\n}\n",
        ),
        (
            "byval",
            "define void @f(ptr byval(i64) %p) {\nbb0:\n  ret void\n}\n",
        ),
        (
            "nocapture",
            "define void @f(ptr nocapture %p) {\nbb0:\n  ret void\n}\n",
        ),
        (
            "readonly",
            "define void @f(ptr readonly %p) {\nbb0:\n  ret void\n}\n",
        ),
        (
            "nonnull",
            "define void @f(ptr nonnull %p) {\nbb0:\n  ret void\n}\n",
        ),
        (
            "dereferenceable",
            "define void @f(ptr dereferenceable(8) %p) {\nbb0:\n  ret void\n}\n",
        ),
        (
            "align",
            "define void @f(ptr align 8 %p) {\nbb0:\n  ret void\n}\n",
        ),
        (
            "noundef-param",
            "define void @f(i32 noundef %x) {\nbb0:\n  ret void\n}\n",
        ),
        (
            "param-2nd",
            "define void @f(ptr %a, ptr noalias %b) {\nbb0:\n  ret void\n}\n",
        ),
        (
            "noundef-ret",
            "define noundef i32 @f() {\nbb0:\n  ret i32 0\n}\n",
        ),
        (
            "nonnull-ret",
            "define nonnull ptr @f(ptr %p) {\nbb0:\n  ret ptr %p\n}\n",
        ),
        (
            "zeroext-ret",
            "define zeroext i8 @f() {\nbb0:\n  ret i8 0\n}\n",
        ),
        (
            "range-ret",
            "define range(i32 0, 5) i32 @f() {\nbb0:\n  ret i32 0\n}\n",
        ),
    ] {
        let (pre, post) = (text_check(ir), text_post(ir));
        assert!(has(&pre, "G13"), "trước tối ưu, {what}: {pre:?}");
        assert!(
            !has(&post, "G13"),
            "sau tối ưu KHÔNG kiểm G13, {what}: {post:?}"
        );
    }
}

/// Khai báo (không thân) KHÔNG phải `llvm.*` cũng bị G13 (hàm runtime/ngoài không được mang thuộc tính tham số do codegen đặt).
#[test]
fn g13_covers_declarations_that_are_not_llvm_intrinsics_v4_38d() {
    let ir = "declare void @gritrt_alloc(ptr noalias)\ndefine void @f() {\nbb0:\n  ret void\n}\n";
    assert!(has(&text_check(ir), "G13"), "{:?}", text_check(ir));
}

// ---------------------------------------------------------------------------------------------------------------------------------
// L17-D3 (ADR §28.4, `docs/TCB_INTRINSICS.md` mục G): luật G16 (V4-15), G14 (V4-12), G8′ (V4-13a), khoá V4-13b, G15 (V4-14).
// Mọi test dưới đây là **phòng thủ — không tới được từ nguồn Grit** (đo D0, `docs/V4_TRIAGE.md` hàng "L17-D3 D0": codegen không phát
// `metadata`/`token`/`section`/thuộc tính điểm gọi ngoài `align` của `llvm.memmove`): IR văn bản dựng tay.

/// G16 (V4-15): toán hạng `metadata`/`token` ⇒ Guard KHÔNG panic và trả vi phạm tiền tố "G16" (cả trước VÀ sau tối ưu). Test đặt thẳng, không
/// `catch_unwind`: panic của inkwell ⇒ test ĐỎ.
#[test]
fn g16_metadata_and_token_operands_are_rejected_without_panic_v4_15() {
    let metadata_ir = "declare void @llvm.experimental.noalias.scope.decl(metadata)\n\
define void @f() {\nbb0:\n  call void @llvm.experimental.noalias.scope.decl(metadata !0)\n  ret void\n}\n\
!0 = !{!1}\n!1 = !{!1, !2}\n!2 = !{!2, !\"dom\"}\n";
    let token_ir = "declare token @llvm.coro.id(i32, ptr, ptr, ptr)\n\
define void @f() {\nbb0:\n  %t = call token @llvm.coro.id(i32 0, ptr null, ptr null, ptr null)\n  ret void\n}\n";
    // metadata chỉ ở tiêu đề khai báo (không có lời gọi) cũng bị bắt: tiêu đề là nguồn gốc của toán hạng
    let header_only = "declare void @llvm.experimental.noalias.scope.decl(metadata)\n\
define void @f() {\nbb0:\n  ret void\n}\n";
    // lời gọi GIÁN TIẾP: tiêu đề hàm KHÔNG có `metadata`/`token`, chỉ văn bản lệnh có ⇒ chỉ lưới quét lệnh bắt được
    let indirect_metadata = "define void @f(ptr %fp) {\nbb0:\n  call void %fp(metadata !0)\n  ret void\n}\n\
!0 = !{!1}\n!1 = !{!1, !2}\n!2 = !{!2, !\"dom\"}\n";
    let indirect_token =
        "define void @f(ptr %fp) {\nbb0:\n  %t = call token %fp()\n  ret void\n}\n";
    for (what, ir) in [
        ("metadata", metadata_ir),
        ("token", token_ir),
        ("tiêu đề", header_only),
        ("gián tiếp metadata", indirect_metadata),
        ("gián tiếp token", indirect_token),
    ] {
        let (pre, post) = (text_check(ir), text_post(ir));
        assert!(has(&pre, "G16"), "trước tối ưu, {what}: {pre:?}");
        assert!(has(&post, "G16"), "sau tối ưu, {what}: {post:?}");
    }
}

/// G16 dương: `!gt.obl` hợp lệ (metadata GẮN trên lệnh, không phải toán hạng) và tên/chuỗi chứa chữ `metadata`/`token` KHÔNG bị báo (đã bỏ tên).
#[test]
fn g16_accepts_attached_metadata_and_lookalike_names_v4_15() {
    let ir = "@static.token = global i64 0\n@\"static.metadata\" = global i64 0\n\
define void @f() {\nbb0:\n  %metadata = load i64, ptr @static.token\n  store i64 %metadata, ptr @\"static.metadata\"\n  ret void\n}\n";
    assert_eq!(text_check(ir), Vec::<String>::new());
    assert_eq!(text_post(ir), Vec::<String>::new());
}

/// G14 (V4-12): `section` trên MỌI hàm (có thân hoặc khai báo) và MỌI global (kể cả số nguyên thuần/`zeroinitializer` mà G12 cho qua) ⇒ "G14",
/// cả trước VÀ sau tối ưu. Phản ví dụ gồm các PoC của Gemini (`.init_array`, `.fini_array`, `.CRT$XC*`, `.init`).
#[test]
fn g14_rejects_section_on_functions_and_globals_v4_12() {
    let cases = [
        // global số nguyên thuần trong `.init_array` (địa chỉ tuyệt đối ở bản không-PIE): G12 cho qua, G14 phải bắt
        "@static.x = global i64 4198400, section \".init_array\"\ndefine void @f() {\nbb0:\n  ret void\n}\n",
        "@static.z = global [1 x i64] zeroinitializer, section \".fini_array\"\ndefine void @f() {\nbb0:\n  ret void\n}\n",
        "@str.a = constant [2 x i8] c\"hi\", section \".CRT$XCU\"\ndefine void @f() {\nbb0:\n  ret void\n}\n",
        // hàm định nghĩa trong `.init` (chạy trong `_init`)
        "define void @f() section \".init\" {\nbb0:\n  ret void\n}\n",
        // hàm chỉ khai báo mang section
        "declare void @gritrt_exit(i32) section \".x\"\ndefine void @f() {\nbb0:\n  ret void\n}\n",
    ];
    for ir in cases {
        let (pre, post) = (text_check(ir), text_post(ir));
        assert!(has(&pre, "G14"), "trước tối ưu: {ir}\n{pre:?}");
        assert!(has(&post, "G14"), "sau tối ưu: {ir}\n{post:?}");
    }
}

/// G14 dương: hàm/global không `section` (kể cả tên chứa chữ `section`) giữ nguyên được chấp nhận.
#[test]
fn g14_accepts_globals_and_functions_without_section_v4_12() {
    let ir = "@static.section = global i64 7\n@\"static.in section\" = global i64 0\n@str.s = constant [7 x i8] c\"section\"\n\
define void @f() {\nbb0:\n  store i64 1, ptr @static.section\n  ret void\n}\n";
    assert_eq!(text_check(ir), Vec::<String>::new());
    assert_eq!(text_post(ir), Vec::<String>::new());
}

/// G8′ (V4-13a): lệnh GEP cũng qua lưới chữ — cờ `nuw`/`nsw` của BIỂU THỨC HẰNG trong chỉ số GEP (API `api_poison_flag` không thấy) ⇒ từ chối, cả trước VÀ
/// sau tối ưu. Cụm cờ GEP hợp lệ (`inbounds nuw`, `nuw`) KHÔNG mở rộng: `nusw nuw` bị bắt (fail-closed).
#[test]
fn g8_prime_rejects_poison_flags_inside_gep_operands_v4_13a() {
    let wrap = |gep: &str| {
        format!(
            "@static.a = global i64 0\ndefine void @f(ptr %p) {{\nbb0:\n  %q = {gep}\n  ret void\n}}\n"
        )
    };
    for gep in [
        "getelementptr i8, ptr %p, i64 sub nuw (i64 ptrtoint (ptr @static.a to i64), i64 8)",
        "getelementptr i8, ptr %p, i64 sub nsw (i64 ptrtoint (ptr @static.a to i64), i64 8)",
        "getelementptr inbounds nuw i8, ptr %p, i64 sub nuw (i64 ptrtoint (ptr @static.a to i64), i64 8)",
        "getelementptr nusw nuw i8, ptr %p, i64 1",
    ] {
        let ir = wrap(gep);
        let (pre, post) = (text_check(&ir), text_post(&ir));
        assert!(
            has(&pre, "cờ sinh poison/UB"),
            "trước tối ưu, {gep}: {pre:?}"
        );
        assert!(
            has(&post, "cờ sinh poison/UB"),
            "sau tối ưu, {gep}: {post:?}"
        );
    }
}

/// G8′ dương: GEP hợp lệ mà codegen thật phát (`inbounds`, `inbounds nuw`, chỉ số struct) giữ nguyên được chấp nhận.
#[test]
fn g8_prime_accepts_the_gep_forms_codegen_emits_v4_13a() {
    for gep in [
        "getelementptr inbounds nuw i8, ptr %p, i64 8",
        "getelementptr inbounds i8, ptr %p, i64 8",
        "getelementptr inbounds { i64, i64 }, ptr %p, i64 0, i32 1",
        "getelementptr inbounds [4 x i64], ptr %p, i64 0, i64 3",
        "getelementptr i8, ptr %p, i64 8",
    ] {
        let ir = format!("define void @f(ptr %p) {{\nbb0:\n  %q = {gep}\n  ret void\n}}\n");
        assert_eq!(text_check(&ir), Vec::<String>::new(), "trước: {gep}");
        assert_eq!(text_post(&ir), Vec::<String>::new(), "sau: {gep}");
    }
}

/// V4-13b KHOÁ (không đổi mã; G12 `a71b1d4` đã đóng): bộ khởi tạo global chứa BIỂU THỨC HẰNG có cờ (`sub nuw/nsw (…)`) bị G12 từ chối, ở `static.*`, `str.*`
/// và `glir.g.*`, cả trước VÀ sau tối ưu. Nếu Guard CHẤP NHẬN ⇒ FN thật của G12 ⇒ DỪNG (ADR §28.6(4)).
#[test]
fn v4_13b_global_initializer_constant_expressions_stay_rejected_by_g12() {
    for g in [
        "@static.k = global i64 sub nsw (i64 ptrtoint (ptr @static.a to i64), i64 1)",
        "@static.k = global i64 sub nuw (i64 ptrtoint (ptr @static.a to i64), i64 1)",
        "@static.k = global [1 x i64] [i64 sub nuw (i64 ptrtoint (ptr @static.a to i64), i64 1)]",
        "@str.q = constant i64 sub nsw (i64 ptrtoint (ptr @static.a to i64), i64 1)",
        "@glir.g.s.q = private constant i64 sub nuw (i64 ptrtoint (ptr @static.a to i64), i64 1)",
        "@static.k = global ptr getelementptr nuw (i8, ptr @static.a, i64 8)",
    ] {
        let ir = format!("@static.a = global i64 0\n{g}\n{F_DEF}");
        let (pre, post) = (text_check(&ir), text_post(&ir));
        assert!(has(&pre, "G12"), "trước tối ưu, {g}: {pre:?}");
        assert!(has(&post, "G12"), "sau tối ưu, {g}: {post:?}");
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// G15 (V4-14, ADR §28.9 (a), `docs/TCB_INTRINSICS.md` mục G): thuộc tính ĐIỂM GỌI. Phòng thủ — không tới được từ nguồn Grit (đo D0 lại: chỉ `noreturn` ở
// `gritrt_abort`/`gritrt_exit` và `align` ở `llvm.memcpy/memmove`). IR văn bản dựng tay; mỗi ca khẳng định vi phạm có tiền tố "G15".

const G15_PRE: &str = "G15 thuộc tính điểm gọi";

/// IR đầy đủ (tự khai báo `gritrt_abort`): `body` đặt SAU các khai báo; `attrs` = dòng `attributes #0 = {…}`.
fn g15_ir(decls: &str, body: &str, attrs: &str) -> String {
    format!(
        "declare void @gritrt_abort(i32) noreturn\n{decls}\ndefine void @g(ptr %p) {{\nbb0:\n  ret void\n}}\n\
define void @f(ptr %p, ptr %q, ptr %fp) {{\nbb0:\n{body}\n  ret void\n}}\n{attrs}\n"
    )
}

/// G15 (A)/(B): từ chối TRƯỚC tối ưu mọi thuộc tính điểm gọi ngoài danh sách cho phép đóng.
#[test]
fn g15_rejects_call_site_attributes_outside_the_closed_allowlist_v4_14() {
    let nr = "attributes #0 = { noreturn }";
    let cases: Vec<(&str, String)> = vec![
        // (1) `noreturn` ở điểm gọi hàm Grit có thân
        (
            "noreturn ở hàm Grit có thân",
            g15_ir("", "  call void @g(ptr %p) #0", nr),
        ),
        // (2) `noreturn` ở điểm gọi runtime CÓ trả về
        (
            "noreturn ở runtime có trả về",
            g15_ir(
                "declare void @gritrt_write_u64(i64)",
                "  call void @gritrt_write_u64(i64 1) #0",
                nr,
            ),
        ),
        // (4) `noreturn nounwind` ở điểm gọi gritrt_abort
        (
            "noreturn nounwind ở gritrt_abort",
            g15_ir(
                "",
                "  call void @gritrt_abort(i32 1) #0",
                "attributes #0 = { noreturn nounwind }",
            ),
        ),
        // (5) thêm thuộc tính chuỗi
        (
            "noreturn kèm chuỗi ở gritrt_abort",
            g15_ir(
                "",
                "  call void @gritrt_abort(i32 1) #0",
                "attributes #0 = { noreturn \"foo\"=\"bar\" }",
            ),
        ),
        // (6) thuộc tính tham số ở gritrt_abort
        (
            "noundef tham số ở gritrt_abort",
            g15_ir("", "  call void @gritrt_abort(i32 noundef 1) #0", nr),
        ),
        // (7) thuộc tính trả về
        (
            "nonnull trả về ở gritrt_heap_alloc",
            g15_ir(
                "declare ptr @gritrt_heap_alloc(i64)",
                "  %r = call nonnull ptr @gritrt_heap_alloc(i64 8)",
                "",
            ),
        ),
        // (8) thuộc tính tham số ở hàm Grit
        (
            "noalias tham số",
            g15_ir("", "  call void @g(ptr noalias %p)", ""),
        ),
        (
            "byval tham số",
            g15_ir("", "  call void @g(ptr byval([4 x i64]) %p)", ""),
        ),
        (
            "dereferenceable tham số",
            g15_ir("", "  call void @g(ptr dereferenceable(64) %p)", ""),
        ),
        // (9..12) intrinsic bộ nhớ
        (
            "memcpy noalias align 8",
            g15_ir(
                "declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1)",
                "  call void @llvm.memcpy.p0.p0.i64(ptr noalias align 8 %p, ptr align 8 %q, i64 8, i1 false)",
                "",
            ),
        ),
        (
            "memcpy align 32",
            g15_ir(
                "declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1)",
                "  call void @llvm.memcpy.p0.p0.i64(ptr align 32 %p, ptr align 8 %q, i64 8, i1 false)",
                "",
            ),
        ),
        (
            "memmove align 8 dereferenceable",
            g15_ir(
                "declare void @llvm.memmove.p0.p0.i64(ptr, ptr, i64, i1)",
                "  call void @llvm.memmove.p0.p0.i64(ptr align 8 dereferenceable(8) %p, ptr align 8 %q, i64 8, i1 false)",
                "",
            ),
        ),
        (
            "memset align 8",
            g15_ir(
                "declare void @llvm.memset.p0.i64(ptr, i8, i64, i1)",
                "  call void @llvm.memset.p0.i64(ptr align 8 %p, i8 0, i64 8, i1 false)",
                "",
            ),
        ),
        // `align` ở đối số KHÔNG phải con trỏ đích/nguồn (Param(2) là độ dài) — không được phép
        (
            "memcpy align ở Param(2)",
            g15_ir(
                "declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1)",
                "  call void @llvm.memcpy.p0.p0.i64(ptr align 8 %p, ptr align 8 %q, i64 align 8 8, i1 false)",
                "",
            ),
        ),
        // (14) lời gọi gián tiếp mang noreturn
        (
            "noreturn ở lời gọi gián tiếp",
            g15_ir("", "  call void %fp(ptr %p) #0", nr),
        ),
        // (3) khai báo gritrt_abort KHÔNG noreturn nhưng điểm gọi có: điều kiện (iv)
        (
            "noreturn ở điểm gọi nhưng khai báo không",
            "declare void @gritrt_abort(i32)\ndefine void @f() {\nbb0:\n  call void @gritrt_abort(i32 1) #0\n  ret void\n}\nattributes #0 = { noreturn }\n"
                .to_string(),
        ),
    ];
    for (what, ir) in cases {
        let ctx = Context::create();
        let w = world_from_text(&ctx, &ir);
        let pre = w.check();
        assert!(has(&pre, G15_PRE), "trước tối ưu, {what}: {pre:?}\n{ir}");
    }
}

/// G15 dương: đúng các dạng codegen thật phát (trap `gritrt_abort` noreturn + `unreachable`; `gritrt_exit` noreturn; `llvm.memcpy` align 8/8; `llvm.memmove` align 1/1;
/// `align` 2/4/16 trong trần; lời gọi trần) KHÔNG bị G15.
#[test]
fn g15_accepts_the_call_site_attributes_codegen_emits_v4_14() {
    let ok: Vec<(&str, String)> = vec![
        (
            "trap",
            "declare void @gritrt_abort(i32) noreturn\ndefine void @f() {\nbb0:\n  br label %trap.0\ntrap.0:\n  call void @gritrt_abort(i32 3) #0\n  unreachable\n}\nattributes #0 = { noreturn }\n"
                .to_string(),
        ),
        (
            "exit",
            "declare void @gritrt_abort(i32) noreturn\ndeclare void @gritrt_exit(i32) noreturn\ndefine void @f() {\nbb0:\n  call void @gritrt_exit(i32 0) #0\n  ret void\n}\nattributes #0 = { noreturn }\n"
                .to_string(),
        ),
        (
            "memcpy 8/8",
            g15_ir(
                "declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1)",
                "  call void @llvm.memcpy.p0.p0.i64(ptr align 8 %p, ptr align 8 %q, i64 8, i1 false)",
                "",
            ),
        ),
        (
            "memmove 1/1",
            g15_ir(
                "declare void @llvm.memmove.p0.p0.i64(ptr, ptr, i64, i1)",
                "  call void @llvm.memmove.p0.p0.i64(ptr align 1 %p, ptr align 1 %q, i64 8, i1 false)",
                "",
            ),
        ),
        (
            "memcpy 16/2",
            g15_ir(
                "declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1)",
                "  call void @llvm.memcpy.p0.p0.i64(ptr align 16 %p, ptr align 2 %q, i64 8, i1 false)",
                "",
            ),
        ),
        ("trần", g15_ir("", "  call void @g(ptr %p)", "")),
    ];
    for (what, ir) in ok {
        let ctx = Context::create();
        let w = world_from_text(&ctx, &ir);
        let pre = w.check();
        assert!(!has(&pre, "G15"), "trước tối ưu, {what}: {pre:?}\n{ir}");
    }
}

/// G15 (a′), SAU tối ưu: thuộc tính chuỗi không an toàn ở điểm gọi (`UNSAFE_FP_ATTRS`) bị từ chối cả trước VÀ sau; thuộc tính enum/tham số KHÔNG bị cấm sau tối ưu.
#[test]
fn g15_rejects_unsafe_fp_call_site_strings_before_and_after_optimization_v4_14() {
    for attr in [
        "\"unsafe-fp-math\"=\"true\"",
        "\"fp-contract\"=\"fast\"",
        "\"no-nans-fp-math\"=\"true\"",
    ] {
        let ir = format!(
            "define double @g(double %x) {{\nbb0:\n  ret double %x\n}}\n\
define double @f(double %x) {{\nbb0:\n  %r = call double @g(double %x) #0\n  ret double %r\n}}\nattributes #0 = {{ {attr} }}\n"
        );
        let (pre, post) = (text_check(&ir), text_post(&ir));
        assert!(has(&pre, "G15"), "trước tối ưu, {attr}: {pre:?}");
        assert!(has(&post, "G15"), "sau tối ưu, {attr}: {post:?}");
    }
    // sau tối ưu KHÔNG cấm thuộc tính tham số/enum (LLVM tự suy)
    let ir = "define void @g(ptr %p) {\nbb0:\n  ret void\n}\ndefine void @f(ptr %p) {\nbb0:\n  call void @g(ptr noalias nonnull %p)\n  ret void\n}\n";
    assert!(
        !has(&text_post(ir), "G15"),
        "sau tối ưu không kiểm enum/tham số: {:?}",
        text_post(ir)
    );
}

/// G15 — đột biến sống (`tools/mut.py` lô G15): (1) lệnh KHÔNG phải `call` đứng TRƯỚC lời gọi vi phạm không được làm Guard bỏ qua phần còn lại của khối;
/// (2) SAU tối ưu chuỗi vô hại ở điểm gọi KHÔNG bị cấm (chỉ `UNSAFE_FP_ATTRS`), nhưng TRƯỚC tối ưu thì bị; (3) mỗi thuộc tính chuỗi một thông điệp (không dừng ở
/// cái đầu); (4) sau tối ưu, chuỗi không an toàn đứng SAU thuộc tính enum cùng vị trí vẫn bị bắt.
#[test]
fn g15_scans_the_whole_block_and_every_attribute_v4_14() {
    // (1) `add` trước lời gọi vi phạm
    let ir = g15_ir(
        "",
        "  %x = add i64 1, 2\n  %y = add i64 %x, 3\n  call void @g(ptr noalias %p)",
        "",
    );
    let ctx = Context::create();
    let pre = world_from_text(&ctx, &ir).check();
    assert!(
        has(&pre, G15_PRE),
        "lời gọi sau lệnh khác phải bị bắt: {pre:?}"
    );
    // (2) chuỗi vô hại: trước ⇒ vi phạm, sau ⇒ KHÔNG
    let harmless = "define void @g(ptr %p) {\nbb0:\n  ret void\n}\n\
define void @f(ptr %p) {\nbb0:\n  call void @g(ptr %p) #0\n  ret void\n}\nattributes #0 = { \"foo\"=\"bar\" }\n";
    assert!(
        has(&text_check(harmless), G15_PRE),
        "trước: {:?}",
        text_check(harmless)
    );
    assert!(
        !has(&text_post(harmless), "G15"),
        "sau tối ưu chuỗi vô hại không bị cấm: {:?}",
        text_post(harmless)
    );
    // (3) hai thuộc tính chuỗi ⇒ hai thông điệp
    let two = "define void @g(ptr %p) {\nbb0:\n  ret void\n}\n\
define void @f(ptr %p) {\nbb0:\n  call void @g(ptr %p) #0\n  ret void\n}\nattributes #0 = { \"a\"=\"1\" \"b\"=\"2\" }\n";
    let n = text_check(two)
        .iter()
        .filter(|s| s.starts_with(G15_PRE))
        .count();
    assert_eq!(n, 2, "mỗi thuộc tính một thông điệp: {:?}", text_check(two));
    // (4) sau tối ưu: enum rồi chuỗi không an toàn cùng vị trí ⇒ vẫn bắt chuỗi
    let mixed = "define void @g(ptr %p) {\nbb0:\n  ret void\n}\n\
define void @f(ptr %p) {\nbb0:\n  call void @g(ptr %p) #0\n  ret void\n}\nattributes #0 = { nounwind \"unsafe-fp-math\"=\"true\" }\n";
    assert!(
        has(&text_post(mixed), "G15"),
        "sau tối ưu: {:?}",
        text_post(mixed)
    );
}

/// G15 (A) — từng điều kiện của ngoại lệ `noreturn` phải TỰ GIỮ (đột biến tay V4-14): (ii) callee KHÔNG phải `gritrt_abort`/`gritrt_exit` dù khai báo của nó cũng `noreturn`;
/// (iii) callee TÊN `gritrt_abort` nhưng có THÂN (không phải khai báo); (A) thuộc tính enum KHÁC `noreturn` (đứng một mình) ở điểm gọi `gritrt_abort`.
#[test]
fn g15_noreturn_exception_needs_every_condition_v4_14() {
    let nr = "attributes #0 = { noreturn }";
    let cases: Vec<(&str, String)> = vec![
        (
            "(ii) runtime khác, khai báo cũng noreturn",
            g15_ir(
                "declare void @gritrt_write_u64(i64) noreturn",
                "  call void @gritrt_write_u64(i64 1) #0",
                nr,
            ),
        ),
        (
            "(iii) gritrt_abort có thân",
            format!(
                "define void @gritrt_abort(i32 %c) noreturn {{\nbb0:\n  unreachable\n}}\ndefine void @f() {{\nbb0:\n  call void @gritrt_abort(i32 1) #0\n  ret void\n}}\n{nr}\n"
            ),
        ),
        (
            "enum khác noreturn một mình",
            g15_ir(
                "",
                "  call void @gritrt_abort(i32 1) #0",
                "attributes #0 = { nounwind }",
            ),
        ),
    ];
    for (what, ir) in cases {
        let ctx = Context::create();
        let pre = world_from_text(&ctx, &ir).check();
        assert!(has(&pre, G15_PRE), "{what}: {pre:?}\n{ir}");
    }
}

fn guardx_reject(ir: &str, tag: &str) {
    let ctx = Context::create();
    let w = world_from_text(&ctx, &format!("{HDR}{ir}"));
    w.m.verify().expect("IR kiểm thử phải hợp lệ");
    for v in [text_check(ir), text_post(ir)] {
        assert!(has(&v, tag), "{tag}: {ir} => {v:?}");
    }
}

#[test]
fn guardx_external_globals() {
    for (name, kind, body) in [
        ("outside", "global", ""),
        ("outside", "constant", "call void @outside()"),
        ("gritrt_fs_read", "global", "call void @gritrt_fs_read()"),
    ] {
        guardx_reject(
            &format!("@{name} = external {kind} i8\ndefine void @f() {{ {body}\nret void }}"),
            "GUARDX-1",
        );
    }
}

#[test]
fn guardx_function_attributes() {
    for attr in [
        "naked",
        "noreturn",
        "memory(none)",
        "mustprogress",
        "nosync",
        "prologue i64 1",
        "prefix i64 1",
    ] {
        guardx_reject(
            &format!("define void @f() {attr} {{ ret void }}"),
            "GUARDX-2",
        );
    }
    for decl in [
        "declare void @gritrt_abort(i32) noreturn nosync",
        "declare void @gritrt_write_u64(i64) noreturn",
    ] {
        let ir = format!("{decl}\ndefine void @f() {{ret void}}");
        let ir = if decl.contains("abort") {
            ir
        } else {
            format!("{HDR}{ir}")
        };
        let ctx = Context::create();
        let w = world_from_text(&ctx, &ir);
        w.m.verify().unwrap();
        assert!(has(&w.check(), "GUARDX-2"), "{ir}");
    }
}

#[test]
fn guardx_instruction_metadata() {
    for (ty, md) in [
        ("i32", "range !{i32 0,i32 2}"),
        ("i32", "noundef !{}"),
        ("ptr", "nonnull !{}"),
        ("ptr", "dereferenceable !{i64 8}"),
        ("i32", "invariant.load !{}"),
        ("i32", "tbaa !0"),
        ("i32", "noalias !3"),
        ("float", "fpmath !{float 1.0}"),
    ] {
        guardx_reject(
            &format!(
                r#"define void @f(ptr %p) {{ %x = load {ty}, ptr %p, !{md}
ret void }}
!0 = !{{!1,!1,i64 0}}
!1 = !{{!"a",!2}}
!2 = !{{!"root"}}
!3 = !{{!4}}
!4 = distinct !{{!4,!5}}
!5 = distinct !{{!5}}"#
            ),
            "GUARDX-3",
        );
    }
}

#[test]
fn guardx_gep_flags() {
    for body in [
        "%x = getelementptr nusw i8, ptr %p, i64 %i",
        "%x = load i8, ptr getelementptr inrange(0, 4) (i8, ptr @str.0, i64 1)",
    ] {
        guardx_reject(
            &format!(
                "@str.0 = private constant [4 x i8] zeroinitializer\ndefine void @f(ptr %p, i64 %i) {{ {body}\nret void }}"
            ),
            "cờ sinh poison/UB",
        );
    }
}

#[test]
fn guardx_atomic_scope_and_order() {
    for body in [
        "load atomic i64, ptr %p unordered, align 8",
        "store atomic i64 0, ptr %p unordered, align 8",
        "load atomic i64, ptr %p syncscope(\"singlethread\") monotonic, align 8",
        "atomicrmw add ptr %p, i64 1 syncscope(\"local\") seq_cst",
        "cmpxchg ptr %p, i64 0, i64 1 syncscope(\"singlethread\") seq_cst monotonic",
    ] {
        guardx_reject(
            &format!("define void @f(ptr %p) {{ {body}, !gt.obl !{{!\"E0503\"}}\nret void }}"),
            "GUARDX-5",
        );
    }
    guardx_reject("define void @f() { fence seq_cst\nret void }", "E0503");
}

#[test]
fn guardx_unsupported_instructions() {
    for body in [
        "indirectbr ptr %p, [label %end]\nend:",
        "%x = va_arg ptr %p, i32",
    ] {
        guardx_reject(
            &format!("define void @f(ptr %p) {{ {body}\nret void }}"),
            "GUARDX-6",
        );
    }
}

#[test]
fn guardx_attribute_boundaries() {
    for decl in [
        "define void @gritrt_exit(i32 %code) noreturn { br label %loop\nloop: br label %loop }",
        "declare void @gritrt_write_u64(i64) nounwind",
    ] {
        guardx_reject(
            &format!("{decl}\ndefine void @f() {{ret void}}"),
            "GUARDX-2",
        );
    }
    // LLVM chuẩn hoá thuộc tính intrinsic lúc đọc IR, nên tiêm sau khi đọc.
    let ctx = Context::create();
    let w = world_from_text(
        &ctx,
        &format!(
            "{HDR}declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1)\ndefine void @f() {{ret void}}"
        ),
    );
    assert_eq!(w.check(), Vec::<String>::new());
    let copy = w.m.get_function("llvm.memcpy.p0.p0.i64").unwrap();
    copy.add_attribute(
        AttributeLoc::Function,
        ctx.create_enum_attribute(Attribute::get_named_enum_kind_id("nosync"), 0),
    );
    w.m.verify().unwrap();
    assert!(has(&w.check(), "GUARDX-2"));
    assert!(has(&post(&w, &pre_facts(&w.m)), "GUARDX-2"));
}

#[test]
fn guardx2_1_global_linkage() {
    for linkage in [
        "available_externally",
        "common",
        "weak",
        "linkonce",
        "weak_odr",
        "linkonce_odr",
    ] {
        guardx_reject(
            &format!("@g = {linkage} global ptr null\ndefine void @f() {{ ret void }}"),
            "GUARDX2-1",
        );
    }
}

#[test]
fn guardx2_2_memory() {
    let ctx = Context::create();
    let w = world_from_text(
        &ctx,
        &format!(
            "{HDR}declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1)\ndefine void @f() {{ret void}}"
        ),
    );
    assert_eq!(w.check(), Vec::<String>::new());
    let copy = w.m.get_function("llvm.memcpy.p0.p0.i64").unwrap();
    copy.add_attribute(
        AttributeLoc::Function,
        ctx.create_enum_attribute(Attribute::get_named_enum_kind_id("memory"), 0),
    );
    w.m.verify().unwrap();
    assert!(has(&w.check(), "GUARDX2-2"));
    assert!(has(&post(&w, &pre_facts(&w.m)), "GUARDX2-2"));
}

#[test]
fn guardx2_3_named_metadata() {
    for key in [
        "llvm.dependent-libraries",
        "llvm.linker.options",
        "llvm.module.flags",
        "other",
    ] {
        guardx_reject(
            &format!(
                "define void @f() {{ ret void }}\n!{key} = !{{!0}}\n!0 = !{{i32 1, !\"x\", i32 1}}"
            ),
            "GUARDX2-3",
        );
    }
}

#[test]
fn guardx2_4_calling_convention() {
    for ir in [
        "define fastcc void @f() { ret void }",
        "declare coldcc void @gritrt_exit(i32)\ndefine void @f() { ret void }",
        "define void @f() { call fastcc void @f()\nret void }",
        "define void @f(ptr %p) { call coldcc void %p()\nret void }",
        "define void @f() gc \"shadow-stack\" { ret void }",
        "define void @f() partition \"a\" { ret void }",
        "define void @f() personality ptr @f { ret void }",
    ] {
        guardx_reject(ir, "GUARDX2-4");
    }
}

#[test]
fn guardx2_5_backend_calls() {
    let ctx = Context::create();
    for key in [
        "instrument-function-entry-inlined",
        "instrument-function-exit-inlined",
        "split-stack",
    ] {
        let w = world_from_text(
            &ctx,
            &format!("{HDR}define void @f() \"{key}\"=\"hook\" {{ ret void }}"),
        );
        w.m.verify().unwrap();
        assert!(has(&post(&w, &pre_facts(&w.m)), "GUARDX2-5"), "{key}");
    }
}

#[test]
fn guardx3_escaped_metadata_names() {
    let ctx = Context::create();
    for word in ["prefix", "section", "metadata", "token", "gc"] {
        let w = world_from_text(
            &ctx,
            &format!("{HDR}define void @f() !m\\20-{word} !0 {{ ret void }}\n!0 = !{{}}"),
        );
        w.m.verify().unwrap();
        assert!(
            w.m.print_to_string()
                .to_string_lossy()
                .contains(&format!("!m\\20-{word}"))
        );
        // tên trông như từ khoá không gây báo giả; chính việc gắn metadata thì bị cấm (GUARDX5-2)
        for v in [w.check(), post(&w, &pre_facts(&w.m))] {
            assert!(v.len() == 1 && has(&v, "GUARDX5-2"), "{v:?}");
        }
    }
}

#[test]
fn guardx4_1_partition() {
    guardx_reject(
        "@static.x = global i64 0, partition \"p\"\ndefine void @f() { ret void }",
        "GUARDX4-1",
    );
}

#[test]
fn guardx4_2_linkage() {
    guardx_reject("define internal void @f() { ret void }", "GUARDX4-2");
    guardx_reject("define private void @f() { ret void }", "GUARDX4-2");
    guardx_reject(
        "define available_externally void @f() { ret void }",
        "GUARDX4-2",
    );
    guardx_reject("define weak void @f() { ret void }", "GUARDX4-2");
    guardx_reject("define weak_odr void @f() { ret void }", "GUARDX4-2");
    guardx_reject("define linkonce void @f() { ret void }", "GUARDX4-2");
    guardx_reject("define linkonce_odr void @f() { ret void }", "GUARDX4-2");
    guardx_reject(
        "declare extern_weak void @gritrt_exit(i32)\ndefine void @f() { ret void }",
        "GUARDX4-2",
    );
}

#[test]
fn guardx4_3_comdat() {
    guardx_reject(
        "$c = comdat any\n@static.x = global i64 0, comdat($c)\ndefine void @f() { ret void }",
        "GUARDX4-3",
    );
    guardx_reject(
        "$c = comdat any\ndefine void @f() comdat($c) { ret void }",
        "GUARDX4-3",
    );
    guardx_reject(
        "@static.x = externally_initialized global i64 0\ndefine void @f() { ret void }",
        "GUARDX4-3",
    );
}

#[test]
fn guardx4_4_modifiers() {
    guardx_reject(
        "@static.x = dllexport global i64 0\ndefine void @f() { ret void }",
        "GUARDX4-4",
    );
    guardx_reject(
        "@static.x = hidden global i64 0\ndefine void @f() { ret void }",
        "GUARDX4-4",
    );
    guardx_reject(
        "@static.x = protected global i64 0\ndefine void @f() { ret void }",
        "GUARDX4-4",
    );
    guardx_reject(
        "@static.x = thread_local global i64 0\ndefine void @f() { ret void }",
        "GUARDX4-4",
    );
    guardx_reject(
        "@static.x = addrspace(1) global i64 0\ndefine void @f() { ret void }",
        "GUARDX4-4",
    );
    guardx_reject(
        "@static.x = unnamed_addr global i64 0\ndefine void @f() { ret void }",
        "GUARDX4-4",
    );
    guardx_reject(
        "@static.x = local_unnamed_addr global i64 0\ndefine void @f() { ret void }",
        "GUARDX4-4",
    );
    guardx_reject("define dllexport void @f() { ret void }", "GUARDX4-4");
    guardx_reject("define hidden void @f() { ret void }", "GUARDX4-4");
    guardx_reject("define protected void @f() { ret void }", "GUARDX4-4");
    guardx_reject("define void @f() addrspace(1) { ret void }", "GUARDX4-4");
    guardx_reject("define void @f() unnamed_addr { ret void }", "GUARDX4-4");
    guardx_reject(
        "define void @f() local_unnamed_addr { ret void }",
        "GUARDX4-4",
    );
    guardx_reject(
        "declare dllimport void @gritrt_exit(i32)\ndefine void @f() { ret void }",
        "GUARDX4-4",
    );
}

#[test]
fn guardx4_boundaries() {
    for ir in [
        "@str.1 = unnamed_addr constant [10 x i8] c\" = comdat \"\ndefine void @f() { ret void }",
        "@str.0 = unnamed_addr constant [2 x i8] c\"ok\"\ndefine void @f() { ret void }",
        "@static.comdat = global i64 0\ndefine void @f() {\n$entry:\nret void\n}",
    ] {
        assert_eq!(text_check(ir), Vec::<String>::new());
        assert_eq!(text_post(ir), Vec::<String>::new());
    }
    for ir in [
        "@str.0 = unnamed_addr global i64 0\ndefine void @f() { ret void }",
        "@static.x = unnamed_addr constant i64 0\ndefine void @f() { ret void }",
    ] {
        guardx_reject(ir, "GUARDX4-4");
    }
    for ir in [
        "$c = comdat any\n@static.x = global i64 0, comdat($c)\ndefine void @f() { ret void }",
        "$c = comdat any\ndefine void @f() comdat($c) { ret void }",
    ] {
        for v in [text_check(ir), text_post(ir)] {
            assert!(has(&v, "GUARDX4-3: nhóm"), "{v:?}");
            assert!(has(&v, "GUARDX4-3: thuộc tính"), "{v:?}");
        }
    }
}

#[test]
fn guardx5_1_constant_callee_must_be_a_function() {
    for callee in [
        "@static.x",
        "null",
        "poison",
        "getelementptr (i8, ptr @f, i64 4)",
    ] {
        guardx_reject(
            &format!(
                "@static.x = global [4 x i8] c\"\\C3\\C3\\C3\\C3\"\ndefine void @f() {{ call void {callee}()\nret void }}"
            ),
            "GUARDX5-1",
        );
    }
    for v in [
        text_check(
            "define void @g() { ret void }\ndefine void @f(ptr %p) { call void @g()\ncall void %p()\nret void }",
        ),
        text_post(
            "define void @g() { ret void }\ndefine void @f(ptr %p) { call void @g()\ncall void %p()\nret void }",
        ),
    ] {
        assert!(!has(&v, "GUARDX5"), "{v:?}");
    }
}

#[test]
fn guardx5_2_metadata_attached_to_functions_and_globals() {
    for ir in [
        "@static.x = global i64 0, !absolute_symbol !0\ndefine void @f() { ret void }\n!0 = !{i64 0, i64 16}",
        "define void @f() !prof !0 { ret void }\n!0 = !{!\"function_entry_count\", i64 1000}",
        "define void @\"m::f\"() !prof !0 { ret void }\n!0 = !{!\"function_entry_count\", i64 1000}",
    ] {
        guardx_reject(ir, "GUARDX5-2");
    }
    // tên có `!` nằm trong ngoặc kép, không phải metadata
    let v = text_check("@\"static. !x !0\" = global i64 0\ndefine void @f() { ret void }");
    assert!(!has(&v, "GUARDX5"), "{v:?}");
}

#[test]
fn guardx5_3_address_spaces_inside_bodies() {
    for body in [
        "%p = addrspacecast ptr %q to ptr addrspace(257)",
        "%v = load i64, ptr addrspace(256) null, align 8",
        "%a = alloca i64, align 8, addrspace(1)",
    ] {
        guardx_reject(
            &format!("define void @f(ptr %q) {{ {body}\nret void }}"),
            "GUARDX5-3",
        );
    }
    let v = text_check("define void @f() { %addrspace = alloca i64, align 8\nret void }");
    assert!(!has(&v, "GUARDX5"), "{v:?}");
}

#[test]
fn guardx5_4_variadic_functions() {
    guardx_reject(
        "declare void @gritrt_exit(...)\ndefine void @f() { ret void }",
        "GUARDX5-4",
    );
    guardx_reject("define void @f(i32 %x, ...) { ret void }", "GUARDX5-4");
}
