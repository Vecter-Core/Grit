# numfmt

Các hàm nối byte vào `&!Vec<'a, u8>` của người gọi, có hiệu ứng `mem`. Chỉ cấp phát Arena thất bại mới gây abort. Kiểm tra giá trị trả về trước khi dùng kết quả. Khi trả `false`, hàm giữ nguyên bộ đệm.

- `u64_into(out, n, base, upper, spec)` và `i64_into(out, n, base, upper, spec)` nhận cơ số từ 2 đến 36. Cơ số khác trả `false`. Chữ cái viết hoa khi `upper` bật. Số âm dùng dấu trừ và trị tuyệt đối ở mọi cơ số, kể cả giá trị nhỏ nhất của i64. Không thêm tiền tố.
- `f64_fixed_into(out, x, digits, spec)` nhận từ 0 đến 17 chữ số sau dấu chấm. Quá 17 trả `false`. Hàm giữ dấu âm của −0, in `NaN`, `inf`, `-inf` cho các giá trị đặc biệt. NaN luôn bỏ dấu.

`default_spec()` thuần, trả `Spec` căn phải, rộng 0, đệm khoảng trắng, tắt dấu cộng, đệm số 0 và phân nhóm. `width` là độ rộng tối thiểu tính theo byte. `align` nhận `Align::Left`, `Right` hoặc `Center` (byte lẻ ở bên phải). `fill` là byte đệm. `sign_plus` thêm dấu cộng cho số không âm. `group` khác 0 chèn byte đó sau mỗi ba chữ số phần nguyên tính từ phải. `zero_pad` ghi số 0 sau dấu, ưu tiên hơn căn lề và byte đệm. Các số 0 đệm không tham gia phân nhóm.

Ví dụ với `width = 10`, `group = 44`, bật `sign_plus` và `zero_pad`, số 12345 ở cơ số 10 cho `+00012,345`.

## Độ chính xác

Tách bit IEEE 754, nhân định trị với 10^digits rồi dịch theo số mũ nhị phân bằng số nguyên 1280 bit của std. Kết quả cần tối đa 1081 bit. Khi chia, giữ cờ phần dư của các khối thấp để chỉ làm tròn về chẵn khi đúng nửa. Tách kết quả thành tối đa 37 khối cơ số 10^9 trước khi đặt dấu chấm và căn lề.

## Kiểm thử

`lib_numfmt.rs` chạy 32 chương trình tất định qua check, MIR và exe LLVM. Mỗi chương trình gọi cả bốn hàm. Rust dựng chữ số theo cơ số bằng `char::from_digit`, tự nhóm, dùng `format!` để căn lề và định dạng thập phân. So độ dài và toàn bộ byte nối tiếp, kiểm cả giá trị bool khi đầu vào sai. Có 2.048 mẫu bit f64 ngẫu nhiên ngoài các ca biên, gồm số dưới chuẩn, cực đại hữu hạn, âm không, vô cực, NaN và các điểm hòa.

`tools/mut_std.py` cố định đường dẫn std. Mỗi lần chỉ thay một biểu thức trong numfmt và chạy lại `cargo test -p gt-driver --features llvm --test lib_numfmt -- --test-threads=2`.

| Nguồn | Thay đổi | Kết quả | Exit |
|---|---|---|---|
| tay | Loại cả cơ số 36 | Giết | 101 |
| tay | Hạ mã chữ thường đi 1 | Giết | 101 |
| tay | Nhóm mỗi 4 chữ số | Giết | 101 |
| tay | Luôn làm tròn lên khi hòa | Giết | 101 |
| tay | Loại cả độ chính xác 17 | Giết | 101 |
| tay | Bỏ đệm trái bằng fill | Giết | 101 |
