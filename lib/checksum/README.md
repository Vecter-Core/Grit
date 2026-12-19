# checksum

Gói Grit thuần, không phụ thuộc std. Các hàm nhận lát byte `&[u8]`, trả `u32`, hiệu ứng `! ∅`, không cấp phát và không abort. Dùng để phát hiện lỗi dữ liệu.

| Thuật toán | Tính một lần | Nối tiếp | Giá trị đầu |
|---|---|---|---|
| CRC-32/ISO-HDLC | crc32 | crc32_update | 0 |
| CRC-32C Castagnoli | crc32c | crc32c_update | 0 |
| Adler-32 | adler32 | adler32_update | 1 |

Với hai lát `a` và `b`, `checksum::crc32_update(checksum::crc32(a), b)` tính CRC của hai lát ghép theo thứ tự. Truyền trực tiếp kết quả trước làm đối số thứ nhất cho cả ba hàm nối tiếp. Lát rỗng giữ nguyên trạng thái.

`adler32_update(adler, b)` nhận mọi `u32`. 16 bit thấp là `a`, 16 bit cao là `s`. Mỗi nửa có thể nằm trong `65521..=65535`. Nếu `b` rỗng, hàm trả nguyên `adler`. Nếu `b` khác rỗng, cả hai nửa kết quả đều nhỏ hơn 65521.

CRC xử lý 8 bit mỗi byte, đảo các bit của trạng thái ở đầu và cuối mỗi lần gọi. Adler-32 lấy dư sau từng phép cộng. Cả ba dùng bộ nhớ phụ hằng số.

## Kiểm thử

`cargo test -p gt-driver --features llvm --test lib_checksum -- --test-threads=2` kiểm 32 chương trình ngẫu nhiên tất định và 8 ca biên qua cùng cổng với std. Mô hình Rust dùng đa thức thuận và tổng có trọng số. MIR và exe LLVM đều khớp, kể cả Adler-32 trên 6.000 byte 0xFF.

| Nguồn | Thay đổi | Kết quả | Ca bắt đầu tiên |
|---|---|---|---|
| tay | CRC-32 0xEDB88320 → 0xEDB88321 | Giết | 123456789 |
| tay | CRC-32C 0x82F63B78 → 0x82F63B79 | Giết | 123456789 |
| tay | 8 → 7 bit mỗi byte | Giết | 123456789 |
| tay | Bỏ đảo bit CRC đầu vào | Giết | 123456789 |
| tay | Modulo của a 65521 → 65519 | Giết | 0xFFFFFFFF, byte 0 |
| tay | Modulo của s 65521 → 65519 | Giết | 0xFFFFFFFF, byte 0 |
| tay | Chuẩn hoá a ngay khi tách | Giết | 0xFFFFFFFF, lát rỗng |
| tay | Chuẩn hoá s ngay khi tách | Giết | 0xFFFFFFFF, lát rỗng |
| tay | Chỉ trừ 65521 một lần ở s khi đủ lớn | Giết | 0xFFFFFFF0, byte 0 |
| tay | Mặt nạ a 0xFFFF → 0xBFFF | Giết | 0xFFFFFFFF, lát rỗng |
| tay | Mặt nạ a 0xFFFF → 0xDFFF | Giết | 0xFFFFFFFF, lát rỗng |
| tay | Tổng thứ hai cộng 1 thay cho a | Giết | 123456789 |
