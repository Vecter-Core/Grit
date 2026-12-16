//! R8 §13 (nhánh nghiên cứu, 2026-12-16): vòng điều khiển bằng CỜ bool khả biến (`μgo ≔ i < n; ⟳ go { …; go ← i < n; }`).
//! Trước bản sửa: biến người dùng khả biến không mang định nghĩa nên `go` chỉ là một nguyên tử, mất quan hệ `go ⇔ i < n` ⇒ E0701
//! (không suy được biến thể) và E0702 ngay cả khi có `↓` viết tay. Sau bản sửa (cờ `set_bool_flag_def`): cờ mang `Def::Bool`, điểm hợp
//! của lối tắt `a ∧ b` dựng lại định nghĩa chung (được kiểm ở cả hai đường), và gt-term suy ứng viên từ phép so sánh gán vào cờ.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;
use std::sync::Mutex;

/// cờ R8 §13 là biến toàn cục: các test trong tệp này chạy tuần tự qua khoá
static LOCK: Mutex<()> = Mutex::new(());

fn codes(src: &str) -> Vec<String> {
    codes_with(src, true)
}

fn codes_with(src: &str, fix: bool) -> Vec<String> {
    let _g = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    gt_oblig::analysis::set_bool_flag_def(fix);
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
    gt_oblig::analysis::set_bool_flag_def(false);
    v
}

const F1: &str =
    "ƒ f(n: u32) → u32 ! ∅ { μi ≔ 0u32; μgo ≔ i < n; ⟳ go { i ← i + 1u32; go ← i < n; } i }\n";
const F1V: &str = "ƒ f(n: u32) → u32 ! ∅ { μi ≔ 0u32; μgo ≔ i < n; ⟳ go ↓ n - i { i ← i + 1u32; go ← i < n; } i }\n";
const F3V: &str = "ƒ f(n: u32, m: u32) → u32 ! ∅ { μi ≔ 0u32; μc ≔ i < n ∧ i < m; ⟳ c ↓ n - i { i ← i + 1u32; c ← i < n ∧ i < m; } i }\n";

#[test]
fn flag_controlled_loops_are_accepted() {
    for src in [
        F1,
        F1V,
        F3V,
        // `∧` lối tắt, không `↓`
        "ƒ f(n: u32, m: u32) → u32 ! ∅ { μi ≔ 0u32; μc ≔ i < n ∧ i < m; ⟳ c { i ← i + 1u32; c ← i < n ∧ i < m; } i }\n",
        // đếm xuống
        "ƒ f(n: u32) → u32 ! ∅ { μi ≔ n; μgo ≔ i > 0u32; ⟳ go { i ← i - 1u32; go ← i > 0u32; } i }\n",
        // cờ phủ định
        "ƒ f(n: u32) → u32 ! ∅ { μi ≔ 0u32; μdone ≔ i ≥ n; ⟳ ¬done { i ← i + 1u32; done ← i ≥ n; } i }\n",
        // bước tăng có điều kiện
        "ƒ f(n: u32) → u32 ! ∅ { μi ≔ 0u32; μgo ≔ i < n; ⟳ go { ⎇ i < n { i ← i + 1u32; } go ← i < n; } i }\n",
    ] {
        assert_eq!(codes(src), Vec::<String>::new(), "\n{src}");
    }
}

#[test]
fn wrong_flag_loops_are_still_rejected() {
    // cờ không đổi, i không đổi
    let w1 = "ƒ f(n: u32) → u32 ! ∅ { μi ≔ 0u32; μgo ≔ i < n; ⟳ go { go ← i < n; } i }\n";
    assert_eq!(codes(w1), ["E0701"]);
    // cờ gán xong thì i bị đặt lại (định nghĩa của cờ phải rụng)
    let w4 = "ƒ f(n: u32) → u32 ! ∅ { μi ≔ 0u32; μgo ≔ i < n; ⟳ go { i ← i + 1u32; go ← i < n; i ← 0u32; } i }\n";
    assert_eq!(codes(w4), ["E0701"]);
    // cờ bị mượn `&!` và ghi qua con trỏ
    let w6 = "ƒ set(b: &!bool) ! ∅ { *b ← true; }\nƒ f(n: u32) → u32 ! ∅ { μi ≔ 0u32; μgo ≔ i < n; ⟳ go { ⎇ i < n { i ← i + 1u32; } go ← i < n; set(&!go); } i }\n";
    assert_eq!(codes(w6), ["E0701"]);
    // `≤` thay `<`: dừng ở i = n mãi mãi
    let w9 = "ƒ f(n: u32) → u32 ! ∅ { μi ≔ 0u32; μgo ≔ i < n; ⟳ go { ⎇ i < n { i ← i + 1u32; } go ← i ≤ n; } i }\n";
    assert_eq!(codes(w9), ["E0701"]);
    // `↓` viết tay nhưng vòng đứng yên
    let w7 = "ƒ f(n: u32) → u32 ! ∅ { μi ≔ 0u32; μgo ≔ i < n; ⟳ go ↓ n - i { go ← i < n; } i }\n";
    assert_eq!(codes(w7), ["E0702"]);
}

