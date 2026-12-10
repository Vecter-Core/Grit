//! V4-38c (ADR §23.4–§23.6, phương án HẸP): nâng giới hạn "chuyển aggregate THEO GIÁ TRỊ > 1 024 ô ⇒ exit 3" (V4-38) cho đúng BA dạng, bằng `llvm.memmove`
//! (không qua giá trị SSA): (1) sao chép chỗ→chỗ `dest ← src` (Copy/Move) của kiểu `w > 1 024`; (2) `aggregate` (V3-11: `p ← (p.1, p.0)`) có toán hạng `w > 1 024`
//! — mỗi toán hạng như vậy `memmove` vào một ô TẠM trước rồi mới ghi đích; (3) khởi tạo `■` ghi THẲNG vào global (không `store` giá trị trả về), TRỪ static chứa `Secret`
//! (vẫn exit 3). Vẫn exit 3 (V4-38d, cần ADR riêng): tham số/trả về theo giá trị, `□` lớn, phần tử lặp `[v; n]` có `v` lớn.
//! Mỗi mẫu chạy `gritc` THẬT ở tiến trình con có `ulimit -v 4194304` và đồng hồ; ca `w = 65 536` đòi ≤ 20 s và đỉnh RSS ≤ 2 GiB (Linux: đọc `VmHWM` của tiến trình con).
//! Hợp đồng TCB: `docs/TCB_INTRINSICS.md` mục G (G11) và B6 ("Đổi mã sau khi ghi hợp đồng V4-38c"). Chỉ Unix (`ulimit` qua `sh`); Windows CHƯA KIỂM.
//! Số 1 024 để LITERAL: đổi hằng ở mã nguồn phải làm các ca biên làm ĐỎ.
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
        .join("v4_38c")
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

/// phần tử `i` của literal liệt kê: `(i % 251) + 1`
fn elem(i: u64) -> u64 {
    i % 251 + 1
}

