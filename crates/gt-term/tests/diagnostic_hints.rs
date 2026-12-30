//! Thông báo E0701/E0702/E0703 nêu đúng nguyên nhân và một cách viết lại ĐÃ KIỂM là qua. Không đổi việc nhận hay bác.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_kernel::CertifiedProver;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

fn diags(f: &str) -> Vec<(String, String)> {
    let src = format!("{f}\nƒ main() ! ∅ {{ }}\n");
    let (t, m) = common::mir(&src);
    assert!(
        m.report.diagnostics.is_empty(),
        "{:?}\n{src}",
        common::mir_codes(&m)
    );
    let info = build_prog_info(&t, &m);
    let mut prover = CertifiedProver::new(ZoneProver::new(24));
    prover.require_kernel = true;
    check_termination(&t, &m, &info, &mut prover)
        .report
        .diagnostics
        .iter()
        .map(|d| (d.code.as_str().to_string(), d.message.clone()))
        .collect()
}

fn rejected_with(f: &str, code: &str, hint: &str) {
    let d = diags(f);
    assert!(
        d.iter().any(|(c, m)| c == code && m.contains(hint)),
        "thiếu `{hint}`: {d:?}\n{f}"
    );
}

fn accepted(f: &str) {
    assert_eq!(diags(f), Vec::new(), "{f}");
}

const DECLS: &str = "ƒ f(n: u64, m: u64) ! ∅ { μi ≔ 0u64; μj ≔ 0u64;";

#[test]
fn a_disjunction_is_named_and_both_rewrites_pass() {
    let merge = "⎇ i < n { i ← i + 1u64; } ⇝ { j ← j + 1u64; }";
    rejected_with(
        &format!("{DECLS} ⟳ i < n ∨ j ≠ m {{ {merge} }} }}"),
        "E0701",
        "`∨`",
    );
    rejected_with(
        &format!(
            "{DECLS} ⟳ i < n ∨ j < m ↓ (n - i) + (m - j) {{ ⎇ i < n {{ i ← i + 1u64; }} }} }}"
        ),
        "E0702",
        "`∨`",
    );
    accepted(&format!(
        "{DECLS} ⟳ i < n ∨ j < m ↓ (n - i) + (m - j) {{ {merge} }} }}"
    ));
    accepted(&format!(
        "{DECLS} ⟳ i < n {{ i ← i + 1u64; }} ⟳ j < m {{ j ← j + 1u64; }} }}"
    ));
}

#[test]
fn an_inequality_is_named_and_both_rewrites_pass() {
    let head = "ƒ f(n: u64) ! ∅ { μi ≔ 0u64;";
    rejected_with(
        &format!("{head} ⟳ i ≠ n {{ i ← i + 1u64; }} }}"),
        "E0701",
        "`≠`",
    );
    accepted(&format!("{head} ⟳ i < n {{ i ← i + 1u64; }} }}"));
    accepted(&format!("{head} ⟳ i ≠ n ↓ n - i {{ i ← i + 1u64; }} }}"));
}

#[test]
fn an_unproved_inferred_variant_says_what_every_path_must_do() {
    rejected_with(
        "ƒ f(n: u64) ! ∅ { μi ≔ 0u64; ⟳ i < n { ⎇ i > 3u64 { i ← i + 1u64; } } }",
        "E0701",
        "`⊡`",
    );
}

#[test]
fn a_missing_recursion_variant_shows_where_to_write_it() {
    rejected_with("ƒ f(n: u64) ! ∅ { f(n); }", "E0703", "! ∅ ↓ n");
    accepted("ƒ f(n: u64) ! ∅ ↓ n { ⎇ n > 0u64 { f(n - 1u64); } }");
}

// chỉ được nói "đã thử tách đường vào" khi đã thật sự thử
#[test]
fn the_disjunction_hint_does_not_claim_an_attempt_that_never_ran() {
    let merge = "⎇ i < n { i ← i + 1u64; } ⇝ { j ← j + 1u64; }";
    rejected_with(
        &format!("{DECLS} ⟳ i < n ∨ j < m ↓ n - i {{ {merge} }} }}"),
        "E0702",
        "đã thử chứng minh riêng",
    );
    // vòng lồng trong thân: không tách
    let nested = format!(
        "{DECLS} ⟳ i < n ∨ j < m ↓ (n - i) + (m - j) {{ {merge} μt ≔ 0u64; ⟳ t < n {{ t ← t + 1u64; }} }} }}"
    );
    let d = diags(&nested);
    assert!(
        d.iter()
            .any(|(c, m)| c == "E0702" && m.contains("`∨`") && !m.contains("đã thử")),
        "{d:?}"
    );
}

