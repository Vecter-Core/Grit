//! `gritc run --backend=interpreter` báo tệp:dòng:cột của chỗ abort.
use std::process::Command;

fn run(name: &str, src: &str) -> String {
    let dir = std::env::temp_dir().join(format!("gt-abort-site-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("prog.gt"), src).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .args(["run", "--backend=interpreter", "prog.gt"])
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(out.status.code(), Some(70), "{out:?}");
    String::from_utf8(out.stderr).unwrap()
}

#[test]
fn a_failed_check_in_a_callee_is_reported_with_its_line_and_column() {
    let err = run(
        "check",
        "ƒ g(a: [u32; 3], i: usize) → u32 ! ∅ {\n  a[i] + 4294967290u32\n}\nƒ main() → u32 ! ∅ { g([1u32, 2u32, 7u32], 2usize) }\n",
    );
    assert!(err.contains("abort: overflow"), "{err}");
    assert!(err.contains("tại prog.gt:2:3\n"), "{err}");
}

#[test]
fn core_abort_is_reported_at_the_call() {
    let err = run(
        "call",
        "ƒ main() → u32 ! {div} {\n  ⎇ true { core::abort(\"x\"); }\n  0u32\n}\n",
    );
    assert!(err.contains("tại prog.gt:2:"), "{err}");
}

#[test]
fn an_abort_inside_a_builtin_method_is_reported_at_the_call() {
    let err = run(
        "slice",
        "ƒ f(n: usize) → usize ! ∅ {\n  s ≔ \"ab\";\n  t ≔ s.slice(1usize, n);\n  t.len()\n}\nƒ main() → u32 ! ∅ { x ≔ f(9usize); 0u32 }\n",
    );
    assert!(err.contains("abort: slice_range"), "{err}");
    assert!(err.contains("tại prog.gt:3:"), "{err}");
}
