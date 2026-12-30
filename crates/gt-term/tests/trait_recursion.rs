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
    ] {
        let c = codes(&src);
        assert!(
            c.iter().any(|c| c == "E0702" || c == "E0703"),
            "PHẢI bác: {src}\n{c:?}"
        );
    }
}

/// `n` kiểu `C0..`, mỗi kiểu một impl `Visit` giảm `d`, và `walk` được dùng với từng kiểu.
fn many(n: usize) -> String {
    let mut s = DECLS.to_string();
    for i in 0..n {
        s += &format!(
            "▢ C{i} {{ k: u64 }}\n{}",
            visit(&format!("C{i}"), "d - 1u64")
        );
        s += &format!("ƒ use{i}(c: &C{i}) → u64 ! ∅ {{ walk(c, 1u64, 5u64) }}\n");
    }
    s
}

#[test]
fn several_targets_are_checked_one_instance_at_a_time() {
    let down = "d - 1u64";
    let use_b = "ƒ use_b(b: &B) → u64 ! ∅ { walk(b, 1u64, 5u64) }\n";
    for src in [
        // hai impl cùng giảm; một impl lá không gọi lại
        format!("{DECLS}{}{}{use_b}", visit("A", down), visit("B", down)),
        format!("{DECLS}{}{}{use_b}", visit("A", down), leaf("B")),
        // vòng đi chéo giữa hai bản `walk`, cạnh nào cũng giảm
        "⊏ Visit { ƒ visit(&self, d: u64) → u64 ! ∅ ↓ d; }
▢ A { k: u64 }
▢ B { k: u64 }
ƒ walk<V: Visit>(v: &V, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 { 0u64 } ⇝ { v.visit(d - 1u64) } }
⊐ Visit for A { ƒ visit(&self, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 { self.k } ⇝ { b ≔ B { k: 1u64 }; walk(&b, d - 1u64) } } }
⊐ Visit for B { ƒ visit(&self, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 { self.k } ⇝ { a ≔ A { k: 1u64 }; walk(&a, d - 1u64) } } }"
            .to_string(),
        many(16),
    ] {
        assert_eq!(codes(&src), Vec::<String>::new(), "{src}");
    }
}

#[test]
fn a_cycle_that_keeps_the_variant_across_instances_is_rejected() {
    // mỗi bản `walk` riêng không tự quay về mình: chỉ vòng chéo A → B → A mới thấy là không giảm
    let src = "⊏ Visit { ƒ visit(&self, d: u64) → u64 ! ∅ ↓ d; }
▢ A { k: u64 }
▢ B { k: u64 }
ƒ walk<V: Visit>(v: &V, d: u64) → u64 ! ∅ ↓ d { v.visit(d) }
⊐ Visit for A { ƒ visit(&self, d: u64) → u64 ! ∅ ↓ d { b ≔ B { k: 1u64 }; walk(&b, d) } }
⊐ Visit for B { ƒ visit(&self, d: u64) → u64 ! ∅ ↓ d { a ≔ A { k: 1u64 }; walk(&a, d) } }
";
    let c = codes(src);
    assert!(c.iter().any(|c| c == "E0702"), "{c:?}");
}

#[test]
fn too_many_target_sets_are_rejected_with_a_clear_message_in_any_order() {
    let messages = |src: String| -> Vec<String> {
        let mut m: Vec<String> = diags(&src).into_iter().map(|d| d.1).collect();
        m.sort();
        m
    };
    let one = messages(many(17));
    assert!(
        one.iter()
            .any(|m| m.contains("17 bộ đích") && m.contains("trần 16") && m.contains("<C0 as ")),
        "{one:?}"
    );
    // đảo thứ tự khai báo các kiểu
    let decls = many(17);
    let mut lines: Vec<&str> = decls[DECLS.len()..].lines().collect();
    lines.reverse();
    assert_eq!(one, messages(format!("{DECLS}{}\n", lines.join("\n"))));
}

