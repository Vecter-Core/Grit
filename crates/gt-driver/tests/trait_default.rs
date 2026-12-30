//! Phương thức mặc định trong trait (edition 2, ADR-P2-19).
#[cfg(feature = "llvm")]
#[path = "support/test_dir.rs"]
mod test_dir;
#[cfg(feature = "llvm")]
use test_dir::TestDir;

use gt_driver::{CheckResult, Options, RunEnd, check};
use gt_resolve::SourceInput;

fn checked(src: &str, edition: u32) -> CheckResult {
    let opts = Options {
        edition,
        ..Options::default()
    };
    check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &opts,
    )
    .expect("đầu vào hợp lệ")
}

fn errors(src: &str, edition: u32) -> Vec<String> {
    let mut v: Vec<String> = checked(src, edition)
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .filter(|c| c.starts_with('E'))
        .collect();
    v.sort();
    v.dedup();
    v
}

/// giá trị `main` trả về, trên thông dịch MIR và (khi có) exe LLVM
fn run(src: &str, want: u64) {
    let mut res = checked(src, 2);
    let errs: Vec<String> = res
        .report
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str().starts_with('E'))
        .map(|d| format!("{}: {}", d.code.as_str(), d.message))
        .collect();
    assert!(errs.is_empty(), "gritc từ chối: {errs:?}\n{src}");
    let want = want.to_string();
    // thông dịch in `Int(n, U64)`, exe in `n`
    let number = |v: Option<String>| {
        let v = v.unwrap_or_default();
        let v = v.strip_prefix("Int(").unwrap_or(&v);
        v.split(',').next().unwrap_or_default().to_string()
    };
    #[cfg(feature = "llvm")]
    {
        use gt_driver::pipeline::{attestation, mir_dump};
        let att = {
            let art = res.open_gate().expect("cổng mở");
            attestation(&res, &mir_dump(art))
        };
        let dir = TestDir::new("gt-traitdef");
        for prof in [gt_codegen_llvm::Opt::Dev, gt_codegen_llvm::Opt::ReleaseO2] {
            let exe = dir.join("t.exe");
            gt_driver::native::build_exe_profile(
                res.open_gate().expect("cổng"),
                &exe,
                true,
                &att,
                prof,
            )
            .unwrap_or_else(|e| panic!("backend lỗi: {e}\n{src}"));
            let r =
                gt_driver::native::run_exe_timeout(&exe, Some(std::time::Duration::from_secs(30)));
            let _ = std::fs::remove_file(&exe);
            assert_eq!(r.end, RunEnd::Normal, "exe {:?}\n{src}", r.end);
            assert_eq!(number(r.value), want, "exe\n{src}");
        }
    }
    let art = res.take_gated().expect("cổng mở");
    let r = gt_driver::runner::run_main(art);
    assert_eq!(r.end, RunEnd::Normal, "thông dịch {:?}\n{src}", r.end);
    assert_eq!(number(r.value), want, "thông dịch\n{src}");
}

const SHAPE: &str = "⊏ Shape {
  ƒ area(&self) → u64 ! ∅;
  ƒ twice(&self) → u64 ! ∅ { self.area() *% 2u64 }
  ƒ four(&self) → u64 ! ∅ { self.twice() *% 2u64 }
}
▢ Sq { a: u64 }
▢ Odd { a: u64 }
⊐ Shape for Sq { ƒ area(&self) → u64 ! ∅ { self.a *% self.a } }
⊐ Shape for Odd {
  ƒ area(&self) → u64 ! ∅ { self.a }
  ƒ twice(&self) → u64 ! ∅ { self.a +% 100u64 }
}
";

#[test]
fn an_impl_without_the_method_runs_the_default_and_an_override_wins() {
    // Sq(3): area 9, twice 18 (mặc định), four 36. Odd(5): twice 105 (ghi đè), four 210 (mặc định gọi bản ghi đè)
    let src = format!(
        "{SHAPE}ƒ main() → u64 ! ∅ {{ s ≔ Sq {{ a: 3u64 }}; o ≔ Odd {{ a: 5u64 }}; s.twice() +% s.four() *% 1000u64 +% o.four() *% 1000000u64 }}\n"
    );
    run(&src, 18 + 36 * 1000 + 210 * 1_000_000);
    // gọi THẲNG bản ghi đè trên kiểu cụ thể: thân mặc định không được thành ứng viên thứ hai
    let direct = format!("{SHAPE}ƒ main() → u64 ! ∅ {{ o ≔ Odd {{ a: 5u64 }}; o.twice() }}\n");
    run(&direct, 105);
}

