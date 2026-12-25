# table

Khai báo `table = { path = "../table" }` trong mục `[dependencies]` của gói cùng cấp.

Khai cột bằng `new(&a, &cols)`, false căn trái và true căn phải. Thêm lần lượt theo hàng bằng `text(&!t, s)` và `integer(&!t, n)` với n kiểu i64. Bảng sao chép nội dung. Độ rộng đếm điểm mã Unicode, kể cả dấu kết hợp.

`render_into(&t, sep, &!out)` nối các hàng vào Vec<u8>, bỏ dấu cách ASCII và tab cuối mỗi hàng rồi thêm LF. Dùng chuỗi rỗng để bỏ dấu ngăn cách. Ô và dấu ngăn cách chỉ nhận một dòng. Thao tác trả false và giữ nguyên đích nếu bảng không có cột, dữ liệu có CR/LF hoặc khi in thiếu ô.

Ví dụ chạy bằng `rig test` trong thư mục gói.

```grit
ƒ main() ! {mem, div} {
  a ≔ Arena::new();
  cols ≔ [false, true];
  μt ≔ table::new(&a, &cols);
  μout ≔ Vec::new(&a);
  ⎇ ¬table::text(&!t, "Hà") ∨ ¬table::integer(&!t, 12i64) { core::abort("cell") } ⇝ { }
  ⎇ ¬table::render_into(&t, "|", &!out) ∨ out.len() ≠ 7usize { core::abort("row") } ⇝ { }
  ⎇ table::text(&!t, "x\n") ∨ ¬table::integer(&!t, 1i64) { core::abort("newline") } ⇝ { }
  ⎇ table::render_into(&t, "", &!out) ∨ out.len() ≠ 7usize { core::abort("partial") } ⇝ { }
  ⎇ ¬table::text(&!t, "  ") ∨ ¬table::render_into(&t, "|", &!out) { core::abort("spaces") } ⇝ { }
  ⎇ out.len() ≠ 18usize ∨ out.as_slice()[16usize] ≠ 124u8 { core::abort("trim") } ⇝ { }
}
```
