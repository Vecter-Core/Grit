//! ADR-M8-47: bộ soát độc lập cho đệ quy. Gọi thẳng bộ soát, KHÔNG qua luật M8.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_oblig::driver::build_prog_info;
use gt_term::rec_check::unconfirmed;

fn refused(src: &str) -> Vec<&'static str> {
    let src = format!("{src}\nƒ main() ! ∅ {{ }}\n");
    let (t, m) = common::mir(&src);
    assert!(
        m.report.diagnostics.is_empty(),
        "{:?}\n{src}",
        common::mir_codes(&m)
    );
    unconfirmed(&t, &m, &build_prog_info(&t, &m))
        .iter()
        .map(|u| u.why)
        .collect()
}

#[test]
fn the_recursion_checker_confirms_ordinary_recursion() {
    for src in [
        "ƒ f(n: u64) ! ∅ ↓ n { ⎇ n == 0u64 { ⏎; } f(n - 1u64); }",
        "ƒ f(n: u64) ! ∅ ↓ n { ⎇ n > 0u64 { f(n / 2u64); } }",
        "ƒ g(a: u64, b: u64) ! ∅ ⊳ a > 0u64 ⊳ b > 0u64 ↓ a + b { ⎇ a > b { g(a - b, b); } ⎇ b > a { g(a, b - a); } }",
        "ƒ s(a: &[u64]) → u64 ! ∅ ↓ a.len() { ⎇ a.len() == 0usize { 0u64 } ⇝ { a[0usize] +% s(&a[1usize..]) } }",
        "ƒ s(a: &[u64]) ! ∅ ↓ a.len() { ⎇ a.len() < 2usize { ⏎; } m ≔ a.len() / 2usize; s(&a[0usize..m]); s(&a[m..]); }",
        "ƒ b(a: &[u64], lo: usize, hi: usize) ! ∅ ⊳ hi <= a.len() ↓ hi - lo { ⎇ lo >= hi { ⏎; } m ≔ lo + (hi - lo) / 2usize; ⎇ a[m] < 3u64 { b(a, m + 1usize, hi); } ⇝ { b(a, lo, m); } }",
        "ƒ w(next: &[usize], i: usize) ! ∅ ↓ next.len() - i { ⎇ i >= next.len() { ⏎; } j ≔ next[i]; ⎇ j > i ∧ j < next.len() { w(next, j); } }",
        "ƒ ev(n: u64) ! ∅ ↓ n { od(n); }\nƒ od(n: u64) ! ∅ ↓ n { ⎇ n > 0u64 { ev(n - 1u64); } }",
        "ƒ p(a: &![u64], n: usize, k: usize) ! ∅ ↓ n - k { ⎇ k >= n { ⏎; } μi ≔ k; ⟳ i < n { a[i] ← 0u64; p(a, n, k + 1usize); i ← i + 1usize; } }",
        "ƒ q(lo: usize, hi: usize) ! ∅ ↓ hi - lo { ⎇ hi <= lo + 1usize { ⏎; } μs ≔ lo; μi ≔ lo; ⟳ i < hi - 1usize { ⎇ i % 2usize == 0usize { s ← s + 1usize; } i ← i + 1usize; } ⎇ s >= lo ∧ s < hi { q(lo, s); q(s + 1usize, hi); } }",
        "ƒ c(n: u64) → u64 ! ∅ ⊲ result <= n ↓ n { ⎇ n == 0u64 { 0u64 } ⇝ { r ≔ c(n - 1u64); ⎇ r < n { c(r) } ⇝ { 0u64 } } }",
        "ƒ f(n: u64) ! {div} { f(n +% 1u64); }",
        // sau vòng lặp, `m` là `n` hoặc `l`: cần bất biến `m ≥ l` với `l` không bị ghi trong vòng
        "ƒ f(n: u64, k: u64) ! ∅ ↓ n - k { ⎇ k >= n { ⏎; } μm ≔ n; l ≔ k + 1u64; μj ≔ 0u64; ⟳ j < 2u64 ↓ 2u64 - j { m ← l; j ← j + 1u64; } g(m, l); }\nƒ g(n: u64, k: u64) ! ∅ ↓ n - k { ⎇ k >= n { ⏎; } f(n, k + 1u64); }",
        // hàm generic không ai gọi: gọi trait trên tham số trừu tượng không được dựng ra vòng `W<T>` → `T` → `W<T>`
        "⊏ A { ƒ a(&self) → i32 ! ∅; }\n▢ S { }\n▢ W<T> { i: T }\n⊐ A for S { ƒ a(&self) → i32 ! ∅ { 1 } }\n⊐ <T: A> A for W<T> { ƒ a(&self) → i32 ! ∅ { self.i.a() } }\nƒ unused<T: A>(x: &T) → i32 ! ∅ { x.a() }",
        "⊏ A { ƒ a(&self) → i32 ! ∅; }\n▢ S { }\n▢ W<T> { i: T }\n⊐ A for S { ƒ a(&self) → i32 ! ∅ { 1 } }\n⊐ <T: A> A for W<T> { ƒ a(&self) → i32 ! ∅ { self.i.a() +% 10 } }\nƒ f() → i32 ! ∅ { w ≔ W { i: W { i: S { } } }; w.a() }",
    ] {
        assert_eq!(refused(src), Vec::<&str>::new(), "{src}");
    }
}

