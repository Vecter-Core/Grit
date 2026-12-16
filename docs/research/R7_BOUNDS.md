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
- Bước 3: xem §7.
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

## 7. Bước 3: cận tĩnh cho cả thân hàm qua vòng lồng nhau (ĐÃ KIỂM)

### 7.1 Cách tính (SUY LUẬN, chứng minh ngắn)

1. **Cận `M_L` của hàm xếp hạng ở đầu vòng `L`.** Sau Houdini, các bất biến còn giữ ở đầu `h_L` đúng ở MỌI lần tới `h_L`, kể cả lần vào.
   Với mỗi hàm xếp hạng qua được `f_i` (tối đa 6), tìm số nguyên `c` nhỏ nhất sao cho kernel chứng nhận `bất biến ∧ cận kiểu ⊢ f_i ≤ c`
   (nhân đôi rồi chia đôi; mỗi bước là một chứng chỉ Farkas kernel kiểm). `M_L = min_i c_i`. Mã: `Ck::rank_max`, trả về
   `HeadResult::max_at_head` khi bật `Options::rank_max` (mặc định TẮT, không đổi TCB: chỉ thêm truy vấn kernel).
2. **Cận mỗi lần vào.** Theo §2, `k ≤ f_i(lúc vào) + 1 ≤ M_L + 1` với mọi `i`; nếu `M_L < 0` thì `k = 0`. Gọi `B_L = max(M_L + 1, 0)`;
   mỗi lần vào `L` tới đầu `h_L` tối đa `B_L + 1` lần.
3. **Số lần vào.** Vòng = vòng tự nhiên của các cạnh lùi về cùng đầu. Kiểm CFG khả quy bằng cách tìm ngược từ nguồn cạnh lùi, không qua
   `h_L`: nếu chạm `bb0` thì `h_L` không trội nguồn, báo bất khả quy. Trong CFG khả quy, giữa hai lần tới đầu của vòng cha trực tiếp `P`
   liên tiếp, `L` được vào tối đa MỘT lần: hai lần vào tạo một chu trình qua `h_L` và một khối ngoài `L` mà không qua `h_P`; đầu `h'` của
   chu trình đó khác `h_L` (mọi cạnh lùi về `h_L` đã gộp vào `L`) nên vòng của `h'` bao `L` và nằm trong `P`, trái với `P` là cha trực
   tiếp. Vòng không có cha được vào tối đa một lần mỗi lần gọi. Suy ra `vào(L) ≤ Π_{A ⊋ L} (B_A + 1)`.
4. **Cận thân.** Số cạnh lùi trong MỘT lần gọi thân (không tính hàm được gọi) `≤ Σ_L vào(L) · B_L`. Mã: `body_bound` trong `rankbench`.

Với kiểu hẹp (u8/i8) mọi biến bị chặn nên cận là một HẰNG cho mỗi thân (chi phí ca xấu nhất). Cận theo tham số là bước sau.

### 7.2 Kết quả (3000 chương trình u8/i8, `GT_CONG=1`, 1203 chương trình R8 nhận)

Lệnh: `GT_CONG=1 GT_BOUND=1 GT_BOUND_MIN=1 GT_BOUND_STATIC=1 ./target/release/examples/rankbench 3000 strip narrow`
(log `/root/r7b3.log`; đối chứng `GT_STATIC_BREAK=1` đòi nửa cận: `/root/r7b3-break.log`; chỉ cận kiểu `GT_STATIC_NOINV=1`: `/root/r7b3-noinv.log`).

| Đo | Bất biến + cận kiểu | Chỉ cận kiểu |
|---|---|---|
| Thân có cận tĩnh | 7 218 / 7 218 (không thân nào thiếu cận hay bất khả quy) | 7 218 |
| Thân có cận ≤ 256 | 7 025 | 6 585 |
| Lần gọi thân có vòng đã chạy | 19 248 | 19 248 |
| **Vượt cận thân** | **0** | 0 |
| Vượt cận `M + 1` của một lần vào | **0** | 0 |
| Tổng cạnh lùi thật / tổng cận thân | 2 234 743 / 25 082 928 (8,9 %) | 2 234 743 / 209 085 488 (1,1 %) |
| Thân đã chạy vòng mà lần gọi tệ nhất đạt ĐÚNG cận | **242 / 1 203** (20 %) | 14 / 1 203 |
| Đối chứng nửa cận: vượt | 2 581 (bộ kiểm có tác dụng) | |
| Thời gian | 274,9 s | 271,8 s |

Ghi chú: số đo bước 1 và 2 ở trên chạy không có `GT_CONG`; với `GT_CONG=1` có 150 307 lần vào vòng và tỉ lệ bước 2 là
2 234 743 / 4 204 178 = 53,2 %, vẫn 0 vượt cận.

### 7.3 Nhận xét

- Bất biến đã quy nạp làm cận thân chặt hơn 8,3 lần so với chỉ dùng cận kiểu, và số thân mà cận ĐÚNG bằng ca tệ nhất quan sát được tăng
  từ 14 lên 242. Tỉ lệ tổng 8,9 % thấp vì đầu vào thử ngẫu nhiên hiếm khi chạm ca xấu nhất; 242 thân đạt đúng cận là bằng chứng cận
  không lỏng một cách hệ thống.
