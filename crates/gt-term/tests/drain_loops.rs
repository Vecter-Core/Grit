//! ADR-M8-32 (FB-DRAIN-1): vòng rút `Vec` được nhận CHỈ khi thân phương thức chứng được độ dài giảm ở mọi đường.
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

fn looping(body: &str) -> Vec<(String, String)> {
    diags(&format!(
        "{METHODS}ƒ f<'a>(v: &!Vec<'a, u64>, w: &!Vec<'a, u64>, c: bool) ! {{mem}} {{ {body} }}"
    ))
}

#[test]
fn a_loop_whose_every_path_shortens_the_vec_is_accepted() {
    for body in [
        "⟳ v.len() > 0usize { v.pop(); }",
        "⟳ v.len() > 0usize { v.late(c); }",
        "⟳ ¬v.none_left() { v.pop(); }",
        "⟳ v.len() ≠ 0usize { v.twice(); }",
        "⟳ 0usize < v.len() { n ≔ v.len(); v.truncate(n - 1usize); }",
        "⟳ v.len() >= 1usize { v.truncate(0usize); }",
        "⟳ v.len() > 0usize { ⎇ c { v.pop(); } ⇝ { n ≔ v.len(); v.truncate(n - 1usize); } }",
        "⟳ v.len() > 0usize ∧ c { v.pop(); }",
        "⟳ v.len() > 0usize { v.pop(); μi ≔ 0u64; ⟳ i < 3u64 { i ← i + 1u64; } }",
        "μk ≔ 0u64; ⟳ k < 3u64 { ⟳ v.len() > 0usize { v.pop(); } k ← k + 1u64; }",
    ] {
        assert_eq!(looping(body), Vec::new(), "{body}");
    }
}

#[test]
fn a_loop_that_may_not_shorten_the_vec_is_rejected() {
    for body in [
        // thêm lại, gán lại, đưa `&!v` cho hàm khác
        "⟳ v.len() > 0usize { v.pop(); v.push(1u64); }",
        "⟳ v.len() > 0usize { v.pop(); ⎇ c { v.push(1u64); } }",
        "⟳ v.len() > 0usize { v.pop(); refill(v); }",
        "⟳ v.len() > 0usize { v.pop(); refill(&!*v); }",
        "⟳ v.len() > 0usize { v.pop(); r ≔ &!*v; refill(r); }",
        // phương thức không làm ngắn (mọi đường)
        "⟳ v.len() > 0usize { v.keep(); }",
        "⟳ v.len() > 0usize { v.sometimes(c); }",
        "⟳ v.len() > 0usize { v.put_back(); }",
        "⟳ v.len() > 0usize { v.wraps(); }",
        "⟳ v.len() > 0usize { v.again(); }",
        // không biết là còn phần tử
        "⟳ c { v.pop(); }",
        "⟳ ¬v.lies() { v.pop(); }",
        "⟳ c { v.truncate(0usize); }",
        "⟳ ¬w.none_left() { v.pop(); }",
        "⟳ v.len() > 0usize ∨ c { v.pop(); }",
        "⟳ v.len() >= 0usize { v.pop(); }",
        // chỉ một nhánh, `⊡`, vec khác
        "⟳ v.len() > 0usize { ⎇ c { v.pop(); } }",
        "⟳ v.len() > 0usize { ⎇ c { ⊡; } v.pop(); }",
        "⟳ v.len() > 0usize { w.pop(); }",
        // số cũ
        "⟳ v.len() > 0usize { μn ≔ v.len(); n ← n + 1usize; v.truncate(n - 1usize); }",
        "⟳ v.len() > 0usize { μn ≔ v.len(); p ≔ &!n; *p ← 9usize; v.truncate(n - 1usize); }",
        "n ≔ v.len(); ⟳ v.len() > 0usize { v.truncate(n - 1usize); }",
        // đối số không phải đầu, gán đè, chuyển tham chiếu đi
        "⟳ v.len() > 0usize { v.pop(); second(true, &!*v); }",
        "⟳ v.len() > 0usize { v.pop(); second(true, v); }",
        "μar ≔ Arena::new(); ⟳ v.len() > 0usize { v.pop(); *v ← Vec::new(&ar); }",
        "⟳ v.len() > 0usize { v.pop(); q ≔ v; q.push(1u64); }",
        // nhiều lối trả về, phương thức bọc, phương thức chỉ xem
        "⟳ v.len() > 0usize { v.early(c); }",
        "⟳ v.len() > 0usize { v.wraps_keep(); }",
        "⟳ v.len() > 0usize { v.looks(); }",
        // nhánh sai của phép kiểm độ dài
        "⟳ c { ⎇ v.len() == 0usize { v.pop(); } }",
        "⟳ c { ⎇ v.len() < 1usize { v.pop(); } }",
        "⟳ c { ⎇ v.len() < 0usize { } ⇝ { v.pop(); } }",
        "⟳ c { ⎇ v.len() < 2usize { } ⇝ { ⊠; } v.pop(); }",
        "⟳ c { ⎇ v.len() > 1usize { ⊠; } v.pop(); }",
        "⟳ c { ⎇ v.len() < 0usize { ⊠; } v.pop(); }",
        "μr ≔ &!*v; ⟳ r.len() > 0usize { r.pop(); r ← &!*w; }",
        "μr ≔ &!*v; ⟳ r.len() > 0usize { r.pop(); p ≔ &!r; *p ← &!*w; }",
        // không chắc ngắn đi
        "⟳ v.len() > 0usize { v.truncate(3usize); }",
        "⟳ v.len() > 0usize { n ≔ v.len(); v.truncate(n - 0usize); }",
        "⟳ v.len() > 0usize { μn ≔ 9usize; ⎇ c { n ← v.len(); } v.truncate(n - 1usize); }",
        // vòng trong rút, vòng ngoài thêm
        "⟳ w.len() > 0usize { w.pop(); v.push(1u64); ⟳ v.len() > 0usize { v.pop(); w.push(1u64); } }",
    ] {
        let d = looping(body);
        assert!(
            d.iter().any(|(code, _)| code == "E0701" || code == "E0702"),
            "PHẢI bác: {body}\n{d:?}"
        );
    }
}