#[test]
fn the_recursion_checker_refuses_what_may_not_terminate() {
    for src in [
        "ƒ f(n: u64) ! ∅ ↓ n { f(n); }",
        "ƒ f(n: u64) ! ∅ ↓ n { ⎇ n > 0u64 { f(n -% 1u64 +% 1u64); } }",
        "ƒ f(n: u64) ! ∅ ↓ n { f(n -% 1u64); }",
        "ƒ f(μn: u64) ! ∅ ↓ n { n ← n +% 5u64; ⎇ n > 0u64 { f(n - 1u64); } }",
        "ƒ inc(p: &!u64) ! ∅ { *p ← *p +% 5u64; }\nƒ f(n: u64) ! ∅ ↓ n { ⎇ n == 0u64 { ⏎; } μm ≔ n - 1u64; inc(&!m); f(m); }",
        "ƒ f(n: u64) ! ∅ ↓ n { ⎇ n == 0u64 { ⏎; } μm ≔ n - 1u64; q ≔ &!m; *q ← n; f(m); }",
        "ƒ f(n: u64) ! ∅ ↓ n { ⎇ n == 0u64 { ⏎; } μm ≔ n - 1u64; μi ≔ 0u64; ⟳ i < 2u64 { f(m); m ← m +% 1u64; i ← i + 1u64; } }",
        "ƒ f(n: u64, k: u64) ! ∅ ↓ n - k { f(n, k + 1u64); }",
        "ƒ ev(n: u64) ! ∅ ↓ n { od(n); }\nƒ od(n: u64) ! ∅ ↓ n { ev(n); }",
        "ƒ s(a: &[u64]) ! ∅ ↓ a.len() { ⎇ a.len() == 0usize { ⏎; } s(&a[0usize..]); }",
        "ƒ f(n: u64) ! ∅ ↓ n { g(f, n); }\nƒ g(h: ƒ(u64) ! ∅, n: u64) ! ∅ { h(n); }",
        "⊏ T { ƒ go(&self, n: u64) ! ∅; }\n▢ A { }\n⊐ T for A { ƒ go(&self, n: u64) ! ∅ ↓ n { drive(self, n); } }\nƒ drive<X: T>(x: &X, n: u64) ! ∅ ↓ n { x.go(n); }",
        "▢ D { n: u64 }\nƒ mk() ! ∅ { x ≔ D { n: 1u64 }; }\n⊐ Drop for D { ƒ drop(&!self) ! ∅ { mk(); } }",
        "ƒ f(n: u64) → bool ! ∅ ⊳ f(n) ↓ n { true }",
        "▢ D { n: u64 }\n▢ W { d: D }\n⊐ Drop for D { ƒ drop(&!self) ! ∅ { w ≔ W { d: D { n: 1u64 } }; } }",
        "⊏ A { ƒ a(&self) ! ∅; }\n▢ S { }\n▢ W<T> { i: T }\n⊐ A for S { ƒ a(&self) ! ∅ { w ≔ W { i: S { } }; w.a(); } }\n⊐ <T: A> A for W<T> { ƒ a(&self) ! ∅ { self.i.a(); } }",
        "ƒ g(n: u64) → bool ! ∅ ↓ n { x ≔ f(n); true }\nƒ f(n: u64) → u64 ! ∅ ⊳ g(n) ↓ n { n }",
        "ƒ f(n: u64) ! ∅ ↓ n - 1u64 { ⎇ n > 0u64 { f(n - 1u64); } }",
    ] {
        assert!(!refused(src).is_empty(), "{src}");
    }
}

