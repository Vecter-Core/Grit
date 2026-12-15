//! V4-38b (Gemini V4, ADR §23): STACK CLASH. `gritc` đặt mọi `alloca` ở khối đầu ⇒ prologue hạ `rsp` MỘT lần cho cả khung; trên ELF x86-64 khung > trang canh (4 KiB)
//! có thể nhảy QUA trang canh của luồng 256 MiB (`grit-main`/worker của gt-rt) vào ánh xạ kề mà không chạm trang canh ⇒ ghi/đọc im lặng vào bộ nhớ khác.
//! Sửa (§23.2): mọi hàm có thân mang `"probe-stack"="inline-asm"` (một vòng ở `compile`), Guard G10 đòi và cấm tắt/nới; COFF dùng `__chkstk` của ABI.
//! Mỗi nhóm kiểm chứng MỘT lớp bằng chứng, KHÔNG thay nhau: (1) IR mọi `define` mang thuộc tính; (2) MÃ MÁY thật có vòng/chuỗi probe (thuộc tính không bị LLVM-C bỏ qua);
//! (3) hành vi: không hồi quy cho khung hợp lệ, khung 300 MiB bị HĐH dừng, PoC stack clash KHÔNG BAO GIỜ (exit 0 ∧ có byte nạn nhân bị đổi).
//! Phần chạy exe chỉ Unix (`ulimit` qua `sh`): trên Windows không chạy (CHƯA KIỂM ở đó; Windows dùng `__chkstk`, (a)4 của §23.3 đo ở máy Giang).
#![cfg(feature = "llvm")]
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

fn workdir(tag: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("v4_38b")
        .join(tag);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("tạo thư mục");
    d
}

/// Dựng `src` ở `profile`; trả (exe, IR chữ từ `GRITC_DUMP_IR`).
fn build(tag: &str, src: &str, profile: &str) -> (PathBuf, String) {
    let d = workdir(&format!("{tag}_{profile}"));
    let f = d.join("main.gt");
    std::fs::write(&f, src).expect("ghi");
    let ir_path = d.join("main.ll");
    let exe = d.join("prog.exe");
    let o = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .env("GRITC_DUMP_IR", &ir_path)
        .args(["build", "--backend=llvm", &format!("--profile={profile}")])
        .arg(&f)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("chạy gritc");
    assert_eq!(
        o.status.code(),
        Some(0),
        "{tag}/{profile}: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    (exe, std::fs::read_to_string(&ir_path).expect("đọc IR"))
}

/// Chương trình có khung local 1 MiB, một `spawn` (bước đệm `gt.tramp.*`) và hai static (hàm khởi tạo static): phủ MỌI loại hàm có thân do codegen tạo.
const COVER: &str = "■ DONE: Atomic<u32> ≔ Atomic::new(0u32);
■ T: [u8; 16] ≔ [7u8; 16];
ƒ w(n: u32) ! ∅ {
  DONE.fetch_add(n, AtomicOrdering::SeqCst);
}
ƒ main() → u64 ! ∅ {
  μa ≔ [0u8; 1048576];
  a[0usize] ← 5u8;
  a[524288usize] ← 6u8;
  a[1048575usize] ← 7u8;
  spawn(w, 1u32);
  (a[0usize] as u64) + (a[524288usize] as u64) * 10u64 + (a[1048575usize] as u64) * 100u64 + (T[3usize] as u64) * 1000u64
}
";

/// (1) Mọi `define` trong IR (mọi hồ sơ) mang nhóm thuộc tính có `"probe-stack"="inline-asm"`; số hàm có thân = số hàm mang thuộc tính.
#[test]
fn every_defined_function_carries_probe_stack_v4_38b() {
    for profile in ["dev", "release", "release-o2"] {
        let (_, ir) = build("cover", COVER, profile);
        let groups: std::collections::BTreeMap<String, String> = ir
            .lines()
            .filter_map(|l| {
                let rest = l.strip_prefix("attributes #")?;
                let (n, body) = rest.split_once(" = ")?;
                Some((n.to_string(), body.to_string()))
            })
            .collect();
        let (mut defines, mut with_probe) = (0usize, 0usize);
        let mut names = Vec::new();
        for l in ir.lines().filter(|l| l.starts_with("define ")) {
            defines += 1;
            names.push(l.to_string());
            // dòng `define <kiểu trả về> @tên(<tham số>) #N {`: nhóm thuộc tính là từ `#N` CUỐI trước `{` cuối (kiểu trả về có thể chứa `{}`)
            let head = l.trim_end().trim_end_matches('{').trim_end();
            let group = head
                .split_whitespace()
                .next_back()
                .and_then(|w| w.strip_prefix('#'));
            let ok = group
                .and_then(|g| groups.get(g))
                .is_some_and(|b| b.contains("\"probe-stack\"=\"inline-asm\""));
            if ok {
                with_probe += 1;
            }
        }
        assert!(
            defines >= 4,
            "{profile}: chỉ {defines} hàm có thân (cần ≥ 4: main C, gt_entry, instance, bước đệm/static)"
        );
        assert_eq!(
            with_probe,
            defines,
            "{profile}: {} / {defines} hàm có thân mang probe-stack=inline-asm:\n{}",
            with_probe,
            names.join("\n")
        );
        assert!(
            ir.lines()
                .any(|l| l.starts_with("define ") && l.contains("gt.tramp.")),
            "{profile}: thiếu bước đệm gt.tramp.* trong IR ⇒ mẫu không phủ spawn"
        );
    }
}

/// Phân rã mã máy của `exe`: văn bản `llvm-objdump -d`; `None` nếu máy không có công cụ (⇒ CHƯA KIỂM, KHÔNG thay bằng kiểm chữ IR).
#[cfg(unix)]
fn disassemble(exe: &Path) -> Option<String> {
    let o = Command::new("llvm-objdump")
        .args(["-d", "--no-show-raw-insn", "-M", "intel"])
        .arg(exe)
        .output()
        .ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// Thân (các dòng) hàm `sym` trong văn bản phân rã.
#[cfg(unix)]
fn asm_of<'a>(dis: &'a str, sym: &str) -> Vec<&'a str> {
    let head = format!("<{sym}>:");
    let mut it = dis.lines().skip_while(|l| !l.ends_with(&head));
    assert!(it.next().is_some(), "không thấy hàm `{sym}` trong mã máy");
    it.take_while(|l| !l.trim().is_empty()).collect()
}