#[test]
fn a_bare_loop_that_leaves_on_the_variant_that_did_not_shorten_is_accepted() {
    for body in [
        "⟳ { ⌥ v.take() { Some(x) ↦ { }, None ↦ { ⊠; } } }",
        "⟳ { ⌥ v.take2() { Some(x) ↦ { }, None ↦ { ⊠; } } }",
        "⟳ { o ≔ v.take(); ⌥ o { None ↦ { ⊠; }, Some(x) ↦ { } } }",
        "⟳ { ⌥ v.take() { Some(x) ↦ { }, _ ↦ { ⊠; } } }",
        "⟳ { ⌥ v.swapped() { None ↦ { }, Some(x) ↦ { ⊠; } } }",
        "⟳ { ⌥ v.take() { Some(x) ↦ { }, None ↦ { ⊠; } } ⌥ w.take() { Some(x) ↦ { }, None ↦ { } } }",
    ] {
        assert_eq!(looping(body), Vec::new(), "{body}");
    }
}

#[test]
fn a_bare_loop_whose_variant_does_not_prove_a_shorter_vec_is_rejected() {
    for body in [
        "⟳ { ⌥ v.take() { Some(x) ↦ { }, None ↦ { } } }",
        "⟳ { ⌥ v.take() { Some(x) ↦ { ⊠; }, None ↦ { } } }",
        "⟳ { ⌥ v.take() { Some(x) ↦ { v.push(x); }, None ↦ { ⊠; } } }",
        "⟳ { ⌥ v.peek() { Some(x) ↦ { }, None ↦ { ⊠; } } }",
        "⟳ { ⌥ v.forged() { Some(x) ↦ { }, None ↦ { ⊠; } } }",
        "⟳ { ⌥ v.maybe(c) { Some(x) ↦ { }, None ↦ { ⊠; } } }",
        "⟳ { ⌥ v.swapped() { Some(x) ↦ { }, None ↦ { ⊠; } } }",
        "⟳ { ⌥ v.take() { Some(x) ↦ { }, None ↦ { ⊠; } } v.push(1u64); }",
        "⟳ { μo ≔ v.take(); ⎇ c { o ← Some(1u64); } ⌥ o { Some(x) ↦ { }, None ↦ { ⊠; } } }",
        "⟳ { μo ≔ v.take(); p ≔ &!o; *p ← Some(1u64); ⌥ o { Some(x) ↦ { }, None ↦ { ⊠; } } }",
        "μo ≔ v.take(); ⟳ { ⌥ o { Some(x) ↦ { }, None ↦ { ⊠; } } o ← v.peek(); }",
        "⟳ { o ≔ ⎇ c { v.take() } ⇝ { Some(1u64) }; ⌥ o { Some(x) ↦ { }, None ↦ { ⊠; } } }",
        "⟳ { ⌥ w.take() { Some(x) ↦ { }, None ↦ { ⊠; } } v.take(); w.push(1u64); }",
        // hai nhánh gộp: một nhánh đã ngắn đi, nhánh kia chưa (cả hai thứ tự)
        "⟳ { μo ≔ Some(2u64); ⎇ c { ⌥ v.take() { None ↦ { ⊠; }, Some(x) ↦ { o ← None; } } } ⇝ { o ← Some(1u64); } ⌥ o { Some(x) ↦ { }, None ↦ { ⊠; } } }",
        "⟳ { μo ≔ Some(2u64); ⎇ c { o ← Some(1u64); } ⇝ { ⌥ v.take() { None ↦ { ⊠; }, Some(x) ↦ { o ← None; } } } ⌥ o { Some(x) ↦ { }, None ↦ { ⊠; } } }",
        // biến thể không biết
        "⟳ { ⌥ v.unknown() { Some(x) ↦ { }, None ↦ { ⊠; } } v.truncate(9usize); }",
        "⟳ { μo ≔ v.take(); ⎇ c { o ← one(); } ⌥ o { Some(x) ↦ { }, None ↦ { ⊠; } } }",
        "⟳ { ⌥ v.maybe(c) { None ↦ { ⊠; }, _ ↦ { } } }",
    ] {
        let d = looping(body);
        assert!(
            d.iter().any(|(code, _)| code == "E0701"),
            "PHẢI bác: {body}\n{d:?}"
        );
    }
}

