//! ADR-P2-13 S12 (`spawn` qua GLIR; thiết kế §4.2, chỉ thị Opus §11 điểm 1): `$prelude::spawn(f, a)` với `f` hằng hàm hạ thành
//! `gritrt_alloc` → `store a` → `gritrt_spawn(fn @gt.tramp.k, hộp)`; MỘT bước đệm `gt.tramp.<k>` mỗi instance của `f`, `k` dày từ 0 theo thứ tự gặp
//! đầu tiên. Thân bước đệm ĐÚNG hình: `load A` (bỏ nếu A là đơn vị) → `gritrt_secret_wipe(hộp, cỡ A)` CHỈ khi `secret_used ∧ A chứa Secret`
//! (vị từ FB-C41 của `trampoline` codegen) → `call @I(a)` → `ret void`, không lệnh nào khác.
use gt_driver::{Options, check};
use gt_glir::{Inst, Opd, Term, Ty as G};
use gt_resolve::SourceInput;
use std::collections::BTreeMap;

fn pass_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/pass")
}

fn glir_input_mir(art: &gt_driver::Artifacts) -> gt_mir::MirOutput {
    gt_mir::MirOutput {
        report: art.mir.report.clone(),
        bodies: art.obl.bodies.clone(),
        keys: art.mir.keys.clone(),
    }
}

fn read(name: &str) -> String {
    std::fs::read_to_string(pass_dir().join(name)).expect("đọc mẫu")
}

/// (khoá thân MIR của callee) của từng bước đệm, theo tên bước đệm — lấy từ CHÍNH thân bước đệm (lệnh `call` cuối)
fn tramp_targets(
    lo: &gt_glirgen::Lowered,
    mir: &gt_mir::MirOutput,
) -> BTreeMap<String, (String, Vec<Inst>)> {
    let mut out = BTreeMap::new();
    for f in lo
        .module
        .funcs
        .iter()
        .filter(|f| gt_glir::is_tramp_name(&f.name))
    {
        let insts: Vec<Inst> = f.blocks.iter().flat_map(|b| b.insts.clone()).collect();
        let Some(Inst::Call { callee, .. }) = insts.last() else {
            panic!(
                "bước đệm `{}` không kết thúc bằng `call`: {insts:?}",
                f.name
            )
        };
        let key = lo
            .funcs
            .get(callee)
            .and_then(|i| mir.bodies.iter().find(|b| b.node == i.node))
            .map(|b| b.key.clone())
            .unwrap_or_else(|| panic!("callee `{callee}` của bước đệm không phải instance"));
        out.insert(f.name.clone(), (key, insts));
    }
    out
}

