# csv

Khai báo `csv = { path = "../csv" }` trong mục `[dependencies]` của gói cùng cấp.

`parse(&ar, src, sep)` trong module `csv` mượn cả Arena và nguồn UTF-8. Dùng dấu phân cách ASCII trừ ngoặc kép, CR và LF. Trả `BadSeparator` tại 0 nếu sai. LF và CRLF kết thúc hàng. Gói chọn chỉ chấp nhận CR trong cặp `\r\n` hoặc trong ô có ngoặc kép. CR đơn ngoài ngoặc báo `BadLineEnding` ngay tại byte CR. Các vị trí lỗi tính từ byte 0, UTF-8 sai trỏ đầu cụm, thiếu ngoặc đóng trỏ EOF.

`records` và `fields` đếm hàng và ô. Tệp rỗng có 0 hàng. Dòng trắng có một ô rỗng. Hàng có thể dài khác nhau. Chỉ số tính từ 0. Hàng thiếu có 0 ô. `field_raw` giữ cả ngoặc ngoài. `field_into` nối byte đã giải vào Vec và `field_eq` so với str. Ô thiếu trả None hoặc false.

`write_field_into` và `write_record_into` nối byte, kiểm tra dấu phân cách nhưng không kiểm tra UTF-8. Để đọc lại, dùng UTF-8 và dấu phân cách hợp lệ. Ô chứa dấu phân cách, CR, LF, ngoặc kép hoặc có dấu cách hay tab ở hai đầu được bọc ngoặc. Mỗi ngoặc trong ô được ghi hai lần. Khi ghi từng ô, dùng `write_quoted_field_into(&!v, s)` để luôn bọc ngoặc, kể cả với ô rỗng. Hàm này không thêm dấu phân cách hay xuống dòng. `write_record_into` biết số ô và ghi hàng một ô rỗng thành `""`. Mỗi hàng kết thúc bằng CRLF, nên ghi hàng không ô rồi đọc lại sẽ có một ô rỗng.

Đọc một lượt, lưu khoảng byte và cờ ngoặc cho từng ô cùng chỉ số đầu mỗi hàng. Tra ô thô mất thời gian hằng số. Giải và so sánh duyệt tối đa chiều dài ô.

## Kiểm thử

`cargo test -p gt-driver --features llvm --test lib_csv -- --test-threads=2` chạy 42 chương trình với hạt giống 712934. Mỗi hàm công khai được gọi trong ít nhất 30 chương trình có dữ liệu ngẫu nhiên. Bộ sinh thay đổi số hàng (0–6), số ô (1–5), cách bọc ngoặc và kết thúc hàng. Ca tay kiểm lỗi cú pháp, vị trí byte UTF-8 sai và ô thiếu.

MIR và exe LLVM đều qua check và so byte với Rust. Chỉ exe xuất thêm hai bộ đệm ra stdout vì MIR chưa hỗ trợ `root_out`. Máy trạng thái Rust đọc các byte đó và so từng ô với dữ liệu gốc. Tập trắng của `std::is_ascii_ws` gồm dấu cách, tab, LF, CR. VT và FF ở biên không buộc bọc ngoặc.

### LIB-CSVFIX

22 đột biến bị bắt ở chương trình 0 (Cargo 101), một đột biến tương đương. Các giá trị dưới đây là kết quả của exe LLVM. Chưa đánh giá riêng khả năng bắt đột biến của phần ngẫu nhiên.

| Mã | Nguồn | Đột biến | Kết quả |
|---|---|---|---|
| M1 | tay | CR bỏ kiểm byte sau khác LF | bị giết, main trả 115 |
| M2 | tay | utf8_len hạ 194 xuống 192 | bị giết, main trả 126 |
| M3 | tay | utf8_len nâng 223 lên 224 | bị giết, main trả 128 |
| M4 | tay | utf8_len nâng 239 lên 240 | bị giết, main trả 129 |
| M5 | tay | E0 hạ 160 xuống 128 | bị giết, main trả 128 |
| M6 | tay | ED nâng 159 lên 191 | bị giết, main trả 130 |
| M7 | tay | F0 hạ 144 xuống 128 | bị giết, main trả 129 |
| M8 | tay | F4 nâng 143 lên 191 | bị giết, main trả 131 |
| M9 | tay | utf8_len nâng 244 lên 247 | tương đương, Cargo 0 |
| M10 | tay | Bỏ kiểm byte 3 trong cụm 3 | bị giết, main trả 138 |
| M11 | tay | Bỏ kiểm byte 3 trong cụm 4 | bị giết, main trả 139 |
| M12 | tay | Bỏ kiểm byte 4 | bị giết, main trả 140 |
| M13 | tay | Cụm 2 chỉ yêu cầu còn 1 byte | bị giết, abort 70 |
| M14 | tay | is_cont nâng 191 lên 192 | bị giết, main trả 137 |
| M15 | tay | is_cont hạ 128 xuống 127 | bị giết, main trả 136 |
| M16 | tay | valid_sep yêu cầu nhỏ hơn 127 | bị giết, main trả 3 |
| M17 | tay | BadUtf8 khi step bằng 1 | bị giết, main trả 123 |
| M18 | tay | BadUtf8 tại i + 1 | bị giết, main trả 123 |
| M19 | tay | BadUtf8 tại 0 | bị giết, main trả 123 |
| M20 | tay | field_eq chấp nhận j ≤ độ dài | bị giết, main trả 7 |
| M21 | tay | field_into lấy cả ngoặc đóng | bị giết, main trả 7 |
| M22 | tay | Bỏ trả lỗi BadLineEnding | bị giết, main trả 115 |
| M23 | tay | Bỏ trả lỗi BadUtf8 | bị giết, main trả 123 |

M9 tương đương vì điều kiện bên trong chỉ nhận byte đầu 240, 241–243 hoặc 244. Với 245–247, kiểm độ dài vẫn bảo vệ mọi lần đọc và kết quả vẫn bằng 0.

Trong `needs_quotes`, thay `i + 1 == s.len()` bằng `i + 1 >= s.len()` cũng tương đương. Điều kiện vòng lặp bảo đảm `i < s.len()`, nên `i + 1` không thể vượt độ dài. Không chạy đột biến này.

### Lần kiểm ban đầu

Sáu đột biến đều bị bắt ở chương trình 0, Cargo trả 101, exe trả khác 1.

| Nguồn | Thay đổi | Mã exe | Kết quả |
|---|---|---:|---|
| tay | Cho phép sep 128 | 10 | bị giết |
| tay | Đảo điều kiện ngoặc ở đầu ô | 11 | bị giết |
| tay | Đảo điều kiện bắt đầu hàng | 9 | bị giết |
| tay | Đảo so sánh độ dài trong field_eq | 7 | bị giết |
| tay | Ghi LF thay CR | 2 | bị giết |
| tay | Thay kiểm khoảng trắng bằng kiểm byte 0 | 2 | bị giết |

`python3 lib/csv/tests/compare.py /tmp/gritc-lo7` sinh 600 hàng,
đọc lại trong Grit và so byte lẫn dữ liệu với csv của Python. Bộ sinh
không dùng khoảng trắng biên vì Grit chủ động bọc nháy cho trường hợp đó.
