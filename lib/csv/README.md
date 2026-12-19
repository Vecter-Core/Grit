# csv

Khai báo `csv = { path = "../csv" }` trong mục `[dependencies]` của gói cùng cấp.

`parse(&ar, src, sep)` trong module `csv` mượn cả Arena và nguồn UTF-8. Dùng dấu phân cách ASCII trừ ngoặc kép, CR và LF. Trả `BadSeparator` tại 0 nếu sai. LF và CRLF kết thúc hàng. CR đơn ngoài ngoặc báo `BadLineEnding`. Các vị trí lỗi tính từ byte 0, UTF-8 sai trỏ đầu cụm, thiếu ngoặc đóng trỏ EOF.

`records` và `fields` đếm hàng và ô. Tệp rỗng có 0 hàng. Dòng trắng có một ô rỗng. Hàng có thể dài khác nhau. Chỉ số tính từ 0. Hàng thiếu có 0 ô. `field_raw` giữ cả ngoặc ngoài. `field_into` nối byte đã giải vào Vec và `field_eq` so với str. Ô thiếu trả None hoặc false.

`write_field_into` và `write_record_into` nối byte, không kiểm tra UTF-8 hoặc dấu phân cách. Để đọc lại, dùng UTF-8 và dấu phân cách hợp lệ. Ô chứa dấu phân cách, CR, LF, ngoặc kép hoặc có dấu cách hay tab ở hai đầu được bọc ngoặc. Mỗi ngoặc trong ô được ghi hai lần. Mỗi hàng kết thúc bằng CRLF, nên ghi hàng không ô rồi đọc lại sẽ có một ô rỗng.

Đọc một lượt, lưu khoảng byte và cờ ngoặc cho từng ô cùng chỉ số đầu mỗi hàng. Tra ô thô mất thời gian hằng số. Giải và so sánh duyệt tối đa chiều dài ô.

## Kiểm thử

`cargo test -p gt-driver --features llvm --test lib_csv -- --test-threads=2` chạy 32 chương trình với hạt giống 712934. Mô hình Rust tạo đầu vào, kiểm từng ô và so toàn bộ byte đầu ra với dòng mà bộ đọc Rust đã giải ngược. Mỗi chương trình qua check, LLVM và MIR.

Sáu đột biến đều bị bắt ở chương trình 0, Cargo trả 101, exe trả khác 1.

| Nguồn | Thay đổi | Mã exe | Kết quả |
|---|---|---:|---|
| tay | Cho phép sep 128 | 10 | bị giết |
| tay | Đảo điều kiện ngoặc ở đầu ô | 11 | bị giết |
| tay | Đảo điều kiện bắt đầu hàng | 9 | bị giết |
| tay | Đảo so sánh độ dài trong field_eq | 7 | bị giết |
| tay | Ghi LF thay CR | 2 | bị giết |
| tay | Thay kiểm khoảng trắng bằng kiểm byte 0 | 2 | bị giết |
