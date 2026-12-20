# numfmt

Các hàm nối byte vào `&!Vec<'a, u8>` của người gọi, có hiệu ứng `mem`. Chỉ cấp phát Arena thất bại mới gây abort. Kiểm tra giá trị trả về trước khi dùng kết quả. Khi trả `false`, hàm giữ nguyên bộ đệm.

- `u64_into(out, n, base, upper, spec)` và `i64_into(out, n, base, upper, spec)` nhận cơ số từ 2 đến 36. Cơ số khác trả `false`. Chữ cái viết hoa khi `upper` bật. Số âm dùng dấu trừ và trị tuyệt đối ở mọi cơ số, kể cả giá trị nhỏ nhất của i64. Không thêm tiền tố.
- `f64_fixed_into(out, x, digits, spec)` nhận từ 0 đến 17 chữ số sau dấu chấm. Quá 17 trả `false`. Hàm giữ dấu âm của −0, in `NaN`, `inf`, `-inf` cho các giá trị đặc biệt. NaN luôn bỏ dấu.

`default_spec()` thuần, trả `Spec` căn phải, rộng 0, đệm khoảng trắng, tắt dấu cộng, đệm số 0 và phân nhóm. `width` là độ rộng tối thiểu tính theo byte. `align` nhận `Align::Left`, `Right` hoặc `Center` (byte lẻ ở bên phải). `fill` là byte đệm. `sign_plus` thêm dấu cộng cho số không âm. `group` khác 0 chèn byte đó sau mỗi ba chữ số phần nguyên tính từ phải. `zero_pad` ghi số 0 sau dấu, ưu tiên hơn căn lề và byte đệm. Các số 0 đệm không tham gia phân nhóm.

Riêng NaN và vô cực luôn dùng `fill` theo `align`, kể cả khi bật `zero_pad`. Dấu cộng chỉ áp dụng cho vô cực dương trong các giá trị này. Với số hữu hạn, `Align::Left` và `zero_pad` ở độ rộng 8 cho `00000042` khi in 42, trùng với Rust 1.98.1 (`{:<08}`). Khác biệt nằm ở giá trị đặc biệt. Rust in `00000NaN` với `{:08.2}`, còn numfmt dùng năm khoảng trắng trước `NaN` nếu giữ nguyên các trường mặc định ngoài độ rộng và đệm 0.

Ví dụ với `width = 10`, `group = 44`, bật `sign_plus` và `zero_pad`, số 12345 ở cơ số 10 cho `+00012,345`.

## Độ chính xác

Tách bit IEEE 754, nhân định trị với 10^digits rồi dịch theo số mũ nhị phân bằng số nguyên 1280 bit của std. Kết quả cần tối đa 1081 bit. Khi chia, giữ cờ phần dư của các khối thấp để chỉ làm tròn về chẵn khi đúng nửa. Tách kết quả thành tối đa 37 khối cơ số 10^9 trước khi đặt dấu chấm và căn lề.

## Kiểm thử

`lib_numfmt.rs` chạy 32 chương trình tất định qua check, MIR và exe LLVM. Mỗi chương trình gọi cả bốn hàm. Rust dựng chữ số theo cơ số bằng `char::from_digit`, tự nhóm và căn lề. Với số hữu hạn, mô hình nhân định trị với 5^digits trong u128 rồi chia cho lũy thừa của 2 và làm tròn về chẵn, hoặc nhân đôi trên mảng chữ số thập phân khi cần dịch trái. `format!` kiểm chéo kết quả. So độ dài và toàn bộ byte nối tiếp, kiểm cả giá trị bool khi đầu vào sai. Có 2.048 mẫu f64 ngẫu nhiên (1.536 mẫu có trường số mũ từ 950 đến 1080, 512 mẫu toàn miền bit) ngoài các ca biên, gồm số dưới chuẩn, cực đại hữu hạn, âm không, vô cực, NaN và các điểm hòa.

`tools/mut_std.py` cố định đường dẫn std. Mỗi lần chỉ thay một biểu thức trong numfmt và chạy lại `cargo test -p gt-driver --features llvm --test lib_numfmt -- --test-threads=2`.

| Nguồn | Thay đổi | Kết quả | Exit |
|---|---|---|---|
| tay | Loại cả cơ số 36 | Giết | 101 |
| tay | Hạ mã chữ thường đi 1 | Giết | 101 |
| tay | Nhóm mỗi 4 chữ số | Giết | 101 |
| tay | Luôn làm tròn lên khi hòa | Giết | 101 |
| tay | Loại cả độ chính xác 17 | Giết | 101 |
| tay | Bỏ đệm trái bằng fill | Giết | 101 |

### LIB-FMTFIX

Mỗi dòng chạy riêng trên mã đã sửa ở 7f265c8d. Với mẫu `0x3f4664690c913975` và 11 chữ số lẻ, phép chia cho 2^63 có thương chẵn 68335656 và dư 2^62 + 2048. Chỉ khối thấp nhất trong hai khối 31 bit bị loại có dư khác 0.

| Điểm | Nguồn | Đột biến | Kết quả | Exit |
|---|---|---|---|---|
| 1 | tay | fill mặc định bằng 0 | Giết (MIR 31) | 101 |
| 1 | tay | Căn trái mặc định | Giết (MIR 31) | 101 |
| 1 | tay | Căn giữa mặc định | Giết (MIR 31) | 101 |
| 1 | tay | Bật zero_pad mặc định | Giết (MIR 31) | 101 |
| 2 | tay | Giữ dấu cộng của NaN | Giết (MIR 31) | 101 |
| 3 | tay | Tính số dấu nhóm bằng whole / 3 | Giết (MIR 31) | 101 |
| 4 | tay | Chỉ nhớ dư khối cuối | Giết (MIR 31) | 101 |
| 4 | tay | Bỏ sticky khi xét hòa | Giết (MIR 31) | 101 |
| 5 | tay | Chỉ loại 1 ở biên dưới base | Giết (rem_by_zero) | 101 |
| 5 | tay | Chỉ loại 37 ở biên trên base | Giết (MIR 31) | 101 |
| 6 | tay | Chỉ loại digits bằng 18 | Giết (index_out_of_bounds) | 101 |
| 7 | tay | Nâng ngưỡng ef lên 966 | Giết (MIR 31) | 101 |
| 8 | tay | Giữ dấu âm của NaN | Giết (MIR 31) | 101 |
| mới | tay | Chia đôi dư mỗi bước divide | Giết (MIR 31) | 101 |
| mới | tay | Khởi tạo sticky bằng true | Giết (MIR 31) | 101 |
| mới | tay | Giữ zero_pad cho NaN và vô cực | Giết (MIR 31) | 101 |
