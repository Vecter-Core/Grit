//! Đo lại đột biến M8 (2026-12-24, `docs/MUT_GT_TERM_M8.md`): giết đột biến `gt-term` còn sống. Mỗi ca khẳng định phán quyết suy từ
//! semantics §21 (đệ quy/vòng lặp không chứng minh được dừng ⇒ ĐỎ; chương trình dừng hiển nhiên trong phân mảnh hỗ trợ ⇒ sạch).
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::{TermOutput, check_termination};

fn run(src: &str) -> TermOutput {
    let (t, m) = common::mir(src);
    assert!(
        m.report.diagnostics.is_empty(),
        "{:?}\n{src}",
        common::mir_codes(&m)
    );
    let info = build_prog_info(&t, &m);
    check_termination(&t, &m, &info, &mut ZoneProver::new(24))
}

fn codes(src: &str) -> Vec<String> {
    run(src)
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect()
}

fn accepted(src: &str) {
    let c = codes(src);
    assert!(c.is_empty(), "kỳ vọng sạch, có {c:?}\n{src}");
}

fn rejected(src: &str, code: &str) {
    let c = codes(src);
    assert!(
        c.iter().any(|x| x == code),
        "kỳ vọng {code}, có {c:?}\n{src}"
    );
}

/// `↓` tường minh phải giảm ở MỌI cạnh lùi, không chỉ một (vòng có `⊡`).
#[test]
fn given_variant_must_decrease_on_every_back_edge() {
    rejected(
        "ƒ f(n: u32, c: bool) → () ! ∅ { μi ≔ 0u32; ⟳ i < n ↓ n - i { ⎇ c { ⊡; } i ← i + 1; } }",
        "E0702",
    );
    accepted(
        "ƒ f(n: u32, c: bool) → () ! ∅ { μi ≔ 0u32; ⟳ i < n ↓ n - i { ⎇ c { i ← i + 1; ⊡; } i ← i + 1; } }",
    );
}

/// Hàm CÓ `↓` mà đệ quy qua thân hợp đồng của chính nó: cạnh hợp đồng không có nghĩa vụ giảm biến thể ⇒ E0703, cho từng loại cạnh.
#[test]
fn recursion_through_own_contract_is_rejected_even_with_a_variant() {
    // gọi trực tiếp
    rejected(
        "ƒ f(n: u32) → u32 ! ∅ ↓ n ⊳ f(n) > 0u32 { n }\nƒ main() → u32 ! ∅ { f(1u32) }\n",
        "E0703",
    );
    // hàm dùng làm giá trị trong hợp đồng
    rejected(
        "ƒ app(h: ƒ(u32) → u32 ! ∅) → bool ! ∅ { h(1u32) > 0u32 }\nƒ f(n: u32) → u32 ! ∅ ↓ n ⊳ app(f) { n }\nƒ main() → u32 ! ∅ { f(1u32) }\n",
        "E0703",
    );
    // phương thức trait cụ thể trong hợp đồng
    rejected(
        "⊏ T { ƒ t(&self) → bool ! ∅; }\n▢ S { }\nƒ f(n: u32) → u32 ! ∅ ↓ n ⊳ (S { }).t() { n }\n⊐ T for S { ƒ t(&self) → bool ! ∅ { f(1u32) > 0u32 } }\nƒ main() → u32 ! ∅ { f(1u32) }\n",
        "E0703",
    );
    // phương thức trait chưa cụ thể (hàm generic) trong hợp đồng
    rejected(
        "⊏ T { ƒ t(&self) → bool ! ∅; }\n▢ S { }\nƒ f<U: T>(u: &U, n: u32) → u32 ! ∅ ↓ n ⊳ u.t() { n }\n⊐ T for S { ƒ t(&self) → bool ! ∅ { s ≔ S { }; f(&s, 1u32) > 0u32 } }\nƒ main() → u32 ! ∅ { s ≔ S { }; f(&s, 1u32) }\n",
        "E0703",
    );
    // `drop` người dùng chạy ngầm trong hợp đồng
    rejected(
        "▢ D { v: u32 }\n⊐ Drop for D { ƒ drop(&!self) ! ∅ { x ≔ f(1u32); } }\nƒ mk(n: u32) → bool ! ∅ { d ≔ D { v: n }; true }\nƒ f(n: u32) → u32 ! ∅ ↓ n ⊳ mk(n) { n }\nƒ main() → u32 ! ∅ { f(1u32) }\n",
        "E0703",
    );
}

