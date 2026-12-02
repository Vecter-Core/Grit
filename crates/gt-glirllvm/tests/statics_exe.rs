//! ADR-P2-02 Q8 — static ghi được qua GLIR→LLVM: mỗi `static @S = T init @f` là MỘT `global` LLVM ghi được (`zeroinitializer`, căn lề theo
//! bố cục GLIR, liên kết `private`, tên `glir.s.<S>`); `gt_entry` gọi các hàm khởi tạo THEO THỨ TỰ của module và ghi kết quả vào global
//! TRƯỚC `main` (như `emit_entry` của codegen). Đối chiếu exe ≡ thông dịch GLIR (cùng giá trị/loại abort).
mod support;
use gt_glir::interp::{Outcome, run_module};
use gt_llvm::inkwell::context::Context;

fn sample(name: &str) -> gt_glir::Module {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/glir/pass")
        .join(name);
    let m = gt_glir::parse(&std::fs::read_to_string(p).expect("đọc")).expect("parse");
    assert!(gt_glir::verify(&m).is_empty(), "{:?}", gt_glir::verify(&m));
    m
}

fn opts(main: &str) -> gt_glirllvm::Opts {
    gt_glirllvm::Opts {
        entry: Some(gt_glirllvm::Entry {
            main: main.into(),
            report: Some(true),
            dev_checks: false,
        }),
        guard: None,
    }
}

/// Hạ + liên kết + chạy `main`; trả (IR chữ, kết quả chạy).
fn build_run(
    m: &gt_glir::Module,
    main: &str,
    stem: &str,
) -> (String, gt_driver::runner::RunReport) {
    let dir = std::env::temp_dir().join(format!("gt-glirllvm-statics-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("thư mục tạm");
    let tm = gt_glirllvm::target_machine().expect("tm");
    let ctx = Context::create();
    let lm = gt_glirllvm::lower(&ctx, &tm, m, &opts(main)).expect("hạ");
    let ir = lm.print_to_string().to_string();
    let obj = gt_glirllvm::emit_object(&tm, &lm).expect("object");
    gt_driver::native::link_object(&obj, &dir.join(format!("{stem}.g.exe"))).expect("liên kết");
    let r = support::run(&dir, stem, "g");
    (ir, r)
}

#[test]
fn statics_lower_to_writable_globals_initialised_in_order_before_main() {
    let m = sample("static_init.glir");
    assert_eq!(
        run_module(&m, "twice", &[], 10_000),
        Outcome::Value(Some(123))
    );
    let (ir, r) = build_run(&m, "twice", "st1");
    assert_eq!(r.end, gt_driver::RunEnd::Normal, "{r:?}");
    assert_eq!(r.value.as_deref(), Some("123"), "{r:?}");
    // global ghi được (không `constant`), riêng tư, khởi tạo 0, căn lề theo bố cục GLIR ({i32, i64} ⇒ 8)
    let ga = ir
        .lines()
        .find(|l| l.starts_with("@glir.s.A "))
        .expect("global @A");
    let gb = ir
        .lines()
        .find(|l| l.starts_with("@glir.s.B "))
        .expect("global @B");
    for (g, al) in [(ga, "align 4"), (gb, "align 8")] {
        assert!(
            g.contains("private global") && !g.contains("constant"),
            "{g}"
        );
        // giá trị đầu 0: LLVM in `0` cho số nguyên vô hướng, `zeroinitializer` cho tổng hợp
        assert!(
            (g.contains("zeroinitializer") || g.contains(" global i32 0,")) && g.contains(al),
            "{g}"
        );
    }
    // trong gt_entry: khởi tạo @A, rồi @B, rồi main
    let entry: String = ir
        .split("define void @gt_entry()")
        .nth(1)
        .expect("gt_entry")
        .split("\n}")
        .next()
        .expect("thân")
        .to_string();
    let pa = entry.find("@a.init()").expect("gọi a.init");
    let pb = entry.find("@b.init()").expect("gọi b.init");
    let pm = entry.find("@twice()").expect("gọi main");
    assert!(pa < pb && pb < pm, "{entry}");
    assert!(
        entry.contains("@glir.s.A") && entry.contains("@glir.s.B"),
        "{entry}"
    );
}

/// Abort trong khởi tạo ⇒ exe abort đúng loại TRƯỚC main (như thông dịch GLIR).
#[test]
fn an_abort_in_a_static_initialiser_aborts_the_exe_before_main() {
    let m = gt_glir::parse(
        "glir 1
static @A = i8 init @a.init
fn @a.init() -> i8 {
entry:
  abort overflow
}
fn @gmain() -> i32 {
entry:
  ret i32 i32 7
}
",
    )
    .expect("parse");
    assert_eq!(
        run_module(&m, "gmain", &[], 1000),
        Outcome::Abort("overflow".into())
    );
    let (_, r) = build_run(&m, "gmain", "st2");
    assert_eq!(
        r.end,
        gt_driver::RunEnd::Aborted("overflow".into()),
        "{r:?}"
    );
}
