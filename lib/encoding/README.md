# encoding

Gói Grit độc lập, không cần std. Trong `[dependencies]` của gói cùng cấp thêm
`encoding = { path = "../encoding" }`. Hai hàm độ dài dùng `*?` và `+?` để kiểm tràn theo `usize`.

## Mã hóa

- `hex_encode_into(&!out, b)` nối hai chữ số hex thường mỗi byte.
- `base64_encode_into(&!out, b)` dùng bảng RFC 4648 §4 (+/) và thêm đủ đệm.
- `base64url_encode_into(&!out, b, pad)` dùng bảng §5 (-_), thêm đệm khi pad là true.
- `hex_encoded_len(n)` và `base64_encoded_len(n, pad)` thuần, trả Some(số byte cần nối) hoặc None khi tràn. Cả hai bảng base64 dùng chung cách tính.

## Giải mã

Các hàm `*_into` có hiệu ứng `! {mem}`, chỉ abort khi cấp phát Arena thất bại.
Ba hàm giải mã nhận `(&!out, s)`, trả `Result<(), DecodeError>`. Khi thành công,
kết quả nối sau các byte cũ. Khi lỗi, truncate giữ nguyên độ dài và nội dung cũ.
DecodeError hỗ trợ Copy và Eq. Chỉ số InvalidByte bắt đầu từ 0 trong s.

1. `hex_decode_into` trả BadLength nếu độ dài lẻ, sau đó trả InvalidByte(i) tại byte đầu ngoài 0–9, a–f, A–F.
2. `base64_decode_into` trả BadLength nếu độ dài không chia hết cho 4.
   `base64url_decode_into` cũng áp dụng điều này nếu có bất kỳ dấu = nào.
   Khi không đệm, bản URL chỉ loại độ dài dư 1 khi chia 4 ở bước này.
3. Hai bản base64 quét từ trái qua phải theo đúng bảng tương ứng. Byte ngoài bảng
   kể cả khoảng trắng trả InvalidByte(i). Riêng = phải bắt đầu hậu tố gồm đúng
   một hoặc hai dấu =, nếu sai trả BadPadding ngay (kể cả AA=!).
4. Bit dư phải bằng 0. Nếu sai, trả InvalidByte tại ký tự cuối có nghĩa.
   Ví dụ QQ== hợp lệ, QR== trả InvalidByte(1).

## Kiểm thử

`cargo test -p gt-driver --features llvm --test lib_encoding -- --test-threads=2`

Không cần LLVM để kiểm độ dài qua MIR với `cargo test -p gt-driver --no-default-features --test lib_encoding -- --test-threads=2`.

Nhóm Vec dùng bảy véc-tơ RFC 4648 §10 và 32 ca ngẫu nhiên tất định.
Nhóm độ dài dùng các độ dài 0 đến 6 và 32 mẫu ngẫu nhiên kèm biên tràn, tổng cộng 39
chương trình. Hàm độ dài so Rust, MIR và LLVM. Hàm dùng Vec so Rust và LLVM
vì MIR chưa mô phỏng Arena (như std2_lib). Kiểm cả nội dung sau lỗi.
Mỗi đột biến trong bảng LIB-ENC ban đầu làm exe khác mô hình, exit 101. tools/mut_std.py
cố định đường dẫn std nên các thay đổi được chọn tay.

| Đột biến | Nguồn | Kết quả (ca đầu) |
|---|---|---|
| Ngưỡng hex > thành >= | tay | Giết #0 |
| Ngưỡng nhóm ba > thành >= | tay | Giết #0 |
| Hex thường cộng 86 thay 87 | tay | Giết #2 |
| Hex hoa chỉ nhận đến E | tay | Giết #0 |
| Từ chối hai dấu đệm | tay | Giết #0 |
| Chỉ bác bit dư trước đệm khi carry > 16 | tay | Giết #0 |
| Lỗi hex cắt out về 0 | tay | Giết #0 |
| Ký tự URL 62 dùng dấu chấm | tay | Giết #0 |

### Phản biện LIB-ENCFIX

Trên commit 02e12ae7, cả 17 đột biến đều bị giết ngay ở ca cố định
số 0. Số dòng tính theo encoding.gt trước khi thay hằng 64 bit.
Phép đổi dòng 16 loại đúng nhóm cuối còn vừa khi đuôi có đệm dài 4.

| Dòng | Thay đổi | Nguồn | Exit | Kết quả exe ở ca 0 |
|---|---|---|---|---|
| 136 | `carry != 0u8` → `carry != 0u8 ∧ n - i == 2usize` | tay | 101 | LLVM ≠ mô hình |
| 158 | `carry != 0u8` → `carry != 0u8 ∧ n % 4usize == 2usize` | tay | 101 | LLVM ≠ mô hình |
| 34 | `48u8` → `47u8` | tay | 101 | Dừng vì tràn |
| 34 | `57u8` → `58u8` | tay | 101 | LLVM ≠ mô hình |
| 35 | `65u8` → `64u8` | tay | 101 | LLVM ≠ mô hình |
| 36 | `97u8` → `96u8` | tay | 101 | LLVM ≠ mô hình |
| 36 | `102u8` → `103u8` | tay | 101 | Dừng vì tràn |
| 105 | `65u8` → `64u8` | tay | 101 | Dừng vì tràn |
| 105 | `90u8` → `91u8` | tay | 101 | LLVM ≠ mô hình |
| 106 | `97u8` → `96u8` | tay | 101 | LLVM ≠ mô hình |
| 106 | `122u8` → `123u8` | tay | 101 | LLVM ≠ mô hình |
| 107 | `48u8` → `47u8` | tay | 101 | LLVM ≠ mô hình |
| 107 | `57u8` → `58u8` | tay | 101 | LLVM ≠ mô hình |
| 109 | `c == symbol(63u8, url)` → `c == symbol(63u8, url) ∨ c == 47u8` | tay | 101 | LLVM ≠ mô hình |
| 132 | `s[n - 1usize] != 61u8` → `s[n - 1usize] != 61u8 ∧ sextet(s[n - 1usize], url) != 255u8` | tay | 101 | LLVM ≠ mô hình |
| 115 | `s[i] == 61u8` → `s[i] == 61u8 ∧ i + 1usize == s.len()` | tay | 101 | LLVM ≠ mô hình |
| 16 | `⎇ q >` → `⎇ (tail == 4usize ∧ q == 4611686018427387902usize) ∨ q >` | tay | 101 | LLVM ≠ mô hình |
