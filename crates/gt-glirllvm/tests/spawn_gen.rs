//! ADR-P2-13 §5 S13 / §6 — bộ sinh `spawn_gen`: chương trình có K ∈ 1..8 worker (mỗi worker có thể được `spawn` 1–2 lần), đối số worker là struct `{d, m}`, tuple
//! `(d, m)`, số nguyên, `()` hoặc struct có trường `Secret<u64>`; mỗi worker cộng `d` vào `■ C: Atomic<u64>` `m` lần (vòng `⟳ i in 0..m`), tuỳ chọn cộng vào
//! `■ M: Mutex<u64, Lo>` qua `with` (luồng tạo KHÔNG giữ `M` khi spawn). `main` spawn hết rồi quay `div` tới khi `C.load ≥ Σ d·m` rồi trả `C·1000003 + M`.
//! Mỗi seed so: exe trực tiếp (MIR→LLVM) ≡ exe qua GLIR (GLIR→LLVM, bước đệm `gt.tramp.k`, luồng HĐH thật) ≡ thông dịch GLIR (worker háo hức, mô hình D5′),
//! mỗi exe chạy R = 3 lần và phải ỔN ĐỊNH; kết quả đúng số TÍNH TAY (tổng d·m). Thông dịch MIR KHÔNG so được (`■` ngoài phạm vi thông dịch MIR) — đếm công khai.
//! Bộ sinh bảo đảm dừng ⇒ hết nhiên liệu/quá hạn/`Unmodeled` là THẤT BẠI, không loại. KHÔNG có abort/exit trong worker (thứ tự xen kẽ không so được — ADR §11).
//! `GT_SPAWN_GEN_DUMP=<thư mục>`: ghi `.ll` (GLIR→LLVM, hồ sơ dev) của từng seed cho `tools/tsan_glir.sh`. `GT_SPAWN_GEN_SEEDS=N` (mặc định 120).
mod support;
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;
use support::{Built, build_both, glir_interp, same};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// dạng đối số của worker
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Arg {
    Struct,
    Tuple,
    Int,
    Unit,
    SecretStruct,
}

struct Prog {
    src: String,
    /// kết quả `main` tính TAY từ tham số bộ sinh
    want: u64,
    workers: usize,
    spawns: usize,
    args: Vec<Arg>,
    uses_m: bool,
}

