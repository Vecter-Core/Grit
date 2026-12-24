//! ADR-M8-03: vòng lặp tiến bằng một BIẾN hay kết quả hàm (`i ← i + s`). Nhận khi khoảng của bước đủ để `↓` giảm và phép cộng không quấn số;
//! thiếu bằng chứng thì vẫn E0702.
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
    let mut v: Vec<String> = o
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect();
    v.sort();
    v
}

const STEP: &str = "ƒ step(x: u64) → u64 ! ∅ ⊲ result >= 1u64 ⊲ result <= 3u64 { 2u64 }\n";

fn accepted(src: &str) {
    assert_eq!(codes(src), Vec::<String>::new(), "\n{src}");
}

fn rejected(src: &str) {
    assert_eq!(codes(src), vec!["E0702".to_string()], "\n{src}");
}

fn up(pre: &str, body: &str) -> String {
    format!(
        "{STEP}ƒ f(s: u64, t: u64) → u64 ! ∅ {pre} {{ μi ≔ 0u64; ⟳ i < 100u64 ↓ 100u64 - i {{ {body} }} i }}\n\
         ƒ main() → u64 ! ∅ {{ f(2u64, 0u64) }}\n"
    )
}

const ONE_TO_THREE: &str = "⊳ s >= 1u64 ⊳ s <= 3u64";

#[test]
fn a_step_variable_with_a_positive_lower_bound_is_accepted() {
    accepted(&up(ONE_TO_THREE, "i ← i + s;"));
    accepted(&up(ONE_TO_THREE, "i ← s + i;"));
    accepted(&up(ONE_TO_THREE, "j ≔ i + s; i ← j;"));
    accepted(&up(ONE_TO_THREE, "i ← i + 1u64; i ← i + s;"));
    // chỉ có cận dưới: tràn thì abort, không quấn
    accepted(&up("⊳ s >= 1u64", "i ← i + s;"));
}

#[test]
fn a_step_from_a_function_result_uses_its_postcondition() {
    accepted(&up("", "i ← i + step(i);"));
    accepted(&up("", "d ≔ step(i); i ← i + d;"));
}

#[test]
fn a_step_without_a_positive_lower_bound_is_rejected() {
    rejected(&up("", "i ← i + s;"));
    rejected(&up("⊳ s <= 3u64", "i ← i + s;"));
    rejected(&up(ONE_TO_THREE, "i ← i + t;"));
    rejected(&up(ONE_TO_THREE, "i ← i + s; i ← i - s;"));
    let zero = "ƒ z(x: u64) → u64 ! ∅ ⊲ result <= 3u64 { 0u64 }\n";
    rejected(&format!(
        "{zero}ƒ main() → u64 ! ∅ {{ μi ≔ 0u64; ⟳ i < 100u64 ↓ 100u64 - i {{ i ← i + z(i); }} i }}\n"
    ));
}

#[test]
fn a_step_that_may_wrap_is_rejected() {
    rejected(&up("⊳ s >= 1u64", "i ← i +% s;"));
}

#[test]
fn a_step_variable_changed_inside_the_loop_is_rejected() {
    rejected(&up(
        "",
        "μd ≔ 1u64; ⎇ i == 7u64 { d ← 0u64; } i ← i + d;",
    ));
}

#[test]
fn counting_down_by_a_variable_is_accepted_only_with_a_positive_step() {
    let down = |pre: &str| {
        format!(
            "ƒ f(s: i64) → i64 ! ∅ {pre} {{ μi ≔ 100i64; ⟳ i > 0i64 ↓ i + 10i64 {{ i ← i - s; }} i }}\n\
             ƒ main() → i64 ! ∅ {{ f(2i64) }}\n"
        )
    };
    accepted(&down("⊳ s >= 1i64 ⊳ s <= 3i64"));
    rejected(&down("⊳ s >= 0i64 ⊳ s <= 3i64"));
    rejected(&down("⊳ s <= 3i64"));
}
