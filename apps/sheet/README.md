# sheet

`sheet tệp` đọc mỗi dòng ASCII dạng `A1 = B2 * (3 + C1)`. Bỏ dòng trắng. Tên A1..Z99, không lặp. In `ô = giá trị` theo cột rồi số hàng. Sai khai báo hoặc I/O trả 2.

Số nguyên i64, dấu âm, ngoặc, nhân chia (cắt về 0), cộng trừ, rồi so sánh < > = trả 0/1. IF(đk,a,b) chỉ tính a khi đk khác 0, ngược lại tính b. SUM, MIN, MAX nhận hình chữ nhật như SUM(A1:B9), duyệt cột rồi hàng. Giới hạn 128 mức cây biểu thức mỗi ô.

Lỗi đầu tiên theo thứ tự tính lan sang ô dùng nó. #DIV0, #EMPTY, #OVERFLOW và #CYCLE là giá trị ô, exit 0. Công thức ngoài cú pháp có thể cho #SYNTAX. Duyệt sâu bằng ngăn xếp, tính theo thứ tự tô-pô khi quay lui. Gặp ô đang trên ngăn xếp thì phát hiện chu trình.
