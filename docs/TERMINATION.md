# Chứng minh dừng: khi nào cần `↓`, và viết thế nào

Mọi vòng lặp và mọi đệ quy trong Grit phải có lý do dừng được compiler chứng minh, hoặc hàm phải khai hiệu ứng `{div}`. Trang này nói dạng nào được nhận ngay, dạng nào phải viết `↓`, và cách viết lại những dạng hay bị bác. Mọi khối mã dưới đây được cổng kiểm (`tools/doc_test.py`) biên dịch lại, nên nếu compiler đổi mà trang chưa đổi thì cổng đỏ.

Bộ kiểm **sound nhưng không complete**: bị bác không có nghĩa là chương trình chạy mãi.

## Ba mã lỗi

| Mã | Nghĩa | Việc nên làm |
|---|---|---|
| `E0701` | vòng lặp không có `↓` và compiler không tự suy được | viết `↓`, đổi điều kiện vòng, hoặc dùng nhiên liệu. `{div}` chỉ miễn cho vòng không điều kiện `⟳ { … }` và đệ quy |
| `E0702` | có `↓` (ở vòng hoặc hàm) nhưng không chứng minh được nó giảm và không âm | sửa `↓` hoặc đưa thêm sự kiện vào điều kiện, `⊳` |
| `E0703` | đệ quy thiếu `↓`, hoặc đệ quy qua giá trị hàm | viết `↓`, gọi trực tiếp, hoặc khai `{div}` |

## Vòng lặp được nhận không cần `↓`

Vòng `⟳ x in xs` trên range hoặc lát luôn dừng.

Vòng `⟳ điều-kiện` được nhận khi điều kiện có một phép so sánh mà thân đưa hai vế lại gần nhau. Đếm lên, đếm xuống, chia đôi và nhân đôi đều được:

```grit
ƒ count(n: u64) ! ∅ { μi ≔ 0u64; ⟳ i < n { i ← i + 1u64; } }
ƒ digits(n: u64) ! ∅ { μi ≔ n; ⟳ i > 0u64 { i ← i / 10u64; } }
ƒ half(n: u64) ! ∅ { μi ≔ 0u64; ⟳ i < n / 2u64 { i ← i + 1u64; } }
ƒ double(n: u64) ! ∅ ⊳ n < 1000u64 { μw ≔ 1u64; ⟳ w < n { w ← w * 2u64; } }
ƒ widen(n: u32) ! ∅ { μw ≔ 0u64; ⟳ w < n as u64 { w ← w + 1u64; } }
ƒ main() ! ∅ { }
```

Bước tiến là biến cũng được, khi `⊳` cho biết nó ít nhất bằng 1:

```grit
ƒ stride(n: u64, s: u64) ! ∅ ⊳ n < 1000u64 ⊳ s >= 1u64 ⊳ s < 100u64 { μi ≔ 0u64; ⟳ i < n { i ← i + s; } }
ƒ main() ! ∅ { }
```

Tìm nhị phân, thuật toán Euclid với `≠ 0`, và cờ được gán từ một phép so sánh:

```grit
ƒ lower(a: &[u32]) → usize ! ∅ ⊳ a.len() < 1000usize {
  μlo ≔ 0usize;
  μhi ≔ a.len();
  ⟳ lo < hi {
    mid ≔ lo + (hi - lo) / 2usize;
    ⎇ a[mid] < 5u32 { lo ← mid + 1usize; } ⇝ { hi ← mid; }
  }
  lo
}
ƒ gcd(a: u64, b: u64) → u64 ! ∅ {
  μx ≔ a;
  μy ≔ b;
  ⟳ y ≠ 0u64 { t ≔ x % y; x ← y; y ← t; }
  x
}
ƒ flag(n: u64) ! ∅ { μi ≔ 0u64; μgo ≔ i < n; ⟳ go { i ← i + 1u64; go ← i < n; } }
ƒ main() ! ∅ { }
```

Trộn hai dãy, với điều kiện nối bằng `∨` hoặc `∧`. Lưu độ dài vào biến trước vòng:

