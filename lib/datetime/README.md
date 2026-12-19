# datetime

Lịch Gregory mở rộng từ năm −1 000 000 đến 1 000 000, có năm 0. Gói không đọc đồng hồ. Các hàm đều thuần trừ `format_iso_into`. UTC dùng ngày dài 86 400 giây.

```gt
ƒ epoch_ok() → bool ! ∅ {
  datetime::parse_iso("1970-01-01") == datetime::from_unix(0i64)
}
```

Tạo ngày bằng `Date::new(y,m,d)`, tạo thời điểm bằng `DateTime::new(day_,h,mi,s)`. Cả hai trả Option và giữ trường riêng. Đọc ngày qua year, month, day và thời điểm qua date, hour, minute, second. Date hỗ trợ Copy, Eq và Ord. DateTime hỗ trợ Copy và Eq, chưa có Ord.

- `is_leap` áp dụng cho mọi năm i64. `days_in_month` kiểm cả miền năm và tháng.
- `days_from_civil` và `civil_from_days` dùng mốc 1970-01-01 theo thuật toán Howard Hinnant. `weekday` đánh số từ thứ Hai (0). `diff_days(a,b)` tính a trừ b. `add_days` trả None nếu vượt miền.
- `from_unix` và `to_unix` dùng giây có dấu. `to_unix` luôn trả Some trên miền hợp lệ. Giây −1 ứng với 1969-12-31T23:59:59Z.
- `parse_iso` chỉ nhận YYYY-MM-DD (nửa đêm) hoặc YYYY-MM-DDTHH:MM:SSZ với chữ số ASCII.
- `format_iso_into(out, dt) → bool ! {mem}` nối đúng 20 byte ASCII dạng `YYYY-MM-DDTHH:MM:SSZ` vào `&!Vec<'a,u8>` và trả true. Năm ngoài 0000–9999 trả false và giữ nguyên bộ đệm. Chỉ có thể abort khi cấp phát thất bại.

## Kiểm thử

`lib_datetime.rs` đối chiếu mô hình Rust đếm từ đầu năm theo chu kỳ 400 năm với MIR và exe LLVM. Mô hình tính thứ bằng Zeller, với mốc 0000-03-01 và −0400-03-01 tra bằng [calendar.weekday](https://docs.python.org/3/library/calendar.html#calendar.weekday).

Hạt 371, 32 chương trình. Mỗi chương trình kiểm 8 ngày ngẫu nhiên trên miền đầy đủ, 17 ca bổ sung, 51 chuỗi sai và một lần định dạng so từng byte rồi đọc lại. Hai chương trình đầu bỏ lời gọi trực tiếp `is_leap`. Mỗi API được gọi trong ít nhất 30 chương trình.

Mã lỗi của main dùng bit 0–1 cho biên và mốc gốc, bit 2 cho định dạng, bit 3–27 cho case0–24, bit 28–44 cho từng nhóm ba chuỗi hỏng. `tools/mut_std.py` cố định ở lib/std/src. Sáu dòng đầu là kết quả từ lần kiểm trước.

| Nguồn | Dòng datetime.gt | Thay đổi | Kết quả |
|---|---:|---|---|
| tay | 13 | Chia hết cho 401 thay 400 khi xét nhuận | Giết |
| tay | 28 | d < n thay d ≤ n | Giết |
| tay | 62 | Trừ 719467 khi tính số ngày | Giết |
| tay | 81 | Cộng 719469 khi đổi ngược | Giết |
| tay | 93 | Dịch thứ thêm 4 thay 3 | Giết |
| tay | 106 | Đảo điều kiện phần dư khi đổi giây âm | Giết |
| tay | 59 | 399 → 400 | Giết, mã 6144 |
| tay | 82 | 146096 → 146095 | Giết, mã 1024 |
| tay | 82 | 146096 → 146097 | Giết, mã 6144 |
| tay | 82 | 146096 → 146098 | Giết, mã 6144 |
| tay | 122 | x > 57 → x ≥ 57 | Giết, mã 131072 |
| tay | 122 | x < 48 → x < 47 | Giết, abort overflow |
| tay | 115 | to_unix trả None | Giết, mã 268435448 |
