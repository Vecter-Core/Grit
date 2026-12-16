//! ADR-P2-13 S10 (§4.1 "Ngữ nghĩa tham chiếu" + D5): mô hình `gritrt_alloc`/`gritrt_spawn` HÁO HỨC của thông dịch GLIR. Tính tay (không chạy runtime):
//! `gritrt_alloc(n)` ⇒ hộp riêng chưa ghi; `gritrt_spawn(fn @t, p)` chạy `@t(p)` NGAY tới hết; `p` phải là đầu một hộp CHƯA trao (khác ⇒ `Ub`); worker chạm
//! slot của khung đang sống của luồng tạo ⇒ `Ub`; luồng tạo chạm hộp sau khi trao ⇒ `Ub`; worker khoá ô do luồng tạo giữ ⇒ `Unmodeled` (không phải `Ub`).
//! Chương trình HỢP LỆ (nhóm `ok_*`) không bao giờ được báo `Ub`. Ca âm khẳng định cả LÝ DO (đoạn thông báo), để không "đỏ vì lý do khác".
use gt_glir::interp::{Arg, Outcome, run_module, run_module_refs};

/// Phần đầu chung: bảng `declare` đúng chữ ký runtime; `@C` (bộ đếm) và `@M` (ô khoá 8 byte) là static i64 khởi tạo 0.
const HDR: &str = "glir 1
declare @gritrt_alloc(i64) -> ptr
declare @gritrt_spawn(ptr, ptr) -> void
declare @gritrt_mutex_lock(ptr) -> void
declare @gritrt_mutex_unlock(ptr) -> void
declare @gritrt_exit(i32) -> void
declare @gritrt_heap_alloc(i64, i64) -> ptr
declare @gritrt_heap_free(ptr, i64, i64) -> void
declare @gritrt_arena_new() -> i32
declare @gritrt_arena_alloc(i32, i64, i64) -> ptr
static @C = i64 init @c.init
static @M = i64 init @m.init
static @P = ptr init @p.init
fn @c.init() -> i64 {
entry:
  ret i64 i64 0
}
fn @m.init() -> i64 {
entry:
  ret i64 i64 0
}
fn @p.init() -> ptr {
entry:
  ret ptr null
}
";

/// bước đệm 0 chuẩn: `C += load i64 blk`
const ADD0: &str = "fn @gt.tramp.0(%blk: ptr) -> void {
entry:
  %a = load i64 %blk
  %o = atomicrmw add seq_cst i64 @C, %a
  ret void
}
";

fn run(body: &str) -> Outcome {
    let src = format!("{HDR}{body}");
    let m = gt_glir::parse(&src).expect("parse");
    assert!(gt_glir::verify(&m).is_empty(), "{:?}", gt_glir::verify(&m));
    run_module(&m, "main", &[], 100_000)
}

fn ub_with(body: &str, why: &str) {
    match run(body) {
        Outcome::Ub(m) => assert!(
            m.contains(why),
            "Ub nhưng lý do khác: {m} (cần chứa `{why}`)"
        ),
        other => panic!("cần Ub chứa `{why}`, được {other:?}"),
    }
}

// ---------------------------------------------------------------- chương trình HỢP LỆ (không được báo Ub)

#[test]
fn ok_worker_runs_eagerly_and_its_effect_is_visible_after_spawn() {
    // C = 5 ngay sau spawn
    let o = run(&format!(
        "{ADD0}fn @main() -> i64 {{
entry:
  %box = call ptr @gritrt_alloc(i64 8)
  store i64 i64 5, %box
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  %v = atomicload seq_cst i64 @C
  ret i64 %v
}}
"
    ));
    assert_eq!(o, Outcome::Value(Some(5)));
}

#[test]
fn ok_two_spawns_with_their_own_boxes() {
    // 5 + 7
    let o = run(&format!(
        "{ADD0}fn @main() -> i64 {{
entry:
  %b1 = call ptr @gritrt_alloc(i64 8)
  store i64 i64 5, %b1
  call void @gritrt_spawn(fn @gt.tramp.0, %b1)
  %b2 = call ptr @gritrt_alloc(i64 8)
  store i64 i64 7, %b2
  call void @gritrt_spawn(fn @gt.tramp.0, %b2)
  %v = atomicload seq_cst i64 @C
  ret i64 %v
}}
"
    ));
    assert_eq!(o, Outcome::Value(Some(12)));
}

#[test]
fn ok_struct_argument_in_the_box() {
    // {d: i64, m: i32} = {3, 4} ⇒ C += 3 * 4 = 12
    let o = run("fn @gt.tramp.0(%blk: ptr) -> void {
entry:
  %p0 = fieldptr {i64, i32} %blk, 0
  %d = load i64 %p0
  %p1 = fieldptr {i64, i32} %blk, 1
  %m = load i32 %p1
  %mz = cast zext i32 %m to i64
  %x = bin mul i64 %d, %mz
  %o = atomicrmw add seq_cst i64 @C, %x
  ret void
}
fn @main() -> i64 {
entry:
  %box = call ptr @gritrt_alloc(i64 16)
  %q0 = fieldptr {i64, i32} %box, 0
  store i64 i64 3, %q0
  %q1 = fieldptr {i64, i32} %box, 1
  store i32 i32 4, %q1
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  %v = atomicload seq_cst i64 @C
  ret i64 %v
}
");
    assert_eq!(o, Outcome::Value(Some(12)));
}