```grit
ƒ merge_steps(a: &[u32], b: &[u32]) ! ∅ {
  μi ≔ 0usize;
  μj ≔ 0usize;
  n ≔ a.len();
  m ≔ b.len();
  ⟳ i < n ∨ j < m {
    ⎇ i < n { i ← i + 1usize; } ⇝ { j ← j + 1usize; }
  }
}
ƒ main() ! ∅ { }
```

Sắp chèn và sắp nổi bọt viết tự nhiên cũng được:

```grit
ƒ insertion(a: &![u64]) ! ∅ {
  ⟳ i in 1usize..a.len() {
    μj ≔ i;
    ⟳ j > 0usize ∧ a[j - 1usize] > a[j] {
      t ≔ a[j]; a[j] ← a[j - 1usize]; a[j - 1usize] ← t;
      j ← j - 1usize;
    }
  }
}
ƒ bubble(a: &![u64]) ! ∅ {
  ⟳ pass in 0usize..a.len() {
    μi ≔ 1usize;
    ⟳ i < a.len() {
      ⎇ a[i - 1usize] > a[i] { t ≔ a[i]; a[i] ← a[i - 1usize]; a[i - 1usize] ← t; }
      i ← i + 1usize;
    }
  }
}
ƒ main() ! ∅ { }
```

## Cận là phép tính trên biến

Nếu cận của vòng là phép tính trên biến (`n + k`, `2u32 * n`, `n - k`), bộ kiểm không giữ được cận đó qua các vòng và bác với `E0701`. Đặt nó vào một biến trước vòng:

```grit
ƒ f(n: u32, k: u32) ! ∅ ⊳ n <= 10000u32 ⊳ k <= 100u32 { m ≔ n + k; μi ≔ 0u32; ⟳ i < m { i ← i + 1u32; } }
ƒ main() ! ∅ { }
```

## Khi nào phải viết `↓`

`↓ m` là một biểu thức số nguyên giảm ít nhất 1 qua mỗi vòng (hoặc mỗi lời gọi đệ quy) và không bao giờ âm. `m` chỉ gồm cộng, trừ các biến, tham số, hằng và `xs.len()`; tích của hai biến thì bị bác.

**Đệ quy luôn phải viết `↓`**, compiler không đoán:

```grit
ƒ sum(a: &[u32]) → u64 ! ∅ ↓ a.len() {
  ⎇ a.len() == 0usize { 0u64 } ⇝ { sum(&a[1usize..]) }
}
ƒ split(lo: usize, hi: usize) ! ∅ ↓ hi - lo {
  ⎇ lo < hi {
    m ≔ lo + (hi - lo) / 2usize;
    split(lo, m);
    split(m + 1usize, hi);
  }
}
ƒ main() ! ∅ { }
```

```grit fail=E0703
ƒ down(n: u64) ! ∅ { ⎇ n > 0u64 { down(n - 1u64); } }
ƒ main() ! ∅ { }
```

Đệ quy tương hỗ cần `↓` ở mọi hàm trong chu trình:

```grit
ƒ even(n: u64) → bool ! ∅ ↓ n { ⎇ n == 0u64 { true } ⇝ { odd(n - 1u64) } }
ƒ odd(n: u64) → bool ! ∅ ↓ n { ⎇ n == 0u64 { false } ⇝ { even(n - 1u64) } }
ƒ main() ! ∅ { }
```

Sắp nhanh tại chỗ viết bằng cận `lo`, `hi`:

```grit
ƒ qs(a: &![u64], lo: usize, hi: usize) ! ∅ ↓ hi - lo {
  ⎇ lo < hi ∧ hi ≤ a.len() {
    p ≔ a[hi - 1usize];
    μs ≔ lo;
    ⟳ j in lo..hi - 1usize {
      ⎇ a[j] < p { t ≔ a[j]; a[j] ← a[s]; a[s] ← t; s ← s + 1usize; }
    }
    t ≔ a[s]; a[s] ← a[hi - 1usize]; a[hi - 1usize] ← t;
    ⎇ s < hi { qs(a, lo, s); qs(a, s + 1usize, hi); }
  }
}
ƒ main() ! ∅ { }
```

## Dạng còn bị bác và cách viết lại

### Đếm tới bằng `≠`

```grit fail=E0701
ƒ f(n: u64) ! ∅ { μi ≔ 0u64; ⟳ i ≠ n { i ← i + 1u64; } }
ƒ main() ! ∅ { }
```

