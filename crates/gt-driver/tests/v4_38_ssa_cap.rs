//! V4-38 (Gemini V4, ADR §19–§22): DoS trình biên dịch qua aggregate lớn. Gốc: codegen LLVM chuyển aggregate THEO GIÁ TRỊ SSA (static khởi tạo, trường struct,
//! tham số, `Some(..)`, phần tử `[v; n]`, `p ← (p.1, p.0)`), LLVM tách thành từng ô ⇒ chi phí siêu tuyến tính (dev 16 384 ô 25,9 s; OOM ở 2^16 trở lên), và đối tượng
//! tại chỗ cực lớn / thông dịch `vec![v; n]` hết bộ nhớ. Quyết định cuối §22: trần chuyển-theo-giá-trị DUY NHẤT 1 024 ô cho mọi hồ sơ (`C + 1` ⇒ `build` exit 3,
//! "theo giá trị"), đối tượng ≤ 2^31−1 byte và ô (vượt ⇒ exit 3 "kiểu quá lớn"), thông dịch `[v; n]` > 2^21 nút ⇒ exit 71. KHÔNG mã lỗi mới; `check` vẫn xanh.
//! Mỗi mẫu chạy `gritc` THẬT ở tiến trình con có `ulimit -v 4194304` (4 GiB) và đồng hồ; mẫu gây abort KHÔNG nằm trong `tests/` (chỉ được sinh lúc chạy test).
//! Chỉ Unix (`ulimit` qua `sh`): trên Windows không chạy (CHƯA KIỂM ở đó). 6 ca cần backend LLVM (trần theo giá trị, exit 3 của `build`) mang `#[cfg(feature = "llvm")]`; bản `--no-default-features` (chỉ thông dịch, job CI linux-nollvm) chỉ chạy 2 ca hợp lệ cho thông dịch.
//! Số 1 024 để LITERAL (không dùng `gt_layout::MAX_SSA_AGGREGATE_WEIGHT`): đổi hằng ở mã nguồn phải làm các ca biên dưới ĐỎ.
//! V4-38c (ADR §23.5, 2026-12-09): ba dạng — chép chỗ→chỗ, `aggregate` có toán hạng lớn, khởi tạo `■` — nay chạy được ở `w > 1 024` bằng `llvm.memmove`
//! (`v4_38c_memmove.rs`); bộ này chỉ còn khẳng định các dạng VẪN exit 3 (tham số theo giá trị, phần tử lặp `[v; n]` lớn) và ranh giới.
#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::process::{Command, Stdio};
#[cfg(unix)]
use std::time::{Duration, Instant};

#[cfg(unix)]
#[cfg_attr(not(feature = "llvm"), allow(dead_code))] // `secs`/`ir` chỉ được đọc bởi các ca LLVM
struct Run {
    code: Option<i32>,
    out: String,
    secs: f64,
    timed_out: bool,
    /// IR LLVM (`GRITC_DUMP_IR`); rỗng nếu `gritc` dừng trước khi phát
    ir: String,
}

/// `gritc <mode> <tệp> [-o exe] --profile=<profile> [extra…]` trên `src`, `ulimit -v 4194304`, đồng hồ `secs`.
#[cfg(unix)]
fn gritc(tag: &str, src: &str, mode: &str, profile: &str, extra: &[&str], secs: u64) -> Run {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("v4_38")
        .join(tag);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tạo thư mục");
    let p = dir.join("main.gt");
    std::fs::write(&p, src).expect("ghi");
    let outp = dir.join("out.txt");
    let out_file = std::fs::File::create(&outp).expect("tạo tệp ra");
    let err_file = out_file.try_clone().expect("nhân bản tệp ra");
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
    c.args(extra);
    let ir_path = dir.join("main.ll");
    let mut child = c
        .env("GRITC_DUMP_IR", &ir_path)
        .stdin(Stdio::null())
        .stdout(out_file)
        .stderr(err_file)
        .spawn()
        .expect("chạy gritc");
    let t0 = Instant::now();
    let (mut timed_out, mut code) = (false, None);
    loop {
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
        std::thread::sleep(Duration::from_millis(50));
    }
    Run {
        code,
        out: std::fs::read_to_string(&outp).unwrap_or_default(),
        secs: t0.elapsed().as_secs_f64(),
        timed_out,
        ir: std::fs::read_to_string(&ir_path).unwrap_or_default(),
    }
}

#[cfg(unix)]
fn head(r: &Run) -> String {
    r.out.chars().take(400).collect()
}

