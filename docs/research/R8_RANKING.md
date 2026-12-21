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

## 4. Mẫu thử (ĐÃ CÀI, nhánh `research/open-problems`)

Đoán-rồi-kiểm; mọi bước chấp nhận do kernel Farkas quyết định, dùng lại bộ kiểm R1 (`gt-invcheck`):

- `gt_invcheck::check_body_term(body, ứng viên bất biến, ứng viên xếp hạng, opts)`:
  - **Đầu vòng** = đích của cạnh lùi theo RPO từ `bb0` (`rpo[h] ≤ rpo[u]`); luôn là điểm cắt.
  - **Biến bóng** `Var(GHOST_BASE + (h << 12) + l)`: ở đầu mỗi vùng bắt đầu tại `h`, `g_h := x` (cùng phiên bản SSA); ở điểm cắt khác là
    biến mới, chỉ bị ràng buộc bởi ứng viên đã qua Houdini. Ứng viên ở `h` không được nhắc biến bóng của chính `h` (bị lọc).
  - Ở mỗi **cạnh lùi** `u → h` (lượt cuối), ứng viên `f` sống khi kernel chứng minh `f(x) ≤ f(g_h) − 1` **và** `f(g_h) ≥ 0`.
  - Vòng `h` "dừng" khi có ít nhất một `f` qua MỌI cạnh lùi vào `h`. Bỏ cuộc ở bất kỳ đâu ⇒ không vòng nào dừng (fail-closed).
- `gt_rank::guess(body)` (KHÔNG tin cậy): nguyên tử = mọi so sánh `a ⋈ b` trong thân vòng (thay bản sao tạm); bất biến `a ≤ b`, `b ≤ a`;
  xếp hạng `b − a`, `a − b`, `x − min(T)`, `max(T) − x` cho biến người viết bị gán trong vòng; trong thân: `x ≤ g_x`, `g_x ≤ x`,
  `f(x) ≤ f(g)`, `f(x) ≤ f(g) − 1`. Ghép với ứng viên M7 (`DomainQuery::block_candidates`).
- Bổ sung vào bộ kiểm (phần tin cậy, dùng chung với R1): chia/dư **có dấu** cho hằng `k > 0` khi kernel chứng minh số bị chia `≥ 0`
  trên đường (khi đó chia cắt về 0 = chia sàn). R1 không đổi: 355/362, 47.556 truy vấn.

## 5. Lập luận đúng đắn

Giả sử một thực thi vô hạn (lời gọi hàm coi như dừng; đệ quy do M8 xử lý riêng). Gọi `H` là tập khối thăm vô hạn lần, `h*` là khối có
chỉ số RPO nhỏ nhất trong `H`. Từ một lúc, thực thi ở hẳn trong `H`, nên mọi lần tới `h*` đều qua cạnh `u → h*` với `rpo[u] ≥ rpo[h*]`
— cạnh lùi. Biến bóng giữ giá trị ở lần tới `h*` trước; bất biến có biến bóng là bất biến quy nạp của chương trình đã gắn `g_h := x`
(Houdini, như R1). Vậy mỗi lần `f` giảm ít nhất 1 và luôn ≥ 0: dãy số nguyên giảm ngặt bị chặn dưới, mâu thuẫn. Lập luận đúng với MỌI thứ
tự khối và cả CFG không khả quy (mọi chu trình đều chứa cạnh lùi). Giá trị biến luôn nằm trong kiểu (phép kiểm tràn abort), nên dùng cận
kiểu làm cận dưới là đúng: vòng như `⟳ i != 7u8 { i ← i - 1u8; }` dừng thật (bằng abort), giống cách M8 hiện tính.

## 6. Kết quả đo (ĐÃ KIỂM trên VPS, `cargo run --release -p gt-rank --example rankbench -- N strip narrow`)

Chương trình của bộ sinh `term_oracle`, biến thể vòng người viết bị xoá (`strip`), kiểu đổi thành `u8`/`i8` (`narrow`, hằng của bộ sinh
< 20) để vòng chạy tới biên kiểu vẫn nằm gọn trong nhiên liệu 2.000.000 bước ⇒ "cạn nhiên liệu" ở đây gần như chắc chắn là lặp vô hạn
thật. 16 đầu vào phủ toàn miền `u8`/`i8` mỗi chương trình. R8 không xét chương trình có đệ quy.

| Chạy | Chương trình | Có đệ quy | M8 nhận | R8 nhận | R8 nhận, M8 bác | M8 nhận, R8 bác | Cả hai bác mà dừng trên thử | **R8 nhận mà cạn nhiên liệu** |
|---|---|---|---|---|---|---|---|---|
| 1500, trước chia có dấu | 1500 | 674 | 387 | 532 | 238 | 27 | 87 | **0** |
| 3000, trước chia có dấu | 3000 | 1350 | 795 | 1071 | 492 | 54 | 164 | **0** |
| 3000, có chia có dấu | 3000 | 1350 | 795 | **1120** | **509** | 22 | 147 | **0** |