/// Hình bước đệm §4.2 + hình chỗ gọi `gritrt_spawn`; trả `(số bước đệm, tập khoá callee CÓ xoá Secret)`.
fn assert_shapes(
    tag: &str,
    lo: &gt_glirgen::Lowered,
    mir: &gt_mir::MirOutput,
) -> (usize, Vec<String>) {
    let m = &lo.module;
    assert!(
        gt_glir::verify(m).is_empty(),
        "[{tag}] verifier: {:?}",
        gt_glir::verify(m)
    );
    let targets = tramp_targets(lo, mir);
    // tên dày từ 0
    let want: Vec<String> = (0..targets.len())
        .map(|k| format!("gt.tramp.{k}"))
        .collect();
    let have: Vec<String> = targets.keys().cloned().collect();
    let mut sorted = have.clone();
    sorted.sort_by_key(|n| n.rsplit('.').next().and_then(|d| d.parse::<usize>().ok()));
    assert_eq!(sorted, want, "[{tag}] tên bước đệm không dày từ 0");
    let mut wiped = Vec::new();
    let mut sizes: BTreeMap<String, u64> = BTreeMap::new();
    for f in m.funcs.iter().filter(|f| gt_glir::is_tramp_name(&f.name)) {
        assert_eq!(f.params.len(), 1, "[{tag}] {}: tham số", f.name);
        assert_eq!(f.params[0].1, G::Ptr, "[{tag}] {}", f.name);
        assert_eq!(f.ret, G::Void, "[{tag}] {}", f.name);
        assert!(f.slots.is_empty(), "[{tag}] {}: có slot", f.name);
        assert_eq!(f.blocks.len(), 1, "[{tag}] {}: nhiều khối", f.name);
        let b = &f.blocks[0];
        assert!(
            matches!(b.term, Term::Ret(None)),
            "[{tag}] {}: {:?}",
            f.name,
            b.term
        );
        let blk = Opd::Val(f.params[0].0.clone());
        let (key, insts) = &targets[&f.name];
        let Some(Inst::Call {
            d: None,
            ret: G::Void,
            callee,
            args,
        }) = insts.last()
        else {
            panic!("[{tag}] {}: call cuối", f.name)
        };
        let target = m
            .funcs
            .iter()
            .find(|g| g.name == *callee)
            .expect("callee trong module");
        assert_eq!(
            target.ret,
            G::Void,
            "[{tag}] {}: callee trả giá trị",
            f.name
        );
        match target.params.as_slice() {
            // A là đơn vị: chỉ `call @I()`; không hộp để nạp, không thể chứa Secret
            [] => {
                assert_eq!(insts.len(), 1, "[{tag}] {}: {insts:?}", f.name);
                assert!(args.is_empty(), "[{tag}] {}", f.name);
                sizes.insert(f.name.clone(), 0);
            }
            [(_, ta)] => {
                let Inst::Load { d, ty, ptr } = &insts[0] else {
                    panic!(
                        "[{tag}] {}: lệnh đầu không phải `load A`: {insts:?}",
                        f.name
                    )
                };
                assert_eq!(ty, ta, "[{tag}] {}: load sai kiểu", f.name);
                assert_eq!(ptr, &blk, "[{tag}] {}: load không từ hộp", f.name);
                assert_eq!(args, &vec![Opd::Val(d.clone())], "[{tag}] {}", f.name);
                let size = gt_glir::layout::layout(ta).size;
                sizes.insert(f.name.clone(), size);
                match insts.len() {
                    2 => {}
                    3 => {
                        let Inst::Call {
                            d: None,
                            ret: G::Void,
                            callee: w,
                            args: wa,
                        } = &insts[1]
                        else {
                            panic!("[{tag}] {}: lệnh giữa: {insts:?}", f.name)
                        };
                        assert_eq!(w, "gritrt_secret_wipe", "[{tag}] {}", f.name);
                        assert_eq!(
                            wa,
                            &vec![blk.clone(), Opd::Int(G::I64, i128::from(size))],
                            "[{tag}] {}: xoá sai vùng",
                            f.name
                        );
                        wiped.push(key.clone());
                    }
                    n => panic!("[{tag}] {}: {n} lệnh: {insts:?}", f.name),
                }
            }
            p => panic!("[{tag}] {}: callee {} tham số", f.name, p.len()),
        }
    }
    // chỗ gọi: alloc(cỡ A) → [store A] → spawn(fn @tramp, hộp); tramp thứ tự gặp đầu tiên 0, 1, 2…
    let mut next = 0usize;
    for f in &m.funcs {
        for b in &f.blocks {
            for (i, ins) in b.insts.iter().enumerate() {
                let Inst::Call { callee, args, .. } = ins else {
                    continue;
                };
                if callee != "gritrt_spawn" {
                    continue;
                }
                let [Opd::Func(t), Opd::Val(bx)] = args.as_slice() else {
                    panic!("[{tag}] {}: gritrt_spawn sai đối số: {args:?}", f.name)
                };
                let k: usize = t
                    .strip_prefix("gt.tramp.")
                    .expect("tên")
                    .parse()
                    .expect("số");
                assert!(k <= next, "[{tag}] bước đệm {t} xuất hiện trước {next}");
                if k == next {
                    next += 1;
                }
                let size = sizes[t];
                let alloc = b.insts[..i].iter().rev().find_map(|x| match x {
                    Inst::Call {
                        d: Some(d),
                        callee,
                        args,
                        ..
                    } if d == bx && callee == "gritrt_alloc" => Some(args.clone()),
                    _ => None,
                });
                assert_eq!(
                    alloc,
                    Some(vec![Opd::Int(G::I64, i128::from(size))]),
                    "[{tag}] {}: hộp phải cấp bằng gritrt_alloc(cỡ A = {size})",
                    f.name
                );
                if size > 0 {
                    assert!(
                        b.insts[..i].iter().any(|x| matches!(x,
                            Inst::Store { ptr: Opd::Val(p), .. } if p == bx)),
                        "[{tag}] {}: thiếu `store a` vào hộp",
                        f.name
                    );
                }
            }
        }
    }
    assert_eq!(next, targets.len(), "[{tag}] bước đệm không được dùng");
    (targets.len(), wiped)
}

