# collections

Thêm hai đường dẫn phù hợp với vị trí dự án vào `[dependencies]` của rig.toml. Ví dụ từ một gói cùng thư mục với collections và std

```toml
collections = { path = "../collections" }
std = { path = "../std" }
```

## Deque

`collections::Deque<'a, T>` cần `T: Copy`. Chỉ số 0 là đầu hàng. `front`, `back`, `pop_front`, `pop_back` trả `None` khi rỗng. Ngoài biên, `get` trả `None`, `set` trả `false` và giữ nguyên dữ liệu.

`new(&ar)` chưa cấp ô. Khi đầy, `push_front` và `push_back` tăng dung lượng từ 0 lên 4 rồi gấp đôi. Ví dụ khi đầu ở ô 3 của vòng 4 ô, thứ tự đọc là 3, 0, 1, 2. Sau khi nối bản sao, cùng dữ liệu nằm ở 3, 4, 5, 6. Phép đẩy mất O(1) khấu hao. Các phép còn lại mất O(1), kể cả `len`, `is_empty`, `capacity` và `clear`. Dung lượng tính bằng ô dùng được, không tính khối cũ mà Arena giữ lại.

## Heap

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

## Kiểm thử

`cargo test -p gt-driver --features llvm --test lib_collections -- --test-threads=2` đối chiếu VecDeque và BinaryHeap của Rust với MIR và exe LLVM. Mỗi thao tác cập nhật giá trị gộp gồm cả độ dài và dung lượng. Một cờ riêng kiểm dung lượng đúng theo đỉnh từ đầu chuỗi, tối đa max(4, 2 × đỉnh). Bộ sinh kiểm số chương trình gọi từng phương thức.

Ngày 2026-12-19, 32 chương trình đạt trên cả ba nguồn. Mỗi đột biến dưới đây được thử riêng bằng cùng lệnh, đều bị giết ở hạt 1 (exit 101). Công cụ mut_std.py cố định đường dẫn lib/std/src/.

| Nguồn | Thay đổi | Kết quả LLVM |
|---|---|---|
| tay | position dùng ≤ thay cho < | Giết, ngoài biên |
| tay | front đọc ô logic 1 | Giết, sai giá trị |
| tay | back trừ 2 thay vì 1 | Giết, tràn số |
| tay | Deque.clear giữ n = 1 | Giết, sai giá trị |
| tay | Heap.push đảo so sánh | Giết, sai giá trị |
| tay | peek đọc ô 1 | Giết, sai giá trị |
