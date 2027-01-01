//! Mỗi chương trình dưới đây KHÔNG dừng và chỉ bị bác nhờ đúng một vế điều kiện của bộ nhận: bỏ vế đó (ở mọi lớp
//! kiểm nó) thì chương trình được nhận (đo 2027-01-01, `tay`). Đo theo dòng không thấy được việc này.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_kernel::CertifiedProver;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

/// Có E0701 hay E0702 (chưa chứng minh dừng) cho chương trình đầy đủ `src`.
fn refused(src: &str) -> bool {
    let (t, m) = common::mir(src);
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
        .any(|d| matches!(d.code.as_str(), "E0701" | "E0702"))
}

#[test]
fn each_condition_alone_refuses_a_loop_that_never_ends() {
    for (clause, src) in [
        (
            "a được gán lại giữa lúc tính −a và lời gọi",
            r#"ƒ f(z: u32) → u32 ! ∅ ⊳ z < 10u32 { μi ≔ 1u32; μm ≔ 2u32; ⟳ i < 1000u32 { μn ≔ 0u32 -% m; m ← 1u32; i ← i + band(m, n); m ← 2u32; } i }
ƒ main() → u32 ! ∅ { f(0u32) }"#,
        ),
        (
            "biến giữ −a bị mượn",
            r#"ƒ f(m: u32) → u32 ! ∅ ⊳ m < 100u32 { μi ≔ 1u32; ⟳ i < 1000u32 { μn ≔ 0u32 -% i; r ≔ &!n; *r ← 0u32; i ← i + band(i, n); } i }
ƒ main() → u32 ! ∅ { f(10u32) }"#,
        ),
        (
            "đích của bnot bị mượn",
            r#"ƒ f(z: u32) → u32 ! ∅ ⊳ z < 10u32 { μi ≔ 1u32; ⟳ i < 1000u32 { μc ≔ bnot(i); r ≔ &!c; *r ← 0u32; i ← i + band(i, c +% 1u32) - 0u32; i ← i - 0u32; ⎇ i == 1u32 { } } i }
ƒ main() → u32 ! ∅ { f(0u32) }"#,
        ),
        (
            "đích của bnot bị gán lại",
            r#"ƒ main() → u64 ! ∅ {
 μi ≔ 1u32; μz ≔ 0u32; μm ≔ 0u32 - 0;
 ⟳ i <= 1000u32 {
  μc ≔ bnot(i); i ← i + band({ c ← z; i }, c +% 1u32);
 }
 i as u64
}"#,
        ),
        (
            "bnot lấy đối số khác a",
            r#"ƒ f(m: u32) → u32 ! ∅ ⊳ m < 100u32 { μi ≔ 1u32; ⟳ i < 1000u32 { i ← i + band(i, bnot(m) +% 1u32); } i }
ƒ main() → u32 ! ∅ { f(10u32) }"#,
        ),
        (
            "bnot(a) +% 0 không phải −a",
            r#"ƒ f(m: u32) → u32 ! ∅ ⊳ m < 100u32 { μi ≔ 1u32; ⟳ i < 1000u32 { i ← i + band(i, bnot(i) +% 0u32); } i }
ƒ main() → u32 ! ∅ { f(10u32) }"#,
        ),
        (
            "0 −% j với j khác a",
            r#"ƒ f(z: u32) → u32 ! ∅ ⊳ z < 10u32 { μi ≔ 1u32; ⟳ i < 1000u32 { i ← i + band(i, 0u32 -% z); } i }
ƒ main() → u32 ! ∅ { f(0u32) }"#,
        ),
        (
            "5 −% a không phải −a",
            r#"ƒ f(z: u32) → u32 ! ∅ ⊳ z < 10u32 { μi ≔ 1u32; ⟳ i < 1000u32 { i ← i + band(i, 5u32 -% i); } i }
ƒ main() → u32 ! ∅ { f(0u32) }"#,
        ),
        (
            "bản chép tạm cũ hơn lần ghi sau (FB-LOWBIT-3)",
            r#"ƒ f(at: u32, z: u32) ! ∅ ⊳ at < 100u32 { μi ≔ at + 1u32; μm ≔ z; ⟳ i <= 1000u32 { m ← z; i ← i + band(m, { m ← bnot(i) +% 1u32; i }); } }
ƒ main() ! ∅ { f(3u32, 0u32) }"#,
        ),
        (
            "cộng bão hoà có dấu",
            r#"ƒ f(z: i32) → i32 ! ∅ ⊳ z == 0i32 { μi ≔ 1i32; ⟳ i > z ↓ i { i ← i +^ 1i32; } i }
ƒ main() → i32 ! ∅ { f(0i32) }"#,
        ),
        (
            "cắt còn len − 0",
            r#"ƒ main() → u64 ! {mem} { μar ≔ Arena::new(); μv ≔ Vec::new(&ar); v.push(1u64); v.push(2u64); ⟳ v.len() > 0usize { v.truncate(v.len() - 0usize); } 0u64 }"#,
        ),
        (
            "cắt còn k − 1 với k không phải len",
            r#"ƒ main() → u64 ! {mem} { μar ≔ Arena::new(); μv ≔ Vec::new(&ar); v.push(1u64); v.push(2u64); ⟳ v.len() > 0usize { k ≔ 9usize; v.truncate(k - 1usize); } 0u64 }"#,
        ),
        (
            "truncate(9) không ngắn đi",
            r#"ƒ main() → u64 ! {mem} { μar ≔ Arena::new(); μv ≔ Vec::new(&ar); v.push(1u64); v.push(2u64); ⟳ v.len() > 0usize { v.truncate(9usize); } 0u64 }"#,
        ),
        (
            "truncate(0) khi Vec có thể đã rỗng",
            r#"ƒ main() → u64 ! {mem} { μar ≔ Arena::new(); μv ≔ Vec::new(&ar); v.push(1u64); v.push(2u64); ⟳ v.len() >= 0usize { v.truncate(0usize); } 0u64 }"#,
        ),
        (
            "lời gọi ngắn đi chỉ khi chưa rỗng",
            r#"ƒ cut<'a>(v: &!Vec<'a, u64>) ! ∅ { ⎇ v.len() > 0usize { v.truncate(v.len() - 1usize); } }
ƒ main() → u64 ! {mem} { μar ≔ Arena::new(); μv ≔ Vec::new(&ar); v.push(1u64); ⟳ v.len() >= 0usize { cut(&!v); } 0u64 }"#,
        ),
        (
            "push sau khi cắt",
            r#"ƒ main() → u64 ! {mem} { μar ≔ Arena::new(); μv ≔ Vec::new(&ar); v.push(1u64); v.push(2u64); ⟳ v.len() > 0usize { v.truncate(v.len() - 1usize); v.push(1u64); } 0u64 }"#,
        ),
        (
            "đối số thứ hai là &!v",
            r#"ƒ grow<'a>(k: u64, v: &!Vec<'a, u64>) ! {mem} { v.push(k); v.push(k); }
ƒ main() → u64 ! {mem} { μar ≔ Arena::new(); μv ≔ Vec::new(&ar); v.push(1u64); v.push(2u64); ⟳ v.len() > 0usize { v.truncate(v.len() - 1usize); grow(1u64, &!v); } 0u64 }"#,
        ),
        (
            "v được gán lại trong vòng",
            r#"ƒ one<'a>(ar: &'a Arena) → Vec<'a, u64> ! {mem} { μw ≔ Vec::new(ar); w.push(1u64); w.push(2u64); w }
ƒ main() → u64 ! {mem} { μar ≔ Arena::new(); μv ≔ one(&ar); ⟳ v.len() > 0usize { v.truncate(v.len() - 1usize); v ← one(&ar); } 0u64 }"#,
        ),
        (
            "&!v vào hàm không tóm tắt được",
            r#"ƒ grow<'a>(v: &!Vec<'a, u64>, n: u64) ! {mem} ↓ n { ⎇ n > 0u64 { v.push(1u64); v.push(1u64); grow(v, n - 1u64); } }
ƒ main() → u64 ! {mem} { μar ≔ Arena::new(); μv ≔ Vec::new(&ar); v.push(1u64); v.push(2u64); ⟳ v.len() > 0usize { v.truncate(v.len() - 1usize); grow(&!v, 1u64); } 0u64 }"#,
        ),
    ] {
        assert!(refused(src), "nhận sai khi xét vế: {clause}\n{src}");
    }
}

