//! Binary `gritc` THẬT, kiểm ở mức tiến trình (ADR-028 §3): mã thoát phân vùng, "ĐỎ/ICE ⇒ không output, không chạy", "VÀNG ⇒ chạy + in cảnh báo",
//! `--deny-yellow`, `explain`, `fmt`, lỗi dùng.
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn gritc() -> Command {
    Command::new(env!("CARGO_BIN_EXE_gritc"))
}

fn scratch(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("gritc_cli")
        .join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("tạo thư mục tạm");
    d
}

fn write(dir: &Path, name: &str, src: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, src).expect("ghi");
    p
}

fn code(o: &Output) -> i32 {
    o.status.code().expect("có mã thoát")
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

const GOOD: &str = "ƒ main() → u32 ! ∅ { 1u32 + 2u32 }\n";
const RED: &str = "ƒ main() → u8 ! ∅ { x: u8 ≔ 300; x }\n";
const YELLOW: &str = "ƒ main() → &str ! ∅ { k ≔ \"AKIAIOSFODNN7EXAMPLE\"; k }\n";
const ABORTS: &str = "ƒ main() → u8 ! ∅ { μs ≔ 250u8; ⟳ i in 0..10u32 { s ← s + 1; } s }\n";

#[test]
fn check_exit_codes_green_red_and_usage() {
    let d = scratch("check_codes");
    let good = write(&d, "good.gt", GOOD);
    let red = write(&d, "red.gt", RED);
    assert_eq!(
        code(&gritc().arg("check").arg(&good).output().expect("chạy")),
        0
    );
    let o = gritc().arg("check").arg(&red).output().expect("chạy");
    assert_eq!(code(&o), 1);
    assert!(err(&o).contains("E0601"), "{}", err(&o));
    assert!(err(&o).contains("backend: interpreter"));
    // lỗi dùng ⇒ 3 (không lẫn với ĐỎ = 1)
    for args in [
        vec![],
        vec!["bogus"],
        vec!["check"],
        vec!["check", "/không/có/tệp.gt"],
        vec!["check", "--checks=bogus", "x.gt"],
        vec!["check", "--lạ", "x.gt"],
        vec!["build", "-o"],
    ] {
        let o = gritc().args(&args).output().expect("chạy");
        assert_eq!(code(&o), 3, "{args:?}: {}", err(&o));
    }
}

/// Thư mục gói (`rig.toml`, mã trong `src/`): `gritc check` không đọc gói, nên không được xanh và phải chỉ sang `rig check`.
#[test]
fn check_on_a_package_directory_points_to_rig_check() {
    let d = scratch("check_package_dir");
    write(&d, "rig.toml", "");
    std::fs::create_dir_all(d.join("src")).expect("tạo src");
    write(&d.join("src"), "main.gt", RED);
    let o = gritc().arg("check").arg(&d).output().expect("chạy");
    assert_eq!(code(&o), 3, "{}", err(&o));
    assert!(err(&o).contains("rig check"), "{}", err(&o));
}

#[test]
fn check_on_a_package_with_loose_files_says_the_package_was_not_checked() {
    let d = scratch("check_package_loose");
    write(&d, "rig.toml", "");
    write(&d, "loose.gt", "ƒ main() ! ∅ { }\n");
    std::fs::create_dir_all(d.join("src")).expect("tạo src");
    write(&d.join("src"), "main.gt", RED);
    let o = gritc().arg("check").arg(&d).output().expect("chạy");
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert!(err(&o).contains("rig check"), "{}", err(&o));
}

#[test]
fn red_run_and_build_produce_no_output_and_never_execute() {
    let d = scratch("red_nothing");
    let red = write(&d, "red.gt", RED);
    let outp = d.join("red.gtmir");
    let o = gritc()
        .arg("build")
        .arg("--backend=interpreter")
        .arg(&red)
        .arg("-o")
        .arg(&outp)
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 1);
    assert!(!outp.exists(), "ĐỎ mà vẫn ghi gói");
    assert!(
        !Path::new(&format!("{}.tmp", outp.display())).exists(),
        "để lại tệp tạm"
    );
    let o = gritc()
        .arg("run")
        .arg("--backend=interpreter")
        .arg(&red)
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 1);
    assert!(!out(&o).contains("chạy xong"), "ĐỎ mà vẫn chạy");
    // không tệp nào khác sinh ra
    let names: Vec<String> = std::fs::read_dir(&d)
        .expect("dir")
        .map(|e| e.expect("e").file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["red.gt".to_string()], "{names:?}");
}

#[test]
fn ice_run_and_build_produce_no_output_and_never_execute() {
    let d = scratch("ice_nothing");
    let good = write(&d, "good.gt", GOOD);
    // chèn lỗi vào MỌI loại pass: panic ⇒ ICE (2); bỏ pass ⇒ thiếu pass bắt buộc ⇒ ICE (2)
    for fault in [
        "panic:m6.borrowck",
        "panic:m7.obligations",
        "panic:m7.const_bounds",
        "panic:m5.return_paths",
        "panic:m8.termination",
        "panic:m9.secrets",
        "skip:m7.obligations",
        "skip:m5.mir",
        "skip:m8.conc",
        "skip:selftest",
    ] {
        let outp = d.join("g.gtmir");
        let _ = std::fs::remove_file(&outp);
        let o = gritc()
            .env("GRITC_FAULT", fault)
            .arg("run")
            .arg("--backend=interpreter")
            .arg(&good)
            .output()
            .expect("chạy");
        assert_eq!(code(&o), 2, "{fault}: {}", err(&o));
        assert!(!out(&o).contains("chạy xong"), "{fault}: ICE mà vẫn chạy");
        let o = gritc()
            .env("GRITC_FAULT", fault)
            .arg("build")
            .arg("--backend=interpreter")
            .arg(&good)
            .arg("-o")
            .arg(&outp)
            .output()
            .expect("chạy");
        assert_eq!(code(&o), 2, "{fault}");
        assert!(!outp.exists(), "{fault}: ICE mà vẫn ghi gói");
        assert!(err(&o).contains("ice"), "{fault}: {}", err(&o));
    }
}

