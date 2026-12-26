# Các gói thư viện Grit

Bảng liệt kê các thư mục có `rig.toml`. Compiler nạp riêng prelude trong `core`. Cột cuối cộng hàm tự do công khai và phương thức có thân, kể cả từng bản cài trait. Các tệp test nằm trong [gt-driver](../crates/gt-driver/tests/).

| Gói | Chức năng | Phụ thuộc trực tiếp | Test Rust | Hàm công khai |
|---|---|---|---|---:|
| args | Đọc cờ và đối số dòng lệnh | std | lib_all_packages.rs | 5 |
| bigint | Số nguyên lớn không dấu | std | lib_bigint.rs | 11 |
| bitops | Ghép, tách và thao tác bit | — | lib_bitops.rs | 19 |
| checksum | CRC32, CRC32C và Adler-32 | — | lib_checksum.rs | 6 |
| collections | Deque, heap và bảng ánh xạ có thứ tự | std | lib_collections.rs, lib_sortedmap.rs, lib_logstat.rs | 34 |
| csv | Đọc và ghi bảng CSV UTF-8 | std | lib_csv.rs, lib_logstat.rs | 10 |
| datetime | Lịch Gregory, giây Unix và đọc ISO UTC | — | lib_datetime.rs, lib_logstat.rs | 21 |
| encoding | Mã hóa và giải mã hex, Base64 | — | lib_encoding.rs | 8 |
| glob | So tên theo mẫu Unicode | std | lib_glob.rs | 1 |
| gritlex | Tách token Grit và kiểm UTF-8 | std | lib_all_packages.rs | 14 |
| hashes | SHA-256 và FNV-1a | bitops | lib_hashes.rs | 7 |
| intmath | Căn, logarit, ƯCLN, BCNN và chia làm tròn lên trên số nguyên | std | lib_intmath.rs | 15 |
| json | Đọc, truy vấn và ghi JSON | std | lib_json.rs | 14 |
| numfmt | Định dạng số nguyên và số thực thập phân cố định | std | lib_numfmt.rs, lib_logstat.rs | 5 |
| random | SplitMix64, PCG32 và xáo trộn | bitops | lib_random.rs | 8 |
| std | So sánh, chuyển đổi số, chuỗi và cấu trúc dữ liệu | — | std_lib.rs, std2_lib.rs, std_slab.rs, std_bufout.rs, std_f64_fmt.rs, std_f64_parse.rs | 152 |
| strutil | Tìm, tách từ theo khoảng trắng ASCII, ghép chuỗi và đọc UTF-8 | std | lib_strutil.rs, lib_logstat.rs | 19 |
| table | Căn cột văn bản Unicode | std | lib_table.rs | 4 |
| toml | Đọc bảng TOML và tra giá trị theo đường dẫn | std, json | lib_all_packages.rs | 10 |

## Dùng gói

Ví dụ để dùng `json` từ một gói cùng cấp, thêm dòng sau vào bảng `[dependencies]` trong `rig.toml`. Đường dẫn tính từ thư mục chứa tệp này.

```toml
[dependencies]
json = { path = "../json" }
```

Chạy `rig check` tại thư mục gói gọi.

## Tránh E0205

Đặt tên gói trùng tên module chính và tên tệp `src/<gói>.gt`. D7 cấm biến và tham số che tên module trong toàn đồ thị. Kiểm tra cả các tệp phụ và tên cục bộ ở gói cũ trước khi chọn tên mới. Dùng hậu tố `_` cho tên dễ trùng, chẳng hạn `bits_`. Xem [LB-1](../docs/LIB_BLOCKERS.md) trong sổ vướng mắc ngôn ngữ.

Test `lib_all_packages.rs` tự tìm các gói. Khi thêm gói, bổ sung lời gọi công khai và giá trị kỳ vọng tính bằng Rust trong test này. Từ gốc kho chạy `cargo test -p gt-driver --features llvm --test lib_all_packages -- --test-threads=2` để kiểm tra cả MIR và exe.