/// `drop` chạy ngầm là cạnh KHÔNG có đối số để giảm: chu trình qua `Drop` phải ĐỎ kể cả khi mọi lời gọi tường minh đều giảm.
#[test]
fn recursion_through_drop_glue_is_rejected_even_with_variants() {
    rejected(
        "▢ D { v: u32 }\nƒ h(n: u32) → () ! ∅ ↓ n { d ≔ D { v: n }; }\n⊐ Drop for D { ƒ drop(&!self) ! ∅ ↓ 1 { h(0u32); } }\nƒ main() ! ∅ { h(0u32); }\n",
        "E0703",
    );
}

/// Đệ quy trong hàm generic chỉ được gọi từ thân `□` vẫn phải vào đồ thị instance.
#[test]
fn generic_recursion_reached_only_from_a_constant_is_rejected() {
    rejected(
        "ƒ g<T: Copy>(x: T) → u32 ! ∅ { g(x) }\n□ K: u32 ≔ g(1u32);\nƒ main() → u32 ! ∅ { K }\n",
        "E0703",
    );
}

/// Giá trị hằng `□` đưa cho bộ chứng minh phải đúng từng phép tính.
#[test]
fn loop_constants_are_folded_exactly() {
    // 10 − 7 = 3: `i` chạy tới 4 làm `N − i` âm ⇒ đỏ (tính nhầm thành 17 sẽ nhận sai)
    rejected(
        "□ N: u32 ≔ 10u32 - 7u32;\nƒ f() ! ∅ { μi ≔ 0u32; ⟳ i < 5u32 ↓ N - i { i ← i + 1; } }",
        "E0702",
    );
    accepted(
        "□ N: u32 ≔ 10u32 - 7u32;\nƒ f() ! ∅ { μi ≔ 0u32; ⟳ i < 3u32 ↓ N - i { i ← i + 1; } }",
    );
    accepted(
        "□ N: u32 ≔ 1u32 + 2u32;\nƒ f() ! ∅ { μi ≔ 0u32; ⟳ i < 3u32 ↓ N - i { i ← i + 1; } }",
    );
    accepted(
        "□ N: u32 ≔ 2u32 * 3u32;\nƒ f() ! ∅ { μi ≔ 0u32; ⟳ i < 6u32 ↓ N - i { i ← i + 1; } }",
    );
    // giá trị đúng bằng cận dưới của kiểu vẫn dùng được
    accepted("□ Z: u32 ≔ 0u32;\nƒ f() ! ∅ { μi ≔ 5u32; ⟳ i > Z ↓ i - Z { i ← i - 1; } }");
    // tràn kiểu: KHÔNG được coi là số 300
    rejected(
        "□ N: u8 ≔ 200u8 + 100u8;\nƒ f() ! ∅ { μi ≔ 0u8; ⟳ i < 100u8 ↓ N - i { i ← i + 1; } }",
        "E0702",
    );
}

/// Chỉ `xs.len()` được coi là độ dài; phương thức khác của `&[T]` không được mượn sự kiện của `len`.
#[test]
fn only_len_is_read_as_the_slice_length() {
    accepted(
        "ƒ f(xs: &[u8]) ! ∅ { μi ≔ 0; ⟳ i < xs.len() ↓ xs.len() - i { i ← i + 1; } }",
    );
}

/// Cờ bool: ứng viên suy từ phép so sánh gán vào cờ, kể cả qua phủ định.
#[test]
fn flag_loops_are_inferred_for_every_comparison_and_polarity() {
    for (init, step) in [
        ("i < n", "i + 1"),
        ("i <= n", "i + 1"),
        ("¬(i >= n)", "i + 1"),
        ("¬(i > n)", "i + 1"),
    ] {
        accepted(&format!(
            "ƒ f(n: u8) ! ∅ {{ μi ≔ 0u32; m ≔ n as u32; μgo ≔ {}; ⟳ go {{ i ← {step}; go ← {}; }} }}",
            init.replace('n', "m"),
            init.replace('n', "m")
        ));
    }
    for init in ["i > 0u32", "i >= 1u32", "¬(i <= 0u32)", "¬(i < 1u32)"] {
        accepted(&format!(
            "ƒ f(n: u32) ! ∅ {{ μi ≔ n; μgo ≔ {init}; ⟳ go {{ i ← i - 1; go ← {init}; }} }}"
        ));
    }
    for stop in ["i >= n", "i > n", "¬(i < n)", "¬(i <= n)"] {
        accepted(&format!(
            "ƒ f(n: u8) ! ∅ {{ m ≔ n as u32; μi ≔ 0u32; μdone ≔ {s}; ⟳ ¬done {{ i ← i + 1; done ← {s}; }} }}",
            s = stop.replace('n', "m")
        ));
    }
}