#[test]
fn yellow_runs_and_warns_and_deny_yellow_blocks() {
    let d = scratch("yellow");
    let y = write(&d, "y.gt", YELLOW);
    let o = gritc()
        .arg("run")
        .arg("--backend=interpreter")
        .arg(&y)
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert!(err(&o).contains("S101"), "phải in cảnh báo: {}", err(&o));
    assert!(
        out(&o).contains("chạy xong"),
        "VÀNG phải vẫn chạy: {}",
        out(&o)
    );
    // --deny-yellow ⇒ ĐỎ: không chạy, không ghi gói
    let o = gritc()
        .arg("run")
        .arg("--backend=interpreter")
        .arg("--deny-yellow")
        .arg(&y)
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 1);
    assert!(!out(&o).contains("chạy xong"));
    let outp = d.join("y.gtmir");
    let o = gritc()
        .args(["build", "--deny-yellow", "--backend=interpreter"])
        .arg(&y)
        .arg("-o")
        .arg(&outp)
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 1);
    assert!(!outp.exists());
    // build VÀNG bình thường: ghi gói, mã 0
    let o = gritc()
        .arg("build")
        .arg("--backend=interpreter")
        .arg(&y)
        .arg("-o")
        .arg(&outp)
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 0);
    assert!(outp.exists());
}

#[test]
fn run_exit_codes_are_partitioned_from_check_codes_both_sides() {
    let d = scratch("partition");
    let good = write(&d, "good.gt", GOOD);
    let ab = write(&d, "ab.gt", ABORTS);
    let red = write(&d, "red.gt", RED);
    // phía gritc (giai đoạn check): ĐỎ ⇒ 1
    let c_red = code(
        &gritc()
            .arg("run")
            .arg("--backend=interpreter")
            .arg(&red)
            .output()
            .expect("chạy"),
    );
    assert_eq!(c_red, 1);
    // phía chương trình (giai đoạn run): bình thường ⇒ 0, abort ⇒ 70
    assert_eq!(
        code(
            &gritc()
                .arg("run")
                .arg("--backend=interpreter")
                .arg(&good)
                .output()
                .expect("chạy")
        ),
        0
    );
    let o = gritc()
        .arg("run")
        .arg("--backend=interpreter")
        .arg(&ab)
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 70, "{}{}", out(&o), err(&o));
    assert!(err(&o).contains("abort"));
    // 70 không bao giờ là mã của gritc ở giai đoạn check
    assert!(![0, 1, 2, 3].contains(&70));
    // JSON nói rõ giai đoạn và khớp mã thoát
    let o = gritc()
        .args(["run", "--json", "--backend=interpreter"])
        .arg(&ab)
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 70);
    let j = out(&o);
    assert!(j.contains("\"phase\":\"run\""), "{j}");
    assert!(
        j.contains("\"exit_status\":70") && j.contains("\"aborted\":true"),
        "{j}"
    );
    assert!(j.contains("\"backend\":\"interpreter\""));
    let o = gritc()
        .args(["run", "--json", "--backend=interpreter"])
        .arg(&red)
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 1);
    let j = out(&o);
    assert!(
        j.contains("\"phase\":\"check\"")
            && j.contains("\"verdict\":\"red\"")
            && !j.contains("\"run\":"),
        "{j}"
    );
}

#[test]
fn json_output_has_backend_checks_and_passes() {
    let d = scratch("json");
    let good = write(
        &d,
        "good.gt",
        "ƒ main() → u32 ! ∅ { xs ≔ [1u32, 2u32]; xs[0] + xs[1] }\n",
    );
    let o = gritc()
        .args(["check", "--json"])
        .arg(&good)
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 0);
    let j = out(&o);
    for need in [
        "\"schema_version\":1",
        "\"tool\":\"gritc\"",
        "\"backend\":\"interpreter\"",
        "\"phase\":\"check\"",
        "\"verdict\":\"green\"",
        "\"checks\":{\"mode\":\"all\"",
        "{\"name\":\"m7.const_bounds\",\"status\":\"done\"}",
        "{\"name\":\"m5.return_paths\",\"status\":\"done\"}",
    ] {
        assert!(j.contains(need), "thiếu {need}: {j}");
    }
    // chế độ proven
    let o = gritc()
        .args(["check", "--json", "--checks=proven"])
        .arg(&good)
        .output()
        .expect("chạy");
    assert!(out(&o).contains("\"checks\":{\"mode\":\"proven\""));
}