const FUEL: &str = "μfuel ≔ 100000u64; ⟳ (…) ∧ fuel > 0u64 ↓ fuel";

#[test]
fn a_loop_with_nothing_to_count_is_told_about_fuel_and_the_rewrite_passes() {
    let link = "i ← e.unwrap(); ⎇ i < n { e ← Some(i); } ⇝ { e ← None; }";
    let head = "ƒ f(n: u64, start: Option<u64>) ! {abort} { μe ≔ start; μi ≔ 0u64;";
    rejected_with(
        &format!("{head} ⟳ e.is_some() {{ {link} }} }}"),
        "E0701",
        FUEL,
    );
    accepted(&format!(
        "{head} μfuel ≔ 100000u64; ⟳ (e.is_some()) ∧ fuel > 0u64 ↓ fuel {{ {link} fuel ← fuel - 1u64; }} core::fuel_left(fuel); }}"
    ));
    // ứng viên có mà không giảm: cùng lời nhắc
    rejected_with(
        &format!("{DECLS} ⟳ i < n {{ ⎇ m > 0u64 {{ i ← i + 1u64; }} }} }}"),
        "E0701",
        FUEL,
    );
}

#[test]
fn a_product_in_the_condition_suggests_a_linear_bound_and_the_rewrite_passes() {
    let body = "d ← d + 1u64;";
    let head = "ƒ f(n: u64) ! ∅ ⊳ n < 1000000u64 { μd ≔ 2u64;";
    let hint = "thêm một cận tuyến tính vào điều kiện";
    rejected_with(
        &format!("{head} ⟳ d * d <= n ↓ n - d {{ {body} }} }}"),
        "E0702",
        hint,
    );
    rejected_with(
        &format!("{head} ⟳ d * d <= n {{ {body} }} }}"),
        "E0701",
        hint,
    );
    accepted(&format!(
        "{head} ⟳ d <= n ∧ d * d <= n ↓ n - d {{ {body} }} }}"
    ));
    accepted(&format!("{head} ⟳ d <= n ∧ d * d <= n {{ {body} }} }}"));
}

#[test]
fn a_computed_bound_is_told_to_be_named_before_the_loop_and_the_rewrite_passes() {
    let head = "ƒ f(n: u32, k: u32) ! ∅ ⊳ n <= 10000u32 ⊳ k <= 100u32 { μi ≔ 0u32;";
    let body = "i ← i + 1u32;";
    let hint = "đặt `m ≔ <vế đó>;` trước vòng";
    for bound in ["n + k", "2u32 * n", "n - k", "3u32 * k"] {
        rejected_with(
            &format!("{head} ⟳ i < {bound} {{ {body} }} }}"),
            "E0701",
            hint,
        );
        accepted(&format!("{head} m ≔ {bound}; ⟳ i < m {{ {body} }} }}"));
    }
    rejected_with(
        &format!("{head} ⟳ i < n + k ↓ 100000u32 - i {{ {body} }} }}"),
        "E0702",
        hint,
    );
}

#[test]
fn a_counter_inside_the_computed_side_is_told_to_move_the_rest_across_and_the_rewrite_passes() {
    let head = "ƒ f(n: u32, k: u32) ! ∅ { μi ≔ 0u32;";
    let body = "i ← i + 1u32;";
    rejected_with(
        &format!("{head} ⟳ i + (k % 7u32) <= n {{ {body} }} }}"),
        "E0701",
        "kiểm `k <= n`, đặt `m ≔ n - k;` trước vòng rồi viết `i <= m`",
    );
    accepted(&format!(
        "{head} r ≔ k % 7u32; ⎇ r <= n {{ m ≔ n - r; ⟳ i <= m {{ {body} }} }} }}"
    ));
}

