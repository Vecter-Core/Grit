//! ADR-P2-13 §5 S11: exe của `spawn_counter.glir` (GLIR→LLVM, worker là luồng HĐH thật qua `gritrt_spawn(@gt.tramp.0, hộp)`, KHÔNG `join`) cho CÙNG kết quả
//! với thông dịch GLIR (worker chạy háo hức). `main` quay `atomicload` tới khi bộ đếm đủ 1 + 2 + 4 = 7 (tính tay) rồi trả 7.
mod support;
use gt_glir::interp::{Outcome, run_module};
use gt_llvm::inkwell::context::Context;

#[test]
fn spawn_counter_exe_agrees_with_the_eager_interpreter() {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/glir/pass/spawn_counter.glir");
    let m = gt_glir::parse(&std::fs::read_to_string(p).expect("đọc")).expect("parse");
    assert!(gt_glir::verify(&m).is_empty(), "{:?}", gt_glir::verify(&m));
    assert_eq!(run_module(&m, "main", &[], 10_000), Outcome::Value(Some(7)));
    let dir = std::env::temp_dir().join(format!("gt-glirllvm-spawn-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("thư mục tạm");
    let tm = gt_glirllvm::target_machine().expect("tm");
    let ctx = Context::create();
    let opts = gt_glirllvm::Opts {
        entry: Some(gt_glirllvm::Entry {
            main: "main".into(),
            report: Some(true),
            dev_checks: false,
        }),
        guard: None,
    };
    let lm = gt_glirllvm::lower(&ctx, &tm, &m, &opts).expect("hạ");
    let obj = gt_glirllvm::emit_object(&tm, &lm).expect("object");
    gt_driver::native::link_object(&obj, &dir.join("sp1.g.exe")).expect("liên kết");
    // chạy vài lần: đúng ở MỌI lịch (kết quả không phụ thuộc thứ tự worker vì cộng giao hoán + `main` chờ đủ)
    for _ in 0..5 {
        let r = support::run(&dir, "sp1", "g");
        assert_eq!(r.end, gt_driver::RunEnd::Normal, "{r:?}");
        assert_eq!(r.value.as_deref(), Some("7"), "{r:?}");
    }
}
