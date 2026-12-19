# json

Đọc một giá trị JSON từ lát byte UTF-8 bằng `json::parse(&ar, src)`. Gói phụ thuộc `std`. Giữ Arena và nguồn sống cùng tài liệu. Parser dùng ngăn xếp tường minh, tối đa 512 mảng hoặc object đang mở. Không nhận BOM, surrogate lẻ hoặc phần dư ngoài khoảng trắng JSON.

`ParseError.pos` tính theo byte từ 0. EOF bằng độ dài nguồn. Lỗi cú pháp trỏ byte bất ngờ, số thiếu chữ số trỏ nơi cần chữ số, từ khoá sai trỏ đầu từ, UTF-8 hỏng trỏ byte đầu cụm, escape hỏng trỏ dấu gạch chéo ngược (nếu kết thúc ngay sau dấu này thì trỏ EOF). `TooDeep` trỏ dấu mở thứ 513.

## Truy cập

- `root()` trả 0. `kind(n)` trả `Option<Kind>`. `len(n)` đếm phần tử mảng hoặc cặp object, còn lại trả 0.
- `child(n,i)`, `key_at(n,i)`, `value_at(n,i)` dùng chỉ số từ 0 và đi theo liên kết anh em, thời gian tuyến tính theo i. `object_get(n,key)` lấy lần xuất hiện đầu, so UTF-8 đã giải escape.
- `as_bool(n)`, `as_i64(n)`, `as_f64(n)` trả None khi sai loại hoặc chuyển đổi thất bại. Chỉ số nguyên không có phần lẻ hoặc mũ mới chuyển sang i64.
- `string_into(n,&!out)` nối UTF-8 đã giải, trả false nếu sai loại hoặc chỉ số. `json::write_string_into(&!out,s)` nối chuỗi có ngoặc kép và escape. `json::write_doc_into(&!out,&doc,n)` nối cây con gọn, giữ nguyên cách viết số và escape, bỏ qua chỉ số sai.

Đọc và ghi dùng thời gian tuyến tính theo số byte duyệt. Ngoài bảng nút tiền thứ tự, tài liệu giữ một vùng byte đã giải chung cho mọi chuỗi. Cấp phát Arena có thể abort.

## Kiểm thử

`cargo test -p gt-driver --features llvm --test lib_json -- --test-threads=2` chạy 32 chương trình tất định (hạt 141324), 48 ca văn phạm, UTF-8 hỏng, khoá trùng và hai biên độ sâu. So cây trước và sau ghi với serde_json, số với bộ đọc Rust. MIR chưa mô phỏng Arena nên dùng exe LLVM qua cổng check.

Mỗi đột biến tay chạy lại cùng lệnh trên. Cả sáu bị giết ở chương trình số 0, exit 101 do exe trả khác 1.

| Nguồn | Đột biến | Giá trị exe | Kết quả |
|---|---|---:|---|
| tay | Hạ giới hạn 512 xuống 511 | 4 | Giết |
| tay | Tăng cơ số ghép surrogate từ 65536 lên 65537 | 7 | Giết |
| tay | Nhận false là true | 7 | Giết |
| tay | Giải `\n` thành byte 11 | 7 | Giết |
| tay | Ghi xuống dòng thành `\o` | 5 | Giết |
| tay | Đảo điều kiện giữ byte ngoài chuỗi | 8 | Giết |