fn make(seed: u64) -> Prog {
    let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    for _ in 0..4 {
        r.next();
    }
    let k = 1 + r.below(8) as usize;
    let any_m = r.below(2) == 0;
    let mut defs = String::new();
    let mut calls = String::new();
    let (mut total_c, mut total_m) = (0u64, 0u64);
    let mut args = Vec::new();
    let mut spawns = 0usize;
    let mut uses_m = false;
    for i in 0..k {
        let arg = match r.below(5) {
            0 => Arg::Struct,
            1 => Arg::Tuple,
            2 => Arg::Int,
            3 => Arg::Unit,
            _ => Arg::SecretStruct,
        };
        args.push(arg);
        let with_m = any_m && r.below(2) == 0;
        uses_m |= with_m;
        let eff = if with_m { "{lock(Lo)}" } else { "∅" };
        let add_m = |d: &str| {
            if with_m {
                format!(" M.with(addm, {d});")
            } else {
                String::new()
            }
        };
        // mỗi worker: số lần cộng `m` ∈ 1..=5 (Unit/Int: cố định 1), `d` ∈ 1..=20
        let (d, m): (u64, u64) = match arg {
            Arg::Int => (1 + r.below(20), 1),
            Arg::Unit => (1 + r.below(20), 1),
            _ => (1 + r.below(20), 1 + r.below(5)),
        };
        match arg {
            Arg::Struct => defs.push_str(&format!(
                "▢ A{i} {{ d: u64, m: u32 }}\nƒ w{i}(a: A{i}) ! {eff} {{\n  ⟳ i in 0..a.m {{ C.fetch_add(a.d, AtomicOrdering::SeqCst);{} }}\n}}\n",
                add_m("a.d")
            )),
            Arg::SecretStruct => defs.push_str(&format!(
                "▢ A{i} {{ s: Secret<u64>, d: u64, m: u32 }}\nƒ w{i}(a: A{i}) ! {eff} {{\n  ⟳ i in 0..a.m {{ C.fetch_add(a.d, AtomicOrdering::SeqCst);{} }}\n}}\n",
                add_m("a.d")
            )),
            Arg::Tuple => defs.push_str(&format!(
                "ƒ w{i}(a: (u64, u32)) ! {eff} {{\n  ⟳ i in 0..a.1 {{ C.fetch_add(a.0, AtomicOrdering::SeqCst);{} }}\n}}\n",
                add_m("a.0")
            )),
            Arg::Int => defs.push_str(&format!(
                "ƒ w{i}(n: u64) ! {eff} {{ C.fetch_add(n, AtomicOrdering::SeqCst);{} }}\n",
                add_m("n")
            )),
            Arg::Unit => defs.push_str(&format!(
                "ƒ w{i}(u: ()) ! {eff} {{ C.fetch_add({d}u64, AtomicOrdering::SeqCst);{} }}\n",
                add_m(&format!("{d}u64"))
            )),
        }
        // 1–2 lần spawn cùng worker (cùng instance ⇒ cùng bước đệm), mỗi lần có thể đổi d/m
        let times = 1 + r.below(2);
        for t in 0..times {
            let (d, m) = if t == 0 {
                (d, m)
            } else if matches!(arg, Arg::Int | Arg::Unit) {
                (d, 1)
            } else {
                (1 + r.below(20), 1 + r.below(5))
            };
            let lit = match arg {
                Arg::Struct => format!("A{i} {{ d: {d}u64, m: {m}u32 }}"),
                Arg::SecretStruct => format!(
                    "A{i} {{ s: Secret::new({}u64), d: {d}u64, m: {m}u32 }}",
                    r.below(1000)
                ),
                Arg::Tuple => format!("({d}u64, {m}u32)"),
                Arg::Int => format!("{d}u64"),
                Arg::Unit => "()".to_string(),
            };
            calls.push_str(&format!("  spawn(w{i}, {lit});\n"));
            spawns += 1;
            total_c += d * m;
            if with_m {
                total_m += d * m;
            }
        }
    }
    let eff = if uses_m { "{div, lock(Lo)}" } else { "{div}" };
    let mut src = String::from("// expect: pass\n#level(\"1\")\n▢ Lo { }\n");
    src.push_str("■ C: Atomic<u64> ≔ Atomic::new(0u64);\n");
    if uses_m {
        src.push_str("■ M: Mutex<u64, Lo> ≔ Mutex::new(0u64);\nƒ addm(v: &!u64, n: u64) → u64 ! ∅ { *v ← *v +% n; *v }\nƒ rdm(v: &!u64, n: u64) → u64 ! ∅ { *v }\n");
    }
    src.push_str(&defs);
    src.push_str(&format!("ƒ main() → u64 ! {eff} {{\n"));
    src.push_str(&calls);
    src.push_str(&format!(
        "  ⟳ {{\n    ⎇ C.load(AtomicOrdering::SeqCst) ≥ {total_c}u64 {{ ⊠; }}\n  }}\n"
    ));
    if uses_m {
        // `M` cũng phải đủ: worker cộng C rồi M — chờ thêm tới khi M đủ (đọc qua `with`, ngắn, không `div` trong vùng giữ khoá)
        src.push_str(&format!(
            "  ⟳ {{\n    v ≔ M.with(rdm, 0u64);\n    ⎇ v ≥ {total_m}u64 {{ ⊠; }}\n  }}\n  w ≔ M.with(rdm, 0u64);\n  C.load(AtomicOrdering::SeqCst) *% 1000003u64 +% w\n}}\n"
        ));
    } else {
        src.push_str("  C.load(AtomicOrdering::SeqCst) *% 1000003u64\n}\n");
    }
    Prog {
        src,
        want: total_c.wrapping_mul(1_000_003).wrapping_add(total_m),
        workers: k,
        spawns,
        args,
        uses_m,
    }
}

