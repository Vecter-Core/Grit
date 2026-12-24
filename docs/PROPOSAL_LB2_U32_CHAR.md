# Đề xuất: chuyển mã điểm `u32` sang `char` (LB-2)

Trạng thái: **CHỜ chủ dự án quyết**. Chưa viết mã compiler.

## Bối cảnh
`char as u32` hợp lệ, `u32 as char` là `E0301` (LANGUAGE_REFERENCE §3.3) và không có hàm nào dựng `char` từ số.
Vì vậy `strutil::decode_at` chỉ trả `u32`, và chương trình Grit không tạo được `char` từ dữ liệu đọc vào
(`Text::push_char` không dùng được cho ký tự vừa giải mã).

Miền hợp lệ (Unicode scalar value): `0 ..= 0xD7FF` và `0xE000 ..= 0x10FFFF`.
Surrogate `0xD800 ..= 0xDFFF` và mọi giá trị trên `0x10FFFF` phải bị từ chối.

## Phương án

| | Dạng | Được | Mất |
|---|---|---|---|
| A | Hàm prelude `core::char_from_u32(x: u32) → Option<char> ! ∅` | Không cú pháp mới, không đổi nghĩa `as`, không abort | Một intrinsic mới, cần hợp đồng TCB |
| B | Cho phép `x as char`, hạ thành check lúc chạy (abort) hoặc `E0604` | Đối xứng với ép số | Đổi ngữ nghĩa; dữ liệu ngoài gây abort; M7 phải mô hình hoá miền có lỗ |
| C | Viết bằng Grit thuần trong std | Không đụng TCB | Không viết được: ngôn ngữ không có đường nào dựng `char` từ số. Dựng bảng theo từng khoảng literal không khả thi |

## Khuyến nghị: phương án A

```text
core::char_from_u32(x) = Some(c)   nếu x ≤ 0xD7FF hoặc 0xE000 ≤ x ≤ 0x10FFFF   (c as u32 == x)
                       = None      còn lại
```

- `as` giữ nguyên; `u32 as char` vẫn `E0301`, thông báo nên gợi ý hàm này.
- Phép kiểm nằm trong intrinsic, nên không nhánh nào tạo được `char` ngoài miền.
- `char` không phải kiểu hẹp hơn `u32` về bố trí; backend chỉ cần kiểm khoảng rồi giữ nguyên bit.

## Việc phải làm nếu duyệt (theo AGENTS.md, do người giữ compiler làm)
1. Hợp đồng TCB trong `docs/TCB_INTRINSICS.md` trước khi viết mã.
2. Khai báo trong `lib/core/prelude.gt`; hạ ở trình thông dịch MIR, backend LLVM và GLIR.
3. M7/M8: kết quả là `Option<char>` không ràng buộc thêm (không cần sự kiện mới).
4. Test: biên `0xD7FF`, `0xD800`, `0xDFFF`, `0xE000`, `0x10FFFF`, `0x110000`, `u32::MAX`; đối chiếu `char::from_u32` của Rust
   trên toàn bộ miền có ý nghĩa; `tests/fail` giữ `u32 as char` là `E0301`.
5. Đột biến: nới từng cận một đơn vị phải làm đỏ test.

## Câu hỏi cho chủ dự án
Duyệt phương án A? Nếu duyệt, tên hàm là `core::char_from_u32` hay một phương thức `u32::to_char`?