- Cận là hằng theo kiểu; với kiểu 32/64 bit cận hằng vô dụng. Bước 4 (cận theo tham số): xem §8.
- Không đổi TCB và không nằm trên đường biên dịch: chỉ đọc chứng chỉ R8 và thêm truy vấn kernel ngoài TCB, kernel kiểm lại.

## 8. Bước 4: cận theo tham số của hàm (ĐÃ KIỂM)

### 8.1 Cách tính (SUY LUẬN)

- **Tham số ổn định** (`gt_invcheck::stable_params`): local `1..=arg_count` không bao giờ là chỗ được gán (mọi phép chiếu), không bị mượn
  (mọi loại mượn) và không là đích lời gọi. Theo cú pháp MIR thì giá trị của nó ở MỌI điểm bằng giá trị lúc vào hàm. Bảo thủ: thiếu sót chỉ
  làm mất cận, không làm sai.
- **Mẫu** `T ∈ {p, p − q}` trên các tham số ổn định kiểu nguyên. Với mỗi hàm xếp hạng qua được `f_i` (tối đa 3) và mỗi mẫu, tìm `c` nhỏ
  nhất trong `[−1024, 1024]` sao cho kernel chứng nhận `bất biến ở đầu ∧ cận kiểu ⊢ f_i − T ≤ c` (chia đôi). Mỗi `g = T + c` thoả
  `f_i ≤ g` ở mọi lần tới đầu, nên mỗi lần vào đi tối đa `max(g + 1, 0)` cạnh lùi (§2). Mã: `Ck::rank_param`, trả
  `HeadResult::param_bounds` khi bật `Options::rank_param` (mặc định TẮT).
- **Cận mỗi lần vào**: `B_L(tham số) = max(min(M_L, min_j g_j(tham số)) + 1, 0)`. Lấy min với cận hằng `M_L` nên không bao giờ tệ hơn §7.
- **Cận thân** như §7.1: `Σ_L Π_{A ⊋ L}(B_A + 1) · B_L`, giờ là biểu thức (min, max, cộng, nhân) trên tham số. Vì tham số ổn định, mọi
  `B_A` là hằng trong một lần gọi nên phép ghép của §7.1 vẫn đúng.

### 8.2 Kết quả (3000 chương trình u8/i8, `GT_CONG=1`)

Lệnh: `GT_BOUND_PARAM=1 GT_CONG=1 GT_BOUND=1 GT_BOUND_MIN=1 GT_BOUND_STATIC=1 ./target/release/examples/rankbench 3000 strip narrow`
(log `/root/r7b4.log`; đối chứng `GT_PARAM_BREAK=1` đòi nửa cận: `/root/r7b4-break.log`). Bench tính cận thân theo tham số với giá trị
tham số thật của từng lần gọi rồi so với số cạnh lùi thật.

| Đo (trên 19 248 lần gọi thân có vòng) | Cận hằng (§7) | Cận theo tham số |
|---|---|---|
| **Vượt cận thân** | 0 | **0** |
| Vượt cận một lần vào | 0 | **0** |
| Tổng cạnh lùi thật / tổng cận | 2 234 743 / 25 082 928 (8,9 %) | 2 234 743 / 12 940 051 (**17,3 %**) |
| Lần gọi mà số cạnh lùi ĐÚNG bằng cận | 3 872 (20,1 %) | **5 538 (28,8 %)** |
| Đối chứng nửa cận: vượt | 2 581 | 3 338 (bộ kiểm có tác dụng) |
| Thời gian (cả hai bước) | 274,9 s | 379,0 s |

2 307 đầu vòng có ít nhất một cận theo tham số.

### 8.3 Nhận xét và bước tiếp

- Cận theo tham số chặt hơn cận hằng 1,94 lần trên tổng và đúng bằng chi phí thật ở 28,8 % lần gọi. Phần lỏng còn lại (SUY LUẬN): vòng
  thoát sớm phụ thuộc dữ liệu (`⊠`, `⏎`), mẫu chỉ có hệ số ±1, và phép nhân `Π (B_A + 1)` coi mọi lần lặp vòng ngoài đều vào vòng trong
  với cận lớn nhất (vòng trong kiểu `j < i` thực ra cho tổng tam giác `~n²/2`, cận cho `n²`).
- Thời gian thêm ~38 % (kernel được hỏi ~10 lần cho mỗi cặp hàm × mẫu). Chấp nhận được cho công cụ phân tích, chưa cho đường biên dịch.
- Bước tiếp có giá trị nhất cho R7 thật: (a) mẫu tổng quát hơn bằng LP thật (tìm hệ số tối ưu thay vì liệt kê mẫu), cần kernel hỗ trợ
  chứng chỉ cho bài toán tối ưu, tức là đổi TCB nên phải hỏi trước; (b) cận tổng tam giác cho vòng lồng phụ thuộc (tổng theo biến vòng
  ngoài thay vì nhân); (c) đưa cận vào ước lượng chi phí (số lệnh MIR × số lần chạy khối).
- Không đổi TCB, không nằm trên đường biên dịch.
