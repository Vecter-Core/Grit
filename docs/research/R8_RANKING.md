# R8 — Hàm xếp hạng cho M8 (điều kiện dừng)

Trạng thái: **khảo sát xong, đang làm mẫu thử** (crate `crates/gt-rank`).

## 1. Khảo sát lại con số "555/1500 bị bác mà vẫn dừng" (ĐÃ KIỂM)

Tái lập: `cargo build --release -p gt-rank --examples && target/release/examples/termsurvey 1500 [số_mẫu_in] [strip]`.
Cùng bộ sinh (`loopgen`), cùng 8 đầu vào trong `0..25` như `term_oracle`.

| Cấu hình | bị bác mà vẫn dừng trên 8 đầu vào |
|---|---|
| Chương trình như sinh ra (bản build hiện tại) | 561 |
| Xoá mọi biến thể vòng lặp người viết (`strip`) | 484 |

Phân loại 561 (bản gốc): 306 chỉ E0702 trên chương trình có `↓` người viết; E0701 (không suy ra biến thể) 134 + nhiều tổ hợp; E0703 (đệ quy
thiếu `↓`) 25 + tổ hợp. Phần lớn E0702 là **biến thể người viết SAI** (bộ sinh cố ý viết `↓ 5`, `↓ i` khi `i` tăng, `↓ 30 - i` khi `i` giảm):
bác là ĐÚNG LUẬT, không phải mất chính xác. Xoá biến thể người viết làm 77 chương trình được nhận nhờ tự suy.

**"Dừng" ở đây chỉ là dừng trên 8 đầu vào không âm nhỏ**, không phải dừng với mọi đầu vào. Ví dụ #29:
`μi1 ≔ 1i64; ⟳ i1 > a2 { i1 ← i1 / 2i64; }` dừng với `a2 ≥ 0` nhưng lặp mãi với `a2 = -1` (`0 / 2 = 0 > -1`). Bác là đúng.
Vậy 555/561 là CẬN TRÊN của mất chính xác, không phải số thật.

## 2. Phát hiện ngữ nghĩa: "dừng vì abort" đang được tính là dừng (ĐÃ KIỂM bằng `gritc check`)

`ƒ entry(a: u8) → u8 ! ∅ { μi ≔ a; ⟳ i != 7u8 ↓ i { i ← i - 1u8; } i }` được nhận (green). Với `a = 3`, vòng chạy 3, 2, 1, 0 rồi
`0 - 1` tràn ⇒ abort. Biến thể `↓ i` "đúng" chỉ vì phép trừ có kiểm chặn dưới bằng 0. Nhất quán với định nghĩa "không có lần chạy vô hạn"
(abort là kết thúc; abort là việc của M7), nhưng là một lựa chọn ngữ nghĩa cần chủ dự án biết khi mở rộng phần TỰ SUY: nếu tự suy được
dùng cận kiểu, MỌI vòng làm một biến tăng/giảm đơn điệu có kiểm đều "dừng" (vd `⟳ i != a { i ← i + 2 }` với `i64` chạy ~2^63 vòng rồi abort).

## 3. Lớp thiếu chính xác thật (SUY LUẬN từ mẫu, cần đo)

- Điều kiện `!=` (vd `⟳ i != a { i ← i + 1 }`, `u32`, `i` từ 0): dừng với MỌI đầu vào, nhưng E0701 vì tự suy chỉ nhận `<, <=, >, >=`. Cần
  bất biến `i ≤ a` (zone của M7 mất nó do mở rộng) rồi biến thể `a − i`.
- Vòng có bước nhân/chia (`i ← i * 2`, `i ← i / 3`): cần biến thể không tuyến tính hoặc lập luận theo dấu.
- Đệ quy thiếu `↓` (E0703): luật ngôn ngữ hiện tại bắt buộc viết `↓` cho đệ quy — tự suy cho đệ quy là quyết định ngôn ngữ, không đụng.

## 4. Thiết kế mẫu thử (đang làm)

Đoán-rồi-kiểm, mọi bước do kernel quyết định, dùng lại bộ kiểm R1:
1. Biến bóng `g_x` chụp giá trị ở đầu vòng; ứng viên bất biến đoán thêm: từ điều kiện vòng (`x != y` ⇒ `x ≤ y`, `x ≥ y`), quan hệ
   `x ≤ g_x`, `x ≥ g_x`, `x = g_x`, và điều kiện vòng viết theo biến bóng ở các điểm cắt trong thân.
2. Houdini (R1) lọc ứng viên.
3. Ứng viên biến thể `f` (từ mọi so sánh trong điều kiện, kể cả `!=`): ở mọi cạnh lùi, kernel phải chứng minh `f(x) ≤ f(g) − 1` và `f(g) ≥ 0`.
4. Đo trên 1500 chương trình `strip`: số được nhận thêm; oracle: không chương trình nào được nhận mà cạn nhiên liệu, đầu vào trải cả số âm.