#[test]
fn a_continue_after_an_inner_loop_is_pointed_at_and_the_rewrite_passes() {
    let head = "ƒ f(n: u64, c: u64) ! ∅ ⊳ n < 1000u64 { μi ≔ 0u64;";
    let inner = "⟳ i < n ∧ i < c { i ← i + 1u64; }";
    let hint = "kể cả khi vòng con chạy 0 lượt";
    rejected_with(
        &format!("{head} ⟳ i < n {{ ⎇ c > 0u64 {{ {inner} ⊡; }} i ← i + 1u64; }} }}"),
        "E0701",
        hint,
    );
    accepted(&format!(
        "{head} ⟳ i < n {{ ⎇ c > 0u64 {{ i ← i + 1u64; {inner} ⊡; }} i ← i + 1u64; }} }}"
    ));
}

#[test]
fn a_vec_length_in_the_measure_is_told_to_count_and_the_rewrite_passes() {
    let head = "ƒ f(v: &!Vec<u64>) ! {mem} {";
    let hint = "không đọc được của `Vec`";
    rejected_with(
        &format!("{head} ⟳ v.len() < 9usize ↓ 9usize - v.len() {{ v.push(1u64); }} }}"),
        "E0702",
        hint,
    );
    accepted(&format!(
        "{head} μn ≔ v.len(); ⟳ n < 9usize ↓ 9usize - n {{ v.push(1u64); n ← n + 1usize; }} }}"
    ));
}

/// Đã viết `↓` mà bị E0702 thì không được báo thêm E0703 "thiếu biến thể `↓`".
#[test]
fn a_rejected_variant_is_not_also_reported_as_missing() {
    let d = diags("ƒ f(n: u32) → u32 ! ∅ ↓ n * n { ⎇ n == 0u32 { 0u32 } ⇝ { f(n - 1u32) } }");
    let codes: Vec<&str> = d.iter().map(|(c, _)| c.as_str()).collect();
    assert_eq!(codes, ["E0702"], "{d:?}");
    // hàm cùng chu trình mà thật sự không viết `↓` thì vẫn phải bị báo
    let d = diags(
        "ƒ f(n: u32) → u32 ! ∅ ↓ n * n { ⎇ n == 0u32 { 0u32 } ⇝ { g(n - 1u32) } }\nƒ g(n: u32) → u32 ! ∅ { f(n) }",
    );
    let codes: Vec<&str> = d.iter().map(|(c, _)| c.as_str()).collect();
    assert_eq!(codes, ["E0702", "E0703"], "{d:?}");
    assert!(d[1].1.contains("`main::g`"), "{d:?}");
}

#[test]
fn an_infinite_loop_with_a_variant_still_needs_the_div_effect() {
    rejected_with(
        "ƒ f(n: u32) ! ∅ { μi ≔ n; ⟳ ↓ i { ⎇ i == 0u32 { ⊠; } i ← i - 1u32; } }",
        "E0701",
        "cần hiệu ứng `div`",
    );
    // lối viết lại bằng nhiên liệu trong lời nhắc phải biên dịch được
    rejected_with(
        "ƒ f(n: u32) ! ∅ { μi ≔ n; ⟳ ↓ i { ⎇ i == 0u32 { ⊠; } i ← i - 1u32; } }",
        "E0701",
        "core::fuel_left(fuel);",
    );
    accepted(
        "ƒ f(n: u32) ! ∅ { μi ≔ n; μfuel ≔ 100000u64; ⟳ fuel > 0u64 ↓ fuel { ⎇ i == 0u32 { ⊠; } i ← i - 1u32; fuel ← fuel - 1u64; } core::fuel_left(fuel); }",
    );
    // gợi ý của lời báo phải biên dịch được
    accepted("ƒ f(n: u32) ! {div} { μi ≔ n; ⟳ ↓ i { ⎇ i == 0u32 { ⊠; } i ← i - 1u32; } }");
}

