//! ADR-P2-13 S4 (đợt W1): MÔ HÌNH I/O của thông dịch GLIR (`run_module_io` + `IoFixture`). Tính tay từ cột "ngữ nghĩa" của `docs/TCB_INTRINSICS.md`
//! (không chạy runtime): `write_str` nối n byte, `write_u64` thập phân KHÔNG DẤU, `arg_count` kể cả argv[0], `arg(i ≥ len)` ⇒ abort `arg_out_of_range`;
//! vùng argv CHỈ-ĐỌC; `n = 0` không đọc con trỏ; byte chưa ghi ⇒ `Ub`; không có bộ cố định ⇒ `Unmodeled` (không phải `Ub`).
use gt_glir::interp::{IoFixture, Outcome, run_module, run_module_io};

const W: &str = include_str!("../../../tests/glir/pass/io_write.glir");

fn module(src: &str) -> gt_glir::Module {
    let m = gt_glir::parse(src).expect("parse");
    assert!(gt_glir::verify(&m).is_empty(), "{:?}", gt_glir::verify(&m));
    m
}

fn fixture(argv: &[&str]) -> IoFixture {
    IoFixture {
        argv: argv.iter().map(|a| a.as_bytes().to_vec()).collect(),
        root: b"/sbx/root".to_vec(),
        ..IoFixture::default()
    }
}

fn run(f: &str, io: &IoFixture) -> (Outcome, Vec<u8>, Vec<u8>) {
    let (o, _, log) = run_module_io(&module(W), f, &[], 10_000, io);
    (o, log.stdout, log.stderr)
}

#[test]
fn writes_append_to_the_right_stream_and_u64_is_unsigned_decimal() {
    let (o, out, err) = run("say", &fixture(&["prog", "x"]));
    // "hé" = 68 c3 a9; u64::MAX = 18446744073709551615; stderr: 2 byte đầu "h\xc3" rồi "7"; arg_count = 2
    assert_eq!(o, Outcome::Value(Some(2)));
    assert_eq!(out, "hé18446744073709551615".as_bytes());
    assert_eq!(err, [0x68, 0xc3, b'7']);
}

#[test]
fn arg_zero_is_readable_through_the_pointer_and_has_the_right_length() {
    let (o, out, _) = run("args", &fixture(&["prog"]));
    assert_eq!(o, Outcome::Value(Some(4)));
    assert_eq!(out, b"prog");
}

#[test]
fn arg_out_of_range_aborts_and_keeps_what_was_written_before() {
    let (o, out, err) = run("oob", &fixture(&["prog"]));
    assert_eq!(o, Outcome::Abort("arg_out_of_range".into()));
    assert!(out.is_empty() && err.is_empty());
    // `arg_count` kể cả argv[0]: argv = [prog, a] ⇒ chỉ số 1 hợp lệ ⇒ không abort
    let (o, _, _) = run("oob", &fixture(&["prog", "a"]));
    assert_eq!(o, Outcome::Value(Some(0)));
}

#[test]
fn zero_length_write_never_reads_the_pointer_even_null() {
    let (o, out, err) = run("empty", &fixture(&["prog"]));
    assert_eq!(o, Outcome::Value(Some(1)));
    assert!(out.is_empty() && err.is_empty());
}

#[test]
fn argv_regions_are_read_only() {
    let (o, ..) = run("argro", &fixture(&["prog"]));
    assert!(
        matches!(o, Outcome::Ub(ref m) if m.contains("chỉ-đọc")),
        "{o:?}"
    );
}

#[test]
fn writing_bytes_that_were_never_written_is_ub() {
    let (o, out, _) = run("uninit", &fixture(&["prog"]));
    assert!(matches!(o, Outcome::Ub(_)), "{o:?}");
    assert!(out.is_empty(), "không được ghi gì khi Ub");
}

#[test]
fn io_without_a_fixture_is_unmodeled_not_ub_and_not_a_value() {
    let o = run_module(&module(W), "say", &[], 10_000);
    assert!(matches!(o, Outcome::Unmodeled(_)), "{o:?}");
}

#[test]
fn io_declared_with_the_wrong_signature_is_ub() {
    let src = "glir 1
declare @gritrt_write_u64(i32) -> void
fn @main() -> i64 {
entry:
  call void @gritrt_write_u64(i32 3)
  ret i64 i64 0
}
";
    let (o, _, _) = run_module_io(&module(src), "main", &[], 1000, &fixture(&["prog"]));
    assert!(matches!(o, Outcome::Ub(_)), "{o:?}");
}

#[test]
fn unmodeled_in_a_static_initializer_is_the_result_of_the_run_not_a_type_error() {
    let src = "glir 1
declare @gritrt_arg_count() -> i64
static @S = i64 init @s.init
fn @s.init() -> i64 {
entry:
  %n = call i64 @gritrt_arg_count()
  ret i64 %n
}
fn @main() -> i64 {
entry:
  %v = load i64 @S
  ret i64 %v
}
";
    let m = module(src);
    assert!(matches!(
        run_module(&m, "main", &[], 1000),
        Outcome::Unmodeled(_)
    ));
    let (o, _, _) = run_module_io(&m, "main", &[], 1000, &fixture(&["p", "q", "r"]));
    assert_eq!(o, Outcome::Value(Some(3)));
}