- Trong 1650 chương trình không đệ quy, R8 chứng nhận 1120 (67,9 %).
- 54 ca "M8 nhận mà cạn nhiên liệu" đều là `r(n: u8)` đệ quy sâu > 200: giới hạn độ sâu của bộ thông dịch (`interp.rs`, 201 khung),
  không phải M8 sai (đã soát cả 54).
- Giữ biến thể người viết (`narrow`, không `strip`, 1500): M8 nhận 310 (biến thể sai cố ý ⇒ E0702), R8 vẫn nhận 532 (R8 bỏ qua biến thể
  người viết).
- Kiểu gốc 32/64 bit (`strip`, 1500): 82 chương trình R8 nhận mà cạn nhiên liệu 300.000 bước — đều là vòng dừng bằng abort ở biên kiểu
  sau ~2^31 bước (vd `⟳ i1 != 6u32 { i1 ← i1 + 2u32 }` từ 12); M8 cũng có 11 ca như vậy. Vì thế oracle thật là bản `narrow`.
- Thời gian: 3000 chương trình (gồm M8, R8, chạy thử) 233 giây.

## 7. Còn thiếu / việc tiếp

1. 22 chương trình M8 nhận mà R8 bác, 147 chương trình cả hai bác mà dừng trên thử: phân loại tiếp (dự đoán: vòng có `∨` trong điều kiện,
   xếp hạng từ điển cho vòng lồng, biến bị gán trong nhánh).
2. Xếp hạng **từ điển** (vòng lồng dùng chung biến) và tổng hợp hệ số bằng LP (Podelski–Rybalchenko 2004) thay vì chỉ đoán mẫu.
3. Đưa vào M8 (CẦN DUYỆT): R8 chỉ là đường chấp nhận THÊM — khi M8 báo E0701 cho một vòng mà R8 chứng nhận được, bỏ lỗi đó. Không đổi
   ngữ nghĩa ngôn ngữ, không đổi chương trình đang được nhận.
4. Câu hỏi ngữ nghĩa cho anh: "dừng bằng abort ở biên kiểu" có được tính là dừng không (M8 hiện tính, R8 theo M8).

## 8. Bước 2: đường không khả thi (2026-12-15) — ĐÃ KIỂM

**Phân loại 22 chương trình "M8 nhận, R8 bác".** Gần như tất cả là vòng KHÔNG BAO GIỜ vào (vd `μi1 ≔ 19u8; ⟳ i1 <= 14u8 { i1 ← a0; }`) hoặc vòng
trong nằm ở thân không tới được. M8 nhận nhờ M7 chứng minh cạnh lùi không tới được. R8 đòi hàm xếp hạng giảm trên MỌI cạnh lùi, kể cả cạnh chết.

**Nguyên nhân kỹ thuật.** `entails` chỉ giữ giả thiết nối (qua biến) với biến của mục tiêu. Mâu thuẫn của đường (`i1₀ ≥ 15 ∧ i1₀ ≤ 14`) nằm ở
nhóm biến khác mục tiêu (`a0`), nên bị bỏ. Hệ quả kép: Houdini loại cả ứng viên bất biến ở đầu vòng (vd `i1 ≥ 15`), và cạnh lùi trông như khả thi.

**Sửa.** `Ck::dead(cons)`: hỏi kernel `cons ⊢ False` với TOÀN BỘ giả thiết (không lọc), chỉ gọi khi một mục tiêu đã thất bại (lười, có cache).
Dùng ở 3 chỗ: `check_cut` (Houdini), `Assert` ở lượt cuối, `check_rf` (cạnh lùi). Bật/tắt bằng `Options::dead_paths` (mặc định bật; rankbench:
`GT_NODEAD=1` để tắt).

**Lập luận đúng.** Giả thiết là bất biến quy nạp + điều kiện đường; kernel chấp nhận chứng chỉ Farkas cho `False` ⇒ không trạng thái thật nào đi
qua đường đó. Houdini: mục tiêu đúng rỗng trên đường không khả thi, điểm bất động vẫn quy nạp. Dừng: lập luận ở §2 chỉ xét cạnh lùi được đi vô hạn
lần; cạnh không bao giờ được đi không cần giảm.

**Kết quả (rankbench 3000 strip narrow, cùng hạt giống, 235 s).**

| | trước | sau |
|---|---|---|
| R8 nhận | 1120 | 1182 |
| R8 nhận, M8 bác | 509 | 549 |
| M8 nhận, R8 bác | 22 | 0 |
| cả hai bác, không đệ quy, dừng trên thử | 147 | 107 |
| R8 nhận mà cạn nhiên liệu (nhận sai) | 0 | 0 |

