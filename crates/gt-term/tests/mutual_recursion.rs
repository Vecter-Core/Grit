//! ADR-M8-01: đệ quy tương hỗ. Trong một chu trình, lời gọi được phép giữ NGUYÊN độ đo (`≤`), miễn mọi chu trình lời gọi có ít nhất một
//! cạnh giảm nghiêm ngặt và độ đo không âm ở mọi cạnh. Không chứng minh được ⇒ đỏ như cũ.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

fn codes(src: &str) -> Vec<String> {
    let (t, m) = common::mir(src);
    assert!(
        m.report.diagnostics.is_empty(),
        "{:?}\n{src}",
        common::mir_codes(&m)
    );
    let info = build_prog_info(&t, &m);
    let o = check_termination(&t, &m, &info, &mut ZoneProver::new(24));
    o.report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect()
}

fn accepted(src: &str) {
    let c = codes(src);
    assert!(c.is_empty(), "kỳ vọng sạch, có {c:?}\n{src}");
}

fn rejected(src: &str) {
    let c = codes(src);
    assert!(
        !c.is_empty() && c.iter().all(|x| x == "E0702"),
        "kỳ vọng E0702, có {c:?}\n{src}"
    );
}

#[test]
fn a_cycle_with_one_strict_edge_is_accepted() {
    accepted(
        "ƒ a(n: u32) → u32 ! ∅ ↓ n { b(n) }\nƒ b(n: u32) → u32 ! ∅ ↓ n { ⎇ n == 0u32 { 0u32 } ⇝ { a(n - 1u32) } }",
    );
    accepted(
        "ƒ a(n: u32) → u32 ! ∅ ↓ n { b(n) }\nƒ b(n: u32) → u32 ! ∅ ↓ n { c(n) }\nƒ c(n: u32) → u32 ! ∅ ↓ n { ⎇ n == 0u32 { 0u32 } ⇝ { a(n - 1u32) } }",
    );
}

/// Bộ phân tích cú pháp đệ quy xuống: `expr → term → factor` giữ nguyên vị trí, chỉ `factor → expr` tiêu một byte.
#[test]
fn a_recursive_descent_parser_is_accepted() {
    accepted(
        "ƒ expr(s: &[u8], i: usize) → usize ! ∅ ↓ s.len() - i { ⎇ i < s.len() { term(s, i) } ⇝ { i } }\nƒ term(s: &[u8], i: usize) → usize ! ∅ ↓ s.len() - i { ⎇ i < s.len() { factor(s, i) } ⇝ { i } }\nƒ factor(s: &[u8], i: usize) → usize ! ∅ ↓ s.len() - i { ⎇ i < s.len() ∧ s[i] == 40u8 { expr(s, i + 1) } ⇝ { i } }",
    );
}

#[test]
fn a_cycle_of_non_decreasing_edges_only_stays_rejected() {
    rejected("ƒ a(n: u32) ! ∅ ↓ n { b(n); }\nƒ b(n: u32) ! ∅ ↓ n { a(n); }");
    rejected(
        "ƒ a(n: u32) ! ∅ ↓ n { b(n); }\nƒ b(n: u32) ! ∅ ↓ n { c(n); }\nƒ c(n: u32) ! ∅ ↓ n { a(n); }",
    );
    // có cạnh giảm, nhưng vẫn còn một chu trình toàn cạnh giữ nguyên
    rejected(
        "ƒ a(n: u32) ! ∅ ↓ n { b(n); }\nƒ b(n: u32) ! ∅ ↓ n { ⎇ n > 0u32 { a(n - 1u32); } a(n); }",
    );
    // tự gọi giữ nguyên độ đo là một chu trình một cạnh
    rejected(
        "ƒ a(n: u32) ! ∅ ↓ n { ⎇ n > 0u32 { b(n - 1u32); } a(n); }\nƒ b(n: u32) ! ∅ ↓ n { a(n); }",
    );
}

#[test]
fn an_increasing_or_unbounded_edge_stays_rejected_despite_other_strict_edges() {
    // một cạnh TĂNG, cạnh kia giảm nhiều hơn: vẫn từ chối (không tính trọng số)
    rejected(
        "ƒ a(n: u32) ! ∅ ↓ n { ⎇ n < 100u32 { b(n + 1u32); } }\nƒ b(n: u32) ! ∅ ↓ n { ⎇ n >= 2u32 { a(n - 2u32); } }",
    );
    // cạnh giữ nguyên nhưng độ đo có thể âm
    rejected(
        "ƒ a(n: i32) ! ∅ ↓ n { b(n); }\nƒ b(n: i32) ! ∅ ↓ n { ⎇ n > 0i32 { a(n - 1i32); } }",
    );
}

/// Hai hàm đo theo tham số khác nhau, và hàm thứ ba ngoài chu trình không bị ảnh hưởng.
#[test]
fn measures_may_use_different_parameters() {
    accepted(
        "ƒ a(k: u32, n: u32) ! ∅ ↓ n { b(n, k); }\nƒ b(m: u32, x: u32) ! ∅ ↓ m { ⎇ m > 0u32 { a(x, m - 1u32); } }\nƒ main() ! ∅ { a(1u32, 9u32); }",
    );
}
