//! Đợt V3 (Gemini, 2026-12-01): lỗi biên dịch SAI IM LẶNG của `gt-codegen-llvm`/`gt-glirgen` — chạy exe thật ở cả 3 hồ sơ.
//! V3-09 `■` làm chỉ số/subslice (trước sửa: SIGSEGV `load ptr null`); V3-10 bí danh `■` bị Drop/Wipe làm hỏng global;
//! V3-11 gán aggregate tự tham chiếu (`p ← (p.1, p.0)`); V3-14a `Option<Secret>::unwrap` để bản sao trên ngăn xếp (D13).
#![cfg(feature = "llvm")]
use std::process::Command;

fn run(name: &str, src: &str, profile: &str, backend: &str) -> (Option<i32>, String) {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let d = std::env::temp_dir().join(format!("gt-v3cg-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("tạo thư mục tạm");
    let f = d.join(format!("{name}.gt"));
    std::fs::write(&f, src).expect("ghi");
    let o = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .env("GRITRT_SECRET_REPORT", "1")
        .args([
            "run",
            &format!("--backend={backend}"),
            &format!("--profile={profile}"),
        ])
        .arg(&f)
        .output()
        .expect("chạy gritc");
    let out = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    let _ = std::fs::remove_dir_all(&d);
    (o.status.code(), out)
}

const PROFILES: [&str; 3] = ["dev", "release", "release-o2"];

/// LLVM trực tiếp (3 hồ sơ) VÀ thông dịch MIR đều phải trả `want`
fn expect_value(name: &str, src: &str, want: &str) {
    expect_value_in(name, src, want, true);
}

/// `interp = false`: thông dịch MIR chưa hỗ trợ `■` (hằng ngoài phạm vi) ⇒ chỉ LLVM
fn expect_value_in(name: &str, src: &str, want: &str, interp: bool) {
    for p in PROFILES {
        let (code, out) = run(name, src, p, "llvm");
        assert!(
            out.contains(&format!("main trả về {want}")),
            "[llvm/{p}] {code:?}\n{out}"
        );
    }
    if interp {
        let (code, out) = run(name, src, "dev", "interpreter");
        assert!(out.contains(want), "[interp] {code:?}\n{out}");
    }
}

#[test]
fn static_as_index_and_subslice_bound_v3_09() {
    expect_value_in(
        "idx",
        "■ IDX: usize ≔ 1usize;\nƒ main() → i64 ! ∅ {\n  a: [i64; 3] ≔ [10i64, 20i64, 30i64];\n  a[IDX]\n}\n",
        "20",
        false,
    );
    expect_value_in(
        "sub",
        "■ IDX: usize ≔ 2usize;\nƒ main() → i64 ! ∅ {\n  a: [i64; 3] ≔ [10i64, 20i64, 30i64];\n  s ≔ &a[0usize..IDX];\n  s[0usize] + s[1usize]\n}\n",
        "30",
        false,
    );
}

#[test]
fn immutable_static_alias_is_not_dropped_or_wiped_v3_10() {
    expect_value_in(
        "drop",
        "▢ Counter { n: i64 }\n⊐ Drop for Counter {\n  ƒ drop(&!self) ! ∅ { self.n ← self.n + 1i64; }\n}\n■ GLOBAL: Counter ≔ Counter { n: 10i64 };\nƒ peek(c: &Counter) → i64 ! ∅ { c.n }\nƒ main() → i64 ! ∅ {\n  a ≔ peek(&GLOBAL);\n  b ≔ peek(&GLOBAL);\n  a * 100i64 + b\n}\n",
        "1010",
        false,
    );
    // Mượn `&KEY` không được sinh thêm lần xoá nào (xoá qua bí danh là xoá chính static). Giá trị bên trong không đọc lại được để so,
    // vì `declassify(self)` move ra khỏi `■` nay là E0407 (FB-STM-1).
    let prog = |a: &str| {
        format!(
            "■ KEY: Secret<u64> ≔ Secret::new(42u64);\nƒ peek(k: &Secret<u64>) → u64 ! ∅ {{ 3u64 }}\nƒ main() → u64 ! ∅ {{\n  a ≔ {a};\n  b ≔ peek(&KEY);\n  a * 100u64 + b\n}}\n"
        )
    };
    for p in PROFILES {
        let (_, twice) = run("wipe", &prog("peek(&KEY)"), p, "llvm");
        let (_, once) = run("wipe", &prog("3u64"), p, "llvm");
        for out in [&twice, &once] {
            assert!(out.contains("main trả về 303"), "[{p}]\n{out}");
        }
        assert_eq!(wipes(&twice), wipes(&once), "[{p}]\n{twice}\n{once}");
    }
    let (code, out) = run(
        "moved",
        "■ KEY: Secret<u64> ≔ Secret::new(42u64);\nƒ main() → u64 ! ∅ { KEY.declassify() }\n",
        "dev",
        "llvm",
    );
    assert!(
        code == Some(1) && out.contains("error[E0407]"),
        "{code:?}\n{out}"
    );
}

/// Số lần xoá `Secret` runtime đã đếm (`GRITRT_SECRET_REPORT`); không có dòng nào nghĩa là 0.
fn wipes(out: &str) -> u64 {
    out.lines()
        .find_map(|l| l.strip_prefix("gritrt_secret_wipes="))
        .and_then(|n| n.split_whitespace().next()?.parse().ok())
        .unwrap_or(0)
}

#[test]
fn self_referential_aggregate_assignment_reads_before_writing_v3_11() {
    expect_value(
        "tuple",
        "ƒ main() → i64 ! ∅ {\n  μ p: (i64, i64) ≔ (10i64, 20i64);\n  p ← (p.1, p.0);\n  p.0 * 100i64 + p.1\n}\n",
        "2010",
    );
    expect_value(
        "array",
        "ƒ main() → u32 ! ∅ {\n  μ a: [u32; 2] ≔ [10u32, 20u32];\n  a ← [a[1usize], a[0usize]];\n  a[0usize] * 100u32 + a[1usize]\n}\n",
        "2010",
    );
}

/// V3-14a: `Option<Secret<u64>>::unwrap` chép Option vào ô tạm `opt.tmp` ⇒ phải xoá ô đó. Số lần xoá (số thật đo `GRITRT_SECRET_REPORT`)
/// (Chỉ ĐẾM; chỉ ra ô cụ thể là việc của oracle cấu trúc `secret_wipe::every_secret_alloca_with_a_store_is_wiped_on_every_path_in_mir_to_llvm_ir`.)
/// của LLVM phải ≥ 4 (3 trước sửa: `l2`, `l5`/`l1`... không có ô tạm).
#[test]
fn option_unwrap_of_secret_wipes_its_stack_temp_v3_14a() {
    let src = "ƒ main() → u32 ! ∅ {\n  o: Option<Secret<u64>> ≔ Some(Secret::new(987654321u64));\n  ⎇ o.is_some() {\n    _s ≔ o.unwrap();\n    1u32\n  } ⇝ { 0u32 }\n}\n";
    for p in PROFILES {
        let (code, out) = run("unwrap", src, p, "llvm");
        assert!(out.contains("main trả về 1"), "[{p}] {code:?}\n{out}");
        let w = wipes(&out);
        assert!(
            w >= 4,
            "[{p}] số lần xoá {w} < 4 (ô opt.tmp không bị xoá)\n{out}"
        );
    }
}

/// IR LLVM (`GRITC_DUMP_IR`) của chương trình `src` ở hồ sơ `profile`.
fn dump_ir(name: &str, src: &str, profile: &str) -> String {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let d = std::env::temp_dir().join(format!("gt-v3ir-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("tạo thư mục tạm");
    let f = d.join(format!("{name}.gt"));
    let ir = d.join(format!("{name}.ll"));
    std::fs::write(&f, src).expect("ghi");
    let o = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .env("GRITC_DUMP_IR", &ir)
        .args(["build", "--backend=llvm", &format!("--profile={profile}")])
        .arg(&f)
        .arg("-o")
        .arg(d.join(format!("{name}.exe")))
        .output()
        .expect("chạy gritc");
    assert!(
        o.status.success(),
        "build lỗi: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    let text = std::fs::read_to_string(&ir).expect("đọc IR");
    let _ = std::fs::remove_dir_all(&d);
    text
}

/// Thân (văn bản) của hàm IR có tên chứa `needle` trong định nghĩa `define`.
fn ir_fn<'a>(ir: &'a str, needle: &str) -> &'a str {
    let start = ir
        .lines()
        .scan(0usize, |off, l| {
            let s = *off;
            *off += l.len() + 1;
            Some((s, l))
        })
        .find(|(_, l)| l.starts_with("define ") && l.contains(needle))
        .map(|(s, _)| s)
        .unwrap_or_else(|| panic!("không có hàm `{needle}` trong IR:\n{ir}"));
    let rest = &ir[start..];
    &rest[..rest.find("\n}\n").map_or(rest.len(), |e| e + 3)]
}

/// V3-14c: Secret MOVE vào lời gọi PHÂN KỲ (`target: None`) — bản sao trên khung của người gọi phải bị xoá TRƯỚC `call`
/// (hàm đó không bao giờ trả về nên cạnh trở về không tồn tại). Hợp đồng B6: xoá tại mọi điểm giá trị Secret hết sống.
#[test]
fn secret_moved_into_a_divergent_call_is_wiped_before_the_call_v3_14c() {
    let spin = "ƒ sink(k: Secret<u32>) → ! ! {div} {\n  { _used ≔ k; };\n  ⟳ { }\n}\nƒ main() → u32 ! {div} {\n  key ≔ Secret::new(12345u32);\n  sink(key)\n}\n";
    let exit = "ƒ sink(k: Secret<u32>) → ! ! {div} {\n  { _used ≔ k; };\n  core::exit(0u32)\n}\nƒ main() → u32 ! {div} {\n  key ≔ Secret::new(12345u32);\n  sink(key)\n}\n";
    for (tag, src) in [("spin", spin), ("exit", exit)] {
        for p in PROFILES {
            let ir = dump_ir(tag, src, p);
            let main = ir_fn(&ir, "__main.");
            let call = main
                .find("__sink.")
                .and_then(|i| main[..i].rfind("call "))
                .unwrap_or_else(|| {
                    panic!("[{tag}/{p}] không thấy lời gọi sink trong main:\n{main}")
                });
            assert!(
                main[..call].contains("@gritrt_secret_wipe("),
                "[{tag}/{p}] main không xoá `key` trước lời gọi phân kỳ:\n{main}"
            );
        }
    }
}

/// V4-04 (Gemini V4; hồi quy FB-V3-14c): lời gọi phân kỳ `h.t.0(h)` — callee (con trỏ hàm) nằm TRONG `h`, và `h` chứa `Secret` bị MOVE vào lời gọi ⇒ bị xoá TRƯỚC `call`.
/// Phải nạp callee vào giá trị SSA TRƯỚC khi xoá chỗ nguồn (trước sửa: `call null` ⇒ SIGSEGV ở cả 3 hồ sơ; thông dịch MIR: ICE "đọc _1 chưa gán / đã chết").
/// Mẫu (check xanh) viết tại chỗ, KHÔNG để ở `tests/pass`: `main` của nó không hạ được qua GLIR (hằng hàm trong `Holder`) nên làm tăng lớp "không hạ được" của `corpus_exe` (ngưỡng chỉ-giảm).
/// `sink` thoát với trạng thái 7.
#[test]
fn divergent_call_loads_callee_before_wiping_secret_aggregate_v4_04() {
    let src = "▢ Holder { t: (ƒ(Holder) → ! ! {div}, Secret<u64>) }\nƒ sink(h: Holder) → ! ! {div} { core::exit(7u32) }\nƒ main() → u32 ! {div} {\n  h ≔ Holder { t: (sink, Secret::new(42u64)) };\n  h.t.0(h)\n}\n";
    for p in PROFILES {
        let (code, out) = run("v4_04", src, p, "llvm");
        assert!(
            out.contains("thoát với trạng thái 7"),
            "[llvm/{p}] {code:?}\n{out}"
        );
    }
    let (code, out) = run("v4_04", src, "dev", "interpreter");
    assert!(
        out.contains("thoát với trạng thái 7"),
        "[interp] {code:?}\n{out}"
    );
    // ORACLE CẤU TRÚC (mở rộng cho V4-04): ở mọi lời gọi GIÁN TIẾP trong `main`, giá trị callee phải được ĐỊNH NGHĨA (nạp) TRƯỚC lệnh `gritrt_secret_wipe`
    // gần nhất đứng trước lời gọi — nếu không, callee đọc từ chỗ đã xoá (`call null`)
    for p in PROFILES {
        let ir = dump_ir("v4_04_ir", src, p);
        let main = ir_fn(&ir, "__main.");
        let lines: Vec<&str> = main.lines().collect();
        let mut seen = 0;
        for (i, l) in lines.iter().enumerate() {
            let Some(rest) = l.trim().split_once("= call ").map(|(_, r)| r) else {
                continue;
            };
            // `call {} %ld5(...)`: đích là giá trị cục bộ (không phải `@hàm`)
            let Some(tgt) = rest
                .split_whitespace()
                .nth(1)
                .filter(|t| t.starts_with('%'))
            else {
                continue;
            };
            let tgt = tgt.split('(').next().unwrap_or("");
            seen += 1;
            let def = lines[..i]
                .iter()
                .position(|d| d.trim().starts_with(&format!("{tgt} = ")))
                .unwrap_or_else(|| panic!("[{p}] không thấy định nghĩa {tgt}:\n{main}"));
            let wipe = lines[..i]
                .iter()
                .rposition(|d| d.contains("@gritrt_secret_wipe("))
                .unwrap_or_else(|| panic!("[{p}] không có xoá trước lời gọi:\n{main}"));
            assert!(
                def < wipe,
                "[{p}] callee {tgt} nạp SAU khi xoá (dòng {def} ≥ {wipe}):\n{main}"
            );
        }
        assert_eq!(seen, 1, "[{p}] số lời gọi gián tiếp trong main:\n{main}");
    }
}

/// V3-14c, đột biến tay "xoá TRƯỚC khi đọc đối số" (sổ `docs/MUT_V3_14C.jsonl`): `Cg::call` phải đọc đối số vào giá trị SSA RỒI mới xoá chỗ nguồn.
/// Nếu đảo thứ tự, `sink` nhận 0 ⇒ thoát với trạng thái 0. Tính tay: `Secret::new(57)` → `sink` → `core::exit(k.declassify())` ⇒ trạng thái 57.
#[test]
fn divergent_call_reads_secret_argument_before_wiping_its_source_v3_14c() {
    let src = "ƒ sink(k: Secret<u32>) → ! ! {div} {\n  core::exit(k.declassify())\n}\nƒ main() → u32 ! {div} {\n  key ≔ Secret::new(57u32);\n  sink(key)\n}\n";
    for p in PROFILES {
        let (_, out) = run("read_then_wipe", src, p, "llvm");
        assert!(
            out.contains("thoát với trạng thái 57"),
            "[llvm/{p}] giá trị truyền vào lời gọi phân kỳ sai (đọc sau khi xoá?)\n{out}"
        );
    }
}