#[test]
fn ok_unit_argument_is_a_zero_byte_box_that_is_never_read() {
    let o = run("fn @gt.tramp.0(%blk: ptr) -> void {
entry:
  %o = atomicrmw add seq_cst i64 @C, i64 1
  ret void
}
fn @main() -> i64 {
entry:
  %box = call ptr @gritrt_alloc(i64 0)
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  %v = atomicload seq_cst i64 @C
  ret i64 %v
}
");
    assert_eq!(o, Outcome::Value(Some(1)));
}

#[test]
fn ok_worker_has_its_own_slots_and_calls_other_functions() {
    let o = run("fn @get(%p: ptr) -> i64 {
entry:
  %v = load i64 %p
  ret i64 %v
}
fn @gt.tramp.0(%blk: ptr) -> void {
slot $t: {i64}
entry:
  store i64 i64 9, $t
  %v = call i64 @get($t)
  %o = atomicrmw add seq_cst i64 @C, %v
  ret void
}
fn @main() -> i64 {
entry:
  %box = call ptr @gritrt_alloc(i64 0)
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  %v = atomicload seq_cst i64 @C
  ret i64 %v
}
");
    assert_eq!(o, Outcome::Value(Some(9)));
}

#[test]
fn ok_the_creators_slots_are_usable_again_after_the_worker_finished() {
    // main ghi slot TRƯỚC spawn, đọc SAU spawn (và sau spawn thứ hai): vùng bị cấm CHỈ trong lúc worker chạy
    let o = run(&format!(
        "{ADD0}fn @main() -> i64 {{
slot $s: {{i64}}
entry:
  store i64 i64 41, $s
  %b1 = call ptr @gritrt_alloc(i64 8)
  store i64 i64 1, %b1
  call void @gritrt_spawn(fn @gt.tramp.0, %b1)
  %b2 = call ptr @gritrt_alloc(i64 8)
  store i64 i64 1, %b2
  call void @gritrt_spawn(fn @gt.tramp.0, %b2)
  %x = load i64 $s
  %c = atomicload seq_cst i64 @C
  %r = bin add i64 %x, %c
  ret i64 %r
}}
"
    ));
    assert_eq!(o, Outcome::Value(Some(43)));
}

#[test]
fn ok_worker_locks_a_cell_nobody_holds_and_the_creator_can_lock_it_after() {
    let o = run("fn @gt.tramp.0(%blk: ptr) -> void {
entry:
  call void @gritrt_mutex_lock(@M)
  call void @gritrt_mutex_unlock(@M)
  ret void
}
fn @main() -> i64 {
entry:
  %box = call ptr @gritrt_alloc(i64 0)
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  call void @gritrt_mutex_lock(@M)
  call void @gritrt_mutex_unlock(@M)
  ret i64 i64 1
}
");
    assert_eq!(o, Outcome::Value(Some(1)));
}

#[test]
fn ok_a_worker_can_spawn_a_worker() {
    // tramp.0 đọc a = 5, cấp hộp mới chứa a + 1 rồi spawn tramp.1 (C += hộp) ⇒ C = 6
    let o = run("fn @gt.tramp.1(%blk: ptr) -> void {
entry:
  %a = load i64 %blk
  %o = atomicrmw add seq_cst i64 @C, %a
  ret void
}
fn @gt.tramp.0(%blk: ptr) -> void {
entry:
  %a = load i64 %blk
  %b = bin add i64 %a, i64 1
  %nb = call ptr @gritrt_alloc(i64 8)
  store i64 %b, %nb
  call void @gritrt_spawn(fn @gt.tramp.1, %nb)
  ret void
}
fn @main() -> i64 {
entry:
  %box = call ptr @gritrt_alloc(i64 8)
  store i64 i64 5, %box
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  %v = atomicload seq_cst i64 @C
  ret i64 %v
}
");
    assert_eq!(o, Outcome::Value(Some(6)));
}

// ---------------------------------------------------------------- D5: đối số `gritrt_spawn` phải là ĐẦU một hộp riêng chưa trao

#[test]
fn spawn_argument_that_is_a_stack_slot_is_ub() {
    ub_with(
        &format!(
            "{ADD0}fn @main() -> i64 {{
slot $s: {{i64}}
entry:
  store i64 i64 5, $s
  call void @gritrt_spawn(fn @gt.tramp.0, $s)
  ret i64 i64 0
}}
"
        ),
        "không phải hộp riêng",
    );
}

#[test]
fn spawn_argument_that_is_a_box_handed_twice_is_ub() {
    ub_with(
        &format!(
            "{ADD0}fn @main() -> i64 {{
entry:
  %box = call ptr @gritrt_alloc(i64 8)
  store i64 i64 5, %box
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  ret i64 i64 0
}}
"
        ),
        "không phải hộp riêng",
    );
}

#[test]
fn spawn_argument_pointing_into_the_middle_of_a_box_is_ub() {
    ub_with(
        &format!(
            "{ADD0}fn @main() -> i64 {{
entry:
  %box = call ptr @gritrt_alloc(i64 16)
  store i64 i64 5, %box
  %mid = fieldptr {{i64, i64}} %box, 1
  call void @gritrt_spawn(fn @gt.tramp.0, %mid)
  ret i64 i64 0
}}
"
        ),
        "không phải hộp riêng",
    );
}

