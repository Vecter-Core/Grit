# minisql FILE QUERY

Tệp CSV UTF-8 có tiêu đề duy nhất theo tên, dấu phẩy, nháy kép kiểu
CSV. Các hàng phải cùng chiều rộng. Tên cột là định danh ASCII, tránh
từ khóa. Dùng cho tệp nhỏ, sắp chèn và quét lại từng nhóm có thể tốn
bộ nhớ và thời gian bậc hai.

```
SELECT item [, item ...] [WHERE expr] [GROUP BY col]
       [ORDER BY col [DESC]] [LIMIT n]
item = col | COUNT(*) | SUM(col)
expr = col (= | != | < | <= | > | >=) literal
       | NOT expr | (expr) | expr AND expr | expr OR expr
```

Từ khóa viết hoa. NOT trước AND trước OR, độ sâu phân tích tối đa 128
(kể cả toán tử). So số i64 thập phân hoặc chuỗi trong nháy đơn không
escape theo byte. Kiểm cả hai nhánh logic. LIMIT là u64 không âm.
GROUP BY một cột, lấy nhóm theo thứ tự gặp đầu tiên. Khi tổng hợp,
chỉ cột nhóm được xuất trực tiếp hoặc dùng cho ORDER BY. Không GROUP BY
thì hàm tổng hợp áp dụng toàn bộ kết quả lọc, tổng rỗng bằng 0.
SUM cộng i64 có kiểm tra tràn theo thứ tự dòng trong nhóm được in.
Sắp ổn định, số i64 trước chữ, DESC đảo chiều so sánh.

Ví dụ `minisql sales.csv "SELECT shop,COUNT(*),SUM(price) WHERE price>0 GROUP BY shop ORDER BY shop"`.
CSV ra có tiêu đề, LF, mã 0. Lỗi tệp, cú pháp, cột, số hoặc hình dạng
hàng trả 2, stdout rỗng.

Tên cột khớp `[A-Za-z_][A-Za-z_0-9]*`, không trùng. Khi ghi CSV,
bao nháy kép nếu có dấu phẩy, nháy, CR/LF, khoảng trắng ASCII ở biên
hoặc nếu cả hàng chỉ gồm một ô rỗng. Nháy kép bên trong được nhân đôi.
