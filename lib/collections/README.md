# collections

Thêm hai đường dẫn phù hợp với vị trí dự án vào `[dependencies]` của rig.toml. Ví dụ từ một gói cùng thư mục với collections và std

```toml
collections = { path = "../collections" }
std = { path = "../std" }
```

## Deque

`collections::Deque<'a, T>` cần `T: Copy`. Chỉ số 0 là đầu hàng. `front`, `back`, `pop_front`, `pop_back` trả `None` khi rỗng. Ngoài biên, `get` trả `None`, `set` trả `false` và giữ nguyên dữ liệu.

`new(&ar)` chưa cấp ô. Khi đầy, `push_front` và `push_back` tăng dung lượng từ 0 lên 4 rồi gấp đôi. Ví dụ khi đầu ở ô 3 của vòng 4 ô, thứ tự đọc là 3, 0, 1, 2. Sau khi nối bản sao, cùng dữ liệu nằm ở 3, 4, 5, 6. Phép đẩy mất O(1) khấu hao. Các phép còn lại mất O(1), kể cả `len`, `is_empty`, `capacity` và `clear`. Dung lượng tính bằng ô dùng được, không tính khối cũ mà Arena giữ lại. Các khối cũ có kích thước tăng theo cấp số nhân nên tổng bộ nhớ Arena dành cho hàng đợi vẫn là O(đỉnh_len), với đỉnh_len là độ dài lớn nhất từ khi tạo.

## Heap

Heap dùng phương thức công khai `Ordering.is_lt()` của std. Ví dụ Rev cũng cần std để gọi `cmp` trên u64.

`collections::Heap<'a, T>` cần `T: Ord + Copy`. `push` và `pop` mất O(log n) khấu hao. `peek`, `len`, `is_empty` và `clear` mất O(1). `peek` và `pop` trả cực đại hoặc `None` khi rỗng. Không bảo đảm thứ tự giữa các phần tử so sánh bằng nhau.

Đảo thứ tự để lấy cực tiểu trước

```gt
▢ Rev { v: u64 }
⊐ Copy for Rev { }
⊐ Ord for Rev {
  ƒ cmp(&self, o: &Rev) → Ordering ! ∅ { o.v.cmp(&self.v) }
}
ƒ main() → u64 ! {mem} {
  ar ≔ Arena::new();
  μm ≔ collections::Heap::new(&ar);
  m.push(Rev { v: 7u64 });
  m.push(Rev { v: 2u64 });
  ⌥ m.pop() { Some(x) ↦ x.v, None ↦ 99u64 }
}
```

Cả hai kiểu dùng Vec trong Arena chia sẻ. `new` và các phép đẩy có hiệu ứng `{mem}`. Cấp phát thất bại có thể abort. Các phương thức còn lại có hiệu ứng `∅`. `clear` giữ bộ nhớ cho lần dùng sau.

## SortedMap

`collections::SortedMap<'a, K, V>` cần `K: Ord + Copy` và `V: Copy`. Tạo bằng `collections::SortedMap::new(&ar)`. Mảng chứa các cặp theo thứ tự khoá tăng nghiêm ngặt. Nếu `cmp` trả `Equal`, `insert` giữ khoá đang lưu, thay giá trị và trả `Some(giá trị cũ)`. Khoá mới cho kết quả `None`. Chỉ `new` và `insert` có hiệu ứng `{mem}`, có thể abort khi hết bộ nhớ Arena.

- `lower_bound(&k)` tìm chỉ số đầu tiên có khoá ≥ k, `upper_bound(&k)` tìm chỉ số đầu tiên có khoá > k. Cả hai trả `len()` nếu không tìm thấy. Ví dụ với khoá 2, 4, 8 thì hai cận của 4 là 1 và 2, hai cận của 5 đều là 2.
- Hai cận, `get` và `contains_key` dùng tìm nhị phân O(log n). `get` và `remove` trả `None` nếu thiếu khoá. Chèn và xoá mất O(n) trong trường hợp xấu nhất vì phải dịch phần đuôi mảng.
- `len`, `is_empty`, `first`, `last` và `entry_at(i)` mất O(1). Ba phép đọc cặp trả `None` khi rỗng hoặc ngoài biên. Duyệt từ chỉ số 0 đến trước `len()` mất O(n). `clear` xoá hết và giữ dung lượng.

## Kiểm thử

`cargo test -p gt-driver --features llvm --test lib_collections -- --test-threads=2` đối chiếu VecDeque và BinaryHeap của Rust với MIR và exe LLVM. Mỗi thao tác cập nhật giá trị gộp gồm cả độ dài và dung lượng. Một cờ riêng kiểm dung lượng đúng theo đỉnh từ đầu chuỗi, tối đa max(4, 2 × đỉnh). Bộ sinh kiểm số chương trình gọi từng phương thức.

Ngày 2026-12-19, 32 chương trình đạt trên cả ba nguồn. Mỗi đột biến dưới đây được thử riêng bằng cùng lệnh, đều bị giết ở hạt 1 (exit 101). Hạt này gồm cả thao tác cố định và ngẫu nhiên. Kết quả không tách được đóng góp riêng của phần ngẫu nhiên. Công cụ mut_std.py cố định đường dẫn lib/std/src/.

| Nguồn | Thay đổi | Kết quả LLVM |
|---|---|---|
| tay | position dùng ≤ thay cho < | Giết, ngoài biên |
| tay | front đọc ô logic 1 | Giết, sai giá trị |
| tay | back trừ 2 thay vì 1 | Giết, tràn số |
| tay | Deque.clear giữ n = 1 | Giết, sai giá trị |
| tay | Heap.push đảo so sánh | Giết, sai giá trị |
| tay | peek đọc ô 1 | Giết, sai giá trị |

