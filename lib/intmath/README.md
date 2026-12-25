# intmath

Thêm phụ thuộc đường dẫn tới `lib/intmath` trong `rig.toml`. Các hàm thuần, nhận và trả số `u64` trừ khi ghi khác. Miền cấm và kết quả vượt miền đều dùng `None` để người gọi xử lý được cả dữ liệu chưa kiểm tra mà không gặp abort do tiền điều kiện.

- `isqrt(x)` lấy phần nguyên căn bậc hai, hậu điều kiện ≤ 4294967295. Thử 32 bit từ cao xuống thấp nên mọi bình phương thử đều vừa.
- `gcd(x,y)` quy ước gcd(0,0) = 0. `lcm(x,y)` trả `Some(0)` nếu có số 0, `None` khi tràn. Chia cho gcd trước khi kiểm tra giới hạn nhân.
- `div_ceil(x,y)` trả thương làm tròn lên trong `Some`, `None` nếu y = 0. `div_ceil_usize` dùng `usize` cho cả đầu vào và thương.
- `next_multiple_of(x,y)` trả trong `Some` bội nhỏ nhất của y ≥ x, kể cả x. Trả `None` nếu y = 0 hoặc tràn.
- `abs_diff(x,y)` và `abs_diff_i64(x,y)` trả khoảng cách `u64`. Bản có dấu nhận hai `i64`, kể cả MIN và MAX.
- `ilog2(x)` và `ilog10(x)` trả phần nguyên logarit trong `Some`, `None` tại 0. `is_power_of_two(x)` trả `bool`, sai tại 0 và đúng tại 1.

`checked_div_i32`, `checked_div_i64` chia cắt về 0. `checked_rem_i32`,
`checked_rem_i64` trả phần dư cùng dấu số bị chia hoặc bằng 0.
Cả bốn trả `Result<T, DivError>` với T là kiểu đầu vào. Cần phân biệt
`Zero` (mẫu bằng 0) và `Overflow` (MIN và -1, kể cả khi lấy dư),
nên một giá trị None không đủ biểu diễn hai lỗi.