R8 giờ nhận MỌI chương trình M8 nhận trong mẫu (R8 ⊇ M8 trên 3000 chương trình), và thêm 549.

**Hồi quy R1.** invbench `tests/pass`: xác nhận 356/362 (trước 355), test gt-invcheck và gt-rank qua, clippy sạch.

**Còn lại (CHƯA KIỂM).** 107 chương trình cả hai bác mà dừng trên thử: cần phân loại (dự đoán: bước nhân/chia, gán từ đầu vào, vòng lồng cần
xếp hạng từ điển, điều kiện `∨`). Chi phí riêng của `dead` chưa đo tách.

## 9. Bước 3: bất biến đồng dư và mặt cắt nguyên (2026-12-16) — ĐÃ KIỂM

**Phân loại 107 chương trình "cả hai bác mà dừng trên thử"** (đếm theo mẫu chữ, một chương trình có thể thuộc nhiều nhóm):

| nhóm | số | vì sao R8 bác |
|---|---|---|
| có phép cộng vòng `+%` | 54 | dừng nhờ số học mô-đun 2⁸ (đi vòng rồi chạm giá trị thoát); hàm xếp hạng tuyến tính không đủ |
| có `⎇ x == c { ⊡; }` (tiếp tục khi bằng) | 41 (31 không có `+%`) | `x` không bao giờ bằng `c` vì lý do ĐỒNG DƯ (vd `x` chẵn, `c = 3`); bất biến tuyến tính không nói được |
| có phép chia | 26 | nhiều chương trình KHÔNG dừng với đầu vào mà oracle không thử (vd `⟳ i ≥ a0 { i ← i / 3 }` với `a0 = 0`) |
| `⎇ a0 < 3 { … }` (tiến chỉ trong một nhánh) | 12 | cần tách ca |
| có `∨` | 11 | |

Hệ quả: oracle "dừng trên 16 đầu vào thử" ĐẾM CẢ chương trình không dừng thật; con số 107 là cận trên của số bỏ sót, không phải số bỏ sót.

**Thay đổi.**
1. Kernel (`gt-kernel`, TCB): thêm `CaseCert::Cuts` — chứng minh mặt cắt Chvátal–Gomory. Mỗi mặt cắt là tổ hợp Farkas không âm trên ràng
   buộc của ca và các mặt cắt trước nó; mọi hệ số biến chia hết cho `g ≥ 2`; hàng mới = hệ số/g, hằng làm tròn lên. Đúng vì mọi biến của kernel
   nhận giá trị nguyên (kể cả `Key::Opaque`, là tích số nguyên). `find_cert` KHÔNG đổi; `find_cert_int` mới chỉ được gọi khi bật.
   Bộ tìm (ngoài TCB): Fourier–Motzkin có làm chặt, ưu tiên khử biến có mọi hệ số ±1 (khử chính xác trên số nguyên). Mã hoá chứng chỉ cũ không đổi.
2. gt-invcheck: ứng viên đồng dư `t ≡ r (mod m)`. Là giả thiết: `t = m·q + r` với `q` mới. Là mục tiêu: với MỖI `s ≠ r` trong `[0, m)`,
   kernel bác `giả thiết ∧ t = m·q + s`. Bật bằng `Options::int_cuts` (mặc định TẮT ⇒ R1 không đổi).
3. gt-rank: mô-đun = |hằng| của phép cộng/trừ trong thân vòng (2..8), mọi số dư, cho mọi biến bị gán; bật bằng `CONG_ON`.

**Kết quả (rankbench 3000 strip narrow, `GT_CONG=1`, 272 s, trước 235 s).**

| | bước 2 | bước 3 |
|---|---|---|
| R8 nhận | 1182 | 1203 |
| R8 nhận, M8 bác | 549 | 570 |
| M8 nhận, R8 bác | 0 | 0 |
| cả hai bác, không đệ quy, dừng trên thử | 107 | 86 |
| R8 nhận mà cạn nhiên liệu (nhận sai) | 0 | 0 |

**Đối chứng.** `GT_BREAK_CONG=1` (mục tiêu đồng dư chỉ loại số dư `r+1`, bỏ các số dư khác): bộ đo bắt 54 chương trình nhận sai.
Kernel: test vét cạn 3000 hệ ngẫu nhiên 3 biến trong hộp [−6, 6] — mọi chứng chỉ mặt cắt được nhận đều đúng là vô nghiệm nguyên; test chứng chỉ
bị sửa (ước sai, ước 1, hệ số âm, chỉ số ngoài) đều bị từ chối.

**Khuyến nghị.** Mặt cắt nguyên là thay đổi TCB: nhỏ (≈40 dòng kiểm), nhưng cần người dùng duyệt trước khi đưa vào main. Còn lại: phép cộng vòng
(cần hàm xếp hạng mô-đun hoặc lập luận "chu trình đi qua mọi giá trị") và tách ca theo nhánh — CHƯA KIỂM.

