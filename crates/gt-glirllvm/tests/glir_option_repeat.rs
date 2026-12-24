//! ADR-P2-13 §13 S15 (`Option::is_some/unwrap` hạ trực tiếp trong glirgen) — mẫu `tests/pass/glir_option_*.gt` phải so được qua BA đường
//! (exe trực tiếp ≡ exe qua GLIR ≡ thông dịch GLIR), module qua verifier + IR Guard; riêng `unwrap` trên `Option<Secret<…>>`: số lần
//! `gritrt_secret_wipe` của TỪNG hàm khớp codegen (V3-14a, đếm trên `.ll` exe trực tiếp — KHÔNG so với thông dịch MIR, §13.1).
mod support;
use gt_driver::{Options, check};
use gt_resolve::SourceInput;
use support::{Built, build_both, glir_interp, normalized_functions, same};

fn three_ways(name: &str) -> (support::Both, gt_driver::runner::RunReport) {
    three_ways_in(name, 1)
}

#[test]
fn shorthand_variant_agrees_with_explicit_pattern_through_glir() {
    for (file, edition, expected) in [("resx3.gt", 1, "18"), ("resx3_or.gt", 2, "9")] {
        let (_, g) = three_ways_in(file, edition);
        assert_eq!(g.value.as_deref(), Some(expected), "{g:?}");
    }
}

fn three_ways_in(name: &str, edition: u32) -> (support::Both, gt_driver::runner::RunReport) {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(if edition == 1 {
            "../../tests/pass"
        } else {
            "../../tests/ed2/pass"
        })
        .join(name);
    let src = std::fs::read_to_string(p).expect("đọc");
    let res = check(
        &[SourceInput {
            name: "main.gt".into(),
            text: src,
        }],
        &Options {
            edition,
            ..Options::default()
        },
    )
    .expect("check");
    let art = res.open_gate().expect("cổng mở");
    // Mỗi lần gọi một thư mục RIÊNG: hai test cùng tiến trình có thể dựng cùng một mẫu song song, và `remove_dir_all` cuối hàm của
    // bên này xoá thư mục của bên kia (cổng sạch trên 3026468: «không ghi được …/x.d.exe.obj»).
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let seq = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "gt-glir-optrep-{}-{seq}-{name}",
        std::process::id()
    ));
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
    let i =
        glir_interp(&b, signed).unwrap_or_else(|| panic!("{name}: thông dịch GLIR hết nhiên liệu"));
    assert!(same(&i, &g), "{name}: thông dịch GLIR {i:?} ≠ exe {g:?}");
    let _ = std::fs::remove_dir_all(&dir);
    (b, g)
}

#[test]
fn option_is_some_and_unwrap_lower_and_agree_on_every_payload_shape() {
    let (_, g) = three_ways("glir_option_is_some_unwrap.gt");
    assert_eq!(g.value.as_deref(), Some("0"), "{g:?}");
}

/// số `gritrt_secret_wipe` của từng hàm (theo symbol LLVM) trong IR chữ
fn wipes(ir: &str) -> std::collections::BTreeMap<String, usize> {
    normalized_functions(ir)
        .into_iter()
        .map(|(k, v)| (k, v.matches("@gritrt_secret_wipe(").count()))
        .collect()
}

#[test]
fn option_unwrap_of_secret_wipes_the_temporary_like_codegen() {
    // (mẫu, tổng số `gritrt_secret_wipe` tĩnh trong exe): mẫu thứ hai là `Option<u64>::unwrap` trong module CÓ Secret — vị từ `contains_secret(Option<T>)` không được xoá thêm
    for (name, must_wipe) in [
        ("glir_option_unwrap_secret.gt", 10),
        ("glir_option_unwrap_plain_in_secret_module.gt", 1),
    ] {
        let (b, _) = three_ways(name);
        let (d, g) = (wipes(&b.direct_ir), wipes(&b.glir_ir));
        let mut total = 0;
        for sym in b.syms.values() {
            let (nd, ng) = (
                d.get(sym).copied().unwrap_or(0),
                g.get(sym).copied().unwrap_or(0),
            );
            assert_eq!(nd, ng, "{name} {sym}: số xoá trực tiếp {nd} ≠ GLIR {ng}");
            total += nd;
        }
        assert_eq!(total, must_wipe, "{name}: tổng số xoá tĩnh");
    }
}