#[test]
fn build_package_is_deterministic_and_attested() {
    let d = scratch("package");
    let g = write(&d, "g.gt", GOOD);
    let p1 = d.join("a.gtmir");
    let p2 = d.join("b.gtmir");
    assert_eq!(
        code(
            &gritc()
                .arg("build")
                .arg("--backend=interpreter")
                .arg(&g)
                .arg("-o")
                .arg(&p1)
                .output()
                .expect("chạy")
        ),
        0
    );
    assert_eq!(
        code(
            &gritc()
                .arg("build")
                .arg("--backend=interpreter")
                .arg(&g)
                .arg("-o")
                .arg(&p2)
                .output()
                .expect("chạy")
        ),
        0
    );
    let (a, b) = (
        std::fs::read_to_string(&p1).expect("đọc"),
        std::fs::read_to_string(&p2).expect("đọc"),
    );
    assert_eq!(a, b, "cùng nguồn + cùng phiên bản ⇒ cùng gói (D9)");
    assert!(a.starts_with("GTMIR1\nattestation: "));
    assert!(a.contains("backend: interpreter\nchecks: all\n"));
    let att = a
        .lines()
        .nth(1)
        .expect("dòng")
        .trim_start_matches("attestation: ");
    assert_eq!(att.len(), 64);
    // đổi nguồn ⇒ đổi attestation
    let g2 = write(&d, "g2.gt", "ƒ main() → u32 ! ∅ { 1u32 + 4u32 }\n");
    let p3 = d.join("c.gtmir");
    assert_eq!(
        code(
            &gritc()
                .arg("build")
                .arg("--backend=interpreter")
                .arg(&g2)
                .arg("-o")
                .arg(&p3)
                .output()
                .expect("chạy")
        ),
        0
    );
    let c = std::fs::read_to_string(&p3).expect("đọc");
    assert_ne!(c.lines().nth(1), a.lines().nth(1));
}

#[test]
fn explain_reads_docs_errors() {
    let o = gritc().args(["explain", "E0601"]).output().expect("chạy");
    assert_eq!(code(&o), 0);
    assert!(out(&o).contains("E0601"));
    for c in ["S101", "N1401", "E1401", "E0502", "E0503", "E0701"] {
        let o = gritc().args(["explain", c]).output().expect("chạy");
        assert_eq!(code(&o), 0, "{c}");
        assert!(out(&o).contains(c));
    }
    assert_eq!(
        code(&gritc().args(["explain", "E7777"]).output().expect("chạy")),
        3
    );
    assert_eq!(
        code(&gritc().args(["explain", "xyz"]).output().expect("chạy")),
        3
    );
    assert_eq!(code(&gritc().args(["explain"]).output().expect("chạy")), 3);
}

#[test]
fn fmt_rewrites_checks_and_refuses_without_touching_the_file() {
    let d = scratch("fmt");
    let messy = "ƒ   main( )  →  u32 !  ∅ {   1u32+2u32 }\n";
    let f = write(&d, "m.gt", messy);
    // --check: chưa chuẩn ⇒ 1, không sửa tệp
    let o = gritc()
        .args(["fmt", "--check"])
        .arg(&f)
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 1);
    assert_eq!(std::fs::read_to_string(&f).expect("đọc"), messy);
    // định dạng thật
    assert_eq!(code(&gritc().arg("fmt").arg(&f).output().expect("chạy")), 0);
    let after = std::fs::read_to_string(&f).expect("đọc");
    assert_ne!(after, messy);
    assert_eq!(
        code(
            &gritc()
                .args(["fmt", "--check"])
                .arg(&f)
                .output()
                .expect("chạy")
        ),
        0
    );
    // lần hai không đổi (idempotent)
    assert_eq!(code(&gritc().arg("fmt").arg(&f).output().expect("chạy")), 0);
    assert_eq!(std::fs::read_to_string(&f).expect("đọc"), after);
    // comment được giữ nguyên
    let c = write(
        &d,
        "c.gt",
        "// ghi chú đầu\nƒ main() → u32 ! ∅ {   1u32 } // cuối dòng\n",
    );
    assert_eq!(code(&gritc().arg("fmt").arg(&c).output().expect("chạy")), 0);
    let ct = std::fs::read_to_string(&c).expect("đọc");
    assert!(
        ct.contains("// ghi chú đầu") && ct.contains("// cuối dòng"),
        "{ct}"
    );
    // lỗi cú pháp ⇒ từ chối (1), tệp nguyên vẹn
    let bad = "ƒ main( → { \n";
    let b = write(&d, "b.gt", bad);
    let o = gritc().arg("fmt").arg(&b).output().expect("chạy");
    assert_eq!(code(&o), 1, "{}", err(&o));
    assert_eq!(std::fs::read_to_string(&b).expect("đọc"), bad);
}

#[test]
fn directory_input_and_version() {
    let d = scratch("dir");
    write(&d, "a.gt", "▢ P { x: i32 }\n");
    write(&d, "main.gt", "ƒ main() → u32 ! ∅ { 7u32 }\n");
    let o = gritc()
        .arg("run")
        .arg("--backend=interpreter")
        .arg(&d)
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 0, "{}{}", out(&o), err(&o));
    assert!(out(&o).contains("Int(7"));
    let o = gritc().arg("--version").output().expect("chạy");
    assert_eq!(code(&o), 0);
    let want = if cfg!(feature = "llvm") {
        "backend mặc định: llvm"
    } else {
        "backend mặc định: interpreter"
    };
    assert!(out(&o).contains(want), "{}", out(&o));
}