/// (2) MÃ MÁY thật (chống "thuộc tính bị LLVM-C bỏ qua"): hàm có khung 1 MiB có vòng probe (`sub rsp, 0x1000` lặp + chạm `[rsp]`) trong prologue.
/// Hàm của runtime/std (đã có probe do rustc) KHÔNG được tính: chỉ đọc đúng hàm instance của Grit chứa `alloca [1048576 x i8]`.
// Cần `llvm-objdump` trên PATH; thiếu ⇒ in CHƯA KIỂM và thoát (không thay bằng kiểm chữ IR).
#[cfg(unix)]
#[test]
fn machine_code_has_a_probe_loop_in_the_one_mib_frame_v4_38b() {
    let (exe, ir) = build("cover_asm", COVER, "dev");
    let Some(dis) = disassemble(&exe) else {
        eprintln!("CHƯA KIỂM: không có llvm-objdump trên PATH");
        return;
    };
    // tên hàm chứa alloca 1 MiB (instance của `main` Grit)
    let mut sym = None;
    let mut cur: Option<String> = None;
    for l in ir.lines() {
        if l.starts_with("define ") {
            let at = l.find('@').expect("@");
            let rest = &l[at + 1..];
            let end = rest.find('(').expect("(");
            cur = Some(rest[..end].trim_matches('"').to_string());
        } else if l.contains("alloca [1048576 x i8]") {
            sym = cur.clone();
        }
    }
    let sym = sym.expect("không có hàm với alloca [1048576 x i8]");
    let body = asm_of(&dis, &sym);
    let probes = body
        .iter()
        .filter(|l| l.contains("sub") && l.contains("rsp, 0x1000"))
        .count();
    let touches = body
        .iter()
        .filter(|l| l.contains("[rsp], 0") || l.contains("[rsp],0"))
        .count();
    assert!(
        probes >= 1 && touches >= 1,
        "hàm `{sym}` (khung 1 MiB) không có vòng probe: sub rsp,0x1000 ×{probes}, chạm [rsp] ×{touches}\n{}",
        body.iter().take(40).copied().collect::<Vec<_>>().join("\n")
    );
}