### Phản biện LIB-COLFIX ngày 2026-12-19

Cả 32 chương trình đều nở từ 4 lên 8 bằng `push_back` rồi từ 8 lên 16 bằng `push_front` khi đầu ở ô 2. Test đọc lại mọi phần tử sau mỗi lần nở. Có 13 chương trình đạt ít nhất 15 phần tử trong Heap. Mỗi chương trình có thêm 20–59 thao tác ngẫu nhiên sau phần cố định, tổng không quá 200 thao tác. Mô hình Rust, MIR và exe LLVM cho cùng kết quả.

Bảy đột biến chạy riêng đều bị giết (exit 101). Đột biến #4 bỏ đặt lại đầu về 0 khi `clear` tương đương nên không chạy. Hàng rỗng không còn ô sống, đầu vẫn hợp lệ và các phép sau đó dùng chỉ số tương đối theo đầu.

| Nguồn | Đột biến LIB-COLFIX | Ca giết và kết quả LLVM |
|---|---|---|
| tay | #1 chép x thay vì ô cũ | Hạt 1, đọc lại sau nở lệch 4→8, sai giá trị |
| tay | #2 chỉ leo hai bậc | Hạt 1, Rev đẩy 1 ở lá thứ tám rồi peek, sai giá trị |
| tay | #3 tăng head không quấn | Hạt 1, hai pop_front từ ô 15 rồi đọc đầu, tràn số |
| tay | #5 chép thiếu ô cuối khi nở | Hạt 1, kiểm dung lượng sau nở 4→8, sai giá trị |
| tay | #6 bỏ qua con phải khi vun | Hạt 1, rút Rev sau khi xen thêm 0, sai giá trị |
| tay | #7 chỉ vun xuống một bậc | Hạt 3, chuỗi Heap ngẫu nhiên, sai giá trị |
| tay | #8 đổi chỗ làm mất giá trị đã lưu | Hạt 1, đẩy và rút Rev, sai giá trị |

### SortedMap ngày 2026-12-19

Chạy `cargo test -p gt-driver --features llvm --test lib_sortedmap -- --test-threads=2`. Tách test để chạy riêng mô hình BTreeMap và thử đột biến mà không phải dựng lại các chương trình Deque và Heap. Cả 32 chương trình qua check, MIR và exe LLVM khớp mô hình Rust. Mỗi chương trình có khoá struct Rev so ngược, các ca biên và 40 thao tác ngẫu nhiên trên khoá u64 từ 1 đến 9. Mỗi bước gộp kết quả và độ dài, cuối chuỗi đọc toàn bộ bằng entry_at và thử thêm chỉ số len.

Công cụ `tools/mut_std.py` chỉ nhắm vào std. Mỗi đột biến dưới đây chạy riêng với lệnh trên và bị giết do exe LLVM khác mô hình (exit 101).

| Nguồn | Đột biến | Kết quả |
|---|---|---|
| tay | lower_bound dùng cận trên | Giết, hạt 1 |
| tay | upper_bound dùng cận dưới | Giết, hạt 1 |
| tay | last đọc chỉ số len | Giết, hạt 1 |
| tay | first đọc chỉ số 1 | Giết, hạt 1 |
| tay | remove xoá tại i + 1 | Giết, hạt 2 |
| tay | clear giữ lại tối đa một cặp | Giết, hạt 1 |

### SortedMap sau phản biện LIB-SMAPFIX ngày 2026-12-19

Cùng lệnh trên, 32 hạt, mỗi hạt có 40 thao tác ngẫu nhiên với khoá 0–63 và xác suất clear 1/36. Mười hạt đầu chèn thêm 32 khoá phân biệt theo thứ tự hoán vị. Test đếm số chương trình đạt ít nhất 30 phần tử và yêu cầu ít nhất 10. Khoá Rev so ngược theo v, bỏ qua tag. Chèn lại cùng v phải giữ tag cũ. Sau mỗi lần xoá đầu, giữa và cuối trong chuỗi cố định, test đọc lại mọi cặp và thử chỉ số len trước khi clear.

| Nguồn | Thay đổi trong collections.gt | Kết quả |
|---|---|---|
| tay | insert đổi `s[i].v ← v` thành `s[i] ← Ent { k: k, v: v }` | Giết, sai tag |
| tay | insert gán lại `s[i].v` cho chính nó | Giết, giá trị cũ |
| tay | insert chèn tại 0 thay cho i | Giết, sai thứ tự |
| tay | bound đổi Less thành false | Giết, sai cận |
| tay | bound đổi Greater thành true | Giết, sai cận |
| tay | bound gán lo bằng mid thay vì mid + 1 | Giết, sai cận |
| tay | bound gán hi bằng lo thay vì mid | Giết, sai cận |
| tay | remove xoá tại i + 1 thay cho i | Giết, sai phần tử |
| tay | value_at thay `e.k.cmp(k).is_eq()` bằng true | Giết, nhận cả khoá thiếu |

Cả 9 lần exe LLVM khác mô hình tại hạt 1 (exit 101). Đây là kết quả trước khi rút gọn value_at.

Phân tích tĩnh với Ord nhất quán, CHƯA KIỂM bằng chạy đột biến hiệu năng. Chọn mid bằng lo hoặc hi − 1 vẫn giữ đúng cận vì mỗi bước loại ít nhất một ô trong khoảng n ô, nhưng có thể cần O(n) bước. Tăng steps từng đơn vị khi khoảng đã rỗng cũng cho cùng kết quả sau n bước. Chia khoảng cho 3 vẫn co theo tỉ lệ cố định nên vẫn là O(log n). Công thức (lo + hi) / 2 chỉ tương đương khi tổng không tràn, nên giữ cách tính qua hiệu.
