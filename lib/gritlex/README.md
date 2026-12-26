# gritlex

Gói phụ thuộc `std`. Các hàm dưới đây có hiệu ứng `{div}` như bộ quét.
Chúng không cấp phát và không áp dụng quy tắc cấm ký tự riêng của Grit.

- `is_xid_start(c: u32)` và `is_xid_continue(c: u32)` kiểm thuộc tính XID. Dấu gạch dưới chỉ thuộc XID_Continue. Cả hai trả false với mã ngoài miền scalar.
- `unicode_script(c: u32)` trả `Option<usize>` theo UScriptCode của ICU 74, ví dụ Latin 25, Cyrillic 8, Common 0 và Inherited 1. Mã ngoài miền scalar trả None. Khi so hệ chữ của định danh, cần xử lý riêng Common, Inherited và Unknown.
- `is_nfc(s: &str)` và `is_nfkc(s: &str)` kiểm chuỗi đã ở dạng chuẩn tương ứng hay chưa. Ví dụ chữ A toàn chiều rộng đạt NFC nhưng không đạt NFKC. Hai hàm không chuyển đổi chuỗi. `validate` vẫn là đường kiểm riêng của lexer và trả vị trí lỗi.

## Dữ liệu

Giữ cùng phiên bản với `unicode_tables.py` (ICU 74, Python 3.12, unicodedata 15.0.0).
Bảng XID và cặp ghép chính nằm trong `gritlex_data.gt`. Bảng XID đã gộp hệ chữ
của các ký tự tương thích, nên không thể dùng trực tiếp làm Script.
Hai chuỗi bổ sung trong `gritlex.gt` được sinh theo thứ tự mã tăng dần.
Khi cập nhật Unicode, sinh lại cả hai bằng đoạn sau, thay chuỗi trong
`script_flags` rồi `changes_pair` theo thứ tự hai dòng đầu ra.

```python
import ctypes
import unicodedata as u

prop = ctypes.CDLL("libicuuc.so.74").u_getIntPropertyValue_74
rows, starters, marks = [], [], []
previous = None
for i in range(0x110000):
    c = chr(i)
    value = prop(i, 0x100A) + 256 * (u.normalize("NFKC", c) != c)
    if value != previous:
        rows.append(f"{i:07}{value:03}")
        previous = value
    if u.normalize("NFC", c) != c:
        continue
    if u.combining(c):
        marks.append(c)
    elif u.normalize("NFD", c) != c and not 0xAC00 <= i <= 0xD7A3:
        starters.append(c)
print("".join(rows))
pairs = []
for a in starters:
    for b in marks:
        n = u.normalize("NFC", a+b)
        if n == a+b or (len(n) == 1 and u.decomposition(n) == f"{ord(a):04X} {ord(b):04X}"):
            continue
        pairs.append(f"{ord(a)*0x110000+ord(b):013}")
print("".join(pairs))
```

`changes_pair` bổ sung những trường hợp phải phân rã ký tự đầu trước khi
ghép lại, như ê theo sau bởi U+0323. Các cặp Hangul do `combines` tính trực tiếp.