/// `k` nhánh độc lập sinh quá nhiều trạng thái nên bộ soát phải gộp chúng.
fn branches(first: &str, call: &str) -> String {
    let others: String = (1..5)
        .map(|i| format!("⎇ a[{i}usize] > 0u64 {{ w ← w +% 1u64; }} "))
        .collect();
    format!(
        "ƒ f(n: u64, a: &[u64]) → u64 ! ∅ ↓ n {{ ⎇ a.len() < 5usize {{ ⏎ 0u64; }} μw ≔ 0u64; {first} {others} {call} +% w }}"
    )
}

#[test]
fn merging_paths_keeps_only_what_every_path_knows() {
    // một đường không giảm: gộp phải giữ điều đó, dù nhánh xấu nằm ở phía nào
    for first in [
        "μm ≔ n -^ 1u64; ⎇ a[0usize] > 0u64 { m ← n; }",
        "μm ≔ n; ⎇ a[0usize] > 0u64 { m ← n -^ 1u64; }",
    ] {
        let src = branches(&format!("⎇ n == 0u64 {{ ⏎ 0u64; }} {first}"), "f(m, a)");
        assert!(!refused(&src).is_empty(), "{src}");
    }
    // chỉ một đường biết `n > 0`: sau khi gộp không được coi là biết
    for first in [
        "⎇ a[0usize] > 0u64 { ⎇ n == 0u64 { ⏎ 0u64; } }",
        "⎇ a[0usize] > 0u64 { } ⇝ { ⎇ n == 0u64 { ⏎ 0u64; } }",
    ] {
        let src = branches(first, "f(n -% 1u64, a)");
        assert!(!refused(&src).is_empty(), "{src}");
    }
    // mọi đường đều giảm: cận chung còn lại sau khi gộp
    let src = branches(
        "⎇ n < 2u64 { ⏎ 0u64; } μm ≔ n - 1u64; ⎇ a[0usize] > 0u64 { m ← n - 2u64; }",
        "f(m, a)",
    );
    assert_eq!(refused(&src), Vec::<&str>::new(), "{src}");
}

/// Bài học FB-LOWBIT: giá trị của một đối số là giá trị LÚC đọc đối số đó, dù đối số sau ghi lại biến.
#[test]
fn an_argument_keeps_the_value_it_had_when_it_was_read_adr_m8_47() {
    for src in [
        // đối số đầu đọc `m` cũ (bằng `n`), `n - 1` gán sau không thuộc về nó
        "ƒ f(n: u64) ! ∅ ↓ n { ⎇ n == 0u64 { ⏎; } μm ≔ n; f(m + { m ← n - 1u64; 0u64 }); }",
        "ƒ f(a: u64, n: u64) ! ∅ ↓ a { ⎇ n == 0u64 { ⏎; } μm ≔ a; f(m, { m ← n - 1u64; n }); }",
        "ƒ f(a: u64, n: u64) ! ∅ ↓ a { ⎇ a == 0u64 { ⏎; } μm ≔ a; f({ m }, { m ← a - 1u64; n }); }",
    ] {
        assert!(!refused(src).is_empty(), "{src}");
    }
    // đọc sau khi gán: đúng là `n - 1`
    let src = "ƒ f(n: u64) ! ∅ ↓ n { ⎇ n == 0u64 { ⏎; } μm ≔ n - 1u64; f(m + { m ← n; 0u64 }); }";
    assert_eq!(refused(src), Vec::<&str>::new(), "{src}");
}