#[test]
fn a_default_method_is_reached_through_a_generic_bound() {
    let src = format!(
        "{SHAPE}ƒ g<T: Shape>(x: &T) → u64 ! ∅ {{ x.four() }}
ƒ main() → u64 ! ∅ {{ s ≔ Sq {{ a: 2u64 }}; o ≔ Odd {{ a: 1u64 }}; g(&s) *% 1000u64 +% g(&o) }}\n"
    );
    run(&src, 16 * 1000 + 202);
}

#[test]
fn a_default_method_may_have_its_own_type_parameters_and_arguments() {
    let src = "⊏ Tag {
  ƒ id(&self) → u64 ! ∅;
  ƒ pick<U: Tag>(&self, o: &U, n: u64) → u64 ! ∅ { self.id() *% 100u64 +% o.id() *% 10u64 +% n }
}
▢ A { }
▢ B { }
⊐ Tag for A { ƒ id(&self) → u64 ! ∅ { 1u64 } }
⊐ Tag for B { ƒ id(&self) → u64 ! ∅ { 2u64 } }
ƒ main() → u64 ! ∅ { a ≔ A { }; b ≔ B { }; a.pick(&b, 3u64) *% 1000u64 +% b.pick(&a, 4u64) }
";
    run(src, 123 * 1000 + 214);
}

#[test]
fn edition_1_keeps_rejecting_a_body_in_a_trait() {
    assert_eq!(errors(SHAPE, 1), ["E0101"]);
}

#[test]
fn a_method_without_a_default_is_still_required() {
    let src = "⊏ T { ƒ a(&self) → u64 ! ∅; ƒ b(&self) → u64 ! ∅ { 1u64 } }
▢ X { }
⊐ T for X { }
ƒ main() ! ∅ { }
";
    assert_eq!(errors(src, 2), ["E0311"]);
}

#[test]
fn a_default_body_is_checked_even_when_nothing_uses_it() {
    for (body, code) in [
        ("{ true }", "E0302"),
        ("{ self.missing() }", "E0303"),
        ("{ 7u64 }", ""),
    ] {
        let src = format!("⊏ T {{ ƒ b(&self) → u64 ! ∅ {body} }}\nƒ main() ! ∅ {{ }}\n");
        let got = errors(&src, 2);
        assert_eq!(got.is_empty(), code.is_empty(), "{src}{got:?}");
    }
}

#[test]
fn recursion_through_a_default_method_is_rejected() {
    // mặc định → bản của impl → mặc định
    let cycle = "⊏ T {
  ƒ a(&self) → u64 ! ∅ { self.b() }
  ƒ b(&self) → u64 ! ∅;
}
▢ X { }
⊐ T for X { ƒ b(&self) → u64 ! ∅ { self.a() } }
ƒ main() ! ∅ { }
";
    // mặc định tự gọi mình
    let own = "⊏ T { ƒ a(&self) → u64 ! ∅ { self.a() } }
▢ X { }
⊐ T for X { }
ƒ main() ! ∅ { }
";
    // hai mặc định gọi nhau, qua ràng buộc generic
    let pair = "⊏ T {
  ƒ a(&self) → u64 ! ∅ { g(self) }
  ƒ b(&self) → u64 ! ∅ { self.a() }
}
ƒ g<U: T>(x: &U) → u64 ! ∅ { x.b() }
▢ X { }
⊐ T for X { }
ƒ main() ! ∅ { }
";
    for src in [cycle, own, pair] {
        let got = errors(src, 2);
        assert!(
            got.iter().any(|c| c.starts_with("E07")),
            "phải bị bộ kiểm dừng bác: {got:?}\n{src}"
        );
    }
}

#[test]
fn a_default_method_may_not_carry_contracts() {
    let src = "⊏ T { ƒ a(&self, n: u64) → u64 ! ∅ ⊳ n < 10u64 { n +% 1u64 } }
ƒ main() ! ∅ { }
";
    assert_eq!(errors(src, 2), ["E0311"]);
}

