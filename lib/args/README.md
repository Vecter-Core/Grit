# args

Đọc dòng lệnh từng từ một. Thư viện không in, không thoát tiến trình; ứng dụng quyết định cờ nào hợp lệ và báo lỗi thế nào.

```text
env ≔ root_env();
arena ≔ Arena::new();
μv ≔ Vec::new(&arena);
args::collect(&env, &!v);
μc ≔ args::cursor(v.as_slice());
⟳ {
  ⌥ c.next_item() {
    None ↦ { ⊠; },
    Some(Err(e)) ↦ …,
    Some(Ok(t)) ↦ ⎇ t.kind == args::Kind::Flag { ⎇ t.text == "--size" { ⌥ c.value() { … } } ⇝ { … } } ⇝ { … },
  }
}
```

- `next_item` trả từ kế tiếp: `Kind::Flag` cho từ bắt đầu bằng `--` (`text` là tên cờ, không kèm `=…`), còn lại là `Kind::Positional` (kể cả `-` và `-x`). Từ `--` đầu tiên bị bỏ qua và mọi từ sau nó là `Positional`. Hết thì `None`.
- `value` lấy giá trị của cờ vừa đọc: phần sau dấu `=` đầu tiên (có thể rỗng), hoặc từ kế tiếp. Hết từ, hoặc từ kế tiếp bắt đầu bằng `--`, là lỗi `Missing`; muốn truyền giá trị như vậy thì dùng `--ten=…`.
- Viết `--ten=x` mà ứng dụng không gọi `value`: lần `next_item` sau trả lỗi `Unexpected`.
- `number(text, index, low, high)` đọc u64 thập phân trong khoảng đóng: `Invalid` (không phải số, tràn) hoặc `Outside`.
- `Error.index` và `Item.index` đếm từ 1, không tính tên chương trình, để in "đối số 2: …".

Xem [test](tests/cli.gt).
