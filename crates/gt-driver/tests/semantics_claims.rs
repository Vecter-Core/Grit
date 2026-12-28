//! Câu khẳng định kiểm được của `docs/spec/semantics.md`, chạy thật trên thông dịch và LLVM (2026-12-28).
#![cfg(feature = "llvm")]
use std::process::Command;

/// Nhật ký thứ tự: `mark(k)` nối chữ số `k`; `d(k)` là giá trị có `Drop` ghi `k` khi chết.
const LOG: &str = "■ LOG: Atomic<u64> ≔ Atomic::new(0u64);\n\
ƒ mark(id: u64) ! ∅ { old ≔ LOG.load(AtomicOrdering::Relaxed); LOG.store(old *% 10u64 +% id, AtomicOrdering::Relaxed); }\n\
ƒ m(id: u64, v: u64) → u64 ! ∅ { mark(id); v }\n\
ƒ log() → u64 ! ∅ { LOG.load(AtomicOrdering::Relaxed) }\n\
▢ D { id: u64 }\n\
⊐ Drop for D { ƒ drop(&!self) ! ∅ { mark(self.id); } }\n\
ƒ d(id: u64) → D ! ∅ { D { id: id } }\n\
ƒ is(x: &D, k: u64) → bool ! ∅ { x.id == k }\n";