#[test]
fn spawn_programs_agree_on_three_paths_and_are_stable() {
    let seeds: u64 = std::env::var("GT_SPAWN_GEN_SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(120);
    let dump = std::env::var("GT_SPAWN_GEN_DUMP").ok();
    let dir = std::env::temp_dir().join(format!("gt-spawn-gen-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("thư mục");
    if let Some(d) = &dump {
        std::fs::create_dir_all(d).expect("thư mục dump");
    }
    const R: usize = 3;
    let (mut compared, mut spawns_total, mut workers_total, mut with_m) = (0usize, 0, 0, 0);
    let mut by_arg = [0usize; 5];
    let mut tramps_total = 0usize;
    let mut bad: Vec<String> = Vec::new();
    for seed in 1..=seeds {
        let p = make(seed);
        let res = match check(
            &[SourceInput {
                name: "main.gt".into(),
                text: p.src.clone(),
            }],
            &Options::default(),
        ) {
            Ok(r) => r,
            Err(e) => {
                bad.push(format!("seed {seed}: check lỗi {e:?}\n{}", p.src));
                continue;
            }
        };
        let Some(art) = res.open_gate() else {
            bad.push(format!("seed {seed}: cổng đóng\n{}", p.src));
            continue;
        };
        let stem = format!("s{seed}");
        let b = match build_both(&res, art, &dir, &stem) {
            Built::Ok(b) => b,
            Built::Skip(w) => {
                bad.push(format!("seed {seed}: không so được ({w})\n{}", p.src));
                continue;
            }
            Built::Bad(e) => {
                bad.push(format!("seed {seed}: lỗi đường GLIR: {e}\n{}", p.src));
                continue;
            }
        };
        let v = gt_glir::verify(&b.glir);
        if !v.is_empty() || !b.guard.is_empty() {
            bad.push(format!(
                "seed {seed}: verifier {v:?} / Guard {:?}\n{}",
                b.guard, p.src
            ));
            continue;
        }
        if let Some(d) = &dump {
            std::fs::write(
                std::path::Path::new(d).join(format!("{stem}.g.ll")),
                &b.glir_ir,
            )
            .expect("ghi .ll");
        }
        // thông dịch GLIR (worker háo hức): PHẢI ra giá trị tính tay; hết nhiên liệu/`Unmodeled`/`Ub` là thất bại
        let interp = match glir_interp(&b, Some(false)) {
            Some(i) => i,
            None => {
                bad.push(format!(
                    "seed {seed}: thông dịch GLIR hết nhiên liệu\n{}",
                    p.src
                ));
                continue;
            }
        };
        let want = p.want.to_string();
        if interp.end != RunEnd::Normal || interp.value.as_deref() != Some(want.as_str()) {
            bad.push(format!(
                "seed {seed}: thông dịch GLIR {interp:?}, tính tay {want}\n{}",
                p.src
            ));
            continue;
        }
        // mỗi exe chạy R lần (sao chép exe vì `support::run` xoá sau khi chạy); mọi lần phải = số tính tay
        let mut ok = true;
        for which in ["d", "g"] {
            let src_exe = dir.join(format!("{stem}.{which}.exe"));
            for run in 0..R {
                let st = format!("{stem}r{run}");
                std::fs::copy(&src_exe, dir.join(format!("{st}.{which}.exe"))).expect("sao chép");
                let r = support::run(&dir, &st, which);
                if r.end != RunEnd::Normal || r.value.as_deref() != Some(want.as_str()) {
                    bad.push(format!(
                        "seed {seed}: exe `{which}` lần {run}: {r:?}, tính tay {want}\n{}",
                        p.src
                    ));
                    ok = false;
                    break;
                }
                if !same(&r, &interp) {
                    bad.push(format!(
                        "seed {seed}: exe `{which}` {r:?} ≠ thông dịch {interp:?}\n{}",
                        p.src
                    ));
                    ok = false;
                    break;
                }
            }
            let _ = std::fs::remove_file(&src_exe);
            if !ok {
                break;
            }
        }
        if !ok {
            continue;
        }
        compared += 1;
        spawns_total += p.spawns;
        workers_total += p.workers;
        with_m += usize::from(p.uses_m);
        tramps_total += b
            .glir
            .funcs
            .iter()
            .filter(|f| gt_glir::is_tramp_name(&f.name))
            .count();
        for a in &p.args {
            by_arg[*a as usize] += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    println!(
        "spawn_gen: {compared}/{seeds} seed so được (3 đường, R={R}); worker {workers_total}; lần spawn {spawns_total}; bước đệm GLIR {tramps_total}; seed dùng Mutex {with_m}; theo đối số [Struct,Tuple,Int,Unit,SecretStruct] {by_arg:?}; thông dịch MIR không so được (■): {compared}"
    );
    assert!(
        bad.is_empty(),
        "{} lệch/lỗi:\n{}",
        bad.len(),
        bad.join("\n----\n")
    );
    assert!(
        compared as u64 >= seeds.min(100),
        "so được quá ít: {compared}"
    );
    if seeds >= 100 {
        assert!(
            with_m >= 20 && by_arg.iter().all(|c| *c >= 20),
            "bộ sinh thiếu đa dạng"
        );
    }
}

/// Đối chứng dương cho `tools/tsan_glir.sh`: hai worker cộng KHÔNG nguyên tử (`*v ← *v +% n`) vào `■ Mutex` qua `with` 400 lần mỗi worker. Có khoá ⇒ 800 ở mọi lịch
/// (đo ở đây: exe ≡ thông dịch GLIR = 800 tính tay); bỏ khoá (`tsan_inject.py --drop-locks`) là đua thật mà TSan PHẢI báo. `GT_SPAWN_GEN_DUMP` ⇒ ghi `ctl_mutex.g.ll`.
#[test]
fn the_tsan_control_program_counts_800_under_the_lock() {
    let src = "\
// expect: pass
#level(\"1\")
▢ Lo { }
■ M: Mutex<u64, Lo> ≔ Mutex::new(0u64);
■ DONE: Atomic<u64> ≔ Atomic::new(0u64);
ƒ addm(v: &!u64, n: u64) → u64 ! ∅ { *v ← *v +% n; *v }
ƒ rdm(v: &!u64, n: u64) → u64 ! ∅ { *v }
ƒ w(n: u64) ! {lock(Lo)} {
  ⟳ i in 0..400u32 { M.with(addm, n); }
  DONE.fetch_add(1u64, AtomicOrdering::SeqCst);
}
ƒ main() → u64 ! {div, lock(Lo)} {
  spawn(w, 1u64);
  spawn(w, 1u64);
  ⟳ {
    ⎇ DONE.load(AtomicOrdering::SeqCst) ≥ 2u64 { ⊠; }
  }
  M.with(rdm, 0u64)
}
";
    let dir = std::env::temp_dir().join(format!("gt-spawn-ctl-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("thư mục");
    let res = check(
        &[SourceInput {
            name: "main.gt".into(),
            text: src.into(),
        }],
        &Options::default(),
    )
    .expect("check");
    let art = res.open_gate().expect("cổng");
    let Built::Ok(b) = build_both(&res, art, &dir, "ctl") else {
        panic!("đối chứng phải dựng được hai đường");
    };
    assert!(b.guard.is_empty(), "{:?}", b.guard);
    let i = glir_interp(&b, Some(false)).expect("nhiên liệu");
    assert_eq!(i.value.as_deref(), Some("800"), "{i:?}");
    for which in ["d", "g"] {
        let r = support::run(&dir, "ctl", which);
        assert_eq!(r.end, RunEnd::Normal, "{which}: {r:?}");
        assert_eq!(r.value.as_deref(), Some("800"), "{which}: {r:?}");
        // `support::run` xoá exe sau khi chạy: dựng lại cho lần sau không cần (mỗi đường chạy một lần ở đây)
    }
    if let Ok(d) = std::env::var("GT_SPAWN_GEN_DUMP") {
        std::fs::create_dir_all(&d).expect("thư mục dump");
        std::fs::write(std::path::Path::new(&d).join("ctl_mutex.g.ll"), &b.glir_ir)
            .expect("ghi .ll");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