/// (tên tệp, số bước đệm tính TAY = số instance worker khác nhau được `spawn`, khoá callee có xoá Secret)
const SAMPLES: &[(&str, usize, &[&str])] = &[
    ("E0501_ok_spawn_cell_by_value.gt", 1, &[]),
    ("E0501_ok_spawn_enum_array.gt", 2, &[]),
    ("E0501_ok_spawn_int.gt", 1, &[]),
    // `run<T>` generic không có instance ⇒ không có chỗ gọi nào để hạ
    ("E0501_ok_spawn_send_bound.gt", 0, &[]),
    ("E0501_ok_spawn_struct.gt", 1, &[]),
    // hai chỗ `spawn(worker, …)` cùng instance ⇒ MỘT bước đệm
    ("E0501_ok_static_atomic.gt", 1, &[]),
    ("E0501_ok_static_mutex.gt", 1, &[]),
    ("E0502_ok_spawn_worker.gt", 1, &[]),
    ("E0801_ok_spawn_effect_is_worker_effect.gt", 2, &[]),
    ("glir_spawn_secret.gt", 1, &["main::w"]),
    ("glir_spawn_counter.gt", 1, &[]),
    ("glir_spawn_mutex.gt", 1, &[]),
];

fn lower_src<T>(
    src: &str,
    f: impl FnOnce(&gt_driver::Artifacts, &gt_mir::MirOutput, &gt_glirgen::Lowered) -> T,
) -> T {
    let res = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &Options::default(),
    )
    .expect("check");
    let art = res.open_gate().expect("cổng");
    let mir = glir_input_mir(art);
    let lo = gt_glirgen::lower_module(&art.types, &mir);
    f(art, &mir, &lo)
}

/// 9 tệp `tests/pass` có `spawn` + 3 mẫu S12 PHẢI hạ được; thông dịch GLIR (worker háo hức, mô hình D5′) KHÔNG `Ub`/`Unmodeled`/hết nhiên liệu trên
/// MỌI hàm không tham số; hình bước đệm đúng §4.2; `main` của mẫu bộ đếm/khoá trả đúng số tính tay (7, 11).
#[test]
fn spawn_samples_lower_with_trampolines_of_the_s12_shape_and_run_without_ub() {
    for (file, n_tramps, wiped) in SAMPLES {
        lower_src(&read(file), |_art, mir, lo| {
            assert!(
                !lo.bad.iter().any(|(_, _, u)| u.0.contains("spawn"))
                    && !lo.root_cause.values().any(|r| r.contains("::spawn")),
                "[{file}] spawn không hạ được: {:?} / {:?}",
                lo.bad,
                lo.root_cause
            );
            let (n, w) = assert_shapes(file, lo, mir);
            assert_eq!(n, *n_tramps, "[{file}] số bước đệm");
            assert_eq!(
                &w.iter().map(String::as_str).collect::<Vec<_>>(),
                wiped,
                "[{file}] xoá Secret"
            );
            for f in lo.module.funcs.iter().filter(|f| {
                f.params.is_empty()
                        && !gt_glir::is_tramp_name(&f.name)
                        // hàm khởi tạo `■` chạy trong `run_module`, không phải điểm vào
                        && !lo.module.statics.iter().any(|st| st.init == f.name)
            }) {
                let r = gt_glir::interp::run_module(&lo.module, &f.name, &[], 2_000_000);
                let want = match (file, f.name.as_str()) {
                    (&"glir_spawn_counter.gt", "main::main") => Some(7),
                    (&"glir_spawn_mutex.gt", "main::main") => Some(11),
                    _ => None,
                };
                match (&r, want) {
                    (gt_glir::interp::Outcome::Value(v), Some(x)) => {
                        assert_eq!(*v, Some(x), "[{file}] {}", f.name);
                    }
                    (gt_glir::interp::Outcome::Value(_), None) => {}
                    _ => panic!("[{file}] {}: {r:?}", f.name),
                }
            }
        });
    }
}

