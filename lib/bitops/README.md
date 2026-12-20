# bitops

Gói Grit độc lập. Mọi hàm đều thuần (`! ∅`), không abort. Gọi qua tên module, ví dụ `bitops::shl64(1u64, 64u32)` trả `0u64`.

| Hàm | Kết quả |
|---|---|
| `lo32(x)`, `hi32(x)` | Nửa thấp và cao của u64. Chia và lấy dư cho 2³² nên cả hai kết quả đều vừa u32. |
| `join64(hi_, lo_)` | Ghép hai u32 thành u64 theo thứ tự cao, thấp. |
| `and64(a, b)`, `or64(a, b)`, `xor64(a, b)`, `not64(a)` | Phép logic từng bit trên u64. |
| `shl64(x, n)`, `shr64(x, n)` | Dịch trái, phải và điền 0. Với n ≥ 64 trả 0. Prelude shl/shr trên u32 yêu cầu n < 32. |
| `rotl64(x, n)`, `rotr64(x, n)` | Quay trái, phải theo n modulo 64. Số bước dịch và quay có kiểu u32. |
| `popcount32`, `popcount64` | Số bit 1, kiểu u32. |
| `leading_zeros32`, `leading_zeros64`, `trailing_zeros32`, `trailing_zeros64` | Số bit 0 liên tiếp từ đầu cao hoặc thấp, kiểu u32. Đầu vào 0 trả độ rộng 32 hoặc 64. |
| `swap_bytes32`, `swap_bytes64` | Đảo thứ tự byte, giữ nguyên độ rộng. |

## Kiểm thử

`cargo test -p gt-driver --features llvm --test lib_bitops -- --test-threads=2` đối chiếu phép toán Rust với MIR và exe LLVM. Cả 19 hàm chạy trong 32 chương trình ngẫu nhiên hạt giống cố định (32 exe). Chia đều 80 tổ hợp biên vào các chương trình này, chỉ kiểm một lần cho mỗi x biên nếu các đối số không đổi. Với x ngẫu nhiên, n lấy từ 0 đến 200 hoặc u32::MAX. Kiểm mọi đầu vào một bit cho bốn hàm nhận u32 và cho leading_zeros64, trailing_zeros64. Mỗi chương trình nạp cùng std, checksum, collections và encoding để bắt E0205. Test lib_all_packages nạp thêm mọi gói có rig.toml trong lib ngoài core để phát hiện xung đột giữa các gói.

Trên VPS ngày 2026-12-19, thời gian test giảm từ 451,23 giây (112 exe, báo cáo LIB-BITS) xuống 135,78 giây (32 exe, LIB-BITSFIX).

### Sáu đột biến ban đầu (số ca theo bộ 112 chương trình)

Đột biến tay vì `tools/mut_std.py` cố định thư mục std. Mỗi lần đổi một chỗ và chạy lại cùng bài test với tính năng mặc định (có LLVM).

| Nguồn | Thay đổi | Ca đầu phát hiện (từ 0) | Kết quả |
|---|---|---:|---|
| tay | and64 dùng OR ở nửa cao | 0 | Giết, MIR và LLVM sai |
| tay | xor64 dùng OR ở nửa thấp | 2 | Giết, MIR và LLVM sai |
| tay | not64 giữ nguyên nửa cao | 0 | Giết, MIR và LLVM sai |
| tay | leading_zeros64 cộng 31 thay 32 | 0 | Giết, MIR và LLVM sai |
| tay | swap_bytes32 quay 15 thay 16 | 1 | Giết, MIR và LLVM sai |
| tay | shl64 trừ 31 thay 32 khi n ≥ 32 | 8 | Giết, exe abort precondition khi rotr64 gọi shl64 với 63 |

### Đột biến bổ sung LIB-BITSFIX

Giết 11/11, không có đột biến sống. MIR và LLVM đều sai so với Rust, cùng mặt nạ trong từng lần chạy.

| Nguồn | Hàm | Thay đổi | Chương trình đầu (từ 0) | Exit | Mặt nạ lỗi chung |
|---|---|---|---:|---:|---|
| tay | shr64 | `shr(hi32(x), n -` → `shr(lo32(x), n -` | 1 | 101 | 64 |
| tay | rotr64 | `n % 64u32` → `n % 63u32` | 0 | 101 | 64 |
| tay | rotl64 | `n % 64u32` → `n % 63u32` | 0 | 101 | 32 |
| tay | popcount32 | `μtotal_ ≔ 0u32` → `μtotal_ ≔ 1u32` | 0 | 101 | 4503602848602112 |
| tay | popcount64 | `hi32(x)` → `lo32(x)` | 0 | 101 | 4096 |
| tay | leading_zeros32 | `i_ < 32u32` → `i_ < 31u32` | 0 | 101 | 12884901888 |
| tay | trailing_zeros32 | `i_ < 32u32` → `i_ < 31u32` | 0 | 101 | 51539607552 |
| tay | trailing_zeros64 | `32u32 +` → `31u32 +` | 0 | 101 | 576460786663161856 |
| tay | lo32 | `x %` → `x /` | 0 | 101 | 792846289920659943 |
| tay | hi32 | `x /` → `x %` | 0 | 101 | 936961477996466919 |
| tay | join64 | `4294967296u64` → `4294967295u64` | 0 | 101 | 212755570492647 |

### Đột biến tương đương (lập luận, không chạy)

- Trong join64, đổi nhân hoặc cộng sang `*%` hoặc `+%` không đổi kết quả vì ngay cả tổng lớn nhất (2³² − 1) × 2³² + (2³² − 1) vẫn vừa u64.
- Trong hai hàm dịch, `n <= 0u32` tương đương `n == 0u32` vì n không âm.
- Trong hai hàm dịch, hai hàm quay và swap_bytes32, OR và XOR cho cùng kết quả khi ghép các vùng bit rời nhau. Phần dịch sang chiếm vùng đã điền 0, hai mặt nạ byte chọn các byte xen kẽ. Khi quay 0 bước, một vế dịch 64 nên bằng 0.
- Trong leading_zeros32, các bit cao hơn đã được xác nhận bằng 0 trước khi xét bit hiện tại. Giá trị sau dịch chỉ là 0 hoặc 1, nên bỏ mặt nạ 1 hoặc đổi thành 3 đều tương đương.
- Trong swap_bytes32, quay trái hoặc phải 16 trên 32 bit đều hoán đổi hai nửa.
