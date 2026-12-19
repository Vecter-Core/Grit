# strutil

Khai báo phụ thuộc đường dẫn tới gói này trong rig.toml. Gói dùng std cho `extend_from_slice`.

Các hàm ghi nối tiếp vào `&!Vec<'a, u8>` để tái dùng bộ đệm và chép trực tiếp byte UTF-8. Chúng có hiệu ứng `{mem}`, chỉ abort khi cấp phát thất bại. Các hàm đọc thuần, không abort.

- `ascii_lower_into`, `ascii_upper_into` và `eq_ignore_ascii_case` chỉ đổi chữ ASCII.
- `contains`, `count` và `replace_into` tìm từ trái sang phải, không chồng lấn. Mẫu rỗng khớp tại mọi ranh giới ký tự, kể cả cuối chuỗi.
- `split_into` nối các lát mượn từ chuỗi vào `&!Vec<'a, &'b str>`, giữ phần rỗng. Với dấu tách rỗng, kết quả gồm một phần rỗng đầu, từng ký tự và một phần rỗng cuối. `join_into` đặt dấu phân cách giữa các phần.
- `repeat_into` nối n bản sao. `pad_left_into` và `pad_right_into` đệm đến độ rộng tối thiểu theo số mã điểm, dùng dấu cách (32) nếu fill ≥ 128.
- `char_count` đếm mã điểm. `decode_at` nhận vị trí byte, trả `Some((mã điểm u32, số byte usize))` tại byte đầu, còn lại trả `None`. Chưa có `char_at` do LB-2.

## Kiểm thử

`lib_strutil` so với API Rust trên 32 ca ngẫu nhiên hạt giống 987654321 và 6 ca biên. Mỗi ca có một chương trình thuần (MIR và LLVM) và một chương trình Arena (LLVM vì MIR chưa mô phỏng Arena).

| Nguồn | Đột biến | Kết quả (ca đầu tiên sai so với Rust) |
|---|---|---|
| tay | Bỏ A khi đổi thường | Giết #0 |
| tay | Bỏ a khi đổi hoa | Giết #0 |
| tay | count tiến một byte sau khớp | Giết #0 |
| tay | split_into tiến một byte sau khớp | Giết #0 |
| tay | decode_at nhân 63 thay 64 | Giết #1 |
| tay | Đệm bằng 33 thay 32 khi fill ngoài ASCII | Giết #3 |
