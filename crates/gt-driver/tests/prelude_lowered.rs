//! Kiểm kê GĐ1 — ROADMAP 1.1 (2026-11-30): "một hàm trong prelude HOẶC chạy được ở `build`, HOẶC `check` phải ĐỎ".
//! (1) Quét MỌI hàm prelude KHÔNG có thân MIR: hoặc backend LLVM có đường hạ (`gt_codegen_llvm::lowers_prelude_fn`), hoặc nằm trong danh sách
//!     FIXTURE ghi rõ lý do (hàm chỉ để test của compiler; `build` từ chối có kiểm soát, mã 3). Khai báo mới mà quên hạ ⇒ test này ĐỎ.
//! (2) Các hàm hạ mới của kiểm kê (`Option::is_some/unwrap`, `Cap<Env>::var`, `Cap<Clock>::now`) có mẫu `tests/pass/run_*.gt` CHẠY THẬT ở
//!     exe LLVM (dev/release-o2) và — với hàm thuần — ở thông dịch MIR, khớp kết quả kỳ vọng.
#![cfg(feature = "llvm")]
use gt_driver::{Options, check};
use gt_resolve::SourceInput;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Hàm prelude chỉ để TEST của compiler (không phải API): `build` của chương trình dùng chúng bị từ chối có kiểm soát (mã 3, "hàm không có
/// thân MIR"). Quyết định (Opus A, 2026-11-30): giữ — dời sang prelude riêng cho test là việc dọn dẹp, không đổi an toàn (fail-closed ở `build`).
const FIXTURES: [(&str, &str); 6] = [
    (
        "$prelude::mk_buf",
        "fixture Drop của test M6/M5 (E0407, golden MIR)",
    ),
    ("$prelude::mk_guard", "fixture Drop lồng của test M6/M5"),
    (
        "$prelude::<Buf as $prelude::Drop>::drop",
        "drop rỗng của fixture Buf",
    ),
    (
        "$prelude::<Guard as $prelude::Drop>::drop",
        "drop rỗng của fixture Guard",
    ),
    ("$prelude::raw_read", "fixture con trỏ thô cho test E1001"),
    (
        "$prelude::core::hidden",
        "fixture E0203 (không ◈: không gọi được từ ngoài)",
    ),
];

/// Hàm prelude không thân mà KHÔNG đi qua `intr_of` của backend vì được hạ ở chỗ khác (có test riêng): drop glue của `Owned`/`Secret`
/// (ADR-C18 bước 2, ADR-P2-03: `gritrt_heap_free`/`gritrt_secret_wipe` trong glue), `core::fuel_left` (M5 hạ thành `Assert` kind `Fuel`).
const HANDLED_ELSEWHERE: [(&str, &str); 3] = [
    (
        "$prelude::<Owned<T0> as $prelude::Drop>::drop",
        "drop glue Owned (user_drop.rs)",
    ),
    (
        "$prelude::<Secret<T0> as $prelude::Drop>::drop",
        "drop glue Secret (secret_wipe.rs)",
    ),
    (
        "$prelude::core::fuel_left",
        "M5 ⇒ Assert Fuel (TCB A `core::fuel_left`)",
    ),
];

fn bodiless_prelude_keys() -> Vec<String> {
    let res = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: "ƒ main() → u32 ! ∅ { 0 }\n".to_string(),
        }],
        &Options::default(),
    )
    .expect("check");
    let art = res.open_gate().expect("cổng");
    let has: std::collections::BTreeSet<_> = art.mir.bodies.iter().map(|b| b.node).collect();
    let mut keys: Vec<String> = art
        .mir
        .keys
        .iter()
        .filter(|(n, k)| k.starts_with("$prelude::") && !has.contains(n))
        .map(|(_, k)| k.clone())
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

