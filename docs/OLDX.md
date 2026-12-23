# OLDX — 2026-12-23

Mốc trước sửa e5185d7c. Mỗi mẫu chạy lần lượt `gritc check FILE`, `gritc run --backend=interpreter FILE`, `gritc run --backend=llvm FILE`. Thêm `--edition=2` cho mirB. Ba số là mã thoát theo thứ tự trên. Lệnh đỏ dừng trước khi chạy nên không có giá trị hay Drop. Giá trị ghi theo thứ tự thông dịch rồi LLVM.

## bcA2

Đúng, FB-OLDX-1. Trước sửa cả ba lệnh trả 0 vì main không gọi bad. Biến thể Some tạo khoản vay ở lệnh riêng đã bị E0406 từ trước. Oracle động không vào được bad do cần seed đệ quy. Bộ sinh same_stmt đòi E0406 trên tám độ sâu.

### bcA20.gt

```text
▢ Node<'a> { next: &'a Node<'a>, v: i32 }
ƒ bad<'a>(init: &'a Node<'a>) → i32 ! ∅ {
μn ≔ Node { next: init, v: 1 };
n.next ← &n;
(*n.next).v
}
ƒ main() → i32 ! ∅ { 0 }
```

Exit 0 / 0 / 0 · chạy xong (backend: interpreter); main trả về Int(0, I32) / chạy xong (backend: llvm); main trả về 0

### bcA21.gt

```text
▢ Node<'a> { next: Option<&'a Node<'a>>, v: i32 }
ƒ main() → i32 ! ∅ {
  μn ≔ Node { next: None, v: 1 };
  n.next ← Some(&n);
  n.next.unwrap().v
}
```

Exit 1 / 1 / 1 · E0406, E0406, E0902

## bcA4

Không tái hiện. Autoref sau đối số theo ADR-C14.

### bcA40.gt

```grit
▢ Boxed { v: i32 }
⊐ Boxed {
ƒ get(&self) → i32 ! ∅ { self.v }
ƒ add(&!self, k: i32) ! ∅ { self.v ← self.v +% k; }
}
ƒ main() → i32 ! ∅ {
μb ≔ Boxed { v: 1 };
b.add(b.get());
b.v
}
```

Exit 0 / 0 / 0 · chạy xong (backend: interpreter); main trả về Int(2, I32) / chạy xong (backend: llvm); main trả về 2

## bcA6

Có E0404 theo chính sách FB-V3-06. Có giữ Drop sâu trên toàn Pair hay xét riêng trường có glue? Đề xuất giữ kiểm sâu tới khi chứng minh được glue không thể truy cập r.

### bcA60.gt

```text
▢ G { v: i32 }
⊐ Drop for G { ƒ drop(&!self) ! ∅ { } }
▢ Pair<'a> { r: &!'a i32, g: G }
ƒ reborrow<'a>(x: &!'a i32) → &!'a i32 ! ∅ {
w ≔ Pair { r: x, g: G { v: 1 } };
&!*w.r
}
ƒ main() → i32 ! ∅ { μx ≔ 3; *reborrow(&!x) }
```

Exit 1 / 1 / 1 · E0404

## mirB2

Không tới MIR. Edition 2 bác Option<!> bằng E0314. Không suy luận về MIR tự dựng.

### mirB20.gt

```text
ƒ f(o: Option<!>, c: bool) → Option<i32> ! ∅ {
  x: i32 ≔ ⎇ c { o? } ⇝ { 42 };
  Some(x)
}
ƒ main() → i32 ! ∅ { f(None, false).unwrap() }
```

Exit 1 / 1 / 1 · E0301, E0314

## mirB4

Không thấy đảo thứ tự giữa hai backend. Tổng 3 không phân biệt thứ tự. Đọc a ở đuôi khối cho 1. Mẫu 42 abort do chia 0 ở tag 1 trước khi tag 2 có thể trừ tràn. let_pat_into đã nằm trong in_stmt.

### mirB40.gt

