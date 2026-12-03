//! ADR-P2-13 S4/S5 (I/O qua GLIR): mỗi mẫu `tests/pass/glir_io_*.gt` có quan sát ĐÚNG do TÍNH TAY (không phải "ba đường khớp nhau"): exe trực tiếp,
//! exe qua GLIR và thông dịch GLIR (mô hình I/O theo bộ cố định) đều phải ra đúng `Obs` kỳ vọng. `corpus_exe` đo ba đường khớp nhau trên cả corpus;
//! tệp này đóng lỗ "cả ba cùng sai" cho các mẫu I/O.
mod support;
use gt_driver::{Options, check};
use gt_resolve::SourceInput;
use std::collections::BTreeMap;
use support::{Built, Obs, Sandbox, build_both, default_sandbox, glir_obs, obs_eq, run_obs};

/// quan sát kỳ vọng của một mẫu trong hộp cát mặc định
struct Want {
    status: u8,
    stdout: &'static [u8],
    stderr: &'static [u8],
    value: Option<&'static str>,
    /// `Some(k)`: abort `k` (stderr của EXE = `stderr ++ <chẩn đoán của runtime> ++ "abort: k\n"`)
    abort: Option<&'static str>,
}

fn exe_obs(w: &Want, exe_stderr_extra: &[u8]) -> Obs {
    let mut stderr = w.stderr.to_vec();
    if let Some(k) = w.abort {
        stderr.extend_from_slice(exe_stderr_extra);
        stderr.extend_from_slice(format!("abort: {k}\n").as_bytes());
    }
    Obs {
        status: Ok(w.status),
        stdout: w.stdout.to_vec(),
        stderr,
        value: w.value.map(str::to_string),
        files: BTreeMap::new(),
        abort: None,
    }
}

fn model_obs(w: &Want) -> Obs {
    Obs {
        abort: w.abort.map(str::to_string),
        stderr: w.stderr.to_vec(),
        ..exe_obs(w, b"")
    }
}

/// dựng mẫu `name` (tên tệp trong `tests/pass`), chạy ba đường trong hộp cát do `mk` dựng, so với `w`
fn pin(name: &str, w: &Want, extra: &[u8], mk: impl Fn(&std::path::Path, &str) -> Sandbox) {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/pass")
        .join(name);
    let src = std::fs::read_to_string(&p).expect("đọc mẫu");
    let res = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src,
        }],
        &Options::default(),
    )
    .expect("check");
    let art = res.open_gate().expect("cổng mở");
    let stem = name.trim_end_matches(".gt");
    let dir = std::env::temp_dir().join(format!("gt-glir-io-{}-{stem}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("thư mục tạm");
    let both = match build_both(&res, art, &dir, stem) {
        Built::Ok(b) => b,
        Built::Skip(why) => panic!("{name}: không hạ được: {why}"),
        Built::Bad(e) => panic!("{name}: lỗi bộ hạ: {e}"),
    };
    assert!(both.guard.is_empty(), "{name}: Guard {:?}", both.guard);
    let sbx = mk(&dir, stem);
    let signed = gt_driver::runner::find_main(&art.obl.bodies)
        .ok()
        .and_then(|b| match b.return_ty() {
            gt_types::Ty::Int(it) => Some(it.signed()),
            _ => None,
        });
    let want_exe = exe_obs(w, extra);
    let d = run_obs(&dir, stem, "d", &sbx);
    let g = run_obs(&dir, stem, "g", &sbx);
    let i = glir_obs(&both, signed, &sbx.fix).expect("không hết nhiên liệu");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(d, want_exe, "{name}: exe trực tiếp");
    assert_eq!(g, want_exe, "{name}: exe qua GLIR");
    assert_eq!(i, model_obs(w), "{name}: thông dịch GLIR");
    // và bộ so chấp nhận cặp (mô hình, exe) — chốt dạng `S ++ X ++ abort`
    assert_eq!(obs_eq(&i, &g), Ok(()), "{name}");
}

#[test]
fn hello_prints_strings_bytes_and_unsigned_numbers() {
    // "hello\n" + "" + "héllo ⌥\n" + "0" + " " + u64::MAX + "\n"
    let w = Want {
        status: 0,
        stdout: "hello\nhéllo ⌥\n0 18446744073709551615\n".as_bytes(),
        stderr: b"",
        value: None,
        abort: None,
    };
    pin("glir_io_hello.gt", &w, b"", default_sandbox);
}

#[test]
fn stderr_is_separate_and_keeps_its_own_order() {
    let w = Want {
        status: 0,
        stdout: b"out1 42\n",
        stderr: b"err1 18446744073709551615\n",
        value: None,
        abort: None,
    };
    pin("glir_io_stderr.gt", &w, b"", default_sandbox);
}

#[test]
fn arg_count_counts_argv0_and_arg0_is_the_program_name() {
    // argv = ["prog"]: 1 đối số, "prog" dài 4; main trả arg_count = 1
    let w = Want {
        status: 0,
        stdout: b"1 prog 4\n",
        stderr: b"",
        value: Some("1"),
        abort: None,
    };
    pin("glir_io_args_count.gt", &w, b"", default_sandbox);
    // argv = ["prog", "xy"]: hai đối số
    let w = Want {
        stdout: b"2 prog 4\n",
        value: Some("2"),
        ..w
    };
    pin("glir_io_args_count.gt", &w, b"", |d, s| {
        support::sandbox_with(d, s, &["prog", "xy"], b"", &[], &[])
    });
}

#[test]
fn arg_out_of_range_aborts_after_the_earlier_output_in_order() {
    // stdout "before\n" và stderr "warn\n" đã ghi trước abort; runtime in một dòng chẩn đoán `arg_out_of_range: …` trước `abort: arg_out_of_range`
    let w = Want {
        status: 70,
        stdout: b"before\n",
        stderr: b"warn\n",
        value: None,
        abort: Some("arg_out_of_range"),
    };
    pin(
        "glir_io_arg_oob.gt",
        &w,
        "arg_out_of_range: đối số #1 không tồn tại\n".as_bytes(),
        default_sandbox,
    );
}
