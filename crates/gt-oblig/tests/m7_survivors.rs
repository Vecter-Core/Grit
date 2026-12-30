//! Ba đột biến M7 mà `docs/MUTATION_M7_DANGER.jsonl` ghi là còn sống / "tương đương" nhưng thực ra đổi kết quả. Mỗi ca dưới đây giết đúng một cái.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_oblig::analysis::Status;
use gt_oblig::driver::{OblOutput, analyze_program};
use gt_oblig::prover::ZoneProver;

fn analyze(src: &str) -> OblOutput {
    let (t, m) = common::mir(src);
    assert!(m.report.diagnostics.is_empty(), "{src}");
    analyze_program(&t, &m, &mut ZoneProver::new(24))
}

fn statuses(o: &OblOutput, key: &str, kind: &str) -> Vec<bool> {
    let r = o.per_body.iter().find(|r| r.key == key).unwrap();
    r.judged
        .iter()
        .filter(|j| j.ob.kind.name() == kind)
        .map(|j| matches!(j.status, Status::Discharged { .. }))
        .collect()
}

/// `assume_posts`: đối số hằng không "nhắc đích" (đột biến `any` thành `all` làm mất sự kiện hậu điều kiện).
#[test]
fn constant_argument_keeps_the_callee_post_fact() {
    let o = analyze(
        "ƒ dec(a: u64, b: u64) → u64 ! ∅ ⊳ a > 0u64 ∧ b > 0u64 ⊲ result < a { a - 1u64 }
         ƒ f(x0: u64) → u64 ! ∅ ⊳ x0 > 0u64 { x ≔ dec(x0, 1u64); x0 - x }
         ƒ main() → u64 ! ∅ { f(3u64) }",
    );
    assert_eq!(statuses(&o, "main::f", "overflow"), vec![true]);
}

/// `walk_paths`: khối đang thăm phải được đánh dấu, nếu không vị từ có vòng lặp bị trải ra (đệ quy sâu theo độ dài khoảng).
#[test]
fn predicate_with_a_loop_is_not_unrolled() {
    let o = analyze(
        "ƒ f(b: bool) → i32 ! ∅ ⊳ (∀ i ∈ 0..3 : ((i >= 0) ⇒ b)) { 1 }
         ƒ main() → i32 ! ∅ { f(true) }",
    );
    assert_eq!(statuses(&o, "main::main", "pre"), vec![false]);
}

/// Nghĩa vụ `⊲` đã chứng minh không phải `assert` có sẵn trong MIR: chế độ `all` phải chèn nó (`proven_insert`), không được xếp vào khối đã chứng minh.
#[test]
fn proven_post_is_inserted_not_marked_as_an_existing_assert() {
    let o = analyze("ƒ one() → i32 ! ∅ ⊲ result == 1 { 1 } ƒ main() → i32 ! ∅ { one() }");
    let r = o.per_body.iter().find(|r| r.key == "main::one").unwrap();
    let j = r
        .judged
        .iter()
        .find(|j| j.ob.kind.name() == "post")
        .unwrap();
    assert!(matches!(j.status, Status::Discharged { .. }));
    assert!(j.proven_insert.is_some());
    assert!(!r.discharged_blocks.contains(&j.ob.block));
}