/// Hai instance KHÁC NHAU của một hàm generic ⇒ hai bước đệm; hai chỗ `spawn` cùng instance ⇒ một; đối số đơn vị ⇒ không hộp để nạp; khoá Secret chỉ
/// ở bước đệm có A chứa Secret (chương trình có Secret ở nơi khác vẫn không xoá thừa ở bước đệm không-Secret).
#[test]
fn trampolines_are_per_instance_and_wipe_only_when_the_argument_holds_a_secret() {
    let src = "\
▢ W { s: Secret<u64>, d: u64 }
ƒ gen<T: Send>(x: T) ! ∅ { }
ƒ wu(u: ()) ! ∅ { }
ƒ ws(x: W) ! ∅ { }
ƒ wp(x: u64) ! ∅ { }
ƒ main() ! ∅ {
  spawn(gen, 1u32);
  spawn(gen, 2u32);
  spawn(gen, 3u64);
  spawn(wu, ());
  spawn(wp, 4u64);
  spawn(ws, W { s: Secret::new(1u64), d: 2u64 });
}
";
    lower_src(src, |_art, mir, lo| {
        let (n, w) = assert_shapes("per_instance", lo, mir);
        assert_eq!(n, 5, "gen<u32>, gen<u64>, wu, wp, ws");
        assert_eq!(w, vec!["main::ws".to_string()]);
    });
}

/// Số lần xoá Secret của GLIR = của thông dịch MIR (`secret_arg`), trên mẫu có Secret trong đối số `spawn` và trên chương trình có Secret NƠI KHÁC
/// nhưng đối số `spawn` không chứa Secret (không xoá thừa).
#[test]
fn spawn_secret_wipe_count_in_glir_equals_the_mir_interpreter() {
    use gt_mir::interp::Interp;
    let mixed = "\
ƒ use_secret(k: Secret<u64>) → u64 ! ∅ { k.declassify() }
ƒ wp(x: u64) ! ∅ { }
ƒ main() ! ∅ {
  v ≔ use_secret(Secret::new(9u64));
  spawn(wp, v);
}
";
    for (tag, src) in [
        ("glir_spawn_secret", read("glir_spawn_secret.gt")),
        ("mixed", mixed.to_string()),
    ] {
        lower_src(&src, |art, mir, lo| {
            assert_shapes(tag, lo, mir);
            let main_node = art
                .obl
                .bodies
                .iter()
                .find(|b| b.key == "main::main")
                .expect("main")
                .node;
            let gmain = lo
                .module
                .funcs
                .iter()
                .find(|g| lo.funcs.get(&g.name).is_some_and(|i| i.node == main_node))
                .map(|g| g.name.clone())
                .unwrap_or_else(|| panic!("[{tag}] main phải hạ được: {:?}", lo.bad));
            let (g, _, gstats) =
                gt_glir::interp::run_module_stats(&lo.module, &gmain, &[], 200_000);
            let mut mi = Interp::new(mir, 200_000).with_types(&art.types);
            let m = mi.call_instance("main::main", Vec::new(), Vec::new());
            assert_eq!(format!("{g:?}"), "Value(None)", "[{tag}] GLIR");
            assert_eq!(format!("{m:?}"), "Value(Unit)", "[{tag}] MIR");
            assert_eq!(
                gstats.secret_wipes,
                mi.secret_wipes(),
                "[{tag}] số xoá GLIR ≠ MIR"
            );
            if tag == "glir_spawn_secret" {
                assert!(
                    mi.secret_wipes() >= 1,
                    "[{tag}] MIR phải có ≥ 1 xoá (bước đệm)"
                );
            }
        });
    }
}