/// G1 (Seed 1.0): tệp được chỉ định là module gốc BẤT KỂ tên (trước đây `01_add.gt`, `my-prog.gt`, `in.gt` bị từ chối với `BadModuleName`).
#[test]
fn file_with_non_identifier_name_is_accepted_as_the_root_module() {
    let d = scratch("badname");
    for (name, ok) in [
        ("01_add.gt", true),
        ("my-prog.gt", true),
        ("in.gt", true),
        ("tên-chương-trình.gt", true),
        ("plain.gt", true),
    ] {
        write(&d, name, "ƒ main() → u32 ! ∅ { 7u32 }\n");
        let o = gritc()
            .args(["run", "--backend=interpreter"])
            .arg(d.join(name))
            .output()
            .expect("chạy");
        assert_eq!(code(&o) == 0, ok, "{name}: {}{}", out(&o), err(&o));
        assert!(out(&o).contains("Int(7"), "{name}: {}{}", out(&o), err(&o));
    }
    // chẩn đoán vẫn trỏ về tên tệp người dùng nhìn thấy được (đã chuẩn hoá thành định danh hợp lệ)
    write(&d, "7bad-name.gt", "ƒ main() → u32 ! ∅ { true }\n");
    let o = gritc()
        .arg("check")
        .arg(d.join("7bad-name.gt"))
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 1, "{}{}", out(&o), err(&o));
    assert!(
        out(&o).contains("E0301") || err(&o).contains("E0301"),
        "{}{}",
        out(&o),
        err(&o)
    );
}

/// Seed 1.0 S5a: `gritc doctor` kiểm môi trường bằng lần dựng+chạy THẬT một chương trình nhỏ và báo cách sửa khi hỏng.
#[cfg(feature = "llvm")]
#[test]
fn doctor_passes_on_a_healthy_environment_and_explains_failures() {
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_gritc"))
        .arg("doctor")
        .output()
        .expect("chạy gritc doctor");
    let out = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(0), "{out}");
    for needle in [
        "gritc doctor",
        "runtime",
        "trình liên kết",
        "thư mục tạm",
        "dựng và chạy thử",
        "doctor: XANH",
    ] {
        assert!(out.contains(needle), "thiếu `{needle}`:\n{out}");
    }
    // runtime hỏng ⇒ mã 3, nêu GRIT_RT_LIB và cách sửa
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_gritc"))
        .arg("doctor")
        .env("GRIT_RT_LIB", "/không/tồn/tại/libgt_rt.a")
        .output()
        .expect("chạy gritc doctor");
    let out = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(3), "{out}");
    assert!(
        out.contains("GRIT_RT_LIB") && out.contains("doctor: ĐỎ"),
        "{out}"
    );
}

/// FB-CLI-1: `-o` không được nuốt cờ đứng sau, và không bị bỏ qua im lặng ở lệnh không ghi tệp (`fmt a.gt -o b.gt` từng ghi đè `a.gt`).
#[test]
fn output_flag_is_refused_where_it_would_be_ignored_or_swallow_a_flag() {
    let d = scratch("cli_output_flag");
    let src = "ƒ main() → i32 ! ∅ {    1 +% 2 }\n";
    let a = write(&d, "a.gt", src);
    let b = d.join("b.gt");
    let o = gritc()
        .arg("fmt")
        .arg(&a)
        .arg("-o")
        .arg(&b)
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 3, "{}", err(&o));
    assert_eq!(
        std::fs::read_to_string(&a).expect("đọc"),
        src,
        "tệp gốc không được đổi"
    );
    let o = gritc()
        .current_dir(&d)
        .args(["build", "a.gt", "-o", "--deny-yellow"])
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 3, "{}", err(&o));
    let o = gritc()
        .arg("run")
        .arg(&a)
        .arg("--check")
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 3, "{}", err(&o));
}

/// FB-CLI-1: thiếu `main` là lỗi dùng (mã 3 theo bảng mã thoát), không phải lỗi nội bộ (mã 2).
#[test]
fn running_a_library_file_is_a_usage_error() {
    let d = scratch("cli_no_main");
    let lib = write(&d, "lib.gt", "ƒ f() → i32 ! ∅ { 1 }\n");
    for extra in [&["--backend=interpreter"][..], &[][..]] {
        let o = gritc()
            .arg("run")
            .arg(&lib)
            .args(extra)
            .output()
            .expect("chạy");
        assert_eq!(code(&o), 3, "{extra:?}: {}", err(&o));
        assert!(err(&o).contains("main"), "{}", err(&o));
    }
}

/// FB-INTERP-HEAP-1: khối heap chứa `Secret` đã xoá không phải khối đã trả.
#[test]
fn the_interpreter_drops_an_owned_secret_once() {
    let d = scratch("cli_owned_secret");
    let p = write(
        &d,
        "p.gt",
        "ƒ main() → i32 ! {mem} { c ≔ root_alloc(); o ≔ Owned::new(&c, Secret::new(42)); 0 }\n",
    );
    let o = gritc()
        .arg("run")
        .arg(&p)
        .arg("--backend=interpreter")
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 0, "{}", err(&o));
}

#[cfg(feature = "llvm")]
#[test]
fn drvx_raw_output() {
    let src = write(
        &scratch("raw"),
        "main.gt",
        r#"ƒ main() → u8 ! {io} { out ≔ root_out(); out.write_str("truoc\n"); out.write_bytes(&[255u8]); out.write_str("sau\n"); 1u8 }"#,
    );
    for json in [false, true] {
        let mut c = gritc();
        c.args(["run", "--backend=llvm"]).arg(&src);
        if json {
            c.arg("--json");
        }
        let o = c.output().unwrap();
        assert_eq!(code(&o), 0, "{}", err(&o));
        if json {
            assert!(
                std::str::from_utf8(&o.stdout)
                    .unwrap()
                    .starts_with("truoc\n�sau\n")
            );
        } else {
            assert!(o.stdout.starts_with(b"truoc\n\xffsau\n"));
        }
    }
}

