# json

Đọc một giá trị JSON từ lát byte UTF-8 bằng `json::parse(&ar, src)`. Gói phụ thuộc `std`. Giữ Arena và nguồn sống cùng tài liệu. Parser dùng ngăn xếp tường minh, tối đa 512 mảng hoặc object đang mở. Không nhận BOM, surrogate lẻ hoặc phần dư ngoài khoảng trắng JSON.

`ParseError.pos` tính theo byte từ 0. EOF bằng độ dài nguồn. Lỗi cú pháp trỏ byte bất ngờ, số thiếu chữ số trỏ nơi cần chữ số, từ khoá sai trỏ đầu từ, UTF-8 hỏng trỏ byte đầu cụm, escape hỏng trỏ dấu gạch chéo ngược (nếu kết thúc ngay sau dấu này thì trỏ EOF). `TooDeep` trỏ dấu mở thứ 513.

## Truy cập

- `root()` trả 0. `kind(n)` trả `Option<Kind>`. `len(n)` đếm phần tử mảng hoặc cặp object, còn lại trả 0.
- `child(n,i)`, `key_at(n,i)`, `value_at(n,i)` dùng chỉ số từ 0 và đi theo liên kết anh em, thời gian tuyến tính theo i. `object_get(n,key)` lấy lần xuất hiện đầu, so UTF-8 đã giải escape.
- `as_bool(n)`, `as_i64(n)`, `as_f64(n)` trả None khi sai loại hoặc chuyển đổi thất bại. Chỉ số nguyên không có phần lẻ hoặc mũ mới chuyển sang i64. Với `1e999`, `as_f64` cho `Some(+∞)`. Với `-0`, số thực giữ bit dấu.
- `string_into(n,&!out)` nối UTF-8 đã giải, trả false nếu sai loại hoặc chỉ số. `json::write_string_into(&!out,s)` nối chuỗi có ngoặc kép và escape. `json::write_doc_into(&!out,&doc,n)` nối cây con gọn, giữ nguyên cách viết số và escape, bỏ qua chỉ số sai.

Đọc và ghi dùng thời gian tuyến tính theo số byte duyệt. Ngoài bảng nút tiền thứ tự, tài liệu giữ một vùng byte đã giải chung cho mọi chuỗi. Cấp phát Arena có thể abort.

## Kiểm thử

`cargo test -p gt-driver --features llvm --test lib_json -- --test-threads=2` chạy 32 chương trình tất định (hạt 141324), 48 ca văn phạm ban đầu, các biên UTF-8, escape, số, vị trí lỗi và độ sâu 512/513. Mỗi cây có nhánh ngẫu nhiên đệ quy, tối đa sáu tầng. So từng nút theo chỉ số tiền thứ tự, kể cả khoá. Kiểm riêng thứ tự khoá trùng vì serde_json::Value gộp chúng. So cây trước và sau ghi với serde_json, số với bộ đọc Rust. MIR chưa mô phỏng Arena nên dùng exe LLVM qua cổng check.

Trong lần kiểm ban đầu, mỗi đột biến tay chạy lại cùng lệnh trên. Cả sáu bị giết ở chương trình số 0, exit 101 do exe trả khác 1.

| Nguồn | Đột biến | Giá trị exe | Kết quả |
|---|---|---:|---|
| tay | L213 · Hạ giới hạn 512 xuống 511 | 4 | Giết |
| tay | L140 · Tăng cơ số ghép surrogate từ 65536 lên 65537 | 7 | Giết |
| tay | L301 · Nhận false là true | 7 | Giết |
| tay | L144 · Giải `\n` thành byte 11 | 7 | Giết |
| tay | L352 · Ghi xuống dòng thành `\o` | 5 | Giết |
| tay | L375 · Đảo điều kiện giữ byte ngoài chuỗi | 8 | Giết |

### Đột biến LIB-JSONFIX

Mỗi dòng là một lần chạy tay bằng cùng lệnh LLVM ở trên. Cột exe ghi mã trả về của chương trình đầu tiên sai. Với đột biến tương đương, cả 32 chương trình trả 1.

| # | Nguồn | Thay đổi | exe | Exit Cargo | Kết quả |
|---:|---|---|---:|---:|---|
| 1 | tay | Bỏ escape `\/` | 21 | 101 | Giết |
| 2 | tay | Hex 70 → 71 | 21 | 101 | Giết |
| 3 | tay | Hex 65 → 64 | 21 | 101 | Giết |
| 4 | tay | Hex 102 → 103 | 21 | 101 | Giết |
| 5 | tay | Hex 97 → 96 | 21 | 101 | Giết |
| 6 | tay | Điều khiển 32 → 11 | 23 | 101 | Giết |
| 7 | tay | Điều khiển 32 → 31 | 23 | 101 | Giết |
| 8 | tay | Surrogate 56319 → 56320 | 21 | 101 | Giết |
| 9 | tay | Surrogate 55296 → 55295 | 21 | 101 | Giết |
| 10 | tay | UTF-8 194 → 193 | 20 | 101 | Giết |
| 11 | tay | UTF-8 160 → 159 | 20 | 101 | Giết |
| 12 | tay | UTF-8 159 → 160 | 20 | 101 | Giết |
| 13 | tay | UTF-8 144 → 143 | 20 | 101 | Giết |
| 14 | tay | UTF-8 143 → 144 | 20 | 101 | Giết |
| 15 | tay | UTF-8 244 → 245 | 1 | 0 | Sống, tương đương |
| 16 | tay | UTF-8 194 → 195 | 21 | 101 | Giết |
| 17 | tay | UTF-8 160 → 161 | 21 | 101 | Giết |
| 18 | tay | UTF-8 159 → 158 | 21 | 101 | Giết |
| 19 | tay | UTF-8 144 → 145 | 21 | 101 | Giết |
| 20 | tay | UTF-8 143 → 142 | 21 | 101 | Giết |
| 21 | tay | UTF-8 244 → 243 | 21 | 101 | Giết |
| 22 | tay | Chữ số 57 → 58 | 101 | 101 | Giết |
| 23 | tay | nth bỏ bước nhảy thứ hai | 11 | 101 | Giết |
| 24 | tay | link bỏ nối sau container | 11 | 101 | Giết |
| 25 | tay | Hex cao /16 → %16 | 24 | 101 | Giết |
| 26 | tay | u00 → u01 | 24 | 101 | Giết |
| 27 | tay | Bỏ kiểm escaped khi gặp dấu nháy | 8 | 101 | Giết |
| 28 | tay | Hex thấp %16 → /16 | 24 | 101 | Giết |
| 29 | tay | UTF-8 244 → 245 ở cả hai điều kiện | 20 | 101 | Giết |
| 30 | tay | UTF-8 nới cả hai để nhận thêm F5 | 20 | 101 | Giết |

Lượt 15 chỉ đổi điều kiện ngoài thành `c <= 245`. Điều kiện trong chỉ chấp nhận 240, 241–243 hoặc 244, nên 245 vẫn trả độ dài 0 với mọi hậu tố. Lượt 21 thu hẹp biên. Lượt 29 đổi đồng thời cả hai hằng. Lượt 30 giữ 244 và cho phép thêm 245 với byte thứ hai từ 128 đến 143. Cả ba thay đổi hành vi đều bị bắt.
