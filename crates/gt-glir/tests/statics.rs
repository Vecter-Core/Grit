//! ADR-P2-02 Q8 — biến toàn cục GHI ĐƯỢC (`static @S = T init @f`) trong thông dịch GLIR: mọi static được khởi tạo MỘT lần, theo thứ tự
//! khai báo, TRƯỚC hàm được gọi (như `gt_entry` của codegen gọi hàm khởi tạo trước `main`); vùng của static ghi được, căn lề theo kiểu;
//! đọc static chưa khởi tạo (module bỏ qua verifier) là `Ub`; global chuỗi vẫn chỉ-đọc.
use gt_glir::interp::{Outcome, run_module};

fn sample(name: &str) -> String {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/glir/pass")
        .join(name);
    std::fs::read_to_string(p).expect("đọc mẫu")
}

fn verified(src: &str) -> gt_glir::Module {
    let m = gt_glir::parse(src).expect("parse");
    assert!(gt_glir::verify(&m).is_empty(), "{:?}", gt_glir::verify(&m));
    m
}

/// Khởi tạo theo thứ tự (`@B` đọc `@A` đã khởi tạo), MỘT lần mỗi lần chạy (`@twice` thấy tác dụng của lời gọi đầu), nguyên tử + khoá trên static
/// (vùng căn lề theo kiểu: `atomicrmw i32` đòi căn 4, ô khoá đòi căn 8).
#[test]
fn statics_are_initialised_once_in_order_before_the_called_function() {
    let m = verified(&sample("static_init.glir"));
    assert_eq!(
        run_module(&m, "bump", &[1], 10_000),
        Outcome::Value(Some(82))
    );
    assert_eq!(
        run_module(&m, "twice", &[], 10_000),
        Outcome::Value(Some(123))
    );
    // mỗi lần chạy là một tiến trình mới: khởi tạo lại từ đầu
    assert_eq!(
        run_module(&m, "bump", &[2], 10_000),
        Outcome::Value(Some(82))
    );
}

/// Khởi tạo chạy TRƯỚC hàm được gọi kể cả khi hàm không chạm static (như exe: hàm khởi tạo chạy trong `gt_entry` trước `main`):
/// abort trong khởi tạo là kết quả của lần chạy.
#[test]
fn an_abort_in_a_static_initialiser_is_the_outcome_of_the_run() {
    let m = verified(
        "glir 1
static @A = i8 init @a.init
fn @a.init() -> i8 {
entry:
  abort overflow
}
fn @f() -> i32 {
entry:
  ret i32 i32 7
}
",
    );
    assert_eq!(
        run_module(&m, "f", &[], 1000),
        Outcome::Abort("overflow".into())
    );
}

/// Phòng thủ chiều sâu: module BỎ QUA verifier (G0112) đọc static chưa khởi tạo ⇒ `Ub` (không phải 0 như global `zeroinitializer` của LLVM).
#[test]
fn reading_a_static_before_its_initialiser_ran_is_ub() {
    let m = gt_glir::parse(
        "glir 1
static @A = i32 init @a.init
static @B = i32 init @b.init
fn @a.init() -> i32 {
entry:
  %v = load i32 @B
  ret i32 %v
}
fn @b.init() -> i32 {
entry:
  ret i32 i32 1
}
fn @f() -> i32 {
entry:
  ret i32 i32 0
}
",
    )
    .expect("parse");
    assert!(
        gt_glir::verify(&m).iter().any(|e| e.starts_with("G0112")),
        "{:?}",
        gt_glir::verify(&m)
    );
    assert!(matches!(run_module(&m, "f", &[], 1000), Outcome::Ub(_)));
}

/// Static ghi được, global chuỗi KHÔNG (vẫn chỉ-đọc dù module có static).
#[test]
fn statics_are_writable_but_string_globals_stay_read_only() {
    let m = verified(
        "glir 1
global @s = 41
static @A = i64 init @a.init
fn @a.init() -> i64 {
entry:
  ret i64 i64 5
}
fn @w() -> i64 {
entry:
  store i64 i64 9, @A
  %v = load i64 @A
  ret i64 %v
}
fn @ws() -> i8 {
entry:
  store i8 i8 66, @s
  ret i8 i8 0
}
",
    );
    assert_eq!(run_module(&m, "w", &[], 1000), Outcome::Value(Some(9)));
    assert!(matches!(run_module(&m, "ws", &[], 1000), Outcome::Ub(_)));
}

/// Hết nhiên liệu trong khởi tạo ⇒ `OutOfFuel` (nhiên liệu dùng chung với hàm được gọi).
#[test]
fn initialisers_consume_the_same_fuel() {
    let m = verified(
        "glir 1
static @A = i32 init @a.init
fn @a.init() -> i32 {
entry:
  br l
l:
  br l
}
fn @f() -> i32 {
entry:
  ret i32 i32 1
}
",
    );
    assert_eq!(run_module(&m, "f", &[], 500), Outcome::OutOfFuel);
}

