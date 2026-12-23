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

// ---- đợt W2 (vào): stdin, tệp chỉ-đọc, biến môi trường; bảng tay cầm chung; vùng chỉ-đọc `file_ptr` ----

const R: &str = include_str!("../../../tests/glir/pass/io_read.glir");

fn fixture2(stdin: &[u8]) -> IoFixture {
    IoFixture {
        argv: vec![b"prog".to_vec()],
        env: vec![(b"GRIT_V".to_vec(), "héllo".as_bytes().to_vec())],
        stdin: stdin.to_vec(),
        root: b"/sbx/root".to_vec(),
        files: [(b"/sbx/root/co.txt".to_vec(), b"abc\n".to_vec())]
            .into_iter()
            .collect(),
    }
}

fn run_r(f: &str, io: &IoFixture) -> (Outcome, Vec<u8>) {
    let (o, _, log) = run_module_io(&module(R), f, &[], 10_000, io);
    (o, log.stdout)
}

/// `h` âm ở dạng `i64` mở rộng dấu từ `i32` (mẫu bit 64)
fn neg(h: i64) -> Outcome {
    Outcome::Value(Some(u128::from(h as u64)))
}

#[test]
fn stdin_first_read_is_the_fixture_and_the_second_is_eof_with_the_next_handle() {
    let io = fixture2(b"grit\n");
    // lần 1: nội dung stdin, độ dài 5; lần 2: tay cầm 1 (bảng chung đẩy theo thứ tự gọi) tới tệp rỗng ⇒ 1 + 0
    assert_eq!(
        run_r("stdin1", &io),
        (Outcome::Value(Some(5)), b"grit\n".to_vec())
    );
    assert_eq!(run_r("stdin2", &io).0, Outcome::Value(Some(1)));
    // stdin rỗng: vùng 0 byte nhưng con trỏ KHÔNG null; ghi 0 byte
    assert_eq!(
        run_r("empty_stdin", &fixture2(b"")),
        (Outcome::Value(Some(0)), Vec::new())
    );
}

#[test]
fn open_returns_handles_or_the_negative_codes_of_the_runtime() {
    let io = fixture2(b"");
    assert_eq!(run_r("open_co", &io).0, Outcome::Value(Some(0)));
    assert_eq!(run_r("open_missing", &io).0, neg(-1)); // không có tệp
    assert_eq!(run_r("open_dot", &io).0, neg(-4)); // thư mục: không phải tệp thường ⇒ Other
    assert_eq!(run_r("open_badutf8", &io).0, neg(-3)); // đường dẫn không UTF-8
    assert_eq!(run_r("env_missing", &io).0, neg(-1));
}

#[test]
fn read_gives_the_contents_and_aborts_with_io_error_when_missing_or_the_handle_is_unknown() {
    let io = fixture2(b"");
    assert_eq!(
        run_r("read_ok", &io),
        (Outcome::Value(Some(4)), b"abc\n".to_vec())
    );
    assert_eq!(
        run_r("read_missing", &io).0,
        Outcome::Abort("io_error".into())
    );
    assert_eq!(
        run_r("bad_handle", &io).0,
        Outcome::Abort("io_error".into())
    );
}

#[test]
fn file_regions_are_read_only() {
    let (o, _) = run_r("into_file", &fixture2(b"grit\n"));
    assert!(
        matches!(o, Outcome::Ub(ref m) if m.contains("chỉ-đọc")),
        "{o:?}"
    );
}

#[test]
fn env_var_reuses_the_handle_for_the_same_name_and_shares_one_handle_table() {
    let io = fixture2(b"x");
    // gọi lặp cùng tên cùng giá trị ⇒ cùng tay cầm 0 (không thì `env_twice` ra 99)
    assert_eq!(run_r("env_twice", &io).0, Outcome::Value(Some(0)));
    // bảng chung: env_var → 0, fs_open → 1, stdin_read → 2 ⇒ 0·100 + 1·10 + 2
    assert_eq!(run_r("mix", &io).0, Outcome::Value(Some(12)));
}