/// ADR-P2-13 §11 (cạnh G0112-spawn): đếm mẫu `tests/pass` mà một hàm khởi tạo `■` chạm (bắc cầu) tới `gritrt_spawn`. Kỳ vọng 0 (Opus); in số đo.
#[test]
fn count_corpus_samples_that_spawn_from_a_static_initializer() {
    let mut files: Vec<_> = std::fs::read_dir(pass_dir())
        .expect("dir")
        .map(|e| e.expect("e").path())
        .filter(|p| p.extension().is_some_and(|x| x == "gt"))
        .filter(|p| std::fs::read_to_string(p).is_ok_and(|s| s.contains("spawn(")))
        .collect();
    files.sort();
    let (mut with_spawn, mut in_static) = (0usize, Vec::new());
    for p in &files {
        let src = std::fs::read_to_string(p).expect("đọc");
        lower_src(&src, |_art, _mir, lo| {
            let m = &lo.module;
            let calls = |name: &str| -> Vec<String> {
                m.funcs
                    .iter()
                    .find(|f| f.name == name)
                    .map(|f| {
                        f.blocks
                            .iter()
                            .flat_map(|b| &b.insts)
                            .filter_map(|i| match i {
                                Inst::Call { callee, .. } => Some(callee.clone()),
                                _ => None,
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            };
            if m.funcs.iter().any(|f| {
                f.blocks
                    .iter()
                    .flat_map(|b| &b.insts)
                    .any(|i| matches!(i, Inst::Call { callee, .. } if callee == "gritrt_spawn"))
            }) {
                with_spawn += 1;
            }
            for s in &m.statics {
                let mut seen = std::collections::BTreeSet::new();
                let mut stack = vec![s.init.clone()];
                let mut hit = false;
                while let Some(n) = stack.pop() {
                    if !seen.insert(n.clone()) {
                        continue;
                    }
                    for c in calls(&n) {
                        hit |= c == "gritrt_spawn";
                        stack.push(c);
                    }
                }
                if hit {
                    in_static.push(format!("{}: {}", p.display(), s.name));
                }
            }
        });
    }
    eprintln!(
        "GLIR_SPAWN_CORPUS tệp có `spawn(`={} có module hạ được chứa gritrt_spawn={with_spawn} spawn-trong-khởi-tạo-static={}",
        files.len(),
        in_static.len()
    );
    assert!(with_spawn >= 11, "mẫu spawn hạ được: {with_spawn}");
    assert!(
        in_static.is_empty(),
        "spawn trong khởi tạo static: {in_static:?}"
    );
}

// ---------------------------------------------------------------- S14 (đột biến spawn, 2026-12-04): ca giết mutant sống của glirgen

/// worker KHÔNG hạ được (đọc đồng hồ `Cap<Clock>::now`; trước GLIRFN-2 dùng lời gọi qua giá trị hàm, nay đã hạ được) ⇒ hàm `spawn` nó cũng KHÔNG hạ được và không để lại bước đệm
/// mồ côi: cạnh "spawn gọi worker" PHẢI được ghi vào đồ thị gọi (đột biến bỏ cạnh ⇒ `main` được giữ mà bước đệm thiếu).
#[test]
fn a_spawner_of_an_unlowerable_worker_is_excluded_with_no_orphan_trampoline() {
    let src = "ƒ w(c: Cap<Clock>) ! {io, div} { t ≔ c.now(); }
ƒ main() → u64 ! {io, div} {
  c: Cap<Clock> ≔ root_clock();
  spawn(w, c);
  0u64
}
";
    // đối chứng: chỉ bỏ `now` là hạ được ⇒ `main` bị loại VÌ worker, không vì `root_clock` hay kiểu `Cap<Clock>`
    lower_src(
        &src.replace("t ≔ c.now();", "t ≔ 1u64;"),
        |_art, _mir, lo| {
            assert!(
                lo.funcs.contains_key(&gt_glirgen::glir_name("main::main")),
                "đối chứng phải hạ được"
            );
            assert!(!lo.tramps.is_empty(), "đối chứng phải có bước đệm");
        },
    );
    lower_src(src, |_art, _mir, lo| {
        assert!(
            !lo.funcs.contains_key(&gt_glirgen::glir_name("main::main")),
            "spawner của worker không hạ được phải bị loại: {:?}",
            lo.funcs.keys().collect::<Vec<_>>()
        );
        assert!(
            lo.tramps.is_empty()
                && !lo
                    .module
                    .funcs
                    .iter()
                    .any(|f| gt_glir::is_tramp_name(&f.name)),
            "không được còn bước đệm mồ côi: {:?}",
            lo.tramps
        );
        assert!(
            lo.bad.iter().any(|(k, _, _)| k == "main::main"),
            "main phải nằm trong `bad`: {:?}",
            lo.bad.iter().map(|b| &b.0).collect::<Vec<_>>()
        );
    });
}

/// hạ MỘT thân lẻ (`lower_body`) không có chỗ đặt bước đệm ⇒ thân dùng `spawn` bị từ chối (fail-closed), không trả hàm có `fn @gt.tramp.of.…` tạm.
#[test]
fn lowering_a_single_body_that_spawns_is_refused() {
    let src = read("glir_spawn_counter.gt");
    let res = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src,
        }],
        &Options::default(),
    )
    .expect("check");
    let art = res.open_gate().expect("cổng");
    let mir = glir_input_mir(art);
    let b = mir
        .bodies
        .iter()
        .find(|b| b.key == "main::main")
        .expect("thân main");
    let r = gt_glirgen::lower_body(&art.types.db, b);
    assert!(
        r.is_err(),
        "thân có spawn phải bị từ chối khi hạ lẻ, được: {r:?}"
    );
}

/// `spawn` trong hàm khởi tạo của `■ A` chạy worker dùng `■ B` khai báo SAU `A`: cạnh ẩn "khởi tạo gọi worker" PHẢI vào đồ thị phụ thuộc static ⇒ `B`
/// được khởi tạo TRƯỚC `A` (đột biến bỏ cạnh ⇒ thứ tự khai báo ⇒ verifier từ chối G0112 hoặc mô hình báo `Ub`).
#[test]
fn a_static_whose_initializer_spawns_a_worker_is_initialized_after_the_statics_the_worker_uses() {
    let src = "■ A: Atomic<u64> ≔ Atomic::new(mk());
■ B: Atomic<u64> ≔ Atomic::new(0u64);
ƒ w(n: u64) ! ∅ { B.fetch_add(n, AtomicOrdering::SeqCst); }
ƒ mk() → u64 ! ∅ { spawn(w, 1u64); 5u64 }
ƒ main() → u64 ! ∅ { A.load(AtomicOrdering::SeqCst) }
";
    lower_src(src, |_art, _mir, lo| {
        let m = &lo.module;
        assert!(
            gt_glir::verify(m).is_empty(),
            "verifier: {:?}",
            gt_glir::verify(m)
        );
        let at = |t: &str| {
            m.statics
                .iter()
                .position(|s| s.name.contains(t))
                .unwrap_or_else(|| panic!("không có static {t}"))
        };
        assert!(
            at("B") < at("A"),
            "B phải được khởi tạo trước A: {:?}",
            m.statics.iter().map(|s| &s.name).collect::<Vec<_>>()
        );
        let main = lo
            .funcs
            .keys()
            .find(|n| **n == gt_glirgen::glir_name("main::main"))
            .expect("main");
        assert_eq!(
            gt_glir::interp::run_module(m, main, &[], 1_000_000),
            gt_glir::interp::Outcome::Value(Some(5))
        );
    });
}