/// Mẫu `(tên, mã nguồn, giá trị main khi `N` = trần)`; `@N@` = số ô, `@H@` = N/2, `@L@` = N−1.
#[cfg(unix)]
#[cfg(feature = "llvm")]
fn samples(n: u64) -> Vec<(&'static str, String, u64)> {
    let raw: [(&str, &str, u64); 6] = [
        (
            // khởi tạo static luôn trả GIÁ TRỊ rồi `store` ⇒ mọi static > trần
            "static",
            "■ T: [u8; @N@] ≔ [7u8; @N@];\nƒ main() → u64 ! ∅ {\n  (T[0] as u64) + (T[@H@] as u64) * 100u64 + (T[@L@] as u64) * 10000u64\n}\n",
            70707,
        ),
        (
            // trường struct qua `Move` của local
            "field",
            "▢ S { a: [u8; @N@], t: u32 }\nƒ main() → u64 ! ∅ {\n  μx ≔ [3u8; @N@];\n  x[0] ← 10u8;\n  x[@H@] ← 20u8;\n  x[@L@] ← 30u8;\n  y ≔ x;\n  s ≔ S { a: y, t: 5u32 };\n  v ≔ s.a;\n  (v[0] as u64) + (v[@H@] as u64) * 100u64 + (v[@L@] as u64) * 10000u64 + (s.t as u64) * 1000000u64\n}\n",
            5_302_010,
        ),
        (
            // tham số theo giá trị
            "param",
            "ƒ f(a: [u64; @N@]) → u64 ! ∅ {\n  a[0] + a[@H@] + a[@L@]\n}\nƒ main() → u64 ! ∅ {\n  μx ≔ [3u64; @N@];\n  x[0] ← 10u64;\n  x[@H@] ← 20u64;\n  x[@L@] ← 30u64;\n  f(x)\n}\n",
            60,
        ),
        (
            // payload của `Some(..)`
            "some",
            "ƒ main() → u64 ! ∅ {\n  μx ≔ [5u8; @N@];\n  x[0] ← 6u8;\n  x[@L@] ← 7u8;\n  o ≔ Some(x);\n  ⌥ o {\n    Some(a) ↦ (a[0] as u64) + (a[@H@] as u64) * 100u64 + (a[@L@] as u64) * 10000u64,\n    None ↦ 0u64\n  }\n}\n",
            70506,
        ),
        (
            // phần tử lặp `[v; 2]` theo giá trị
            "repeat",
            "ƒ main() → u64 ! ∅ {\n  μa ≔ [1u8; @N@];\n  a[0] ← 9u8;\n  a[@L@] ← 8u8;\n  b ≔ [a; 2usize];\n  c ≔ b[1usize];\n  d ≔ b[0usize];\n  (c[0] as u64) + (c[@L@] as u64) * 10u64 + (d[@H@] as u64) * 100u64\n}\n",
            189,
        ),
        (
            // V3-11: gán aggregate tự tham chiếu (đọc HẾT toán hạng trước khi ghi)
            "swap",
            "ƒ main() → u64 ! ∅ {\n  μx ≔ [1u8; @N@];\n  x[0] ← 2u8;\n  x[@L@] ← 3u8;\n  μy ≔ [4u8; @N@];\n  y[0] ← 5u8;\n  y[@L@] ← 6u8;\n  μp ≔ (x, y);\n  p ← (p.1, p.0);\n  q ≔ p.0;\n  r ≔ p.1;\n  (q[0] as u64) + (q[@L@] as u64) * 10u64 + (r[0] as u64) * 100u64 + (r[@L@] as u64) * 1000u64\n}\n",
            3265,
        ),
    ];
    raw.iter()
        .map(|(name, t, v)| {
            (
                *name,
                t.replace("@N@", &n.to_string())
                    .replace("@H@", &(n / 2).to_string())
                    .replace("@L@", &(n - 1).to_string()),
                *v,
            )
        })
        .collect()
}

#[cfg(unix)]
const PROFILES: [&str; 3] = ["dev", "release", "release-o2"];