#[test]
fn paths_outside_the_model_are_unmodeled_never_guessed() {
    let io = fixture2(b"");
    for f in ["outside", "dotdot", "nul"] {
        let (o, _) = run_r(f, &io);
        assert!(matches!(o, Outcome::Unmodeled(_)), "{f}: {o:?}");
    }
    // không có bộ cố định ⇒ cũng Unmodeled
    let o = run_module(&module(R), "open_co", &[], 10_000);
    assert!(matches!(o, Outcome::Unmodeled(_)), "{o:?}");
}

#[test]
fn absolute_paths_under_the_root_resolve_like_relative_ones() {
    let hex: String = b"/sbx/root/co.txt"
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let src = format!(
        "glir 1
declare @gritrt_fs_open(ptr, i64) -> i32
global @p = {hex}
fn @main() -> i64 {{
entry:
  %h = call i32 @gritrt_fs_open(@p, i64 16)
  %r = cast sext i32 %h to i64
  ret i64 %r
}}
"
    );
    let (o, _, _) = run_module_io(&module(&src), "main", &[], 1000, &fixture2(b""));
    assert_eq!(o, Outcome::Value(Some(0)));
}

#[test]
fn env_values_that_are_not_utf8_are_converted_lossy_like_the_runtime() {
    // runtime: `to_string_lossy()` ⇒ byte 0xff thành U+FFFD (3 byte EF BF BD) ⇒ "f" + 3 byte = 4
    let src = "glir 1
declare @gritrt_env_var(ptr, i64) -> i32
declare @gritrt_file_len(i32) -> i64
global @n = 475249545f56
fn @main() -> i64 {
entry:
  %h = call i32 @gritrt_env_var(@n, i64 6)
  %l = call i64 @gritrt_file_len(%h)
  ret i64 %l
}
";
    let io = IoFixture {
        env: vec![(b"GRIT_V".to_vec(), vec![b'f', 0xff])],
        ..fixture2(b"")
    };
    let (o, _, _) = run_module_io(&module(src), "main", &[], 1000, &io);
    assert_eq!(o, Outcome::Value(Some(4)));
}

// ---- đợt W3 (ghi tệp trong hộp cát; ADR-P2-13 S7) ----

const WF: &str = include_str!("../../../tests/glir/pass/io_write_file.glir");

fn fixture3() -> IoFixture {
    IoFixture {
        files: [
            (b"/sbx/root/co.txt".to_vec(), b"abc\n".to_vec()),
            (b"/sbx/root/d/in.txt".to_vec(), b"z".to_vec()),
        ]
        .into_iter()
        .collect(),
        ..fixture2(b"")
    }
}

fn run_w(f: &str) -> (Outcome, gt_glir::interp::IoLog) {
    let (o, _, log) = run_module_io(&module(WF), f, &[], 10_000, &fixture3());
    (o, log)
}

fn written(log: &gt_glir::interp::IoLog, p: &str) -> Option<Vec<u8>> {
    log.written.get(p.as_bytes()).cloned()
}

#[test]
fn fs_write_replaces_the_file_and_a_later_read_sees_the_new_content() {
    // mã trả 0 + độ dài đọc lại 2
    let (o, log) = run_w("write_read");
    assert_eq!(o, Outcome::Value(Some(2)));
    assert_eq!(written(&log, "/sbx/root/out.txt"), Some(b"hi".to_vec()));
    // ghi hai lần: lần sau thay thế (không nối) ⇒ độ dài 1
    let (o, log) = run_w("overwrite");
    assert_eq!(o, Outcome::Value(Some(1)));
    assert_eq!(written(&log, "/sbx/root/out.txt"), Some(b"x".to_vec()));
    // ghi đè tệp của bộ cố định
    let (o, log) = run_w("over_existing");
    assert_eq!(o, Outcome::Value(Some(1)));
    assert_eq!(written(&log, "/sbx/root/co.txt"), Some(b"x".to_vec()));
}

