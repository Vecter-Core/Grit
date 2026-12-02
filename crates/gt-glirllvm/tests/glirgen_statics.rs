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
#[test]
fn copying_a_static_with_interior_mutability_is_never_lowered() {
    let src = "■ A: Atomic<u32> ≔ Atomic::new(1u32);\nƒ cp() → u32 ! ∅ { b ≔ A; b.load(AtomicOrdering::SeqCst) }\nƒ main() → u32 ! ∅ { A.load(AtomicOrdering::SeqCst) }\n";
    let res = check(
        &[SourceInput {
            name: "main.gt".into(),
            text: src.into(),
        }],
        &Options::default(),
    )
    .expect("check");
    let art = res.open_gate().expect("cổng");
    let mir = support::glir_input_mir(art);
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
