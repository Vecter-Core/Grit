//! Đột biến sống sót của luật rút `Vec` và đệ quy qua trait (đợt đo mã thêm sau 23/10): mỗi vòng dưới đây KHÔNG dừng nên phải bị từ chối.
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

/// `pop` viết như của std (trả `bool` vì ở đây chỉ có prelude), và các hàm cùng hình dạng nhưng KHÔNG làm ngắn đi.
const METHODS: &str = "▢ S<'a> { items: Vec<'a, u64>, other: Vec<'a, u64>, n: u64 }
⊐ <'a> S<'a> {
    ƒ refill(&!self) ! {mem} { self.items.push(1u64); }
    ƒ drain(&!self) ! {mem} { ⟳ self.items.len() > 0usize { self.items.pop(); self.other.push(1u64); self.n ← self.n +% 1u64; } }
}
⊐ <'a> Vec<'a, u64> {
    ƒ pop(&!self) → bool ! ∅ { n ≔ self.len(); ⎇ n == 0usize { false } ⇝ { x ≔ self.as_slice()[n - 1usize]; self.truncate(n - 1usize); x == x } }
    ƒ none_left(&self) → bool ! ∅ { self.len() == 0usize }
    ƒ lies(&self) → bool ! ∅ { false }
    ƒ keep(&!self) → bool ! ∅ { n ≔ self.len(); self.truncate(n); true }
    ƒ sometimes(&!self, c: bool) ! ∅ { n ≔ self.len(); ⎇ c ∧ n > 0usize { self.truncate(n - 1usize); } }
    ƒ put_back(&!self) ! {mem} { n ≔ self.len(); ⎇ n > 0usize { self.truncate(n - 1usize); self.push(1u64); } }
    ƒ wraps(&!self) ! ∅ { n ≔ self.len(); self.truncate(n -% 1usize); }
    ƒ again(&!self) ! {div} { self.again(); }
    ƒ twice(&!self) ! ∅ { self.pop(); self.pop(); }
    ƒ take(&!self) → Option<u64> ! ∅ { n ≔ self.len(); ⎇ n == 0usize { None } ⇝ { x ≔ self.as_slice()[n - 1usize]; self.truncate(n - 1usize); Some(x) } }
    ƒ take2(&!self) → Option<u64> ! ∅ { self.take() }
    ƒ peek(&!self) → Option<u64> ! ∅ { n ≔ self.len(); ⎇ n == 0usize { None } ⇝ { Some(self.as_slice()[n - 1usize]) } }
    ƒ forged(&!self) → Option<u64> ! ∅ { n ≔ self.len(); ⎇ n == 0usize { Some(0u64) } ⇝ { self.truncate(n - 1usize); Some(1u64) } }
    ƒ maybe(&!self, c: bool) → Option<u64> ! ∅ { ⎇ c { self.take() } ⇝ { Some(0u64) } }
    ƒ unknown(&!self) → Option<u64> ! ∅ { one() }
    ƒ swapped(&!self) → Option<u64> ! ∅ { n ≔ self.len(); ⎇ n == 0usize { Some(0u64) } ⇝ { self.truncate(n - 1usize); None } }
    ƒ early(&!self, c: bool) ! ∅ { ⎇ c { ⏎; } n ≔ self.len(); ⎇ n > 0usize { self.truncate(n - 1usize); } }
    ƒ late(&!self, c: bool) ! ∅ { n ≔ self.len(); ⎇ n > 0usize { self.truncate(n - 1usize); ⎇ c { ⏎; } } }
    ƒ wraps_keep(&!self) ! ∅ { self.keep(); }
    ƒ looks(&!self) ! ∅ { n ≔ self.len(); ⎇ n == 0usize { } ⇝ { self.truncate(n); } }
}
ƒ one() → Option<u64> ! ∅ { Some(1u64) }
ƒ pick<T>(x: T) → T ! ∅ { x }
ƒ refill<'a>(v: &!Vec<'a, u64>) ! {mem} { v.push(1u64); }
ƒ second<'a>(k: bool, v: &!Vec<'a, u64>) ! {mem} { ⎇ k { v.push(1u64); } }
";