## 10. Vòng lặp dùng số học bao (`+%`): phân tích, chưa làm (2026-12-16)

Trạng thái: **SUY LUẬN** cho phần lý thuyết; số đếm dưới đây là **ĐÃ KIỂM** (đếm trên `/root/rank-cong.log`, 86 chương trình cả hai bác sau §9).

- 52/86 chương trình còn lại có `+%`/`-%`. Theo điều kiện vòng của biến bị bao: `!=` 24 (17 không có `⏎` trong thân, 5 có, 2 ghép),
  `>`/`>=` 20, `<`/`<=` 7, còn lại ghép.
- Mô hình hiện tại (`gt-invcheck::rhs_int`): phép bao chỉ chính xác khi chứng minh được kết quả trong kiểu; ngược lại biến mới bị
  HAVOC. Nên mọi vòng thật sự bao đều không chứng minh được, dù hàm xếp hạng có tồn tại.
- Bước 1 (rẻ, đúng): mô hình bao CHÍNH XÁC cho `x ← e ±% c` (|c| < 2^w) bằng tuyển:
  `(x = e ∧ e ∈ kiểu) ∨ (x = e − 2^w ∧ e > max) ∨ (x = e + 2^w ∧ e < min)`. Kernel đã tách tuyển thành ca (DNF), không cần đổi TCB.
- Bước 2: hàm xếp hạng TỪNG KHÚC. Với `x +%= s`, đích `T` (vòng `x != T`, hay `⎇ x == T { ⏎ }`): số bước còn lại
  `k(x) = ((T − x)·s⁻¹) mod 2^w` là tuyến tính trên mỗi khúc (lớp dư `x mod s` × phía của `T`). Với `s = 1`: hai khúc
  (`T − x` nếu `x ≤ T`, `T − x + 2^w` nếu ngược lại). Với `s` chẵn cần bất biến đồng dư của §9 để loại trường hợp "nhảy qua đích".
  Biểu diễn: giá trị hàm là biến mới `v` với giả thiết `∨_khúc (điều_kiện_khúc ∧ v = f_khúc)` — lại dùng DNF có sẵn.
- Vòng `x > a` / `x < a` với `x` tăng có bao: kết thúc phụ thuộc động học lớp dư qua mỗi vòng quấn (ví dụ `256 mod 3 = 1`), không
  có khúc tuyến tính ít khúc. Không đề xuất làm.
- Đánh giá giá trị: lớp này chủ yếu do bộ sinh ngẫu nhiên tạo ra; mã thật hiếm khi dựa vào tràn vòng để dừng (vòng đệm vòng dùng
  `%` tường minh). Ưu tiên THẤP hơn R7 (cận số vòng lặp từ hàm xếp hạng R8). Nếu làm: Bước 1 trước, đo, rồi mới Bước 2 cho `s = 1`.

## 11. R8 trên các giới hạn M8 đã ghi trong KNOWN_LIMITATIONS (ĐÃ KIỂM, 2026-12-16)

Câu hỏi: các chặn oan (fail-closed) của M8 mà `docs/KNOWN_LIMITATIONS.md` ghi lại, R8 có chứng minh được không, và có còn bác vòng sai?
Cách đo: `GT_SRC=tệp.gt ./target/release/examples/rankbench` in kết luận R8 và mã lỗi M8 trên cùng chương trình (vòng KHÔNG ghi `↓`,
trừ chỗ ghi rõ). Thời gian là cả tiến trình (phân tích cú pháp, MIR, R8), bản release trên VPS.

| Chương trình | M8 | R8 | Thời gian R8 |
|---|---|---|---|
| 12 vòng đếm độc lập (24 biến) | nhận | nhận | 0,06 s |
| 13 vòng (26 biến, vượt `ZONE_MAX_VARS` = 24) | E0701 ×2 | **nhận** | 0,07 s |
| 20 / 40 / 60 vòng | E0701 ×16 / ×40 / ×60 | **nhận** | 0,19 / 1,21 / 4,52 s |
| 20 vòng, vòng 20 không tăng biến | E0701 | **bác** | 0,18 s |
| 40 vòng, vòng 1 không tăng biến | (không đo) | **bác** | 1,22 s |
| bước tiến là tham số: `⎇ w0 > 0 { ⟳ lo < n ↓ n - lo { lo ← lo + w0; } }` | E0702 | **nhận** | |
| như trên, không `↓` | E0701 | **nhận** | |
| điều kiện `!=`: `⟳ i != n { i ← i + 1; }` | E0701 | **nhận** | |
| phép nhân: `⟳ 2u32 * i < n { i ← i + 1; }` | E0701 | **nhận** | |
| biến thể từ local chép từ trường: `dp ≔ p.0; ⟳ k < dp ↓ dp - k { k ← k + 1; }` (mẫu `tests/fail/E0702_variant_local_copied_from_field_known_imprecision.gt`) | E0702 | **nhận** | |
| như trên nhưng thân vòng rỗng (lặp mãi) | E0701 | **bác** | |
| bước nhân đôi `w ← w + w` (có hoặc không `↓ n - w`) | nhận (khác ghi chú cũ ngày 2026-10-14: nay M8 đã nhận) | nhận | |