```text
▢ G<'a> { log: &!'a u64, tag: u64 }
⊐ <'a> Drop for G<'a> { ƒ drop(&!self) ! ∅ { *self.log ← *self.log *% 10u64 +% self.tag; } }
ƒ main() → u64 ! ∅ {
  μa ≔ 0u64;
  μb ≔ 0u64;
  {
    (_, x) ≔ (G { log: &!a, tag: 1u64 }, G { log: &!b, tag: 2u64 });
  };
  a +% b
}
```

Exit 0 / 0 / 0 · chạy xong (backend: interpreter); main trả về Int(3, U64) / chạy xong (backend: llvm); main trả về 3

### mirB41.gt

```text
▢ G<'a> { log: &!'a u64, tag: u64 }
⊐ <'a> Drop for G<'a> { ƒ drop(&!self) ! ∅ { *self.log ← *self.log *% 10u64 +% self.tag; } }
ƒ main() → u64 ! ∅ {
  μa ≔ 0u64;
  μb ≔ 0u64;
  {
    (_, x) ≔ (G { log: &!a, tag: 1u64 }, G { log: &!b, tag: 2u64 });
    a
  }
}
```

Exit 0 / 0 / 0 · chạy xong (backend: interpreter); main trả về Int(1, U64) / chạy xong (backend: llvm); main trả về 1

### mirB42.gt

```text
ƒ probe(t: u64) → u64 ! ∅ { 10u64 / (t - 1u64) }
▢ G { tag: u64 }
⊐ Drop for G { ƒ drop(&!self) ! ∅ {
  ⎇ self.tag == 1u64 { x ≔ probe(self.tag); } ⇝ { y ≔ 1u64 - self.tag; }
} }
ƒ main() → u64 ! ∅ {
  (_, x) ≔ (G { tag: 1u64 }, G { tag: 2u64 });
  0u64
}
```

Exit 0 / 70 / 70 · chương trình abort: div_by_zero (mã thoát 70, backend: interpreter) / chương trình abort: div_by_zero (mã thoát 70, backend: llvm)

## mirB5

Không tái hiện lỗi dừng. Vòng hữu hạn trả 3.

### mirB50.gt

```grit
ƒ main() → u32 ! ∅ {
  μk ≔ 0u32;
  ⟳ k < 3u32 ⋈ (∀ i ∈ 0u32..k : i < 3u32) {
    k ← k +% 1u32;
  }
  k
}
```

Exit 0 / 0 / 0 · chạy xong (backend: interpreter); main trả về Int(3, U32) / chạy xong (backend: llvm); main trả về 3

## mirA3

Ép trực tiếp &!i32 sang &i32 bị M4 chặn. Ép mảng theo ADR-C15 tái hiện FB-OLDX-2, trước sửa cả ba lệnh trả 1 E0402.

### mirA30.gt

```text
ƒ main() → i32 ! ∅ {
  μn ≔ 1i32;
  r: &!i32 ≔ &!n;
  y: &i32 ≔ r;
  *y
}
```

Exit 1 / 1 / 1 · E0301

### mirA31.gt

```grit
ƒ sum(a: &[i32], b: &[i32]) → i32 ! ∅ { a[0] +% b[0] }
ƒ main() → i32 ! ∅ {
  μa: [i32; 2] ≔ [3, 4];
  r: &![i32; 2] ≔ &!a;
  sum(r, r)
}
```

Exit 1 / 1 / 1 · E0402

## mirA4

Tái hiện bất đối xứng. Tạm bên phải được hủy trước khi đọc n, bên trái còn giữ khoản vay. Chọn kết thúc tạm ở mỗi lá hay giữ tới cuối câu lệnh theo quy tắc chung? Đề xuất kết thúc ở mỗi lá và ghi ngoại lệ cho điều kiện ngắn mạch. Chưa đổi ngữ nghĩa.

### mirA40.gt

```grit
▢ M<'a> { r: &!'a u64 }
⊐ <'a> Drop for M<'a> { ƒ drop(&!self) ! ∅ { *self.r ← 1u64; } }
ƒ mk<'a>(r: &!'a u64) → M<'a> ! ∅ { M { r: r } }
ƒ ok<'a>(_m: &M<'a>) → bool ! ∅ { true }

ƒ main() → u64 ! ∅ {
  μn ≔ 0u64;
  ⎇ (true ∧ ok(&mk(&!n))) ∧ (n == 1u64) { n } ⇝ { 0u64 }
}
```