Dùng `<`, hoặc giữ `≠` và viết `↓`:

```grit
ƒ f(n: u64) ! ∅ { μi ≔ 0u64; ⟳ i < n { i ← i + 1u64; } }
ƒ g(n: u64) ! ∅ { μi ≔ 0u64; ⟳ i ≠ n ↓ n - i { i ← i + 1u64; } }
ƒ main() ! ∅ { }
```

### Cờ được gán hằng

```grit fail=E0701
ƒ f(n: u64) ! ∅ {
  μi ≔ 0u64;
  μgo ≔ true;
  ⟳ go { ⎇ i < n { i ← i + 1u64; } ⇝ { go ← false; } }
}
ƒ main() ! ∅ { }
```

Đưa phép so sánh vào điều kiện vòng (như `count` ở trên) hoặc gán cờ từ phép so sánh (như `flag`).

Cờ `swapped` của sắp nổi bọt cũng bị bác, vì lý do dừng nằm ở nội dung mảng. Chạy số lượt cố định như `bubble` ở trên.

```grit fail=E0701
ƒ f(a: &![u64]) ! ∅ {
  μsw ≔ true;
  ⟳ sw {
    sw ← false;
    μi ≔ 1usize;
    ⟳ i < a.len() {
      ⎇ a[i - 1usize] > a[i] { t ≔ a[i]; a[i] ← a[i - 1usize]; a[i - 1usize] ← t; sw ← true; }
      i ← i + 1usize;
    }
  }
}
ƒ main() ! ∅ { }
```

### Hai dãy, đọc thẳng `len()` trong điều kiện `∨`

```grit
ƒ f(a: &[u32], b: &[u32]) ! ∅ {
  μi ≔ 0usize;
  μj ≔ 0usize;
  ⟳ i < a.len() ∨ j < b.len() { ⎇ i < a.len() { i ← i + 1usize; } ⇝ { j ← j + 1usize; } }
}
ƒ main() ! ∅ { }
```

Vòng này được nhận (FB-ORLEN-1); không cần lưu độ dài vào biến trước vòng.

### Điều kiện chỉ có phép nhân

```grit fail=E0701
ƒ f(n: u64) ! ∅ ⊳ n < 1000u64 { μp ≔ 2u64; ⟳ p * p < n { p ← p + 1u64; } }
ƒ main() ! ∅ { }
```

Thêm một cận tuyến tính vào điều kiện:

```grit
ƒ f(n: u64) ! ∅ ⊳ n < 1000u64 { μp ≔ 2u64; ⟳ p < n ∧ p * p < n { p ← p + 1u64; } }
ƒ main() ! ∅ { }
```

### Đi xuống trong đống (heap)

Với slice, viết tự nhiên qua được (ADR-M8-20): `child` luôn lớn hơn `root`.

```grit
ƒ sift(a: &[u64], k: usize) ! ∅ {
  μroot ≔ k;
  ⟳ root < a.len() / 2usize {
    μchild ≔ 2usize * root + 1usize;
    ⎇ child + 1usize < a.len() ∧ a[child] < a[child + 1usize] { child ← child + 1usize; }
    root ← child;
  }
}
ƒ main() ! ∅ { }
```

Với `&Vec<T>` thì hãy lấy slice, hoặc đặt `n ≔ a.len()` rồi viết `root < n / 2usize` kèm `↓ n - root`.

### Không có biểu thức tuyến tính nào giảm

Đệ quy kiểu Ackermann giảm theo cặp `(m, n)`, compiler không hỗ trợ:

```grit fail=E0702
ƒ f(m: u64, n: u64) ! ∅ ↓ m {
  ⎇ m > 0u64 { ⎇ n > 0u64 { f(m, n - 1u64) } ⇝ { f(m - 1u64, 1u64) } }
}
ƒ main() ! ∅ { }
```

Với những bài như vậy, hoặc bài chưa ai chứng minh được là dừng, có hai lối ra. Một là **nhiên liệu**: một bộ đếm giảm 1 mỗi vòng, nằm trong điều kiện và trong `↓`; `core::fuel_left` abort nếu nhiên liệu cạn.