Ghi chú: `⟳ i != n { i ← i + 2; }` cũng được R8 nhận; đúng theo ngữ nghĩa Grit vì `+` tràn thì abort, nên vòng luôn dừng (bằng abort
khi `n` lẻ). Oracle của R8 cũng coi dừng do abort là dừng.

Khoá bằng test `crates/gt-rank/tests/r8_limits.rs` (4 test, 1,6 s bản release): 30 vòng được nhận; một vòng sai ở vị trí 1, 15 hoặc
30 thì bị bác; bốn chặn oan trên được nhận; vòng chép từ trường mà không tiến thì bị bác.

Nhận xét (SUY LUẬN): giới hạn 24 biến của M8 đến từ kích thước zone O(n³) ở `analysis.rs`. R8 không dựng zone chung cho cả thân: mỗi
truy vấn kernel chỉ chứa các biến mà mệnh đề nhắc tới, nên chi phí tăng theo số vòng chứ không theo lập phương số biến (60 vòng:
4,5 s, tăng khoảng bậc 2,7 từ 20 lên 60 vòng). Đây là lý do thêm để cân nhắc đưa R8 vào trình biên dịch như đường dự phòng khi M8 bác
(quyết định của chủ dự án; đặc tả ở `SPEC_R1_R8.md`).

## 12. Nguyên nhân gốc của E0702 oan khi biến thể dùng local chép từ trường (2026-12-16, ĐÃ KIỂM)

Câu hỏi: `KNOWN_LIMITATIONS.md` (mục "M8: biến thể `↓` dùng local sao chép từ TRƯỜNG", 2026-12-03) ghi "nguyên nhân gốc: CHƯA điều tra".
Vì sao `dp ≔ p.0; ⟳ k < dp ↓ dp - k { k ← k + 1; }` bị E0702 mà `μdp ≔ p.0` hay `dp` là tham số thì qua?

Đo (rankbench `GT_SRC`, có thêm `GT_DUMP=1` để in MIR): 7 biến thể của cùng hàm.

| Khởi tạo `dp` | Vòng | M8 trước | M8 với bản sửa |
|---|---|---|---|
| `dp ≔ p.0;` | `↓ dp - k` | E0702 | nhận |
| `dp ≔ p.0 + 0usize;` | `↓ dp - k` | E0702 | nhận |
| `q ≔ p.0; dp ≔ q;` | `↓ dp - k` | E0702 | nhận |
| `dp: usize ≔ p.0;` | `↓ dp - k` | E0702 | nhận |
| `μdp ≔ p.0;` (khả biến) | `↓ dp - k` | **nhận** | nhận |
| `dp ≔ p.0;`, trả `k + dp` | `↓ dp - k` | E0702 | nhận |
| `dp ≔ p.0;` | không `↓` (biến thể suy ra) | E0701 | nhận |

MIR của `dp ≔ p.0` và `μdp ≔ p.0` giống hệt nhau, chỉ khác cờ `mut` của local. Từ đó lần ra nguyên nhân trong
`crates/gt-oblig/src/analysis.rs`:

1. `assign_local` cho local người dùng BẤT BIẾN mang một định nghĩa (`Def::Int`); với `dp ≔ p.0` định nghĩa là `dp = biến trường p.0`.
2. `term_of` thay `dp` bằng định nghĩa đó ở mọi chỗ dùng, nên điều kiện vòng thành `k < p.0`, không phải `k < dp`.
3. Biến trường (`fvars`) chỉ có khoảng, KHÔNG có chỗ trong zone (chỉ tham số, biến người dùng, nguyên tử độ dài, một số biến tạm và biến
   bóng được vào zone). Vì vậy quan hệ `dp = p.0` không biểu diễn được.
4. Biến bóng của biến thể chụp CHÍNH `dp` (zone biết `bóng_dp = dp`). Vế "bị chặn dưới" `0 ≤ bóng_dp − bóng_k` cần `k ≤ dp`, nhưng điều
   kiện vòng chỉ cho `k < p.0`, và `p.0` không nối được với `dp` ⇒ không chứng minh được ⇒ E0702 (hay E0701 khi biến thể là suy ra).

Local khả biến không mang định nghĩa (chỉ biến tạm và local bất biến mới có), nên điều kiện vòng giữ nguyên `k < dp`: đó là lý do
`μdp` qua. Tham số không có định nghĩa; `dp ≔ s[0]` cho một khoảng chứ không phải định nghĩa: cả hai đều qua.