/// Vòng lồng sâu: bất biến `m ≥ l` phải dò qua mọi vòng. Không được nhân số lượt theo độ sâu (trước đây hết ngân sách).
#[test]
fn deep_loop_nests_are_accepted_within_the_work_budget_adr_m8_47() {
    let nest = |call: &str| {
        let mut body = "m ← l; ".to_string();
        for k in (1..=12).rev() {
            body = format!(
                "μi{k} ≔ 0u64; ⟳ i{k} < 2u64 ↓ 2u64 - i{k} {{ {body} i{k} ← i{k} + 1u64; }}"
            );
        }
        format!(
            "ƒ f(n: u64, k: u64) ! ∅ ↓ n - k {{ ⎇ k >= n {{ ⏎; }} μm ≔ n; l ≔ k + 1u64; {body} {call} }}"
        )
    };
    assert_eq!(refused(&nest("f(m, l);")), Vec::<&str>::new());
}

/// Hàng trăm lời gọi đệ quy trong một thân: từ chối khi hết ngân sách (không treo `check`); viết bằng vòng lặp thì qua.
#[test]
fn hundreds_of_recursive_calls_hit_the_work_budget_adr_m8_47() {
    let src = |body: &str| {
        format!(
            "ƒ f(n: u32) → u32 ! ∅ ↓ n {{ ⎇ n == 0u32 {{ ⏎ 0u32; }} μa: u32 ≔ 0u32; {body} a }}"
        )
    };
    let calls = src(&"a ← f(n - 1u32) +% a; ".repeat(200));
    let why = refused(&calls);
    assert!(why.iter().any(|w| w.contains("quá phức tạp")), "{why:?}");
    let looped =
        src("μj ≔ 0u32; ⟳ j < 200u32 ↓ 200u32 - j { a ← f(n - 1u32) +% a; j ← j + 1u32; }");
    assert_eq!(refused(&looped), Vec::<&str>::new());
}

/// Giới hạn instance chỉ chặn phần sinh THÊM do kiểu thay cho tham số: chương trình lớn không bị từ chối chỉ vì nhiều hàm.
#[test]
fn a_program_with_many_functions_is_not_too_large() {
    let mut src = String::from("ƒ down(n: u32) ! ∅ ↓ n { ⎇ n > 0u32 { down(n - 1u32); } }\n");
    for i in 0..2100 {
        src += &format!("ƒ g{i}(x: u32) ! ∅ {{ down(x); }}\n");
    }
    assert_eq!(refused(&src), Vec::<&str>::new());
    let mut src = String::new();
    for i in 0..2100 {
        src += &format!("ƒ g{i}<T>(x: T) ! ∅ {{ }}\n");
    }
    assert_eq!(refused(&src), Vec::<&str>::new());
}

/// Chia có dấu cắt về 0, và số chia không phải hằng: độ đo giảm được thì phải được nhận như ở luật chính.
#[test]
fn division_steps_are_understood_for_signed_and_variable_divisors() {
    for t in ["i8", "i16", "i32", "i64", "isize", "u8", "u32", "usize"] {
        for arg in [
            format!("n / 2{t}"),
            format!("n / 10{t}"),
            format!("n % 2{t}"),
            format!("n - n / 2{t}"),
            format!("(n - 1{t}) / 2{t}"),
        ] {
            let src =
                format!("ƒ f(n: {t}) → {t} ! ∅ ↓ n {{ ⎇ n <= 1{t} {{ ⏎ 0{t}; }}; f({arg}) }}");
            assert_eq!(refused(&src), Vec::<&str>::new(), "{src}");
        }
        let src = format!(
            "ƒ f(n: {t}, k: {t}) → {t} ! ∅ ↓ n {{ ⎇ k < 2{t} {{ ⏎ 0{t}; }}; ⎇ n <= 0{t} {{ ⏎ 0{t}; }}; f(n / k, k) }}"
        );
        assert_eq!(refused(&src), Vec::<&str>::new(), "{src}");
    }
}