/// Hai cờ gán vòng tròn: phép dò phải dừng và vòng vẫn ĐỎ.
#[test]
fn cyclic_flag_assignments_terminate_the_search() {
    rejected(
        "ƒ f() ! ∅ { μa ≔ true; μb ≔ true; ⟳ a { a ← b; b ← a; } }",
        "E0701",
    );
}

/// Vòng không có cạnh lùi và vòng for-in được chấp nhận, cả trong thân `□`.
#[test]
fn loops_without_back_edge_and_for_in_are_accepted() {
    accepted("ƒ g() → bool ! ∅ { true }\nƒ f() ! ∅ { ⟳ g() { ⊠; } }");
    accepted(
        "□ K: u32 ≔ { μs ≔ 0u32; ⟳ i in 0u32..3u32 { s ← s +% i; } s };\nƒ main() → u32 ! ∅ { K }",
    );
    accepted("□ K: u32 ≔ { μs ≔ 1u32; ⟳ { ⊠; } s };\nƒ main() → u32 ! ∅ { K }");
}

/// Không đỏ oan: hằng không chu trình, gọi hàm theo nhiều thứ tự, đệ quy đúng có `↓`, vòng trong phương thức.
#[test]
fn acyclic_constants_calls_variants_and_method_loops_are_accepted() {
    accepted("□ A: u32 ≔ 1u32;\n□ B: u32 ≔ A + 1u32;\nƒ main() → u32 ! ∅ { B }");
    accepted("ƒ a() ! ∅ { }\nƒ b() ! ∅ { a(); }\nƒ c() ! ∅ { b(); a(); }\nƒ d() ! ∅ { c(); b(); }");
    accepted("ƒ d() ! ∅ { c(); b(); }\nƒ c() ! ∅ { b(); a(); }\nƒ b() ! ∅ { a(); }\nƒ a() ! ∅ { }");
    accepted("ƒ f(n: u32) → u32 ! ∅ ↓ n { ⎇ n == 0u32 { 0u32 } ⇝ { f(n - 1u32) } }");
    accepted(
        "▢ S { }\n⊐ S { ƒ f(&self, n: u32) ! ∅ { μi ≔ 0u32; ⟳ i < n { i ← i + 1; } } }\nƒ main() ! ∅ { s ≔ S { }; s.f(3u32); }",
    );
}

/// R8 chỉ được gỡ E0701 của vòng `⟳ cond` không có `↓`: `rankable` và thân/khối của từng vị trí phải đúng.
#[test]
fn e0701_sites_mark_only_conditional_loops_as_rankable() {
    let sites = |src: &str| -> Vec<bool> {
        run(src)
            .e0701_sites
            .iter()
            .map(|s| s.rankable)
            .collect()
    };
    assert_eq!(sites("ƒ f() ! ∅ { ⟳ { } }"), vec![false]);
    assert_eq!(sites("ƒ f() ! ∅ { ⟳ ↓ 1 { } }"), vec![false]);
    assert_eq!(sites("ƒ g() → bool ! ∅ { true }\nƒ f() ! ∅ { ⟳ g() { } }"), vec![true]);
    let src = "ƒ a(n: u32) ! ∅ { μi ≔ 0u32; ⟳ i < n { i ← i + 1; } }\nƒ b(n: u32) ! ∅ { μi ≔ 0u32; ⟳ i < n { } }";
    let (t, m) = common::mir(src);
    let out = run(src);
    assert_eq!(out.e0701_sites.len(), 1);
    assert!(out.e0701_sites[0].rankable);
    let b = m.bodies.iter().find(|b| b.key == "main::b").expect("thân b");
    assert_eq!(out.e0701_sites[0].body, b.node, "{}", t.file_name(b.node));
    assert_eq!((out.loops_checked, out.loops_proved), (2, 1));
}

/// Lời gợi ý chỉ xuất hiện khi đúng nguyên nhân.
#[test]
fn hints_appear_only_when_they_apply() {
    let msg = |src: &str| -> String {
        run(src)
            .report
            .diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect()
    };
    let with_const = msg(
        "□ N: u32 ≔ 3u32;\nƒ f() ! ∅ { μi ≔ 0u32; ⟳ i != N { i ← i + 1; } }",
    );
    assert!(with_const.contains("hằng □"), "{with_const}");
    let without = msg("ƒ f() ! ∅ { μi ≔ 0u32; ⟳ i != 3u32 { i ← i + 1; } }");
    assert!(!without.contains("hằng □"), "{without}");
    let plain = msg("ƒ f() ! ∅ { μi ≔ 0u32; ⟳ i < 3u32 ↓ i { i ← i + 1; } }");
    assert!(!plain.contains("giới hạn của bộ chứng minh"), "{plain}");
}
