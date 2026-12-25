# tomlq FILE [PATH]

UTF-8 LF/CRLF. Mỗi dòng một phép gán. Bảng [a.b], khóa đơn và tên
thành phần dùng ASCII chữ, số, gạch ngang hoặc gạch dưới. Chú thích #
ngoài chuỗi. Giá trị dùng cú pháp TOML trên một dòng gồm
số nguyên thập phân có thể có dấu và gạch dưới, bool, chuỗi nháy kép và mảng lồng
có thể có phẩy cuối. Không dùng escape surrogate, DEL hay ký tự điều khiển
thô. Giới hạn độ sâu theo lib/json.

Giữ thứ tự và cách viết chuỗi, bỏ dấu cộng, gạch dưới trong số và phẩy cuối, chuẩn hóa thành [a.b] hoặc key = value,
bỏ khoảng trắng trong mảng và chú thích. Mỗi dòng có LF. PATH như
a.b.key[0][1] lấy một giá trị theo chỉ số từ 0, giữ nháy chuỗi.
Thành công 0, không tìm thấy 1, lỗi 2 và không in kết quả dở dang.
Lỗi cú pháp ghi dòng:cột byte từ 1 lên stderr tại đầu câu, đầu giá trị
hoặc vị trí lỗi JSON. UTF-8 hỏng báo 1:1.