Exit 0 / 0 / 0 · chạy xong (backend: interpreter); main trả về Int(1, U64) / chạy xong (backend: llvm); main trả về 1

### mirA41.gt

```text
▢ M<'a> { r: &!'a u64 }
⊐ <'a> Drop for M<'a> { ƒ drop(&!self) ! ∅ { *self.r ← 1u64; } }
ƒ mk<'a>(r: &!'a u64) → M<'a> ! ∅ { M { r: r } }
ƒ ok<'a>(_m: &M<'a>) → bool ! ∅ { true }

ƒ main() → u64 ! ∅ {
  μn ≔ 0u64;
  ⎇ ok(&mk(&!n)) ∧ (n == 1u64) { n } ⇝ { 0u64 }
}
```

Exit 1 / 1 / 1 · E0403, E0403

## interp5

Không tới thông dịch vì &str không Send. Mutex::with từ chối Vec::push theo E0313.

### interp50.gt

```text
ƒ main() → i32 ! {div} {
  spawn(core::abort, "x");
  0
}
```

Exit 1 / 1 / 1 · E0501, E0301, E0313

### interp51.gt

```text
#level("1")
▢ Lo { }
ƒ main() ! {mem, lock(Lo)} {
  ar ≔ Arena::new();
  v: Vec<i32> ≔ Vec::new(&ar);
  m: Mutex<Vec<i32>, Lo> ≔ Mutex::new(v);
  m.with(Vec::push, 1);
}
```

Exit 1 / 1 / 1 · E0301, E0301, E0313

## interp6

Không tái hiện qua nguồn hợp lệ. M6 chặn trả tham chiếu local. MIR tiêm lỗi CHƯA KIỂM.

### interp60.gt

```text
ƒ bad<'a>() → &'a i32 ! ∅ { x ≔ 42; &x }
ƒ main() → i32 ! ∅ { *bad() }
```

Exit 1 / 1 / 1 · E0404

## lex2

FB-LEX-1 đã chặn U+180F trong tên và U+206A trong chuỗi.

### lex20.gt

```text
ƒ main() → i32 ! ∅ { x᠏ ≔ 2; x᠏ }
```

Exit 1 / 1 / 1 · E1202, E1202

### lex21.gt

```text
ƒ main() → i32 ! ∅ { s ≔ "⁪"; 0 }
```

Exit 1 / 1 / 1 · E1202

## lex3

FB-LEX-1 đã chặn cả hai tên biến thể.

### lex30.gt

```text
ƒ main() → i32 ! ∅ {
  𝜇 ≔ 1i32;
  x𝐚 ≔ 2i32;
  𝜇 +% x𝐚
}
```

Exit 1 / 1 / 1 · E1203, E1203, E1203, E1203

## lex4

Cả hai lỗi đều sinh E0101. Không lọt qua driver. Hình dạng token phục hồi không quyết định chấp nhận.

### lex40.gt

```text
ƒ main() → i32 ! ∅ {
  s ≔ "\q";
  n ≔ 0xi32;
  0i32
}
```

Exit 1 / 1 / 1 · E0101, E0101

## Nhật ký kiểm tra và commit

