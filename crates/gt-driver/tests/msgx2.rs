use std::process::Command;
fn check(sample: &str, hint: &str, expected: bool) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fail")
        .join(format!("{sample}.gt"));
    let out = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .args(["check", "--json"])
        .arg(path)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{sample}");
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let ds: Vec<_> = json["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["code"] == &sample[..5])
        .collect();
    assert!(!ds.is_empty(), "{sample}");
    assert_eq!(
        ds.iter().any(|d| d["notes"].to_string().contains(hint)),
        expected,
        "{sample}: {ds:?}"
    );
}

#[test]
fn msgx2_e0101() {
    check("E0101_alias_glued_to_unicode", "if đúng", true);
    check("E0101_block_comment", "if đúng", false);
}

#[test]
fn msgx2_e0201() {
    check("E0201_loop_var_in_own_invariant", "Biến lặp `i`", true);
    check("E0201_loop_var_in_own_variant", "Biến lặp `i`", false);
}

#[test]
fn msgx2_e0307() {
    check("E0307_last_if_without_else", "Thêm `⇝`", true);
    check("E0307_trailing_semicolon", "Thêm `⇝`", false);
}

#[test]
fn msgx2_e0312() {
    check("E0312_array_growth", "lớp mảng", true);
    check("E0312_option_growth", "lớp mảng", false);
}

#[test]
fn msgx2_e0317() {
    check("E0317_doubling_chain", "`u8` và `u16`", true);
    check("E0317_tripling_chain", "`u8` và `u16`", false);
}

#[test]
fn msgx2_e0402() {
    check("E0402_array_elements_conservative", "cùng mảng", true);
    check("E0402_unique_then_unique_via_method", "cùng mảng", false);
}

#[test]
fn msgx2_e0403() {
    check("E0403_array_element_shared_whole_unique", "cả mảng", true);
    check("E0403_unique_vs_shared", "cả mảng", false);
}

#[test]
fn msgx2_e0405() {
    check("E0405_alloc_in_loop_outer_ref", "ra ngoài vòng", true);
    check("E0405_vec_reset_while_vec_alive", "ra ngoài vòng", false);
}

#[test]
fn msgx2_e0502() {
    check(
        "E0502_colx_level_with_two_arguments",
        "#level` chỉ nhận",
        true,
    );
    check("E0502_same_level_twice", "#level` chỉ nhận", false);
}

#[test]
fn msgx2_e0604() {
    check("E0604_narrow_const", "300 vượt giới hạn 255 của `u8`", true);
    check(
        "E0604_wide_to_narrow",
        "300 vượt giới hạn 255 của `u8`",
        false,
    );
}

#[test]
fn msgx2_e0902() {
    check("E0902_exists_over_range_value", "thay cho `r`", true);
    check("E0902_unwrap_noncopy_option", "thay cho `r`", false);
}

#[test]
fn msgx2_e1203() {
    check("E1203_homoglyph", "U+0430 bằng `a` (U+0061)", true);
    check("E1203_micro_in_ident", "U+0430 bằng `a` (U+0061)", false);
}