#[test]
fn fs_write_of_zero_bytes_creates_an_empty_file_and_never_reads_the_null_pointer() {
    let (o, log) = run_w("empty");
    assert_eq!(o, Outcome::Value(Some(0)));
    assert_eq!(written(&log, "/sbx/root/out.txt"), Some(Vec::new()));
}

#[test]
fn fs_write_error_codes_follow_the_runtime() {
    // thư mục ngầm định của bộ cố định có sẵn ⇒ ghi được
    let (o, log) = run_w("in_dir");
    assert_eq!(o, Outcome::Value(Some(0)));
    assert_eq!(written(&log, "/sbx/root/d/new.txt"), Some(b"hi".to_vec()));
    // thư mục cha không có ⇒ −1 (NotFound), không ghi gì
    let (o, log) = run_w("no_parent");
    assert_eq!(o, neg(-1));
    assert!(log.written.is_empty(), "{:?}", log.written);
    // đích là thư mục (`root` hoặc thư mục ngầm định) ⇒ −4 (Other)
    for f in ["to_dir", "to_implicit_dir"] {
        let (o, log) = run_w(f);
        assert_eq!(o, neg(-4), "{f}");
        assert!(log.written.is_empty(), "{f}: {:?}", log.written);
    }
    // đường dẫn không UTF-8 ⇒ −3
    let (o, log) = run_w("bad_utf8");
    assert_eq!(o, neg(-3));
    assert!(log.written.is_empty());
}

#[test]
fn fs_write_outside_the_sandbox_is_unmodeled_and_writes_nothing() {
    for f in ["outside", "dotdot", "under_file"] {
        let (o, log) = run_w(f);
        assert!(matches!(o, Outcome::Unmodeled(_)), "{f}: {o:?}");
        assert!(log.written.is_empty(), "{f}: {:?}", log.written);
    }
    // không có bộ cố định ⇒ cũng Unmodeled
    let o = run_module(&module(WF), "write_read", &[], 10_000);
    assert!(matches!(o, Outcome::Unmodeled(_)), "{o:?}");
}

#[test]
fn fs_write_of_bytes_never_written_is_ub() {
    let (o, log) = run_w("uninit_data");
    assert!(matches!(o, Outcome::Ub(_)), "{o:?}");
    assert!(log.written.is_empty());
}

// ---- S8: ca giết đột biến sống (mô hình đường dẫn rỗng, thư mục gốc không có tệp, đọc qua con trỏ null/đã giải phóng) ----

fn run_src(src: &str, io: &IoFixture) -> Outcome {
    run_module_io(&module(src), "main", &[], 1000, io).0
}

#[test]
fn an_empty_path_is_outside_the_model_not_a_panic_and_the_empty_root_is_still_a_directory() {
    // đường dẫn rỗng (n = 0) ⇒ `Unmodeled` cho cả `fs_open` và `fs_write`
    let src = "glir 1
declare @gritrt_fs_open(ptr, i64) -> i32
declare @gritrt_fs_write(ptr, i64, ptr, i64) -> i32
fn @main() -> i64 {
entry:
  %h = call i32 @gritrt_fs_open(null, i64 0)
  %r = cast sext i32 %h to i64
  ret i64 %r
}
fn @w() -> i64 {
entry:
  %h = call i32 @gritrt_fs_write(null, i64 0, null, i64 0)
  %r = cast sext i32 %h to i64
  ret i64 %r
}
";
    let io = fixture2(b"");
    assert!(matches!(run_src(src, &io), Outcome::Unmodeled(_)));
    let (o, ..) = run_module_io(&module(src), "w", &[], 1000, &io);
    assert!(matches!(o, Outcome::Unmodeled(_)), "{o:?}");
    // `root` không có tệp nào vẫn là thư mục: mở "." ⇒ −4 (không phải Unmodeled), ghi vào "." ⇒ −4
    let src = "glir 1
declare @gritrt_fs_open(ptr, i64) -> i32
declare @gritrt_fs_write(ptr, i64, ptr, i64) -> i32
global @dot = 2e
fn @main() -> i64 {
entry:
  %h = call i32 @gritrt_fs_open(@dot, i64 1)
  %w = call i32 @gritrt_fs_write(@dot, i64 1, @dot, i64 1)
  %a = cast sext i32 %h to i64
  %b = cast sext i32 %w to i64
  %r = bin add i64 %a, %b
  ret i64 %r
}
";
    let io = IoFixture {
        files: Default::default(),
        ..fixture2(b"")
    };
    assert_eq!(run_src(src, &io), neg(-8));
}

