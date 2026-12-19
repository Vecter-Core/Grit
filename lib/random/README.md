# random

**Không dùng cho mật mã.** Hai bộ sinh tất định dành cho mô phỏng, xáo trộn và kiểm thử. Gói phụ thuộc `bitops`. Các hàm đều có hiệu ứng `∅`, không abort. Sao chép bộ sinh cũng sao chép vị trí trong dãy.

- `random::SplitMix64::new(seed)` giữ nguyên hạt. Mỗi `next_u64()` cộng 0x9E3779B97F4A7C15 rồi trộn theo SplitMix64.
- `random::Pcg32::new(seed, seq)` đặt bước cộng bằng 2 × seq + 1 modulo 2⁶⁴, tiến từ 0, cộng seed rồi tiến lần nữa. `next_u32()` dùng XSH-RR trên trạng thái cũ.
- `next_below(b)` trả 0 và không tiến khi b = 0. Với b > 0, bỏ các giá trị nhỏ hơn 2³² mod b rồi lấy dư cho b. Miền được giữ có kích thước chia hết cho b.
- `next_f64()` gọi `next_u32()` hai lần, lấy 27 bit cao của lần đầu làm a và 26 bit cao của lần sau làm b. Kết quả (a × 2²⁶ + b) / 2⁵³ thuộc [0, 1).
- `random::shuffle(&!p, &!a)` duyệt n từ độ dài lát xuống 2, gọi `next_below(n)` một lần rồi đổi phần tử n−1 với phần tử có chỉ số vừa nhận. Lát dài 0 hoặc 1 không tiêu thụ số. Khi n vượt u32::MAX, lấy trạng thái 64 bit trước mỗi bước, loại giá trị dưới 2⁶⁴ mod n rồi lấy dư cho n.

Hai vòng loại mẫu xét tối đa một chu kỳ. Hệ số nhân đồng dư 1 modulo 4 và bước cộng luôn lẻ nên bộ sinh đi qua đủ 2⁶⁴ trạng thái. Với đầu ra 32 bit, trạng thái 2⁵⁸ cho XSH-RR bằng 2³¹, lớn hơn mọi ngưỡng loại. Với trạng thái 64 bit, u64::MAX luôn được nhận.

## Kiểm thử

`cargo test -p gt-driver --features llvm --test lib_random -- --test-threads=2` so Rust, MIR và exe LLVM trên 41 chương trình (độ dài 0 đến 40), gồm véc-tơ chuẩn, hạt cực đại và 39 bộ hạt ngẫu nhiên tất định. So từng phần tử sau xáo và lần rút kế tiếp, so f64 bằng `to_bits`.

Đột biến tay vì `tools/mut_std.py` chỉ nhận mã std. Mỗi lần chạy lại lệnh trên, test thất bại với exit 101.

| Nguồn | Thay đổi | Ca đầu | Kết quả |
|---|---|---:|---|
| tay | Tăng bước cộng SplitMix64 thêm 1 | 0 | Giết |
| tay | Dịch 30 thành 29 | 0 | Giết |
| tay | Thay hạt PCG bằng 0 | 0 | Giết |
| tay | Dịch 18 thành 17 | 0 | Giết |
| tay | Đặt ngưỡng loại bằng 0 | 0, cận 2³¹+1 | Giết |
| tay | Dịch lần rút thứ hai của next_f64 thêm 1 bit | 0 | Giết |
| tay | Dừng xáo trước n = 2 | 2 | Giết |
