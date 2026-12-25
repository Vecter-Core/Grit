# toml

`toml::parse(&ar, s)` nhận chuỗi UTF-8 và trả `Result<Doc, Error>`.
Giữ nguồn và Arena sống trong khi dùng tài liệu. `Error.row` và
`Error.col` đếm dòng và cột byte từ 1. Lỗi tên hoặc xung đột trỏ đầu
câu, lỗi giá trị trỏ token hoặc cuối dòng.

Bảng được lưu theo đường dẫn đầy đủ trong `doc.entries.as_slice()`.
Mỗi Entry chứa `section`, `key` và `value`. Tiêu đề bảng có khóa rỗng
và None. Bảng gốc có tên rỗng. `get_table(&doc,"a")` tìm cả bảng cha
ngầm của `[a.b]`. Mỗi phép gán trỏ đến một cây json::Doc trong Arena.
`get(&doc,"a.b.x[0]")` trả Some(v) hoặc None khi thiếu khóa hay chỉ số.
Dùng `v.tree.kind(v.node)`, `child`, `as_bool`, `string_into`, `as_i64`
hoặc `as_f64` của lib/json. Số giữ token thập phân, chuyển đổi vượt
miền máy có thể trả None. Tra cứu tuyến tính theo số mục và kiểm tra
xung đột từng cặp khi đọc.

`write_into(&!out,&doc)` ghi theo thứ tự nguồn với LF. `write_value_into`
ghi riêng một giá trị. Bỏ chú thích, dấu cộng đầu số, gạch dưới trong số
và phẩy cuối. `read(&ar,s,false)` giữ chế độ chỉ số nguyên của tomlq.

## Phạm vi so với tomllib

Mỗi dòng LF hoặc CRLF có tối đa một tiêu đề hay phép gán. Tên trần
ASCII dùng chữ, số, gạch dưới, gạch ngang. Tiêu đề cho phép nhiều
thành phần nối bằng dấu chấm liền. Hỗ trợ chú thích #, bool, số nguyên
và thực thập phân kể cả số mũ, chuỗi nháy kép với escape JSON hợp lệ
trong TOML và mảng lồng một dòng tối đa 512 tầng theo lib/json.

Trả lỗi cho tên có nháy, khóa gán có chấm, khoảng trắng quanh dấu chấm,
bảng nội tuyến, mảng bảng, ngày giờ, cơ số khác, inf/nan, chuỗi nháy
đơn, chuỗi hoặc mảng nhiều dòng, tab thô trong chuỗi và escape U tám
chữ số. Không chấp nhận cặp surrogate hoặc escape dấu /.

Từ gốc kho, chạy `python3 lib/toml/tests/compare.py /tmp/gritc-lo7`
với Python 3.11 trở lên để kiểm 600 tài liệu kèm tra cứu, 18 ca sai và 14 giới hạn đã ghi.