#[test]
fn a_default_body_may_not_exceed_its_declared_effects() {
    let src = "■ N: u64 ≔ 0u64;
ƒ spin() ! {div} { ⟳ true { } }
⊏ T { ƒ a(&self) → u64 ! ∅ { spin(); 0u64 } }
ƒ main() ! ∅ { }
";
    assert!(!errors(src, 2).is_empty(), "{:?}", errors(src, 2));
}

#[test]
fn a_default_body_is_resolved_in_the_module_of_the_trait() {
    let src = "▦ m {
  □ K: u64 ≔ 41u64;
  ƒ helper() → u64 ! ∅ { K }
  ◈ ⊏ N { ƒ one(&self) → u64 ! ∅ { helper() +% 1u64 } }
}
▢ H { }
ƒ helper() → u64 ! ∅ { 0u64 }
⊐ m::N for H { }
ƒ main() → u64 ! ∅ { z ≔ H { }; z.one() }
";
    run(src, 42);
}

#[test]
fn a_default_method_is_borrow_checked() {
    let src = "⊏ Get { ƒ raw(&self) → &u64 ! ∅; ƒ again(&self) → &u64 ! ∅ { self.raw() } }
▢ H { x: u64 }
⊐ Get for H { ƒ raw(&self) → &u64 ! ∅ { &self.x } }
ƒ main() → u64 ! ∅ { μz ≔ H { x: 1u64 }; r ≔ z.again(); z.x ← 2u64; *r }
";
    assert_eq!(errors(src, 2), ["E0406"]);
    let ok = "⊏ Bump { ƒ slot(&!self) → &!u64 ! ∅; ƒ bump(&!self) ! ∅ { p ≔ self.slot(); *p ← *p +% 1u64; } }
▢ H { x: u64 }
⊐ Bump for H { ƒ slot(&!self) → &!u64 ! ∅ { &!self.x } }
ƒ main() → u64 ! ∅ { μz ≔ H { x: 1u64 }; z.bump(); z.bump(); z.x }
";
    run(ok, 3);
}

#[test]
fn a_default_method_works_on_a_generic_impl_and_two_traits_are_ambiguous() {
    let src = "⊏ N { ƒ val(&self) → u64 ! ∅; ƒ get(&self, i: usize) → u64 ! ∅ { a ≔ [self.val(); 2]; a[i] } }
▢ W<T> { t: T }
⊐<T> N for W<T> { ƒ val(&self) → u64 ! ∅ { 7u64 } }
ƒ main() → u64 ! ∅ { w ≔ W { t: 3u64 }; v ≔ W { t: true }; w.get(1usize) *% 10u64 +% v.get(0usize) }
";
    run(src, 77);
    let two = "⊏ A { ƒ v(&self) → u64 ! ∅ { 1u64 } }
⊏ B { ƒ v(&self) → u64 ! ∅ { 2u64 } }
▢ H { }
⊐ A for H { }
⊐ B for H { }
ƒ main() → u64 ! ∅ { z ≔ H { }; z.v() }
";
    assert_eq!(errors(two, 2), ["E0309"]);
}

#[test]
fn a_contract_may_not_reach_spawn_through_a_default_method() {
    // một impl ghi đè không tạo luồng không che được thân mặc định có tạo luồng
    let src = "#level(\"1\")
ƒ worker(n: u32) ! ∅ { }
⊏ S { ƒ go(&self) → bool ! ∅ { spawn(worker, 1u32); true } }
▢ H { }
⊐ S for H { }
▢ Q { }
⊐ S for Q { ƒ go(&self) → bool ! ∅ { true } }
ƒ f(z: &H) → u64 ! ∅ ⊳ z.go() { 0u64 }
ƒ main() ! ∅ { }
";
    assert!(
        errors(src, 2).contains(&"E0801".to_string()),
        "{:?}",
        errors(src, 2)
    );
}

#[test]
fn a_default_body_survives_formatting() {
    let src = "⊏ N {
    ƒ a(&self) → u64 ! ∅;
    // chú thích
    ƒ b(&self) → u64 ! ∅ {
        self.a()
    }
}
";
    let once =
        gt_fmt::format_with_edition("main.gt", src, 2).unwrap_or_else(|_| panic!("fmt từ chối"));
    assert!(once.contains("self.a()"), "{once}");
    let twice = gt_fmt::format_with_edition("main.gt", &once, 2)
        .unwrap_or_else(|_| panic!("fmt từ chối lần hai"));
    assert_eq!(once, twice);
}