#[test]
fn spawn_argument_that_is_null_or_a_global_is_ub() {
    for arg in ["null", "@C"] {
        ub_with(
            &format!(
                "{ADD0}fn @main() -> i64 {{
entry:
  call void @gritrt_spawn(fn @gt.tramp.0, {arg})
  ret i64 i64 0
}}
"
            ),
            "không phải hộp riêng",
        );
    }
}

/// Phòng thủ chiều sâu: module BỎ QUA verifier (từ GL1/V4-07 verifier đã từ chối G0113) mà đối số 0 của `gritrt_spawn` không phải `fn @…` thì
/// thông dịch vẫn là `Ub` ("đối số 0 phải là hằng `fn`").
#[test]
fn spawn_whose_first_argument_is_not_a_function_constant_is_ub() {
    let src = format!(
        "{HDR}fn @main() -> i64 {{
entry:
  %box = call ptr @gritrt_alloc(i64 8)
  call void @gritrt_spawn(%box, %box)
  ret i64 i64 0
}}
"
    );
    let m = gt_glir::parse(&src).expect("parse");
    let e = gt_glir::verify(&m);
    assert!(e.iter().any(|x| x.starts_with("G0113")), "GL1: {e:?}");
    match run_module(&m, "main", &[], 100_000) {
        Outcome::Ub(why) => assert!(why.contains("fn @"), "{why}"),
        other => panic!("cần Ub, được {other:?}"),
    }
}

#[test]
fn alloc_declared_with_the_wrong_signature_is_ub() {
    let src = "glir 1
declare @gritrt_alloc(i32) -> ptr
declare @gritrt_spawn(ptr, ptr) -> void
fn @main() -> i64 {
entry:
  %box = call ptr @gritrt_alloc(i32 8)
  ret i64 i64 0
}
";
    let m = gt_glir::parse(src).expect("parse");
    match run_module(&m, "main", &[], 1000) {
        Outcome::Ub(why) => assert!(why.contains("sai chữ ký"), "{why}"),
        other => panic!("cần Ub, được {other:?}"),
    }
}

// ---------------------------------------------------------------- D5: worker KHÔNG chạm ngăn xếp luồng tạo; luồng tạo KHÔNG chạm hộp sau khi trao

#[test]
fn worker_reading_a_slot_of_main_through_a_pointer_in_the_box_is_ub() {
    ub_with(
        "fn @gt.tramp.0(%blk: ptr) -> void {
entry:
  %p = load ptr %blk
  %v = load i64 %p
  ret void
}
fn @main() -> i64 {
slot $s: {i64}
entry:
  store i64 i64 5, $s
  %box = call ptr @gritrt_alloc(i64 8)
  store ptr $s, %box
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  ret i64 i64 0
}
",
        "ngăn xếp luồng tạo",
    );
}

#[test]
fn worker_writing_a_slot_of_main_through_a_pointer_in_the_box_is_ub() {
    ub_with(
        "fn @gt.tramp.0(%blk: ptr) -> void {
entry:
  %p = load ptr %blk
  store i64 i64 9, %p
  ret void
}
fn @main() -> i64 {
slot $s: {i64}
entry:
  store i64 i64 5, $s
  %box = call ptr @gritrt_alloc(i64 8)
  store ptr $s, %box
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  ret i64 i64 0
}
",
        "ngăn xếp luồng tạo",
    );
}

#[test]
fn worker_touching_a_slot_of_an_intermediate_live_frame_is_ub() {
    // main → mid (có slot $t, spawn ở đây): $t thuộc khung ĐANG SỐNG của luồng tạo
    ub_with(
        "fn @gt.tramp.0(%blk: ptr) -> void {
entry:
  %p = load ptr %blk
  %v = load i64 %p
  ret void
}
fn @mid() -> i64 {
slot $t: {i64}
entry:
  store i64 i64 5, $t
  %box = call ptr @gritrt_alloc(i64 8)
  store ptr $t, %box
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  ret i64 i64 0
}
fn @main() -> i64 {
entry:
  %r = call i64 @mid()
  ret i64 %r
}
",
        "ngăn xếp luồng tạo",
    );
}

#[test]
fn worker_reading_an_unwritten_box_is_a_plain_ub() {
    // worker đọc hộp CHƯA GHI ⇒ `Ub` thường ("đọc byte chưa ghi"), KHÔNG phải lỗi "luồng tạo" (bắt đột biến bỏ `store` vào hộp)
    ub_with(
        &format!(
            "{ADD0}fn @main() -> i64 {{
entry:
  %box = call ptr @gritrt_alloc(i64 8)
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  ret i64 i64 0
}}
"
        ),
        "chưa ghi",
    );
}

#[test]
fn grandchild_touching_the_childs_slot_is_ub() {
    ub_with(
        "fn @gt.tramp.1(%blk: ptr) -> void {
entry:
  %p = load ptr %blk
  %v = load i64 %p
  ret void
}
fn @gt.tramp.0(%blk: ptr) -> void {
slot $t: {i64}
entry:
  store i64 i64 5, $t
  %nb = call ptr @gritrt_alloc(i64 8)
  store ptr $t, %nb
  call void @gritrt_spawn(fn @gt.tramp.1, %nb)
  ret void
}
fn @main() -> i64 {
entry:
  %box = call ptr @gritrt_alloc(i64 0)
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  ret i64 i64 0
}
",
        "ngăn xếp luồng tạo",
    );
}

