# hashes

Băm lát byte bằng Grit. Gói chỉ phụ thuộc `bitops` cho XOR u64. Mọi hàm có hiệu ứng `! ∅`, không cấp phát Arena và không abort với đầu vào hợp lệ về kiểu.

```gt
ƒ main() ! ∅ {
  b ≔ [97u8, 98u8, 99u8];
  μs ≔ hashes::Sha256::new();
  s.update(&b[..1usize]);
  s.update(&b[1usize..]);
  μd ≔ [0u8; 32];
  s.finish(&!d);
  μtxt ≔ [0u8; 64];
  hashes::hex_digest32(&d, &!txt);
}
```

- `Sha256` là kiểu Copy. `update` nhận cả mảnh rỗng. `finish(self, out)` hoàn tất trên bản sao, ghi 32 byte theo thứ tự big-endian. `hashes::sha256(&b[..], &!d)` cho cùng kết quả trong một lần gọi.
- Bộ đếm bit quấn vòng modulo 2^64. Từ 2^64 bit trở lên, phần đệm chỉ ghi 64 bit thấp của độ dài và thông điệp nằm ngoài miền chuẩn SHA-256.
- `hex_digest32` ghi 64 byte ASCII thường, không thêm NUL. Hai chữ số trên mỗi byte có vị trí cố định, nên gói ghi trực tiếp vào mảng và không cần phụ thuộc `encoding`.
- `fnv1a32` và `fnv1a64` nhận `&[u8]`, trả lần lượt `u32` và `u64`. FNV-1a dùng cho băm phi mật mã.

## Kiểm thử

Chạy `cargo test -p gt-driver --features llvm --test lib_hashes -- --test-threads=2`.
Mô hình Rust sinh hằng SHA-256 từ căn của số nguyên tố. Test đối chiếu đầu và cuối bốn digest chuẩn trước khi so từng byte với Grit. Các ca gồm 32 độ dài ngẫu nhiên từ 0 đến 300, các biên 55, 56, 63, 64, 119, 120, 300 và các véc-tơ chuẩn. Ca một triệu byte a dùng 1.000 lần cập nhật 1.000 byte trên LLVM để tránh chi phí thông dịch.

Mỗi đột biến chạy riêng bằng lệnh trên. `tools/mut_std.py` cố định đường dẫn cho std.

| Nguồn | Thay đổi | Ca LLVM phát hiện | Kết quả |
|---|---|---|---|
| tay | Offset FNV32 0x811c9dc5 → 0x811c9dc4 | #0 rỗng | giết, 101 |
| tay | Prime FNV64 1099511628211 → 1099511628213 | #1 abc | giết, 101 |
| tay | Byte đệm 128 → 129 | #0 rỗng | giết, 101 |
| tay | Cộng 86 thay 87 cho chữ hex | #0 rỗng | giết, 101 |
| tay | Chọn một khối khi n ≤ 56 thay vì n < 56 | #2 448 bit | giết, 101 |
| tay | Nén ở 63 thay vì 64 byte | #3 một triệu a | giết, 101 |

### Phản biện LIB-HASHFIX (2026-12-19)

Ca 300 byte sao chép trạng thái sau 65 byte, nối mảnh rỗng rồi 140 byte từ vị trí 1 và kiểm riêng digest tiền tố lẫn toàn chuỗi. Các bộ đệm đầu ra bắt đầu bằng 0xAA. Ca rỗng gọi finish trực tiếp. Test còn đối chiếu FNV với `foobar`.

Riêng ca #0, test thêm hàm dựng trạng thái vào bản nguồn trong bộ nhớ. Với IV ban đầu, 63 byte đuôi bằng 0 và bộ đếm 2^64 − 8, mô hình Rust kiểm cả tám byte độ dài trước và sau khi nối một byte 0. Đây là trạng thái tổng hợp, chưa chạy luồng thật dài 2^61 byte.

| Nguồn | Đột biến riêng lẻ | Phát hiện | Kết quả |
|---|---|---|---|
| tay | Bỏ Copy của Sha256 | #0 E0401 | giết, 101 |
| tay | Chỉ ghi 7 byte độ dài | #0 LLVM | giết, 101 |
| tay | Cộng số bit bằng + thay +% | #0 LLVM tràn số | giết, 101 |
| tay | Bắt đầu mỗi mảnh ở vị trí 0 | #0 LLVM | giết, 101 |
| tay | Sau nén đặt vị trí 1 thay 0 | #3 LLVM | giết, 101 |
| tay | Một khối khi n_ < 55 thay 56 | #5 LLVM | giết, 101 |
| tay | Nén khối đệm thứ hai khi n_ > 56 thay ≥ 56 | #2 LLVM | giết, 101 |
| tay | Lịch từ trong compress dùng t_ − 6 thay t_ − 7 | #0 LLVM | giết, 101 |
| tay | Cộng dồn byte digest vào đầu ra | #0 LLVM | giết, 101 |
| tay | Cộng byte ở vị trí chẵn vào cả hai chữ số hex | #0 LLVM | giết, 101 |