/// G0309 riêng cho TYPE của static (không lẫn với G0309 của kiểu trả về/slot): static có kiểu cỡ tràn `u64` bị báo ĐÍCH DANH.
#[test]
fn a_static_whose_type_overflows_is_reported_against_the_static_g0309() {
    let m = gt_glir::parse(
        "glir 1
static @A = [18446744073709551615 x i64] init @a.init
fn @a.init() -> [18446744073709551615 x i64] {
entry:
  abort overflow
}
",
    )
    .expect("parse");
    assert!(
        gt_glir::verify(&m)
            .iter()
            .any(|e| e.starts_with("G0309: static `@A`")),
        "{:?}",
        gt_glir::verify(&m)
    );
}

/// Trần vùng static của thông dịch (`MAX_SLOT_BYTES` = 4 MiB): vừa đúng trần thì CHẠY khởi tạo (ở đây abort), quá trần ⇒ `OutOfFuel`
/// TRƯỚC khi chạy khởi tạo (khởi tạo là `abort` ⇒ nếu trần không áp, kết quả sẽ là `Abort`).
#[test]
fn the_static_region_is_capped_like_a_slot() {
    let at_cap = format!(
        "glir 1
static @A = [{} x i8] init @a.init
fn @a.init() -> [{} x i8] {{
entry:
  abort overflow
}}
fn @f() -> i32 {{
entry:
  ret i32 i32 0
}}
",
        gt_glir::interp::MAX_SLOT_BYTES,
        gt_glir::interp::MAX_SLOT_BYTES
    );
    let over = at_cap.replace(
        &gt_glir::interp::MAX_SLOT_BYTES.to_string(),
        &(gt_glir::interp::MAX_SLOT_BYTES + 1).to_string(),
    );
    assert_eq!(
        run_module(&verified(&at_cap), "f", &[], 1000),
        Outcome::Abort("overflow".into())
    );
    assert_eq!(
        run_module(&verified(&over), "f", &[], 1000),
        Outcome::OutOfFuel
    );
}

/// Phòng thủ chiều sâu: module BỎ QUA verifier (G0111) có hàm khởi tạo sai chữ ký (có tham số, hoặc trả sai kiểu) ⇒ `Ub`, không chạy.
#[test]
fn an_initialiser_with_the_wrong_signature_is_ub_when_the_verifier_is_bypassed() {
    for src in [
        "glir 1
static @A = i32 init @a.init
fn @a.init(%x: i32) -> i32 {
entry:
  ret i32 %x
}
fn @f() -> i32 {
entry:
  ret i32 i32 0
}
",
        "glir 1
static @A = i32 init @a.init
fn @a.init() -> i64 {
entry:
  ret i64 i64 1
}
fn @f() -> i32 {
entry:
  ret i32 i32 0
}
",
    ] {
        let m = gt_glir::parse(src).expect("parse");
        assert!(
            gt_glir::verify(&m).iter().any(|e| e.starts_with("G0111")),
            "{:?}",
            gt_glir::verify(&m)
        );
        match run_module(&m, "f", &[], 1000) {
            Outcome::Ub(w) => assert!(w.contains("sai chữ ký"), "{w}"),
            o => panic!("kỳ vọng Ub sai chữ ký, có {o:?}"),
        }
    }
}

/// Static kiểu `f64` và kiểu con trỏ: giá trị khởi tạo được ghi đúng vùng (f64 theo mẫu bit; con trỏ giữ nguồn gốc nên đọc qua nó được).
#[test]
fn f64_and_pointer_statics_keep_their_initial_values() {
    let m = verified(
        "glir 1
global @g = 41
static @F = f64 init @f.init
static @P = ptr init @p.init
fn @f.init() -> f64 {
entry:
  ret f64 f64 0x4000000000000000
}
fn @p.init() -> ptr {
entry:
  ret ptr @g
}
fn @bits() -> i64 {
entry:
  %v = load f64 @F
  %b = cast bitcast f64 %v to i64
  ret i64 %b
}
fn @viaptr() -> i8 {
entry:
  %p = load ptr @P
  %v = load i8 %p
  ret i8 %v
}
",
    );
    assert_eq!(
        run_module(&m, "bits", &[], 1000),
        Outcome::Value(Some(0x4000_0000_0000_0000))
    );
    assert_eq!(
        run_module(&m, "viaptr", &[], 1000),
        Outcome::Value(Some(0x41))
    );
}

/// Kết quả cấp cao nhất là giá trị tổng hợp có MỘT phần là con trỏ (không phải mọi byte): vẫn là `Ub` (con trỏ không thoát ra ngoài lần chạy).
#[test]
fn a_top_level_aggregate_result_holding_a_pointer_is_ub() {
    let m = verified(
        "glir 1
global @g = 41
fn @f() -> {ptr, i32} {
slot $t: {ptr, i32}
entry:
  %p0 = fieldptr {ptr, i32} $t, 0
  store ptr @g, %p0
  %p1 = fieldptr {ptr, i32} $t, 1
  store i32 i32 5, %p1
  %r = load {ptr, i32} $t
  ret {ptr, i32} %r
}
",
    );
    assert!(matches!(run_module(&m, "f", &[], 1000), Outcome::Ub(_)));
}
