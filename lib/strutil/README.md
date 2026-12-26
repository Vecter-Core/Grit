# strutil

Khai báo phụ thuộc đường dẫn tới gói này trong rig.toml. Gói dùng std cho `extend_from_slice`.

Các hàm ghi nối tiếp vào `&!Vec<'a, u8>` để tái dùng bộ đệm và chép trực tiếp byte UTF-8. Chúng có hiệu ứng `{mem}`, chỉ abort khi cấp phát thất bại. Các hàm đọc thuần, không abort.

- `ascii_lower_into`, `ascii_upper_into` và `eq_ignore_ascii_case` chỉ đổi chữ ASCII.
- `contains`, `count` và `replace_into` tìm từ trái sang phải, không chồng lấn. Mẫu rỗng khớp tại mọi ranh giới ký tự, kể cả cuối chuỗi.
- `split_into` nối các lát mượn từ chuỗi vào `&!Vec<'a, &'b str>`, giữ phần rỗng. Với dấu tách rỗng, kết quả gồm một phần rỗng đầu, từng ký tự và một phần rỗng cuối. `join_into` đặt dấu phân cách giữa các phần.
- `split_ascii_whitespace_into(&!out, s)` nối các lát mượn từ `s` vào `&!Vec<'a, &'b str>`, bỏ phần rỗng. Chỉ tab (9), LF (10), FF (12), CR (13) và dấu cách (32) tách từ. VT (11) và khoảng trắng ngoài ASCII nằm trong từ.
- `repeat_into` nối n bản sao. `pad_left_into` và `pad_right_into` đệm đến độ rộng tối thiểu theo số mã điểm, dùng dấu cách (32) nếu fill ≥ 128.
- `from_utf8(&ar, b)` sao chép byte UTF-8 hợp lệ và giữ cả Text trong arena, trả `Option<&str>` mượn arena. Byte sai trả `None`. Hàm có hiệu ứng `{mem}`.
- `char_count` đếm mã điểm. `decode_at` nhận vị trí byte, trả `Some((mã điểm u32, số byte usize))` tại byte đầu, còn lại trả `None`. Chưa có `char_at` do LB-2.

## Kiểm thử

`strutil_words_oracle` đối chiếu từng lát với `str::split_ascii_whitespace` của Rust trên 2.048 chuỗi ngẫu nhiên (hạt giống 987654321) và 4 ca biên. Mỗi lần gọi nối sau dấu mốc để kiểm cả việc giữ dữ liệu cũ.

`lib_strutil` so với API Rust trên 32 ca ngẫu nhiên hạt giống 987654321 và 11 ca biên. Mỗi ca có một chương trình thuần (MIR và LLVM) và một chương trình Arena (LLVM vì MIR chưa mô phỏng Arena).

Sáu đột biến ban đầu dùng số ca của LIB-TEXT trước khi bổ sung biên.

| Nguồn | Đột biến | Kết quả (ca đầu tiên sai so với Rust) |
|---|---|---|
| tay | Bỏ A khi đổi thường | Giết #0 |
| tay | Bỏ a khi đổi hoa | Giết #0 |
| tay | count tiến một byte sau khớp | Giết #0 |
| tay | split_into tiến một byte sau khớp | Giết #0 |
| tay | decode_at nhân 63 thay 64 | Giết #1 |
| tay | Đệm bằng 33 thay 32 khi fill ngoài ASCII | Giết #3 |

### Phản biện LIB-TEXTFIX

Ca #0 kiểm từng byte của U+007F, U+0080, U+07FF, U+0800, U+FFFF, U+10000 và U+10FFFF, kể cả byte nối 0x80 và 0xBF. Mỗi chương trình Arena gọi `repeat_into` với chuỗi rỗng và số lần lặp là một tỷ. Bộ chạy exe đặt timeout 60 giây để bắt trường hợp thiếu đường tắt. Mỗi ca kiểm ghép 0 và 1 phần. Khi ghép nhiều phần, #1 dùng dấu tách rỗng và #5 dùng “界”. Các ca #7–10 so sánh chuỗi cùng độ dài khác byte cuối, gồm cả hai cặp ký hiệu lệch 32.

Mỗi dòng dưới đây là một lần chạy riêng với LLVM, Cargo trả 101. Ca sai cho kết quả khác Rust, riêng dòng cuối vượt thời gian.

| Nguồn | Hàm | Thay đổi | Kết quả |
|---|---|---|---|
| tay | decode_at | `x % 32u8 → x % 16u8` | Giết #0 |
| tay | decode_at | `x % 32u8 → x % 8u8` | Giết #0 |
| tay | decode_at | `x % 16u8 → x % 8u8` | Giết #0 |
| tay | decode_at | `x % 16u8 → x % 4u8` | Giết #0 |
| tay | decode_at | `x % 8u8 → x % 4u8` | Giết #0 |
| tay | decode_at | `x % 8u8 → 0u8` | Giết #0 |
| tay | decode_at | `Cả biểu thức chọn mặt nạ → x % 8u8` | Giết #0 |
| tay | decode_at | `n == 2usize → n == 3usize` | Giết #0 |
| tay | lead_ | `x < 128u8 → x <= 128u8` | Giết #0 |
| tay | lead_ | `x < 128u8 → x < 130u8` | Giết #0 |
| tay | lead_ | `x < 128u8 → x < 127u8` | Giết #0 |
| tay | decode_at | `x < 128u8 → x <= 128u8` | Giết #0 |
| tay | decode_at | `x < 128u8 → x < 130u8` | Giết #0 |
| tay | decode_at | `x < 128u8 → x < 127u8` | Giết #0 |
| tay | lead_ | `>= 192u8 → >= 195u8` | Giết #0 |
| tay | lead_ | `>= 192u8 → >= 191u8` | Giết #0 |
| tay | decode_at | `< 192u8 → < 195u8` | Giết #0 |
| tay | decode_at | `< 192u8 → < 191u8` | Giết #0 |
| tay | decode_at | `< 224u8 → <= 224u8` | Giết #0 |
| tay | decode_at | `< 224u8 → < 226u8` | Giết #0 |
| tay | decode_at | `< 240u8 → < 239u8` | Giết #0 |
| tay | decode_at | `< 240u8 → <= 226u8` | Giết #0 |
| tay | eq_ignore_ascii_case | `i < limit_ → i + 1usize < limit_` | Giết #7 |
| tay | repeat_into | `Bỏ nhánh trả về khi s.len() == 0usize` | Giết #0 (Limit) |
