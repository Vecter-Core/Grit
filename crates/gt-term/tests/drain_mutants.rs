//! Đột biến sống sót của luật rút `Vec` (ADR-M8-32): mỗi test giết ít nhất một bản; số trong ngoặc là dòng của `drain.rs`.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_kernel::CertifiedProver;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

const METHODS: &str = "▢ H<'a> { r: &!'a Vec<'a, u64> }
⊐ <'a> Vec<'a, u64> {
    ƒ pop(&!self) → bool ! ∅ { n ≔ self.len(); ⎇ n == 0usize { false } ⇝ { self.truncate(n - 1usize); true } }
    ƒ take(&!self) → Option<u64> ! ∅ { n ≔ self.len(); ⎇ n == 0usize { None } ⇝ { x ≔ self.as_slice()[n - 1usize]; self.truncate(n - 1usize); Some(x) } }
    ƒ peek(&!self) → Option<u64> ! ∅ { n ≔ self.len(); ⎇ n == 0usize { None } ⇝ { Some(self.as_slice()[n - 1usize]) } }
    ƒ keep(&!self) ! ∅ { n ≔ self.len(); self.truncate(n); }
    ƒ two(&self, c: bool) → bool ! ∅ { ⎇ c { ⏎ self.len() == 0usize; } self.len() > 0usize }
    ƒ two_b(&self, c: bool) → bool ! ∅ { ⎇ c { ⏎ self.len() > 0usize; } self.len() == 0usize }
    ƒ never(&self) → Option<u64> ! ∅ { None }
    ƒ again(&self) ! {div} { self.again(); }
}
ƒ full<'a>(ar: &'a Arena) → Vec<'a, u64> ! {mem} { μt ≔ Vec::new(ar); t.push(1u64); t }
";

/// `c1` rút một phần tử, `cK` gọi `c(K-1)`.
fn chain() -> String {
    let rest: String = (2..=17)
        .map(|i| format!("    ƒ c{i}(&!self) ! ∅ {{ self.c{}(); }}\n", i - 1))
        .collect();
    format!(
        "⊐ <'a> Vec<'a, u64> {{\n    ƒ c1(&!self) ! ∅ {{ n ≔ self.len(); ⎇ n > 0usize {{ self.truncate(n - 1usize); }} }}\n{rest}}}\n"
    )
}

fn codes(body: &str) -> Vec<String> {
    let eff = if body.contains("again") {
        "{mem, div}"
    } else {
        "{mem}"
    };
    let src = format!(
        "{METHODS}{}ƒ f<'a>(v: &!Vec<'a, u64>, w: &!Vec<'a, u64>, c: bool) ! {eff} {{ {body} }}\nƒ main() ! ∅ {{ }}\n",
        chain()
    );
    let (t, m) = common::mir(&src);
    assert!(
        m.report.diagnostics.is_empty(),
        "{:?}\n{body}",
        common::mir_codes(&m)
    );
    let info = build_prog_info(&t, &m);
    let mut prover = CertifiedProver::new(ZoneProver::new(24));
    prover.require_kernel = true;
    check_termination(&t, &m, &info, &mut prover)
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect()
}

fn accepted(body: &str) {
    assert_eq!(codes(body), Vec::<String>::new(), "PHẢI nhận: {body}");
}

fn rejected(body: &str) {
    assert!(codes(body).iter().any(|c| c == "E0701"), "PHẢI bác: {body}");
}

// (356) hai lối trả về nói hai điều khác nhau thì không biết gì: `v` rỗng và `c` sai thì vòng chạy mãi.
#[test]
fn returns_that_disagree_give_no_fact() {
    for body in [
        "⟳ v.len() < 100usize ∧ ¬v.two(c) { v.pop(); }",
        "⟳ v.len() < 100usize ∧ v.two_b(c) { v.pop(); }",
    ] {
        rejected(body);
    }
}

// (568) đích lời gọi là chính `Vec` đang rút: mỗi lượt một `Vec` mới có một phần tử, vòng chạy mãi.
#[test]
fn a_vec_refilled_by_a_call_result_is_rejected() {
    rejected(
        "μar ≔ Arena::new(); ⟳ { μt ≔ full(&ar); ⌥ t.take() { Some(x) ↦ { }, None ↦ { ⊠; } } }",
    );
}

// (388) `&!v` cất vào trường của struct là chỗ dùng không nhận ra.
#[test]
fn a_unique_reference_stored_in_a_field_is_not_recognised() {
    rejected("μh ≔ H { r: &!*w }; ⟳ v.len() > 0usize { v.pop(); h.r ← &!*v; }");
}

// (331) tóm tắt phương thức dừng ở 16 tầng.
#[test]
fn method_summaries_stop_at_sixteen_levels() {
    accepted("⟳ v.len() > 0usize { v.c16(); }");
    rejected("⟳ v.len() > 0usize { v.c17(); }");
}

// (310, 409) hai chỗ luật thận trọng hơn mức cần: vòng dưới đây dừng, nhưng hôm nay bị bác.
#[test]
fn only_vecs_named_in_the_condition_and_unique_calls_are_tracked() {
    rejected("⟳ w.len() > 0usize { ⌥ v.take() { Some(x) ↦ { }, None ↦ { ⊠; } } }");
    rejected("⟳ { v.keep(); ⌥ v.never() { Some(x) ↦ { }, None ↦ { ⊠; } } }");
}

// (66) điều biết về biến thể còn lại sau khi hai nhánh gộp.
#[test]
fn a_remembered_variant_survives_a_join() {
    accepted("⟳ { o ≔ v.take(); ⎇ c { w.push(1u64); } ⌥ o { Some(x) ↦ { }, None ↦ { ⊠; } } }");
}

// (555) điều kiện `v.len() == 1` cho biết `v` không rỗng.
#[test]
fn a_loop_on_length_equal_to_one_is_accepted() {
    accepted("⟳ v.len() == 1usize { v.pop(); }");
}

// (610, 618, 641) lời gọi không đổi độ dài, mượn chia sẻ không có tóm tắt, và mã sau vòng không làm vòng bị bác.
#[test]
fn harmless_calls_and_code_after_the_loop_do_not_reject_it() {
    accepted("⟳ v.len() > 0usize { v.peek(); v.pop(); }");
    accepted("⟳ v.len() > 0usize { v.pop(); v.again(); }");
    accepted("μar ≔ Arena::new(); ⟳ v.len() > 0usize { v.pop(); } *v ← Vec::new(&ar);");
}