#[test]
fn main_reading_the_box_after_spawn_is_ub() {
    ub_with(
        &format!(
            "{ADD0}fn @main() -> i64 {{
entry:
  %box = call ptr @gritrt_alloc(i64 8)
  store i64 i64 5, %box
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  %v = load i64 %box
  ret i64 %v
}}
"
        ),
        "giải phóng",
    );
}

#[test]
fn main_writing_the_box_after_spawn_is_ub() {
    ub_with(
        &format!(
            "{ADD0}fn @main() -> i64 {{
entry:
  %box = call ptr @gritrt_alloc(i64 8)
  store i64 i64 5, %box
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  store i64 i64 6, %box
  ret i64 i64 0
}}
"
        ),
        "giải phóng",
    );
}

// ---------------------------------------------------------------- D5: khoá

#[test]
fn worker_locking_a_cell_main_holds_is_unmodeled_not_ub() {
    let o = run("fn @gt.tramp.0(%blk: ptr) -> void {
entry:
  call void @gritrt_mutex_lock(@M)
  ret void
}
fn @main() -> i64 {
entry:
  call void @gritrt_mutex_lock(@M)
  %box = call ptr @gritrt_alloc(i64 0)
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  ret i64 i64 0
}
");
    match o {
        Outcome::Unmodeled(m) => assert!(m.contains("khoá do luồng tạo giữ"), "{m}"),
        other => panic!("cần Unmodeled, được {other:?}"),
    }
}

#[test]
fn a_worker_locking_the_same_cell_twice_is_still_a_plain_ub_deadlock() {
    ub_with(
        "fn @gt.tramp.0(%blk: ptr) -> void {
entry:
  call void @gritrt_mutex_lock(@M)
  call void @gritrt_mutex_lock(@M)
  ret void
}
fn @main() -> i64 {
entry:
  %box = call ptr @gritrt_alloc(i64 0)
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  ret i64 i64 0
}
",
        "khoá đang giữ",
    );
}

// ---------------------------------------------------------------- kết quả của worker là kết quả của cả lần chạy

#[test]
fn worker_abort_exit_ub_and_fuel_end_the_whole_run() {
    let body = |worker: &str| {
        format!(
            "fn @gt.tramp.0(%blk: ptr) -> void {{
entry:
{worker}
}}
fn @main() -> i64 {{
entry:
  %box = call ptr @gritrt_alloc(i64 0)
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  ret i64 i64 77
}}
"
        )
    };
    assert_eq!(
        run(&body("  abort unreachable")),
        Outcome::Abort("unreachable".into())
    );
    assert_eq!(
        run(&body(
            "  call void @gritrt_exit(i32 3)\n  abort unreachable"
        )),
        Outcome::Exit(3)
    );
    assert!(matches!(
        run(&body("  %v = load i64 null\n  ret void")),
        Outcome::Ub(_)
    ));
    assert_eq!(
        run(&body("  br spin\nspin:\n  br spin")),
        Outcome::OutOfFuel
    );
}

#[test]
fn alloc_beyond_the_slot_cap_is_a_resource_limit_not_a_verdict() {
    let o = run("fn @main() -> i64 {
entry:
  %box = call ptr @gritrt_alloc(i64 4294967296)
  ret i64 i64 0
}
");
    assert_eq!(o, Outcome::OutOfFuel);
}

// ---------------------------------------------------------------- duyệt diff S10/S11 (Opus 2026-12-04): FB-S10a/b/c

/// bước đệm 2: đọc con trỏ trong hộp, cộng `*p` vào `C`
const DEREF2: &str = "fn @gt.tramp.2(%blk: ptr) -> void {
entry:
  %p = load ptr %blk
  %v = load i64 %p
  %o = atomicrmw add seq_cst i64 @C, %v
  ret void
}
";

#[test]
fn worker_writing_the_entry_callers_reference_is_ub_fb_s10a() {
    // FB-S10a: vùng `Arg::Ref` là NGĂN XẾP của người gọi hàm vào (luồng tạo) — worker ghi vào đó qua con trỏ trong hộp ⇒ đua ở exe ⇒ `Ub` như slot
    let src = format!(
        "{HDR}fn @gt.tramp.2(%blk: ptr) -> void {{
entry:
  %p = load ptr %blk
  store i64 i64 9, %p
  ret void
}}
fn @f(%p: ptr) -> i64 {{
entry:
  %box = call ptr @gritrt_alloc(i64 8)
  store ptr %p, %box
  call void @gritrt_spawn(fn @gt.tramp.2, %box)
  ret i64 i64 0
}}
"
    );
    let m = gt_glir::parse(&src).expect("parse");
    assert!(gt_glir::verify(&m).is_empty(), "{:?}", gt_glir::verify(&m));
    let (o, _) = run_module_refs(&m, "f", &[Arg::Ref(vec![Some(0); 8])], 100_000);
    match o {
        Outcome::Ub(m) => assert!(m.contains("ngăn xếp luồng tạo"), "{m}"),
        other => panic!("cần Ub (worker chạm vùng người gọi), được {other:?}"),
    }
}