```grit value=111
ƒ steps(n: u64) → u64 ! ∅ {
  μx ≔ n;
  μc ≔ 0u64;
  μfuel ≔ 1000u64;
  ⟳ x > 1u64 ∧ fuel > 0u64 ↓ fuel {
    ⎇ x % 2u64 == 0u64 { x ← x / 2u64; } ⇝ { x ← x * 3u64 + 1u64; }
    c ← c + 1u64;
    fuel ← fuel - 1u64;
  }
  core::fuel_left(fuel);
  c
}
ƒ main() → u64 ! ∅ { steps(27u64) }
```

Hai là khai `{div}` khi hàm được phép chạy mãi; hiệu ứng này lan lên mọi nơi gọi.

```grit
ƒ f(m: u64, n: u64) ! {div} {
  ⎇ m > 0u64 { ⎇ n > 0u64 { f(m, n - 1u64) } ⇝ { f(m - 1u64, 1u64) } }
}
ƒ main() ! {div} { }
```

## Khi bị báo E0701 thì làm gì

Đọc điều kiện vòng: có đại lượng nguyên nào tiến về cận ở MỌI đường qua thân không? Có mà vẫn đỏ thì thường là một trong các dạng dưới đây.

### Nạp `Vec` tới `n` phần tử

```grit fail=E0701
ƒ f(v: &!Vec<u64>, n: usize) ! {mem} { ⟳ v.len() < n { v.push(1u64); } }
ƒ main() ! ∅ { }
```

Đếm bằng một biến riêng, thường là vòng `in`:

```grit
ƒ f(v: &!Vec<u64>, n: usize) ! {mem} { ⟳ k in 0usize..n { v.push(k as u64); } }
ƒ main() ! ∅ { }
```

### Biến đếm nằm sau một tham chiếu

```grit fail=E0701
ƒ f(p: &!usize) ! ∅ { ⟳ *p < 10usize { *p ← *p + 1usize; } }
ƒ main() ! ∅ { }
```

Chép ra biến, lặp trên biến, ghi lại sau vòng:

```grit
ƒ f(p: &!usize) ! ∅ { μi: usize ≔ *p; ⟳ i < 10usize { i ← i + 1usize; } *p ← i; }
ƒ main() ! ∅ { }
```

### Quét một đoạn rồi nhảy tới cuối đoạn

```grit fail=E0701
ƒ f(s: &[u8]) ! ∅ {
  μi: usize ≔ 0usize;
  ⟳ i < s.len() {
    μj: usize ≔ i;
    ⟳ j < s.len() ∧ s[j] == s[i] { j ← j + 1usize; }
    i ← j;
  }
}
ƒ main() ! ∅ { }
```

Compiler không biết vòng trong chạy ít nhất một lần. Cho `j` bắt đầu từ `i + 1`:

```grit
ƒ f(s: &[u8]) ! ∅ {
  μi: usize ≔ 0usize;
  ⟳ i < s.len() {
    μj: usize ≔ i + 1usize;
    ⟳ j < s.len() ∧ s[j] == s[i] { j ← j + 1usize; }
    i ← j;
  }
}
ƒ main() ! ∅ { }
```

### Hàng đợi vừa đọc vừa nạp thêm

```grit fail=E0701
ƒ f(q: &!Vec<u64>) ! {mem} { μh: usize ≔ 0usize; ⟳ h < q.len() { q.push(1u64); h ← h + 1usize; } }
ƒ main() ! ∅ { }
```

Không có đại lượng nào giảm do cận cũng tăng: dùng nhiên liệu.

```grit
ƒ f(q: &!Vec<u64>) ! {mem} {
  μh: usize ≔ 0usize;
  μfuel: u64 ≔ 100000u64;
  ⟳ fuel > 0u64 ∧ h < q.len() ↓ fuel {
    ⎇ q.len() < 50usize { q.push(1u64); };
    h ← h +% 1usize;
    fuel ← fuel - 1u64;
  }
}
ƒ main() ! ∅ { }
```

## Giới hạn về số biến

Mỗi hàm theo dõi tối đa 24 biến (`docs/LIMITS_AUDIT.md`). Hàm có rất nhiều vòng có thể bị bác dù từng vòng đúng; tách thành các hàm nhỏ.