#[test]
fn a_default_is_offered_only_where_the_impl_header_and_its_bounds_hold() {
    let src = "⊏ Mark { ƒ mark(&self) → u64 ! ∅; }
⊏ N { ƒ one(&self) → u64 ! ∅ { 1u64 } }
▢ W<T> { t: T }
▢ Yes { }
▢ No { }
⊐ Mark for Yes { ƒ mark(&self) → u64 ! ∅ { 0u64 } }
⊐<T: Mark> N for W<T> { }
ƒ main() → u64 ! ∅ { w ≔ W { t: Yes { } }; w.one() }
";
    run(src, 1);
    let no = src.replace("t: Yes { } }", "t: No { } }");
    assert_eq!(errors(&no, 2), ["E0309"]);
}

#[test]
fn defaults_are_found_past_inherent_impls_and_traits_without_the_method() {
    let src = "⊏ Other { ƒ other(&self) → u64 ! ∅ { 9u64 } }
⊏ N { ƒ one(&self) → u64 ! ∅ { 1u64 } }
▢ H { }
⊐ H { ƒ own(&self) → u64 ! ∅ { 5u64 } }
⊐ Other for H { }
⊐ N for H { }
ƒ main() → u64 ! ∅ { z ≔ H { }; z.one() *% 100u64 +% z.own() *% 10u64 +% z.other() }
";
    run(src, 159);
}

#[test]
fn a_default_method_on_an_array_receiver_keeps_the_array() {
    let src = "⊏ N { ƒ one(&self) → u64 ! ∅ { 1u64 } }
⊐ N for [u64; 2] { }
ƒ main() → u64 ! ∅ { a ≔ [3u64; 2]; a.one() }
";
    run(src, 1);
}

#[test]
fn a_loop_with_a_variant_inside_a_default_body_is_accepted() {
    let src = "⊏ N { ƒ down(&self) → u64 ! ∅ { μi ≔ 3u64; ⟳ i > 0u64 ↓ i { i ← i - 1u64; } i } }
▢ H { }
⊐ N for H { }
ƒ main() → u64 ! ∅ { z ≔ H { }; z.down() }
";
    run(src, 0);
}

#[test]
fn a_bound_in_scope_does_not_hide_a_default_on_a_concrete_type() {
    let src = "⊏ Other { ƒ other(&self) → u64 ! ∅; }
⊏ N { ƒ one(&self) → u64 ! ∅ { 1u64 } }
▢ H { }
⊐ Other for H { ƒ other(&self) → u64 ! ∅ { 2u64 } }
⊐ N for H { }
ƒ g<X: Other, Y: N>(x: &X, y: &Y, h: &H) → u64 ! ∅ { x.other() *% 100u64 +% y.one() *% 10u64 +% h.one() }
ƒ main() → u64 ! ∅ { h ≔ H { }; g(&h, &h, &h) }
";
    run(src, 211);
}

#[test]
fn a_blanket_impl_and_a_bound_give_one_candidate() {
    let src = "⊏ N { ƒ one(&self) → u64 ! ∅ { 1u64 } }
⊐<T> N for T { }
ƒ g<X: N>(x: &X) → u64 ! ∅ { x.one() }
ƒ main() → u64 ! ∅ { n ≔ 3u64; g(&n) }
";
    run(src, 1);
    // người nhận đúng kiểu tham số (chuỗi bắt đầu ở `X`): ràng buộc và impl phủ không được thành hai ứng viên
    let by_value = "⊏ N { ƒ one(self) → u64 ! ∅ { 1u64 } }
⊏ Other { ƒ other(&self) → u64 ! ∅ { 2u64 } }
⊐<T> N for T { }
⊐<T> Other for T { }
ƒ g<X: N>(x: X) → u64 ! ∅ { x.one() }
ƒ h<X: Other>(x: X) → u64 ! ∅ { x.one() }
ƒ main() → u64 ! ∅ { g(3u64) *% 10u64 +% h(4u64) }
";
    run(by_value, 11);
}