#[test]
fn ok_a_heap_block_moved_through_the_box_is_used_and_freed_by_the_worker() {
    // chuyển quyền sở hữu hợp lệ (như `Owned<T>` trong A): worker đọc rồi trả khối; luồng tạo không chạm lại ⇒ C = 4
    let o = run("fn @gt.tramp.3(%blk: ptr) -> void {
entry:
  %p = load ptr %blk
  %v = load i64 %p
  %o = atomicrmw add seq_cst i64 @C, %v
  call void @gritrt_heap_free(%p, i64 8, i64 8)
  ret void
}
fn @main() -> i64 {
entry:
  %h = call ptr @gritrt_heap_alloc(i64 8, i64 8)
  store i64 i64 4, %h
  %box = call ptr @gritrt_alloc(i64 8)
  store ptr %h, %box
  call void @gritrt_spawn(fn @gt.tramp.3, %box)
  %v = atomicload seq_cst i64 @C
  ret i64 %v
}
");
    assert_eq!(o, Outcome::Value(Some(4)));
}

#[test]
fn main_reading_a_heap_block_it_moved_into_the_box_is_ub_fb_s10b() {
    // FB-S10b: khối heap đi qua hộp thuộc về worker; luồng tạo đọc lại ⇒ đua ở exe (không `join`) ⇒ `Ub`
    ub_with(
        &format!(
            "{DEREF2}fn @main() -> i64 {{
entry:
  %h = call ptr @gritrt_heap_alloc(i64 8, i64 8)
  store i64 i64 4, %h
  %box = call ptr @gritrt_alloc(i64 8)
  store ptr %h, %box
  call void @gritrt_spawn(fn @gt.tramp.2, %box)
  %v = load i64 %h
  ret i64 %v
}}
"
        ),
        "chuyển cho worker",
    );
}

#[test]
fn main_freeing_a_heap_block_it_moved_into_the_box_is_ub_fb_s10b() {
    ub_with(
        &format!(
            "{DEREF2}fn @main() -> i64 {{
entry:
  %h = call ptr @gritrt_heap_alloc(i64 8, i64 8)
  store i64 i64 4, %h
  %box = call ptr @gritrt_alloc(i64 8)
  store ptr %h, %box
  call void @gritrt_spawn(fn @gt.tramp.2, %box)
  call void @gritrt_heap_free(%h, i64 8, i64 8)
  ret i64 i64 0
}}
"
        ),
        "chuyển cho worker",
    );
}

#[test]
fn main_spawning_a_box_it_moved_into_another_box_is_ub_fb_s10b() {
    // hộp b2 (chưa trao) đi qua hộp b1 ⇒ thuộc worker 1; luồng tạo trao b2 cho worker 2 ⇒ hai luồng cùng sở hữu ⇒ `Ub`
    ub_with(
        "fn @gt.tramp.4(%blk: ptr) -> void {
entry:
  ret void
}
fn @main() -> i64 {
entry:
  %b1 = call ptr @gritrt_alloc(i64 8)
  %b2 = call ptr @gritrt_alloc(i64 8)
  store ptr %b2, %b1
  call void @gritrt_spawn(fn @gt.tramp.4, %b1)
  call void @gritrt_spawn(fn @gt.tramp.4, %b2)
  ret i64 i64 0
}
",
        "chuyển cho worker",
    );
}

#[test]
fn worker_reading_an_arena_region_of_main_through_the_box_is_ub_fb_s10b() {
    // vùng Arena của luồng tạo (tham chiếu `&'a T` không `Send`) không chuyển được qua hộp ⇒ worker chạm ⇒ `Ub`
    ub_with(
        &format!(
            "{DEREF2}fn @main() -> i64 {{
entry:
  %a = call i32 @gritrt_arena_new()
  %r = call ptr @gritrt_arena_alloc(%a, i64 8, i64 8)
  store i64 i64 3, %r
  %box = call ptr @gritrt_alloc(i64 8)
  store ptr %r, %box
  call void @gritrt_spawn(fn @gt.tramp.2, %box)
  ret i64 i64 0
}}
"
        ),
        "ngăn xếp luồng tạo",
    );
}

#[test]
fn worker_unlocking_a_cell_main_holds_is_ub_fb_s10c() {
    // FB-S10c: mở khoá ô do luồng KHÁC giữ phá loại trừ tương hỗ ở exe (runtime không kiểm chủ) ⇒ `Ub`, không được chạy tiếp
    ub_with(
        "fn @gt.tramp.0(%blk: ptr) -> void {
entry:
  call void @gritrt_mutex_unlock(@M)
  ret void
}
fn @main() -> i64 {
entry:
  call void @gritrt_mutex_lock(@M)
  %box = call ptr @gritrt_alloc(i64 0)
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  call void @gritrt_mutex_unlock(@M)
  ret i64 i64 0
}
",
        "không do luồng này giữ",
    );
}

#[test]
fn worker_ending_while_holding_a_lock_is_ub_fb_s10c() {
    ub_with(
        "fn @gt.tramp.0(%blk: ptr) -> void {
entry:
  call void @gritrt_mutex_lock(@M)
  ret void
}
fn @main() -> i64 {
entry:
  %box = call ptr @gritrt_alloc(i64 0)
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  ret i64 i64 0
}
",
        "còn giữ khoá",
    );
}

// ---------------------------------------------------------------- S14 (đột biến spawn, 2026-12-04): ca giết mutant sống

/// bước đệm: đọc con trỏ trong hộp rồi cộng `*p` vào `C`
const DEREF4: &str = "fn @gt.tramp.4(%blk: ptr) -> void {
entry:
  %p = load ptr %blk
  %v = load i64 %p
  %o = atomicrmw add seq_cst i64 @C, %v
  ret void
}
";

