//! Ca hồi quy rút từ `tools/diff_fuzz.py`: `--checks=proven` phải cho cùng kết quả với `--checks=all`.
//! Mỗi chương trình đổi dữ liệu SAU khi một sự kiện về nó đã được biết; bỏ nhầm kiểm tra thì hai lần chạy lệch nhau.
use std::process::Command;

const ABORT: i32 = 70;

fn run_both(name: &str, files: &[(&str, &str)], want: i32) {
    let dir = std::env::temp_dir().join(format!("grit-pva-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (file, text) in files {
        std::fs::write(dir.join(file), text).unwrap();
    }
    for checks in ["all", "proven"] {
        let out = Command::new(env!("CARGO_BIN_EXE_gritc"))
            .args(["run", "--backend=interpreter", "--edition=2"])
            .arg(format!("--checks={checks}"))
            .arg(&dir)
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(want),
            "{name} --checks={checks}\n{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn slice_field_shrunk_through_unique_ref_keeps_its_bounds_check() {
    let src = "▢ C<'a> { d: &'a [u64] }
⊐<'a> C<'a> { ƒ cut(&!self) ! ∅ { self.d ← &self.d[..0usize]; } }
ƒ f(a: &[u64]) → u64 ! ∅ {
  μc ≔ C { d: a };
  ⎇ 0usize < c.d.len() { c.cut(); ⏎ c.d[0usize]; }
  0u64
}
ƒ main() → u64 ! ∅ { a ≔ [1u64, 2u64]; f(&a[..]) }
";
    run_both("field", &[("main.gt", src)], ABORT);
}

#[test]
fn slice_field_overwritten_after_a_guard_keeps_its_bounds_check() {
    let src = "▢ C<'a> { d: &'a [u64] }
ƒ f(a: &[u64], n: usize) → u64 ! ∅ ⊳ n <= a.len() {
  μc ≔ C { d: a };
  ⎇ 0usize < c.d.len() { c.d ← &a[..n]; ⏎ c.d[0usize]; }
  0u64
}
ƒ main() → u64 ! ∅ { a ≔ [1u64, 2u64]; f(&a[..], 0usize) }
";
    run_both("field-write", &[("main.gt", src)], ABORT);
}

#[test]
fn vec_truncated_by_a_method_keeps_its_bounds_check() {
    let src = "▢ C<'a> { v: Vec<'a, u64> }
⊐<'a> C<'a> { ƒ clear(&!self) ! ∅ { self.v.truncate(0usize); } }
ƒ f(ar: &Arena) → u64 ! {mem} {
  μc ≔ C { v: Vec::new(ar) };
  c.v.push(7u64);
  ⎇ 0usize < c.v.len() { c.clear(); ⏎ c.v.as_slice()[0usize]; }
  0u64
}
ƒ main() → u64 ! {mem} { μar ≔ Arena::new(); f(&ar) }
";
    run_both("vec", &[("main.gt", src)], ABORT);
}

#[test]
fn postcondition_broken_on_one_path_only_is_checked_on_that_path() {
    let src = "ƒ f(a: u8, b: u8) → u8 ! ∅ ⊲ result <= 5u8 ∨ result == b {
  ⎇ a > 100u8 { ⏎ a; }
  b
}
ƒ main() → u8 ! ∅ { x ≔ f(3u8, 200u8); f(x, 1u8) }
";
    run_both("post", &[("main.gt", src)], ABORT);
}

#[test]
fn trait_default_method_across_files_keeps_the_callee_bounds_check() {
    let module = "◈ ▢ R<'a> { ◈ d: &'a [u64] }
◈ ⊏ Sh {
  ƒ at(&self, i: usize) → u64 ! ∅;
  ƒ two(&self, i: usize) → u64 ! ∅ { self.at(i + 1usize) }
}
◈ ⊐<'a> Sh for R<'a> { ƒ at(&self, i: usize) → u64 ! ∅ { self.d[i] } }
";
    let main = "⇲ m::R;
⇲ m::Sh;
ƒ f(a: &[u64]) → u64 ! ∅ { q ≔ R { d: a }; ⎇ 1usize < a.len() { ⏎ q.two(1usize); } 0u64 }
ƒ main() → u64 ! ∅ { a ≔ [1u64, 2u64]; f(&a[..]) }
";
    run_both("trait", &[("m.gt", module), ("main.gt", main)], ABORT);
}

// Mỗi ca dưới đây đỏ khi bỏ đúng một chỗ xoá sự kiện cũ trong gt-oblig/analysis.rs (đột biến, 2026-12-26).

/// Canh: facts.retain và purge trong assign_local.
#[test]
fn relational_fact_dies_when_its_local_is_reassigned() {
    let src = "ƒ f(x: u64, y: u64) → u64 ! ∅ { μx0 ≔ x; μy0 ≔ y; ⎇ x0 >= y0 { y0 ← x0 +% 5u64; x0 - y0 } ⇝ { 0u64 } }
ƒ main() → u64 ! ∅ { f(9u64, 5u64) }
";
    run_both("facts", &[("main.gt", src)], ABORT);
}

/// Canh: defs.remove trong assign_local.
#[test]
fn old_definition_dies_on_reassignment_from_an_untracked_value() {
    let src = "▢ S { m: u64 }
ƒ touch(p: &!S) ! ∅ { p.m ← p.m; }
ƒ f(y: u64, m: u64) → u64 ! ∅ { a ≔ [1u64, 2u64, 3u64, 4u64]; μs ≔ S { m: m }; μc ≔ y < 4u64; c ← 4u64 > s.m; μr ≔ 0u64; ⎇ c { r ← a[y as usize]; } touch(&!s); r }
ƒ main() → u64 ! ∅ { f(9u64, 2u64) }
";
    run_both("defsrm", &[("main.gt", src)], ABORT);
}

/// Canh: quên biến trường (forget_fields trong assign_local, env.forget trong forget_fields).
#[test]
fn field_values_die_when_the_whole_struct_is_reassigned() {
    let src = "▢ S { n: u64, m: u64 }
ƒ g(v: u64) → u64 ! ∅ { v *% 3u64 +% 1u64 }
ƒ f(n0: u64) → u64 ! ∅ { μs ≔ S { n: n0, m: 0u64 }; s.n ← g(4u64); ⟳ i in 0u64..2u64 { s.n ← g(s.n); } s ← S { n: s.n, m: 4u64 }; s ← S { n: s.n, m: s.n }; y ≔ s.m +% s.m; y + 18446744073709551500u64 }
ƒ main() → u64 ! ∅ { f(5u64) }
";
    run_both("fields", &[("main.gt", src)], ABORT);
}

/// Canh: quên biến trường khi ghi một trường.
#[test]
fn field_value_written_in_a_loop_is_forgotten() {
    let src = "▢ S { n: u64, m: u64 }
ƒ f(y0: u64, m0: u64, k: u64) → u64 ! ∅ { μs ≔ S { n: k, m: m0 }; μy ≔ y0; μr ≔ 0u64; ⎇ s.n < 100u64 { ⟳ i in 0u64..2u64 { r ← r +% (s.n + 18446744073709551500u64); s.n ← y -% s.m; } } r }
ƒ main() → u64 ! ∅ { f(4u64, 5u64, 4u64) }
";
    run_both("loop", &[("main.gt", src)], ABORT);
}

/// Canh: env.forget của đích khi vế phải không biểu diễn được.
#[test]
fn destination_value_is_forgotten_when_the_new_value_is_unknown() {
    let src = "▢ S { n: u64, m: u64 }
ƒ g(v: u64) → u64 ! ∅ { v *% 3u64 +% 1u64 }
ƒ f(y: u64, n0: u64, m0: u64) → u64 ! ∅ { μs ≔ S { n: n0, m: m0 }; μz ≔ 2u64; μr ≔ 0u64; s.m ← g(s.n); { q ≔ &!s; }; ⎇ s.m >= s.n { ⎇ y >= z { z ← s.m; r ← r +% (y - z); } } r }
ƒ main() → u64 ! ∅ { f(9u64, 3u64, 3u64) }
";
    run_both("rel", &[("main.gt", src)], ABORT);
}

/// Canh: retain_atoms trong assign_local.
#[test]
fn precondition_atom_dies_when_the_local_is_reassigned() {
    let src = "ƒ small(v: u64) → bool ! ∅ { v < 4u64 }
ƒ need(v: u64) → u64 ! ∅ ⊳ small(v) { v }
ƒ f(x: u64) → u64 ! ∅ { μv ≔ x; ⎇ small(v) { v ← 9u64; need(v) } ⇝ { 0u64 } }
ƒ main() → u64 ! ∅ { f(1u64) }
";
    run_both("c1", &[("main.gt", src)], ABORT);
}

/// Canh: retain_atoms sau ghi qua phép chiếu.
#[test]
fn precondition_atom_dies_when_a_field_is_written() {
    let src = "▢ S { n: u64 }
ƒ smalls(v: &S) → bool ! ∅ { v.n < 4u64 }
ƒ needs(v: &S) → u64 ! ∅ ⊳ smalls(v) { v.n }
ƒ f(x: u64) → u64 ! ∅ { μs ≔ S { n: x }; ⎇ smalls(&s) { s.n ← 9u64; needs(&s) } ⇝ { 0u64 } }
ƒ main() → u64 ! ∅ { f(1u64) }
";
    run_both("c2", &[("main.gt", src)], ABORT);
}

/// Canh: retain_atoms trong assign_local, đích là struct.
#[test]
fn precondition_atom_dies_when_the_struct_is_reassigned() {
    let src = "▢ S { n: u64 }
ƒ smalls(v: &S) → bool ! ∅ { v.n < 4u64 }
ƒ needs(v: &S) → u64 ! ∅ ⊳ smalls(v) { v.n }
ƒ f(x: u64) → u64 ! ∅ { μs ≔ S { n: x }; ⎇ smalls(&s) { s ← S { n: 9u64 }; needs(&s) } ⇝ { 0u64 } }
ƒ main() → u64 ! ∅ { f(1u64) }
";
    run_both("c3", &[("main.gt", src)], ABORT);
}

/// Canh: env.forget của nguyên tử độ dài khi lát được gán từ nguồn không biết độ dài.
#[test]
fn slice_length_is_forgotten_when_the_new_length_is_unknown() {
    let src = "ƒ f(k: usize) → u64 ! ∅ { a ≔ [1u64, 2u64, 3u64, 4u64]; μv: &[u64] ≔ &a[..]; ⎇ k < v.len() { t ≔ [&a[0usize..0usize]]; v ← t[0usize]; v[k] } ⇝ { 0u64 } }
ƒ main() → u64 ! ∅ { f(1usize) }
";
    run_both("sl2", &[("main.gt", src)], ABORT);
}