#[cfg(unix)]
#[test]
fn drvx_bad_arg() {
    use std::os::unix::ffi::OsStrExt;
    let o = gritc()
        .arg("check")
        .arg(std::ffi::OsStr::from_bytes(b"\xff.gt"))
        .output()
        .unwrap();
    assert_eq!(code(&o), 3);
    assert!(err(&o).contains("UTF-8"));
}

#[cfg(unix)]
#[test]
fn drvx_fmt_link() {
    let d = scratch("fmt_link");
    let src = write(&d, "orig.gt", "ƒ main()→u8 ! ∅{1u8}\n");
    let link = d.join("link.gt");
    std::os::unix::fs::symlink(&src, &link).unwrap();
    let o = gritc().arg("fmt").arg(&link).output().unwrap();
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert!(link.is_symlink());
    assert!(std::fs::read_to_string(src).unwrap().contains(" → "));
}

#[test]
fn drvx_neighbors() {
    for (cmd, backend, temp) in [
        ("fmt", "", "main.gt.tmp"),
        ("build", "interpreter", "out.tmp"),
        ("build", "llvm", "out.obj"),
    ] {
        if backend == "llvm" && !cfg!(feature = "llvm") {
            continue;
        }
        let d = scratch(&format!("neighbors{backend}"));
        let src = write(&d, "main.gt", "ƒ main()→u8 ! ∅{1u8}\n");
        let keep = write(&d, temp, "keep");
        let mut c = gritc();
        c.arg(cmd).arg(src);
        if cmd == "build" {
            c.arg(format!("--backend={backend}"))
                .arg("-o")
                .arg(d.join("out"));
        }
        let o = c.output().unwrap();
        assert_eq!(code(&o), 0, "{}", err(&o));
        assert_eq!(std::fs::read_to_string(keep).unwrap(), "keep");
    }
}

#[test]
fn drvx_flags() {
    let d = scratch("dxflags");
    let src = write(&d, "main.gt", "ƒ main() → u8 ! ∅ { 1u8 }\n");
    for args in [
        vec!["check", "--backend=interpreter", src.to_str().unwrap()],
        vec!["fmt", "--json", src.to_str().unwrap()],
        vec!["lsp", "extra"],
        vec!["doctor", "--json"],
        vec!["explain", "E0601", "--verbose"],
    ] {
        assert_eq!(code(&gritc().args(&args).output().unwrap()), 3, "{args:?}");
    }
}
#[test]
fn drvx_backend() {
    let src = write(
        &scratch("dxbackend"),
        "main.gt",
        "ƒ main() → u8 ! ∅ { true }\n",
    );
    let o = gritc()
        .args(["build", "--backend=llvm", "--json"])
        .arg(src)
        .output()
        .unwrap();
    assert_eq!(code(&o), 1);
    assert!(out(&o).contains("\"backend\":\"llvm\""));
}
#[test]
fn drvx_verbose() {
    let src = write(
        &scratch("dxverbose"),
        "main.gt",
        "ƒ f(a: u8) → u8 ! ∅ { μi ≔ a; ⟳ i != 14u8 { i ← i + 1u8; } i }\nƒ main() → u8 ! ∅ { f(3u8) }\n",
    );
    let o = gritc()
        .args([
            "run",
            "--backend=interpreter",
            "--term=ranking",
            "--verbose",
            "--json",
        ])
        .arg(src)
        .output()
        .unwrap();
    assert_eq!(code(&o), 0);
    assert!(err(&o).contains("R8:"));
}

#[cfg(unix)]
#[test]
fn rigx_fmt_preserves_mode() {
    use std::os::unix::fs::PermissionsExt;
    let d = scratch("fmt_mode");
    let f = write(&d, "m.gt", "ƒ main()→u8 ! ∅{1u8}\n");
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o750)).unwrap();
    assert_eq!(code(&gritc().arg("fmt").arg(&f).output().unwrap()), 0);
    assert!(std::fs::read_to_string(&f).unwrap().contains(" → "));
    assert_eq!(
        std::fs::metadata(f).unwrap().permissions().mode() & 0o777,
        0o750
    );
}

#[test]
fn drvx_failed_replacement_cleans_up_the_neighbor() {
    let d = scratch("replace_directory");
    let dest = d.join("occupied");
    std::fs::create_dir(&dest).unwrap();
    assert!(gt_driver::runner::replace_file(&dest, b"x").is_err());
    assert!(dest.is_dir());
    assert_eq!(std::fs::read_dir(d).unwrap().count(), 1);
}

