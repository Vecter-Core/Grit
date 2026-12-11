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