#[test]
fn a_contract_looks_only_at_methods_of_the_called_trait() {
    // bản ghi đè có tạo luồng: phải bị thấy dù thân mặc định thuần
    let bad = "#level(\"1\")
ƒ worker(n: u32) ! ∅ { }
⊏ S { ƒ go(&self) → bool ! ∅ { true } }
▢ H { }
⊐ S for H { ƒ go(&self) → bool ! ∅ { spawn(worker, 1u32); true } }
▢ Q { }
⊐ S for Q { }
ƒ f(z: &Q) → u64 ! ∅ ⊳ z.go() { 0u64 }
ƒ main() ! ∅ { }
";
    assert!(
        errors(bad, 2).contains(&"E0801".to_string()),
        "{:?}",
        errors(bad, 2)
    );
    // trait khác và phương thức khác có tạo luồng không được làm hỏng hợp đồng gọi `S::go`
    let good = "#level(\"1\")
ƒ worker(n: u32) ! ∅ { }
⊏ S { ƒ go(&self) → bool ! ∅ { true }  ƒ other(&self) → bool ! ∅ { spawn(worker, 1u32); true } }
⊏ T { ƒ go(&self) → bool ! ∅ { spawn(worker, 1u32); true } }
▢ H { }
⊐ S for H { }
▢ U { }
⊐ T for U { ƒ go(&self) → bool ! ∅ { spawn(worker, 2u32); true } }
ƒ f(z: &H) → u64 ! ∅ ⊳ z.go() { 0u64 }
ƒ main() ! ∅ { }
";
    assert_eq!(errors(good, 2), Vec::<String>::new());
}

#[test]
fn a_generic_contract_sees_default_bodies_of_the_called_method_only() {
    // lời gọi qua ràng buộc chưa biết impl: thân mặc định có tạo luồng phải bị thấy
    let bad = "#level(\"1\")
ƒ worker(n: u32) ! ∅ { }
⊏ S { ƒ go(&self) → bool ! ∅ { spawn(worker, 1u32); true } }
ƒ f<T: S>(z: &T) → u64 ! ∅ ⊳ z.go() { 0u64 }
ƒ main() ! ∅ { }
";
    assert!(
        errors(bad, 2).contains(&"E0801".to_string()),
        "{:?}",
        errors(bad, 2)
    );
    // thân mặc định của phương thức KHÁC có tạo luồng không làm hỏng hợp đồng gọi `go`
    let good = "#level(\"1\")
ƒ worker(n: u32) ! ∅ { }
⊏ S { ƒ go(&self) → bool ! ∅ { true }  ƒ other(&self) → bool ! ∅ { spawn(worker, 1u32); true } }
ƒ f<T: S>(z: &T) → u64 ! ∅ ⊳ z.go() { 0u64 }
ƒ main() ! ∅ { }
";
    assert_eq!(errors(good, 2), Vec::<String>::new());
}

/// Đọc chéo (phiên khớp mẫu): đệ quy qua `□` → hàm generic → thân mặc định phải bị bác, không được xanh rồi chạy không dừng.
#[test]
fn a_constant_cycle_through_a_default_method_is_rejected() {
    let src = "▢ X { n: u64 }
⊐ Copy for X { }
⊏ Tr { ƒ m(&self) → u64 ! ∅ { K } }
⊐ Tr for X { }
ƒ g<T: Tr>(x: &T) → u64 ! ∅ { x.m() }
□ K: u64 ≔ g(&X { n: 0u64 });
ƒ main() → u64 ! ∅ { K }
";
    assert_eq!(errors(src, 2), ["E0703"]);
}

/// V3-35: đệ quy vô hạn trong impl generic chưa ai gọi vẫn phải bị bác, kể cả khi thân mặc định đã có bản cụ thể.
#[test]
fn an_unused_generic_impl_recursing_through_defaults_is_rejected() {
    // ca hai: phương thức mặc định có tham số kiểu riêng
    for (sig, call) in [("a(&self)", "a()"), ("a<U: Copy>(&self, u: U)", "a(0u8)")] {
        let src = format!(
            "⊏ Tr {{ ƒ {sig} → u64 ! ∅ {{ self.b() }}  ƒ b(&self) → u64 ! ∅ {{ 1u64 }} }}
▢ X {{ }}
▢ W<V> {{ v: V }}
⊐ Tr for X {{ }}
⊐<V> Tr for W<V> {{ ƒ b(&self) → u64 ! ∅ {{ self.{call} }} }}
ƒ main() → u64 ! ∅ {{ x ≔ X {{ }}; x.{call} }}
"
        );
        assert_eq!(errors(&src, 2), ["E0703"], "{src}");
    }
}

