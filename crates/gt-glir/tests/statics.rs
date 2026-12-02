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