const MORE: &str = "⊐ <'a> Vec<'a, u64> {
    ƒ fake_lt5(&!self) ! ∅ { n ≔ self.len(); ⎇ n < 5usize { } ⇝ { self.truncate(n - 1usize); } }
    ƒ fake_lt1(&!self) ! ∅ { ⎇ self.len() < 1usize { self.truncate(0usize); } ⇝ { } }
    ƒ reserve_more(&!self) ! {mem} { self.push(1u64); self.push(1u64); }
    ƒ selfcall(&!self, again: bool) ! {mem, div} { ⎇ again { self.selfcall(false); } ⇝ { self.push(1u64); } }
    ƒ either(&self, c: bool) → bool ! ∅ { ⎇ c { self.len() == 0usize } ⇝ { false } }
    ƒ either2(&self, c: bool) → bool ! ∅ { ⎇ c { false } ⇝ { self.len() == 0usize } }
}
ƒ grow<'a>(x: Vec<'a, u64>) → Vec<'a, u64> ! {mem} { μy ≔ x; y.push(1u64); y.push(1u64); y }
";

#[test]
fn loops_that_need_not_shorten_the_vec_are_rejected() {
    let cases = [
        "⟳ v.len() > 0usize { v.fake_lt5(); }",
        "⟳ v.len() > 0usize { v.fake_lt1(); }",
        "⟳ v.len() < 9usize { ⎇ v.len() == 5usize { ⊠; } v.truncate(0usize); }",
        "⟳ v.len() < 9usize { ⎇ v.len() < 2usize { v.truncate(0usize); } ⇝ { v.truncate(0usize); } }",
        "⟳ v.len() < 9usize { ⎇ v.len() >= 2usize { ⊠; } v.truncate(0usize); }",
        "⟳ v.len() < 9usize { ⎇ 2usize <= v.len() { ⊠; } v.truncate(0usize); }",
        "⟳ v.len() > 0usize { v.pop(); v.reserve_more(); }",
        "⟳ v.len() > 0usize { v.pop(); v.selfcall(true); }",
        "⟳ v.len() < 9usize { ⎇ v.either(false) { ⊠; } v.truncate(0usize); }",
        "⟳ v.len() < 9usize { ⎇ v.either2(true) { ⊠; } v.truncate(0usize); }",
    ];
    for b in cases {
        let d = diags(&format!(
            "{METHODS}{MORE}ƒ f<'a>(v: &!Vec<'a, u64>, c: bool) ! {{mem, div}} {{ {b} }}"
        ));
        assert!(!d.is_empty(), "nhận sai: {b}");
    }
}

#[test]
fn a_vec_rebound_from_a_call_is_not_drained() {
    for b in [
        "μv ≔ x; ⟳ v.len() > 0usize { v.pop(); v ← grow(v); }",
        "μv ≔ x; ⟳ v.len() > 0usize { v.pop(); v ← ⎇ c { grow(v) } ⇝ { grow(v) }; }",
        "μv ≔ x; ⟳ v.len() > 0usize { v.pop(); ⎇ c { v ← grow(v); } ⇝ { v ← grow(v); } }",
    ] {
        let d = diags(&format!(
            "{METHODS}{MORE}ƒ f<'a>(x: Vec<'a, u64>, c: bool) ! {{mem, div}} {{ {b} }}"
        ));
        assert!(!d.is_empty(), "nhận sai: {b}");
    }
}

// Đệ quy qua lời gọi trait nhiều đích: chuỗi gọi KHÔNG dừng phải bị từ chối.
const TR: &str = "⊏ T { ƒ t(&self, n: u32) → u32 ! ∅; }\n▢ S { }\n▢ R { }\n▢ Q { }\n";
const F: &str = "ƒ f<U: T>(u: &U, n: u32) → u32 ! ∅ ↓ n { u.t(n) }\n";