/// Vị từ là thân mặc định đọc ô ghi được trong `self` không phải sự kiện ổn định: `⊳` phải còn được kiểm sau phép ghi.
#[cfg(feature = "llvm")]
#[test]
fn a_default_predicate_over_an_atomic_keeps_the_precondition_check() {
    let src = "▢ H { a: Atomic<u32> }
⊏ Z { ƒ raw(&self) → u32 ! ∅;  ƒ zero(&self) → bool ! ∅ { self.raw() == 0u32 } }
⊐ Z for H { ƒ raw(&self) → u32 ! ∅ { self.a.load(AtomicOrdering::SeqCst) } }
ƒ need(h: &H) → u64 ! ∅ ⊳ h.zero() { 1u64 }
ƒ main() → u64 ! ∅ { h ≔ H { a: Atomic::new(0u32) }; ⎇ h.zero() { h.a.store(1u32, AtomicOrdering::SeqCst); need(&h) } ⇝ { 0u64 } }
";
    let res = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &Options {
            edition: 2,
            checks: gt_oblig::driver::Checks::Proven,
            ..Options::default()
        },
    )
    .expect("check");
    assert!(res.verdict.allows_output(), "{:?}", res.report);
    let att = {
        let art = res.open_gate().expect("cổng");
        gt_driver::pipeline::attestation(&res, &gt_driver::pipeline::mir_dump(art))
    };
    let dir = TestDir::new("gt-traitdef-pred");
    let exe = dir.join("p.exe");
    gt_driver::native::build_exe_profile(
        res.open_gate().expect("cổng"),
        &exe,
        true,
        &att,
        gt_codegen_llvm::Opt::Dev,
    )
    .unwrap_or_else(|e| panic!("backend lỗi: {e}"));
    let r = gt_driver::native::run_exe_timeout(&exe, Some(std::time::Duration::from_secs(30)));
    assert_ne!(r.end, RunEnd::Normal, "⊳ sai mà chạy bình thường");
}

/// Bot review PR 59: chọn thân mặc định phải ép đầu đề impl như chọn phương thức viết tay (trước đây xanh rồi ICE E9901 ở codegen).
#[test]
fn choosing_a_default_method_commits_the_impl_header() {
    let head = "⊏ N { ƒ one(&self) → u64 ! ∅ { 1u64 } }\n▢ W<T> { t: T }\n";
    let main = "ƒ main() → u64 ! ∅ { w ≔ W { t: 3 }; w.one() }\n";
    run(&format!("{head}⊐ N for W<u8> {{ }}\n{main}"), 1);
    let two = format!("{head}⊐ N for W<u8> {{ }}\n⊐ N for W<u16> {{ }}\n{main}");
    assert_eq!(errors(&two, 2), ["E0309"]);
    let bound = format!(
        "⊏ Mark {{ ƒ m(&self) → u64 ! ∅; }}\n{head}⊐ Mark for u8 {{ ƒ m(&self) → u64 ! ∅ {{ 0u64 }} }}\n⊐<T: Mark> N for W<T> {{ }}\n{main}"
    );
    assert!(!errors(&bound, 2).is_empty(), "{bound}");
}

/// FB-FNTRAIT-1 áp cho impl viết tay; impl thừa kế thân mặc định không có thân để kiểm ⇒ thân mặc định không được mang kiểu hàm nhắc `Self`.
#[test]
fn a_default_method_may_not_take_a_function_type_that_mentions_self() {
    for sig in ["f: ƒ(&i32) → Self ! ∅", "f: Option<ƒ(&i32) → Self ! ∅>"] {
        let src = format!(
            "⊏ Tr {{ ƒ mk(&self, {sig}) → u64 ! ∅ {{ 1u64 }} }}\nƒ main() → u64 ! ∅ {{ 1u64 }}\n"
        );
        assert_eq!(errors(&src, 2), ["E0311"], "{src}");
    }
}

