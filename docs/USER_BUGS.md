# USER_BUGS — lỗi gặp khi DÙNG Grit thật (GÓI 5 S4)

Ghi mục mới ở CUỐI tệp theo mẫu. `python tools/triage_user_bugs.py` đếm mục theo loại.

## Hai loại và cách xử lý
* **CHẤP NHẬN SAI (nghiêm trọng)** — `gritc` chấp nhận (xanh/vàng) hoặc chạy sai một chương trình mà theo tài liệu/spec phải bị từ chối hoặc phải cho kết quả khác. Đây là **false negative**, loại nghiêm trọng nhất. Người xử lý: (1) thêm chương trình tối thiểu vào corpus VĨNH VIỄN (`tests/fail/` hoặc `tests/pass/` kèm kỳ vọng), (2) viết test ĐỎ trước, (3) sửa ở commit riêng, (4) ghi FB-C vào `docs/FIELD_BUGS.md`. Không đóng mục khi chưa làm đủ bốn bước.
* **TỪ CHỐI OAN** — `gritc` từ chối (đỏ `E…`) chương trình đúng. Đây là fail-closed (an toàn nhưng phiền): xếp theo mức phiền (chặn việc / có cách né / hiếm), KHÔNG chặn tiến độ; nếu có cách né thì ghi vào `docs/SEED_LIMITATIONS.md`.

## Mẫu mục (sao chép, điền, đặt dưới dòng `<!-- MỤC MỚI Ở DƯỚI -->`)
```
### UB-<số>: <tiêu đề ngắn>
- Ngày: YYYY-MM-DD
- Chương trình: apps/<tên>/src/<tệp>.gt (hoặc đường dẫn tệp tái hiện)
- Hành vi mong đợi: ...
- Hành vi thực tế: ... (lệnh, mã thoát, đầu ra rút gọn)
- Mã lỗi: E.... hoặc "không có" (chấp nhận sai)
- Loại: từ chối oan | chấp nhận sai (nghiêm trọng)
- Mức phiền (chỉ từ chối oan): chặn việc | có cách né | hiếm
- Tệp tái hiện tối thiểu: tests/user_bugs/UB-<số>.gt
- Trạng thái: mở | đang xử lý | đóng (kèm commit, FB-C nếu có)
```

<!-- MỤC MỚI Ở DƯỚI -->

### UB-1: Python cảnh báo escape trong ca ký tự đặc biệt của todo
- Ngày: 2026-12-19
- Chương trình: apps/todo/cases.py:35
- Hành vi mong đợi: Python biên dịch bộ ca không cảnh báo.
- Hành vi thực tế: `python3 -Walways -c 'from pathlib import Path; p=Path("apps/todo/cases.py"); compile(p.read_text(),str(p),"exec")'` thoát 0, báo `SyntaxWarning: invalid escape sequence '\ '`.
- Mã lỗi: không có
- Loại: cảnh báo Python trong bộ ca, ngoài hai loại lỗi gritc
- Tệp tái hiện tối thiểu: apps/todo/cases.py, dòng 35
- Trạng thái: mở

## GLEX 2026-12-25 — hai điểm cần chốt ở đặc tả từ vựng

- Mẫu `'é` (hai điểm mã, không có dấu đóng). `grammar.ebnf` mục region ghi
  “CHỈ ASCII”, nhưng thuật toán §15 của `semantics.md` đọc XID_Start và XID_Continue.
  Rust và GLEX cùng in `LIFETIME(é)`. Nếu ASCII áp dụng cho cả tên thì Rust nhận
  sai. Nếu chỉ áp dụng cho dấu nháy thì cần nói rõ phạm vi trong đặc tả.
- Mẫu `. 1.2`. Theo §19 và ghi chú trong `grammar.ebnf`, sau token DOT chỉ đọc
  chữ số thập phân. Rust và GLEX in DOT rồi FLOAT_LIT(1.2), còn `.1.2` in
  DOT INT_LIT(1) DOT INT_LIT(2). Chưa rõ “sau token” có bắt buộc liền byte không.
  Đề nghị ghi rõ ảnh hưởng của trivia lên quy tắc chỉ số tuple.

Đối chiếu bằng `dump file.gt` trong examples của gt-lexer và `glex file.gt`.
**ĐÃ CHỐT 2026-12-25 (kiến trúc sư):** đặc tả được viết rõ theo hành vi hiện có, trình biên dịch không đổi. Tên lifetime theo XID (§15); quy tắc chỉ số tuple chỉ áp khi chữ số đứng ngay sau dấu chấm (§19).
