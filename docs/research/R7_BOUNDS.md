# R7 — Cận số vòng lặp từ hàm xếp hạng R8 (bước 1)

Trạng thái: **ĐÃ KIỂM** (đo trên VPS, 2026-12-16). Mã nghiên cứu, không nằm trên đường biên dịch.

## 1. Câu hỏi

R8 chứng nhận, cho mỗi đầu vòng `h`, một hàm tuyến tính `f` trên các local sao cho trên mọi cạnh lùi vào `h`:
`f(hiện tại) ≤ f(bóng) − 1` và `0 ≤ f(bóng)`, với `bóng` = giá trị các local ở lần tới `h` ngay trước. Chứng chỉ đó có cho luôn một
**cận số vòng lặp** (nền của R7, cận chi phí runtime) không, và cận có khít không?

## 2. Định lý (SUY LUẬN, ngắn)

Gọi `v₀` = `f` lúc VÀO vòng (tới `h` không qua cạnh lùi), `k` = số lần đi cạnh lùi về `h` trước khi rời vòng. Giá trị `f` ở các lần tới
`h` là `v₀ > v₁ > … > v_k` (mỗi bước giảm ≥ 1), và `v₀ … v_{k−1} ≥ 0` (điều kiện bóng). Nên `v_{k−1} ≥ 0` và `v_{k−1} ≤ v₀ − (k − 1)`
⇒ **`k ≤ v₀ + 1`** khi `k ≥ 1`; và `k ≥ 1` kéo theo `v₀ ≥ 0`. Cận là một biểu thức tuyến tính trên giá trị local lúc vào vòng, không
cần thêm chứng minh nào ngoài chứng chỉ R8 đã có.

## 3. Cách kiểm (bằng chạy thật)

- `gt-mir::interp`: thêm `loop_trace` (khoá thân → đầu vòng → nguồn cạnh lùi) và `loop_log` (mỗi lần vào vòng: giá trị local lúc vào,
  số lần đi cạnh lùi). Mặc định rỗng: không đổi hành vi, không tốn gì (test `gt-mir` qua).
- `rankbench` với `GT_BOUND=1`: với mọi chương trình R8 nhận, lấy hàm xếp hạng đã chứng nhận và nguồn cạnh lùi (cùng định nghĩa RPO với
  bộ kiểm), chạy 16 đầu vào, với mỗi lần vào vòng tính `v₀ = f(local lúc vào)` và kiểm `k = 0 ∨ (v₀ ≥ 0 ∧ k ≤ v₀ + 1)`.
- Đối chứng `GT_BOUND_BREAK=1`: đòi cận sai `k ≤ v₀ / 2`.

Lệnh: `GT_BOUND=1 ./target/release/examples/rankbench 3000 strip narrow` (log `/root/r7-bound.log`, đối chứng `/root/r7-break.log`).

## 4. Kết quả (3000 chương trình u8/i8, 1182 chương trình R8 nhận)

| Đo | Giá trị |
|---|---|
| Lần vào vòng được ghi | 146 049 |
| f lúc vào không tính được | 0 |
| **Vượt cận `f + 1`** | **0** |
| Đối chứng (`k ≤ f/2`): vượt cận | 32 040 (bộ kiểm có tác dụng) |
| Tổng số vòng thật / tổng cận `f + 1` (lần vào có `f ≥ 0`) | 2 210 595 / 5 212 285 = **42,4 %** |
| Lần vào mà cận khít tuyệt đối (`k = f + 1`) | 9 159 (6,3 %) |
| Thời gian | 253,5 s (so 235 s không ghi) |

## 5. Nhận xét và bước tiếp

- Cận đúng trên mọi lần vào vòng đo được và có giá trị thực dụng: trung bình chỉ gấp ~2,4 lần số vòng thật. Độ lỏng chủ yếu do R8 chọn
  ứng viên ĐẦU TIÊN qua được (ví dụ `max_kiểu − x` thay cho `a − x`), không do định lý.
- Bước 2: xem §6.
- Bước 3 (đề xuất): cận cho cả thân hàm = tổng/tích theo cây vòng lồng nhau (vòng trong: cận theo `f` lúc vào vòng trong, lấy cận trên
  bằng khoảng M7 của biến ở đầu vòng ngoài). Đây là phần còn thiếu để có "cận chi phí runtime" tĩnh của R7.
- Chưa đưa vào trình biên dịch; không đổi TCB (chỉ đọc chứng chỉ R8).

## 6. Bước 2: lấy min trên MỌI hàm xếp hạng qua được (ĐÃ KIỂM)

Bộ kiểm R8 vốn đã thử MỌI ứng viên trên mọi cạnh lùi; chỉ là trước đây chỉ trả về ứng viên đầu tiên. Nay `HeadResult::ranks` trả mọi
ứng viên qua được. Mỗi ứng viên cho một cận hợp lệ, nên `min_i (f_i(lúc vào)) + 1` cũng là cận hợp lệ (cận tĩnh = min của các biểu
thức tuyến tính). Ứng viên nhắc tới local chưa khởi tạo lúc vào vòng thì không cho cận và bị bỏ qua.

Lệnh: `GT_BOUND=1 GT_BOUND_MIN=1 ./target/release/examples/rankbench 3000 strip narrow` (log `/root/r7-min.log`).

| Đo | Bước 1 (ứng viên đầu) | Bước 2 (min) |
|---|---|---|
| Lần vào vòng | 146 049 | 146 049 |
| Vượt cận | 0 | **0** |
| Tổng cận `f + 1` | 5 212 285 | 4 398 681 |
| Số vòng thật / cận | 42,4 % | **50,3 %** |
| Cận khít tuyệt đối | 9 159 | 9 191 |

Phần lỏng còn lại (SUY LUẬN, chưa đo riêng): vòng thoát sớm bằng `⏎`/`⊠`/`⊡` hoặc bước tăng có điều kiện, nơi số vòng thật phụ thuộc
dữ liệu; và vòng chỉ có ứng viên theo cận kiểu (`max − x`). Cận tĩnh tốt hơn cần hàm xếp hạng theo khúc (xem R8 §10) hoặc tổng hợp
ứng viên từ điều kiện thoát, chưa làm.
