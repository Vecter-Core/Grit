//! ADR-M8-28: đường đặt cờ làm điều kiện vòng SAI thì rời vòng ở lần kiểm kế, không cần làm biến thể giảm.
use gt_driver::{Options, check};
use gt_resolve::SourceInput;

fn codes(text: &str) -> Vec<String> {
    check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: format!("{text}\nƒ main() ! ∅ {{ }}\n"),
        }],
        &Options::default(),
    )
    .expect("đầu vào hợp lệ")
    .report
    .diagnostics
    .iter()
    .filter(|d| d.code.as_str().starts_with('E'))
    .map(|d| d.code.as_str().to_string())
    .collect()
}

/// Vòng `⟳ <cond> { <body> }` trên `i < n`, với cờ `done` bắt đầu `false`.
fn loop_codes(cond: &str, body: &str) -> Vec<String> {
    codes(&format!(
        "ƒ f(n: u32) → u32 ! ∅ {{\n μi ≔ 0u32; μdone ≔ false;\n ⟳ {cond} {{\n  {body}\n }}\n i\n}}"
    ))
}

#[test]
fn a_binary_search_with_a_found_flag_is_accepted_adr_m8_28() {
    let c = codes(
        "ƒ find(a: &[u32], x: u32) → bool ! ∅ {\n μlo ≔ 0usize; μhi ≔ a.len(); μfound ≔ false;\n ⟳ lo < hi ∧ ¬found ↓ hi - lo {\n  mid ≔ lo + (hi - lo) / 2usize;\n  ⎇ a[mid] == x { found ← true; } ⇝ ⎇ a[mid] < x { lo ← mid + 1usize; } ⇝ { hi ← mid; }\n }\n found\n}",
    );
    assert_eq!(c, Vec::<String>::new());
}

#[test]
fn a_path_that_ends_the_loop_by_its_flag_needs_no_progress_adr_m8_28() {
    for (cond, body) in [
        (
            "¬done ∧ i < n",
            "⎇ i == 5u32 { done ← true; } ⇝ { i ← i + 1u32; }",
        ),
        (
            "i < n ∧ ¬done",
            "⎇ i == 5u32 { done ← true; } ⇝ { i ← i + 1u32; }",
        ),
        (
            "i < n ∧ ¬done",
            "⎇ i == 5u32 { done ← true; } ⇝ ⎇ i == 7u32 { done ← true; } ⇝ { i ← i + 1u32; }",
        ),
    ] {
        assert_eq!(
            loop_codes(cond, body),
            Vec::<String>::new(),
            "{cond} {body}"
        );
    }
    // cờ `run` đặt `false`
    let c = codes(
        "ƒ f(n: u32) → u32 ! ∅ {\n μi ≔ 0u32; μrun ≔ true;\n ⟳ run ∧ i < n { ⎇ i == 5u32 { run ← false; } ⇝ { i ← i + 1u32; } }\n i\n}",
    );
    assert_eq!(c, Vec::<String>::new());
}

// mọi vòng dưới đây treo thật
#[test]
fn loops_whose_flag_does_not_surely_end_them_stay_rejected_adr_m8_28() {
    for (cond, body) in [
        // cờ bị đặt lại trước lần kiểm kế
        (
            "¬done ∧ i < n",
            "⎇ i == 5u32 { done ← true; } ⇝ { i ← i + 1u32; } done ← false;",
        ),
        // `∨`: cờ không đủ làm điều kiện sai
        (
            "¬done ∨ i < n",
            "⎇ i == 5u32 { done ← true; } ⇝ { i ← i + 1u32; }",
        ),
        // cờ không nằm trong điều kiện
        ("i < n", "⎇ i == 5u32 { done ← true; } ⇝ { i ← i + 1u32; }"),
        // cờ đặt sai chiều
        (
            "¬done ∧ i < n",
            "⎇ i == 5u32 { done ← false; } ⇝ { i ← i + 1u32; }",
        ),
        // đường còn lại không tiến
        (
            "¬done ∧ i < n",
            "⎇ i == 5u32 { done ← true; } ⇝ { done ← false; }",
        ),
        // hằng bị ghi đè bằng giá trị không biết trên cùng đường
        (
            "¬done ∧ i < n",
            "⎇ i == 5u32 { done ← true; done ← n == 9u32; } ⇝ { i ← i + 1u32; }",
        ),
        // giá trị cờ không phải hằng
        (
            "¬done ∧ i < n",
            "⎇ i == 5u32 { done ← i == 9u32; } ⇝ { i ← i + 1u32; }",
        ),
        // cờ bị sửa qua `&!`
        (
            "¬done ∧ i < n",
            "⎇ i == 5u32 { done ← true; clear(&!done); } ⇝ { i ← i + 1u32; }",
        ),
        // đường đặt cờ quay lại thân (cờ không ở điều kiện), rồi cờ bị tính lại: bản chép không được nhảy về khối gốc giữa thân
        (
            "i < n",
            "done ← n == 9u32; ⎇ n > 0u32 { done ← true; } ⇝ { i ← i + 1u32; }",
        ),
        // cờ đúng trên đường đó nhưng vế kia của `∨` vẫn giữ vòng chạy
        (
            "(¬done ∨ i == 5u32) ∧ i < n",
            "⎇ i == 5u32 { done ← true; } ⇝ { i ← i + 1u32; }",
        ),
    ] {
        let text = format!(
            "ƒ clear(b: &!bool) ! ∅ {{ *b ← false; }}\nƒ f(n: u32) → u32 ! ∅ {{\n μi ≔ 0u32; μdone ≔ false;\n ⟳ {cond} {{\n  {body}\n }}\n i\n}}"
        );
        let c = codes(&text);
        assert!(
            c.iter().any(|x| x.starts_with("E07")),
            "nhận sai: {cond} {body} {c:?}"
        );
    }
}