#[test]
fn division_steps_that_do_not_decrease_stay_rejected() {
    for src in [
        "ƒ f(n: i32) → i32 ! ∅ ↓ n { ⎇ n <= 1i32 { ⏎ 0i32; }; f(n / 1i32) }",
        "ƒ f(n: i32) → i32 ! ∅ ↓ n { ⎇ n <= 1i32 { ⏎ 0i32; }; f(n % 5i32) }",
        "ƒ f(n: i32) → i32 ! ∅ ↓ n { ⎇ n == 0i32 { ⏎ 0i32; }; f(n / 2i32) }",
        "ƒ f(n: i32) → i32 ! ∅ ↓ n { ⎇ n <= 0i32 { ⏎ 0i32; }; f(n / 2i32 + 1i32) }",
        "ƒ f(n: i32) → i32 ! ∅ ↓ n { ⎇ n == 0i32 { ⏎ 0i32; }; f(n / (0i32 - 1i32)) }",
        "ƒ f(n: i32, k: i32) → i32 ! ∅ ↓ n { ⎇ k < 1i32 { ⏎ 0i32; }; ⎇ n <= 1i32 { ⏎ 0i32; }; f(n / k, k) }",
        "ƒ f(n: i32, k: i32) → i32 ! ∅ ↓ n { ⎇ k == 0i32 { ⏎ 0i32; }; ⎇ n <= 1i32 { ⏎ 0i32; }; f(n / k, k) }",
        "ƒ f(n: u32, k: u32) → u32 ! ∅ ↓ n { ⎇ k == 0u32 { ⏎ 0u32; }; ⎇ n <= 1u32 { ⏎ 0u32; }; f(n / k, k) }",
        "ƒ f(n: u32, k: u32) → u32 ! ∅ ↓ n { ⎇ k < 2u32 { ⏎ 0u32; }; f(n / k, k) }",
    ] {
        assert!(!refused(src).is_empty(), "{src}");
    }
}

/// Một biến nhận từ 3 giá trị khác đường rồi đi qua một vòng lặp: gộp đường không được mất `k < n`.
#[test]
fn a_value_chosen_among_three_paths_stays_below_the_parameter_across_a_loop() {
    for t in ["u32", "i32", "usize"] {
        let head = format!(
            "ƒ f(n: {t}, op: u8) → {t} ! ∅ ↓ n {{ ⎇ n <= 1{t} {{ ⏎ 0{t}; }}; μk: {t} ≔ 0{t}; \
             ⌥ op {{ 0u8 => {{ k ← n - 1{t}; }}, 1u8 => {{ k ← n / 2{t}; }}, \
             2u8 => {{ ⎇ n > 4{t} {{ k ← n - 3{t}; }}; }}, _ => {{ k ← 0{t}; }}, }}; "
        );
        let call_in_loop = format!(
            "{head} μi: u32 ≔ 0u32; μa: {t} ≔ 0{t}; ⟳ i < 3u32 ↓ 3u32 - i {{ a ← a +% f(k, op); i ← i + 1u32; }}; a }}"
        );
        let loop_then_call =
            format!("{head} μj: {t} ≔ k; ⟳ j > 0{t} ↓ j {{ j ← j / 2{t}; }}; f(k, op) }}");
        for src in [call_in_loop, loop_then_call] {
            assert_eq!(refused(&src), Vec::<&str>::new(), "{src}");
        }
    }
    // `n` không phải cận chặt của mọi đường thì vẫn bị bác
    let src = "ƒ f(n: u32, op: u8) ! ∅ ↓ n { ⎇ n <= 1u32 { ⏎ (); }; μk: u32 ≔ 0u32; \
               ⌥ op { 0u8 => { k ← n - 1u32; }, 1u8 => { k ← n / 2u32; }, _ => { k ← n; }, }; \
               μi: u32 ≔ 0u32; ⟳ i < 3u32 ↓ 3u32 - i { f(k, op); i ← i + 1u32; }; }";
    assert!(!refused(src).is_empty());
}
