//! FB-FLAGEXIT-2: phép viết lại cờ (ADR-M8-28) chép đường đặt cờ của vòng NGOÀI đi qua đầu vòng TRONG rồi rơi lại vào giữa thân vòng trong
//! gốc. Chu trình đó không chạm đầu vòng trong gốc nên không bị đòi biến thể, và chương trình chạy không dừng được nhận.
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

/// `f(3, 0)`: `done ← j < n` rồi `done ← true` lặp mãi, `k` không đổi.
fn nested(cond: &str, inner: &str) -> String {
    format!(
        "ƒ f(n: u64, m: u64) → u64 ! ∅ {{ μi ≔ 0u64; μj ≔ 0u64; μk ≔ 0u64; μdone ≔ false; ⟳ i < n ∧ ¬done {{ μd ≔ false; ⟳ {cond} {{ {inner} }} i ← i + 1u64; }} i }}\n"
    )
}

const STEP: &str = "⎇ m == 77u64 { k ← k + 1u64; ⊡; }";
const LEAVE: &str = "⎇ m == 88u64 { d ← true; ⊡; }";

#[test]
fn an_inner_cycle_through_copied_blocks_is_not_accepted() {
    let cases = [
        (
            "k < n ∧ ¬d",
            format!("done ← j < n; {STEP} {LEAVE} done ← true;"),
        ),
        (
            "¬d ∧ k < n",
            format!("done ← j < n; {STEP} {LEAVE} done ← true;"),
        ),
        (
            "k < n ∧ ¬d",
            format!("{LEAVE} done ← j < n; {STEP} done ← true;"),
        ),
        (
            "k < n ∧ ¬d",
            format!("done ← j < n; {LEAVE} {STEP} done ← true;"),
        ),
        (
            "k < n",
            format!("⎇ d {{ ⊠; }} done ← j < n; {STEP} {LEAVE} done ← true;"),
        ),
    ];
    for (cond, inner) in cases {
        let src = nested(cond, &inner);
        assert_eq!(codes(&src), ["E0701"], "\n{src}");
    }
}