/// Trần chuyển-theo-giá-trị: `C + 1` = 1 025 ô ở dạng CÒN bị chặn sau V4-38d D1/D2 (intrinsic nhận `T` lớn; tham số/trả về/`□`/`[v; n]` lớn chạy được: `v4_38d.rs`) ⇒ `build` exit 3 "theo giá trị",
/// nhanh (< 5 s), ở MỌI hồ sơ (kết quả độc lập hồ sơ). Các dạng khác (static, trường struct, `Some(..)`, hoán vị) chạy được từ V4-38c: xem `v4_38c_memmove.rs`.
#[cfg(unix)]
#[cfg(feature = "llvm")]
#[test]
fn ssa_aggregate_just_over_cap_is_exit_3_in_every_profile_v4_38() {
    // sau V4-38d D2 tham số lớn không-Secret chạy được (`v4_38d.rs`); dạng còn bị chặn ở 1 025 ô: intrinsic nhận `T` lớn (`Secret::new`)
    let cases = [(
        "secret_new",
        "ƒ main() → u64 ! ∅ { s ≔ Secret::new([1u8; 1025]); 3u64 }\n".to_string(),
        0u64,
    )];
    for (name, src, _) in cases {
        for prof in PROFILES {
            let r = gritc(&format!("over_{name}_{prof}"), &src, "build", prof, &[], 60);
            assert!(!r.timed_out, "{name}/{prof}: quá đồng hồ");
            assert_eq!(
                r.code,
                Some(3),
                "{name}/{prof}: `build` aggregate 1025 ô phải exit 3 (lỗi dùng/IO: giới hạn backend): {}",
                head(&r)
            );
            assert!(
                r.out.contains("theo giá trị"),
                "{name}/{prof}: thiếu 'theo giá trị': {}",
                head(&r)
            );
            assert!(
                r.secs < 5.0,
                "{name}/{prof}: từ chối phải nhanh (< 5 s), thực tế {:.1} s",
                r.secs
            );
        }
    }
}

/// Biên: đúng `C` = 1 024 ô PHẢI dựng + chạy đúng (đầu/giữa/cuối) — dev cho mọi mẫu; release và release-o2 cho mẫu static và trường struct.
#[cfg(unix)]
#[cfg(feature = "llvm")]
#[test]
fn ssa_aggregate_exactly_at_cap_builds_and_runs_v4_38() {
    for (name, src, want) in samples(1024) {
        let profs: &[&str] = if name == "static" || name == "field" {
            &PROFILES
        } else {
            &["dev"]
        };
        for prof in profs {
            let r = gritc(&format!("at_{name}_{prof}"), &src, "run", prof, &[], 60);
            assert!(!r.timed_out, "{name}/{prof}: quá đồng hồ");
            assert_eq!(r.code, Some(0), "{name}/{prof}: phải exit 0: {}", head(&r));
            assert!(
                r.out.contains(&format!("main trả về {want}")),
                "{name}/{prof}: sai giá trị (đòi {want}): {}",
                head(&r)
            );
        }
    }
}

/// Kiểu cỡ 0 vẫn tính 1 ô mỗi phần tử (`max(1, …)`): `[(); 1025]` có `w = 1 025` nên sao chép chỗ→chỗ đi đường `memmove` (V4-38c; cỡ 0 byte) — IR có `memmove`;
/// `[(); 1024]` còn đường cũ (không có `memmove`). Mảng lồng cỡ 0 `[[(); 40]; 40]` = 1 600 ô cũng đi đường mới. Cả ba chạy được (trước V4-38c: exit 3).
#[cfg(unix)]
#[cfg(feature = "llvm")]
#[test]
fn zero_sized_aggregate_counts_one_cell_per_element_v4_38() {
    let moved = |ty: &str| format!("ƒ main() → u64 ! ∅ {{\n  x ≔ {ty};\n  y ≔ x;\n  7u64\n}}\n");
    let ok = gritc("zst_1024", &moved("[(); 1024]"), "run", "dev", &[], 60);
    assert_eq!(ok.code, Some(0), "[(); 1024] phải chạy: {}", head(&ok));
    assert!(ok.out.contains("main trả về 7"), "{}", head(&ok));
    assert!(
        !ok.ir.contains("@llvm.memmove"),
        "[(); 1024]: đường cũ, không memmove"
    );
    for (tag, ty) in [("zst_1025", "[(); 1025]"), ("zst_nested", "[[(); 40]; 40]")] {
        let r = gritc(tag, &moved(ty), "run", "dev", &[], 60);
        assert_eq!(r.code, Some(0), "{ty}: phải chạy (memmove): {}", head(&r));
        assert!(r.out.contains("main trả về 7"), "{ty}: {}", head(&r));
        assert!(
            r.ir.contains("call void @llvm.memmove.p0.p0.i64"),
            "{ty}: phải dùng memmove cho w > 1 024"
        );
    }
}

