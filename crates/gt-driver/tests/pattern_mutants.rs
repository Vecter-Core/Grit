//! Ca giết đột biến của phần khớp mẫu và hằng làm mẫu (ADR-P2-16, P2-18, C23): giá trị biến bind của or-pattern, biên của hằng, vòng `⟳ x in` qua `&!`.
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;

fn opts(edition: u32) -> Options {
    Options {
        edition,
        ..Options::default()
    }
}

/// Mã lỗi (chỉ `E…`), và kết quả thông dịch của `main` khi không có lỗi.
fn run_in(src: &str, edition: u32) -> (Vec<String>, Option<String>) {
    let mut res = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &opts(edition),
    )
    .expect("đầu vào hợp lệ");
    let codes: Vec<String> = res
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .filter(|c| c.starts_with('E'))
        .collect();
    if !codes.is_empty() {
        return (codes, None);
    }
    let art = res.take_gated().expect("cổng mở");
    let r = gt_driver::runner::run_main(art);
    assert_eq!(r.end, RunEnd::Normal, "thông dịch {:?}\n{src}", r.end);
    let v = r.value.expect("giá trị");
    let v = v.strip_prefix("Int(").unwrap_or(&v);
    (codes, v.split(',').next().map(|s| s.to_string()))
}

fn value(src: &str) -> String {
    let (codes, v) = run_in(src, 2);
    assert!(codes.is_empty(), "{codes:?}\n{src}");
    v.expect("có kết quả")
}

fn rejected(src: &str, edition: u32) -> Vec<String> {
    let codes = run_in(src, edition).0;
    assert!(!codes.is_empty(), "nhận nhầm:\n{src}");
    codes
}

/// Or-pattern bind cùng tên ở CHỖ KHÁC NHAU trong mỗi vế: giá trị phải lấy đúng từ vế đã khớp.
#[test]
fn an_or_pattern_binds_from_the_alternative_that_matched() {
    let src = "⊔ E { P(u64, u64), Q(u64, u64) }\nƒ pick(e: E) → u64 ! ∅ { ⌥ e { E::P(x, _) | E::Q(_, x) ↦ x } }\nƒ main() → u64 ! ∅ { pick(E::P(1u64, 2u64)) *% 1000u64 +% pick(E::Q(3u64, 4u64)) }\n";
    assert_eq!(value(src), "1004");
    // lồng trong biến thể, có thêm biến bind ngoài or
    let src = "⊔ E { P(u64, u64), Q(u64, u64) }\n⊔ Box2 { Full(E, u64), Empty }\nƒ pick(w: Box2) → u64 ! ∅ { ⌥ w { Box2::Full(E::P(x, _) | E::Q(_, x), y) ↦ x *% 100u64 +% y, Box2::Empty ↦ 0u64 } }\nƒ main() → u64 ! ∅ { pick(Box2::Full(E::P(1u64, 2u64), 5u64)) *% 1000u64 +% pick(Box2::Full(E::Q(3u64, 4u64), 6u64)) }\n";
    assert_eq!(value(src), "105406");
}

/// `⟳ x in s` với `s: &![T]` cho `x: &!T`: ghi qua `x` được nhận và thấy được sau vòng.
#[test]
fn a_loop_over_a_unique_slice_writes_through() {
    let src = "ƒ inc(s: &![u64]) ! ∅ { ⟳ x in s { *x ← *x +% 1u64; } }\nƒ main() → u64 ! ∅ { μa ≔ [1u64, 2u64]; inc(&!a); a[0] *% 10u64 +% a[1] }\n";
    assert_eq!(value(src), "23");
}

/// Sau một nhánh có guard, bind không `Copy` ở chỗ khác KHÔNG bị đòi `Copy`.
#[test]
fn a_guarded_arm_does_not_constrain_later_bindings() {
    let src = "▢ R { id: u64 }\n⊔ E { A(R), N }\nƒ f(k: u64, e: E) → u64 ! ∅ {\n  a ≔ ⌥ k { n ⎇ n > 3u64 ↦ { inner ≔ E::A(R { id: 1u64 }); ⌥ inner { E::A(r) ↦ r.id, E::N ↦ 0u64 } }, _ ↦ 0u64 };\n  ⌥ e { E::A(r) ↦ a +% r.id, E::N ↦ a }\n}\nƒ main() → u64 ! ∅ { f(9u64, E::A(R { id: 5u64 })) }\n";
    assert_eq!(value(src), "6");
}

/// Đường dẫn tới hằng chỉ là mẫu khi ở edition 2 và không có đối số.
#[test]
fn a_constant_path_is_a_pattern_only_without_arguments_in_edition_2() {
    let m = "▦ m { ◈ □ K: u64 ≔ 1u64; }\nƒ f(x: u64) → u64 ! ∅ { ⌥ x { m::K ↦ 1u64, _ ↦ 2u64 } }\nƒ main() → u64 ! ∅ { f(1u64) }\n";
    assert_eq!(value(m), "1");
    rejected(m, 1);
    let args = "□ K: u64 ≔ 1u64;\nƒ f(x: u64) → u64 ! ∅ { ⌥ x { K(y) ↦ 1u64, _ ↦ 2u64 } }\nƒ main() → u64 ! ∅ { f(1u64) }\n";
    rejected(args, 2);
}