- Hai lần đầu `bash tools/preflight.sh "$PWD"` qua (0). `source /root/codex-tasks/env.sh`, đặt GRIT_RT_LIB theo OLDX. `flock /tmp/cargo.lock cargo build --bin gritc` trả 0. Toàn bộ bảng trên đo trước sửa.
- 55c64235 và 669c51fd là hai commit đỏ. `gritc check tests/fail/E0406_self_field.gt` trả 0 sai. `gritc check tests/pass/oldx_shared_slices.gt` trả 1 sai.
- 2cb5a067 sửa bcA2. `flock /tmp/cargo.lock cargo test -p gt-borrowck --test same_stmt --no-run` trả 0 trước và sau. Chạy binary với `assignment_cannot --test-threads=2` trước sửa trả 101. Sau sửa chạy `--test-threads=2` trả 0, 4/4 qua, gồm tám độ sâu.
- ee6602dc sửa mirA3. `cargo fmt --all`, `cargo clippy -p gt-mir -p gt-borrowck -- -D warnings` và `cargo fmt --all -- --check` đều trả 0.
- Preflight cuối trả 2 sau ba lần báo 0 MB khả dụng dưới ngưỡng 5120 MB. Dừng lô nặng. CHƯA KIỂM hai mẫu bằng driver sau sửa, chạy lại khi tắt sửa, đột biến tự động và sổ MUT_OLDX.jsonl, snapshots parser/resolve, corpus lexer/borrowck/dataflow, diag_snapshot, corpus_e2e, glir_spawn, termination, keep_all, struct_pat_privacy và golden_glir. Chưa xác nhận gate. Cần kiểm lại khi đủ đĩa, đặc biệt giá trị 6 của mirA31 và chẩn đoán chính xác E0406.

## Lượt hai ngày 2026-12-23

Đọc lại FIELD_BUGS, KNOWN_LIMITATIONS, OPEN_QUESTIONS, PHASE2_ADR_DRAFTS và spec theo E0406, tái mượn, lát chung, drop, tạm và static. Giữ kiểm sâu bcA6 theo quyết định. mirA4 đúng theo quyết định mới, thay câu hỏi lượt một bằng quy tắc ở semantics §3a (86ccc123).

### mirB4

99a438a0 thêm `tests/ed2/pass/oldx_drop_order.gt`. Mẫu cần edition 2 vì edition 1 trả E0101 (1/1/1). Với `--edition=2`, check và hai run trả 0/0/0. Cả hai trả 33 = 1 × 31 + 2, tức phần bỏ qua được hủy trước x. Thứ tự ngược cho 63.

### Tắt riêng từng sửa

Dùng `git show COMMIT^:PATH` thay đúng một tệp khi dựng, khôi phục nguyên bản sau mỗi lần. Chạy ba lệnh đầu báo cáo trên từng binary. Hai test đỏ ở 55c64235 và 669c51fd.

| Mẫu | Tắt sửa | Đủ hai sửa |
|---|---|---|
| E0406_self_field (2cb5a067, check.rs) | 0/0/0, trả 0 cả hai vì main không gọi bad | 1/1/1 E0406 |
| oldx_shared_slices (ee6602dc, expr.rs) | 1/1/1 E0402 | 0/0/0, trả 6 cả hai |

Preflight và cả bốn lần `flock /tmp/cargo.lock cargo build --bin gritc` đều trả 0. `du -sm target` sau từng lần lần lượt là 1095, 1130, 1258, 1246 MiB. Dùng env.sh và GRIT_RT_LIB theo OLDX.

### Biến thể FB-OLDX-1

Cùng ba lệnh, edition mặc định. Không có Drop tự định nghĩa. Hàm bad và walk có seed đệ quy chỉ được kiểm tĩnh. main trả 0 ở các mẫu walk. Mẫu list chạy thật qua hai nút. Với next kiểu &L, exact đòi gán &&L cho &L nên E0301 đúng. autowalk dùng p kiểu &&L để giữ nguyên biểu thức theo yêu cầu. init đọc static gặp giới hạn đã ghi ở PHASE2_ADR_DRAFTS Q8 và gt-driver/tests/v4_38e_const_static.rs (MIR chưa hỗ trợ Const::Item static). Không đổi trình thông dịch trong gói này.

#### autowalk.gt

0/0/0 · Int(0, I32) / 0

```grit
▢ L<'a> { next: &'a L<'a>, v: i32 }
ƒ walk<'a>(a: &'a L<'a>) → i32 ! ∅ {
  μp ≔ &a;
  p ← &(*p).next;
  (*p).v
}
ƒ main() → i32 ! ∅ { 0 }
```

#### call.gt

1/1/1 · E0406

```text
▢ Node<'a> { next: &'a Node<'a>, v: i32 }
ƒ f<'a>(a: &'a Node<'a>) → &'a Node<'a> ! ∅ { a }
ƒ bad<'a>(init: &'a Node<'a>) → i32 ! ∅ {
μn ≔ Node { next: init, v: 1 };
n.next ← f(&n);
(*n.next).v
}
ƒ main() → i32 ! ∅ { 0 }
```