/// Trọng số của kiểu HỢP THÀNH: tuple = TỔNG các trường (512 + 512 = 1 024 ô: đường cũ, 513 + 513 = 1 026 ⇒ `memmove` dù mỗi trường ≤ 1 024; trước V4-38c: exit 3); enum = 1 + biến thể lớn nhất
/// (trần ô của đối tượng 2^31−1: biến thể `[(); 2147483646]` vừa đủ, `[(); 2147483647]` + thẻ ⇒ 2^31 ⇒ "kiểu quá lớn"); struct tại chỗ gồm hai mảng cỡ 0 cực lớn
/// (mỗi mảng ≤ 2^31−1 ô nhưng tổng vượt) ⇒ "kiểu quá lớn".
#[cfg(unix)]
#[cfg(feature = "llvm")]
#[test]
fn compound_type_weights_are_summed_not_maxed_v4_38() {
    let pair = |n: u32| {
        format!(
            "ƒ main() → u64 ! ∅ {{\n  μx ≔ [1u8; {n}];\n  x[0] ← 2u8;\n  μy ≔ [3u8; {n}];\n  y[{l}] ← 4u8;\n  p ≔ (x, y);\n  q ≔ p;\n  r ≔ q.0;\n  s ≔ q.1;\n  (r[0] as u64) + (s[{l}] as u64) * 10u64\n}}\n",
            l = n - 1
        )
    };
    let ok = gritc("pair_512", &pair(512), "run", "dev", &[], 60);
    assert_eq!(ok.code, Some(0), "tuple 2 × 512 ô phải chạy: {}", head(&ok));
    assert!(ok.out.contains("main trả về 42"), "{}", head(&ok));
    assert!(
        !ok.ir.contains("@llvm.memmove"),
        "tuple 512 + 512 = 1 024 ô: đường cũ, không memmove"
    );
    // V4-38c: 513 + 513 = 1 026 > 1 024 dù mỗi trường ≤ 1 024 ⇒ `q ≔ p` đi đường `memmove` (trước: exit 3). Có `memmove` ⇒ tổng được CỘNG, không lấy max.
    let over = gritc("pair_513", &pair(513), "run", "dev", &[], 60);
    assert_eq!(
        over.code,
        Some(0),
        "tuple 2 × 513 ô phải chạy: {}",
        head(&over)
    );
    assert!(over.out.contains("main trả về 42"), "{}", head(&over));
    assert!(
        over.ir.contains("call void @llvm.memmove.p0.p0.i64"),
        "tuple 513 + 513 = 1 026 ô phải dùng memmove (tổng, không max)"
    );

    let enum_src = |n: &str| {
        format!(
            "⊔ E {{ A(u8), B([(); {n}]) }}\nƒ main() → u64 ! ∅ {{\n  e ≔ E::A(1u8);\n  7u64\n}}\n"
        )
    };
    let at = gritc("enum_at", &enum_src("2147483646"), "build", "dev", &[], 60);
    assert_eq!(
        at.code,
        Some(0),
        "enum đúng trần ô phải dựng: {}",
        head(&at)
    );
    let over = gritc(
        "enum_over",
        &enum_src("2147483647"),
        "build",
        "dev",
        &[],
        60,
    );
    assert_eq!(
        over.code,
        Some(3),
        "enum vượt trần ô phải exit 3: {}",
        head(&over)
    );
    assert!(over.out.contains("kiểu quá lớn"), "{}", head(&over));

    let two = "ƒ main() → u64 ! ∅ {\n  t ≔ ([(); 2147483647], [(); 2147483647]);\n  7u64\n}\n";
    let r = gritc("two_zst_arrays", two, "build", "dev", &[], 60);
    assert_eq!(
        r.code,
        Some(3),
        "hai mảng cỡ 0 cực lớn phải exit 3: {}",
        head(&r)
    );
    assert!(r.out.contains("kiểu quá lớn"), "{}", head(&r));
}

