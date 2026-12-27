//! FB-SCALEVAR-1 / ADR-M8-20: `c := k·i + c0; … i ← c` với `c` là biến KHẢ BIẾN. Miền quan hệ quên `c` vì hệ số 2 nên mất `c − i ≥ 1`,
//! dù `i ← 2·i + 1` viết thẳng và `c ≔ 2·i + 1` bất biến đều được nhận.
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

fn body(ty: &str, start: &str, stmts: &str) -> String {
    format!("ƒ f(n: {ty}, x: bool) ! ∅ {{ μi ≔ {start}; ⟳ i < n ↓ n - i {{ {stmts} }} }}")
}

#[test]
fn a_scaled_step_through_a_mutable_variable_is_accepted() {
    for stmts in [
        "μc ≔ 2usize * i + 1usize; i ← c;",
        "μc ≔ i * 2usize + 1usize; i ← c;",
        "μc ≔ i + i + 1usize; i ← c;",
        "μc ≔ 3usize * i + 2usize; i ← c;",
        "μc ≔ 2usize * i + 1usize; ⎇ x { c ← c + 1usize; } i ← c;",
        "μc ≔ 2usize * i + 1usize; ⎇ x { i ← c; } ⇝ { ⊠; }",
    ] {
        accepted(&body("usize", "0usize", stmts));
    }
}

#[test]
fn a_heap_sift_down_with_the_index_bound_in_the_guard_is_accepted() {
    accepted(
        "ƒ f(n: usize, x: bool) ! ∅ { μi ≔ 0usize; ⟳ i < n ∧ 2usize * i + 1usize < n { \
         μc ≔ 2usize * i + 1usize; ⎇ c + 1usize < n ∧ x { c ← c + 1usize; } ⎇ x { i ← c; } ⇝ { ⊠; } } }",
    );
}

#[test]
fn a_scaled_step_that_can_stand_still_is_still_rejected() {
    // 2·i = i khi i = 0
    rejected(&body("usize", "0usize", "μc ≔ 2usize * i; i ← c;"), "E0702");
    // có dấu: i = −1 cho 2·i + 1 = i
    rejected(
        &body("i64", "-1i64", "μc ≔ 2i64 * i + 1i64; i ← c;"),
        "E0702",
    );
    // quấn vòng không phải phép nhân toán học
    rejected(
        &body("usize", "0usize", "μc ≔ 2usize *% i +% 1usize; i ← c;"),
        "E0702",
    );
    // `c` bị gán lại sau đó thì quan hệ cũ phải mất
    rejected(
        &body(
            "usize",
            "0usize",
            "μc ≔ 2usize * i + 1usize; ⎇ x { c ← 0usize; } i ← c;",
        ),
        "E0702",
    );
    // nhân từ biến KHÁC không nói gì về `i`
    rejected(
        &body(
            "usize",
            "0usize",
            "μj ≔ 0usize; μc ≔ 2usize * j + 1usize; i ← c;",
        ),
        "E0702",
    );
}
