# mdhtml FILE

UTF-8 LF/CRLF. Mỗi khối HTML kết thúc bằng LF. Dòng rỗng ngắt đoạn,
các dòng văn bản cùng đoạn nối bằng một dấu cách. Tiêu đề có 1–6 dấu
# và một khoảng trắng. Danh sách ul dùng `- `, thụt hai khoảng trắng
cho cấp con ngay sau mục cha hoặc con. Dòng đúng ba backtick mở/đóng
pre/code, thêm LF sau mỗi dòng mã. Thiếu dấu đóng, sai đối số hoặc
không đọc được tệp trả 2, stdout rỗng. Thành công trả 0.

Trong từng dòng ngoài mã, cặp backtick, **, * và [nhãn](đích) tạo
code, strong, em và a href. Ưu tiên **, lấy dấu đóng đầu tiên, không
lồng. Dấu lẻ giữ nguyên. Thoát & < > " kể cả trong URL. Không lọc
giao thức URL, chỉ dùng tài liệu đáng tin khi mở HTML.

Dấu + và * cũng mở ul. Một đến chín chữ số, dấu chấm và khoảng
trắng mở ol đánh số từ 1. Đổi loại danh sách tại cùng cấp bắt đầu
danh sách mới. Dấu mở khối mã có thể kèm nhãn ngôn ngữ ngay sau
ba backtick (chữ số, chữ ASCII, gạch ngang, gạch dưới), tạo thuộc
tính class="language-NHÃN".
