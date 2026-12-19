# Vướng mắc thư viện

## LB-1 Tên gói mới có thể làm gói KHÁC (kể cả std) không biên dịch được nếu gói kia có tên cục bộ trùng

- Ngày 2026-12-19, commit nền f5f04345.
- Muốn nạp gói bits cùng std. Tái hiện từ gốc kho trong thư mục mới, exit 1.

```sh
mkdir /tmp/lb1bits
cp lib/std/src/*.gt /tmp/lb1bits
echo 'ƒ one() → u64 ! ∅ { 1u64 }' >/tmp/lb1bits/bits.gt
target/debug/gritc check /tmp/lb1bits
```

```text
error[E0205]: biến `bits` che khuất tên cấp module (item, nhập hoặc prelude) cùng tên (D7: cấm shadowing)
   --> std.gt:736:3
```

- D7 (LANGUAGE_REFERENCE §18.4) thấy tên module-tệp toàn đồ thị. Thêm gói làm đổi API ngầm của mọi gói khác. Tác giả phải tránh tên cục bộ trùng tên gói đã biết.
- Cách vòng theo đặc tả là đổi tên thành bitops. Kiểm tra cùng toàn bộ thư viện trong lib_bitops.
- Đề xuất chỉ cho thấy module-tệp của gói ngoài qua đường dẫn hoặc giới hạn E0205 ở gói hiện tại và các gói nhập trực tiếp.
- Phân loại GIỚI HẠN ĐÃ BIẾT (thiết kế D7).

## LB-2 strutil::char_at — thiếu phép chuyển mã điểm sang char
- Ngày 2026-12-19, commit nền 63e23f9d.
- Muốn trả Option<char> từ mã điểm hợp lệ của decode_at.
- Tái hiện bằng `target/debug/gritc check /tmp/scalar.gt` (exit 1)
```gt
ƒ scalar(x: u32) → char ! ∅ { x as char }
```
```text
error[E0301]: không thể ép kiểu `u32` sang `char` bằng `as`
```
- LANGUAGE_REFERENCE mục ép kiểu cấm chiều này. STD_REFERENCE không có hàm dựng char từ mã điểm.
- Thử `target/debug/gritc check /tmp/convert.gt` (exit 1)
```gt
ƒ scalar(x: u32) → Option<char> ! ∅ { char::from_u32(x) }
```
```text
error[E0201]: tên `char` chưa được định nghĩa
```
- Đề xuất bổ sung phép chuyển u32 sang Option<char> kiểm miền Unicode scalar.
- Phân loại THIẾU TÍNH NĂNG.

## LB-3 datetime::format_iso_into — nối byte vào Vec cần hiệu ứng mem

- Ngày 2026-12-19, nền e374473e.
- Cần nối 20 byte ISO UTC vào Vec do người gọi cấp trong hàm khai báo `! ∅`.
- Lưu vào /tmp/date_push.gt và chạy `target/debug/gritc check /tmp/date_push.gt` (exit 1).

```gt
ƒ append<'a>(out: &!Vec<'a,u8>) ! ∅ { out.push(90u8); }
```

```text
error[E0801]: `date_push::append` khai báo hiệu ứng ∅ nhưng suy ra `mem` (lời gọi `push`)
```

- Thử đặt trước chỗ bằng `out.reserve(20usize);` thay lệnh push trong /tmp/date_reserve.gt. `target/debug/gritc check /tmp/date_reserve.gt` exit 1.

```text
error[E0801]: `date_reserve::append` khai báo hiệu ứng ∅ nhưng suy ra `mem` (lời gọi `reserve`)
```

- Prelude yêu cầu mem để tăng dung lượng. Lát ghi chỉ bao phủ chiều dài hiện có. Đã kiểm chữ ký `extend_from_slice` trong lib/std/src/std.gt, cũng yêu cầu mem.
- Đề xuất cho phép `! {mem}` ở hàm này và xác định cách báo năm ngoài 0000–9999. Nếu giữ ∅ cần API ghi vào bộ đệm có sẵn với chiều dài cố định.
- Phân loại GIỚI HẠN ĐÃ BIẾT.
