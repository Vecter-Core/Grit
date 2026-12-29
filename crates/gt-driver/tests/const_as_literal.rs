//! Một `□` có giá trị cố định: viết tên hằng hay viết số thẳng phải cho cùng phán quyết (2026-12-28).
use gt_driver::{Options, check};
use gt_resolve::SourceInput;

/// Mã lỗi và ghi chú, đã xếp.
fn codes(src: &str) -> Vec<String> {
    let inputs = [SourceInput {
        name: "main.gt".to_string(),
        text: src.to_string(),
    }];
    let opts = Options {
        edition: 2,
        ..Options::default()
    };
    let res = check(&inputs, &opts).expect("check");
    let mut out: Vec<String> = res
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect();
    out.sort();
    out
}

fn main_with(body: &str) -> String {
    format!("ƒ main() → u64 ! ∅ {{ {body} }}\n")
}

/// `{K}` trong `program` thay bằng số thẳng, hằng cùng tệp, hằng tính từ hằng, hằng ở module khác.
fn four_forms(program: &str, ty: &str, value: &str) -> [String; 4] {
    let bare = if value.starts_with('-') {
        format!("({value})")
    } else {
        value.to_string()
    };
    [
        program.replace("{K}", &bare),
        format!("□ K: {ty} ≔ {value};\n{}", program.replace("{K}", "K")),
        format!(
            "□ J: {ty} ≔ {value};\n□ K: {ty} ≔ J;\n{}",
            program.replace("{K}", "K")
        ),
        format!(
            "▦ m {{ ◈ □ K: {ty} ≔ {value}; }}\n{}",
            program.replace("{K}", "m::K")
        ),
    ]
}