fn imp(ty: &str, body: &str) -> String {
    format!("⊐ T for {ty} {{ ƒ t(&self, n: u32) → u32 ! ∅ ↓ n {{ {body} }} }}\n")
}

#[test]
fn trait_recursion_that_does_not_shrink_is_rejected() {
    let base = "n";
    let same = |ty: &str| format!("x ≔ {ty} {{ }}; f(&x, n)");
    let less = |ty: &str| format!("⎇ n == 0u32 {{ 0 }} ⇝ {{ x ≔ {ty} {{ }}; g(&x, n - 1u32) }}");
    let g = "ƒ g<U: T>(u: &U, n: u32) → u32 ! ∅ ↓ n { u.t(n) }\n";
    let programs = [
        // một đích quay lại không giảm, đích kia không quay lại
        format!(
            "{TR}{}{}{F}ƒ main() → u32 ! ∅ {{ s ≔ S {{ }}; r ≔ R {{ }}; f(&s, 3u32) +% f(&r, 3u32) }}",
            imp("S", &same("S")),
            imp("R", base)
        ),
        format!(
            "{TR}{}{}{F}ƒ main() → u32 ! ∅ {{ s ≔ S {{ }}; r ≔ R {{ }}; f(&r, 3u32) +% f(&s, 3u32) }}",
            imp("S", base),
            imp("R", &same("R"))
        ),
        // một đích giảm đúng, đích kia không
        format!(
            "{TR}{}{}{F}{g}ƒ main() → u32 ! ∅ {{ s ≔ S {{ }}; r ≔ R {{ }}; f(&s, 3u32) +% f(&r, 3u32) }}",
            imp("S", &less("S")),
            imp("R", &same("R"))
        ),
        format!(
            "{TR}{}{}{}{F}ƒ main() → u32 ! ∅ {{ s ≔ S {{ }}; r ≔ R {{ }}; q ≔ Q {{ }}; f(&s, 3u32) +% f(&r, 3u32) +% f(&q, 3u32) }}",
            imp("S", base),
            imp("R", base),
            imp("Q", &same("Q"))
        ),
        // đích đổi giữa hai lượt
        format!(
            "{TR}{}{}{F}ƒ main() → u32 ! ∅ {{ s ≔ S {{ }}; f(&s, 3u32) }}",
            imp("S", "x ≔ R { }; f(&x, n)"),
            imp("R", "x ≔ S { }; f(&x, n)")
        ),
    ];
    for p in programs {
        let (t, m) = common::mir(&p);
        assert!(
            m.report.diagnostics.is_empty(),
            "{:?}\n{p}",
            common::mir_codes(&m)
        );
        let info = build_prog_info(&t, &m);
        let mut prover = CertifiedProver::new(ZoneProver::new(24));
        prover.require_kernel = true;
        assert!(
            !check_termination(&t, &m, &info, &mut prover)
                .report
                .diagnostics
                .is_empty(),
            "nhận sai: {p}"
        );
    }
}

/// Nhận một vòng rút `Vec` không được làm bộ kiểm bỏ qua các vòng còn lại của hàm.
#[test]
fn a_drain_loop_does_not_hide_the_loops_after_or_before_it() {
    let drain = "⟳ v.len() > 0usize { v.pop(); }";
    let endless = "μk ≔ 0u64; ⟳ k < 3u64 { k ← k *% 1u64; }";
    for body in [
        format!("{drain} {endless}"),
        format!("{endless} {drain}"),
        format!("{drain} {endless} {drain}"),
    ] {
        let d = diags(&format!(
            "{METHODS}ƒ f<'a>(v: &!Vec<'a, u64>) ! {{mem}} {{ {body} }}"
        ));
        assert!(!d.is_empty(), "nhận sai: {body}");
    }
}