Bản sửa (mặc định TẮT, `gt_oblig::analysis::set_field_copy_variant_fix`): local bất biến là biến của một biến thể (viết tay hay suy ra)
thì không mang định nghĩa. Lập luận an toàn (SUY LUẬN, có đo dưới đây): bỏ định nghĩa chỉ làm mất sự kiện; môi trường vẫn được gán
`dp ≔ p.0` như trước (khoảng, và quan hệ nếu vế phải nằm trong zone), không thêm sự kiện nào.

Đo với bản sửa:
- `crates/gt-term/tests/r8_field_copy.rs` (3 test): 10 tổ hợp (5 cách khởi tạo × có/không `↓`) và qua `&A` đều được nhận; vòng đứng
  yên (E0701/E0702), biến thể không bị chặn dưới (điều kiện dùng `p.1`, E0702) và biến thể tăng (E0702) vẫn bị bác đúng mã; khi cờ tắt
  mẫu cũ vẫn E0702/E0701 như main.
- Mọi test của `gt-oblig` và `gt-term` qua khi bản sửa BẬT CỐ ĐỊNH (lần chạy trước khi thêm cờ), kể cả `corpus.rs`, golden, oracle
  xoá check của M7.
- `term_oracle` (1500 chương trình × 8 lần chạy, bản release, 175–178 s): bật và tắt cho KẾT QUẢ GIỐNG HỆT: 310 nhận và đều dừng, 629 bác
  đúng, 561 bác dù dừng; mã E0701 633, E0702 1083, E0703 112; 0 nhận sai. (Bộ sinh ngẫu nhiên không sinh local chép từ trường, nên đây
  là bằng chứng không làm hỏng gì, không phải bằng chứng cho phần được gỡ.)
- Corpus `tests/pass` + `tests/fail` (1253 tệp, so mã M8 qua rankbench, `tools/research/field_copy_corpus.sh`): 948 tệp chạy được (537 pass, 411 fail;
  305 mẫu fail dừng ở lỗi kiểu trước M8 ở cả hai bên). 947 cho mã giống hệt; đúng MỘT khác: `tests/fail/E0702_variant_local_copied_from_field_known_imprecision.gt`
  từ E0702 thành nhận, đúng là chặn oan đã ghi.

Đề xuất (cần Giang duyệt vì đổi hành vi M8 và một mẫu corpus): bật bản sửa trong main, chuyển mẫu trên sang `tests/pass`, cập nhật dòng
E0702 ở `docs/spec/error_codes.md` và mục của `KNOWN_LIMITATIONS.md`. Chưa làm: chạy đột biến cho dòng mới (`is_variant_var` và điều kiện
lọc định nghĩa), và `corpus_e2e` của `gt-driver` với cờ bật.

## 13. Vòng điều khiển bằng cờ bool và điều kiện ghép dùng như giá trị (2026-12-16, ĐÃ KIỂM)

Câu hỏi: vì sao M8 bác `μgo ≔ i < n; ⟳ go { i ← i + 1; go ← i < n; }` (E0701), và vẫn bác (E0702) khi người viết thêm `↓ n - i`,
trong khi R8 nhận? Đây cũng là mục "Điều kiện ghép" của `KNOWN_LIMITATIONS.md`: điều kiện dùng làm GIÁ TRỊ (`c ≔ a ∧ b; ⎇ c { … }`)
mất quan hệ của `a` và `b`.

Đo (rankbench `GT_SRC`, tệp thử ở VPS `/root/r10/f*.gt`, `/root/r13/*.gt`):

| Vòng | M8 trước | M8 với bản sửa | R8 |
|---|---|---|---|
| `μgo ≔ i<n; ⟳ go { i←i+1; go ← i<n }` | E0701 | nhận | nhận |
| như trên, có `↓ n - i` | E0702 | nhận | nhận |
| `μc ≔ i<n ∧ i<m; ⟳ c { i←i+1; c ← i<n ∧ i<m }` | E0701 | nhận | nhận |
| như trên, có `↓ n - i` | E0702 | nhận | nhận |
| đếm xuống `go ← i > 0` | E0701 | nhận | nhận |
| cờ phủ định `⟳ ¬done { …; done ← i ≥ n }` | E0701 | nhận | nhận |
| bước tăng có điều kiện `⎇ i<n { i←i+1 } go ← i<n` | E0701 | nhận | **bác** |
| `⟳ ¬done { …; ⎇ i ≥ n { done ← true } }` | E0701 | E0701 | nhận |
| cờ `∨`: `c ← i<n ∨ i<m` | E0701 | E0701 | nhận |

Nguyên nhân trong `crates/gt-oblig/src/analysis.rs`:

1. Chỉ biến tạm và local BẤT BIẾN mang định nghĩa (`defs`). Cờ khả biến `go` chỉ là một nguyên tử bool, nên sau `go ← i < n` quan hệ
   `go ⇔ i < n` không được giữ; ở đầu vòng, nhánh `go` đúng không cho biết `i < n` ⇒ không chứng minh được biến thể bị chặn dưới.
