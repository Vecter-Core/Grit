# huff

`huff c vào ra` nén, `huff d vào ra` giải nén. Thành công trả 0, lỗi trả 2. Kiểm tra xong mới ghi. Không in stdout.

- 4 byte u32 little-endian là kích thước gốc (0..16 MiB).
- 256 byte độ dài mã theo thứ tự ký hiệu 0..255. 0 nghĩa là vắng. Tệp rỗng có bảng toàn 0. Một ký hiệu dùng mã 0 dài 1 bit. Các bảng khác phải tạo cây đầy đủ, độ dài tối đa 40.
- Ghép hai nút nhẹ nhất, hòa chọn số nút nhỏ nhất. Lá đánh số theo byte, nút trong từ 256 tăng theo thứ tự tạo. Gán mã chính tắc theo (độ dài, byte), bắt đầu từ 0, tăng một rồi dịch trái theo chênh lệch độ dài.
- Ghi bit cao trước, đệm 0 đến biên byte sau ký hiệu cuối, cấm byte thừa.
- 4 byte cuối là Adler-32 little-endian của toàn bộ phần trước. Tổng kiểm có thể va chạm.