/// Mẫu `(tên, mã nguồn, giá trị main)` với `n` ô. `@N@` = số ô, `@H@` = n/2, `@L@` = n−1.
fn samples(n: u64) -> Vec<(&'static str, String, u64)> {
    let (h, l) = (n / 2, n - 1);
    let list = (0..n)
        .map(|i| format!("{}u8", elem(i)))
        .collect::<Vec<_>>()
        .join(", ");
    let raw: Vec<(&'static str, String, u64)> = vec![
        (
            // init `■` literal lặp: ghi thẳng vào global
            "static_rep",
            "■ T: [u8; @N@] ≔ [7u8; @N@];\nƒ main() → u64 ! ∅ {\n  (T[0] as u64) + (T[@H@] as u64) * 100u64 + (T[@L@] as u64) * 10000u64\n}\n".to_string(),
            70707,
        ),
        (
            "static_rep64",
            "■ T: [u64; @N@] ≔ [7u64; @N@];\nƒ main() → u64 ! ∅ {\n  T[0] + T[@H@] * 100u64 + T[@L@] * 10000u64\n}\n".to_string(),
            70707,
        ),
        (
            // init `■` literal LIỆT KÊ từng phần tử
            "static_list",
            format!(
                "■ T: [u8; @N@] ≔ [{list}];\nƒ main() → u64 ! ∅ {{\n  (T[0] as u64) + (T[@H@] as u64) * 100u64 + (T[@L@] as u64) * 10000u64\n}}\n"
            ),
            elem(0) + elem(h) * 100 + elem(l) * 10000,
        ),
        (
            // init `■` là tuple có toán hạng lớn (aggregate qua ô tạm) + trường nhỏ
            "static_tuple",
            "■ P: ([u8; @N@], u32) ≔ ([7u8; @N@], 5u32);\nƒ main() → u64 ! ∅ {\n  (P.0[0] as u64) + (P.0[@L@] as u64) * 100u64 + (P.1 as u64) * 10000u64\n}\n".to_string(),
            50_707,
        ),
        (
            // init `■` bằng cách sao chép static khác (chỗ→chỗ từ global)
            "static_from_static",
            "■ A: [u8; @N@] ≔ [7u8; @N@];\n■ B: [u8; @N@] ≔ A;\nƒ main() → u64 ! ∅ {\n  (B[0] as u64) + (B[@H@] as u64) * 100u64 + (A[@L@] as u64) * 10000u64\n}\n".to_string(),
            70707,
        ),
        (
            // trường struct qua `Move`/Copy của local, rồi `v ≔ s.a` (chỗ→chỗ từ trường)
            "field",
            "▢ S { a: [u8; @N@], t: u32 }\nƒ main() → u64 ! ∅ {\n  μx ≔ [3u8; @N@];\n  x[0] ← 10u8;\n  x[@H@] ← 20u8;\n  x[@L@] ← 30u8;\n  y ≔ x;\n  s ≔ S { a: y, t: 5u32 };\n  v ≔ s.a;\n  (v[0] as u64) + (v[@H@] as u64) * 100u64 + (v[@L@] as u64) * 10000u64 + (s.t as u64) * 1000000u64\n}\n".to_string(),
            5_302_010,
        ),
        (
            // gán chỗ→chỗ vào local đã có + tự gán `z ← z`
            "move",
            "ƒ main() → u64 ! ∅ {\n  μx ≔ [3u8; @N@];\n  x[0] ← 10u8;\n  x[@H@] ← 20u8;\n  x[@L@] ← 30u8;\n  μz ≔ [0u8; @N@];\n  z ← x;\n  z ← z;\n  (z[0] as u64) + (z[@H@] as u64) * 100u64 + (z[@L@] as u64) * 10000u64\n}\n".to_string(),
            302_010,
        ),
        (
            // payload của `Some(..)` (aggregate enum có toán hạng lớn) rồi gỡ ra bằng `⌥`
            "some",
            "ƒ main() → u64 ! ∅ {\n  μx ≔ [5u8; @N@];\n  x[0] ← 6u8;\n  x[@L@] ← 7u8;\n  o ≔ Some(x);\n  ⌥ o {\n    Some(a) ↦ (a[0] as u64) + (a[@H@] as u64) * 100u64 + (a[@L@] as u64) * 10000u64,\n    None ↦ 0u64\n  }\n}\n".to_string(),
            70_506,
        ),
        (
            // V3-11: gán aggregate tự tham chiếu ngay trên local (đọc HẾT toán hạng trước khi ghi)
            "swap",
            "ƒ main() → u64 ! ∅ {\n  μx ≔ [1u8; @N@];\n  x[0] ← 2u8;\n  x[@L@] ← 3u8;\n  μy ≔ [4u8; @N@];\n  y[0] ← 5u8;\n  y[@L@] ← 6u8;\n  μp ≔ (x, y);\n  p ← (p.1, p.0);\n  q ≔ p.0;\n  r ≔ p.1;\n  (q[0] as u64) + (q[@L@] as u64) * 10u64 + (r[0] as u64) * 100u64 + (r[@L@] as u64) * 1000u64\n}\n".to_string(),
            3265,
        ),
        (
            // V3-11 qua `Deref`: nguồn và đích cùng nằm trong đối tượng `*p` (chồng lấn THẬT giữa trường 0 và trường 1 của cùng tuple)
            "swap_deref",
            "ƒ sw(p: &!([u8; @N@], [u8; @N@])) ! ∅ {\n  *p ← (p.1, p.0);\n}\nƒ main() → u64 ! ∅ {\n  μx ≔ [1u8; @N@];\n  x[0] ← 2u8;\n  x[@L@] ← 3u8;\n  μy ≔ [4u8; @N@];\n  y[0] ← 5u8;\n  y[@L@] ← 6u8;\n  μp ≔ (x, y);\n  sw(&!p);\n  q ≔ p.0;\n  r ≔ p.1;\n  (q[0] as u64) + (q[@L@] as u64) * 10u64 + (r[0] as u64) * 100u64 + (r[@L@] as u64) * 1000u64\n}\n".to_string(),
            3265,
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

/// Mọi mẫu ở `n` ô, hồ sơ `profile`: `run` exit 0, đúng giá trị, ≤ 20 s, đỉnh RSS ≤ 2 GiB (đòi ĐÚNG số đo thật; không đo được RSS thì chỉ bỏ vế RSS).
fn check_profile(profile: &str, ns: &[u64]) {
    for &n in ns {
        for (name, src, want) in samples(n) {
            // ADR §24.2(1): literal LIỆT KÊ chỉ đòi ở 1 025 và 4 096 ô. V4-38e bước 1 đã bỏ bậc 2 của front-end (gt-mir seq_operands/stabilize); bước 2 đo lại ở 65 536: dev 4,2 s, release 5,3 s, release-o2 38,2 s / 1 747 MiB (> 20 s: -O2 trên hàm init, chờ ADR bước 3) — nên VẪN loại ở 65 536 (docs/V4_TRIAGE.md V4-38e); ngưỡng 20 s/2 GiB KHÔNG nới.
            if name == "static_list" && n >= 65536 {
                continue;
            }
            let r = gritc(&format!("{name}_{n}_{profile}"), &src, "run", profile, 60);
            // số đo (xem bằng `--nocapture`): giây, đỉnh RSS MiB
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
fn big_aggregates_build_and_run_in_dev_v4_38c() {
    check_profile("dev", &[1025, 4096, 65536]);
}

#[test]
fn big_aggregates_build_and_run_in_release_v4_38c() {
    check_profile("release", &[1025, 4096, 65536]);
}

#[test]
fn big_aggregates_build_and_run_in_release_o2_v4_38c() {
    check_profile("release-o2", &[1025, 4096, 65536]);
}

/// Đường mới dùng `llvm.memmove` (không `memcpy`: không có nghĩa vụ chứng minh nguồn/đích rời nhau) và KHÔNG còn `store`/`load`/`ret` của giá trị aggregate lớn:
/// dev, IR nguyên văn. `static_*`: `gt_entry` gọi hàm khởi tạo kiểu `void` (không ghi lại giá trị trả về).
#[test]
fn big_copies_lower_to_memmove_not_memcpy_v4_38c() {
    for (name, src, _) in samples(4096) {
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
        // literal lặp/liệt kê ghi thẳng vào đích (vòng `repeat` / từng `store` ô) nên không cần `memmove`; mọi mẫu còn lại có chuyển chỗ→chỗ
        if !(name.starts_with("static_rep") || name == "static_list") {
            assert!(calls >= 1, "{name}: không có `llvm.memmove` nào trong IR");
        }
        assert!(
            !r.ir.contains("@llvm.memcpy"),
            "{name}: đường V4-38c phải dùng `memmove`, không `memcpy`"
        );
    }
}

/// Vẫn exit 3 "theo giá trị" ở MỌI hồ sơ (hiện trạng giữ; V4-38d): static chứa `Secret` > 1 024 ô, tham số theo giá trị, trả về theo giá trị, `□` lớn,
/// phần tử lặp `[v; n]` có `v` lớn.
#[test]
fn deferred_forms_stay_exit_3_v4_38c() {
    let cases: [(&str, &str); 7] = [
        (
            "secret_static",
            "■ K: Secret<[u8; 2048]> ≔ Secret::new([1u8; 2048]);\nƒ peek(k: &Secret<[u8; 2048]>) → u64 ! ∅ { 3u64 }\nƒ main() → u64 ! ∅ { peek(&K) }\n",
        ),
        (
            // init `■` có phần `Secret` VÀ phần lớn (không qua lời gọi theo giá trị): chỉ loại trừ Secret của `direct_static` giữ nó ở exit 3 (nếu `_0` là bí danh của global thì `Return` xoá CHÍNH static)
            "secret_struct_static",
            "▢ S { k: Secret<u64>, b: [u8; 2048] }\n■ G: S ≔ S { k: Secret::new(7u64), b: [1u8; 2048] };\nƒ main() → u64 ! ∅ { G.b[3usize] as u64 }\n",
        ),
        (
            "param",
            "ƒ f(a: [u64; 2048]) → u64 ! ∅ {\n  a[0] + a[2047]\n}\nƒ main() → u64 ! ∅ {\n  μx ≔ [3u64; 2048];\n  f(x)\n}\n",
        ),
        (
            "return",
            "ƒ mk() → [u8; 2048] ! ∅ { [1u8; 2048] }\nƒ main() → u64 ! ∅ {\n  x ≔ mk();\n  x[3] as u64\n}\n",
        ),
        (
            "const",
            "□ T: [u8; 2048] ≔ [5u8; 2048];\nƒ main() → u64 ! ∅ { T[3] as u64 }\n",
        ),
        (
            "repeat_elem",
            "ƒ main() → u64 ! ∅ {\n  μa ≔ [1u8; 2048];\n  a[0] ← 9u8;\n  b ≔ [a; 2usize];\n  c ≔ b[1usize];\n  c[0] as u64\n}\n",
        ),
        (
            // chuyển theo giá trị 1 025 ô qua lời gọi hàm (tham số) dù phần còn lại của chương trình dùng đường mới
            "param_after_move",
            "ƒ f(a: [u8; 1025]) → u64 ! ∅ {\n  a[0] as u64\n}\nƒ main() → u64 ! ∅ {\n  μx ≔ [3u8; 1025];\n  μy ≔ [0u8; 1025];\n  y ← x;\n  f(y)\n}\n",
        ),
    ];
    for (name, src) in cases {
        for prof in ["dev", "release", "release-o2"] {
            let r = gritc(&format!("def_{name}_{prof}"), src, "build", prof, 60);
            assert!(!r.timed_out, "{name}/{prof}: quá đồng hồ");
            assert_eq!(r.code, Some(3), "{name}/{prof}: phải exit 3: {}", head(&r));
            assert!(
                r.out.contains("theo giá trị"),
                "{name}/{prof}: thiếu 'theo giá trị': {}",
                head(&r)
            );
        }
    }
}

/// Ranh giới: 1 024 ô còn đường cũ (IR KHÔNG có `memmove` của đường mới cho chuyển chỗ→chỗ), 1 025 ô đã dùng đường mới. Chặn đột biến `>` ↔ `>=` của ranh giới.
#[test]
fn boundary_1024_uses_old_path_and_1025_the_new_one_v4_38c() {
    let src = |n: u32| {
        format!(
            "ƒ main() → u64 ! ∅ {{\n  μx ≔ [3u8; {n}];\n  x[0] ← 10u8;\n  μz ≔ [0u8; {n}];\n  z ← x;\n  (z[0] as u64) + (z[{l}] as u64) * 100u64\n}}\n",
            l = n - 1
        )
    };
    let at = gritc("edge_1024", &src(1024), "run", "dev", 60);
    assert_eq!(at.code, Some(0), "1024: {}", head(&at));
    assert!(at.out.contains("main trả về 310"), "{}", head(&at));
    assert!(
        !at.ir.contains("@llvm.memmove"),
        "1024 ô phải giữ đường load/store cũ"
    );
    let over = gritc("edge_1025", &src(1025), "run", "dev", 60);
    assert_eq!(over.code, Some(0), "1025: {}", head(&over));
    assert!(over.out.contains("main trả về 310"), "{}", head(&over));
    assert!(
        over.ir.contains("call void @llvm.memmove.p0.p0.i64"),
        "1025 ô phải dùng `memmove`"
    );
}