/// `□ C: ty ≔ expr` dùng làm mẫu: khớp đúng giá trị `lit`, không khớp `other`.
fn const_matches(decls: &str, ty: &str, lit: &str, other: &str) {
    let src = format!(
        "{decls}\nƒ f(x: {ty}) → u64 ! ∅ {{ ⌥ x {{ C ↦ 1u64, _ ↦ 2u64 }} }}\nƒ main() → u64 ! ∅ {{ f({lit}) *% 10u64 +% f({other}) }}\n"
    );
    assert_eq!(value(&src), "12", "{src}");
}

fn const_unusable(decls: &str, ty: &str) {
    let src = format!(
        "{decls}\nƒ f(x: {ty}) → u64 ! ∅ {{ ⌥ x {{ C ↦ 1u64, _ ↦ 2u64 }} }}\nƒ main() ! ∅ {{ }}\n"
    );
    let codes = rejected(&src, 2);
    assert!(codes.iter().any(|c| c == "E0324"), "{codes:?}\n{src}");
}

#[test]
fn constant_values_at_the_edges_of_their_types() {
    const_matches("□ C: u8 ≔ 0u8;", "u8", "0u8", "1u8");
    const_matches("□ C: i8 ≔ 126i8 + 1i8;", "i8", "127i8", "-128i8");
    const_matches("□ C: i8 ≔ -127i8 - 1i8;", "i8", "-128i8", "127i8");
    const_matches("□ C: u8 ≔ 250u8 + 5u8;", "u8", "255u8", "0u8");
    const_matches("□ C: u64 ≔ 10u64 - 3u64;", "u64", "7u64", "13u64");
    const_matches("□ C: i64 ≔ 3i64 - 10i64;", "i64", "-7i64", "7i64");
    const_matches(
        "□ C: i128 ≔ 170141183460469231731687303715884105727i128;",
        "i128",
        "170141183460469231731687303715884105727i128",
        "0i128",
    );
    const_matches("□ B: bool ≔ true;\n□ C: bool ≔ B;", "bool", "true", "false");
    const_matches("□ B: char ≔ 'a';\n□ C: char ≔ B;", "char", "'a'", "'b'");
}

#[test]
fn constant_arithmetic_that_leaves_the_type_is_not_a_pattern() {
    const_unusable("□ C: i8 ≔ 127i8 + 1i8;", "i8");
    const_unusable("□ C: i8 ≔ -128i8 - 1i8;", "i8");
    const_unusable("□ C: u8 ≔ 255u8 + 1u8;", "u8");
    const_unusable("□ C: u8 ≔ 1u8 - 2u8;", "u8");
    // hiệu hai literal `u128` vượt `i128`: biểu thức được tính trong `i128`, nên không dùng được
    const_unusable(
        "□ C: u128 ≔ 170141183460469231731687303715884105733u128 - 170141183460469231731687303715884105728u128;",
        "u128",
    );
}

/// Chuỗi hằng nhắc nhau: số nguyên theo được 31 bước đường dẫn, `bool` 32; quá thì E0324.
#[test]
fn a_chain_of_constants_is_followed_to_a_fixed_depth_only() {
    for (ty, first, other, longest) in [("u64", "5u64", "6u64", 31), ("bool", "true", "false", 32)]
    {
        let chain = |n: usize| {
            let mut d = format!("□ C0: {ty} ≔ {first};\n");
            for i in 1..n {
                d += &format!("□ C{i}: {ty} ≔ C{};\n", i - 1);
            }
            d + &format!("□ C: {ty} ≔ C{};", n - 1)
        };
        const_matches(&chain(longest), ty, first, other);
        const_unusable(&chain(longest + 1), ty);
    }
}

/// Or-pattern KHÔNG bind: guard chạy đúng một lần dù giá trị khớp cả hai vế chồng nhau.
#[test]
fn a_guard_after_an_or_pattern_without_bindings_runs_once() {
    let src = "■ N: Atomic<u64> ≔ Atomic::new(0u64);\nƒ no() → bool ! ∅ { N.fetch_add(1u64, AtomicOrdering::SeqCst); false }\nƒ main() → u64 ! ∅ { r ≔ ⌥ 2u64 { 1u64..=3u64 | 2u64..=4u64 ⎇ no() ↦ 1u64, _ ↦ 2u64 }; r *% 10u64 +% N.load(AtomicOrdering::SeqCst) }\n";
    assert_eq!(value(src), "21");
}

/// Sau một `⌥` có guard, phân rã `▢` bind trường không `Copy` vẫn được nhận.
#[test]
fn a_guarded_match_does_not_leak_into_a_later_destructuring() {
    let src = "▢ R { id: u64 }\n▢ W { r: R }\nƒ main() → u64 ! ∅ {\n  a ≔ ⌥ 5u64 { n ⎇ n > 3u64 ↦ n, _ ↦ 0u64 };\n  W { r } ≔ W { r: R { id: a } };\n  r.id\n}\n";
    assert_eq!(value(src), "5");
}
