# gvm

Chạy `gvm file.asm` hoặc `gvm file.asm --raw` để bỏ qua tối ưu.

Mỗi dòng chứa một lệnh hoặc một nhãn ASCII dạng `[A-Za-z_][A-Za-z_0-9]*:`.
Dùng dấu cách hoặc tab để tách toán hạng. Từ `#` đến cuối dòng là chú thích.

```
push 6
call square
print
jmp end
square:
dup
mul
ret
end:
```

Ví dụ in 36. `push n` nhận i64 thập phân với dấu trừ tùy chọn. `pop` bỏ đỉnh,
`dup` sao đỉnh, `print` lấy đỉnh ra và in một dòng. `add sub mul div` lấy
toán hạng phải trước rồi lấy toán hạng trái. Chia cắt về 0. Tràn và chia
cho 0 đều báo lỗi. `jmp L` nhảy đến L, `jz L` lấy đỉnh ra và nhảy nếu bằng 0.
`call L` lưu địa chỉ tiếp theo trên ngăn xếp riêng, `ret` lấy địa chỉ đó ra.

Đến cuối mã thì thoát 0. Lỗi dùng CLI hoặc mở tệp thoát 2. Lỗi hợp ngữ,
thiếu phần tử hoặc vượt 10.000 lệnh gốc in `line N: lý_do` lên stdout và
thoát 1. Kiểm cả nhãn trong mã chết trước khi chạy. Bộ tối ưu duyệt từ
lệnh đầu, giữ cả đường trở về sau call, bỏ lệnh không tới được, gộp
`push n; pop` thành một bước máy tính phí hai lệnh nếu không có nhánh
vào pop. Địa chỉ nhảy được tính lại sau khi nén.

Từ gốc kho sau khi dựng gritc và runtime, chạy `python3 apps/check_app.py gvm`
cho các ca cố định và `python3 apps/gvm/compare.py` cho 2.000 chương trình
(hạt 20261226). Cả hai so mã thoát và stdout với Python ở dev và release-o2.
