# datetime

Lịch Gregory mở rộng từ năm −1 000 000 đến 1 000 000, có năm 0. Mọi hàm thuần, không đọc đồng hồ. UTC dùng ngày dài 86 400 giây.

```gt
ƒ epoch_ok() → bool ! ∅ {
  datetime::parse_iso("1970-01-01") == datetime::from_unix(0i64)
}
```

Tạo ngày bằng `Date::new(y,m,d)`, tạo thời điểm bằng `DateTime::new(day_,h,mi,s)`. Cả hai trả Option và giữ trường riêng. Đọc ngày qua year, month, day và thời điểm qua date, hour, minute, second. Date hỗ trợ Copy, Eq và Ord.

- `is_leap` áp dụng cho mọi năm i64. `days_in_month` kiểm cả miền năm và tháng.
- `days_from_civil` và `civil_from_days` dùng mốc 1970-01-01 theo thuật toán Howard Hinnant. `weekday` đánh số từ thứ Hai (0). `diff_days(a,b)` tính a trừ b. `add_days` trả None nếu vượt miền.
- `from_unix` và `to_unix` dùng giây có dấu. Giây −1 ứng với 1969-12-31T23:59:59Z.
- `parse_iso` chỉ nhận YYYY-MM-DD (nửa đêm) hoặc YYYY-MM-DDTHH:MM:SSZ với chữ số ASCII. Chưa có `format_iso_into` do LB-3 trong docs/LIB_BLOCKERS.md.

## Kiểm thử

`lib_datetime.rs` đối chiếu mô hình Rust đếm từ đầu năm theo chu kỳ 400 năm với MIR và exe LLVM. Hạt 371, 32 chương trình, 23 chuỗi sai khác nhau. Mỗi đột biến dưới đây làm exe trả 1 thay vì 0, Cargo thoát 101. Công cụ mut_std.py cố định đường dẫn lib/std/src.

| Nguồn | Thay đổi | Kết quả |
|---|---|---|
| tay | Chia hết cho 401 thay 400 khi xét nhuận | Giết |
| tay | d < n thay d ≤ n | Giết |
| tay | Trừ 719467 khi tính số ngày | Giết |
| tay | Cộng 719469 khi đổi ngược | Giết |
| tay | Dịch thứ thêm 4 thay 3 | Giết |
| tay | Đảo điều kiện phần dư khi đổi giây âm | Giết |