#[test]
fn drvx_replacement_skips_target_and_occupied_names() {
    // Tiến trình mới để tên tạm đầu tiên có số thứ tự xác định.
    if std::env::var_os("GRIT_TEST_NEIGHBOR_CHILD").is_none() {
        let child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "drvx_replacement_skips_target_and_occupied_names",
                "--test-threads=2",
            ])
            .env("GRIT_TEST_NEIGHBOR_CHILD", "1")
            .output()
            .unwrap();
        assert!(child.status.success(), "{}", out(&child));
        return;
    }
    let d = scratch("neighbor_conflict");
    let path = |i| d.join(format!(".grit-{}-{i}.tmp", std::process::id()));
    for i in 1..64 {
        std::fs::write(path(i), b"keep").unwrap();
    }
    // Chỉ còn đích trống, không được dùng chính đích làm tệp tạm.
    assert!(gt_driver::runner::replace_file(&path(0), b"x").is_err());
    assert!(!path(0).exists());
    gt_driver::runner::replace_file(&path(64), b"ok").unwrap();
    assert_eq!(std::fs::read(path(64)).unwrap(), b"ok");
    for i in 1..64 {
        assert_eq!(std::fs::read(path(i)).unwrap(), b"keep");
    }
}

#[cfg(all(feature = "llvm", unix))]
#[test]
fn drvx_timeout_api_forwards_non_utf8_bytes() {
    use std::os::unix::fs::PermissionsExt;
    if std::env::var_os("GRIT_TEST_RAW_CHILD").is_some() {
        let exe = write(
            &scratch("raw_timeout"),
            "emit",
            "#!/bin/sh\nprintf '\\377'\n",
        );
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o700)).unwrap();
        let _ = gt_driver::native::run_exe_timeout(&exe, Some(std::time::Duration::from_secs(5)));
        return;
    }
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "drvx_timeout_api_forwards_non_utf8_bytes",
            "--test-threads=2",
            "--nocapture",
        ])
        .env("GRIT_TEST_RAW_CHILD", "1")
        .output()
        .unwrap();
    assert!(child.status.success());
    assert!(child.stdout.contains(&0xff));
}

#[cfg(feature = "llvm")]
#[test]
fn runx_1_private_streams() {
    let d = scratch("private_streams");
    let exe = d.join("app.exe");
    let mut res = gt_driver::check(
        &[gt_resolve::SourceInput {
            name: "main.gt".into(),
            text: GOOD.into(),
        }],
        &gt_driver::Options::default(),
    )
    .unwrap();
    let art = res.take_gated().unwrap();
    let att = gt_driver::pipeline::attestation(&res, &gt_driver::pipeline::mir_dump(&art));
    gt_driver::native::build_exe(&art, &exe, true, &att).unwrap();
    for ext in ["result", "stdout", "stderr"] {
        write(&d, &format!("app.exe.{ext}"), "keep");
    }
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| assert_eq!(gt_driver::native::run_exe(&exe).value.as_deref(), Some("3")));
        }
    });
    assert_eq!(d.read_dir().unwrap().count(), 4);
    for ext in ["result", "stdout", "stderr"] {
        assert_eq!(
            std::fs::read(d.join(format!("app.exe.{ext}"))).unwrap(),
            b"keep"
        );
    }
}

#[cfg(feature = "llvm")]
#[test]
fn runx_2_bad_object_preserves_output() {
    let d = scratch("bad_obj");
    let exe = write(&d, "app.exe", "keep");
    let error = gt_driver::native::link_object(b"invalid object", &exe).unwrap_err();
    assert_ne!(error.exit_code(), 0);
    assert_eq!(std::fs::read(exe).unwrap(), b"keep");
    assert_eq!(d.read_dir().unwrap().count(), 1);
}

#[cfg(all(feature = "llvm", unix))]
#[test]
fn runx_2_linker_success_without_output_is_an_error() {
    use std::os::unix::fs::PermissionsExt;
    let d = scratch("empty_link");
    let src = write(&d, "main.gt", GOOD);
    let exe = write(&d, "app.exe", "keep");
    let cc = write(&d, "cc", "#!/bin/sh\nexit 0\n");
    std::fs::set_permissions(&cc, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", d.display(), std::env::var("PATH").unwrap());
    let o = gritc()
        .env("PATH", path)
        .arg("build")
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert_ne!(o.status.code(), Some(0), "{err}");
    assert!(err.contains("liên kết thất bại"), "{err}");
    assert_eq!(std::fs::read(&exe).unwrap(), b"keep");
}

#[test]
fn runx_3_closed_pipe_keeps_exit_code() {
    use std::process::Stdio;
    let d = scratch("pipe");
    for backend in ["interpreter", "llvm"] {
        if backend == "llvm" && !cfg!(feature = "llvm") {
            continue;
        }
        let mut cases = vec![(GOOD, 0), (ABORTS, 70)];
        if backend == "llvm" {
            cases.insert(
                0,
                (
                    r#"ƒ main() ! {io} { out ≔ root_out(); out.write_str("hello\n"); }"#,
                    0,
                ),
            );
        }
        for (src, expected) in cases {
            let mut child = gritc()
                .arg("run")
                .arg(format!("--backend={backend}"))
                .arg(write(&d, "main.gt", src))
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            drop(child.stdout.take());
            drop(child.stderr.take());
            assert_eq!(child.wait().unwrap().code(), Some(expected), "{backend}");
        }
    }
}

#[test]
fn runx_6_late_error_survives_diagnostic_limit() {
    // M7 sinh 5050 ghi chú khác vị trí trước lỗi dừng ở M8.
    use std::fmt::Write;
    let mut src = String::new();
    for i in 0..50 {
        write!(src, "ƒ f{i}(x: u32) ! ∅ {{ ").unwrap();
        for n in 1..=101 {
            write!(src, "x + {n}u32; ").unwrap();
        }
        src.push_str("}\n");
    }
    src.push_str("ƒ main() ! ∅ { μi ≔ 0u32; ⟳ i < 10u32 { } }");
    let path = write(&scratch("late_error"), "many.gt", &src);
    let o = gritc()
        .args(["check", "--json"])
        .arg(path)
        .output()
        .unwrap();
    assert_eq!(code(&o), 1);
    let j: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let summary = &j["summary"];
    assert!(summary["notes"].as_u64().unwrap() + summary["truncated"].as_u64().unwrap() > 5000);
    assert!(out(&o).contains("\"E0701\""));
}

/// FB-RIGX-8: đích chỉ-đọc không được để lại tệp tạm (Windows không xoá được tệp tạm mang thuộc tính chỉ-đọc).
#[test]
fn rigx_readonly_target_leaves_no_temp() {
    let d = scratch("fmt_readonly");
    let f = write(&d, "m.gt", "ƒ main()→u8 ! ∅{1u8}\n");
    let old = std::fs::metadata(&f).unwrap().permissions();
    let mut ro = old.clone();
    ro.set_readonly(true);
    std::fs::set_permissions(&f, ro).unwrap();
    let o = gritc().arg("fmt").arg(&f).output().unwrap();
    let left = std::fs::read_dir(&d).unwrap().count();
    let changed = std::fs::read_to_string(&f).unwrap().contains(" → ");
    std::fs::set_permissions(&f, old).unwrap();
    assert_eq!(left, 1);
    assert_eq!(code(&o) == 0, changed);
}

/// FB-DRVY-1: không ghi được tệp ra là lỗi IO (3), không phải ICE (2).
#[cfg(feature = "llvm")]
#[test]
fn drvy_unwritable_output_is_an_io_error() {
    let d = scratch("drvy_out");
    let p = write(&d, "a.gt", GOOD);
    let o = gritc()
        .args(["build", "--backend=llvm", "-o"])
        .arg(d.join("absent").join("a.out"))
        .arg(&p)
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 3, "{}", err(&o));
}