#[test]
fn reading_bytes_through_a_null_or_freed_pointer_is_ub_for_every_io_reader() {
    let null = "glir 1
declare @gritrt_write_str(ptr, i64) -> void
fn @main() -> i64 {
entry:
  call void @gritrt_write_str(null, i64 1)
  ret i64 i64 0
}
";
    let o = run_src(null, &fixture2(b""));
    assert!(matches!(o, Outcome::Ub(_)), "{o:?}");
    let freed = "glir 1
declare @gritrt_write_str(ptr, i64) -> void
declare @gritrt_heap_alloc(i64, i64) -> ptr
declare @gritrt_heap_free(ptr, i64, i64) -> void
fn @main() -> i64 {
entry:
  %p = call ptr @gritrt_heap_alloc(i64 1, i64 1)
  store i8 i8 65, %p
  call void @gritrt_heap_free(%p, i64 1, i64 1)
  call void @gritrt_write_str(%p, i64 1)
  ret i64 i64 0
}
";
    let (o, _, log) = run_module_io(&module(freed), "main", &[], 1000, &fixture2(b""));
    assert!(matches!(o, Outcome::Ub(_)), "{o:?}");
    assert!(log.stdout.is_empty(), "không được ghi gì khi Ub");
}

// ---- V4-29 (FB-V4-29): bộ cố định KHÔNG có `root` tuyệt đối ⇒ mô hình không đoán: `Unmodeled`, không panic, không ghi giả ----

#[test]
fn a_fixture_without_an_absolute_root_is_unmodeled_for_every_path_form_and_writes_nothing() {
    let src = "glir 1
declare @gritrt_fs_open(ptr, i64) -> i32
declare @gritrt_fs_write(ptr, i64, ptr, i64) -> i32
global @dot = 2e
global @a = 612e747874
fn @open_dot() -> i64 {
entry:
  %h = call i32 @gritrt_fs_open(@dot, i64 1)
  %r = cast sext i32 %h to i64
  ret i64 %r
}
fn @open_rel() -> i64 {
entry:
  %h = call i32 @gritrt_fs_open(@a, i64 5)
  %r = cast sext i32 %h to i64
  ret i64 %r
}
fn @write_rel() -> i64 {
entry:
  %h = call i32 @gritrt_fs_write(@a, i64 5, @a, i64 5)
  %r = cast sext i32 %h to i64
  ret i64 %r
}
";
    for io in [
        IoFixture::default(),
        IoFixture {
            root: b"rel/dir".to_vec(),
            ..IoFixture::default()
        },
    ] {
        for f in ["open_dot", "open_rel", "write_rel"] {
            let (o, _, log) = run_module_io(&module(src), f, &[], 1000, &io);
            assert!(matches!(o, Outcome::Unmodeled(_)), "{f}: {o:?}");
            assert!(log.written.is_empty(), "{f}: ghi giả {:?}", log.written);
        }
    }
}

/// FB-REFX-4: thư mục cha của hộp cát nằm NGOÀI mô hình, dù hộp cát có tệp hay không.
#[test]
fn a_parent_of_the_sandbox_is_unmodeled() {
    let m = module(
        "glir 1
declare @gritrt_fs_open(ptr, i64) -> i32
global @p = 2f736278
fn @f() -> i32 {
entry:
  %h = call i32 @gritrt_fs_open(@p, i64 4)
  ret i32 %h
}
",
    );
    let (o, ..) = run_module_io(&m, "f", &[], 100, &fixture2(b""));
    assert!(matches!(o, Outcome::Unmodeled(_)), "{o:?}");
}