2. `a ∧ b` dùng như giá trị được hạ thành lối tắt: một đường gán `c ← b` (với `a` đã đúng), đường kia gán `c ← false`. Điểm hợp chỉ giữ định
   nghĩa GIỐNG HỆT ở hai đường, nên định nghĩa của `c` rụng (kể cả khi `c` bất biến) ⇒ đúng mục "Điều kiện ghép" của KNOWN_LIMITATIONS.
3. gt-term chỉ suy ứng viên biến thể từ các vế so sánh NGAY TRONG điều kiện `while`, nên `⟳ go` không có ứng viên nào ⇒ E0701.

Bản sửa (một cờ nghiên cứu, mặc định TẮT: `gt_oblig::analysis::set_bool_flag_def`; rankbench và term_oracle đọc `GT_BOOL_FLAG=1`):

1. Cờ bool người dùng khả biến, không bị mượn `&!`, được mang `Def::Bool` như biến tạm. Định nghĩa rụng khi một local nó nhắc bị gán lại
   (`purge`, như mọi định nghĩa) và khi chính cờ bị gán lại.
2. Ở phép HỢP (không ở widening), hai định nghĩa bool khác nhau `p1`, `p2` của cùng một local được thay bằng một định nghĩa chung, chọn từ
   một danh sách ứng viên nhỏ: `p1`, `p2`, rồi `g ∧ pᵢ`, `¬g ∧ pᵢ`, `g ∨ pᵢ`, `¬g ∨ pᵢ` với `g` là định nghĩa bool giống hệt ở cả hai đường
   (điều kiện của lối tắt), rồi `p1 ∨ p2`, `p1 ∧ p2`; cỡ tối đa 12 nút. Một ứng viên chỉ được nhận khi môi trường của TỪNG đường chứng được
   nó tương đương với định nghĩa của đường đó (`bool_def_equiv`: giả thiết `q` ⇒ ứng viên đúng, giả thiết `¬q` ⇒ ứng viên sai).
3. Hai hàng rào độc lập (`check_post_fixpoint`, `check_descending`) trước đây đòi định nghĩa của khối đích GIỐNG HỆT ở mọi cạnh vào; với cờ
   bật chúng chấp nhận thêm định nghĩa bool TƯƠNG ĐƯƠNG dưới môi trường của cạnh đó (`def_holds`), cùng phép kiểm như bước 2.
4. gt-term (`flag_candidates`): khi điều kiện `while` là một cờ bool (hay `¬cờ`) và không có ứng viên nào khác, lần theo các phép gán vào
   cờ (qua bản sao và biến tạm của lối tắt) để lấy các phép so sánh làm ứng viên, tối đa 4. Đây chỉ là ứng viên, M7 vẫn phải chứng minh.

Vì sao chỉ hợp, không widening: lần chạy đầu dựng ứng viên ở cả hai và vòng lặp điểm cố định không dừng (định nghĩa lớn dần
`And(And(…), x)` ở khối bên trong vòng, 60 giây không xong). Sau khi (a) đặt `p1`, `p2` lên đầu danh sách (điểm hợp với trạng thái cũ giữ
nguyên định nghĩa cũ nếu nó vẫn đúng), (b) rút gọn `False ∧ x`, `True ∨ x`, (c) giới hạn cỡ, và (d) chỉ dựng ở phép hợp, mọi tệp thử chạy
dưới 1 giây. Ở đầu vòng, định nghĩa chỉ có thể rụng (widening giữ phần giống hệt), nên chuỗi tăng là hữu hạn (SUY LUẬN); `MAX_BLOCK_STEPS`
vẫn là chốt chặn cuối.

Lập luận an toàn (SUY LUẬN): mỗi định nghĩa mới được kiểm ở CHÍNH trạng thái nó mô tả bằng `Env::eval_prop`, hàm đã dùng để cắt nhánh chết;
cờ bị mượn `&!` không mang định nghĩa (như `prop_of` đã bỏ qua nó). Ứng viên biến thể mới không thể làm nhận sai, vì M7 vẫn chứng minh.

Đo với bản sửa:
- `crates/gt-term/tests/r8_bool_flag.rs` (4 test): 7 vòng đúng được nhận; 5 vòng sai vẫn bị bác đúng mã: cờ không đổi (E0701), `i` bị đặt
  lại sau khi gán cờ (E0701), cờ bị ghi qua `&!` (E0701), `≤` thay `<` nên đứng yên ở `i = n` (E0701), `↓` viết tay nhưng vòng đứng yên
  (E0702). Khi cờ tắt, mã cũ trở lại. Điều kiện ghép dùng như giá trị: `c ≔ x >= 10 ∧ x < 20; ⎇ c { x - 10 }` nay XOÁ được check tràn;
  đối chứng `x >= 5 ∧ …`, `… ∨ …` và cờ có biến bị gán lại vẫn giữ check.