/// FB-DRVY-2: bộ kiểm chứng ICE ở cả hai lượt thì không chứng minh được gì, `fmt` không được ghi tệp.
#[test]
fn drvy_fmt_does_not_trust_two_internal_errors() {
    let d = scratch("drvy_fmt");
    let src = "ƒ f(o: &Option<i32>) → i32 ! ∅ {⌥ o {Some(x) ↦ *x, None ↦ 0,}}\nƒ main() → i32 ! ∅ {f(&Some(1i32))}\n";
    let p = write(&d, "a.gt", src);
    let o = gritc()
        .arg("fmt")
        .arg(&p)
        .env("GRITC_FAULT", "mir:pat-mode")
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 2, "{}", err(&o));
    assert_eq!(std::fs::read_to_string(&p).expect("đọc"), src);
    let o = gritc().arg("fmt").arg(&p).output().expect("chạy");
    assert_eq!(code(&o), 0, "{}", err(&o));
}

/// FB-LOWX-1: `main` trả tổng hợp lớn (trên 1 024 ô) nhận ô đích ẩn; điểm vào phải truyền nó.
#[cfg(feature = "llvm")]
#[test]
fn lowx_main_returning_a_large_aggregate_builds_and_runs() {
    let d = scratch("lowx_main");
    for n in [1024, 1025] {
        let p = write(
            &d,
            "a.gt",
            &format!("ƒ main() → [i64; {n}] ! ∅ {{ [7i64; {n}] }}\n"),
        );
        for profile in ["dev", "release", "release-o2"] {
            let exe = d.join(format!("a-{n}-{profile}.exe"));
            let o = gritc()
                .args(["build", "--backend=llvm"])
                .arg(format!("--profile={profile}"))
                .arg("-o")
                .arg(&exe)
                .arg(&p)
                .output()
                .expect("chạy");
            assert_eq!(code(&o), 0, "{n} {profile}: {}", err(&o));
            assert_eq!(
                code(&Command::new(&exe).output().expect("chạy exe")),
                0,
                "{n} {profile}"
            );
        }
    }
}

#[cfg(feature = "llvm")]
#[test]
fn enumw_native_profiles() {
    let d = scratch("enumw");
    for (name, edition) in [("value", 1), ("nested", 1), ("drop", 1), ("try", 2)] {
        let dir = if edition == 2 { "ed2/pass" } else { "pass" };
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../tests/{dir}/enumw_{name}.gt"));
        for profile in ["dev", "release", "release-o2"] {
            let exe = d.join(format!("{name}-{profile}.exe"));
            let o = gritc()
                .args(["build", "--backend=llvm"])
                .arg(format!("--edition={edition}"))
                .arg(format!("--profile={profile}"))
                .arg("-o")
                .arg(&exe)
                .arg(&p)
                .output()
                .expect("chạy gritc");
            assert_eq!(code(&o), 0, "{name} {profile}: {}", err(&o));
            let o = Command::new(&exe).output().expect("chạy exe");
            assert_eq!(code(&o), 0, "{name} {profile}: {}", err(&o));
        }
    }
}

#[test]
fn msgx_static_spawn_suggests_llvm() {
    let p = write(
        &scratch("msgx_static"),
        "main.gt",
        "■ LIMIT: u32 ≔ 7u32;\nƒ worker(n: u32) ! ∅ { LIMIT; }\nƒ main() ! ∅ { spawn(worker, 1u32); }\n",
    );
    let o = gritc()
        .args(["run", "--backend=interpreter"])
        .arg(p)
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 2, "{}", err(&o));
    for part in ["spawn", "--backend=llvm"] {
        assert!(err(&o).contains(part), "{}", err(&o));
    }
}