/// `gritc run <tệp>` ở tiến trình con `sh` có `ulimit -s <stack> -v 4194304`; trả (exit, đầu ra).
#[cfg(unix)]
fn run_limited(tag: &str, src: &str, stack: &str) -> (Option<i32>, String) {
    let d = workdir(tag);
    let f = d.join("main.gt");
    std::fs::write(&f, src).expect("ghi");
    let o = Command::new("sh")
        .arg("-c")
        .arg(format!(
            "ulimit -s {stack}; ulimit -v 4194304; exec timeout 120 \"$0\" run \"$1\""
        ))
        .arg(env!("CARGO_BIN_EXE_gritc"))
        .arg(&f)
        .output()
        .expect("chạy sh");
    (
        o.status.code(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ),
    )
}

/// (3a) Không hồi quy: khung 1 MiB ghi/đọc đầu/giữa/cuối chạy đúng (exit 0, 765 + 7000) với `ulimit -s` 8192 và unlimited (bố cục mmap khác nhau);
/// khung 300 MiB > 256 MiB của luồng Grit ⇒ bị HĐH dừng (`gritc run` exit 2), KHÔNG exit 0.
#[cfg(unix)]
#[test]
fn one_mib_frame_runs_and_three_hundred_mib_frame_is_stopped_v4_38b() {
    let local = |n: usize| {
        format!(
            "ƒ main() → u64 ! ∅ {{\n  μa ≔ [0u8; {n}];\n  a[0usize] ← 5u8;\n  a[{h}usize] ← 6u8;\n  a[{l}usize] ← 7u8;\n  (a[0usize] as u64) + (a[{h}usize] as u64) * 10u64 + (a[{l}usize] as u64) * 100u64\n}}\n",
            h = n / 2,
            l = n - 1
        )
    };
    for stack in ["8192", "unlimited"] {
        let (code, out) = run_limited(&format!("l1_{stack}"), &local(1 << 20), stack);
        assert_eq!(code, Some(0), "1 MiB, ulimit -s {stack}: {out}");
        assert!(out.contains("main trả về 765"), "1 MiB, {stack}: {out}");
        let (code, out) = run_limited(&format!("l300_{stack}"), &local(300 << 20), stack);
        assert_eq!(
            code,
            Some(2),
            "300 MiB, ulimit -s {stack}: phải bị HĐH dừng (exit 2), không exit 0: {out}"
        );
        assert!(
            out.contains("bị hệ điều hành dừng"),
            "300 MiB, {stack}: {out}"
        );
    }
}

