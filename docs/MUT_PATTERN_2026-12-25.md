# Đột biến phần khớp mẫu và `⟳ x in` mảng (2026-12-25)

Phạm vi: các dòng do ADR-P2-15..18, ADR-C23 và bản sửa E0401 thêm vào (`gt-mir` khớp mẫu và biểu thức, `gt-types` kiểm mẫu và giá trị hằng, `gt-resolve`).
Công cụ: `tools/mut.py`, 100% tự động, chỉ lọc theo dòng. Sổ: `MUT_PATTERN_2026-12-25.jsonl`.

169 đột biến: 7 không hợp lệ (không biên dịch), 150 bị giết, 12 còn sống. Lượt đầu (bộ test sẵn có) còn 38 sống; test thêm giết 26.
Đáng chú ý: trước đó không test nào kiểm GIÁ TRỊ mà or-pattern có bind lấy ra khi hai vế bind ở chỗ khác nhau.

Còn sống, đều không đổi hành vi quan sát được:

- `matching.rs:89,119,122`: móc bơm lỗi chỉ dùng trong test.
- `expr.rs:2512`: cờ khả biến của một biến tạm chỉ được đọc.
- `pat.rs:305`: toán tử nằm trong chuỗi thông báo.
- `collect.rs:864`: `0` và `-0` là cùng một giá trị mẫu.
- `collect.rs:868,880,901,902`: chỉ khác trên chương trình đã đỏ vì lỗi kiểu.
- `collect.rs:921`: giá trị bọc âm của literal `u128` bị kiểm phạm vi ở chính nút đó; kiểu `i128` đã bác literal quá lớn.
- `collect.rs:954`: không kiểu nguyên nào rộng 127 bit.