#[test]
fn msgx_release_warns_only_on_stderr_for_interpreter() {
    let d = scratch("msgx_profile");
    let p = write(&d, "main.gt", GOOD);
    for cmd in ["run", "build"] {
        let invoke = |profile: &str| {
            let mut c = gritc();
            c.args([cmd, "--backend=interpreter", "--json", profile])
                .arg(&p);
            if cmd == "build" {
                c.arg("-o").arg(d.join("main.gtmir"));
            }
            c.output().expect("chạy")
        };
        let dev = invoke("--profile=dev");
        assert_eq!(code(&dev), 0, "{}", err(&dev));
        assert!(err(&dev).is_empty(), "{}", err(&dev));
        for profile in ["--profile=release", "--profile=release-o2"] {
            let o = invoke(profile);
            assert_eq!(code(&o), 0, "{}", err(&o));
            assert_eq!(out(&o), out(&dev));
            assert_eq!(err(&o).lines().count(), 1);
            assert!(err(&o).contains("chỉ có tác dụng với LLVM"), "{}", err(&o));
        }
    }
}

/// `gritc run tệp -- …`: mọi thứ sau `--` thuộc về chương trình, kể cả thứ trông như cờ của gritc, rỗng, có dấu cách hoặc là `--`.
#[test]
fn run_passes_everything_after_the_double_dash_to_the_program() {
    let d = scratch("run_args");
    let src = "ƒ main() ! {io} {
  env ≔ root_env();
  out ≔ root_out();
  μi ≔ 1usize;
  n ≔ env.arg_count();
  ⟳ i < n ↓ n - i { out.write_str(\"[\"); out.write_str(env.arg(i)); out.write_str(\"]\"); i ← i + 1usize; }
  out.write_str(\"\\n\");
}
";
    let p = write(&d, "args.gt", src);
    let run = |before: &[&str], after: &[&str]| {
        gritc()
            .arg("run")
            .args(before)
            .arg(&p)
            .arg("--")
            .args(after)
            .output()
            .expect("chạy")
    };
    let o = run(&["--backend=interpreter"], &["x"]);
    assert_eq!(code(&o), 3, "{}", err(&o));
    assert!(err(&o).contains("--backend=llvm"), "{}", err(&o));
    let o = gritc()
        .arg("check")
        .arg(&p)
        .arg("--")
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 3, "chỉ `run` nhận `--`");
    if cfg!(feature = "llvm") {
        let o = run(&[], &["a b", "", "--json", "--", "é"]);
        assert_eq!(code(&o), 0, "{}", err(&o));
        assert!(
            out(&o).starts_with("[a b][][--json][--][é]\n"),
            "{}",
            out(&o)
        );
        let o = run(&[], &[]);
        assert_eq!(code(&o), 0, "{}", err(&o));
        assert!(out(&o).starts_with('\n'), "{}", out(&o));
    }
}

/// `help`, và `--help`/`-h` sau bất kỳ lệnh nào: in cách dùng, thoát 0; sau `--` thì thuộc về chương trình.
#[test]
fn help_is_accepted_after_any_command() {
    for args in [
        &["help"][..],
        &["run", "--help"],
        &["check", "không-có.gt", "-h"],
        &["explain", "--help"],
    ] {
        let o = gritc().args(args).output().expect("chạy");
        assert_eq!(code(&o), 0, "{args:?}: {}", err(&o));
        assert!(out(&o).starts_with("dùng: gritc"), "{args:?}");
    }
    let o = gritc()
        .args(["run", "không-có.gt", "--", "--help"])
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 3);
}

#[test]
fn the_interpreter_says_it_has_no_io_and_is_not_an_internal_error() {
    let d = scratch("interp_lacks");
    let o = gritc()
        .args(["run", "--backend=interpreter"])
        .arg(write(
            &d,
            "main.gt",
            r#"ƒ main() ! {io} { out ≔ root_out(); out.write_str("hi\n"); }"#,
        ))
        .output()
        .expect("chạy");
    assert_eq!(code(&o), 3, "{}", err(&o));
    assert!(err(&o).contains("--backend=llvm"), "{}", err(&o));
    assert!(!err(&o).contains("lỗi nội bộ"), "{}", err(&o));
    // `--json` phải nói cùng một mã với tiến trình (từng báo 2 trong khi thoát 3)
    let j = gritc()
        .args(["run", "--backend=interpreter", "--json"])
        .arg(d.join("main.gt"))
        .output()
        .expect("chạy");
    assert_eq!(code(&j), 3, "{}", err(&j));
    assert!(out(&j).contains("\"exit_status\":3,"), "{}", out(&j));
}

#[test]
fn a_missing_core_function_is_named_without_internal_names() {
    let d = scratch("core_sqrt");
    let o = gritc()
        .arg("check")
        .arg(write(
            &d,
            "main.gt",
            "ƒ main() → f64 ! ∅ { core::sqrt(2.0f64) }\n",
        ))
        .output()
        .expect("chạy");
    let text = out(&o) + &err(&o);
    assert_eq!(code(&o), 1, "{text}");
    assert!(text.contains("`core` không có thành viên `sqrt`"), "{text}");
    assert!(text.contains("x.sqrt()"), "{text}");
    assert!(!text.contains("$prelude"), "{text}");
}