#[test]
fn ok_a_box_holding_a_null_pointer_and_a_heap_pointer_hands_the_block_over() {
    // hộp {ptr H, ptr null}: duyệt vùng tới được từ hộp PHẢI bỏ qua con trỏ null (không chỉ mục `mem[null]`) và PHẢI đi tiếp tới H (không dừng ở null)
    let o = run(&format!(
        "{DEREF4}fn @main() -> i64 {{
entry:
  %h = call ptr @gritrt_heap_alloc(i64 8, i64 8)
  store i64 i64 6, %h
  %box = call ptr @gritrt_alloc(i64 16)
  store ptr %h, %box
  %q = indexptr i8 %box, i64 8
  store ptr null, %q
  call void @gritrt_spawn(fn @gt.tramp.4, %box)
  %v = atomicload seq_cst i64 @C
  ret i64 %v
}}
"
    ));
    assert_eq!(o, Outcome::Value(Some(6)));
}

#[test]
fn ok_a_heap_block_reachable_from_a_static_is_shared_with_the_worker() {
    // `@P` (static) giữ con trỏ tới khối heap ⇒ khối CHIA SẺ (như khối heap của `■ Mutex`): worker đọc được qua `@P` dù khối không đi qua hộp
    let o = run("fn @gt.tramp.5(%blk: ptr) -> void {
entry:
  %p = load ptr @P
  %v = load i64 %p
  %o = atomicrmw add seq_cst i64 @C, %v
  ret void
}
fn @main() -> i64 {
entry:
  %h = call ptr @gritrt_heap_alloc(i64 8, i64 8)
  store i64 i64 9, %h
  store ptr %h, @P
  %box = call ptr @gritrt_alloc(i64 8)
  store i64 i64 1, %box
  call void @gritrt_spawn(fn @gt.tramp.5, %box)
  %v = atomicload seq_cst i64 @C
  ret i64 %v
}
");
    assert_eq!(o, Outcome::Value(Some(9)));
}

#[test]
fn ok_a_block_moved_through_the_box_and_published_by_the_worker_to_a_static_stays_usable() {
    // worker gửi khối đã nhận vào `@P` (CHIA SẺ): phần đó KHÔNG bị coi là đã chuyển — luồng tạo đọc lại qua `@P` được (ADR §11 điểm 2)
    let o = run("fn @gt.tramp.6(%blk: ptr) -> void {
entry:
  %p = load ptr %blk
  store ptr %p, @P
  ret void
}
fn @main() -> i64 {
entry:
  %h = call ptr @gritrt_heap_alloc(i64 8, i64 8)
  store i64 i64 7, %h
  %box = call ptr @gritrt_alloc(i64 8)
  store ptr %h, %box
  call void @gritrt_spawn(fn @gt.tramp.6, %box)
  %q = load ptr @P
  %v = load i64 %q
  ret i64 %v
}
");
    assert_eq!(o, Outcome::Value(Some(7)));
}

#[test]
fn ok_the_creator_uses_its_own_heap_block_after_the_worker_when_it_was_not_given_away() {
    // khối của luồng tạo không đi qua hộp bị cấm TRONG lúc worker chạy, rồi phải được mở lại khi worker xong
    let o = run("fn @gt.tramp.8(%blk: ptr) -> void {
entry:
  ret void
}
fn @main() -> i64 {
entry:
  %h = call ptr @gritrt_heap_alloc(i64 8, i64 8)
  store i64 i64 3, %h
  %box = call ptr @gritrt_alloc(i64 8)
  store i64 i64 1, %box
  call void @gritrt_spawn(fn @gt.tramp.8, %box)
  %v = load i64 %h
  ret i64 %v
}
");
    assert_eq!(o, Outcome::Value(Some(3)));
}

#[test]
fn main_locking_a_cell_of_a_block_it_moved_into_the_box_is_ub() {
    // khối đã chuyển cho worker là "đã giải phóng" với luồng tạo ở MỌI đường truy cập, kể cả khoá (ô khoá nằm trong khối)
    ub_with(
        "fn @gt.tramp.7(%blk: ptr) -> void {
entry:
  ret void
}
fn @main() -> i64 {
entry:
  %h = call ptr @gritrt_heap_alloc(i64 8, i64 8)
  store i64 i64 0, %h
  %box = call ptr @gritrt_alloc(i64 8)
  store ptr %h, %box
  call void @gritrt_spawn(fn @gt.tramp.7, %box)
  call void @gritrt_mutex_lock(%h)
  ret i64 i64 0
}
",
        "khoá",
    );
}

#[test]
fn worker_touching_a_slot_allocated_after_an_earlier_callee_returned_is_ub() {
    // vùng của hàm đã trả về (đã giải phóng) đứng TRƯỚC slot của `mid` trong bộ nhớ: duyệt vùng phải đi tiếp qua nó và vẫn cấm slot của `mid`
    ub_with(
        &format!(
            "{DEREF2}fn @helper() -> i64 {{
slot $z: i64
entry:
  store i64 i64 1, $z
  ret i64 i64 0
}}
fn @mid() -> i64 {{
slot $t: i64
entry:
  store i64 i64 5, $t
  %box = call ptr @gritrt_alloc(i64 8)
  store ptr $t, %box
  call void @gritrt_spawn(fn @gt.tramp.2, %box)
  ret i64 i64 0
}}
fn @main() -> i64 {{
entry:
  %a = call i64 @helper()
  %r = call i64 @mid()
  ret i64 %r
}}
"
        ),
        "ngăn xếp luồng tạo",
    );
}

