//! Rig v0 (M11) ở mức tiến trình. Cần `LLVM-C.dll` trên PATH và `gt_rt.lib` đã dựng (xem docs/ENVIRONMENT.md) cho các test dựng exe.
use gt_driver::sha256::sha256_hex;
use std::path::Path;
use std::process::{Command, Output};

#[path = "../../gt-driver/tests/support/test_dir.rs"]
mod test_dir;
use test_dir::TestDir;

fn tmp(name: &str) -> TestDir {
    TestDir::new(&format!("rig-test-{name}"))
}

fn rig(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rig"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("chạy rig")
}

fn code(o: &Output) -> i32 {
    o.status.code().unwrap_or(-1)
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn write(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().expect("cha")).expect("tạo thư mục");
    std::fs::write(p, text).expect("ghi");
}

fn manifest(name: &str, deps: &[(&str, &str)]) -> String {
    let mut s = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n\n[dependencies]\n");
    for (n, p) in deps {
        s.push_str(&format!("{n} = {{ path = \"{p}\" }}\n"));
    }
    s
}

/// 3 gói: base ← mid ← app, và app cũng phụ thuộc thẳng base (hình thoi). Trả thư mục gốc chứa app/, mid/, base/.
fn three_packages(root: &Path, test_expect: u32) {
    write(&root.join("base"), "rig.toml", &manifest("base", &[]));
    write(
        &root.join("base"),
        "src/base.gt",
        "◈ ƒ add(a: u32, b: u32) → u32 ! ∅ { a +% b }\n",
    );
    write(
        &root.join("mid"),
        "rig.toml",
        &manifest("mid", &[("base", "../base")]),
    );
    write(
        &root.join("mid"),
        "src/mid.gt",
        "◈ ƒ add3(a: u32) → u32 ! ∅ { base::add(a, 3u32) }\n",
    );
    write(
        &root.join("app"),
        "rig.toml",
        &manifest("app", &[("base", "../base"), ("mid", "../mid")]),
    );
    write(
        &root.join("app"),
        "src/main.gt",
        "ƒ main() → u32 ! ∅ { mid::add3(base::add(1u32, 1u32)) }\n",
    );
    write(
        &root.join("app"),
        "tests/t_check.gt",
        &format!(
            "ƒ zero(x: u32) → u32 ! ∅ {{ x }}\nƒ bad() → u32 ! ∅ {{ 1u32 / zero(0u32) }}\nƒ main() ! ∅ {{ ⎇ mid::add3(base::add(1u32, 1u32)) == {test_expect}u32 {{ }} ⇝ {{ bad(); }} }}\n"
        ),
    );
}

fn sha_of(p: &Path) -> String {
    sha256_hex(&std::fs::read(p).expect("đọc exe"))
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("tạo");
    for e in std::fs::read_dir(from).expect("đọc").flatten() {
        let p = e.path();
        let t = to.join(e.file_name());
        if p.is_dir() {
            if e.file_name() == "target" {
                continue;
            }
            copy_dir(&p, &t);
        } else {
            std::fs::copy(&p, &t).expect("chép");
        }
    }
}