#[test]
fn every_bodiless_prelude_fn_is_lowered_by_the_backend_or_is_a_listed_fixture() {
    let keys = bodiless_prelude_keys();
    assert!(keys.len() >= 60, "quét prelude quá ít khoá: {keys:?}");
    let mut missing = Vec::new();
    for k in &keys {
        let fixture = FIXTURES
            .iter()
            .chain(HANDLED_ELSEWHERE.iter())
            .any(|(f, _)| f == k);
        let lowered = gt_codegen_llvm::lowers_prelude_fn(k);
        // một khoá không được VỪA hạ được VỪA là fixture (danh sách fixture phải đúng, không phải chỗ giấu)
        assert!(!(fixture && lowered), "{k}: vừa là fixture vừa hạ được");
        if !fixture && !lowered {
            missing.push(k.clone());
        }
    }
    assert!(
        missing.is_empty(),
        "hàm prelude khai báo mà backend không hạ (check XANH ⇒ build mã 3; ROADMAP 1.1): {missing:?}"
    );
    for (f, why) in FIXTURES.iter().chain(HANDLED_ELSEWHERE.iter()) {
        assert!(
            keys.iter().any(|k| k == f),
            "fixture `{f}` ({why}) không còn trong prelude: bỏ khỏi danh sách"
        );
    }
    // các khai báo đã GỠ (Kiểm kê GĐ1): không được quay lại khi chưa hạ
    for gone in ["$prelude::Cap<Net>::connect", "$prelude::Cap<Fs>::sub"] {
        assert!(!keys.iter().any(|k| k == gone), "{gone} quay lại prelude");
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// `gritc run --json` một mẫu; trả (mã thoát của gritc, giá trị `main` dạng chuỗi).
fn run(file: &Path, backend: &str, profile: &str, env: &[(&str, &str)]) -> (Option<i32>, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_gritc"));
    c.args([
        "run",
        "--json",
        &format!("--backend={backend}"),
        &format!("--profile={profile}"),
    ])
    .arg(file);
    for (k, v) in env {
        c.env(k, v);
    }
    c.env_remove("GRIT_PRELUDE_UNSET");
    let o = c.output().expect("chạy gritc");
    let text = String::from_utf8_lossy(&o.stdout).into_owned();
    let line = text
        .lines()
        .rev()
        .find(|l| l.starts_with('{'))
        .unwrap_or("");
    let v: serde_json::Value = serde_json::from_str(line).unwrap_or_else(|e| {
        panic!(
            "JSON hỏng ({e}): {text}\n{}",
            String::from_utf8_lossy(&o.stderr)
        )
    });
    (
        o.status.code(),
        v["run"]["value"].as_str().unwrap_or("").to_string(),
    )
}

fn value_is(raw: &str, want: &str) -> bool {
    raw == want || raw.strip_prefix("Int(").and_then(|s| s.split(',').next()) == Some(want)
}

#[test]
fn option_is_some_and_unwrap_run_on_both_backends() {
    let f = root().join("tests/pass/run_option_is_some_unwrap.gt");
    for (backend, profile) in [
        ("interpreter", "dev"),
        ("llvm", "dev"),
        ("llvm", "release-o2"),
    ] {
        let (code, v) = run(&f, backend, profile, &[]);
        assert_eq!(code, Some(0), "{backend}/{profile}: {v}");
        assert!(
            value_is(&v, "0"),
            "{backend}/{profile}: main trả {v}, kỳ vọng 0"
        );
    }
}

#[test]
fn env_var_reads_present_missing_and_non_ascii_values() {
    let f = root().join("tests/pass/run_env_var.gt");
    for profile in ["dev", "release-o2"] {
        // có, giá trị UTF-8 nhiều byte (7 byte "héllo!" = h é(2) l l o !) ⇒ main trả độ dài + 100 khi biến kia vắng
        let (code, v) = run(&f, "llvm", profile, &[("GRIT_PRELUDE_T", "héllo!")]);
        assert_eq!(code, Some(0), "{profile}: {v}");
        assert!(value_is(&v, "107"), "{profile}: main trả {v}, kỳ vọng 107");
        // vắng ⇒ None
        let (code, v) = run(&f, "llvm", profile, &[]);
        assert_eq!(code, Some(0), "{profile}: {v}");
        assert!(
            value_is(&v, "1"),
            "{profile}: main trả {v}, kỳ vọng 1 (None)"
        );
        // có nhưng rỗng ⇒ Some("") (khác None)
        let (code, v) = run(&f, "llvm", profile, &[("GRIT_PRELUDE_T", "")]);
        assert_eq!(code, Some(0), "{profile}: {v}");
        assert!(value_is(&v, "100"), "{profile}: main trả {v}, kỳ vọng 100");
    }
}

#[test]
fn clock_now_is_a_plausible_wall_clock() {
    let f = root().join("tests/pass/run_clock_now.gt");
    for profile in ["dev", "release-o2"] {
        let (code, v) = run(&f, "llvm", profile, &[]);
        assert_eq!(code, Some(0), "{profile}: {v}");
        assert!(value_is(&v, "0"), "{profile}: main trả {v}, kỳ vọng 0");
    }
}

#[test]
fn unwrap_contract_runs_for_concrete_generic_trait_and_initializer_calls() {
    for profile in ["dev", "release", "release-o2"] {
        for (file, want) in [
            ("tests/pass/option_result_copy.gt", None),
            ("crates/gt-driver/tests/optcopy/ocmany.gt", Some("7")),
        ] {
            let (status, value) = run(&root().join(file), "llvm", profile, &[]);
            assert_eq!(status, Some(0), "{file} {profile}");
            if let Some(want) = want {
                assert!(value_is(&value, want), "{profile}: {value}");
            }
        }
    }
}

#[test]
fn unwrap_none_aborts_on_precondition() {
    for file in ["ocnone.gt", "fieldnone.gt"] {
        for (backend, profile) in [
            ("interpreter", "dev"),
            ("llvm", "dev"),
            ("llvm", "release"),
            ("llvm", "release-o2"),
        ] {
            let o = Command::new(env!("CARGO_BIN_EXE_gritc"))
                .args([
                    "run",
                    "--json",
                    &format!("--backend={backend}"),
                    &format!("--profile={profile}"),
                ])
                .arg(root().join("crates/gt-driver/tests/optcopy").join(file))
                .output()
                .expect("gritc run");
            let v: serde_json::Value = serde_json::from_slice(&o.stdout).expect("JSON");
            assert_eq!(o.status.code(), Some(70), "{file} {backend}/{profile}: {v}");
            assert_eq!(v["run"]["exit_status"], 70);
            assert_eq!(v["run"]["abort_kind"], "precondition");
        }
    }
}

#[test]
fn expected_unwrap_symbols_only_include_called_contracts() {
    use gt_types::{IntTy, Ty, instance_name};
    let res = check(
        &[SourceInput {
            name: "main.gt".into(),
            text: include_str!("optcopy/ocnone.gt").into(),
        }],
        &Options::default(),
    )
    .expect("check");
    let art = res.open_gate().expect("cổng");
    let names = gt_codegen_llvm::expected_instances(&art.types, &art.mir.bodies);
    let contract = art
        .mir
        .bodies
        .iter()
        .find(|b| b.key.ends_with("::unwrap⊳0"))
        .expect("unwrap⊳0");
    let key = &art.mir.keys[&contract.sig_node];
    let symbol = |k: &str, ty| instance_name(k, &[Ty::Int(ty)], &art.types.resolve.defs).0;
    assert!(names.contains(&symbol(&contract.key, IntTy::U8)));
    assert!(!names.contains(&symbol(key, IntTy::U8)));
    assert!(!names.contains(&symbol(&contract.key, IntTy::U16)));
}