/// Đối tượng TẠI CHỖ (không chuyển theo giá trị) lớn tới 2^31−1 byte vẫn DỰNG được ở cả 3 hồ sơ (KHÔNG chạy: khung stack 2 GiB là V4-38b).
#[cfg(unix)]
#[test]
fn huge_in_place_object_still_builds_v4_38() {
    let b8 = "ƒ main() → u64 ! ∅ {\n  μb ≔ [0u8; 2147483647];\n  b[0] ← 7u8;\n  b[2147483646] ← 9u8;\n  r ≔ &b[..];\n  (r[0] as u64) * 100u64 + (b[2147483646] as u64)\n}\n";
    let c64 = "ƒ main() → u64 ! ∅ {\n  μc ≔ [0u64; 268435455];\n  c[0] ← 7u64;\n  c[268435454] ← 9u64;\n  r ≔ &c[..];\n  r[0] * 100u64 + c[268435454]\n}\n";
    for prof in PROFILES {
        let r = gritc(&format!("ip8_{prof}"), b8, "build", prof, &[], 60);
        assert!(!r.timed_out, "u8/{prof}: quá đồng hồ");
        assert_eq!(
            r.code,
            Some(0),
            "u8/{prof}: build phải exit 0: {}",
            head(&r)
        );
    }
    let r = gritc("ip64_dev", c64, "build", "dev", &[], 60);
    assert!(!r.timed_out, "u64: quá đồng hồ");
    assert_eq!(r.code, Some(0), "u64: build phải exit 0: {}", head(&r));
}

/// Đối tượng tại chỗ 1 MiB (< 8 MiB của luồng chính) dựng VÀ chạy đúng ở cả 3 hồ sơ: đường tại chỗ chạy được, không chỉ dựng được.
#[cfg(unix)]
#[cfg(feature = "llvm")]
#[test]
fn in_place_one_mib_object_builds_and_runs_v4_38() {
    let src = "ƒ main() → u64 ! ∅ {\n  μb ≔ [0u8; 1048576];\n  b[0] ← 7u8;\n  b[524288] ← 8u8;\n  b[1048575] ← 9u8;\n  r ≔ &b[..];\n  (r[0] as u64) + (r[524288] as u64) * 100u64 + (b[1048575] as u64) * 10000u64\n}\n";
    for prof in PROFILES {
        let r = gritc(&format!("mib_{prof}"), src, "run", prof, &[], 60);
        assert!(!r.timed_out, "{prof}: quá đồng hồ");
        assert_eq!(r.code, Some(0), "{prof}: phải exit 0: {}", head(&r));
        assert!(
            r.out.contains("main trả về 90807"),
            "{prof}: sai giá trị (đòi 90807): {}",
            head(&r)
        );
    }
}

/// Đối tượng > 2^31−1 byte HOẶC > 2^31−1 ô (kể cả kiểu cỡ 0 lồng nhau) ⇒ `build` exit 3 "kiểu quá lớn" (trước: OOM 134 / ICE 2), nhanh, 3 hồ sơ.
#[cfg(unix)]
#[cfg(feature = "llvm")]
#[test]
fn oversize_object_is_exit_3_v4_38() {
    let cases: [(&str, &str); 8] = [
        (
            "bytes_2p31",
            "ƒ main() → u64 ! ∅ {\n  μb ≔ [0u8; 2147483648];\n  b[0] ← 1u8;\n  b[0] as u64\n}\n",
        ),
        (
            "tuple_4g",
            "ƒ main() → u64 ! ∅ {\n  μt ≔ ([0u8; 4294967295], 5u16);\n  t.1 as u64\n}\n",
        ),
        (
            // cỡ 0 nhưng 2^31 ô
            "unit_cells_2p31",
            "ƒ main() → u64 ! ∅ {\n  x ≔ [(); 2147483648];\n  y ≔ x;\n  7u64\n}\n",
        ),
        (
            // cỡ 0 lồng: 2^40 ô
            "unit_nested_2p40",
            "ƒ main() → u64 ! ∅ {\n  x ≔ [[(); 1048576]; 1048576];\n  y ≔ x;\n  7u64\n}\n",
        ),
        (
            // cỡ byte 2^31 nhưng chỉ 2^28 ô: chỉ trần BYTE chặn được (trần ô không)
            "bytes_2p31_u64",
            "ƒ main() → u64 ! ∅ {\n  μc ≔ [0u64; 268435456];\n  c[0] ← 1u64;\n  c[0]\n}\n",
        ),
        (
            // trọng số tràn u64 (2^96 ô, cỡ 0): `checked_mul` của `object_weight`, không phải so sánh trần
            "unit_weight_overflow",
            "ƒ main() → u64 ! ∅ {\n  x ≔ [[[(); 4294967295]; 4294967295]; 4294967295];\n  y ≔ x;\n  7u64\n}\n",
        ),
        (
            // cỡ byte tràn u64 khi nhân độ dài mảng lồng: `checked_mul` của `layout_of`
            "bytes_mul_overflow",
            "ƒ main() → u64 ! ∅ {\n  x ≔ [[[0u8; 4294967295]; 4294967295]; 4294967295];\n  x[0][0][0] as u64\n}\n",
        ),
        (
            // cỡ byte tràn u64 khi CỘNG hai trường: `checked_add` của `struct_layout`
            "bytes_add_overflow",
            "ƒ main() → u64 ! ∅ {\n  t ≔ ([[0u8; 4294967295]; 4294967295], [[0u8; 4294967295]; 4294967295]);\n  7u64\n}\n",
        ),
    ];
    for (name, src) in cases {
        for prof in PROFILES {
            let r = gritc(&format!("big_{name}_{prof}"), src, "build", prof, &[], 60);
            assert!(!r.timed_out, "{name}/{prof}: quá đồng hồ");
            assert_eq!(
                r.code,
                Some(3),
                "{name}/{prof}: phải exit 3 (134 = OOM, 2 = ICE): {}",
                head(&r)
            );
            assert!(
                r.out.contains("kiểu quá lớn"),
                "{name}/{prof}: thiếu 'kiểu quá lớn': {}",
                head(&r)
            );
            assert!(
                r.secs < 5.0,
                "{name}/{prof}: từ chối phải nhanh (< 5 s), thực tế {:.1} s",
                r.secs
            );
        }
    }
    // static khổng lồ: từ chối vì kiểu quá lớn hoặc vì chuyển theo giá trị — chỉ đòi exit 3
    let src = "■ T: [u8; 2147483648] ≔ [0u8; 2147483648];\nƒ main() → u64 ! ∅ { T[0] as u64 }\n";
    let r = gritc("big_static", src, "build", "dev", &[], 60);
    assert!(!r.timed_out, "static: quá đồng hồ");
    assert_eq!(r.code, Some(3), "static 2^31: phải exit 3: {}", head(&r));
}