/// ADR-P2-13 §13.2 S16: `[v; n]` với n > 64 hạ thành VÒNG GLIR (không trải phẳng, không `Unsupported("Repeat lớn")`); mỗi mẫu đọc phần tử đầu, giữa, cuối
#[test]
fn repeat_over_64_lowers_to_a_loop_and_agrees_on_the_boundaries() {
    for (name, want) in [
        ("glir_repeat_64_u8.gt", "5209"),
        ("glir_repeat_65_u8.gt", "1007446"),
        ("glir_repeat_128_u8.gt", "1703005009"),
        ("glir_repeat_4096_u64.gt", "12979400200100"),
        ("glir_repeat_struct_200.gt", "3762187"),
        ("glir_repeat_nested_70x2.gt", "158090804"),
        ("glir_repeat_unit_100.gt", "100"),
    ] {
        let (_, g) = three_ways(name);
        assert_eq!(g.value.as_deref(), Some(want), "{name}: {g:?}");
    }
}

/// ADR-P2-13 §13.2 S17: `&str ==`/`!=` hạ thành `gritrt_bytes_eq` (như codegen); `main` trả 0 khi mọi so sánh đúng (kỳ vọng tính tay trong mẫu)
#[test]
fn str_eq_lowers_to_bytes_eq_and_agrees_on_every_boundary() {
    let (b, g) = three_ways("glir_str_eq.gt");
    assert_eq!(g.value.as_deref(), Some("0"), "{g:?}");
    assert!(
        b.glir_ir.contains("@gritrt_bytes_eq("),
        "IR GLIR phải gọi gritrt_bytes_eq"
    );
}

/// ADR-P2-13 §13.2 S18: kiểu đệ quy QUA THAM CHIẾU (danh sách, cặp tương hỗ `Value`/`Node`, cây nhị phân; đều trong Arena) hạ được và so được ba đường;
/// `main` trả 0 khi mọi tổng/đếm tính tay khớp (danh sách 1..10: 55 và 10; cặp: 1 + 20 + 300 = 321; cây đầy đủ độ sâu 4: 15 nút, tổng nhãn 1..15 = 120)
#[test]
fn recursive_types_through_references_lower_and_agree() {
    for name in [
        "glir_recursive_ref_list.gt",
        "glir_recursive_ref_mutual.gt",
        "glir_recursive_ref_tree.gt",
    ] {
        let (_, g) = three_ways(name);
        assert_eq!(g.value.as_deref(), Some("0"), "{name}: {g:?}");
    }
}

/// ADR-P2-13 §14.7 C1: kiểu đệ quy qua `Ref` có `Secret`/`Cell` (nút ở ngăn xếp cho Secret vì Arena cấm; Arena cho Cell), đệ quy qua `&N` / `Vec<&N>` / `&[N]`:
/// hạ được và so được ba đường; `main` trả 0 khi mọi tổng/đếm tính tay khớp (xem `note` từng mẫu)
#[test]
fn recursive_types_through_references_with_secret_and_cell_lower_and_agree() {
    for name in [
        "glir_recursive_ref_secret.gt",
        "glir_recursive_ref_cell.gt",
        "glir_recursive_ref_secret_cell.gt",
        "glir_recursive_ref_vec_of_refs.gt",
        "glir_recursive_ref_slice.gt",
    ] {
        let (_, g) = three_ways(name);
        assert_eq!(g.value.as_deref(), Some("0"), "{name}: {g:?}");
    }
}

/// C1: số `gritrt_secret_wipe` TĨNH của từng hàm trong exe trực tiếp = qua GLIR cho các mẫu đệ quy có Secret (số xoá GLIR == MIR theo hành vi do `glir_cover` khoá)
#[test]
fn recursive_types_with_secret_wipe_like_codegen() {
    for name in [
        "glir_recursive_ref_secret.gt",
        "glir_recursive_ref_secret_cell.gt",
    ] {
        let (b, _) = three_ways(name);
        let (d, g) = (wipes(&b.direct_ir), wipes(&b.glir_ir));
        let mut total = 0;
        for sym in b.syms.values() {
            let (nd, ng) = (
                d.get(sym).copied().unwrap_or(0),
                g.get(sym).copied().unwrap_or(0),
            );
            assert_eq!(nd, ng, "{name} {sym}: số xoá trực tiếp {nd} ≠ GLIR {ng}");
            total += nd;
        }
        eprintln!("WIPES {name} total={total}");
        assert!(
            total > 0,
            "{name}: không có lệnh xoá nào — mẫu không thử Secret"
        );
    }
}

#[test]
fn enumw_agrees_through_glir() {
    for (name, edition) in [
        ("enumw_value.gt", 1),
        ("enumw_try.gt", 2),
        ("enumw_nested.gt", 1),
        ("enumw_drop.gt", 1),
    ] {
        let (_, g) = three_ways_in(name, edition);
        assert_eq!(g.value.as_deref(), Some("0"), "{name}: {g:?}");
    }
}
