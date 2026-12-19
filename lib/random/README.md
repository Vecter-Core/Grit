# random

**Không dùng cho mật mã.** Hai bộ sinh tất định dành cho mô phỏng, xáo trộn và kiểm thử. Gói phụ thuộc `bitops`. Các hàm đều có hiệu ứng `∅`, không abort. Sao chép bộ sinh cũng sao chép vị trí trong dãy.

- `random::SplitMix64::new(seed)` giữ nguyên hạt. Mỗi `next_u64()` cộng 0x9E3779B97F4A7C15 rồi trộn theo SplitMix64.
- `random::Pcg32::new(seed, seq)` đặt bước cộng bằng 2 × seq + 1 modulo 2⁶⁴, tiến từ 0, cộng seed rồi tiến lần nữa. `next_u32()` dùng XSH-RR trên trạng thái cũ.
- `next_below(b)` trả 0 và không tiến khi b = 0. Với b > 0, bỏ các giá trị nhỏ hơn 2³² mod b rồi lấy dư cho b. Miền được giữ có kích thước chia hết cho b.
- `next_below64(b)` cũng giữ trạng thái và trả 0 khi b = 0. Mỗi mẫu ghép hai lần gọi `next_u32()`, lần đầu cho 32 bit cao, lần sau cho 32 bit thấp. Bỏ mẫu dưới 2⁶⁴ mod b rồi lấy dư cho b. Phép loại tránh lệch do lấy dư trên miền mẫu đều, không bảo đảm hai lần rút PCG độc lập.
- `next_f64()` gọi `next_u32()` hai lần, lấy 27 bit cao của lần đầu làm a và 26 bit cao của lần sau làm b. Kết quả (a × 2²⁶ + b) / 2⁵³ thuộc [0, 1).
- `random::shuffle(&!p, &!a)` duyệt n từ độ dài lát xuống 2, gọi `next_below(n)` khi n ≤ u32::MAX hoặc `next_below64(n)` khi n lớn hơn rồi đổi phần tử n−1 với phần tử có chỉ số vừa nhận. Lát dài 0 hoặc 1 không tiêu thụ số.

Hệ số nhân đồng dư 1 modulo 4 và bước cộng lẻ nên bộ sinh đi qua đủ 2⁶⁴ trạng thái trước khi lặp lại. Nhân với số lẻ giữ nguyên tính chẵn lẻ, rồi cộng số lẻ làm đổi tính chẵn lẻ ở mỗi bước. Cả 2⁵⁸ và 2⁵⁸ + 1 cho XSH-RR bằng 2³¹ + 2¹³ (quay 0 bit). Ngưỡng 2ʷ mod b luôn nhỏ hơn 2ʷ⁻¹ vì với b nhỏ hơn hoặc bằng nửa miền, số dư nhỏ hơn b, còn với b lớn hơn nửa miền, số dư là 2ʷ − b. Vì vậy vòng 32 bit gặp mẫu được nhận trong tối đa 2⁶⁴ lần. Vòng 64 bit tiến hai bước mỗi mẫu nên các trạng thái dùng để sinh nửa cao của mẫu đi qua đủ 2⁶³ giá trị cùng tính chẵn lẻ, gồm một trong hai trạng thái trên. Khi đó mẫu lớn hơn 2⁶³ và được nhận.

## Kiểm thử

`cargo test -p gt-driver --features llvm --test lib_random -- --test-threads=2` so Rust, MIR và exe LLVM trên 43 chương trình (độ dài 0 đến 42), gồm véc-tơ chuẩn, hạt cực đại và 39 bộ hạt ngẫu nhiên tất định, (0, 0) và (164005, 0). So từng phần tử sau xáo và lần rút kế tiếp, so f64 bằng `to_bits`.

Đợt LIB-RAND dùng đột biến tay vì `tools/mut_std.py` chỉ nhận mã std. Mỗi lần chạy lại lệnh trên, test thất bại với exit 101.

| Nguồn | Thay đổi | Ca đầu | Kết quả |
|---|---|---:|---|
| tay | Tăng bước cộng SplitMix64 thêm 1 | 0 | Giết |
| tay | Dịch 30 thành 29 | 0 | Giết |
| tay | Thay hạt PCG bằng 0 | 0 | Giết |
| tay | Dịch 18 thành 17 | 0 | Giết |
| tay | Đặt ngưỡng loại bằng 0 | 0, cận 2³¹+1 | Giết |
| tay | Dịch lần rút thứ hai của next_f64 thêm 1 bit | 0 | Giết |
| tay | Dừng xáo trước n = 2 | 2 | Giết |

### LIB-RANDFIX

Kiểm hai bản sao độc lập của mỗi bộ sinh, xáo u32 (0–40), u8 (41) và u64 (42). Kiểm trực tiếp `next_below64` với 0, 1, 2³², 2³²+1, 2⁶³, 2⁶³+1, u64::MAX và cận ngẫu nhiên. Chưa chạy xáo trên lát dài hơn u32::MAX.

Với (42, 54), lần rút thứ hai v = 2068313097. Chọn b = 2³² − v > v nên 2³² mod b = v. Với (164005, 0), mô hình xác nhận 22 lần loại liên tiếp tại b = 2³¹+1.

| Nguồn | Thay đổi | Ca đầu | Kết quả (exit 101) |
|---|---|---:|---|
| tay | next_below loại cả v = t | 0 | Giết, sai giá trị |
| tay | Bỏ Copy của SplitMix64 | 0 | Giết, E0401 |
| tay | Bỏ Copy của Pcg32 | 0 | Giết, E0401 |
| tay | Đảo hai nửa mẫu | 0 | Giết, sai giá trị |
| tay | Ngưỡng 64 bit bằng 0 | 0 | Giết, sai giá trị |
| tay | SplitMix64 luôn nhận hạt 0 | 1 | Giết, sai giá trị |
| tay | Trả một mẫu khi cận 64 bit bằng 0 | 0 | Giết, sai giá trị |
| tay | next_below chỉ cho rút lại 20 lần | 42 | Giết, sai giá trị |
| tay | shuffle chỉ nhận u32 | 41 | Giết, E0301 |

Phân tích riêng, chưa chạy đột biến này. Thay `bitops::or64(c, 1u64)` bằng `c` trong `step_` tương đương trên API công khai vì `new` đặt bit thấp của c bằng 1, trường inc riêng tư và không thay đổi khi rút hay sao chép.
