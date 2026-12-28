//! ADR-P2-02 Q8 bước S2 — `gt-glirgen` hạ `□`/`■`: mẫu `tests/pass/glir_*.gt` phải so được qua BA đường (exe trực tiếp ≡ exe qua GLIR ≡ thông dịch GLIR),
//! module qua verifier + IR Guard; và ca âm: sao chép giá trị `■` có mutability bên trong KHÔNG được hạ (không bỏ im lặng).
mod support;
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;
use support::{Built, build_both, glir_interp, same};

fn three_ways(name: &str) -> (support::Both, gt_driver::runner::RunReport) {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/pass")
        .join(name);
    // mẫu chỉ-cho-bộ-này (không nằm trong corpus: giữ `MIR_SKIP_MAX` của corpus_exe) ở tests/data
    let p = if p.exists() {
        p
    } else {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data")
            .join(name)
    };
    let src = std::fs::read_to_string(p).expect("đọc");
    let res = check(
        &[SourceInput {
            name: "main.gt".into(),
            text: src,
        }],
        &Options::default(),
    )
    .expect("check");
    let art = res.open_gate().expect("cổng mở");
    let dir =
        std::env::temp_dir().join(format!("gt-glirgen-statics-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("thư mục");
    let b = match build_both(&res, art, &dir, "x") {
        Built::Ok(b) => b,
        Built::Skip(w) => panic!("{name}: không so được: {w}"),
        Built::Bad(e) => panic!("{name}: lỗi đường GLIR: {e}"),
    };
    assert!(
        gt_glir::verify(&b.glir).is_empty(),
        "{:?}",
        gt_glir::verify(&b.glir)
    );
    assert!(b.guard.is_empty(), "{name}: Guard/chốt (d): {:?}", b.guard);
    let d = support::run(&dir, "x", "d");
    let g = support::run(&dir, "x", "g");
    assert!(same(&d, &g), "{name}: trực tiếp {d:?} ≠ qua GLIR {g:?}");
    let signed = match gt_driver::runner::find_main(&art.obl.bodies)
        .expect("main")
        .return_ty()
    {
        gt_types::Ty::Int(it) => Some(it.signed()),
        _ => None,
    };
    if let Some(i) = glir_interp(&b, signed) {
        assert!(same(&i, &g), "{name}: thông dịch GLIR {i:?} ≠ exe {g:?}");
    }
    if name.starts_with("glir_static_") && name != "glir_static_spawn_worker.gt" {
        match support::mir_obs(art, 2_000_000) {
            support::MirRef::Run(m) => {
                let end = m.abort.map_or(RunEnd::Normal, RunEnd::Aborted);
                assert_eq!((end, m.value), (g.end.clone(), g.value.clone()), "{name}");
            }
            support::MirRef::Skip(e) => panic!("{name}: MIR {e}"),
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    (b, g)
}

#[test]
fn const_is_a_call_each_use() {
    let (b, g) = three_ways("glir_const_twice.gt");
    assert_eq!(g.value.as_deref(), Some("35"), "{g:?}");
    assert!(b.glir.statics.is_empty());
}

#[test]
fn statics_are_initialised_in_dependency_order() {
    let (b, g) = three_ways("glir_static_order.gt");
    assert_eq!(g.value.as_deref(), Some("11"), "{g:?}");
    let names: Vec<&str> = b.glir.statics.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(
        names[0].starts_with("st.main__A") && names[1].starts_with("st.main__B"),
        "{names:?}"
    );
}

/// §16: `■` không phụ thuộc nhau khởi tạo theo thứ tự KHAI BÁO (không theo tên, không theo chỗ nhắc đầu tiên). Giá trị do `Atomic` đếm nên lộ thứ tự.
#[test]
fn independent_statics_are_initialised_in_declaration_order() {
    let (_, g) = three_ways("glir_static_decl_order.gt");
    assert_eq!(g.value.as_deref(), Some("2317"), "{g:?}");
    // hai `■` cùng abort: `Z` khai trước nên tràn số được báo, không phải chia cho 0 của `A`
    let (_, g) = three_ways("glir_static_two_aborts.gt");
    assert_eq!(g.end, RunEnd::Aborted("overflow".into()), "{g:?}");
}

#[test]
fn statics_through_aliases() {
    let (_, g) = three_ways("glir_static_array.gt");
    assert_eq!(g.value.as_deref(), Some("52"), "{g:?}");
}

#[test]
fn abort_in_static_init_aborts_before_main() {
    let (_, g) = three_ways("glir_static_init_abort.gt");
    assert_eq!(g.end, RunEnd::Aborted("overflow".into()), "{g:?}");
}

/// sao chép bitwise `■ Atomic` ⇒ hàm đó KHÔNG hạ được (lý do nêu mutability), hàm khác vẫn hạ
/// V4-16(a): `■` nhắc tới nhưng giá trị bị vứt (`BAD;`) VẪN được khởi tạo trước `main` (tràn số ⇒ abort ở exe trực tiếp); GLIR phải khớp (ba đường trong `three_ways`).
/// Mẫu ở `tests/data` (không ở `tests/pass`): thông dịch MIR không so được `■` ⇒ thêm vào corpus sẽ vượt `MIR_SKIP_MAX` của corpus_exe (không nới ngưỡng).
#[test]
fn a_static_mentioned_and_discarded_is_still_initialised_v4_16() {
    let (b, g) = three_ways("glir_static_discarded.gt");
    assert!(
        g.value.is_none(),
        "phải abort ở bộ khởi tạo, không trả giá trị: {g:?}"
    );
    assert_eq!(b.glir.statics.len(), 1, "{:?}", b.glir.statics);
}

/// V4-16(b): bộ chọn static "tới được từ `main`" đi qua cạnh gọi ẩn của `gritrt_spawn(fn @bước-đệm, …)`: `K` chỉ được nhắc trong worker `w`.
#[test]
fn a_static_used_only_by_a_spawned_worker_is_still_initialised_v4_16() {
    let (b, g) = three_ways("glir_static_spawn_worker.gt");
    assert_eq!(g.value.as_deref(), Some("8"), "{g:?}");
    assert_eq!(b.glir.statics.len(), 2, "{:?}", b.glir.statics);
}

/// `b ≔ A` với `■ A` không Copy bị E0407 ở bộ kiểm mượn (FB-STM-1), nhưng tầng hạ vẫn phải tự chặn: gán ô tạm đọc `■` trong hàm `key` hai lần để
/// nó không còn là bí danh mà thành một bản sao.
fn assign_static_temp_twice(mir: &mut gt_mir::MirOutput, key: &str) {
    let mut n = 0;
    for b in &mut mir.bodies {
        if b.key.rsplit("::").next() != Some(key) {
            continue;
        }
        for bb in &mut b.blocks {
            let at = bb.statements.iter().position(|s| {
                matches!(
                    &s.kind,
                    gt_mir::StatementKind::Assign(
                        _,
                        gt_mir::Rvalue::Use(gt_mir::Operand::Const(gt_mir::Const::Item { .. }))
                    )
                )
            });
            if let Some(i) = at {
                let s = bb.statements[i].clone();
                bb.statements.insert(i, s);
                n += 1;
            }
        }
    }
    assert_eq!(n, 1, "{key}: phải có đúng một ô tạm đọc static");
}

#[test]
fn copying_a_static_with_interior_mutability_is_never_lowered() {
    // `b ≔ A` nay bị E0407 ở bộ kiểm mượn (FB-STM-1). Tầng này vẫn phải tự chặn: gán ô tạm của `A` hai lần để nó không còn là bí danh.
    let src = "■ A: Atomic<u32> ≔ Atomic::new(1u32);\nƒ cp() → u32 ! ∅ { A.load(AtomicOrdering::SeqCst) }\nƒ main() → u32 ! ∅ { A.load(AtomicOrdering::SeqCst) }\n";
    let res = check(
        &[SourceInput {
            name: "main.gt".into(),
            text: src.into(),
        }],
        &Options::default(),
    )
    .expect("check");
    let art = res.open_gate().expect("cổng");
    let mut mir = support::glir_input_mir(art);
    assign_static_temp_twice(&mut mir, "cp");
    let lo = gt_glirgen::lower_module(&art.types, &mir);
    let bad = lo
        .bad
        .iter()
        .find(|(k, _, _)| k.ends_with("::cp"))
        .expect("cp phải bị loại");
    assert!(bad.2.0.contains("mutability"), "{:?}", bad.2);
    assert!(
        lo.funcs.values().any(|_| true) && lo.funcs.keys().any(|n| n.starts_with("main__main")),
        "main phải hạ được: {:?}",
        lo.funcs.keys()
    );
    assert!(gt_glir::verify(&lo.module).is_empty());
}

/// Thứ tự khởi tạo theo phụ thuộc BẮC CẦU (không phải thứ tự tên/khai báo): A phụ thuộc B qua `p`, `r → q`, `cnt` đệ quy.
#[test]
fn statics_follow_transitive_dependencies_not_name_order() {
    let (b, g) = three_ways("glir_static_deps.gt");
    assert_eq!(g.value.as_deref(), Some("12"), "{g:?}");
    let names: Vec<&str> = b.glir.statics.iter().map(|s| s.name.as_str()).collect();
    assert!(
        names.len() == 2
            && names[0].starts_with("st.main__B")
            && names[1].starts_with("st.main__A"),
        "{names:?}"
    );
}

fn lower(src: &str) -> gt_glirgen::Lowered {
    lower_with(src, |_| {})
}

/// Như `lower`, nhưng hàm `key` đọc `■` thành một bản sao.
fn lower_copied(src: &str, key: &str) -> gt_glirgen::Lowered {
    lower_with(src, |m| assign_static_temp_twice(m, key))
}

fn lower_with(src: &str, edit: impl Fn(&mut gt_mir::MirOutput)) -> gt_glirgen::Lowered {
    let res = check(
        &[SourceInput {
            name: "main.gt".into(),
            text: src.into(),
        }],
        &Options::default(),
    )
    .expect("check");
    let art = res.open_gate().expect("cổng");
    let mut mir = support::glir_input_mir(art);
    edit(&mut mir);
    let lo = gt_glirgen::lower_module(&art.types, &mir);
    assert!(
        gt_glir::verify(&lo.module).is_empty(),
        "{:?}",
        gt_glir::verify(&lo.module)
    );
    lo
}

fn lowered(lo: &gt_glirgen::Lowered, name: &str) -> bool {
    lo.funcs
        .keys()
        .any(|n| n.starts_with(&format!("main__{name}.")))
}

fn why<'a>(lo: &'a gt_glirgen::Lowered, name: &str) -> &'a str {
    lo.bad
        .iter()
        .find(|(k, _, _)| k.ends_with(&format!("::{name}")))
        .map(|(_, _, u)| u.0.as_str())
        .unwrap_or_else(|| panic!("{name} phải bị loại: {:?}", lo.bad))
}

/// Mutability bên trong KHÔNG sao chép được: qua bí danh (truyền `A` theo giá trị), trong tuple; còn chuyển giá trị cục bộ (không phải static) thì vẫn hạ được.
#[test]
fn interior_mutability_copies_are_refused_only_for_statics() {
    let lo = lower_copied(
        "■ A: Atomic<u32> ≔ Atomic::new(1u32);\nƒ take(a: &Atomic<u32>) → u32 ! ∅ { a.load(AtomicOrdering::SeqCst) }\nƒ main() → u32 ! ∅ { take(&A) }\n",
        "main",
    );
    assert!(why(&lo, "main").contains("mutability"));
    assert!(lowered(&lo, "take"));
    let lo = lower_copied(
        "■ T: (Atomic<u32>, u32) ≔ (Atomic::new(1u32), 2u32);\nƒ cp() → u32 ! ∅ { T.1 }\nƒ main() → u32 ! ∅ { T.1 }\n",
        "cp",
    );
    assert!(why(&lo, "cp").contains("mutability"));
    assert!(lowered(&lo, "main"));
    // struct / enum (một biến thể không có, một biến thể có trường mutability lẫn trường thường) — sao chép `■` ⇒ không hạ được
    let lo = lower_copied(
        "▢ S { a: Atomic<u32>, b: u32 }\n■ T: S ≔ S { a: Atomic::new(1u32), b: 2u32 };\nƒ cp() → u32 ! ∅ { T.b }\nƒ main() → u32 ! ∅ { T.b }\n",
        "cp",
    );
    assert!(why(&lo, "cp").contains("mutability"));
    assert!(lowered(&lo, "main"));
    let lo = lower_copied(
        "⊔ E { A(u32), B(Atomic<u32>, u32), C }\n■ T: E ≔ E::B(Atomic::new(1u32), 2u32);\nƒ cp() → u32 ! ∅ { _c ≔ &T; 1u32 }\nƒ main() → u32 ! ∅ { 5u32 }\n",
        "cp",
    );
    assert!(why(&lo, "cp").contains("mutability"));
    assert!(lowered(&lo, "main"));
    let lo = lower(
        "ƒ take(a: Atomic<u32>) → u32 ! ∅ { a.load(AtomicOrdering::SeqCst) }\nƒ main() → u32 ! ∅ { x ≔ Atomic::new(1u32); take(x) }\n",
    );
    assert!(lowered(&lo, "main") && lowered(&lo, "take"));
}

/// `■` kiểu `()` không hạ được (có lý do); `□` kiểu `()` hạ được (gọi hàm thân const trả `()`).
#[test]
fn unit_typed_static_is_refused_but_unit_const_lowers() {
    let lo = lower("■ U: () ≔ ();\nƒ main() → u32 ! ∅ { _x ≔ U; 1u32 }\n");
    assert_eq!(why(&lo, "main"), "static kiểu ()");
    let lo = lower("□ U: () ≔ ();\nƒ main() → u32 ! ∅ { _x ≔ U; 1u32 }\n");
    assert!(lowered(&lo, "main") && lowered(&lo, "U"));
}

/// FB-GLIR-STATIC-1: `BAD;` (giá trị bị vứt) vẫn khởi tạo `BAD` trước `main` ở codegen LLVM (ở đây: abort chia cho 0). Static không hạ được thì
/// hàm nhắc nó phải bị loại, không được hạ thành công mà mất khởi tạo.
#[test]
fn discarded_static_outside_the_subset_drops_its_user_fb_glir_static_1() {
    let lo = lower(
        "ƒ z(a: u32) → () ! ∅ { _b ≔ 10u32 / a; }\n■ BAD: () ≔ z(0u32);\nƒ main() → u32 ! ∅ { BAD; 0u32 }\n",
    );
    assert_eq!(why(&lo, "main"), "static kiểu ()");
}

/// Hạ theo điểm cố định: hàm gọi hàm KHÔNG hạ được bị loại (kể cả khi còn lệnh khác), `■` có khởi tạo không hạ được ⇒ hàm nhắc nó bị loại;
/// nguyên nhân gốc (`root_cause`) đi theo cạnh "callee không hạ được" tới lý do riêng.
#[test]
fn functions_depending_on_unlowerable_code_are_dropped_with_their_root_cause() {
    let lo = lower(
        "ƒ inc(x: u32) → u32 ! ∅ { x + 1u32 }\nƒ ap(x: u128) → u128 ! ∅ { x * x }\nƒ bad() → u32 ! ∅ { ⎇ ap(3u128) == 9u128 { 1u32 } ⇝ { 0u32 } }\nƒ g() → u32 ! ∅ { inc(1u32) + bad() }\n■ S: u32 ≔ bad();\nƒ h() → u32 ! ∅ { S }\nƒ main() → u32 ! ∅ { 5u32 }\n",
    );
    assert!(lowered(&lo, "main") && lowered(&lo, "inc"));
    assert!(!lowered(&lo, "g") && !lowered(&lo, "h") && !lowered(&lo, "bad"));
    assert_eq!(why(&lo, "g"), "callee không hạ được");
    assert_eq!(why(&lo, "S"), "callee không hạ được");
    assert_eq!(why(&lo, "h"), "nhắc static không dùng được");
    assert!(lo.module.statics.is_empty());
    let root = |name: &str| {
        lo.bad
            .iter()
            .find(|(k, _, _)| k.ends_with(&format!("::{name}")))
            .and_then(|(_, i, _)| lo.root_cause.get(i))
            .map(String::as_str)
    };
    // trước GLIRFN-2 gốc là hàm nhận giá trị hàm; nay thứ đó hạ được, dùng nhân có kiểm 128 bit
    let own = Some("nhân có kiểm 128 bit");
    assert_eq!(root("bad"), own);
    assert_eq!(root("g"), own);
    assert_eq!(root("S"), own);
    assert_eq!(root("h"), own);
    assert_eq!(root("ap"), own);
}

/// FB-IDXP-1: mượn/ghi một phần của `■` qua `.f`/`[i]` phải tới đúng ô của static (Atomic) và không move phần tử ra ngoài.
#[test]
fn parts_of_a_static_are_places_idxp() {
    let (_, g) = three_ways("glir_static_place_parts.gt");
    assert_eq!(g.value.as_deref(), Some("0"), "{g:?}");
}

/// FB-IDXP-1: `&f()[i]` giữ cả ô tạm tới hết câu lệnh/khối; nhật ký Drop tính tay theo quy tắc của Rust.
#[test]
fn a_borrowed_part_keeps_the_whole_temporary_alive_idxp() {
    let (_, g) = three_ways("glir_temporary_part_drop_order.gt");
    assert_eq!(g.value.as_deref(), Some("7912934956"), "{g:?}");
}

/// FB-IFTMP-1: điều kiện `⎇` huỷ ô tạm trước khi vào nhánh; nhật ký tính tay.
#[test]
fn an_if_condition_drops_its_temporaries_before_the_branch_iftmp() {
    let (_, g) = three_ways("glir_if_condition_drop_order.gt");
    // FB-COND-TEMP-1: tạm của toán hạng TRÁI của `∧` sống đến hết điều kiện (semantics §3a), nên `two(1)` (12) chết SAU tạm của vế
    // phải (34). Trước 2026-12-28 kỳ vọng là `…123462` (như rustc), trái câu chữ của spec.
    assert_eq!(g.value.as_deref(), Some("12934567341262"), "{g:?}");
}
