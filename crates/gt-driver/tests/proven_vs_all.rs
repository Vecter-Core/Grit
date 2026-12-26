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