#[test]
fn new_check_build_run_roundtrip() {
    let d = tmp("new");
    let o = rig(&d, &["new", "hello"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let p = d.join("hello");
    assert!(
        p.join("rig.toml").is_file()
            && p.join("src/main.gt").is_file()
            && p.join("rig.lock").is_file()
    );
    assert_eq!(code(&rig(&p, &["check"])), 0);
    assert_eq!(
        code(&rig(&p, &["fmt", "--check"])),
        0,
        "gói mới phải đúng định dạng chuẩn"
    );
    let o = rig(&p, &["build"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert!(p.join("target/hello.exe").is_file());
    assert_eq!(code(&rig(&p, &["run"])), 0);
    // tên gói không hợp lệ / thư mục đã có
    assert_eq!(code(&rig(&d, &["new", "Bad-Name"])), 11);
    assert_ne!(code(&rig(&d, &["new", "hello"])), 0);
    // clean
    assert_eq!(code(&rig(&p, &["clean"])), 0);
    assert!(!p.join("target").exists());
}

#[test]
fn three_package_project_builds_runs_and_tests_with_diamond_loaded_once() {
    let d = tmp("three");
    three_packages(&d, 5);
    let app = d.join("app");
    let o = rig(&app, &["lock"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let lock = std::fs::read_to_string(app.join("rig.lock")).expect("lock");
    // hình thoi: base xuất hiện MỘT lần dù đi qua hai đường
    assert_eq!(lock.matches("[[package]]").count(), 3, "{lock}");
    assert_eq!(lock.matches("name = \"base\"").count(), 1, "{lock}");
    for l in lock.lines().filter(|l| l.starts_with("hash = ")) {
        let h = l
            .trim_start_matches("hash = \"sha256:")
            .trim_end_matches('"');
        assert!(
            h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()),
            "{l}"
        );
    }
    let o = rig(&app, &["build", "--locked"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert_eq!(code(&rig(&app, &["run"])), 0);
    let o = rig(&app, &["test"]);
    assert_eq!(code(&o), 0, "{}{}", out(&o), err(&o));
    assert!(
        out(&o).contains("test t_check ... ok") && out(&o).contains("1 qua, 0 hỏng"),
        "{}",
        out(&o)
    );
}

#[test]
fn failing_test_exits_1_and_names_the_abort() {
    let d = tmp("failtest");
    three_packages(&d, 6); // 1+1+3 = 5 ≠ 6 ⇒ chia cho 0 ⇒ abort
    let app = d.join("app");
    let o = rig(&app, &["test"]);
    assert_eq!(code(&o), 1, "{}{}", out(&o), err(&o));
    assert!(
        out(&o).contains("FAILED (abort: div_by_zero)"),
        "{}",
        out(&o)
    );
}

/// TIÊU CHÍ CỨNG của M11: hai lần build ⇒ exe GIỐNG HỆT (SHA-256); thử cả sau `rig clean` và khi dự án nằm ở thư mục khác.
#[test]
fn builds_are_reproducible_byte_for_byte() {
    let d = tmp("repro");
    three_packages(&d, 5);
    let app = d.join("app");
    assert_eq!(code(&rig(&app, &["build"])), 0);
    let exe = app.join("target/app.exe");
    let h1 = sha_of(&exe);
    assert_eq!(code(&rig(&app, &["build"])), 0);
    assert_eq!(sha_of(&exe), h1, "dựng lại ngay: khác nhau");
    assert_eq!(code(&rig(&app, &["clean"])), 0);
    assert_eq!(code(&rig(&app, &["build"])), 0);
    assert_eq!(sha_of(&exe), h1, "sau rig clean: khác nhau");
    // cùng nguồn ở đường dẫn khác ⇒ cùng nhị phân (không rò đường dẫn/thời gian)
    let d2 = tmp("repro2");
    for n in ["app", "mid", "base"] {
        copy_dir(&d.join(n), &d2.join(n));
    }
    std::thread::sleep(std::time::Duration::from_millis(1100)); // khác dấu thời gian tệp/đồng hồ
    assert_eq!(code(&rig(&d2.join("app"), &["build"])), 0);
    assert_eq!(
        sha_of(&d2.join("app/target/app.exe")),
        h1,
        "thư mục khác: khác nhau"
    );
}

#[test]
fn module_name_collisions_and_prefix_rule_are_loud_errors() {
    // luật tiền tố: tệp của gói phụ thuộc phải là <gói>.gt hoặc <gói>_….gt
    let d = tmp("prefix");
    write(&d.join("lib"), "rig.toml", &manifest("lib", &[]));
    write(&d.join("lib"), "src/helper.gt", "◈ ƒ f() → i32 ! ∅ { 1 }\n");
    write(
        &d.join("app"),
        "rig.toml",
        &manifest("app", &[("lib", "../lib")]),
    );
    write(&d.join("app"), "src/main.gt", "ƒ main() → i32 ! ∅ { 0 }\n");
    let o = rig(&d.join("app"), &["check"]);
    assert_eq!(code(&o), 11, "{}", err(&o));
    assert!(
        err(&o).contains("tiền tố tên gói") && err(&o).contains("helper.gt"),
        "{}",
        err(&o)
    );
    // hợp lệ: lib_util.gt và lib.gt
    std::fs::remove_file(d.join("lib/src/helper.gt")).expect("xoá");
    write(
        &d.join("lib"),
        "src/lib_util.gt",
        "◈ ƒ f() → i32 ! ∅ { 1 }\n",
    );
    assert_eq!(code(&rig(&d.join("app"), &["check"])), 0);
    // va chạm: gói gốc có tệp trùng tên module của gói phụ thuộc ⇒ lỗi rõ, KHÔNG im lặng chọn một
    write(
        &d.join("app"),
        "src/lib_util.gt",
        "◈ ƒ g() → i32 ! ∅ { 2 }\n",
    );
    let o = rig(&d.join("app"), &["check"]);
    assert_eq!(code(&o), 11, "{}", err(&o));
    assert!(
        err(&o).contains("module `lib_util` có ở cả gói `lib` và gói `app`"),
        "{}",
        err(&o)
    );
}

#[test]
fn dependency_cycles_and_same_name_two_paths_are_errors() {
    let d = tmp("graph");
    // vòng a → b → a
    write(&d.join("a"), "rig.toml", &manifest("a", &[("b", "../b")]));
    write(&d.join("a"), "src/main.gt", "ƒ main() → i32 ! ∅ { 0 }\n");
    write(&d.join("b"), "rig.toml", &manifest("b", &[("a", "../a")]));
    write(&d.join("b"), "src/b.gt", "◈ ƒ f() → i32 ! ∅ { 1 }\n");
    let o = rig(&d.join("a"), &["check"]);
    assert_eq!(code(&o), 11, "{}", err(&o));
    assert!(err(&o).contains("phụ thuộc vòng"), "{}", err(&o));
    // cùng tên `x` trỏ tới hai thư mục khác nhau (một trực tiếp, một qua `m`)
    let d = tmp("graph2");
    for dir in ["x1", "x2"] {
        write(&d.join(dir), "rig.toml", &manifest("x", &[]));
        write(&d.join(dir), "src/x.gt", "◈ ƒ f() → i32 ! ∅ { 1 }\n");
    }
    write(&d.join("m"), "rig.toml", &manifest("m", &[("x", "../x2")]));
    write(&d.join("m"), "src/m.gt", "◈ ƒ g() → i32 ! ∅ { 2 }\n");
    write(
        &d.join("app"),
        "rig.toml",
        &manifest("app", &[("x", "../x1"), ("m", "../m")]),
    );
    write(&d.join("app"), "src/main.gt", "ƒ main() → i32 ! ∅ { 0 }\n");
    let o = rig(&d.join("app"), &["check"]);
    assert_eq!(code(&o), 11, "{}", err(&o));
    assert!(
        err(&o).contains("hai gói khác nhau cùng tên `x`"),
        "{}",
        err(&o)
    );
    // tên khai ≠ tên thật của gói
    let d = tmp("graph3");
    write(&d.join("real"), "rig.toml", &manifest("real", &[]));
    write(&d.join("real"), "src/real.gt", "◈ ƒ f() → i32 ! ∅ { 1 }\n");
    write(
        &d.join("app"),
        "rig.toml",
        &manifest("app", &[("other", "../real")]),
    );
    write(&d.join("app"), "src/main.gt", "ƒ main() → i32 ! ∅ { 0 }\n");
    let o = rig(&d.join("app"), &["check"]);
    assert_eq!(code(&o), 11, "{}", err(&o));
    assert!(
        err(&o).contains("được khai là phụ thuộc `other`"),
        "{}",
        err(&o)
    );
}

#[test]
fn lock_missing_is_created_stale_is_always_refused_and_locked_flag_is_strict() {
    let d = tmp("lock");
    three_packages(&d, 5);
    let app = d.join("app");
    // thiếu lock + --locked ⇒ 10, và KHÔNG tạo lock
    let o = rig(&app, &["check", "--locked"]);
    assert_eq!(code(&o), 10, "{}", err(&o));
    assert!(!app.join("rig.lock").exists());
    // thiếu lock, không --locked ⇒ tạo
    let o = rig(&app, &["check"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert!(app.join("rig.lock").is_file() && err(&o).contains("đã tạo"));
    // sửa nội dung gói phụ thuộc ⇒ lệch ⇒ từ chối (có và không --locked), mã 10, nêu gói nào
    write(
        &d.join("base"),
        "src/base.gt",
        "◈ ƒ add(a: u32, b: u32) → u32 ! ∅ { a +% b +% 0u32 }\n",
    );
    for args in [
        &["check"][..],
        &["build"],
        &["check", "--locked"],
        &["run"],
        &["test"],
    ] {
        let o = rig(&app, args);
        assert_eq!(code(&o), 10, "{args:?}: {}", err(&o));
        assert!(
            err(&o).contains("gói `base` đã đổi nội dung"),
            "{args:?}: {}",
            err(&o)
        );
    }
    assert!(
        !app.join("target/app.exe").exists(),
        "lock lệch ⇒ không dựng"
    );
    // khoá lại có chủ đích
    assert_eq!(code(&rig(&app, &["lock"])), 0);
    assert_eq!(code(&rig(&app, &["check", "--locked"])), 0);
    // sửa tay rig.lock ⇒ lệch
    let l = std::fs::read_to_string(app.join("rig.lock")).expect("lock");
    let l2 = l.replacen("sha256:", "sha256:0", 1);
    std::fs::write(app.join("rig.lock"), l2).expect("ghi");
    assert_eq!(code(&rig(&app, &["check"])), 10);
}

/// Mã thoát ở HAI PHÍA: của gritc chuyển nguyên, của rig nằm vùng riêng 10–13 (không lẫn mã 3 của gritc).
#[test]
fn exit_codes_gritc_passthrough_and_rig_own_range() {
    let d = tmp("codes");
    let o = rig(&d, &["new", "p"]);
    assert_eq!(code(&o), 0);
    let p = d.join("p");
    // gritc ĐỎ ⇒ 1 (chuyển nguyên), KHÔNG exe
    write(&p, "src/main.gt", "ƒ main() → u32 ! ∅ { x }\n");
    assert_eq!(code(&rig(&p, &["lock"])), 0);
    let o = rig(&p, &["build"]);
    assert_eq!(code(&o), 1, "{}", err(&o));
    assert!(!p.join("target/p.exe").exists(), "ĐỎ ⇒ KHÔNG exe");
    assert_eq!(code(&rig(&p, &["check"])), 1);
    assert_eq!(code(&rig(&p, &["run"])), 1);
    // gritc báo đầu vào sai (tên module không hợp lệ) ⇒ mã 3 của gritc chuyển nguyên
    write(&p, "src/main.gt", "ƒ main() → i32 ! ∅ { 0 }\n");
    write(&p, "src/1bad.gt", "◈ ƒ f() → i32 ! ∅ { 1 }\n");
    assert_eq!(code(&rig(&p, &["lock"])), 0);
    let o = rig(&p, &["check"]);
    assert_eq!(code(&o), 3, "{}", err(&o));
    std::fs::remove_file(p.join("src/1bad.gt")).expect("xoá");
    assert_eq!(code(&rig(&p, &["lock"])), 0);
    // thiếu main ⇒ 11 (lỗi dự án của rig, không phải ICE của gritc)
    write(&p, "src/main.gt", "ƒ helper() → i32 ! ∅ { 0 }\n");
    assert_eq!(code(&rig(&p, &["lock"])), 0);
    let o = rig(&p, &["build"]);
    assert_eq!(code(&o), 11, "{}", err(&o));
    // vùng rig riêng: usage 12, lệnh lạ 12, lock lệch 10, manifest sai 11
    assert_eq!(code(&rig(&p, &["--zzz"])), 12);
    assert_eq!(code(&rig(&p, &["unknown"])), 12);
    assert_eq!(code(&rig(&p, &[])), 12);
    write(
        &p,
        "rig.toml",
        "[package]\nname = \"p\"\nversion = \"0.1.0\"\nauthor = \"x\"\n",
    );
    assert_eq!(code(&rig(&p, &["check"])), 11);
}

#[test]
fn manifest_errors_are_fail_closed_with_clear_messages() {
    let d = tmp("toml");
    write(&d, "src/main.gt", "ƒ main() → i32 ! ∅ { 0 }\n");
    let cases: &[(&str, &str)] = &[
        (
            "[package]\nname = \"a\"\nversion = \"0.1.0\"\nextra = \"x\"\n",
            "khoá package.`extra` không hỗ trợ",
        ),
        (
            "[package]\nname = \"a\"\nversion = \"0.1.0\"\n[features]\n",
            "mục `[features]` không hỗ trợ",
        ),
        (
            "[package]\nname = \"a\"\nname = \"b\"\nversion = \"0.1.0\"\n",
            "trùng",
        ),
        (
            "[package]\nname = \"a\"\nversion = \"1.0\"\n",
            "MAJOR.MINOR.PATCH",
        ),
        (
            "[package]\nname = \"A\"\nversion = \"0.1.0\"\n",
            "không hợp lệ",
        ),
        ("[package]\nname = \"a\"\n", "thiếu package.version"),
        ("[dependencies]\n", "thiếu mục [package]"),
        ("[package]\nname = 3\nversion = \"0.1.0\"\n", "chuỗi"),
        (
            "[package]\nname = \"a\"\nversion = \"0.1.0\"\n[dependencies]\nb = \"1.0\"\n",
            "chưa có registry",
        ),
        (
            "[package]\nname = \"a\"\nversion = \"0.1.0\"\n[dependencies]\nb = { version = \"1\" }\n",
            "chưa có registry",
        ),
        (
            "[package]\nname = \"a\"\nversion = \"0.1.0\"\n[dependencies]\nb = { }\n",
            "thiếu `path`",
        ),
        (
            "[package]\nname = \"a\"\nversion = \"0.1.0\"\n[dependencies]\nb = { path = \"x\" , path = \"y\" }\n",
            "trùng",
        ),
        ("[package]\nname = \"a\"\nversion = [\"0.1.0\"]\n", "chuỗi"),
        ("[package.sub]\nx = \"1\"\n", "không hợp lệ"),
    ];
    for (text, needle) in cases {
        write(&d, "rig.toml", text);
        let o = rig(&d, &["check"]);
        assert_eq!(code(&o), 11, "{text:?}: {}", err(&o));
        assert!(
            err(&o).contains(needle),
            "{text:?} ⇒ cần `{needle}`: {}",
            err(&o)
        );
    }
}

#[test]
fn add_edits_manifest_relocks_and_rolls_back_on_failure() {
    let d = tmp("add");
    write(&d.join("base"), "rig.toml", &manifest("base", &[]));
    write(
        &d.join("base"),
        "src/base.gt",
        "◈ ƒ one() → u32 ! ∅ { 1 }\n",
    );
    assert_eq!(code(&rig(&d, &["new", "app"])), 0);
    let app = d.join("app");
    let o = rig(&app, &["add", "../base"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let m = std::fs::read_to_string(app.join("rig.toml")).expect("toml");
    assert!(m.contains("base = { path = \"../base\" }"), "{m}");
    assert!(
        std::fs::read_to_string(app.join("rig.lock"))
            .expect("lock")
            .contains("name = \"base\"")
    );
    write(&app, "src/main.gt", "ƒ main() → u32 ! ∅ { base::one() }\n");
    assert_eq!(code(&rig(&app, &["lock"])), 0);
    assert_eq!(code(&rig(&app, &["build", "--locked"])), 0);
    // thêm lần hai ⇒ lỗi dự án, manifest không đổi
    let before = std::fs::read_to_string(app.join("rig.toml")).expect("toml");
    assert_eq!(code(&rig(&app, &["add", "../base"])), 11);
    assert_eq!(
        std::fs::read_to_string(app.join("rig.toml")).expect("toml"),
        before
    );
    // gói trỏ tới không phải gói rig ⇒ lỗi, manifest không đổi
    std::fs::create_dir_all(d.join("notpkg")).expect("tạo");
    assert_ne!(code(&rig(&app, &["add", "../notpkg"])), 0);
    assert_eq!(
        std::fs::read_to_string(app.join("rig.toml")).expect("toml"),
        before
    );
}

#[test]
fn fmt_rewrites_and_check_flags_unformatted_sources() {
    let d = tmp("fmt");
    assert_eq!(code(&rig(&d, &["new", "f"])), 0);
    let p = d.join("f");
    write(&p, "src/main.gt", "ƒ   main()  →  i32 ! ∅ {   0   }\n");
    assert_eq!(code(&rig(&p, &["lock"])), 0);
    assert_eq!(code(&rig(&p, &["fmt", "--check"])), 1);
    assert_eq!(code(&rig(&p, &["fmt"])), 0);
    assert_eq!(code(&rig(&p, &["fmt", "--check"])), 0);
    // fmt đổi nguồn ⇒ lock lệch: bắt buộc khoá lại (không im lặng chấp nhận)
    assert_eq!(code(&rig(&p, &["check"])), 10);
    assert_eq!(code(&rig(&p, &["lock"])), 0);
    assert_eq!(code(&rig(&p, &["check"])), 0);
}

// ---------------------------------------------------------------------------------------------------------------------------------
// F.2 (lệnh Giang 2026-10-15): generic và trait CHÉO GÓI cho thư viện chuẩn viết bằng Grit.
// ---------------------------------------------------------------------------------------------------------------------------------
const STD_FWD: &str = "◈ ▢ W<T> { ◈ v: T }
⊐ Ord for u32 {
  ƒ cmp(&self, o: &Self) → Ordering ! ∅ {
    ⎇ *self < *o { Ordering::Less } ⇝ { ⎇ *self > *o { Ordering::Greater } ⇝ { Ordering::Equal } }
  }
}
⊐ <T: Ord> Ord for W<T> {
  ƒ cmp(&self, o: &Self) → Ordering ! ∅ { self.v.cmp(&o.v) }
}
";

fn std_app(root: &Path, std_src: &str, main_src: &str) {
    write(&root.join("std"), "rig.toml", &manifest("std", &[]));
    write(&root.join("std"), "src/std.gt", std_src);
    write(
        &root.join("app"),
        "rig.toml",
        &manifest("app", &[("std", "../std")]),
    );
    write(&root.join("app"), "src/main.gt", main_src);
}

fn run_exe(app: &Path) -> String {
    let o = Command::new(app.join("target/app.exe"))
        .output()
        .expect("chạy exe");
    String::from_utf8_lossy(&o.stdout).into_owned()
}

/// Mẫu bọc-và-chuyển-tiếp `⊐ <T: Ord> Ord for W<T> { cmp → self.v.cmp(&o.v) }` định nghĩa Ở GÓI KHÁC, dùng với `W<W<W<u32>>>`: M8 (E0703) CHẤP NHẬN, LLVM chạy đúng.
#[test]
fn cross_package_generic_trait_forwarder_passes_e0703_and_runs_correctly() {
    for (a, b, want) in [(5, 3, "3"), (3, 5, "1"), (4, 4, "2")] {
        let d = tmp("fwd");
        std_app(
            &d,
            STD_FWD,
            &format!(
                "ƒ main() ! {{io}} {{\n  a ≔ std::W {{ v: std::W {{ v: std::W {{ v: {a}u32 }} }} }};\n  b ≔ std::W {{ v: std::W {{ v: std::W {{ v: {b}u32 }} }} }};\n  out ≔ root_out();\n  r ≔ ⌥ a.cmp(&b) {{ Ordering::Less ↦ 1u64, Ordering::Greater ↦ 3u64, _ ↦ 2u64 }};\n  out.write_u64(r);\n}}\n"
            ),
        );
        let app = d.join("app");
        let o = rig(&app, &["build"]);
        assert_eq!(code(&o), 0, "{}", err(&o));
        assert_eq!(run_exe(&app), want, "a={a} b={b}");
    }
}

/// Vòng THẬT chéo gói vẫn bị E0703 (không nới): impl tự gọi lại chính nó qua trait.
#[test]
fn cross_package_true_cycles_are_still_e0703() {
    let main_w = "ƒ main() → u32 ! ∅ { a ≔ std::W { v: 1u32 }; b ≔ std::W { v: 2u32 }; ⌥ a.cmp(&b) { Ordering::Less ↦ 1u32, _ ↦ 0u32 } }
";
    let main_u =
        "ƒ main() → u32 ! ∅ { a ≔ 1u32; b ≔ 2u32; ⌥ a.cmp(&b) { Ordering::Less ↦ 1u32, _ ↦ 0u32 } }
";
    for (bad, main) in [
        (
            "◈ ▢ W<T> { ◈ v: T }
⊐ Ord for u32 {
  ƒ cmp(&self, o: &Self) → Ordering ! ∅ { self.cmp(o) }
}
",
            main_u,
        ),
        (
            "◈ ▢ W<T> { ◈ v: T }
⊐ Ord for u32 {
  ƒ cmp(&self, o: &Self) → Ordering ! ∅ { Ordering::Equal }
}
⊐ <T: Ord> Ord for W<T> {
  ƒ cmp(&self, o: &Self) → Ordering ! ∅ { self.cmp(o) }
}
",
            main_w,
        ),
    ] {
        let d = tmp("cyc");
        std_app(&d, bad, main);
        let o = rig(&d.join("app"), &["check"]);
        assert_ne!(code(&o), 0, "{}", err(&o));
        assert!(
            err(&o).contains("E0703") || out(&o).contains("E0703"),
            "{}{}",
            out(&o),
            err(&o)
        );
    }
}

/// ADR-040 (Q87) đã mở khoá chặn số 1 của gói `std` (F.2): `⊐ <T: Ord> Ord for Option<T>` viết được bằng khớp mẫu qua tham chiếu (`a: &T`), định nghĩa Ở GÓI KHÁC;
/// M8 (E0703) chấp nhận và LLVM chạy đúng cho mọi tổ hợp (Some/Some, Some/None, None/Some, None/None) và cả `Option<Option<u32>>` (đệ quy theo kiểu, không theo hàm).
#[test]
fn option_ord_in_another_package_uses_reference_patterns_passes_e0703_and_runs_correctly() {
    let std_src = "⊐ Ord for u32 {
  ƒ cmp(&self, o: &Self) → Ordering ! ∅ {
    ⎇ *self < *o { Ordering::Less } ⇝ { ⎇ *self > *o { Ordering::Greater } ⇝ { Ordering::Equal } }
  }
}
⊐ <T: Ord> Ord for Option<T> {
  ƒ cmp(&self, o: &Self) → Ordering ! ∅ {
    ⌥ self {
      Some(a) ↦ ⌥ o { Some(b) ↦ a.cmp(b), None ↦ Ordering::Greater },
      None ↦ ⌥ o { Some(_) ↦ Ordering::Less, None ↦ Ordering::Equal }
    }
  }
}
";
    let cases: [(&str, &str, &str); 5] = [
        ("Some(5u32)", "Some(3u32)", "3"),
        ("Some(3u32)", "Some(5u32)", "1"),
        ("Some(4u32)", "Some(4u32)", "2"),
        ("Some(9u32)", "None", "3"),
        ("None", "Some(0u32)", "1"),
    ];
    for (a, b, want) in cases {
        let d = tmp("optord");
        std_app(
            &d,
            std_src,
            &format!(
                "ƒ main() ! {{io}} {{
  a: Option<u32> ≔ {a};
  b: Option<u32> ≔ {b};
  out ≔ root_out();
  r ≔ ⌥ a.cmp(&b) {{ Ordering::Less ↦ 1u64, Ordering::Greater ↦ 3u64, _ ↦ 2u64 }};
  out.write_u64(r);
}}
"
            ),
        );
        let app = d.join("app");
        let o = rig(&app, &["build"]);
        assert_eq!(code(&o), 0, "{a} vs {b}: {}", err(&o));
        assert_eq!(run_exe(&app), want, "{a} vs {b}");
    }
}

/// Seed 1.0 G14: `rig new` thêm phụ thuộc `std` (nếu tìm thấy `lib/std` cạnh rig hoặc qua `GRIT_STD`) để chương trình dùng thật gọi được `std::…` ngay;
/// `--no-std` tắt. Gói mới có `std` phải `check` được và `rig.lock` có đủ hai gói.
#[test]
fn new_adds_the_std_dependency_g14() {
    let d = tmp("newstd");
    let o = rig(&d, &["new", "withstd"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let toml = std::fs::read_to_string(d.join("withstd/rig.toml")).expect("toml");
    assert!(toml.contains("std = { path = "), "{toml}");
    let lock = std::fs::read_to_string(d.join("withstd/rig.lock")).expect("lock");
    assert!(lock.contains("std"), "{lock}");
    assert_eq!(code(&rig(&d.join("withstd"), &["check"])), 0);
    let o = rig(&d, &["new", "nostd", "--no-std"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let toml = std::fs::read_to_string(d.join("nostd/rig.toml")).expect("toml");
    assert!(!toml.contains("std ="), "{toml}");
}

/// V3-41: `rig.lock` có băm chứa ký tự nhiều byte cắt giữa ký tự ở byte 23 KHÔNG được làm rig panic (exit 101): phải báo lệch (mã 10).
#[test]
fn lock_with_multibyte_hash_is_a_mismatch_not_a_panic() {
    let d = tmp("lock_utf8");
    write(&d.join("app"), "rig.toml", &manifest("app", &[]));
    write(&d.join("app"), "src/main.gt", "ƒ main() → i32 ! ∅ { 0 }\n");
    let app = d.join("app");
    assert_eq!(code(&rig(&app, &["lock"])), 0);
    let lock = std::fs::read_to_string(app.join("rig.lock")).expect("lock");
    let bad: String = lock
        .lines()
        .map(|l| {
            if l.starts_with("hash = ") {
                format!("hash = \"sha256:a{}\"", "á".repeat(40))
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(app.join("rig.lock"), bad + "\n").expect("ghi");
    let o = rig(&app, &["check", "--locked"]);
    assert_eq!(code(&o), 10, "{}", err(&o));
    assert!(!err(&o).contains("panicked"), "{}", err(&o));
}

/// V3-41: gói gốc và một gói phụ thuộc CÙNG TÊN (tổ tiên–hậu duệ) phải bị từ chối (mã 11), không ghi hai mục `name = "foo"` vào rig.lock.
#[test]
fn ancestor_and_descendant_with_same_package_name_are_rejected() {
    let d = tmp("dupname");
    write(
        &d.join("root"),
        "rig.toml",
        &manifest("foo", &[("dep", "../dep_foo")]),
    );
    write(&d.join("root"), "src/main.gt", "ƒ main() → i32 ! ∅ { 0 }\n");
    write(&d.join("dep_foo"), "rig.toml", &manifest("dep", &[]));
    write(
        &d.join("dep_foo"),
        "src/dep.gt",
        "◈ ƒ f() → i32 ! ∅ { 1 }\n",
    );
    // gói phụ thuộc có tên thật `foo` (trùng gói gốc)
    write(&d.join("dep_foo"), "rig.toml", &manifest("foo", &[]));
    write(
        &d.join("root"),
        "rig.toml",
        &manifest("foo", &[("foo", "../dep_foo")]),
    );
    let o = rig(&d.join("root"), &["check"]);
    assert_eq!(code(&o), 11, "{}{}", out(&o), err(&o));
    assert!(err(&o).contains("cùng tên `foo`"), "{}", err(&o));
    assert!(!d.join("root").join("rig.lock").exists());
}

fn diamond(shared: &str, declared: &str, reverse: bool) -> TestDir {
    let root = tmp("diamond");
    let mut deps = [(shared, shared), ("b", "b")];
    if reverse {
        deps.reverse();
    }
    write(&root, "rig.toml", &manifest("app", &deps));
    write(&root, "src/app.gt", "ƒ main() → u32 ! ∅ { 0u32 }\n");
    for (name, dependencies) in [
        (shared, manifest(shared, &[])),
        ("b", manifest("b", &[(declared, &format!("../{shared}"))])),
    ] {
        let dir = root.join(name);
        write(&dir, "rig.toml", &dependencies);
        write(
            &dir,
            &format!("src/{name}.gt"),
            "◈ ƒ value() → u32 ! ∅ { 1u32 }\n",
        );
    }
    root
}

#[test]
fn cached_dependency_rejects_wrong_name() {
    for reverse in [false, true] {
        let o = rig(&diamond("a", "c", reverse), &["check"]);
        assert_eq!(code(&o), 11, "{}", err(&o));
        assert!(
            err(&o).contains("tên gói là `a` nhưng được khai là phụ thuộc `c`"),
            "{}",
            err(&o)
        );
    }
}

#[test]
fn first_dependency_visit_rejects_wrong_name() {
    // BTreeMap duyệt b trước z dù gốc khai z trước.
    let o = rig(&diamond("z", "c", false), &["check"]);
    assert_eq!(code(&o), 11, "{}", err(&o));
    assert!(
        err(&o).contains("tên gói là `z` nhưng được khai là phụ thuộc `c`"),
        "{}",
        err(&o)
    );
}

#[test]
fn diamond_loads_shared_package_once() {
    let project = rig::project::load(&diamond("a", "a", false)).expect("hình thoi hợp lệ");
    assert_eq!(project.pkgs.iter().filter(|p| p.name == "a").count(), 1);
}

fn add_fixture(path: &str, header: &str) -> TestDir {
    let d = tmp("add");
    write(
        &d,
        "rig.toml",
        &format!("{header}\n\n# package\n[package]\nname = \"app\"\nversion = \"0.1.0\"\n"),
    );
    write(&d, "src/main.gt", "ƒ main() → u32 ! ∅ { 0u32 }\n");
    let dep = d.join(path);
    write(&dep, "rig.toml", &manifest("base", &[]));
    write(&dep, "src/base.gt", "◈ ƒ zero() → u32 ! ∅ { 0u32 }\n");
    d
}

fn check_add(d: &Path, path: &str, expected: &str) {
    let o = rig(d, &["add", path]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let m = rig::project::parse_manifest(d).unwrap();
    assert_eq!(m.deps, [("base".to_string(), expected.to_string())]);
    let text = std::fs::read_to_string(d.join("rig.toml")).unwrap();
    assert_eq!(
        text.lines()
            .filter(|l| l
                .split('#')
                .next()
                .unwrap()
                .trim()
                .strip_prefix('[')
                .and_then(|s| s.strip_suffix(']'))
                .map(str::trim)
                == Some("dependencies"))
            .count(),
        1
    );
    assert!(text.contains("\n\n# package\n[package]"), "{text}");
    assert!(
        std::fs::read_to_string(d.join("rig.lock"))
            .unwrap()
            .contains("name = \"base\"")
    );
}

#[test]
fn add_commented_header() {
    check_add(&add_fixture("dep", "[dependencies] # deps"), "dep", "dep");
}

#[test]
fn add_hash_path() {
    check_add(&add_fixture("a#b", "[dependencies]"), "a#b", "a#b");
}

#[cfg(unix)]
#[test]
fn add_quote_path() {
    check_add(&add_fixture("a\"b", "[dependencies]"), "a\"b", "a\"b");
}

#[cfg(unix)]
#[test]
fn add_backslash_path() {
    let d = add_fixture(r"a\b", "[dependencies]");
    check_add(&d, r"a\b", r"a\b");
    assert!(
        std::fs::read_to_string(d.join("rig.toml"))
            .unwrap()
            .contains(r#"path = "a\\b""#)
    );
    let o = rig(&d, &["check"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
}

#[cfg(unix)]
#[test]
fn add_control_path() {
    let d = add_fixture("a\rb", "[dependencies]");
    let file = d.join("rig.toml");
    let before = std::fs::read(&file).unwrap();
    let o = rig(&d, &["add", "a\rb"]);
    assert_eq!(code(&o), 11, "{}", err(&o));
    assert_eq!(std::fs::read(file).unwrap(), before);
    assert!(!d.join("rig.lock").exists());
}

#[cfg(unix)]
#[test]
fn new_quote_path() {
    let d = tmp("parent\"");
    let std_dir = d.join("std\"");
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib/std"),
        &std_dir,
    );
    let o = Command::new(env!("CARGO_BIN_EXE_rig"))
        .current_dir(&d)
        .env("GRIT_STD", &std_dir)
        .args(["new", "app"])
        .output()
        .unwrap();
    assert_eq!(code(&o), 0, "{}", err(&o));
    let app = d.join("app");
    assert_eq!(
        rig::project::parse_manifest(&app).unwrap().deps,
        [("std".to_string(), std_dir.display().to_string())]
    );
    let o = rig(&app, &["check"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
}

#[test]
fn add_spaced_header() {
    check_add(&add_fixture("dep", "[ dependencies ]"), "dep", "dep");
}

#[test]
fn add_spaced_commented_header() {
    check_add(&add_fixture("dep", "[dependencies ] # c"), "dep", "dep");
}

fn check_insert(before: &str, after: &str) {
    let d = add_fixture("dep", "[dependencies]");
    write(&d, "other/rig.toml", &manifest("other", &[]));
    write(&d, "other/src/other.gt", "◈ ƒ zero() → u32 ! ∅ { 0u32 }\n");
    write(&d, "rig.toml", before);
    let o = rig(&d, &["add", "dep"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert_eq!(std::fs::read_to_string(d.join("rig.toml")).unwrap(), after);
}

const PACKAGE: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\n";
const ENTRY: &str = "base = { path = \"dep\" }\n";

#[test]
fn add_final_comment() {
    let before = format!("{PACKAGE}[dependencies]\n# end\n");
    check_insert(&before, &format!("{before}{ENTRY}"));
}

#[test]
fn add_existing_before_package() {
    let deps = "[dependencies]\nother = { path = \"other\" }\n";
    check_insert(
        &format!("{deps}{PACKAGE}"),
        &format!("{deps}{ENTRY}{PACKAGE}"),
    );
}

#[test]
fn add_disabled_header() {
    check_insert(
        &format!("[dependencies]\n# [dev]\n{PACKAGE}"),
        &format!("[dependencies]\n{ENTRY}# [dev]\n{PACKAGE}"),
    );
}

// Nhận ra cả đường dẫn Windows khi chạy trên Linux.
fn is_absolute_dep_path(path: &str) -> bool {
    path.starts_with(['/', '\\'])
        || matches!(path.as_bytes(), [b'a'..=b'z' | b'A'..=b'Z', b':', ..])
}

#[test]
fn dep_path_absoluteness_is_detected_on_every_platform() {
    for path in ["/a", r"\a", "//srv/x", r"\\srv\x", "D:/x", "d:x", r"C:\x"] {
        assert!(
            is_absolute_dep_path(path),
            "phải là đường dẫn tuyệt đối: {path}"
        );
    }
    for path in ["../../lib/std", "lib/std", "./x"] {
        assert!(
            !is_absolute_dep_path(path),
            "phải là đường dẫn tương đối: {path}"
        );
    }
}

#[test]
fn in_repo_rig_projects_use_relative_paths_and_match_their_lock() {
    use std::fs;
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut failures = Vec::new();
    for (base, min) in [("apps", 3), ("examples", 7), ("capstone/solutions", 4)] {
        let mut count = 0;
        for entry in fs::read_dir(repo.join(base)).expect("đọc thư mục dự án") {
            let dir = entry.expect("đọc mục thư mục").path();
            if !dir.metadata().expect("đọc thông tin đường dẫn").is_dir()
                || !dir
                    .join("rig.toml")
                    .try_exists()
                    .expect("kiểm tra rig.toml")
            {
                continue;
            }
            count += 1;
            let name = dir
                .strip_prefix(&repo)
                .expect("dự án nằm trong kho")
                .display();
            let manifest = match rig::project::parse_manifest(&dir) {
                Ok(m) => m,
                Err(e) => {
                    failures.push(format!("{name}: {e}"));
                    continue;
                }
            };
            for (dep, path) in manifest.deps {
                if is_absolute_dep_path(&path) {
                    failures.push(format!(
                        "{name}: {dep} phải dùng đường dẫn tương đối ({path})"
                    ));
                }
            }
            let result = rig::project::load(&dir).and_then(|project| {
                let lock = fs::read_to_string(dir.join("rig.lock"))
                    .map_err(|e| format!("rig.lock: {e}"))?;
                rig::lock::verify(&project, &lock)
            });
            if let Err(e) = result {
                failures.push(format!("{name}: {e}"));
            }
        }
        if count < min {
            failures.push(format!("{base}: đã kiểm {count} dự án, cần ít nhất {min}"));
        }
    }
    failures.sort();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn add_crlf() {
    let d = add_fixture("dep", "[dependencies]");
    let file = d.join("rig.toml");
    let before = manifest("app", &[]).replace("\n", "\r\n");
    for before in [before.as_str(), before.strip_suffix("\r\n").unwrap()] {
        write(&d, "rig.toml", before);
        write(&d, "bad/rig.toml", &manifest("bad", &[]));
        assert_eq!(code(&rig(&d, &["add", "bad"])), 11);
        assert_eq!(std::fs::read(&file).unwrap(), before.as_bytes());
        assert_eq!(code(&rig(&d, &["add", "dep"])), 0);
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            manifest("app", &[("base", "dep")]).replace("\n", "\r\n")
        );
        assert_eq!(code(&rig(&d, &["check"])), 0);
    }
}

#[cfg(unix)]
#[test]
fn add_rollback_error() {
    let d = add_fixture("dep", "[dependencies]");
    write(
        &d,
        "dep/rig.toml",
        &manifest("base", &[("nested", "nested")]),
    );
    let nested = d.join("dep/nested");
    std::fs::create_dir(&nested).unwrap();
    let fifo = nested.join("rig.toml");
    assert!(
        Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .expect("add_rollback_error cần lệnh mkfifo")
            .success(),
        "mkfifo không tạo được FIFO"
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_rig"))
        .current_dir(&d)
        .args(["add", "dep"])
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // Khi đầu đọc mở FIFO, manifest mới đã ghi. EOF khiến load lỗi.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(std::fs::OpenOptions::new().write(true).open(fifo));
    });
    let writer = rx
        .recv_timeout(std::time::Duration::from_secs(30))
        .unwrap_or_else(|e| {
            let _ = child.kill();
            let _ = child.wait();
            panic!("rig add không mở FIFO trong 30 giây: {e}");
        })
        .unwrap();
    let file = d.join("rig.toml");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    drop(writer);
    let o = child.wait_with_output().unwrap();
    assert_eq!(code(&o), 11);
    let msg = err(&o);
    assert!(
        msg.contains("hoàn nguyên thất bại")
            && msg.contains(file.to_str().unwrap())
            && msg.contains("os error")
            && !msg.contains("đã hoàn nguyên"),
        "{msg}"
    );
}

#[test]
fn add_lock_error() {
    let d = add_fixture("dep", "[dependencies]");
    let file = d.join("rig.toml");
    let before = std::fs::read(&file).unwrap();
    write(&d, "rig.lock/keep", "ok");
    assert_eq!(code(&rig(&d, &["add", "dep"])), 13);
    assert_eq!(std::fs::read(file).unwrap(), before);
    assert_eq!(std::fs::read(d.join("rig.lock/keep")).unwrap(), b"ok");
}

#[cfg(unix)]
#[test]
fn add_invalid_utf8() {
    use std::os::unix::ffi::OsStrExt;
    let d = add_fixture("dep", "[dependencies]");
    let bad = std::ffi::OsStr::from_bytes(b"a\xff");
    std::fs::rename(d.join("dep"), d.join(bad)).unwrap();
    write(&d, "rig.lock", "old");
    let before = std::fs::read(d.join("rig.toml")).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_rig"))
        .current_dir(&d)
        .arg("add")
        .arg(bad)
        .output()
        .unwrap();
    assert_eq!(code(&o), 11, "{}", err(&o));
    assert!(
        err(&o).contains("UTF-8")
            && err(&o).contains("đối số thứ 2")
            && err(&o).contains(&format!("{bad:?}"))
    );
    assert_eq!(std::fs::read(d.join("rig.toml")).unwrap(), before);
    assert_eq!(std::fs::read(d.join("rig.lock")).unwrap(), b"old");
}

#[cfg(unix)]
#[test]
fn new_invalid_utf8() {
    use std::os::unix::ffi::OsStrExt;
    let d = tmp("invalid");
    let std_dir = d.join(std::ffi::OsStr::from_bytes(b"a\xff"));
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib/std"),
        &std_dir,
    );
    let o = Command::new(env!("CARGO_BIN_EXE_rig"))
        .current_dir(&d)
        .env("GRIT_STD", std_dir)
        .args(["new", "app"])
        .output()
        .unwrap();
    assert_eq!(code(&o), 11);
    assert!(err(&o).contains("UTF-8"), "{}", err(&o));
    assert!(!d.join("app").exists());
}

#[test]
fn new_cleanup() {
    let d = tmp("cleanup");
    write(&d, "std/rig.toml", "[broken");
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_rig"))
            .current_dir(&d)
            .env("GRIT_STD", d.join("std"))
            .args(["new", "app"])
            .output()
            .unwrap()
    };
    assert_eq!(code(&run()), 11);
    assert!(!d.join("app").exists());
    write(&d, "app/keep", "ok");
    assert_eq!(code(&run()), 13);
    assert_eq!(std::fs::read(d.join("app/keep")).unwrap(), b"ok");
}

fn rigx_project() -> TestDir {
    let d = tmp("rigx");
    write(&d, "rig.toml", &manifest("app", &[]));
    write(&d, "src/lib.gt", "◈ ƒ f(x:i32)→i32 ! ∅ {x}\n");
    d
}

#[test]
fn rigx_fmt_preserves_neighbor_and_lock_replaces_inode() {
    let d = rigx_project();
    write(&d, "src/lib.gt.tmp", "keep");
    assert_eq!(code(&rig(&d, &["fmt"])), 0);
    assert_eq!(
        std::fs::read_to_string(d.join("src/lib.gt.tmp")).unwrap(),
        "keep"
    );
    write(&d, "rig.lock", "old");
    std::fs::hard_link(d.join("rig.lock"), d.join("backup")).unwrap();
    assert_eq!(code(&rig(&d, &["lock"])), 0);
    assert_eq!(std::fs::read_to_string(d.join("backup")).unwrap(), "old");
}

#[cfg(unix)]
#[test]
fn rigx_fmt_follows_source_link() {
    let d = rigx_project();
    std::os::unix::fs::symlink("real.lock", d.join("rig.lock")).unwrap();
    assert_eq!(code(&rig(&d, &["lock"])), 0);
    assert!(d.join("rig.lock").is_symlink());
    assert!(d.join("real.lock").is_file());
    std::fs::rename(d.join("src/lib.gt"), d.join("original")).unwrap();
    std::os::unix::fs::symlink("../original", d.join("src/lib.gt")).unwrap();
    assert_eq!(code(&rig(&d, &["fmt"])), 0);
    assert!(d.join("src/lib.gt").is_symlink());
    assert_eq!(code(&rig(&d, &["fmt", "--check"])), 0);
}

#[test]
fn rigx_fmt_checks_dot_gt() {
    let d = rigx_project();
    assert_eq!(code(&rig(&d, &["fmt"])), 0);
    write(&d, "tests/.gt", "ƒ main()→() ! ∅ {}\n");
    let o = rig(&d, &["fmt", "--check"]);
    assert_eq!(code(&o), 1);
    assert!(err(&o).contains("tests/.gt"));
}

#[cfg(unix)]
#[test]
fn rigx_clean_removes_dangling_link() {
    let d = rigx_project();
    std::os::unix::fs::symlink("absent", d.join("target")).unwrap();
    assert_eq!(code(&rig(&d, &["clean"])), 0);
    assert!(!d.join("target").is_symlink());
}

#[test]
fn rigx_auto_rejects_probe_collision() {
    let d = rigx_project();
    write(&d, "src/auto_probe.gt", "// keep\n");
    let o = rig(&d, &["test", "--auto"]);
    assert_eq!(code(&o), 11);
    assert!(err(&o).contains("auto_probe.gt"));
    assert_eq!(
        std::fs::read_to_string(d.join("src/auto_probe.gt")).unwrap(),
        "// keep\n"
    );
}

#[test]
fn rigx_auto_reports_broken_main_with_targets() {
    let d = rigx_project();
    write(&d, "src/main.gt", "ƒ main(\n");
    let o = rig(&d, &["test", "--auto"]);
    assert_eq!(code(&o), 1);
    assert!(err(&o).contains("main.gt"));
}

#[cfg(unix)]
#[test]
fn rigx_lock_preserves_mode() {
    use std::os::unix::fs::PermissionsExt;
    let d = rigx_project();
    write(&d, "rig.lock", "old");
    let f = d.join("rig.lock");
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(code(&rig(&d, &["lock"])), 0);
    assert_ne!(std::fs::read_to_string(&f).unwrap(), "old");
    assert_eq!(
        std::fs::metadata(f).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[cfg(unix)]
#[test]
fn rigz_test_in_a_linked_directory_is_not_silently_skipped() {
    let d = rigx_project();
    let more = tmp("rigz-more");
    write(&more, "fail.gt", "ƒ main() → () ! ∅ { hỏng }\n");
    std::fs::create_dir_all(d.join("tests")).unwrap();
    std::os::unix::fs::symlink(&more, d.join("tests/sub")).unwrap();
    for args in [&["test"][..], &["fmt", "--check"][..]] {
        let o = rig(&d, args);
        assert_eq!(code(&o), 11, "{args:?}: {}{}", out(&o), err(&o));
        assert!(err(&o).contains("fail.gt"), "{}", err(&o));
    }
    // vòng liên kết không làm treo
    std::fs::remove_file(more.join("fail.gt")).unwrap();
    std::os::unix::fs::symlink(&more, more.join("again")).unwrap();
    assert_eq!(code(&rig(&d, &["fmt", "--check"])), 11);
    std::fs::remove_file(d.join("tests/sub")).unwrap();
    // liên kết gãy không phải thư mục; liên kết tự trỏ (lỗi khác NotFound) phải được báo
    std::os::unix::fs::symlink("absent", d.join("tests/gone")).unwrap();
    assert_eq!(code(&rig(&d, &["fmt"])), 0);
    let o = rig(&d, &["fmt", "--check"]);
    assert_eq!(code(&o), 0, "{}{}", out(&o), err(&o));
    std::os::unix::fs::symlink("loop", d.join("tests/loop")).unwrap();
    assert_eq!(code(&rig(&d, &["fmt", "--check"])), 11);
    std::fs::remove_file(d.join("tests/loop")).unwrap();
    // thư mục dữ liệu lồng 33 tầng còn được, 34 tầng thì báo quá sâu
    let deep = d.join("tests").join(["d"; 33].join("/"));
    std::fs::create_dir_all(&deep).unwrap();
    let o = rig(&d, &["fmt", "--check"]);
    assert_eq!(code(&o), 0, "{}{}", out(&o), err(&o));
    std::fs::create_dir(deep.join("d")).unwrap();
    let o = rig(&d, &["fmt", "--check"]);
    assert_eq!(code(&o), 11, "{}{}", out(&o), err(&o));
}

#[test]
fn rigz_new_accepts_a_relative_std_path() {
    let d = tmp("rigz-std");
    write(&d, "lib/std/rig.toml", &manifest("std", &[]));
    write(&d, "lib/std/src/std.gt", "◈ ƒ id(x: i32) → i32 ! ∅ { x }\n");
    let o = Command::new(env!("CARGO_BIN_EXE_rig"))
        .current_dir(&d)
        .env("GRIT_STD", "lib/std")
        .args(["new", "demo"])
        .output()
        .expect("chạy rig");
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert_eq!(code(&rig(&d.join("demo"), &["check", "--locked"])), 0);
}

#[test]
fn rigz_unused_flags_and_arguments_are_usage_errors() {
    let d = rigx_project();
    write(&d, "target/keep.txt", "x");
    for args in [
        &["clean", "other"][..],
        &["lock", "--locked"],
        &["fmt", "--locked"],
        &["check", "src"],
        &["check", "--auto"],
        &["fmt", "src"],
        &["test", "one.gt"],
        &["build", "--no-std"],
    ] {
        let o = rig(&d, args);
        assert_eq!(code(&o), 12, "{args:?}: {}{}", out(&o), err(&o));
    }
    assert!(d.join("target/keep.txt").is_file());
}

/// `rig run -- …`: như `gritc run`; cờ của rig chỉ được đọc trước `--`.
#[test]
fn run_passes_everything_after_the_double_dash_to_the_program() {
    let d = tmp("run-args");
    write(&d, "rig.toml", &manifest("args", &[]));
    write(
        &d,
        "src/main.gt",
        "ƒ main() ! {io} {
  env ≔ root_env();
  out ≔ root_out();
  μi ≔ 1usize;
  n ≔ env.arg_count();
  ⟳ i < n ↓ n - i { out.write_str(\"[\"); out.write_str(env.arg(i)); out.write_str(\"]\"); i ← i + 1usize; }
  out.write_str(\"\\n\");
}
",
    );
    let o = rig(
        &d,
        &["run", "--deny-yellow", "--", "a b", "--locked", "--", ""],
    );
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert_eq!(out(&o), "[a b][--locked][--][]\n");
    assert_eq!(code(&rig(&d, &["check", "--"])), 12);
    assert_eq!(code(&rig(&d, &["run", "x"])), 12);
}

#[test]
fn help_is_accepted_after_any_command() {
    let d = tmp("help");
    for args in [&["help"][..], &["run", "--help"], &["new", "-h"]] {
        let o = rig(&d, args);
        assert_eq!(code(&o), 0, "{args:?}: {}", err(&o));
        assert!(out(&o).starts_with("dùng: rig"), "{args:?}");
    }
    assert_ne!(
        code(&rig(&d, &["run", "--", "--help"])),
        0,
        "không có dự án"
    );
}

#[test]
fn rigc_library() {
    let d = tmp("library");
    for name in ["a b", "..", "main"] {
        assert_eq!(code(&rig(&d, &["new", "--lib", name])), 11);
    }
    write(&d, "taken", "keep");
    assert_eq!(code(&rig(&d, &["new", "--lib", "taken"])), 13);
    assert_eq!(std::fs::read(d.join("taken")).unwrap(), b"keep");
    let o = rig(&d, &["new", "--lib", "demo"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    let p = d.join("demo");
    assert!(!p.join("src/main.gt").exists());
    assert!(p.join("tests/demo.gt").is_file());
    assert!(
        std::fs::read_to_string(p.join("src/demo.gt"))
            .unwrap()
            .contains('⊲')
    );
    let o = rig(&p, &["test", "--locked"]);
    assert_eq!(code(&o), 0, "{}{}", err(&o), out(&o));
}

#[test]
fn rigc_filter() {
    let d = tmp("filter");
    three_packages(&d, 5);
    let p = d.join("app");
    write(&p, "tests/broken.gt", "!!");
    assert_eq!(code(&rig(&p, &["lock"])), 0);
    let o = rig(&p, &["test", "--locked", "chec"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert!(out(&o).contains("1 bỏ qua"));
    for flags in [
        &["test", "none"][..],
        &["test", "--auto", "none"],
        &["test", "a", "b"],
    ] {
        let o = rig(&p, flags);
        assert_eq!(code(&o), 12);
        assert!(!out(&o).contains("0 qua"));
    }
    let o = rig(&d.join("base"), &["test", "add", "--auto"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert!(out(&o).contains("base::add"));
}

#[test]
fn rigc_tree() {
    let d = tmp("tree");
    three_packages(&d, 5);
    let o = rig(&d.join("app"), &["tree"]);
    assert_eq!(code(&o), 0);
    assert_eq!(out(&o), "app\n  base\n  mid\n    base (*)\n");
}

#[test]
fn rigc_remove() {
    let d = tmp("remove");
    three_packages(&d, 5);
    let p = d.join("app");
    let src = manifest("app", &[("base", "../base")]).replace('\n', "\r\n");
    write(
        &p,
        "rig.toml",
        &format!("{src}# keep\r\n\"mid\" = {{ path = \"../mid\" }} # note\r\n"),
    );
    for name in ["..", "a b", "missing"] {
        let o = rig(&p, &["remove", name]);
        assert_eq!(code(&o), 11);
        assert!(err(&o).contains("base, mid"));
    }
    let o = rig(&p, &["remove", "mid"]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert_eq!(
        std::fs::read_to_string(p.join("rig.toml")).unwrap(),
        format!("{src}# keep\r\n# note\r\n")
    );
    assert_eq!(code(&rig(&p, &["tree"])), 0);
    assert!(
        !std::fs::read_to_string(p.join("rig.lock"))
            .unwrap()
            .contains("mid")
    );
}

#[test]
fn rigc_remove_interrupted() {
    let d = tmp("rollback");
    three_packages(&d, 5);
    let p = d.join("app");
    let old = std::fs::read(p.join("rig.toml")).unwrap();
    std::fs::create_dir(p.join("rig.lock")).unwrap();
    assert_eq!(code(&rig(&p, &["remove", "mid"])), 13);
    assert_eq!(std::fs::read(p.join("rig.toml")).unwrap(), old);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::remove_dir(p.join("rig.lock")).unwrap();
        assert_eq!(code(&rig(&p, &["lock"])), 0);
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o555)).unwrap();
        // root ghi được mọi nơi nên ca này chỉ có nghĩa với người dùng thường (CI)
        let unprivileged = std::fs::File::create(p.join("probe")).is_err();
        let o = rig(&p, &["remove", "mid"]);
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        if unprivileged {
            assert_eq!(code(&o), 13);
            assert_eq!(std::fs::read(p.join("rig.toml")).unwrap(), old);
        }
    }
}

#[test]
fn rigc_doc() {
    let d = tmp("doc");
    three_packages(&d, 5);
    write(
        &d,
        "base/src/base.gt",
        "// detached\n\n// Point API\n◈ ▢ Point { ◈ coord: u32, private_field: u32 }\nƒ hidden() ! ∅ {}\n// Compute\n◈ ƒ f(x: u32) → u32 ! {io}\n ⊳ x > 0u32\n ⊲ result == x\n ↓ x { secret_body() }\n",
    );
    for (dir, args) in [("app", &["doc", "base"][..]), ("base", &["doc"])] {
        let o = rig(&d.join(dir), args);
        assert_eq!(code(&o), 0, "{}", err(&o));
        for s in [
            "Point API",
            "coord: u32",
            "x: u32",
            "Compute",
            "! {io}",
            "⊳",
            "⊲",
            "↓ x",
        ] {
            assert!(out(&o).contains(s), "{}", out(&o));
        }
        for s in ["detached", "private_field", "hidden", "secret_body"] {
            assert!(!out(&o).contains(s));
        }
    }
    assert_eq!(code(&rig(&d.join("app"), &["doc", ".."])), 11);
}

#[test]
fn rigc_help() {
    let d = tmp("help");
    for (cmd, hint) in [
        ("new", "--lib"),
        ("test", "<lọc>"),
        ("tree", "rig tree"),
        ("remove", "rig remove"),
        ("doc", "rig doc"),
    ] {
        let o = rig(&d, &[cmd, "--help"]);
        assert_eq!(code(&o), 0);
        assert!(out(&o).contains(hint));
    }
}

#[test]
fn rigc_library_shadowing() {
    let d = tmp("lib-names");
    for name in ["value", "x"] {
        let o = Command::new(env!("CARGO_BIN_EXE_rig"))
            .current_dir(&d)
            .env(
                "GRIT_STD",
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib/std"),
            )
            .args(["new", "--lib", name])
            .output()
            .unwrap();
        assert_eq!(code(&o), 0, "{}", err(&o));
        let o = rig(&d.join(name), &["test", "--locked"]);
        assert_eq!(code(&o), 0, "{}", err(&o));
    }
}

#[test]
fn newcomer_mistakes_get_a_message_that_says_what_to_do() {
    let t = tmp("newcomer");
    let root: &Path = &t;
    assert_eq!(code(&rig(root, &["new", "app"])), 0);
    assert_eq!(code(&rig(root, &["new", "other"])), 0);
    let app = root.join("app");
    let below = rig(&app.join("src"), &["check"]);
    assert_eq!(code(&below), 11);
    assert!(err(&below).contains("gói nằm ở"), "{}", err(&below));
    let outside = rig(root, &["build"]);
    assert_eq!(code(&outside), 11);
    assert!(err(&outside).contains("rig new"), "{}", err(&outside));
    let dep = rig(&app, &["add", "../other"]);
    assert_eq!(code(&dep), 11);
    assert!(err(&dep).contains("là chương trình"), "{}", err(&dep));
    assert_eq!(code(&rig(root, &["new", "--lib", "lib1"])), 0);
    let lib = root.join("lib1");
    // mẫu sinh ra đã đúng định dạng chuẩn
    let fmt = rig(&lib, &["fmt", "--check"]);
    assert_eq!(code(&fmt), 0, "{}", err(&fmt));
    let run = rig(&lib, &["run"]);
    assert_eq!(code(&run), 11);
    assert!(err(&run).contains("thư viện"), "{}", err(&run));
}