#[test]
fn alloc_at_exactly_the_slot_cap_runs_and_one_byte_more_is_a_resource_limit() {
    let at = |n: u64| {
        run(&format!(
            "fn @main() -> i64 {{
entry:
  %box = call ptr @gritrt_alloc(i64 {n})
  ret i64 i64 5
}}
"
        ))
    };
    assert_eq!(at(gt_glir::interp::MAX_SLOT_BYTES), Outcome::Value(Some(5)));
    assert_eq!(at(gt_glir::interp::MAX_SLOT_BYTES + 1), Outcome::OutOfFuel);
}

// ---- nhánh phòng thủ của thông dịch khi module KHÔNG qua verifier (chỉ tới được ở đây): mỗi cái PHẢI là `Ub` có lý do, không "chạy tiếp"

fn ub_unverified(src: &str, why: &str) {
    let m = gt_glir::parse(src).expect("parse");
    match run_module(&m, "main", &[], 10_000) {
        Outcome::Ub(m) => assert!(m.contains(why), "Ub nhưng lý do khác: {m} (cần `{why}`)"),
        other => panic!("cần Ub chứa `{why}`, được {other:?}"),
    }
}

#[test]
fn spawn_declared_with_the_wrong_signature_is_ub() {
    ub_unverified(
        "glir 1
declare @gritrt_alloc(i64) -> ptr
declare @gritrt_spawn(ptr) -> void
fn @gt.tramp.0(%blk: ptr) -> void {
entry:
  ret void
}
fn @main() -> i64 {
entry:
  %box = call ptr @gritrt_alloc(i64 8)
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  ret i64 i64 0
}
",
        "sai chữ ký",
    );
}

#[test]
fn spawning_a_function_that_is_not_in_the_module_is_ub() {
    ub_unverified(
        "glir 1
declare @gritrt_alloc(i64) -> ptr
declare @gritrt_spawn(ptr, ptr) -> void
fn @main() -> i64 {
entry:
  %box = call ptr @gritrt_alloc(i64 8)
  call void @gritrt_spawn(fn @gt.tramp.9, %box)
  ret i64 i64 0
}
",
        "không có trong module",
    );
}

#[test]
fn a_worker_that_returns_a_value_is_ub() {
    ub_unverified(
        "glir 1
declare @gritrt_alloc(i64) -> ptr
declare @gritrt_spawn(ptr, ptr) -> void
fn @gt.tramp.0(%blk: ptr) -> i64 {
entry:
  ret i64 i64 5
}
fn @main() -> i64 {
entry:
  %box = call ptr @gritrt_alloc(i64 8)
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  ret i64 i64 0
}
",
        "thay vì void",
    );
}

#[test]
fn a_function_constant_anywhere_but_spawn_argument_zero_is_ub() {
    ub_unverified(
        "glir 1
fn @gt.tramp.0(%blk: ptr) -> void {
entry:
  ret void
}
fn @main() -> i64 {
slot $s: ptr
entry:
  store ptr fn @gt.tramp.0, $s
  ret i64 i64 0
}
",
        "chỉ hợp lệ làm đối số 0",
    );
}

#[test]
fn a_user_function_named_like_the_runtime_spawn_is_an_ordinary_call() {
    // module định nghĩa `fn @gritrt_spawn` ⇒ KHÔNG phải runtime: lời gọi chạy thân của nó (không đi qua mô hình spawn)
    let m = gt_glir::parse(
        "glir 1
fn @gritrt_spawn(%a: ptr, %b: ptr) -> void {
entry:
  ret void
}
fn @main() -> i64 {
entry:
  call void @gritrt_spawn(null, null)
  ret i64 i64 3
}
",
    )
    .expect("parse");
    assert_eq!(run_module(&m, "main", &[], 10_000), Outcome::Value(Some(3)));
}

#[test]
fn ok_a_read_only_region_passed_through_the_box_stays_readable_by_both() {
    // vùng chỉ-đọc động (argv) không thuộc ai: worker đọc qua hộp được và luồng tạo vẫn đọc được sau đó (không bị coi là đã chuyển)
    let src = format!(
        "{HDR}declare @gritrt_arg_ptr(i64) -> ptr
fn @gt.tramp.3(%blk: ptr) -> void {{
entry:
  %p = load ptr %blk
  %b = load i8 %p
  %z = cast zext i8 %b to i64
  %o = atomicrmw add seq_cst i64 @C, %z
  ret void
}}
fn @main() -> i64 {{
entry:
  %p = call ptr @gritrt_arg_ptr(i64 0)
  %box = call ptr @gritrt_alloc(i64 8)
  store ptr %p, %box
  call void @gritrt_spawn(fn @gt.tramp.3, %box)
  %b = load i8 %p
  %z = cast zext i8 %b to i64
  %c = atomicload seq_cst i64 @C
  %r = bin add i64 %c, %z
  ret i64 %r
}}
"
    );
    let m = gt_glir::parse(&src).expect("parse");
    assert!(gt_glir::verify(&m).is_empty(), "{:?}", gt_glir::verify(&m));
    let io = gt_glir::interp::IoFixture {
        argv: vec![b"prog".to_vec()],
        ..gt_glir::interp::IoFixture::default()
    };
    let (o, _, _) = gt_glir::interp::run_module_io(&m, "main", &[], 100_000, &io);
    // 'p' = 112: worker cộng 112 vào C, luồng tạo đọc lại 112 ⇒ 224
    assert_eq!(o, Outcome::Value(Some(224)));
}