#[cfg(unix)]
/// PoC stack clash (§23.3(a)3): Vec nạn nhân 64 MiB đầy `7`; `deep(d)` đệ quy, mỗi tầng có `[0u8; 1048576]` trong nhánh KHÔNG đi (khung ~1 MiB, không chạm);
/// ở đáy `leaf` có `[0u8; 65536]` trong nhánh không đi và gọi `count` TRƯỚC nhánh. `d` lấy từ ĐỘ DÀI đối số dòng lệnh. In số byte nạn nhân ≠ 7.
const POC: &str = "ƒ count(s: &[u8]) → u64 ! ∅ {
  μi ≔ 0usize;
  μc ≔ 0u64;
  ⟳ i < s.len() ↓ s.len() - i {
    ⎇ s[i] != 7u8 { c ← c + 1u64; }
    i ← i + 1usize;
  }
  c
}
ƒ leaf(s: &[u8], k: u32) → u64 ! ∅ {
  c ≔ count(s);
  ⎇ k == 54321u32 {
    μb ≔ [0u8; 65536];
    b[0usize] ← 1u8;
    c + (b[65535usize] as u64)
  } ⇝ { c }
}
ƒ deep(d: u32, k: u32, s: &[u8]) → u64 ! ∅ ↓ d {
  ⎇ d == 0u32 { leaf(s, k) } ⇝ {
    r ≔ deep(d - 1u32, k, s);
    ⎇ k == 54321u32 {
      μb ≔ [0u8; 1048576];
      b[0usize] ← 1u8;
      r + (b[1048575usize] as u64)
    } ⇝ { r }
  }
}
ƒ main() ! {io, mem} {
  env ≔ root_env();
  out ≔ root_out();
  ar ≔ Arena::new();
  μv: Vec<u8> ≔ Vec::new(&ar);
  v.reserve(67108864usize);
  μi ≔ 0usize;
  ⟳ i < 67108864usize ↓ 67108864usize - i { v.push(7u8); i ← i + 1usize; }
  d ≔ env.arg(1usize).len() as u32;
  r ≔ deep(d, 0u32, v.as_slice());
  out.write_u64(r);
  out.write_str(\"\\n\");
}
";

/// Chạy `exe` với đối số dài `d` ở `ulimit -s <stack> -v 4194304`; trả (exit, stdout).
#[cfg(unix)]
fn run_poc(exe: &Path, stack: &str, d: usize) -> (Option<i32>, String) {
    let o = Command::new("sh")
        .arg("-c")
        .arg(format!(
            "ulimit -s {stack}; ulimit -v 4194304; exec timeout 60 \"$0\" \"$1\""
        ))
        .arg(exe)
        .arg("a".repeat(d))
        .output()
        .expect("chạy sh");
    (
        o.status.code(),
        String::from_utf8_lossy(&o.stdout).trim().to_string(),
    )
}

/// (3b) PoC quét `d` ∈ 240..=300 × `ulimit -s` ∈ {8192, unlimited} × {dev, release-o2}: KHÔNG BAO GIỜ (exit 0 ∧ số byte nạn nhân đổi > 0).
/// ĐỎ trước sửa (đo 2026-12-08: dev S=8192 d=256 → 171, d=283 → 1302; dev S=unlimited d=265 → 546, d=286 → 1428; release-o2 S=8192 d=284/285; …);
/// sau sửa mọi `d` hoặc chạy sạch (0) hoặc bị HĐH dừng (SIGSEGV ⇒ `timeout` trả 139, hoặc `code()` = None).
#[cfg(unix)]
#[test]
fn stack_clash_poc_never_corrupts_silently_v4_38b() {
    let mut cases: Vec<(PathBuf, &'static str, usize)> = Vec::new();
    for profile in ["dev", "release-o2"] {
        let (exe, _) = build("poc", POC, profile);
        for stack in ["8192", "unlimited"] {
            for d in 240..=300usize {
                cases.push((exe.clone(), stack, d));
            }
        }
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let bad = std::sync::Mutex::new(Vec::<String>::new());
    let tallies = std::sync::Mutex::new((0usize, 0usize));
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let Some((exe, stack, d)) = cases.get(i) else {
                        break;
                    };
                    let (code, out) = run_poc(exe, stack, *d);
                    let mut t = tallies.lock().expect("khoá");
                    match code {
                        Some(0) if out == "0" => t.0 += 1,
                        Some(0) => bad.lock().expect("khoá").push(format!(
                            "{} ulimit -s {stack} d={d}: exit 0 nhưng {out} byte nạn nhân bị đổi (HỎNG IM LẶNG)",
                            exe.display()
                        )),
                        // chết vì SIGSEGV: `timeout` trả 128+11 (hoặc `None` nếu bị tín hiệu trực tiếp) = HĐH dừng tiến trình
                        None | Some(139) => t.1 += 1,
                        Some(c) => bad.lock().expect("khoá").push(format!(
                            "{} ulimit -s {stack} d={d}: exit {c} lạ, out={out:?}",
                            exe.display()
                        )),
                    }
                }
            });
        }
    });
    let (clean, stopped) = *tallies.lock().expect("khoá");
    let bad = bad.into_inner().expect("khoá");
    assert!(
        bad.is_empty(),
        "{} / {} ca hỏng im lặng hoặc lạ (sạch {clean}, bị dừng {stopped}):\n{}",
        bad.len(),
        cases.len(),
        bad.join("\n")
    );
    // đối chứng độ nhạy: quét phải phủ CẢ hai vùng (chạy sạch ở d nhỏ, bị dừng ở d lớn) — nếu không, PoC không còn chạm đáy stack
    assert!(
        clean >= 20 && stopped >= 20,
        "PoC không phủ biên (sạch {clean}, bị dừng {stopped}) — kiểm lại d/cỡ khung"
    );
}
