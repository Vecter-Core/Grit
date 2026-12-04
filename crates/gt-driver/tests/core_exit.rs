//! ADR-P2-13 D1 / S1: `core::exit` có ngữ nghĩa trong thông dịch MIR (`gritc run --backend=interpreter`), cùng trạng thái với exe LLVM.
//! Mẫu `tests/pass/exit_*.gt`; trạng thái số tính tay: `run_exit_code(ProgramExit(s)) = 100 + min(s,100)`, exit(0) = 0, exit(70) = abort `unknown` = 70.
use gt_driver::{Options, check};
use gt_mir::interp::{Interp, Outcome};
use gt_resolve::SourceInput;
use std::path::Path;

fn sample(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/pass")
        .join(name)
}

fn status(backend: &str, name: &str) -> Option<i32> {
    std::process::Command::new(env!("CARGO_BIN_EXE_gritc"))
        .args(["run", &format!("--backend={backend}")])
        .arg(sample(name))
        .output()
        .expect("chạy gritc")
        .status
        .code()
}

const WANT: [(&str, i32); 6] = [
    ("exit_zero.gt", 0),
    ("exit_three.gt", 103),
    ("exit_clamp_300.gt", 200),
    ("exit_max_u32.gt", 200),
    ("exit_nested_call.gt", 107),
    ("exit_code_70.gt", 70),
];

#[test]
fn mir_interpreter_runs_core_exit_with_the_status_of_the_exe() {
    for (name, want) in WANT {
        assert_eq!(
            status("interpreter", name),
            Some(want),
            "[interpreter] {name}"
        );
    }
}

#[cfg(feature = "llvm")]
#[test]
fn exit_status_agrees_between_the_interpreter_and_the_llvm_exe() {
    for (name, want) in WANT {
        assert_eq!(status("llvm", name), Some(want), "[llvm] {name}");
        assert_eq!(status("interpreter", name), status("llvm", name), "{name}");
    }
}

fn run_main(src: &str, fuel: u64) -> (Outcome, u64) {
    let res = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &Options::default(),
    )
    .expect("check");
    let art = res.open_gate().expect("cổng");
    let mir = gt_mir::MirOutput {
        report: art.mir.report.clone(),
        bodies: art.obl.bodies.clone(),
        keys: art.mir.keys.clone(),
    };
    let mut it = Interp::new(&mir, fuel).with_types(&art.types);
    let r = it.call_key("main::main", Vec::new());
    (r, it.secret_wipes())
}

/// `Exit` đi qua khung `spawn` háo hức: worker thoát ⇒ cả chương trình thoát, không bị nuốt thành giá trị. Số 6 = 5 + 1 tính tay.
#[test]
fn exit_propagates_through_spawn() {
    let spawn = "ƒ w(c: u32) ! {div} {\n  core::exit(c + 1u32)\n}\nƒ main() ! {div} {\n  spawn(w, 5u32);\n}\n";
    let (r, _) = run_main(spawn, 100_000);
    assert_eq!(r, Outcome::Exit(6), "spawn");
}

/// V3-14c: Secret MOVE vào lời gọi phân kỳ tới `core::exit` bị xoá TRƯỚC khi thoát (xoá chạy trước phân giải callee). Số lần xoá 3 tính tay như
/// biến thể `abort` ở `glir_cover.rs`: `_used ≔ k` move 1 + `_used` hết phạm vi 1 + `key` move vào lời gọi 1. `declassify` đọc giá trị rồi thoát với nó.
#[test]
fn secret_moved_into_exit_is_wiped_before_exiting_in_the_mir_interpreter_v3_14c() {
    let src = "ƒ sink(k: Secret<u32>) → ! ! {div} {\n  { _used ≔ k; };\n  core::exit(7u32)\n}\nƒ main() → u32 ! {div} {\n  key ≔ Secret::new(12345u32);\n  sink(key)\n}\n";
    let (r, wipes) = run_main(src, 100_000);
    assert_eq!(r, Outcome::Exit(7));
    assert_eq!(wipes, 3);
}