#[test]
fn a_recursive_default_is_rejected_even_without_an_impl() {
    for t in [
        "⊏ T { ƒ a(&self) → u64 ! ∅ { self.a() } }",
        "⊏ T { ƒ a(&self) → u64 ! ∅ { self.b() } ƒ b(&self) → u64 ! ∅ { self.a() } }",
        "⊏ T { ƒ a(&self) → u64 ! ∅ { g(self) } }\nƒ g<S: T>(s: &S) → u64 ! ∅ { s.a() }",
        "⊏ T { ƒ a<U>(&self, u: &U) → u64 ! ∅ { self.a(u) } }",
    ] {
        let src = format!("{t}\nƒ main() ! ∅ {{ }}\n");
        assert_eq!(errors(&src, 2), ["E0703"], "{src}");
    }
}

#[test]
fn defaults_without_an_impl_that_do_not_recurse_are_accepted() {
    for t in [
        "⊏ T { ƒ a(&self) → u64 ! ∅ { self.b() } ƒ b(&self) → u64 ! ∅ { 1u64 } }",
        "⊏ T { ƒ a(&self) → u64 ! ∅ { self.b() } ƒ b(&self) → u64 ! ∅; }",
        "⊏ T { ƒ a(&self) → u64 ! ∅ { g(self) } ƒ b(&self) → u64 ! ∅ { 1u64 } }\nƒ g<S: T>(s: &S) → u64 ! ∅ { s.b() }",
        // mọi impl ghi đè một trong hai: bản mặc định của cặp đệ quy không bao giờ chạy cùng nhau
        "⊏ T { ƒ a(&self) → u64 ! ∅ { self.b() } ƒ b(&self) → u64 ! ∅ { self.a() } }\n▢ H { }\n⊐ T for H { ƒ b(&self) → u64 ! ∅ { 1u64 } }",
    ] {
        let src = format!("{t}\nƒ main() ! ∅ {{ }}\n");
        assert_eq!(errors(&src, 2), Vec::<String>::new(), "{src}");
    }
}

/// ADR-M8-17: `self.m()` trong thân mặc định của chính `m` là đệ quy trực tiếp, `↓` được kiểm như hàm thường.
#[test]
fn self_recursion_of_a_default_method_is_checked_against_its_variant() {
    let prog = |step: &str| {
        format!(
            "⊏ N {{ ƒ down(&self, n: u64) → u64 ! ∅ ↓ n {{ ⎇ n == 0u64 {{ 7u64 }} ⇝ {{ self.down({step}) }} }} }}
▢ H {{ }}
⊐ N for H {{ }}
ƒ main() → u64 ! ∅ {{ h ≔ H {{ }}; h.down(3u64) }}
"
        )
    };
    run(&prog("n - 1u64"), 7);
    for step in ["n", "n +% 1u64"] {
        assert_eq!(errors(&prog(step), 2), ["E0702"], "{step}");
    }
}

/// ADR-M8-17: thân chưa ai gọi (trait chưa có impl, hoặc impl generic) vẫn phải kiểm `↓`.
#[test]
fn an_uncalled_recursive_default_is_still_checked() {
    let tr = "⊏ N { ƒ down(&self, n: u64) → u64 ! ∅ ↓ n { ⎇ n == 0u64 { 0u64 } ⇝ { self.down(n +% 1u64) } } }
";
    for tail in ["", "▢ W<X> { x: X }\n⊐<X> N for W<X> { }\n"] {
        let src = format!("{tr}{tail}ƒ main() ! ∅ {{ }}\n");
        assert_eq!(errors(&src, 2), ["E0702"], "{src}");
    }
}

