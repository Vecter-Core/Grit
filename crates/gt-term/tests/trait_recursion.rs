//! ADR-M8-33: lời gọi trait trên chu trình mà mọi instance trỏ tới đúng một phương thức được kiểm như lời gọi thẳng.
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

const DECLS: &str = "⊏ Visit { ƒ visit(&self, n: u64, d: u64) → u64 ! ∅ ↓ d; }
▢ A { k: u64 }
▢ B { k: u64 }
ƒ walk<V: Visit>(v: &V, n: u64, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 { 0u64 } ⇝ { v.visit(n, d - 1u64) } }
";

/// `impl` của `Visit` cho `ty`, gọi lại `walk` với `↓` là `next`.
fn visit(ty: &str, next: &str) -> String {
    format!(
        "⊐ Visit for {ty} {{ ƒ visit(&self, n: u64, d: u64) → u64 ! ∅ ↓ d {{ ⎇ d == 0u64 {{ self.k }} ⇝ {{ walk(self, n, {next}) }} }} }}\n"
    )
}

fn leaf(ty: &str) -> String {
    format!("⊐ Visit for {ty} {{ ƒ visit(&self, n: u64, d: u64) → u64 ! ∅ ↓ d {{ self.k }} }}\n")
}

fn codes(src: &str) -> Vec<String> {
    diags(src).into_iter().map(|d| d.0).collect()
}

#[test]
fn a_trait_call_with_one_target_on_a_cycle_is_checked_like_a_direct_call() {
    let down = "d - 1u64";
    // một impl; hai impl nhưng `walk` chỉ được dùng với một
    for src in [
        format!("{DECLS}{}", visit("A", down)),
        format!("{DECLS}{}{}", visit("A", down), leaf("B")),
        // impl gọi hàm generic trên một lát, hàm đó gọi lại phương thức trait
        "⊏ Size { ƒ size(&self, d: u64) → u64 ! ∅ ↓ d; }
▢ T<'a> { kids: &'a [T<'a>] }
ƒ sum<X: Size>(xs: &[X], i: usize, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 ∨ i >= xs.len() { 0u64 } ⇝ { xs[i].size(d - 1u64) +% sum(xs, i + 1usize, d - 1u64) } }
⊐ <'a> Size for T<'a> { ƒ size(&self, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 { 1u64 } ⇝ { sum(self.kids, 0usize, d - 1u64) } } }"
            .to_string(),
    ] {
        assert_eq!(codes(&src), Vec::<String>::new(), "{src}");
    }
}

#[test]
fn a_trait_call_on_a_cycle_that_may_not_decrease_or_has_two_targets_is_rejected() {
    // `walk` trừ 1 trước khi gọi `visit`, nên đích phải cộng lại (`d + 1`) mới thành vòng không giảm
    let (down, up) = ("d - 1u64", "d + 1u64");
    let use_b = "ƒ use_b(b: &B) → u64 ! ∅ { walk(b, 1u64, 5u64) }\n";
    let value_b = "ƒ apply(f: ƒ(&B, u64, u64) → u64 ! ∅, b: &B) → u64 ! ∅ { f(b, 1u64, 5u64) }\nƒ use_b(b: &B) → u64 ! ∅ { apply(walk, b) }\n";
    let through = "ƒ outer<W: Visit>(w: &W) → u64 ! ∅ { walk(w, 1u64, 5u64) }\nƒ use_b(b: &B) → u64 ! ∅ { outer(b) }\n";
    let flat = DECLS.replace("v.visit(n, d - 1u64)", "v.visit(n, d)");
    for src in [
        // không giảm
        format!("{DECLS}{}", visit("A", up)),
        format!("{flat}{}", visit("A", "d")),
        // hai đích: một đích không giảm (mọi cách tạo instance thứ hai)
        format!("{DECLS}{}{}{use_b}", visit("A", down), visit("B", up)),
        format!("{DECLS}{}{}{use_b}", visit("A", up), visit("B", down)),
        format!("{DECLS}{}{}{through}", visit("A", down), visit("B", up)),
        format!("{DECLS}{}{}{value_b}", visit("A", down), visit("B", up)),
        // hai đích đều giảm: chưa nhận
        format!("{DECLS}{}{}{use_b}", visit("A", down), visit("B", down)),
    ] {
        let c = codes(&src);
        assert!(
            c.iter().any(|c| c == "E0702" || c == "E0703"),
            "PHẢI bác: {src}\n{c:?}"
        );
    }
}

#[test]
fn a_second_target_is_named_in_the_diagnostic_whatever_the_declaration_order() {
    let use_b = "ƒ use_b(b: &B) → u64 ! ∅ { walk(b, 1u64, 5u64) }\n";
    let (a, b) = (visit("A", "d - 1u64"), leaf("B"));
    let messages = |src: String| -> Vec<String> {
        let mut m: Vec<String> = diags(&src).into_iter().map(|d| d.1).collect();
        m.sort();
        m
    };
    let one = messages(format!("{DECLS}{a}{b}{use_b}"));
    let other = messages(format!("{DECLS}{b}{a}{use_b}"));
    assert_eq!(one, other);
    assert!(
        one.iter()
            .any(|m| m.contains("nhiều đích") && m.contains("<A as ") && m.contains("<B as ")),
        "{one:?}"
    );
}