#[test]
fn an_element_write_that_hides_the_length_is_named_and_the_rewrite_passes() {
    let head = "ƒ f(a: &![u32]) ! ∅ { μi ≔ 0usize;";
    let inner = |n: &str| {
        format!(
            "μj ≔ 0usize; ⟳ j < {n} {{ ⎇ j < a.len() {{ a[j] ← 1u32; }} j ← j + 1usize; }} i ← i + 1usize;"
        )
    };
    rejected_with(
        &format!("{head} ⟳ i < a.len() {{ {} }} }}", inner("a.len()")),
        "E0701",
        "đặt `n ≔ a.len();` trước vòng",
    );
    accepted(&format!(
        "{head} n ≔ a.len(); ⟳ i < n {{ {} }} }}",
        inner("n")
    ));
    // `len` riêng của struct đọc trường bị ghi thì lưu trước vòng là SAI: không nhắc
    let d = diags(
        "▢ Q { n: usize }\n⊐ Q { ƒ len(&self) → usize ! ∅ { self.n } }\nƒ f(q: &!Q) ! ∅ { μi ≔ 0usize; ⟳ i < q.len() { q.n ← q.n +% 1usize; i ← i +% 1usize; } }",
    );
    assert!(
        d.iter()
            .all(|(_, m)| !m.contains("trước vòng rồi so với `n`")),
        "{d:?}"
    );
    // không ghi phần tử thì không nhắc
    let d = diags("ƒ f(a: &![u32]) ! ∅ { μi ≔ 0usize; ⟳ i < a.len() { i ← i +% 2usize; } }");
    assert!(
        d.iter()
            .all(|(_, m)| !m.contains("trước vòng rồi so với `n`")),
        "{d:?}"
    );
}

#[test]
fn a_loop_counter_read_through_a_reference_is_named_and_the_rewrite_passes() {
    rejected_with(
        "ƒ f(b: &[u8], p: &!usize) ! ∅ { ⟳ *p < b.len() { *p ← *p + 1usize; } }",
        "E0701",
        "chép ra biến `μi ≔ *p;`",
    );
    accepted(
        "ƒ f(b: &[u8], p: &!usize) ! ∅ { μi ≔ *p; ⟳ i < b.len() { i ← i + 1usize; } *p ← i; }",
    );
    // phép nhân trong điều kiện không phải giải tham chiếu
    let d = diags("ƒ f(n: u32) ! ∅ { μi ≔ 0u32; ⟳ i *% 2u32 < n { i ← i +% 1u32; } }");
    assert!(d.iter().all(|(_, m)| !m.contains("chép ra biến")), "{d:?}");
}

#[test]
fn a_loop_that_drains_a_vec_is_shown_the_counted_form() {
    let head = "ƒ f<'a>(v: &!Vec<'a, u8>) ! ∅ {";
    rejected_with(
        &format!("{head} ⟳ v.len() > 0usize {{ n ≔ v.len(); v.truncate(n); }} }}"),
        "E0701",
        "`μn ≔ v.len(); ⟳ n > 0usize ↓ n {",
    );
    accepted(&format!(
        "{head} μn ≔ v.len(); ⟳ n > 0usize ↓ n {{ v.truncate(n - 1usize); n ← n - 1usize; }} }}"
    ));
    // lát không phải `Vec`; `len` riêng của struct cũng không
    let d = diags(
        "▢ Q { n: usize }\n⊐ Q { ƒ len(&self) → usize ! ∅ { self.n } }\nƒ f(q: &Q) ! ∅ { ⟳ q.len() > 0usize { } }",
    );
    assert!(!d.is_empty(), "ca này phải đỏ mới thử được lời nhắc");
    assert!(d.iter().all(|(_, m)| !m.contains("↓ n {")), "{d:?}");
}

#[test]
fn a_fill_loop_is_told_to_use_a_range_and_the_rewrite_passes() {
    let head = "ƒ f(v: &!Vec<u64>, n: usize) ! {mem} {";
    let hint = "vòng nạp `v` tới đủ số phần tử";
    for cond in ["v.len() < n", "n > v.len()"] {
        rejected_with(
            &format!("{head} ⟳ {cond} {{ v.push(1u64); }} }}"),
            "E0701",
            hint,
        );
    }
    // cách viết lại trong lời nhắc: điền tiếp từ độ dài hiện có
    accepted(&format!("{head} ⟳ k in v.len()..n {{ v.push(1u64); }} }}"));
    accepted(&format!("{head} ⟳ k in v.len()..=n {{ v.push(1u64); }} }}"));
    // còn điều kiện khác thì không gợi ý khoảng, vì sẽ làm rơi điều kiện đó
    let d = diags(&format!(
        "{head} μgo ≔ true; ⟳ v.len() < n ∧ go {{ v.push(1u64); go ← false; }} }}"
    ));
    assert!(d.iter().all(|(_, m)| !m.contains("vòng nạp")), "{d:?}");
    // rút `Vec` thì không nhận lời nhắc nạp
    let d = diags(&format!("{head} ⟳ v.len() > n {{ v.push(1u64); }} }}"));
    assert!(d.iter().all(|(_, m)| !m.contains("vòng nạp")), "{d:?}");
}