#[test]
fn without_the_fix_main_behaviour_is_unchanged() {
    assert_eq!(codes_with(F1, false), ["E0701"]);
    assert_eq!(codes_with(F1V, false), ["E0702"]);
    assert_eq!(codes_with(F3V, false), ["E0702"]);
}

/// Trạng thái của các nghĩa vụ trong `main::f` (`x` xoá, `g` giữ lúc chạy), như `gt-oblig/tests/decisions.rs`.
fn oblig(src: &str, fix: bool) -> String {
    use gt_oblig::analysis::Status;
    let _g = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    gt_oblig::analysis::set_bool_flag_def(fix);
    let (t, m) = common::mir(src);
    let o = gt_oblig::driver::analyze_program(&t, &m, &mut ZoneProver::new(24));
    gt_oblig::analysis::set_bool_flag_def(false);
    let r = o
        .per_body
        .iter()
        .find(|r| r.key == "main::f")
        .expect("main::f");
    assert!(r.ice.is_none(), "{:?}", r.ice);
    r.judged
        .iter()
        .map(|j| {
            let s = match j.status {
                Status::Discharged { .. } => 'x',
                Status::Lowered { .. } => 'g',
                Status::DefinitelyFalse => 'd',
                Status::Rejected { .. } => 'r',
            };
            format!("{}:{s}", j.ob.kind.name())
        })
        .collect::<Vec<_>>()
        .join(",")
}

#[test]
fn compound_condition_used_as_a_value_keeps_its_relations() {
    // KNOWN_LIMITATIONS "Điều kiện ghép": `c ≔ a ∧ b; ⎇ c { … }` trước đây mất quan hệ của a, b (gt-oblig/tests/decisions.rs giữ `overflow:g`)
    let src = "ƒ f(x: u8) → u8 ! ∅ { c ≔ x >= 10 ∧ x < 20; ⎇ c { x - 10 } ⇝ { 0 } }";
    assert_eq!(oblig(src, false), "overflow:g");
    assert_eq!(oblig(src, true), "overflow:x");
    // đối chứng: chỉ một vế không đủ (x < 20 không cho x ≥ 10) ⇒ vẫn giữ check
    let src = "ƒ f(x: u8) → u8 ! ∅ { c ≔ x >= 5 ∧ x < 20; ⎇ c { x - 10 } ⇝ { 0 } }";
    assert_eq!(oblig(src, true), "overflow:g");
    let src = "ƒ f(x: u8) → u8 ! ∅ { c ≔ x >= 10 ∨ x < 20; ⎇ c { x - 10 } ⇝ { 0 } }";
    assert_eq!(oblig(src, true), "overflow:g");
    // cờ khả biến bị gán lại sau khi x đổi: quan hệ cũ phải rụng
    let src =
        "ƒ f(x: u8) → u8 ! ∅ { μy ≔ x; μc ≔ y >= 10 ∧ y < 20; y ← x / 2; ⎇ c { y - 10 } ⇝ { 0 } }";
    assert_eq!(oblig(src, true), oblig(src, false));
    assert!(
        oblig(src, true).ends_with("overflow:g"),
        "{}",
        oblig(src, true)
    );
}

#[test]
fn shortcut_definitions_are_exact_on_both_sides() {
    // mỗi ca: (nguồn, kỳ vọng khi bật cờ). Nhánh `⇝` dùng `¬c`: định nghĩa dựng sai một chiều sẽ làm nhánh đó chết (xoá check oan).
    for (src, want) in [
        // ¬(x ≥ 10 ∨ x < 5) ⇒ 5 ≤ x < 10 ⇒ x - 20 chắc chắn tràn
        (
            "ƒ f(x: u8) → u8 ! ∅ { c ≔ x >= 10 ∨ x < 5; ⎇ c { 0 } ⇝ { x - 20 } }",
            "overflow:d",
        ),
        // ¬(x ≥ 10 ∨ x < 5) ⇒ x ≥ 5 ⇒ x - 5 vừa
        (
            "ƒ f(x: u8) → u8 ! ∅ { c ≔ x >= 10 ∨ x < 5; ⎇ c { 0 } ⇝ { x - 5 } }",
            "overflow:x",
        ),
        // ¬(x ≥ 10 ∧ x < 20) không cho gì về x ⇒ x - 1 phải giữ
        (
            "ƒ f(x: u8) → u8 ! ∅ { c ≔ x >= 10 ∧ x < 20; ⎇ c { x - 10 } ⇝ { x - 1 } }",
            "overflow:x,overflow:g",
        ),
        // cờ khả biến gán lại trong nhánh
        (
            "ƒ f(x: u8) → u8 ! ∅ { μc ≔ x >= 10; ⎇ x > 100 { c ← false; } ⎇ c { x - 10 } ⇝ { 0 } }",
            "overflow:x",
        ),
        (
            "ƒ f(x: u8) → u8 ! ∅ { μc ≔ x >= 10; ⎇ x > 100 { c ← true; } ⎇ c { x - 20 } ⇝ { 0 } }",
            "overflow:g",
        ),
    ] {
        assert_eq!(oblig(src, true), want, "\n{src}");
    }
}