#[test]
fn a_flag_that_only_ends_an_inner_loop_does_not_help_the_outer_one_adr_m8_28() {
    let c = codes(
        "ƒ f(n: u32) → u32 ! ∅ {\n μi ≔ 0u32;\n ⟳ i < n {\n  μdone ≔ false;\n  ⟳ ¬done { done ← true; }\n  ⎇ i == 5u32 { } ⇝ { i ← i + 1u32; }\n }\n i\n}",
    );
    assert!(c.iter().any(|x| x.starts_with("E07")), "{c:?}");
}

// đọc chéo: nới luật "còn quay lại thân thì bỏ bản chép" sẽ nhận vòng này (x = 0 lặp mãi)
#[test]
fn a_flag_path_that_reenters_the_body_is_not_copied_out_adr_m8_28() {
    let c = codes(
        "ƒ f(n: u32, x: u32) → u32 ! ∅ {\n μi ≔ 0u32; μg ≔ false;\n ⟳ i < n ↓ n - i { g ← x > 0u32; ⎇ g { i ← i + 1u32; } ⇝ { g ← true; } }\n i\n}",
    );
    assert!(c.iter().any(|x| x == "E0702"), "{c:?}");
}

// Chuỗi trạng thái cờ dài (bộ đếm 16 bit bằng cờ `bool` trong một vòng con): bản chép phải dừng ở trần, không đệ quy tới tràn ngăn xếp.
#[test]
fn a_long_chain_of_flag_states_does_not_overflow_the_stack_adr_m8_28() {
    let k = 16;
    let flags =
        |f: &dyn Fn(usize) -> String, sep: &str| (0..k).map(f).collect::<Vec<_>>().join(sep);
    let decl = flags(&|j| format!("μf{j} ≔ false; "), "");
    let reset = flags(&|j| format!("f{j} ← false; "), "");
    let cond = flags(&|j| format!("¬f{j}"), " ∨ ");
    let step = flags(
        &|j| format!("⎇ g {{ ⎇ f{j} {{ f{j} ← false; }} ⇝ {{ f{j} ← true; g ← false; }} }} "),
        "",
    );
    let c = codes(&format!(
        "ƒ f(n: u32) → u32 ! ∅ {{ μi ≔ 0u32; μg ≔ false; {decl}⟳ i < n ↓ n - i {{ {reset}⟳ {cond} {{ g ← true; {step}}} ⎇ n > 5u32 {{ i ← i + 1u32; }} }} i }}"
    ));
    assert!(c.contains(&"E0702".to_string()), "{c:?}");
}

// Hai chương trình này được nhận; chúng giết đột biến `flag_exit.rs` mà bộ test trước đó để sống: bỏ câu "đã qua đầu vòng thì
// thôi" (`if passed`), và đảo `x != cut` trong phép tìm vòng tự nhiên.
#[test]
fn a_flag_set_after_progress_still_leaves_the_loop_adr_m8_28() {
    let c = codes(
        "ƒ g(p: u64) → u64 ! ∅ { μi ≔ 0u64; μf0 ≔ false; μf1 ≔ false; ⟳ ¬f0 ∧ i < 6u64 { ⎇ f1 { f0 ← true; } ⇝ { i ← i + 1u64; f1 ← true; } } i }",
    );
    assert_eq!(c, Vec::<String>::new());
    let c = codes(
        "ƒ g(p: u64) → u64 ! ∅ { μi ≔ 0u64; μo ≔ 0u64; μf0 ≔ false; μf1 ≔ false; ⟳ o < 3u64 { ⟳ ¬f0 ∧ i < 6u64 { ⎇ ¬f1 { f0 ← true; f1 ← f0; } ⇝ { i ← i + 1u64; } } o ← o + 1u64; } i + o }",
    );
    assert_eq!(c, Vec::<String>::new());
}
