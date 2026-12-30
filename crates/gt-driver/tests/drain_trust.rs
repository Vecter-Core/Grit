//! ADR-M8-32: luật vòng rút `Vec` (gt-term/src/drain.rs) tin, không kiểm thân, đúng năm hàm nội tại của prelude: `len`, `truncate`, `reserve`,
//! `as_slice`, `as_mut_slice` (hợp đồng: docs/TCB_INTRINSICS.md §B3). Điều nó dựa vào: KHÔNG hàm nào làm `Vec` dài ra, `len` trả đúng độ dài.
//! Hai test này đỏ khi một trong các điều đó đổi.

/// Còn là hàm nội tại (thân rỗng, backend cài). Thành hàm Grit thường thì phải bỏ khỏi danh sách tin và kiểm thân như `pop`.
#[test]
fn the_trusted_vec_functions_are_still_bodyless_intrinsics() {
    let prelude = include_str!("../../../lib/core/prelude.gt");
    for line in [
        "  ƒ len(&self) → usize ! ∅ { }",
        "  ƒ as_slice(&self) → &[T] ! ∅ { }",
        "  ƒ as_mut_slice(&!self) → &![T] ! ∅ { }",
        "  ƒ reserve(&!self, n: usize) ! {mem} { }",
        "  ƒ truncate(&!self, n: usize) ! ∅ { }",
    ] {
        assert!(prelude.lines().any(|l| l == line), "đã đổi: {line}");
    }
}

#[cfg(feature = "llvm")]
fn both_backends(name: &str, src: &str, want: &str) {
    let dir = std::env::temp_dir().join(format!("gt-drain-trust-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tạo thư mục tạm");
    let file = dir.join("prog.gt");
    std::fs::write(&file, src).expect("ghi");
    for backend in ["interpreter", "llvm"] {
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_gritc"))
            .args(["run", "--json", &format!("--backend={backend}")])
            .arg(&file)
            .output()
            .expect("chạy gritc");
        let text = String::from_utf8_lossy(&o.stdout);
        assert!(
            o.status.code() == Some(0)
                && (text.contains(&format!("\"value\":\"{want}\""))
                    || text.contains(&format!("\"value\":\"Int({want},"))),
            "{backend}: {text}\n{}",
            String::from_utf8_lossy(&o.stderr)
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Đo trên cả hai backend: sau mỗi hàm, độ dài không tăng.
#[cfg(feature = "llvm")]
#[test]
fn the_trusted_vec_functions_never_grow_a_vec() {
    let src = "ƒ main() → u64 ! {mem} {
  μar ≔ Arena::new();
  μv ≔ Vec::new(&ar);
  v.push(1u64); v.push(2u64); v.push(3u64);
  μh ≔ v.len() as u64;
  v.reserve(100usize);
  h ← h * 10u64 + v.len() as u64;
  n ≔ v.as_slice().len();
  h ← h * 10u64 + n as u64 + v.len() as u64 * 100u64;
  w ≔ v.as_mut_slice();
  w[0] ← 9u64;
  h ← h * 1000u64 + v.len() as u64;
  v.truncate(50usize);
  h ← h * 10u64 + v.len() as u64;
  v.truncate(2usize);
  h ← h * 10u64 + v.len() as u64;
  v.truncate(0usize);
  v.truncate(7usize);
  h ← h * 10u64 + v.len() as u64;
  h
}
";
    // 3 ; 33 ; 33·10+303=633 ; 633·1000+3=633003 ; rồi 3, 2, 0
    let want = "633003320";
    both_backends("ops", src, want);
}

/// Arena dùng chung (các dòng CÓ ĐIỀU KIỆN của bảng): `push` làm `Vec` KHÁC cấp khối mới trên cùng Arena trong lúc `v` đang bị rút không
/// đổi độ dài hay phần tử của `v`, và ngược lại.
#[cfg(feature = "llvm")]
#[test]
fn draining_a_vec_is_not_disturbed_by_pushes_to_another_on_the_same_arena() {
    let src = "ƒ main() → u64 ! {mem, div} {
  μar ≔ Arena::new();
  μv ≔ Vec::new(&ar);
  μw ≔ Vec::new(&ar);
  ⟳ i in 0u64..200u64 { v.push(i); }
  μsum ≔ 0u64;
  μsteps ≔ 0u64;
  ⟳ v.len() > 0usize {
    n ≔ v.len();
    x ≔ v.as_slice()[n - 1usize];
    ⟳ k in 0u64..7u64 { w.push(x +% k); }
    v.reserve(1usize);
    ⎇ v.len() ≠ n { steps ← steps +% 1000000u64; }
    v.truncate(n - 1usize);
    ⎇ v.len() ≠ n - 1usize { steps ← steps +% 1000000u64; }
    sum ← sum +% x;
    steps ← steps +% 1u64;
  }
  μwsum ≔ 0u64;
  ⟳ j in 0usize..w.len() { wsum ← wsum +% w.as_slice()[j]; }
  steps *% 1000000000000u64 +% (w.len() as u64) *% 100000000u64 +% sum *% 100000u64 +% wsum / 1000u64
}
";
    // v: 200 lượt, tổng 0..199 = 19900; w: 1400 phần tử, tổng 7·19900 + 200·21 = 143500
    let want =
        (200u64 * 1_000_000_000_000 + 1400 * 100_000_000 + 19900 * 100_000 + 143).to_string();
    both_backends("arena", src, &want);
}
