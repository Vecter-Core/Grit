//! Nợ kiểm chứng R8 §9 (ứng viên đồng dư): biến thương `q` phải đủ rộng cho `t`, nếu không `t = m·q + s` mâu thuẫn GIẢ.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_invcheck::{Options, check_body, cong};
use gt_mir::interp::{Interp, Outcome};
use gt_oblig::I256;
use gt_oblig::ir::{Prop, Term};

/// `vars` là khai báo, `ty` kiểu của chúng; `t` = tổng các biến đó. Vòng chạy một lần rồi `1 / 0` thất bại lúc chạy.
/// Ứng viên ở đầu vòng: `|t| ≥ 2^64` (đúng) và `t ≡ r (mod m)`. Trả (số ứng viên còn giữ, `Assert` thất bại có bị xác nhận không).
fn run(values: &[&str], ty: &str, m: i128, r: i128) -> (usize, bool) {
    let decls: String = values
        .iter()
        .enumerate()
        .map(|(k, v)| format!("μx{k} ≔ {v}{ty}; "))
        .collect();
    let src = format!(
        "ƒ f() → i32 ! ∅ {{ {decls}μi ≔ 0u8; μz ≔ 0; ⟳ i < 1u8 {{ i ← i + 1u8; z ← 1 / 0; }} z }}"
    );
    let (_, mir) = common::mir(&src);
    assert!(mir.report.diagnostics.is_empty(), "{src}");
    let b = mir.body("main::f").unwrap();
    // local nguyên đầu tiên sau `_0` theo thứ tự khai báo
    let xs: Vec<u32> = (1..b.locals.len())
        .filter(|&l| format!("{:?}", b.locals[l].ty).to_lowercase().contains(ty))
        .take(values.len())
        .map(|l| l as u32)
        .collect();
    assert_eq!(xs.len(), values.len(), "{src}");
    let t = xs[1..]
        .iter()
        .fold(Term::Var(xs[0]), |a, &v| Term::add(a, Term::Var(v)));
    let big = I256::pow2(64).unwrap();
    let low = if values[0].starts_with('-') {
        Prop::Le(t.clone(), Term::Int(I256::ZERO.checked_sub(big).unwrap()))
    } else {
        Prop::Le(Term::Int(big), t.clone())
    };
    let cands = vec![vec![low, cong(t, m, r)]; b.blocks.len()];
    let opts = Options {
        int_cuts: true,
        ..Options::default()
    };
    let out = check_body(b, &cands, &opts);
    assert!(out.gave_up.is_none(), "{src}");

    let mut ir = Interp::new(&mir, 10_000);
    let result = ir.call_key("main::f", vec![]);
    assert!(matches!(result, Outcome::Abort(_)), "{src}");
    let failing = ir
        .asserts
        .iter()
        .find(|a| !a.2)
        .expect("có Assert thất bại")
        .1;
    let certified = out.asserts.iter().any(|a| a.0 == failing && a.2);
    (out.kept, certified)
}

const BIG: &str = "1180591620717411303424"; // 2^70, chẵn
const I64MAX: &str = "9223372036854775807";

#[test]
fn cong_false_candidate_over_u128_is_not_kept() {
    let (kept, certified) = run(&[BIG], "u128", 2, 1);
    assert_eq!(kept, 1, "chỉ cận dưới đúng được giữ");
    assert!(!certified);
}

#[test]
fn cong_true_candidate_over_u128_does_not_make_the_region_dead() {
    let (kept, certified) = run(&[BIG], "u128", 2, 0);
    assert!(!certified, "vùng sống bị coi là chết");
    assert_eq!(kept, 2, "ứng viên đúng vẫn chứng minh được");
}

#[test]
fn cong_over_negative_i128_stays_sound() {
    let neg = format!("-{BIG}");
    for r in 0..3 {
        let (kept, certified) = run(&[&neg], "i128", 3, r);
        assert!(!certified, "r={r}");
        // -2^70 ≡ 2 (mod 3)
        assert_eq!(kept, if r == 2 { 2 } else { 1 }, "r={r}");
    }
}

#[test]
fn cong_over_sum_of_many_i64_stays_sound() {
    for r in 0..2 {
        // 3·(2^63 − 1) lẻ
        let (kept, certified) = run(&[I64MAX, I64MAX, I64MAX], "i64", 2, r);
        assert!(!certified, "r={r}");
        assert_eq!(kept, if r == 1 { 2 } else { 1 }, "r={r}");
    }
}

/// `q` của `x0 + x1` (hai u128) không vừa kiểu nào: bỏ ứng viên (fail-closed).
#[test]
fn cong_quotient_without_a_fitting_type_is_dropped() {
    for r in 0..2 {
        let (kept, certified) = run(&[BIG, BIG], "u128", 2, r);
        assert!(!certified, "r={r}");
        assert_eq!(kept, 1, "r={r}");
    }
}