// ---------------------------------------------------------------- duyệt S13/S14 (ADR-P2-13 §12): giết mutant `interp.rs` `exec` `min → max`

#[test]
fn a_callee_returning_a_heap_block_it_allocated_keeps_the_block_alive() {
    // khung con cấp khối heap rồi trả con trỏ: khi khung kết thúc chỉ SLOT của nó bị giải phóng, khối heap phải sống (đột biến `.min(mem.len())` → `.max`
    // đánh dấu đã giải phóng mọi vùng do hàm con cấp ⇒ `Ub` giả). Không cần `spawn`: lỗ của bộ test lô `3fb4ef8dcd70`.
    let o = run("fn @mk() -> ptr {
entry:
  %h = call ptr @gritrt_heap_alloc(i64 8, i64 8)
  store i64 i64 7, %h
  ret ptr %h
}
fn @main() -> i64 {
entry:
  %p = call ptr @mk()
  %v = load i64 %p
  ret i64 %v
}
");
    assert_eq!(o, Outcome::Value(Some(7)));
}

// ---------------------------------------------------------------- FB-S14a (duyệt ADR-P2-13 §12 mục (4)): vùng NGĂN XẾP/hộp lưu vào static không thành CHIA SẺ

#[test]
fn worker_writing_a_stack_slot_of_main_published_in_a_static_is_ub_fb_s14a() {
    // (a) slot `$s` của `main` (khung đang sống) lưu vào `@P`; worker ghi qua `@P`. Slot thuộc NGĂN XẾP (D5′ §11 điểm 2) ⇒ cấm khi worker chạy dù có con trỏ
    // từ static: exe — worker ghi ngăn xếp `main` song song ⇒ đua.
    ub_with(
        "fn @gt.tramp.0(%blk: ptr) -> void {
entry:
  %p = load ptr @P
  store i64 i64 9, %p
  ret void
}
fn @main() -> i64 {
slot $s: {i64}
entry:
  store i64 i64 5, $s
  store ptr $s, @P
  %box = call ptr @gritrt_alloc(i64 8)
  store i64 i64 1, %box
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  %v = load i64 $s
  ret i64 %v
}
",
        "ngăn xếp luồng tạo",
    );
}

#[test]
fn worker_reading_an_arena_region_of_main_published_in_a_static_is_ub_fb_s14a() {
    // (c) vùng Arena của `main` lưu vào `@P` (tham chiếu `&'a T` không `Send`): worker đọc qua `@P` ⇒ cấm
    ub_with(
        "fn @gt.tramp.0(%blk: ptr) -> void {
entry:
  %p = load ptr @P
  %v = load i64 %p
  ret void
}
fn @main() -> i64 {
entry:
  %a = call i32 @gritrt_arena_new()
  %r = call ptr @gritrt_arena_alloc(%a, i64 8, i64 8)
  store i64 i64 3, %r
  store ptr %r, @P
  %box = call ptr @gritrt_alloc(i64 8)
  store i64 i64 1, %box
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  ret i64 i64 0
}
",
        "ngăn xếp luồng tạo",
    );
}

#[test]
fn main_writing_the_box_after_spawn_when_the_box_is_also_published_in_a_static_is_ub_fb_s14a() {
    // (b) hộp cũng nằm trong `@P`: vẫn là hộp ĐÃ CHUYỂN cho worker ⇒ luồng tạo ghi lại sau spawn ⇒ `Ub` (exe: đua với worker đọc hộp)
    ub_with(
        "fn @gt.tramp.0(%blk: ptr) -> void {
entry:
  %v = load i64 %blk
  ret void
}
fn @main() -> i64 {
entry:
  %box = call ptr @gritrt_alloc(i64 8)
  store ptr %box, @P
  store i64 i64 1, %box
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  store i64 i64 2, %box
  %v = load i64 %box
  ret i64 %v
}
",
        "chuyển cho worker",
    );
}

#[test]
fn main_using_a_heap_block_it_moved_when_a_stack_slot_in_a_static_also_points_to_it_is_ub_fb_s14a()
{
    // `@P → $s → h` và hộp → `h`: `h` đi qua hộp sang worker; con trỏ từ slot ngăn xếp (không phải CHIA SẺ) không giữ `h` lại cho luồng tạo ⇒ sau spawn dùng `h` là `Ub`
    // (giết đột biến tay: `shared_after` tính không có vùng ngăn xếp)
    ub_with(
        "fn @gt.tramp.0(%blk: ptr) -> void {
entry:
  ret void
}
fn @main() -> i64 {
slot $s: ptr
entry:
  %h = call ptr @gritrt_heap_alloc(i64 8, i64 8)
  store i64 i64 4, %h
  store ptr %h, $s
  store ptr $s, @P
  %box = call ptr @gritrt_alloc(i64 8)
  store ptr %h, %box
  call void @gritrt_spawn(fn @gt.tramp.0, %box)
  %q = load ptr $s
  %v = load i64 %q
  ret i64 %v
}
",
        "chuyển cho worker",
    );
}