fn fields(body: &str) -> Vec<(String, String)> {
    diags(&format!(
        "{METHODS}ƒ f<'a>(s: &!S<'a>, t: &!S<'a>, a: &!Vec<'a, S<'a>>, g: &![S<'a>; 2], c: bool) ! {{mem}} {{ {body} }}"
    ))
}

#[test]
fn a_vec_in_a_struct_field_can_be_drained() {
    for body in [
        "⟳ s.items.len() > 0usize { s.items.pop(); }",
        "⟳ s.items.len() > 0usize { s.items.pop(); s.other.push(1u64); s.n ← 1u64; t.refill(); }",
        "⟳ ¬s.items.none_left() { n ≔ s.items.len(); s.items.truncate(n - 1usize); }",
        "⟳ { ⌥ s.items.take() { Some(x) ↦ { s.other.push(x); }, None ↦ { ⊠; } } }",
    ] {
        assert_eq!(fields(body), Vec::new(), "{body}");
    }
}

#[test]
fn a_field_that_may_be_refilled_or_replaced_is_rejected() {
    for body in [
        "⟳ s.items.len() > 0usize { s.items.pop(); s.items.push(1u64); }",
        "⟳ s.items.len() > 0usize { s.items.pop(); s.refill(); }",
        "⟳ s.items.len() > 0usize { s.items.pop(); refill(&!s.items); }",
        "⟳ s.items.len() > 0usize { s.items.pop(); q ≔ &!*s; q.items.push(1u64); }",
        "μar ≔ Arena::new(); ⟳ s.items.len() > 0usize { s.items.pop(); s.items ← Vec::new(&ar); }",
        "⟳ s.items.len() > 0usize { s.other.pop(); }",
        "⟳ s.items.len() > 0usize { t.items.pop(); }",
        "μi ≔ 0usize; ⟳ a[i].items.len() > 0usize { a[i].items.pop(); i ← 1usize - i; }",
        "⟳ { ⌥ s.items.take() { Some(x) ↦ { s.items.push(x); }, None ↦ { ⊠; } } }",
        "μi ≔ 0usize; ⟳ c { ⎇ g[i].items.len() > 0usize { i ← 1usize - i; g[i].items.pop(); } }",
    ] {
        let d = fields(body);
        assert!(
            d.iter().any(|(code, _)| code == "E0701"),
            "PHẢI bác: {body}\n{d:?}"
        );
    }
}

// FB-DRAIN-2: `r` gán bằng `&*v` ở một đường nhưng trỏ chỗ khác ở đường khác; `Vec::len(r)` không được coi là `v.len()`.
#[test]
fn a_reference_that_may_point_elsewhere_does_not_stand_for_the_vec_fb_drain_2() {
    for body in [
        "⟳ v.len() > 0usize { r ≔ ⎇ c { &*v } ⇝ { pick(&*w) }; n ≔ Vec::len(r); v.truncate(n - 1usize); }",
        "⟳ v.len() > 0usize { μr ≔ &*v; p ≔ &!r; *p ← &*w; n ≔ Vec::len(r); v.truncate(n - 1usize); }",
    ] {
        let d = looping(body);
        assert!(
            d.iter().any(|(code, _)| code == "E0701"),
            "PHẢI bác: {body}\n{d:?}"
        );
    }
    let own = "⟳ v.len() > 0usize { r ≔ &*v; n ≔ Vec::len(r); v.truncate(n - 1usize); }";
    assert_eq!(looping(own), Vec::new(), "{own}");
}

/// ADR-M8-39: phân tích rút `Vec` không có bộ soát thứ hai (xem ADR), nên giữ cố định dạng treo mà đối chứng cài lỗi "mọi `truncate` đều
/// làm ngắn" nhận nhầm: một đường cắt về một độ dài không liên quan.
#[test]
fn a_path_that_truncates_to_an_unrelated_length_does_not_drain_adr_m8_39() {
    for f in [
        "ƒ f(v: &!Vec<u64>, m: u64) ! {mem} { ⟳ v.len() > 0usize { ⎇ m == 77u64 { v.truncate(v.len() - 1usize); } ⇝ { v.truncate(100usize); } } }",
        "ƒ f(v: &!Vec<u64>, k: usize) ! {mem} { ⟳ v.len() > 0usize { v.truncate(k); } }",
    ] {
        let d = diags(f);
        assert!(d.iter().any(|(code, _)| code == "E0701"), "{f}: {d:?}");
    }
}