- Mọi test của `gt-oblig` và `gt-term` (release, cờ BẬT CỐ ĐỊNH, 40 bộ): 39 qua; đúng một ca khác ở `gt-oblig/tests/decisions.rs`
  (`c ≔ x >= 10 ∧ x < 20; ⎇ c { x - 10 }`: `overflow:g` thành `overflow:x`), đúng là giới hạn được gỡ ở trên.
- `term_oracle` 1500 chương trình với `GT_BOOL_FLAG=1` (169 s): 310 nhận và đều dừng, 629 bác đúng, 561 bác dù dừng; E0701 633, E0702
  1083, E0703 112; 0 nhận sai. Giống hệt khi tắt (bộ sinh ngẫu nhiên không sinh vòng điều khiển bằng cờ).
- Corpus `tests/pass` + `tests/fail` (1253 tệp, `tools/research/flag_corpus.sh`): 948 tệp chạy được, 948 cho mã M8 giống hệt.
- Clippy (`gt-oblig`, `gt-term`, `gt-rank`, kể cả test và ví dụ, `-D warnings`): sạch.

Còn mở: cờ chỉ đúng một chiều (`¬done ⇒ i ≤ n`, cần hàm ý chứ không phải tương đương) và cờ `∨` (cần biến thể `max`). R8 nhận cả hai.
`corpus_e2e` của `gt-driver` với CẢ HAI cờ §12 và §13 bật (chạy qua `gritc check --json` thật, toàn bộ pipeline, `tests/{pass,fail,warn}` + `tests/ed2`; bật bằng một móc biến môi trường tạm trong `cli.rs`, KHÔNG commit): đúng 1 mẫu đổi phán quyết, là `E0702_variant_local_copied_from_field_known_imprecision.gt` (đỏ → xanh), tức chính mẫu ghi lại chặn oan mà §12 gỡ. Không mẫu nào khác đổi, kể cả mã của các pass khác (gt-oblig, borrowck, cảnh báo S). Nếu bật cờ trên main thì mẫu đó phải chuyển sang `tests/pass` (hoặc đổi kỳ vọng) trong cùng PR.

### 13.1 Kiểm đột biến các dòng mới của §12 và §13 (ĐÃ KIỂM)

Đột biến bật bằng `GT_R13_MUT=<tên>[,<tên>…]` (hàm `r13_mutant` trong `analysis.rs`); chạy hai bộ test `r8_bool_flag.rs` (5 test, thêm
`shortcut_definitions_are_exact_on_both_sides`: nhánh `⇝` dùng `¬c`, nên định nghĩa dựng sai một chiều làm nhánh đó chết) và
`r8_field_copy.rs` (3 test).

| Đột biến | Ý nghĩa | Kết quả |
|---|---|---|
| `equiv_true` | `bool_def_equiv` luôn đúng | bị bắt (4 test hỏng) |
| `equiv_pos_only` | chỉ kiểm chiều `q ⇒ ứng viên` | bị bắt (3) |
| `equiv_neg_only` | chỉ kiểm chiều `¬q ⇒ ¬ứng viên` | bị bắt (3) |
| `synth_a_only` | chỉ kiểm ứng viên ở một đường | bị bắt (3) |
| `synth_no_check` | nhận ứng viên đầu tiên không kiểm | bị bắt (3; hàng rào hậu điểm cố định báo ICE) |
| `fc_off` | tắt bản sửa §12 | bị bắt (1) |
| `noalias` | cờ bị mượn `&!` vẫn mang định nghĩa | SỐNG, tương đương: `prop_of` đã bỏ bool bị mượn trước khi đọc định nghĩa |
| `holds_true` | hai hàng rào bỏ phép kiểm tương đương | SỐNG khi đứng một mình (phép hợp đúng thì hàng rào không có gì để bắt) |

Hàng rào có tác dụng thật: các đột biến kép `synth_no_check,holds_true`, `synth_a_only,holds_true`, `equiv_true,holds_true` đều cho
kết quả SAI mà test bắt được (check bị xoá oan: `overflow:g` thành `overflow:x`; nhánh `⇝` chết nên mất cả nghĩa vụ), trong khi
`synth_no_check` một mình chỉ gây ICE do hàng rào chặn. Tức là một lỗi trong bước dựng định nghĩa sẽ bị hàng rào chặn trước khi tới
kernel; còn hai test bắt lỗi khi cả hai cùng hỏng.

Đề xuất (cần Giang duyệt, cùng lúc với §12): bật trong main, cập nhật ca ở `decisions.rs` thành `overflow:x`, sửa mục "Điều kiện ghép" của
`KNOWN_LIMITATIONS.md`. Đây là thay đổi trong M7 (bộ phân tích xoá check); kiểm đột biến ở §13.1.
