//! ADR-P2-13 D1 (S2): mô hình `gritrt_exit` của thông dịch GLIR. Kết quả là `Outcome::Exit(c)` (mã 32 bit, CHƯA kẹp 255); `declare` sai chữ ký ⇒ `Ub`
//! (như mọi hàm runtime); exit trong khởi tạo static là KẾT QUẢ của lần chạy (như exe), không phải `Ub` "giá trị không khớp kiểu".
use gt_glir::interp::run_module;

fn module(src: &str) -> gt_glir::Module {
    let m = gt_glir::parse(src).expect("parse");
    assert!(gt_glir::verify(&m).is_empty(), "{:?}", gt_glir::verify(&m));
    m
}

fn text(m: &str, f: &str, a: &[u128]) -> String {
    format!("{:?}", run_module(&module(m), f, a, 10_000))
}

const PICK: &str = include_str!("../../../tests/glir/pass/exit_runtime_model.glir");

#[test]
fn exit_ends_the_run_with_the_code_and_the_quiet_path_still_returns() {
    // tính tay: pick(0) = 11; pick(5) thoát 5; pick(0xFFFF_FFFF) thoát 4294967295 (không kẹp trong thông dịch)
    assert_eq!(text(PICK, "pick", &[0]), "Value(Some(11))");
    assert_eq!(text(PICK, "pick", &[5]), "Exit(5)");
    assert_eq!(text(PICK, "pick", &[0xFFFF_FFFF]), "Exit(4294967295)");
}

#[test]
fn exit_in_a_static_initializer_is_the_result_of_the_run() {
    let src = "glir 1
declare @gritrt_exit(i32) -> void
static @S = i32 init @s.init
fn @s.init() -> i32 {
entry:
  call void @gritrt_exit(i32 9)
  abort unreachable
}
fn @main() -> i32 {
entry:
  %v = load i32 @S
  ret i32 %v
}
";
    assert_eq!(text(src, "main", &[]), "Exit(9)");
}

#[test]
fn exit_declared_with_the_wrong_signature_is_ub() {
    let src = "glir 1
declare @gritrt_exit(i64) -> void
fn @main() -> i32 {
entry:
  call void @gritrt_exit(i64 3)
  abort unreachable
}
";
    assert!(
        text(src, "main", &[]).starts_with("Ub("),
        "{}",
        text(src, "main", &[])
    );
}