/// Bên nhận: mỗi chương trình đi qua một nhánh của bộ nhận (dạng phủ định của "còn phần tử", bộ đổi tên của hai cận).
#[test]
fn loops_that_end_through_less_travelled_branches_are_accepted() {
    for src in [
        r#"ƒ cut<'a>(v: &!Vec<'a, u64>) ! ∅ { ⎇ v.len() <= 0usize { } ⇝ { v.truncate(v.len() - 1usize); } }
ƒ main() → u64 ! {mem} { μar ≔ Arena::new(); μv ≔ Vec::new(&ar); v.push(1u64); v.push(2u64); ⟳ v.len() > 0usize { cut(&!v); } 0u64 }"#,
        r#"ƒ cut<'a>(v: &!Vec<'a, u64>) ! ∅ { t ≔ ¬(v.len() == 0usize); ⎇ t { v.truncate(v.len() - 1usize); } }
ƒ main() → u64 ! {mem} { μar ≔ Arena::new(); μv ≔ Vec::new(&ar); v.push(1u64); v.push(2u64); ⟳ v.len() > 0usize { cut(&!v); } 0u64 }"#,
        r#"ƒ cut<'a>(v: &!Vec<'a, u64>) ! ∅ { t ≔ ¬(v.len() <= 0usize); ⎇ t { v.truncate(v.len() - 1usize); } }
ƒ main() → u64 ! {mem} { μar ≔ Arena::new(); μv ≔ Vec::new(&ar); v.push(1u64); v.push(2u64); ⟳ v.len() > 0usize { cut(&!v); } 0u64 }"#,
        r#"ƒ cut<'a>(v: &!Vec<'a, u64>) ! ∅ { t ≔ ¬(¬(v.len() == 0usize)); ⎇ t { } ⇝ { v.truncate(v.len() - 1usize); } }
ƒ main() → u64 ! {mem} { μar ≔ Arena::new(); μv ≔ Vec::new(&ar); v.push(1u64); v.push(2u64); ⟳ v.len() > 0usize { cut(&!v); } 0u64 }"#,
        r#"ƒ f(m: u32, p: u32) → u32 ! ∅ ⊳ m < 100u32 ∧ p < 100u32 { μi ≔ 0u32; μj ≔ 0u32; ⟳ i < m ∨ j < p ↓ (m - i) + (p - j) { μa ≔ [1u32, 2u32, 3u32]; a[(i % 3u32) as usize] ← j; q ≔ a[(j % 3u32) as usize]; ⎇ i < m { i ← i + 1u32; } ⇝ { j ← j + 1u32; } } i + j }
ƒ main() → u32 ! ∅ { f(10u32, 7u32) }"#,
        r#"ƒ one(x: u32) → u32 ! ∅ { x }
▢ R { a: u32, b: u32 }
ƒ f(m: u32, p: u32) → u32 ! ∅ ⊳ m < 100u32 ∧ p < 100u32 { μi ≔ 0u32; μj ≔ 0u32; ⟳ i < m ∨ j < p ↓ (m - i) + (p - j) { d ≔ (i as i32); e ≔ -d; q ≔ 100u32 / (i + 1u32); g ≔ one; w ≔ g(i); r ≔ R { a: i, b: j }; c ≔ (i + j) as u8; ⎇ i < m { i ← i + 1u32; } ⇝ { j ← j + 1u32; } } i + j }
ƒ main() → u32 ! ∅ { f(10u32, 7u32) }"#,
        r#"ƒ f(m: u32, p: u32) → u32 ! ∅ ⊳ m < 100u32 ∧ p < 100u32 { μi ≔ 0u32; μj ≔ 0u32; ⟳ i < m ∨ j < p ↓ (m - i) + (p - j) { a ≔ [1u32, 2u32, 3u32]; s ≔ &a[0usize..(i % 3u32) as usize]; q ≔ s.len(); t ≔ &a[(j % 3u32) as usize..]; u ≔ t.len(); ⎇ i < m { i ← i + 1u32; } ⇝ { j ← j + 1u32; } } i + j }
ƒ main() → u32 ! ∅ { f(10u32, 7u32) }"#,
    ] {
        assert!(!refused(src), "bị từ chối oan:\n{src}");
    }
}
