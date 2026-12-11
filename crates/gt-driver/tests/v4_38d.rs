//! V4-38d D1 (ADR §26.4, §26.6): `[v; n]` với phần tử `v` có `w > 1 024` ô và KHÔNG chứa `Secret` ⇒ `v` được `memmove` MỘT lần vào `alloca` TẠM trước vòng, rồi vòng
//! `memmove(slot_i ← tạm)` (G11 sẵn có; không ABI mới, không thuộc tính). Kiểu chứa `Secret` GIỮ exit 3. Mỗi mẫu chạy `gritc` THẬT ở tiến trình con có `ulimit -v 4194304`
//! và đồng hồ; đòi ≤ 20 s và đỉnh RSS ≤ 2 GiB ở 1 025 / 4 096 / 65 536 ô, 3 hồ sơ. Chỉ Unix (`ulimit` qua `sh`); Windows CHƯA KIỂM.
//! Số 1 024 để LITERAL: đổi hằng ở mã nguồn phải làm ca biên ĐỎ. (Phần D2 — tham số/trả về/`□` lớn — thêm vào cùng tệp ở bước D2.)
#![cfg(all(feature = "llvm", unix))]
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

struct Run {
    code: Option<i32>,
    out: String,
    secs: f64,
    timed_out: bool,
    /// đỉnh RSS (KiB) đọc từ `/proc/<pid>/status` `VmHWM` (chỉ Linux; `None` nếu không đọc được)
    rss_kib: Option<u64>,
    ir: String,
}

fn vm_hwm_kib(pid: u32) -> Option<u64> {
    let s = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    s.lines()
        .find_map(|l| l.strip_prefix("VmHWM:"))
        .and_then(|r| r.split_whitespace().next()?.parse().ok())
}