/// ADR-M8-34: MỖI bộ đích phải được kiểm: `B` đo bằng `e`, mà `walk` đưa `e = d + 9`.
#[test]
fn every_target_set_is_checked_not_only_the_first() {
    let decls = "⊏ Visit { ƒ visit(&self, d: u64, e: u64) → u64 ! ∅ ↓ d; }
▢ A { k: u64 }
▢ B { k: u64 }
ƒ walk<V: Visit>(v: &V, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 ∨ d > 100u64 { 0u64 } ⇝ { v.visit(d - 1u64, d + 9u64) } }
";
    let a = "⊐ Visit for A { ƒ visit(&self, d: u64, e: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 { self.k } ⇝ { walk(self, d - 1u64) } } }\n";
    let b = "⊐ Visit for B { ƒ visit(&self, d: u64, e: u64) → u64 ! ∅ ↓ e { ⎇ e == 0u64 { self.k } ⇝ { walk(self, e - 1u64) } } }\n";
    let use_a = "ƒ use_a(a: &A) → u64 ! ∅ { walk(a, 5u64) }\n";
    let use_b = "ƒ use_b(b: &B) → u64 ! ∅ { walk(b, 5u64) }\n";
    for src in [
        format!("{decls}{a}{b}{use_a}{use_b}"),
        format!("{decls}{b}{a}{use_b}{use_a}"),
    ] {
        let c = codes(&src);
        assert!(c.iter().any(|c| c == "E0702"), "PHẢI bác: {src}\n{c:?}");
    }
}

/// ADR-M8-34: lời gọi trực tiếp giữ nguyên biến thể trong các bản sao vẫn là một vòng của CÙNG một hàm; báo đúng một lần.
#[test]
fn a_self_call_that_keeps_the_variant_is_rejected_once_across_copies() {
    let src = "⊏ Visit { ƒ visit(&self, d: u64) → u64 ! ∅ ↓ d; }
▢ A { k: u64 }
▢ B { k: u64 }
ƒ walk<V: Visit, W: Visit>(v: &V, w: &W, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 { 0u64 } ⇝ { v.visit(d - 1u64) +% walk(w, v, d) } }
⊐ Visit for A { ƒ visit(&self, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 { self.k } ⇝ { walk(self, self, d - 1u64) } } }
⊐ Visit for B { ƒ visit(&self, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 { self.k } ⇝ { walk(self, self, d - 1u64) } } }
ƒ use_ab(a: &A, b: &B) → u64 ! ∅ { walk(a, b, 5u64) }
";
    assert_eq!(codes(src), vec!["E0702".to_string()], "{src}");
}

// Lời gọi trait trong hàm generic chưa từng được gọi với kiểu cụ thể: đích chưa biết nên giữ E0703 (không đổi thành gọi thẳng).
#[test]
fn a_trait_call_from_a_never_instantiated_generic_stays_unverified() {
    let src = "⊏ Visit { ƒ visit(&self, n: u64, d: u64) → u64 ! ∅ ↓ d; }
▢ A { k: u64 }
ƒ walk<V: Visit>(v: &V, n: u64, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 { 0u64 } ⇝ { v.visit(n, d - 1u64) +% hop(v, n, d) } }
ƒ hop<V: Visit>(v: &V, n: u64, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 { 0u64 } ⇝ { v.visit(n, d - 1u64) } }
⊐ Visit for A { ƒ visit(&self, n: u64, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 { self.k } ⇝ { other(n, d - 1u64) } } }
ƒ other(n: u64, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 { 0u64 } ⇝ { a ≔ A { k: n }; hop(&a, n, d / 2u64) } }
";
    assert_eq!(codes(src), vec!["E0703".to_string()], "{src}");
}

// Trần 16 đếm số BỘ ĐÍCH khác nhau, không đếm số instance: hai đích, hai mươi instance vẫn kiểm được.
#[test]
fn instances_with_the_same_targets_are_checked_once() {
    let mut src = DECLS.replace(
        "ƒ walk<V: Visit>(v: &V, n: u64, d: u64)",
        "ƒ walk<V: Visit, T>(v: &V, t: &T, n: u64, d: u64)",
    );
    for ty in ["A", "B"] {
        src += &format!(
            "⊐ Visit for {ty} {{ ƒ visit(&self, n: u64, d: u64) → u64 ! ∅ ↓ d {{ ⎇ d == 0u64 {{ self.k }} ⇝ {{ walk(self, &n, n, d - 1u64) }} }} }}\n"
        );
    }
    for i in 0..20 {
        src += &format!(
            "▢ T{i} {{ k: u64 }}\nƒ use{i}(a: &A, t: &T{i}) → u64 ! ∅ {{ walk(a, t, 1u64, 5u64) }}\n"
        );
    }
    assert_eq!(codes(&src), Vec::<String>::new(), "{src}");
}