#[test]
fn a_named_constant_is_judged_like_the_number_it_stands_for() {
    let mut differences = Vec::new();
    let mut case = |name: &str, program: String, ty: &str, value: &str| {
        let [literal, ..] = four_forms(&program, ty, value);
        let want = codes(&literal);
        for (i, form) in four_forms(&program, ty, value).iter().enumerate().skip(1) {
            let got = codes(form);
            if got != want {
                differences.push(format!("{name} dạng {i}: số thẳng {want:?}, hằng {got:?}"));
            }
        }
    };
    let pre = |call: &str| {
        format!(
            "ƒ f(x: u64) → u64 ! ∅ ⊳ x < {{K}} {{ x }}\n{}",
            main_with(call)
        )
    };
    case("⊳ sai", pre("f(30u64)"), "u64", "10u64");
    case("⊳ đúng", pre("f(3u64)"), "u64", "10u64");
    let post = |v: &str| {
        format!(
            "ƒ f() → u64 ! ∅ ⊲ result < {{K}} {{ {v} }}\n{}",
            main_with("f()")
        )
    };
    case("⊲ sai", post("30u64"), "u64", "10u64");
    case("⊲ đúng", post("3u64"), "u64", "10u64");
    case(
        "↓ đệ quy",
        format!(
            "ƒ f(n: u64) → u64 ! ∅ ↓ {{K}} - n {{ ⎇ n < {{K}} {{ f(n + 1u64) }} ⇝ {{ n }} }}\n{}",
            main_with("f(0u64)")
        ),
        "u64",
        "10u64",
    );
    case(
        "↓ vòng lặp",
        main_with("μi ≔ 0u64; ⟳ i < {K} ↓ {K} - i { i ← i + 1u64; } i"),
        "u64",
        "10u64",
    );
    let step = main_with("μi ≔ 0u64; ⟳ i < 10u64 { i ← i + {K}; } i");
    case("bước vòng lặp", step.clone(), "u64", "2u64");
    case("bước bằng 0", step, "u64", "0u64");
    let index = main_with("a ≔ [1u64; 4]; a[{K}]");
    case("chỉ số ngoài mảng", index.clone(), "usize", "9usize");
    case("chỉ số trong mảng", index, "usize", "2usize");
    case(
        "tràn cộng",
        main_with("x ≔ {K} + 1u64; x"),
        "u64",
        "18446744073709551615u64",
    );
    case("chia 0", main_with("10u64 / {K}"), "u64", "0u64");
    case(
        "ép hẹp",
        main_with("x ≔ {K} as u8; x as u64"),
        "u64",
        "300u64",
    );
    case(
        "i128",
        format!(
            "ƒ f(x: i128) → i128 ! ∅ ⊳ x < {{K}} {{ x }}\n{}",
            main_with("f(30i128) as u64")
        ),
        "i128",
        "10i128",
    );
    case(
        "u128",
        format!(
            "ƒ f(x: u128) → u128 ! ∅ ⊳ x < {{K}} {{ x }}\n{}",
            main_with("f(30u128) as u64")
        ),
        "u128",
        "10u128",
    );
    case(
        "số âm",
        format!(
            "ƒ f(x: i64) → i64 ! ∅ ⊳ x > {{K}} {{ x }}\n{}",
            main_with("f(-30i64) as u64")
        ),
        "i64",
        "-10i64",
    );
    case(
        "bool",
        format!(
            "ƒ f(x: u64) → u64 ! ∅ ⊳ {{K}} {{ x }}\n{}",
            main_with("f(1u64)")
        ),
        "bool",
        "false",
    );
    case(
        "nhánh chết",
        main_with(
            "μx ≔ 0u64; ⎇ {K} > 5u64 { x ← 1u64; } ⇝ { x ← 18446744073709551615u64 + 1u64; } x",
        ),
        "u64",
        "10u64",
    );
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// `□` tính bằng `/`, `%`, `as`, `⎇`: cùng phán quyết và kết quả như viết số đã tính.
#[test]
fn a_computed_constant_is_judged_like_its_value() {
    let mut differences = Vec::new();
    for (ty, expr, value) in [
        ("u64", "100u64 / 7u64", "14u64"),
        ("u64", "100u64 % 7u64", "2u64"),
        ("i64", "-7i64 / 2i64", "(-3i64)"),
        ("i64", "-7i64 % 2i64", "(-1i64)"),
        ("u8", "(300u64 -% 100u64) as u8", "200u8"),
        ("u8", "200u64 as u8", "200u8"),
        ("u64", "200u8 as u64 * 3u64", "600u64"),
        ("u8", "200u8 +% 100u8", "44u8"),
        ("u8", "200u8 +^ 100u8", "255u8"),
        ("u64", "⎇ 2u64 > 1u64 { 5u64 } ⇝ { 6u64 }", "5u64"),
    ] {
        for program in [
            format!(
                "ƒ f(x: {ty}) → {ty} ! ∅ ⊳ x < {{K}} {{ x }}\nƒ main() → u64 ! ∅ {{ f(30{ty}) as u64 }}\n"
            ),
            format!(
                "ƒ f(x: {ty}) → {ty} ! ∅ ⊲ result != {{K}} {{ x }}\nƒ main() → u64 ! ∅ {{ f({{K}}) as u64 }}\n"
            ),
            "ƒ main() → u64 ! ∅ { a ≔ [1u64; 16]; a[{K} as usize] }\n".to_string(),
        ] {
            let literal = codes(&program.replace("{K}", value));
            let named = codes(&format!(
                "□ K: {ty} ≔ {expr};\n{}",
                program.replace("{K}", "K")
            ));
            if literal != named {
                differences.push(format!(
                    "{ty} {expr}: số {literal:?}, hằng {named:?}\n{program}"
                ));
            }
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn a_constant_that_is_not_a_compile_time_number_stays_unknown() {
    // tràn trong chính hằng vẫn là lỗi, không được thay bằng số bị cắt
    for decl in [
        "□ K: u8 ≔ 200u8 + 100u8;",
        "□ J: u8 ≔ 200u8;\n□ K: u8 ≔ J + J;",
        "□ K: u8 ≔ 300u64 as u8;",
        "□ K: u8 ≔ 1u8 / 0u8;",
    ] {
        let found = codes(&format!("{decl}\n{}", main_with("K as u64")));
        assert!(
            found.iter().any(|c| c.starts_with('E')),
            "{decl}: {found:?}"
        );
    }
}

/// Nhiên liệu tính hằng là THEO TỪNG hằng: sáu hằng giống hệt nhau, mỗi cái tốn hơn một phần ba hạn mức, đều phải ra số.
/// Trước đây dùng chung một hạn mức nên hằng thứ ba và thứ sáu bị coi là chưa biết, check ở lại lúc chạy (N06xx).
#[test]
fn evaluation_fuel_is_per_constant_not_shared_across_the_program() {
    let mut consts = String::new();
    let mut body = String::from("a ≔ [1u64; 9001]; μt ≔ 0u64;");
    for i in 0..6 {
        consts.push_str(&format!(
            "□ L{i}: u32 ≔ {{ μs ≔ 0u32; ⟳ j in 0u32..9000u32 {{ s ← s +% 1u32; }} s }};\n"
        ));
        body.push_str(&format!(" t ← t +% a[L{i} as usize];"));
    }
    body.push_str(" t");
    assert_eq!(
        codes(&format!("{consts}{}", main_with(&body))),
        Vec::<String>::new()
    );
}

/// Chuỗi hằng dài khai báo NGƯỢC (hằng dùng đứng trước hằng được dùng) phải tính ra số như khai báo xuôi. Trước đây chỗ sâu hơn 128 mắt
/// không được hạ, và `run --backend=interpreter` thoát 71 ("đệ quy quá sâu") trong khi LLVM chạy đúng.
#[test]
fn a_long_constant_chain_does_not_depend_on_declaration_order() {
    let mut consts = String::new();
    for i in (1..1000).rev() {
        consts.push_str(&format!("□ C{i}: u64 ≔ C{} + 1u64;\n", i - 1));
    }
    consts.push_str("□ C0: u64 ≔ 0u64;\n");
    let program = format!(
        "{consts}{}",
        main_with("a ≔ [1u64; 1000]; a[C999 as usize] +% C999")
    );
    assert_eq!(codes(&program), Vec::<String>::new());
    let file = std::env::temp_dir().join(format!("grit_chain_{}.gt", std::process::id()));
    std::fs::write(&file, program).expect("ghi");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_gritc"))
        .args(["run", "--edition=2", "--backend=interpreter"])
        .arg(&file)
        .output()
        .expect("chạy gritc");
    let _ = std::fs::remove_file(&file);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("main trả về Int(1000, U64)"), "{out:?}");
}

/// Như trên cho hằng KHÔNG vô hướng (tuple, mảng, struct): chúng không được hạ thành số, bộ thông dịch tính trước theo thứ tự phụ thuộc.
#[test]
fn a_long_chain_of_aggregate_constants_runs_in_the_interpreter() {
    let mut consts = String::from("▢ S { v: u64 }\n");
    for i in (1..600).rev() {
        let p = i - 1;
        match i % 3 {
            0 => consts.push_str(&format!("□ C{i}: (u64, u64) ≔ (C{p}.v + 1u64, 0u64);\n")),
            1 => consts.push_str(&format!("□ C{i}: [u64; 2] ≔ [C{p}.0 + 1u64, 0u64];\n")),
            _ => consts.push_str(&format!("□ C{i}: S ≔ S {{ v: C{p}[0] + 1u64 }};\n")),
        }
    }
    consts.push_str("□ C0: (u64, u64) ≔ (0u64, 0u64);\n");
    let file = std::env::temp_dir().join(format!("grit_aggchain_{}.gt", std::process::id()));
    std::fs::write(&file, format!("{consts}{}", main_with("C599.v"))).expect("ghi");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_gritc"))
        .args(["run", "--edition=2", "--backend=interpreter"])
        .arg(&file)
        .output()
        .expect("chạy gritc");
    let _ = std::fs::remove_file(&file);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("main trả về Int(599, U64)"), "{out:?}");
}

#[test]
fn a_long_backward_chain_on_a_failing_constant_still_reports_the_failure() {
    let n = 2000;
    let mut src = String::new();
    for i in (1..=n).rev() {
        src.push_str(&format!("□ C{i}: u64 ≔ C{} +% 1u64;\n", i - 1));
    }
    src.push_str("□ C0: u64 ≔ 0u64 - 1u64;\n");
    src.push_str(&main_with(&format!("C{n}")));
    assert_eq!(codes(&src), ["E0601"]);
}

/// Hằng không vô hướng đứng trước không được làm các hằng số sau nó thành "chưa biết" (đột biến `continue` → `break` trong `const_values`).
#[test]
fn an_aggregate_constant_does_not_hide_the_constants_declared_after_it() {
    let program = format!(
        "□ A: [u64; 2] ≔ [1u64, 2u64];\nƒ f(x: u64) → u64 ! ∅ ⊳ x < {{K}} {{ x }}\n{}",
        main_with("f(30u64) + A[0usize]")
    );
    let literal = codes(&program.replace("{K}", "10u64"));
    let named = codes(&format!(
        "□ A0: [u64; 2] ≔ [0u64, 0u64];\n□ K: u64 ≔ 10u64;\n{}",
        program.replace("{K}", "K")
    ));
    assert!(literal.iter().any(|c| c.starts_with('E')), "{literal:?}");
    assert_eq!(literal, named);
}

/// Mỗi mắt của chuỗi còn nhắc thêm một hằng nông: độ sâu vẫn phải tính theo nhánh SÂU nhất, không thì chuỗi không được tính trước
/// (đột biến `max` → `min` trong `deep_consts`).
#[test]
fn a_long_aggregate_chain_whose_links_also_use_a_shallow_constant_runs_in_the_interpreter() {
    let mut consts =
        String::from("□ B: [u64; 2] ≔ [1u64, 0u64];\n□ C0: [u64; 2] ≔ [0u64, 0u64];\n");
    for i in 1..600 {
        consts.push_str(&format!(
            "□ C{i}: [u64; 2] ≔ [C{}[0usize] + B[0usize], 0u64];\n",
            i - 1
        ));
    }
    let file = std::env::temp_dir().join(format!("grit_twochain_{}.gt", std::process::id()));
    std::fs::write(&file, format!("{consts}{}", main_with("C599[0usize]"))).expect("ghi");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_gritc"))
        .args(["run", "--edition=2", "--backend=interpreter"])
        .arg(&file)
        .output()
        .expect("chạy gritc");
    let _ = std::fs::remove_file(&file);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("main trả về Int(599, U64)"), "{out:?}");
}
