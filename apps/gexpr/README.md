# GEXPR

`gexpr file.gt` đọc một biểu thức edition 2, in cây có ngoặc đầy đủ, giữ cách viết
toán tử trong đầu vào. Lỗi cú pháp hoặc tệp trả mã 2. Ví dụ `a+b*c` cho `(a + (b * c))`.

Phạm vi là bảng ưu tiên trong grammar.ebnf, gồm toán tử tiền tố, hai ngôi, ép kiểu
tên đơn, range, nhóm, gọi hàm, trường, chỉ số và hậu tố `?`. Không kiểm kiểu hay
ngữ cảnh hợp đồng. Các dạng ngoài bảng như khối điều khiển, lượng từ, kiểu
phức hợp và literal cấu trúc, mảng, tuple chưa được hỗ trợ.

Hai ngăn xếp rút gọn toán tử thành nút, các cạnh là chỉ số vào Vec trong Arena.
In bằng ngăn xếp riêng. Python dùng đệ quy theo từng mức ưu tiên trên tập con sinh
bởi cases.py. Từ gốc kho chạy

```sh
python3 apps/check_app.py gexpr --gritc /tmp/gritc-lo7
python3 apps/gexpr/cases.py /tmp/gexpr
```