/// Thông dịch: `[v; n]` quá lớn ⇒ exit 71 (hết giới hạn bộ chạy) hoặc 3, KHÔNG 134/2; biên `n · nút = 2^21` còn chạy được, 2^21 + 1 ⇒ 71.
#[cfg(unix)]
#[test]
fn interpreter_repeat_is_bounded_v4_38() {
    let local = |n: &str| {
        format!("ƒ main() → u64 ! ∅ {{\n  μb ≔ [0u8; {n}];\n  b[0] ← 7u8;\n  b[0] as u64\n}}\n")
    };
    let bombs: [(&str, String); 3] = [
        ("local_2p31m1", local("2147483647")),
        ("local_2p31", local("2147483648")),
        (
            // `□` (hằng) được thông dịch bằng cách chạy thân hằng qua cùng `Repeat`; `■` (static) thì thông dịch KHÔNG chạy được bất kể cỡ
            // (ICE "hằng ngoài phạm vi thông dịch", KNOWN_LIMITATIONS) nên không dùng được làm mẫu ở đây
            "const_3e9",
            "□ T: [u8; 3000000000] ≔ [0u8; 3000000000];\nƒ main() → u64 ! ∅ { T[0] as u64 }\n"
                .to_string(),
        ),
    ];
    for (name, src) in &bombs {
        let r = gritc(
            &format!("interp_{name}"),
            src,
            "run",
            "dev",
            &["--backend=interpreter"],
            60,
        );
        assert!(!r.timed_out, "{name}: quá đồng hồ");
        assert!(
            matches!(r.code, Some(71 | 3)),
            "{name}: thông dịch phải thoát 71 (hết giới hạn) hoặc 3, không 134/2: {:?} {}",
            r.code,
            head(&r)
        );
    }
    let ok = gritc(
        "interp_2p21",
        &local("2097152"),
        "run",
        "dev",
        &["--backend=interpreter"],
        60,
    );
    assert_eq!(
        ok.code,
        Some(0),
        "biên 2^21 nút phải chạy được: {}",
        head(&ok)
    );
    assert!(
        ok.out.contains("main trả về Int(7, U64)"),
        "biên 2^21: {}",
        head(&ok)
    );
    let over = gritc(
        "interp_2p21p1",
        &local("2097153"),
        "run",
        "dev",
        &["--backend=interpreter"],
        60,
    );
    assert_eq!(
        over.code,
        Some(71),
        "2^21 + 1 nút phải exit 71: {}",
        head(&over)
    );
}