/// Giá trị `main` trả về, phải giống nhau ở hai backend.
fn value(name: &str, program: &str) -> String {
    let dir = std::env::temp_dir().join(format!("grit_sem_{name}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tạo");
    let src = dir.join("main.gt");
    std::fs::write(&src, program).expect("ghi");
    let [a, b] = ["interpreter", "llvm"].map(|backend| {
        let o = Command::new(env!("CARGO_BIN_EXE_gritc"))
            .args(["run", "--edition=2", &format!("--backend={backend}")])
            .arg(&src)
            .output()
            .expect("chạy gritc");
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        let tail = text.split("main trả về ").nth(1);
        tail.map_or_else(
            || text.clone(),
            |t| {
                t.trim_start_matches("Int(")
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect()
            },
        )
    });
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(a, b, "{name}: hai backend khác nhau");
    a
}

/// §3a: trong điều kiện có `∧`/`∨`, biến tạm của toán hạng trái sống đến hết điều kiện; của toán hạng phải hết đời ngay sau nó.
#[test]
fn the_left_operand_temporary_lives_to_the_end_of_the_condition() {
    let cases = [
        // (tên, thân main, nhật ký mong đợi)
        (
            "and",
            "⎇ is(&d(1u64), 1u64) ∧ m(2u64, 0u64) == 0u64 { mark(3u64); } log()",
            "213",
        ),
        (
            "and_false_left",
            "⎇ is(&d(1u64), 9u64) ∧ m(2u64, 0u64) == 0u64 { mark(3u64); } ⇝ { mark(4u64); } log()",
            "14",
        ),
        (
            "or_right",
            "⎇ is(&d(1u64), 9u64) ∨ m(2u64, 0u64) == 0u64 { mark(3u64); } log()",
            "213",
        ),
        (
            "right_dies_first",
            "⎇ is(&d(1u64), 1u64) ∧ is(&d(2u64), 2u64) ∧ m(4u64, 0u64) == 0u64 { mark(3u64); } log()",
            "24 13",
        ),
        (
            "not",
            "⎇ ¬(is(&d(1u64), 9u64) ∨ m(2u64, 0u64) == 1u64) { mark(3u64); } log()",
            "213",
        ),
        (
            "loop",
            "μi ≔ 0u64; ⟳ is(&d(1u64), 1u64) ∧ i < 2u64 ↓ 2u64 - i { mark(2u64); i ← i + 1u64; } log()",
            "12121",
        ),
        (
            "left_is_right_of_inner",
            "c ≔ m(5u64, 0u64) == 0u64; ⎇ c ∧ is(&d(1u64), 1u64) { mark(3u64); } log()",
            "513",
        ),
        // toán hạng trái lồng trong một vế phải: tạm sống tới hết vế phải đó, không chết trước vế phải bên trong
        (
            "nested_and",
            "⎇ m(5u64, 0u64) == 0u64 ∧ (is(&d(1u64), 1u64) ∧ m(2u64, 0u64) == 0u64) { mark(3u64); } log()",
            "5213",
        ),
        (
            "nested_or",
            "⎇ m(5u64, 0u64) == 0u64 ∧ (is(&d(1u64), 9u64) ∨ m(2u64, 0u64) == 0u64) { mark(3u64); } log()",
            "5213",
        ),
        (
            "nested_twice",
            "⎇ is(&d(1u64), 9u64) ∨ (is(&d(2u64), 9u64) ∨ m(4u64, 0u64) == 0u64) { mark(3u64); } log()",
            "4213",
        ),
        (
            "nested_value",
            "c ≔ m(5u64, 0u64) == 0u64 ∧ (is(&d(1u64), 1u64) ∧ m(2u64, 0u64) == 0u64); mark(3u64); log()",
            "5213",
        ),
    ];
    let mut wrong = Vec::new();
    for (name, body, want) in cases {
        let got = value(name, &format!("{LOG}ƒ main() → u64 ! ∅ {{ {body} }}\n"));
        let want = want.replace(' ', "");
        if got != want {
            wrong.push(format!("{name}: mong {want}, được {got}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Chạy mọi mẫu `(tên, khai báo thêm, thân main, giá trị mong đợi)` rồi báo MỌI mẫu lệch.
fn check_all(cases: &[(&str, &str, &str, &str)]) {
    let mut wrong = Vec::new();
    for (name, items, body, want) in cases {
        let got = value(
            name,
            &format!("{LOG}{items}ƒ main() → u64 ! ∅ {{ {body} }}\n"),
        );
        if got != *want {
            wrong.push(format!("{name}: mong {want}, được {got}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Thoát sớm bằng `?` ở vế phải vẫn drop ô tạm của vế trái đúng một lần.
#[test]
fn an_early_exit_in_the_right_operand_drops_the_left_temporary_once() {
    check_all(&[
        (
            "try_in_rhs",
            "ƒ o(k: u64) → Option<u64> ! ∅ { ⎇ k == 0u64 { None } ⇝ { Some(k) } }\n\
             ƒ f(k: u64) → Option<u64> ! ∅ { ⎇ is(&d(1u64), 1u64) ∧ o(k)? == 1u64 { mark(2u64); } mark(3u64); Some(k) }\n",
            "a ≔ f(0u64); mark(4u64); b ≔ f(1u64); log()",
            "14123",
        ),
        (
            "return_in_body",
            "ƒ f() → u64 ! ∅ { ⎇ is(&d(1u64), 1u64) ∨ is(&d(2u64), 2u64) { mark(3u64); ⏎ 0u64; } 0u64 }\n",
            "a ≔ f(); log()",
            "13",
        ),
    ]);
}

/// §3a: trái sang phải; callee rồi đối số; chỉ số trước giá trị; literal theo thứ tự VIẾT.
#[test]
fn operands_are_evaluated_left_to_right() {
    check_all(&[
        (
            "binary",
            "",
            "a ≔ m(1u64, 2u64) + m(2u64, 3u64); log()",
            "12",
        ),
        (
            "short_and",
            "",
            "a ≔ m(1u64, 0u64) == 1u64 ∧ m(2u64, 0u64) == 0u64; log()",
            "1",
        ),
        (
            "short_or",
            "",
            "a ≔ m(1u64, 0u64) == 0u64 ∨ m(2u64, 0u64) == 0u64; log()",
            "1",
        ),
        (
            "callee_first",
            "ƒ idf(a: u64) → u64 ! ∅ { a }\nƒ pick(k: u64) → ƒ(u64) → u64 ! ∅ ! ∅ { mark(k); idf }\n",
            "x ≔ pick(1u64)(m(2u64, 1u64)); log()",
            "12",
        ),
        (
            "receiver_first",
            "▢ S { a: u64 }\n⊐ S { ƒ f(&self, x: u64) → u64 ! ∅ { x } }\nƒ mk(k: u64) → S ! ∅ { mark(k); S { a: 1u64 } }\n",
            "x ≔ mk(1u64).f(m(2u64, 1u64)); log()",
            "12",
        ),
        (
            "struct_as_written",
            "▢ P { x: u64, y: u64 }\n",
            "t ≔ P { y: m(1u64, 0u64), x: m(2u64, 0u64) }; log()",
            "12",
        ),
        (
            "index_then_value",
            "",
            "μa ≔ [0u64; 4]; a[m(1u64, 1u64) as usize] ← m(2u64, 5u64); log()",
            "12",
        ),
    ]);
}

/// §5a, §29, §31: thứ tự drop, phân rã `≔`, guard.
#[test]
fn drops_destructuring_and_guards_happen_in_the_stated_order() {
    check_all(&[
        (
            "scope_reverse",
            "",
            "⎇ true { a ≔ d(1u64); b ≔ d(2u64); c ≔ d(3u64); } log()",
            "321",
        ),
        (
            "overwrite",
            "",
            "μa ≔ d(1u64); a ← { mark(2u64); d(3u64) }; mark(4u64); log()",
            "214",
        ),
        (
            "own_drop_then_fields",
            "▢ O { x: D, y: D }\n⊐ Drop for O { ƒ drop(&!self) ! ∅ { mark(9u64); } }\n",
            "⎇ true { o ≔ O { y: d(2u64), x: d(1u64) }; } log()",
            "912",
        ),
        (
            "array_index_order",
            "",
            "⎇ true { a ≔ [d(1u64), d(2u64), d(3u64)]; } log()",
            "123",
        ),
        (
            "partial_move",
            "▢ O { x: D, y: D }\nƒ take(x: D) ! ∅ { }\n",
            "⎇ true { o ≔ O { x: d(1u64), y: d(2u64) }; take(o.x); mark(3u64); } log()",
            "132",
        ),
        (
            "match_scrutinee_temporary",
            "",
            "⌥ d(1u64).id { 1u64 ↦ { mark(2u64); }, _ ↦ { } } log()",
            "21",
        ),
        (
            "let_unbound_parts_first",
            "ƒ mk() → (D, D, D) ! ∅ { (d(1u64), d(2u64), d(3u64)) }\n",
            "⎇ true { (_, x, _) ≔ mk(); mark(4u64); } log()",
            "1342",
        ),
        (
            "guard_falls_through_in_order",
            "",
            "r ≔ ⌥ 5u64 { x ⎇ m(1u64, 0u64) == 1u64 ↦ 10u64, x ⎇ m(2u64, x) == 5u64 ↦ 20u64, _ ↦ 30u64 }; r +% log() *% 100u64",
            "1220",
        ),
        (
            "guard_temporary_dies_with_the_guard",
            "",
            "⌥ 5u64 { _ ⎇ is(&d(1u64), 1u64) ↦ { mark(2u64); }, _ ↦ { } } log()",
            "12",
        ),
    ]);
}