#### dynamic.gt

1/1/1 · E0406

```text
▢ Node<'a> { next: [&'a Node<'a>; 1], v: i32 }
ƒ bad<'a>(init: &'a Node<'a>) → i32 ! ∅ {
i ≔ 0usize;
μn ≔ Node { next: [init], v: 1 };
n.next[i] ← &n;
(*n.next[0]).v
}
ƒ main() → i32 ! ∅ { 0 }
```

#### exact.gt

1/1/1 · E0301

```text
▢ L<'a> { next: &'a L<'a>, v: i32 }
ƒ walk<'a>(a: &'a L<'a>) → i32 ! ∅ {
  μp ≔ a;
  p ← &(*p).next;
  (*p).v
}
ƒ main() → i32 ! ∅ { 0 }
```

#### index.gt

1/1/1 · E0406

```text
▢ Node<'a> { next: [&'a Node<'a>; 1], v: i32 }
ƒ bad<'a>(init: &'a Node<'a>) → i32 ! ∅ {
μn ≔ Node { next: [init], v: 1 };
n.next[0] ← &n;
(*n.next[0]).v
}
ƒ main() → i32 ! ∅ { 0 }
```

#### init.gt

0/2/0 · MIR báo “hằng ngoài phạm vi thông dịch”, LLVM trả 9

```grit
■ A: i32 ≔ {
  a ≔ 9;
  μp ≔ &a;
  p ← &*p;
  *p
};
ƒ main() → i32 ! ∅ { A }
```

#### link.gt

0/0/0 · Int(7, I32) / 7

```grit
▢ L { next: i32 }
ƒ main() → i32 ! ∅ {
  a ≔ L { next: 7 };
  μp ≔ &a.next;
  p ← &*p;
  *p
}
```

#### list.gt

0/0/0 · Int(7, I32) / 7

```grit
▢ L<'a> { next: Option<&'a L<'a>>, v: i32 }
ƒ main() → i32 ! ∅ {
  tail ≔ L { next: None, v: 7 };
  head ≔ L { next: Some(&tail), v: 1 };
  μp ≔ &head;
  ⌥ (*p).next { Some(q) ↦ { p ← &*q; }, None ↦ {} };
  (*p).v
}
```

#### refwalk.gt

0/0/0 · Int(0, I32) / 0

```grit
▢ L<'a> { next: &'a L<'a>, v: i32 }
ƒ walk<'a>(a: &'a L<'a>) → i32 ! ∅ {
  μp ≔ &a;
  p ← &(**p).next;
  (**p).v
}
ƒ main() → i32 ! ∅ { 0 }
```

#### static.gt

1/1/1 · E0308

```text
■ A: [i32; 1] ≔ [3];
ƒ main() → i32 ! ∅ { A[0] ← 2; A[0] }
```

#### through.gt

1/1/1 · E0406

```text
▢ Node<'a> { next: &'a Node<'a>, v: i32 }
ƒ bad<'a>(init: &'a Node<'a>) → i32 ! ∅ {
μn ≔ Node { next: init, v: 1 };
r ≔ &!n;
(*r).next ← &*r;
(*(*r).next).v
}
ƒ main() → i32 ! ∅ { 0 }
```

#### unique.gt

1/1/1 · E0406

```text
▢ Node<'a> { next: &'a Node<'a>, v: i32 }
ƒ bad<'a>(init: &'a Node<'a>) → i32 ! ∅ {
μn ≔ Node { next: init, v: 1 };
r ≔ &!n;
(*r).next ← &*r;
(*n.next).v
}
ƒ main() → i32 ! ∅ { 0 }
```

#### walk.gt

0/0/0 · Int(0, I32) / 0

```grit
▢ L<'a> { next: &'a L<'a>, v: i32 }
ƒ walk<'a>(a: &'a L<'a>) → i32 ! ∅ {
  μp ≔ a;
  p ← &*(*p).next;
  (*p).v
}
ƒ main() → i32 ! ∅ { 0 }
```
