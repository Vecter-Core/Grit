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
    let dir = std::env::temp_dir().join(format!("gt-drain-trust-{}", std::process::id()));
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
