# bitops

Gói Grit độc lập. Mọi hàm đều thuần (`! ∅`), không abort. Gọi qua tên module, ví dụ `bitops::shl64(1u64, 64u32)` trả `0u64`.

| Hàm | Kết quả |
|---|---|
| `lo32(x)`, `hi32(x)` | Nửa thấp và cao của u64. Chia và lấy dư cho 2³² nên cả hai kết quả đều vừa u32. |
| `join64(hi, lo)` | Ghép hai u32 thành u64 theo thứ tự cao, thấp. |
| `and64(a, b)`, `or64(a, b)`, `xor64(a, b)`, `not64(a)` | Phép logic từng bit trên u64. |
| `shl64(x, n)`, `shr64(x, n)` | Dịch trái, phải và điền 0. Với n ≥ 64 trả 0. Prelude shl/shr trên u32 yêu cầu n < 32. |
| `rotl64(x, n)`, `rotr64(x, n)` | Quay trái, phải theo n modulo 64. Số bước dịch và quay có kiểu u32. |
| `popcount32`, `popcount64` | Số bit 1, kiểu u32. |
| `leading_zeros32`, `leading_zeros64`, `trailing_zeros32`, `trailing_zeros64` | Số bit 0 liên tiếp từ đầu cao hoặc thấp, kiểu u32. Đầu vào 0 trả độ rộng 32 hoặc 64. |
| `swap_bytes32`, `swap_bytes64` | Đảo thứ tự byte, giữ nguyên độ rộng. |

## Kiểm thử

`cargo test -p gt-driver --features llvm --test lib_bitops -- --test-threads=2` đối chiếu phép toán Rust với MIR và exe LLVM. Mỗi hàm chạy trong 80 tổ hợp biên và 32 chương trình ngẫu nhiên hạt giống cố định. Mỗi chương trình nạp cùng std, checksum, collections và encoding để bắt E0205.

Đột biến tay vì `tools/mut_std.py` cố định thư mục std. Mỗi lần đổi một chỗ và chạy lại cùng bài test với tính năng mặc định (có LLVM).

| Nguồn | Thay đổi | Ca đầu phát hiện (từ 0) | Kết quả |
|---|---|---:|---|
| tay | and64 dùng OR ở nửa cao | 0 | Giết, MIR và LLVM sai |
| tay | xor64 dùng OR ở nửa thấp | 2 | Giết, MIR và LLVM sai |
| tay | not64 giữ nguyên nửa cao | 0 | Giết, MIR và LLVM sai |
| tay | leading_zeros64 cộng 31 thay 32 | 0 | Giết, MIR và LLVM sai |
| tay | swap_bytes32 quay 15 thay 16 | 1 | Giết, MIR và LLVM sai |
| tay | shl64 trừ 31 thay 32 khi n ≥ 32 | 8 | Giết, exe abort precondition khi rotr64 gọi shl64 với 63 |
