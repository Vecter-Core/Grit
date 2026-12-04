//! ADR-P2-13 §13.2 S17: mô hình THUẦN của `gritrt_bytes_eq(ap, an, bp, bn) -> i32` trong thông dịch GLIR, theo cột ngữ nghĩa của dòng TCB
//! `&str == &str` (FB-C13): `an ≠ bn` ⇒ 0, KHÔNG đọc con trỏ; `an = 0` ⇒ 1, KHÔNG đọc (null hợp lệ); ngược lại đọc `n` byte mỗi bên
//! (byte chưa ghi/null/vùng đã giải phóng ⇒ `Ub`) và trả 1 iff bằng. `declare` sai chữ ký ⇒ `Ub` như mọi hàm runtime khác.
use gt_glir::interp::{Outcome, run_module};

const M: &str = "glir 1
declare @gritrt_heap_alloc(i64, i64) -> ptr
declare @gritrt_heap_free(ptr, i64, i64) -> void
declare @gritrt_bytes_eq(ptr, i64, ptr, i64) -> i32
fn @nullnull() -> i32 {
entry:
  %r = call i32 @gritrt_bytes_eq(null, i64 0, null, i64 0)
  ret i32 %r
}
fn @nullread() -> i32 {
entry:
  %r = call i32 @gritrt_bytes_eq(null, i64 1, null, i64 1)
  ret i32 %r
}
fn @unwritten() -> i32 {
entry:
  %p = call ptr @gritrt_heap_alloc(i64 4, i64 1)
  %r = call i32 @gritrt_bytes_eq(%p, i64 4, %p, i64 4)
  ret i32 %r
}
fn @freed_diff_len() -> i32 {
entry:
  %p = call ptr @gritrt_heap_alloc(i64 4, i64 1)
  call void @gritrt_heap_free(%p, i64 4, i64 1)
  %r = call i32 @gritrt_bytes_eq(%p, i64 4, %p, i64 3)
  ret i32 %r
}
fn @freed_zero() -> i32 {
entry:
  %p = call ptr @gritrt_heap_alloc(i64 4, i64 1)
  call void @gritrt_heap_free(%p, i64 4, i64 1)
  %r = call i32 @gritrt_bytes_eq(%p, i64 0, %p, i64 0)
  ret i32 %r
}
fn @freed_same_len() -> i32 {
entry:
  %p = call ptr @gritrt_heap_alloc(i64 4, i64 1)
  store i8 i8 1, %p
  call void @gritrt_heap_free(%p, i64 4, i64 1)
  %r = call i32 @gritrt_bytes_eq(%p, i64 1, %p, i64 1)
  ret i32 %r
}
fn @bytes(%x: i8, %y: i8, %n: i64) -> i32 {
entry:
  %p = call ptr @gritrt_heap_alloc(i64 4, i64 1)
  %q = call ptr @gritrt_heap_alloc(i64 4, i64 1)
  store i8 i8 7, %p
  store i8 %x, %q
  %p1 = indexptr i8 %p, i64 1
  %q1 = indexptr i8 %q, i64 1
  store i8 i8 9, %p1
  store i8 %y, %q1
  %r = call i32 @gritrt_bytes_eq(%p, %n, %q, %n)
  ret i32 %r
}
";

#[test]
fn bytes_eq_model_follows_the_runtime_semantics_and_rejects_misuse() {
    let m = gt_glir::parse(M).expect("parse");
    assert!(gt_glir::verify(&m).is_empty(), "{:?}", gt_glir::verify(&m));
    let run = |f: &str, a: &[u128]| run_module(&m, f, a, 1000);
    let ub = |f: &str, a: &[u128]| {
        let o = run(f, a);
        assert!(matches!(o, Outcome::Ub(_)), "@{f}{a:?}: {o:?}");
    };
    // n = 0, hai null ⇒ 1, không Ub
    assert_eq!(run("nullnull", &[]), Outcome::Value(Some(1)));
    // n > 0 qua null, hoặc byte chưa ghi ⇒ Ub
    ub("nullread", &[]);
    ub("unwritten", &[]);
    // độ dài khác nhau + con trỏ vào khối đã giải phóng ⇒ 0 (runtime không đọc), KHÔNG Ub; n = 0 cũng không đọc ⇒ 1
    assert_eq!(run("freed_diff_len", &[]), Outcome::Value(Some(0)));
    assert_eq!(run("freed_zero", &[]), Outcome::Value(Some(1)));
    // cùng độ dài > 0 trên khối đã giải phóng ⇒ Ub (runtime sẽ đọc)
    ub("freed_same_len", &[]);
    // so byte thật: n = 1 chỉ so byte đầu (7 = x); n = 2 so cả byte thứ hai (9 = y)
    assert_eq!(run("bytes", &[7, 0, 1]), Outcome::Value(Some(1)));
    assert_eq!(run("bytes", &[8, 9, 1]), Outcome::Value(Some(0)));
    assert_eq!(run("bytes", &[7, 9, 2]), Outcome::Value(Some(1)));
    assert_eq!(run("bytes", &[7, 8, 2]), Outcome::Value(Some(0)));
}

#[test]
fn bytes_eq_with_a_wrong_declare_signature_is_ub() {
    let m = gt_glir::parse(
        "glir 1
declare @gritrt_bytes_eq(ptr, i64, ptr) -> i32
fn @f() -> i32 {
entry:
  %r = call i32 @gritrt_bytes_eq(null, i64 0, null)
  ret i32 %r
}
",
    )
    .expect("parse");
    assert!(gt_glir::verify(&m).is_empty(), "{:?}", gt_glir::verify(&m));
    let o = run_module(&m, "f", &[], 1000);
    assert!(matches!(o, Outcome::Ub(_)), "{o:?}");
}