/// `gritc <mode> <tệp> [-o exe] --profile=<profile>` trên `src`, `ulimit -v 4194304`, đồng hồ `secs`; IR LLVM vào `Run::ir` (`GRITC_DUMP_IR`).
fn gritc(tag: &str, src: &str, mode: &str, profile: &str, secs: u64) -> Run {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("v4_38d")
        .join(tag);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tạo thư mục");
    let p = dir.join("main.gt");
    std::fs::write(&p, src).expect("ghi");
    let outp = dir.join("out.txt");
    let out_file = std::fs::File::create(&outp).expect("tạo tệp ra");
    let err_file = out_file.try_clone().expect("nhân bản tệp ra");
    let ir_path = dir.join("main.ll");
    let exe = dir.join("prog.exe");
    let mut c = Command::new("sh");
    c.arg("-c")
        .arg("ulimit -v 4194304; exec \"$0\" \"$@\"")
        .arg(env!("CARGO_BIN_EXE_gritc"))
        .arg(mode)
        .arg(&p);
    if mode == "build" {
        c.arg("-o").arg(&exe);
    }
    c.arg(format!("--profile={profile}"));
    let mut child = c
        .env("GRITC_DUMP_IR", &ir_path)
        .stdin(Stdio::null())
        .stdout(out_file)
        .stderr(err_file)
        .spawn()
        .expect("chạy gritc");
    let t0 = Instant::now();
    let (mut timed_out, mut code, mut rss) = (false, None, None::<u64>);
    loop {
        if let Some(k) = vm_hwm_kib(child.id()) {
            rss = Some(rss.map_or(k, |r| r.max(k)));
        }
        if let Some(st) = child.try_wait().expect("chờ") {
            code = st.code();
            break;
        }
        if t0.elapsed() > Duration::from_secs(secs) {
            let _ = child.kill();
            let _ = child.wait();
            timed_out = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Run {
        code,
        out: std::fs::read_to_string(&outp).unwrap_or_default(),
        secs: t0.elapsed().as_secs_f64(),
        timed_out,
        rss_kib: rss,
        ir: std::fs::read_to_string(&ir_path).unwrap_or_default(),
    }
}

fn head(r: &Run) -> String {
    r.out.chars().take(500).collect()
}

/// Mẫu D1 `(tên, mã nguồn, giá trị main)` với `n` ô. `@N@` = số ô, `@H@` = n/2, `@L@` = n−1.
fn samples_d1(n: u64) -> Vec<(&'static str, String, u64)> {
    let (h, l) = (n / 2, n - 1);
    let raw: Vec<(&'static str, String, u64)> = vec![
        (
            // phần tử lặp là local lớn; ghi dấu vào ô đầu/cuối rồi lặp 3 lần; mỗi bản sao độc lập sau khi sửa
            "rep_local",
            "ƒ main() → u64 ! ∅ {\n  μa ≔ [1u8; @N@];\n  a[0] ← 9u8;\n  a[@L@] ← 8u8;\n  μb ≔ [a; 3usize];\n  b[0][1usize] ← 4u8;\n  c ≔ b[2usize];\n  d ≔ b[1usize];\n  (c[0] as u64) + (c[@L@] as u64) * 100u64 + (d[@H@] as u64) * 10000u64 + (c[1usize] as u64) * 1000000u64 + (d[1usize] as u64) * 10000000u64\n}\n".to_string(),
            // c[0]=9, c[L]=8, d[H]=1, c[1]=1 (bản sao 2 không bị ảnh hưởng bởi b[0][1]←4), d[1]=1
            9 + 800 + 10_000 + 1_000_000 + 10_000_000,
        ),
        (
            // đích CHỨA nguồn: `a ← [a[0]; 2]` (V3-11)
            "rep_alias",
            "ƒ main() → u64 ! ∅ {\n  μx ≔ [1u8; @N@];\n  x[0] ← 5u8;\n  μy ≔ [2u8; @N@];\n  y[0] ← 6u8;\n  y[@L@] ← 7u8;\n  μa ≔ [x, y];\n  a ← [a[1usize]; 2usize];\n  p ≔ a[0];\n  q ≔ a[1usize];\n  (p[0] as u64) + (q[0] as u64) * 10u64 + (p[@L@] as u64) * 100u64 + (q[@L@] as u64) * 1000u64\n}\n".to_string(),
            6 + 60 + 700 + 7000,
        ),
        (
            // phần tử lặp là giá trị của `■` (toán hạng hằng/global)
            "rep_static",
            "■ B: [u8; @N@] ≔ [7u8; @N@];\nƒ main() → u64 ! ∅ {\n  b ≔ [B; 2usize];\n  c ≔ b[1usize];\n  (c[0] as u64) + (c[@L@] as u64) * 100u64 + (b[0][@H@] as u64) * 10000u64\n}\n".to_string(),
            7 + 700 + 70_000,
        ),
        (
            // phần tử lặp là tuple lớn
            "rep_tuple",
            "ƒ main() → u64 ! ∅ {\n  μx ≔ [3u8; @N@];\n  x[@L@] ← 4u8;\n  t ≔ (x, 5u8);\n  b ≔ [t; 2usize];\n  c ≔ b[1usize];\n  (c.0[0] as u64) + (c.0[@L@] as u64) * 10u64 + (c.1 as u64) * 100u64\n}\n".to_string(),
            3 + 40 + 500,
        ),
        (
            // `[v; n]` lồng: hàng lớn lặp lại, đích là phần tử của mảng khác (đích không bắt đầu ở đầu đối tượng)
            "rep_nested",
            "ƒ main() → u64 ! ∅ {\n  μr ≔ [2u8; @N@];\n  r[@H@] ← 9u8;\n  m ≔ [[r; 2usize]; 2usize];\n  s ≔ m[1usize];\n  t ≔ s[1usize];\n  (t[0] as u64) + (t[@H@] as u64) * 10u64\n}\n".to_string(),
            2 + 90,
        ),
    ];
    raw.into_iter()
        .map(|(name, t, v)| {
            (
                name,
                t.replace("@N@", &n.to_string())
                    .replace("@H@", &h.to_string())
                    .replace("@L@", &l.to_string()),
                v,
            )
        })
        .collect()
}

/// Mẫu D2 `(tên, mã nguồn, giá trị main)` với `n` ô: tham số/trả về/`□` lớn qua quy ước gián tiếp (hàm thường, đệ quy, con trỏ hàm, phương thức trait, generic, `⊳`, bí danh
/// `x ← f(&x)` / `x ← g(x)`, `□` dùng nhiều lần). `@N@` = số ô, `@H@` = n/2, `@L@` = n−1. Đệ quy sâu 3 (khung ≤ 3 × 64 KiB ở 65 536 ô, trong 8 MiB stack).
fn samples_d2(n: u64) -> Vec<(&'static str, String, u64)> {
    let (h, l) = (n / 2, n - 1);
    let raw: Vec<(&'static str, String, u64)> = vec![
        (
            "param",
            "ƒ f(a: [u64; @N@]) → u64 ! ∅ { a[0] + a[@H@] + a[@L@] }\nƒ main() → u64 ! ∅ { μx ≔ [3u64; @N@]; x[0] ← 10u64; x[@H@] ← 20u64; x[@L@] ← 30u64; f(x) }\n".to_string(),
            60,
        ),
        (
            "param_copy",
            "ƒ g(a: [u8; @N@]) → u64 ! ∅ { μb ≔ a; b[0] ← 99u8; (b[0] as u64) + (a[0] as u64) * 1000u64 }\nƒ main() → u64 ! ∅ { μx ≔ [3u8; @N@]; x[0] ← 10u8; r ≔ g(x); r + (x[0] as u64) * 1000000u64 }\n".to_string(),
            10_010_099,
        ),
        (
            "ret",
            "ƒ mk(v: u8) → [u8; @N@] ! ∅ { μa ≔ [v; @N@]; a[0] ← 1u8; a[@L@] ← 2u8; a }\nƒ main() → u64 ! ∅ { x ≔ mk(7u8); (x[0] as u64) + (x[@H@] as u64) * 10u64 + (x[@L@] as u64) * 100u64 }\n".to_string(),
            271,
        ),
        (
            "ret_alias",
            "ƒ rev(p: &[u8; @N@]) → [u8; @N@] ! ∅ { μa ≔ [0u8; @N@]; a[0] ← p[@L@]; a[@L@] ← p[0]; a[@H@] ← p[@H@]; a }\nƒ main() → u64 ! ∅ { μx ≔ [4u8; @N@]; x[0] ← 1u8; x[@L@] ← 2u8; x ← rev(&x); (x[0] as u64) + (x[@H@] as u64) * 10u64 + (x[@L@] as u64) * 100u64 }\n".to_string(),
            142,
        ),
        (
            "arg_alias",
            "ƒ inc(a: [u8; @N@]) → [u8; @N@] ! ∅ { μb ≔ a; b[0] ← b[0] +% 1u8; b }\nƒ main() → u64 ! ∅ { μx ≔ [4u8; @N@]; x ← inc(x); x ← inc(x); (x[0] as u64) + (x[@L@] as u64) * 10u64 }\n".to_string(),
            46,
        ),
        (
            "rec",
            "ƒ rec(a: [u8; @N@], d: u64) → u64 ! ∅ ↓ d {\n  μres ≔ 0u64;\n  ⎇ d == 0u64 { res ← (a[0] as u64) + (a[@L@] as u64) * 10u64; } ⇝ { μb ≔ a; b[0] ← b[0] +% 1u8; res ← rec(b, d - 1u64); }\n  res\n}\nƒ main() → u64 ! ∅ { x ≔ [5u8; @N@]; rec(x, 3u64) }\n".to_string(),
            58,
        ),
        (
            "fnptr",
            "ƒ f(a: [u8; @N@]) → [u8; @N@] ! ∅ { μb ≔ a; b[@L@] ← 9u8; b }\nƒ ap(g: ƒ([u8; @N@]) → [u8; @N@] ! ∅, a: [u8; @N@]) → [u8; @N@] ! ∅ { g(a) }\nƒ main() → u64 ! ∅ { x ≔ [5u8; @N@]; y ≔ ap(f, x); (y[0] as u64) + (y[@L@] as u64) * 10u64 + (x[@L@] as u64) * 100u64 }\n".to_string(),
            595,
        ),
        (
            "trait",
            "⊏ Sum { ƒ sum(&self, a: [u8; @N@]) → u64 ! ∅; ƒ make(&self) → [u8; @N@] ! ∅; }\n▢ W { k: u8 }\n⊐ Sum for W { ƒ sum(&self, a: [u8; @N@]) → u64 ! ∅ { (a[0] as u64) + (a[@L@] as u64) + (self.k as u64) } ƒ make(&self) → [u8; @N@] ! ∅ { [self.k; @N@] } }\nƒ via<T: Sum>(t: &T) → u64 ! ∅ { x ≔ t.make(); t.sum(x) }\nƒ main() → u64 ! ∅ { w ≔ W { k: 6u8 }; via(&w) }\n".to_string(),
            18,
        ),
        (
            "generic",
            "ƒ id<T: Copy>(x: T) → T ! ∅ { x }\nƒ main() → u64 ! ∅ { μx ≔ [3u8; @N@]; x[@L@] ← 8u8; y ≔ id(x); z ≔ id(y); (z[0] as u64) + (z[@L@] as u64) * 10u64 }\n".to_string(),
            83,
        ),
        (
            "const",
            "□ T: [u8; @N@] ≔ [5u8; @N@];\nƒ f(a: [u8; @N@]) → u64 ! ∅ { a[@L@] as u64 }\nƒ main() → u64 ! ∅ { μa ≔ T; a[0] ← 9u8; b ≔ T; (a[0] as u64) + (b[0] as u64) * 10u64 + (T[@H@] as u64) * 100u64 + f(T) * 1000u64 }\n".to_string(),
            5_559,
        ),
        (
            // `□` nhỏ và `□` lớn trong cùng chương trình: `□` nhỏ giữ đường cũ (gọi hàm const, nhận giá trị)
            "const_mix",
            "□ S: u64 ≔ 7u64;\n■ Z: u64 ≔ 3u64;\n□ T: [u8; @N@] ≔ [5u8; @N@];\nƒ main() → u64 ! ∅ { s ≔ S; z ≔ Z; s + (T[@L@] as u64) * 10u64 + s * 100u64 + z * 1000u64 }\n".to_string(),
            3757,
        ),
        (
            "contract",
            "ƒ f(a: [u8; @N@], k: u64) → u64 ! ∅ ⊳ k <= 10 { (a[0] as u64) + k }\nƒ main() → u64 ! ∅ { x ≔ [3u8; @N@]; f(x, 5u64) }\n".to_string(),
            8,
        ),
    ];
    raw.into_iter()
        .map(|(name, t, v)| {
            (
                name,
                t.replace("@N@", &n.to_string())
                    .replace("@H@", &h.to_string())
                    .replace("@L@", &l.to_string()),
                v,
            )
        })
        .collect()
}

const GIB2_KIB: u64 = 2 * 1024 * 1024;

/// Mọi mẫu ở `n` ô, hồ sơ `profile`: `run` exit 0, đúng giá trị, ≤ 20 s, đỉnh RSS ≤ 2 GiB.
fn check_profile(samples: fn(u64) -> Vec<(&'static str, String, u64)>, profile: &str, ns: &[u64]) {
    for &n in ns {
        for (name, src, want) in samples(n) {
            let r = gritc(&format!("{name}_{n}_{profile}"), &src, "run", profile, 60);
            println!(
                "MEAS {name} {n} {profile} {:.1}s rss={}MiB",
                r.secs,
                r.rss_kib.map_or(0, |k| k / 1024)
            );
            assert!(!r.timed_out, "{name}/{n}/{profile}: quá 60 s");
            assert_eq!(
                r.code,
                Some(0),
                "{name}/{n}/{profile}: phải exit 0: {}",
                head(&r)
            );
            assert!(
                r.out.contains(&format!("main trả về {want}")),
                "{name}/{n}/{profile}: sai giá trị (đòi {want}): {}",
                head(&r)
            );
            assert!(
                r.secs <= 20.0,
                "{name}/{n}/{profile}: {:.1} s > 20 s",
                r.secs
            );
            if let Some(k) = r.rss_kib {
                assert!(
                    k <= GIB2_KIB,
                    "{name}/{n}/{profile}: đỉnh RSS {} MiB > 2 GiB",
                    k / 1024
                );
            }
        }
    }
}

#[test]
fn big_repeat_element_builds_and_runs_in_dev_v4_38d() {
    check_profile(samples_d1, "dev", &[1025, 4096, 65536]);
}

#[test]
fn big_repeat_element_builds_and_runs_in_release_v4_38d() {
    check_profile(samples_d1, "release", &[1025, 4096, 65536]);
}

#[test]
fn big_repeat_element_builds_and_runs_in_release_o2_v4_38d() {
    check_profile(samples_d1, "release-o2", &[1025, 4096, 65536]);
}

/// Đường D1 chỉ dùng `llvm.memmove` (G11) và KHÔNG còn `load`/`store` giá trị `[N x i8]` lớn; `memmove` xuất hiện ≥ 2 lần (vào ô tạm + trong vòng).
#[test]
fn big_repeat_lowers_to_memmove_not_ssa_v4_38d() {
    for (name, src, _) in samples_d1(4096) {
        let r = gritc(&format!("ir_{name}"), &src, "build", "dev", 60);
        assert_eq!(r.code, Some(0), "{name}: build phải exit 0: {}", head(&r));
        let calls =
            r.ir.lines()
                .filter(|l| l.contains("call void @llvm.memmove.p0.p0.i64"))
                .count();
        let big_ssa =
            r.ir.lines()
                .filter(|l| {
                    (l.contains(" = load [4096 x") || l.contains("store [4096 x"))
                        || l.contains("ret [4096 x")
                })
                .count();
        assert_eq!(big_ssa, 0, "{name}: còn giá trị SSA 4096 ô trong IR");
        assert!(calls >= 2, "{name}: đòi >= 2 `llvm.memmove`, có {calls}");
        assert!(
            !r.ir.contains("@llvm.memcpy"),
            "{name}: D1 dùng `memmove`, không `memcpy`"
        );
    }
}

/// Biên phạm vi D1: kiểu phần tử CHỨA `Secret` (`[s; 1]` hợp lệ, N = 1) ⇒ VẪN exit 3 ở mọi hồ sơ (vế xoá của B6 không đổi nghĩa).
#[test]
fn big_repeat_element_with_secret_stays_exit_3_v4_38d() {
    let src = "ƒ main() → u64 ! ∅ {\n  s ≔ ([1u8; 2048], Secret::new(5u64));\n  b ≔ [s; 1usize];\n  3u64\n}\n";
    for prof in ["dev", "release", "release-o2"] {
        let r = gritc(&format!("secret_{prof}"), src, "build", prof, 60);
        assert!(!r.timed_out, "{prof}: quá đồng hồ");
        assert_eq!(r.code, Some(3), "{prof}: phải exit 3: {}", head(&r));
        assert!(
            r.out.contains("theo giá trị"),
            "{prof}: thiếu 'theo giá trị': {}",
            head(&r)
        );
    }
}

/// Ranh giới: `w = 1 024` ⇒ vòng `store` cũ (không `memmove`), `w = 1 025` ⇒ đường D1. Chặn đột biến `>` ↔ `>=`.
#[test]
fn boundary_1024_keeps_old_repeat_and_1025_uses_d1_v4_38d() {
    let src = |n: u32| {
        format!(
            "ƒ main() → u64 ! ∅ {{\n  μx ≔ [3u8; {n}];\n  x[0] ← 10u8;\n  b ≔ [x; 2usize];\n  c ≔ b[1usize];\n  (c[0] as u64) + (c[{l}] as u64) * 100u64\n}}\n",
            l = n - 1
        )
    };
    let at = gritc("edge_1024", &src(1024), "run", "dev", 60);
    assert_eq!(at.code, Some(0), "1024: {}", head(&at));
    assert!(at.out.contains("main trả về 310"), "{}", head(&at));
    assert!(
        !at.ir.contains("@llvm.memmove"),
        "1024 ô phải giữ vòng `store` cũ"
    );
    let over = gritc("edge_1025", &src(1025), "run", "dev", 60);
    assert_eq!(over.code, Some(0), "1025: {}", head(&over));
    assert!(over.out.contains("main trả về 310"), "{}", head(&over));
    assert!(
        over.ir.contains("call void @llvm.memmove.p0.p0.i64"),
        "1025 ô phải dùng `memmove` (D1)"
    );
}

#[test]
fn big_params_returns_and_consts_build_and_run_in_dev_v4_38d() {
    check_profile(samples_d2, "dev", &[1025, 4096, 65536]);
}

#[test]
fn big_params_returns_and_consts_build_and_run_in_release_v4_38d() {
    check_profile(samples_d2, "release", &[1025, 4096, 65536]);
}

#[test]
fn big_params_returns_and_consts_build_and_run_in_release_o2_v4_38d() {
    check_profile(samples_d2, "release-o2", &[1025, 4096, 65536]);
}

/// Quy ước gián tiếp: KHÔNG còn `load`/`store`/`ret`/tham số `[N x …]` lớn theo giá trị trong IR, chỉ có `ptr` trần + `llvm.memmove` (không `memcpy`), và KHÔNG thuộc tính
/// `sret`/`byval`/`noalias`/`dereferenceable`/`nocapture` ở hàm Grit (G13).
#[test]
fn big_calls_use_bare_ptr_convention_v4_38d() {
    for (name, src, _) in samples_d2(4096) {
        let r = gritc(&format!("ir_{name}"), &src, "build", "dev", 60);
        assert_eq!(r.code, Some(0), "{name}: build phải exit 0: {}", head(&r));
        let big_ssa = r
            .ir
            .lines()
            .filter(|l| {
                l.contains(" = load [4096 x")
                    || l.contains("store [4096 x")
                    || l.contains("ret [4096 x")
                    || ((l.starts_with("define") || l.contains("call ")) && l.contains("[4096 x"))
            })
            .count();
        assert_eq!(
            big_ssa, 0,
            "{name}: còn giá trị/tham số [4096 x …] theo giá trị trong IR"
        );
        assert!(
            r.ir.contains("call void @llvm.memmove.p0.p0.i64"),
            "{name}: không có `memmove`"
        );
        assert!(
            !r.ir.contains("@llvm.memcpy"),
            "{name}: dùng `memmove`, không `memcpy`"
        );
        for bad in ["sret", "byval", "noalias", "dereferenceable", "nocapture"] {
            assert!(
                !r.ir
                    .lines()
                    .filter(|l| (l.starts_with("define") || l.starts_with("declare"))
                        && !l.contains("@llvm."))
                    .any(|l| l.contains(bad)),
                "{name}: thuộc tính `{bad}` ở hàm Grit"
            );
        }
    }
}

/// Biên phạm vi D2 ở MỌI hồ sơ: (1) kiểu CHỨA `Secret` ở tham số / trả về ⇒ VẪN exit 3 "theo giá trị"; (2) `spawn` với đối số lớn ⇒ exit 3 với thông điệp TƯỜNG MINH
/// nhắc `spawn` (không lỗi LLVM/ICE/panic); (3) intrinsic nhận `T` lớn (`Secret::new`, `Vec::push`) ⇒ exit 3 "theo giá trị".
#[test]
fn out_of_scope_big_forms_stay_exit_3_v4_38d() {
    let cases: [(&str, &str, &str); 10] = [
        (
            "secret_param",
            "ƒ f(s: ([u8; 2048], Secret<u64>)) → u64 ! ∅ { 3u64 }\nƒ main() → u64 ! ∅ { s ≔ ([1u8; 2048], Secret::new(5u64)); f(s) }\n",
            "theo giá trị",
        ),
        (
            "secret_return",
            "ƒ mk() → ([u8; 2048], Secret<u64>) ! ∅ { ([1u8; 2048], Secret::new(5u64)) }\nƒ main() → u64 ! ∅ { s ≔ mk(); 3u64 }\n",
            "theo giá trị",
        ),
        (
            "spawn_arg",
            "ƒ w(a: [u8; 2048]) ! ∅ { }\nƒ main() ! ∅ { spawn(w, [1u8; 2048]); }\n",
            "spawn",
        ),
        (
            // spawn với đối số lớn CHỨA Secret: cũng thông điệp tường minh về `spawn` (chặn đột biến `||` → `&&` của điều kiện chặn)
            "spawn_secret_arg",
            "ƒ w(a: ([u8; 2048], Secret<u64>)) ! ∅ { }\nƒ main() ! ∅ { spawn(w, ([1u8; 2048], Secret::new(5u64))); }\n",
            "spawn",
        ),
        (
            "secret_new",
            "ƒ main() → u64 ! ∅ { s ≔ Secret::new([1u8; 1025]); 3u64 }\n",
            "theo giá trị",
        ),
        (
            "vec_push",
            "ƒ main() → u64 ! {mem} { μar ≔ Arena::new(); μv ≔ Vec::new(&ar); v.push([1u8; 1025]); v.len() as u64 }\n",
            "theo giá trị",
        ),
        (
            // `Mutex::with(f, a)` gọi `f` gián tiếp ngoài `call` ⇒ đối số lớn: exit 3 tường minh (không lệch chữ ký LLVM)
            "mutex_with_big_arg",
            "#level(\"1\")\n▢ Lo { }\n■ M: Mutex<u32, Lo> ≔ Mutex::new(0u32);\nƒ f(v: &!u32, a: [u8; 2048]) → u32 ! ∅ { *v +% (a[0] as u32) }\nƒ main() ! {lock(Lo)} { M.with(f, [1u8; 2048]); }\n",
            "Mutex::with",
        ),
        (
            "mutex_with_big_ret",
            "#level(\"1\")\n▢ Lo { }\n■ M: Mutex<u32, Lo> ≔ Mutex::new(0u32);\nƒ g(v: &!u32, n: u32) → [u8; 2048] ! ∅ { [1u8; 2048] }\nƒ main() ! {lock(Lo)} { M.with(g, 1u32); }\n",
            "Mutex::with",
        ),
        (
            // `□` lớn làm đối số của INTRINSIC (không có quy ước gián tiếp) ⇒ exit 3 tường minh, không lỗi chữ ký LLVM
            "const_to_intrinsic",
            "□ K: [u8; 2048] ≔ [5u8; 2048];\nƒ main() → u64 ! {mem} { μar ≔ Arena::new(); μv ≔ Vec::new(&ar); v.push(K); v.len() as u64 }\n",
            "`□` lớn",
        ),
        (
            "secret_static",
            "■ K: Secret<[u8; 2048]> ≔ Secret::new([1u8; 2048]);\nƒ peek(k: &Secret<[u8; 2048]>) → u64 ! ∅ { 3u64 }\nƒ main() → u64 ! ∅ { peek(&K) }\n",
            "theo giá trị",
        ),
    ];
    for (name, src, needle) in cases {
        for prof in ["dev", "release", "release-o2"] {
            let r = gritc(&format!("oos_{name}_{prof}"), src, "build", prof, 60);
            assert!(!r.timed_out, "{name}/{prof}: quá đồng hồ");
            assert_eq!(r.code, Some(3), "{name}/{prof}: phải exit 3: {}", head(&r));
            assert!(
                r.out.contains(needle),
                "{name}/{prof}: thiếu `{needle}`: {}",
                head(&r)
            );
            for bad in ["LLVM ERROR", "panicked", "ICE", "internal"] {
                assert!(
                    !r.out.contains(bad),
                    "{name}/{prof}: `{bad}` trong thông điệp: {}",
                    head(&r)
                );
            }
        }
    }
}

/// Ranh giới D2: `w = 1 024` ⇒ đường cũ (tham số/trả về `[1024 x i8]` theo giá trị trong IR, KHÔNG `memmove`); `w = 1 025` ⇒ quy ước gián tiếp (không `[1025 x i8]` ở chữ ký).
/// Chặn đột biến `>` ↔ `>=` của vị từ `indirect`.
#[test]
fn boundary_1024_keeps_by_value_and_1025_goes_indirect_v4_38d() {
    let src = |n: u32| {
        format!(
            "ƒ mk(v: u8) → [u8; {n}] ! ∅ {{ [v; {n}] }}\nƒ f(a: [u8; {n}]) → u64 ! ∅ {{ (a[0] as u64) + (a[{l}] as u64) * 100u64 }}\nƒ main() → u64 ! ∅ {{ x ≔ mk(3u8); f(x) }}\n",
            l = n - 1
        )
    };
    let at = gritc("d2_edge_1024", &src(1024), "run", "dev", 60);
    assert_eq!(at.code, Some(0), "1024: {}", head(&at));
    assert!(at.out.contains("main trả về 303"), "{}", head(&at));
    assert!(
        !at.ir.contains("@llvm.memmove"),
        "1024 ô phải giữ quy ước theo giá trị cũ"
    );
    assert!(
        at.ir
            .lines()
            .any(|l| l.starts_with("define") && l.contains("[1024 x i8]")),
        "1024 ô: chữ ký theo giá trị `[1024 x i8]`"
    );
    let over = gritc("d2_edge_1025", &src(1025), "run", "dev", 60);
    assert_eq!(over.code, Some(0), "1025: {}", head(&over));
    assert!(over.out.contains("main trả về 303"), "{}", head(&over));
    assert!(
        over.ir.contains("call void @llvm.memmove.p0.p0.i64"),
        "1025 ô phải dùng `memmove`"
    );
    assert!(
        !over
            .ir
            .lines()
            .any(|l| l.starts_with("define") && l.contains("[1025 x i8]")),
        "1025 ô: chữ ký KHÔNG được mang `[1025 x i8]` theo giá trị"
    );
}

/// Đường KHÔNG lớn của `spawn` và `Mutex::with` còn nguyên (khoá đột biến "chặn mọi spawn/with" của `sig_has_indirect`).
#[test]
fn small_spawn_and_mutex_with_still_work_v4_38d() {
    let src = "#level(\"1\")\n▢ Lo { }\n■ M: Mutex<u32, Lo> ≔ Mutex::new(0u32);\nƒ add(v: &!u32, n: u32) → u32 ! ∅ { *v ← *v +% n; *v }\nƒ worker(n: u32) ! {lock(Lo)} { M.with(add, n); }\nƒ main() ! {lock(Lo)} { spawn(worker, 1u32); spawn(worker, 2u32); }\n";
    for prof in ["dev", "release", "release-o2"] {
        let r = gritc(&format!("small_sm_{prof}"), src, "run", prof, 60);
        assert!(!r.timed_out, "{prof}: quá đồng hồ");
        assert_eq!(r.code, Some(0), "{prof}: phải exit 0: {}", head(&r));
    }
}
