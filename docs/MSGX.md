# MSGX — Rà thông báo lỗi ngày 2026-12-24

Trong `tests/fail/*.gt`, nhóm theo mã đầu tiên khớp `// expect: fail (E\d+)`, lấy tệp đầu theo tên trong mỗi nhóm. Sắp 52 mã tăng dần rồi lấy 30 vị trí `round(i * 51 / 29)` với `i` từ 0 đến 29. Cả 30 lần chạy `target/debug/gritc check --json <tệp>` đều trả mã 1 và có chẩn đoán đúng mã mong đợi.

## Các thông báo cần gợi ý cụ thể hơn

Cột giữa trích trường `message`. Cột cuối giữ đề xuất ban đầu cho từng mẫu.

**MSGX2 · 2026-12-24** đã thêm ghi chú cho E0101, E0201, E0307, E0312, E0317, E0402, E0403, E0405, E0502, E0604, E0902 và E1203. E0703 nằm ngoài phạm vi gói này.

`gritc check --json` trả gợi ý trong `notes`. LSP hiển thị ghi chú sau thông báo chính. Khi thiếu dữ kiện, trình biên dịch giữ nguyên thông báo cũ. Chẳng hạn, E0604 nêu giới hạn khi toán hạng MIR là hằng nguyên. E1203 chỉ gợi ý cho các chữ Cyrillic có đối ứng Latin đã liệt kê trong lexer. Mỗi mã có một mẫu nhận gợi ý và một mẫu đối chứng trong `crates/gt-driver/tests/msgx2.rs`.

| Mẫu | Thông báo hiện tại | Đề xuất |
|---|---|---|
| `E0101_alias_glued_to_unicode.gt` | bí danh ASCII '\…' không tồn tại (bảng: docs/spec/symbols.md) | Tách bí danh khỏi định danh bằng khoảng trắng, viết `\if đúng`. |
| `E0201_loop_var_in_own_invariant.gt` | tên `i` chưa được định nghĩa | Biến lặp `i` chỉ có trong thân vòng. Trong `⋈`, dùng biến đã khai báo trước vòng hoặc bỏ bất biến thừa. |
| `E0307_last_if_without_else.gt` | thiếu đường trả về: có đường chạy tới cuối thân hàm mà không `⏎` một giá trị kiểu `i32` (khối kết thúc bằng `;` không trả giá trị) | Khi cả hai điều kiện sai, hàm vẫn cần trả về `i32`. Thêm biểu thức đuôi sau hai nhánh. |
| `E0312_array_growth.gt` | đệ quy đa hình: `E0312_array_growth::f` sinh instance lồng sâu hơn 64 mức (vô hạn instance) | Mỗi lần gọi `f([x])` lại bọc thêm một lớp mảng. Giữ nguyên kiểu đối số qua các lần gọi và bảo đảm có điểm dừng. |
| `E0317_doubling_chain.gt` | chương trình sinh quá 10000 instance sau đơn hình hoá (bùng nổ tổ hợp kiểu) | Mỗi tầng nhân đôi số kiểu bằng `u8` và `u16`. Dùng chung kiểu nếu có thể hoặc giảm số tầng generic. |
| `E0402_array_elements_conservative.gt` | hai khoản mượn duy nhất `&!` chồng nhau trên `a`: khoản mượn trước còn được dùng về sau | Trình kiểm mượn coi các chỉ số của cùng mảng có thể chồng nhau. Ghi qua `p` xong rồi mới tạo `q`. |
| `E0403_array_element_shared_whole_unique.gt` | mượn duy nhất `&!` `a` trong khi còn khoản mượn chung `&` đang được dùng về sau | Dùng xong `r` trước khi mượn độc quyền cả mảng, hoặc sao chép giá trị `a[0]` trước. |
| `E0405_alloc_in_loop_outer_ref.gt` | tham chiếu thoát khỏi Arena `a`: Arena bị drop/hết phạm vi trong khi tham chiếu cấp từ nó còn được dùng | Arena bị huỷ cuối mỗi lượt. Đưa Arena ra ngoài vòng hoặc chép số nguyên ra trước khi hết lượt. |
| `E0502_colx_level_with_two_arguments.gt` | cấp khoá của `Mutex` phải là một kiểu cụ thể có thuộc tính `#level("n")` (không phải tham số kiểu) | Thuộc tính `#level` chỉ nhận một đối số. Chọn một cấp cho `La`, ví dụ `#level("1")`. |
| `E0604_narrow_const.gt` | phép ép kiểu luôn làm mất thông tin | 300 vượt giới hạn 255 của `u8`. Dùng kiểu rộng hơn như `u16` cho kết quả hoặc chọn giá trị vừa kiểu. |
| `E0703_const_cycle_through_drop.gt` | `E0703_const_cycle_through_drop::C` thuộc một chu trình khởi tạo/đọc (từ thân của nó tới được chính nó qua hàm hoặc `□`/`■` khác): không có biến thể để chứng minh dừng | Nêu đường phụ thuộc qua destructor. Khi khởi tạo `C`, huỷ `Bomb` gọi `drop` và đọc lại `C`. Bỏ lần đọc đó. |
| `E0902_exists_over_range_value.gt` | nghĩa vụ không kiểm được lúc chạy mà chưa chứng minh được: lượng từ không có biên số nguyên `a..b` | Viết trực tiếp khoảng với hai biên nguyên trong lượng từ thay cho biến `r` kiểu Range. |
| `E1203_homoglyph.gt` | định danh trộn nhiều bảng chữ hoặc dùng chữ biến thể (nghi homoglyph) | Chỉ rõ chữ Cyrillic U+0430 trong tên khai báo. Đổi thành chữ Latin U+0061 để khớp với `xa`. |

## Các mẫu còn lại đã nêu cách sửa hoặc chỉ rõ thao tác cần đổi

- `E0203_private_item.gt`
- `E0205_shadow_loop_var.gt`
- `E0302_implicit_cast.gt`
- `E0304_duplicate_field.gt`
- `E0308_assign_immutable.gt`
- `E0310_as_argument.gt`
- `E0314_never_array_element.gt`
- `E0315_alias_field.gt`
- `E0319_f32_literal.gt`
- `E0407_array_element.gt`
- `E0503_atomic_method_as_value.gt`
- `E0602_const_div_zero.gt`
- `E0702_const_loop_call.gt`
- `E0802_impl_different_effect.gt`
- `E1002_impl_member_detach.gt`
- `E1201_bidi.gt`
- `E1401_after_many_unused_allow_notes.gt`