/// ADR-M8-17 và ADR-M8-33: vòng qua phương thức KHÁC của trait hoặc kiểu khác `Self` được kiểm khi mỗi lời gọi có đúng một đích (không giảm
/// thì E0702); đích phụ thuộc kiểu (impl generic chưa ai gọi) vẫn E0703.
#[test]
fn other_recursion_through_a_default_stays_rejected() {
    let mutual = "⊏ N {
    ƒ a(&self, n: u64) → u64 ! ∅ ↓ n { ⎇ n == 0u64 { 0u64 } ⇝ { self.b(n) } }
    ƒ b(&self, n: u64) → u64 ! ∅ ↓ n { ⎇ n == 0u64 { 0u64 } ⇝ { self.a(n) } }
}
";
    for (tail, code) in [
        (
            "▢ H { }\n⊐ N for H { }\nƒ main() → u64 ! ∅ { h ≔ H { }; h.a(3u64) }\n",
            "E0702",
        ),
        (
            "▢ W<X> { x: X }\n⊐<X> N for W<X> { }\nƒ main() ! ∅ { }\n",
            "E0703",
        ),
    ] {
        let src = format!("{mutual}{tail}");
        let got = errors(&src, 2);
        assert!(
            !got.is_empty() && got.iter().all(|c| c == code),
            "{got:?}\n{src}"
        );
    }
    let other_type = "▢ H { }
▢ W<X> { x: X }
⊏ N { ƒ down(&self, n: u64) → u64 ! ∅ ↓ n { ⎇ n == 0u64 { 0u64 } ⇝ { h ≔ H { }; h.down(n - 1u64) } } }
⊐ N for H { }
ƒ main() → u64 ! ∅ { h ≔ H { }; h.down(3u64) }
";
    run(other_type, 0);
    let stuck = other_type.replace("h.down(n - 1u64)", "h.down(n)");
    assert_eq!(errors(&stuck, 2), ["E0702"], "{stuck}");
}

/// ADR-M8-17: impl ghi đè và impl dùng bản mặc định đệ quy sống cạnh nhau.
#[test]
fn an_override_next_to_a_recursive_default() {
    let src = "⊏ N { ƒ down(&self, n: u64) → u64 ! ∅ ↓ n { ⎇ n == 0u64 { 1u64 } ⇝ { self.down(n - 1u64) } } }
▢ A { }
▢ B { }
⊐ N for A { ƒ down(&self, n: u64) → u64 ! ∅ { n } }
⊐ N for B { }
ƒ g<X: N>(x: &X) → u64 ! ∅ { x.down(5u64) }
ƒ main() → u64 ! ∅ { a ≔ A { }; b ≔ B { }; g(&a) *% 10u64 +% g(&b) }
";
    run(src, 51);
}

/// ADR-M8-33: thân mặc định dùng chung với impl generic không được đổi lời gọi sang một đích riêng.
#[test]
fn a_default_body_shared_with_a_generic_impl_keeps_the_call_indirect() {
    // thân mặc định `go` chạy cho `A` và cho mọi `W<X>`: `W::step` không giảm, không được đổi lời gọi sang riêng `A::step`
    let src = "⊏ T { ƒ go(&self, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 { 0u64 } ⇝ { self.step(d - 1u64) } } ƒ step(&self, d: u64) → u64 ! ∅ ↓ d; }
▢ A { k: u64 }
▢ W<X> { x: X }
⊐ T for A { ƒ step(&self, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 { self.k } ⇝ { self.go(d - 1u64) } } }
⊐ <X> T for W<X> { ƒ step(&self, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 { 0u64 } ⇝ { self.go(d + 1u64) } } }
";
    let c = errors(src, 2);
    assert!(c.iter().any(|c| c == "E0702" || c == "E0703"), "{c:?}");
}

/// ADR-M8-33: có instance "mẫu" chưa biết đích thì không đổi lời gọi, dù mọi instance đã biết trỏ tới cùng một đích: `W::step` đo bằng `e`.
#[test]
fn an_unknown_instance_blocks_the_direct_call_even_with_one_known_target() {
    let src = "⊏ T { ƒ go(&self, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 ∨ d > 100u64 { 0u64 } ⇝ { self.step(d - 1u64, d + 9u64) } } ƒ step(&self, d: u64, e: u64) → u64 ! ∅ ↓ d; }
▢ A { k: u64 }
▢ W<X> { x: X }
⊐ T for A { ƒ step(&self, d: u64, e: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 { self.k } ⇝ { self.go(d - 1u64) } } }
⊐ <X> T for W<X> { ƒ step(&self, d: u64, e: u64) → u64 ! ∅ ↓ e { ⎇ e == 0u64 { 0u64 } ⇝ { self.go(e - 1u64) } } }
";
    let c = errors(src, 2);
    assert!(c.iter().any(|c| c == "E0703"), "{c:?}");
}
