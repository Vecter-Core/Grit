# Khảo sát: check nào M7 còn giữ lúc chạy, vì sao, và nên nghiên cứu gì tiếp (2026-12-17)

Câu hỏi: trong các hướng còn ghi "đang nghiên cứu" (R3 = 8.A hợp đồng tĩnh, R4, R5, R6, R9–R13), hướng nào giúp Grit nhiều nhất?
Thay vì chọn theo cảm tính, khảo sát này đo **check nào còn bị giữ lúc chạy** sau M7 (`--checks=proven`) và R1 (gt-invcheck), rồi phân loại nguyên nhân.
Mọi số dưới đây là ĐÃ KIỂM trên VPS, nhánh `research/open-problems`; chỗ nào là suy luận thì ghi SUY LUẬN.

## 1. Công cụ (ĐÃ KIỂM)

`crates/gt-invcheck/examples/invbench.rs` thêm ba cờ:
- `--pkg`: mỗi thư mục `src/` là MỘT đơn vị biên dịch (như `gritc check <thư mục>`), để đo được gói nhiều module (`examples/*`).
- `--kept`: in từng `Assert` còn giữ (M7 không xoá, gt-invcheck không chứng minh) kèm dòng nguồn.
- Bảng "lớp phụ thuộc": taint KHÔNG theo luồng trên MIR (bit 1 = phụ thuộc tham số, bit 2 = phụ thuộc kết quả lời gọi). Đây là xấp xỉ TRÊN:
  một chỉ số vòng `i < b.len()` với `b` là tham số cũng bị tính là "tham số". Vì vậy §3 phân loại TAY các check của `examples/`.

Tái lập:
```
cargo build --release -p gt-invcheck --example invbench
target/release/examples/invbench tests/pass
target/release/examples/invbench examples --pkg --kept
```
Giới hạn đo: `examples/rpn`, `examples/sortlines` và cả ba `apps/*` bị bỏ qua vì cần `rig` và `lib/std` (gritc báo đỏ khi kiểm riêng thư mục `src`). CHƯA KIỂM: các gói đó.

## 2. Số liệu tổng (ĐÃ KIỂM)

| Tập | Assert | M7 xoá | gt-invcheck xác nhận | gt-invcheck chứng minh thêm | còn giữ |
|---|---|---|---|---|---|
| `tests/pass` (543 tệp) | 1081 | 362 (33,5%) | 356 | 104 | 615 |
| `examples` (5 gói) | 355 | 252 (71,0%) | 252 | 4 | 99 |

Lớp phụ thuộc (xấp xỉ trên) của check còn giữ:

| Tập | chỉ cục bộ | tham số | kết quả lời gọi | cả hai |
|---|---|---|---|---|
| `tests/pass` | 206 | 342 | 35 | 32 |
| `examples` | 9 | 39 | 0 | 51 |

`tests/pass` "chỉ cục bộ" 206: 147 nằm ở MỘT tệp thử sức chịu `V3_long_add_chain_250.gt` (chuỗi 250 phép cộng hằng; M7 cố ý bỏ định nghĩa quá cỡ
`MAX_DEF_NODES` để tránh bộ nhớ O(n³), ghi ở đầu tệp) và 44 ở các tệp `glir_repeat_*` (mảng lặp cỡ lớn). Bỏ hai nhóm đó, chỉ còn khoảng 15
check "chỉ cục bộ" trên toàn `tests/pass`. Nghĩa là: **trong một hàm, M7 gần như đã bão hoà trên corpus; phần còn giữ chủ yếu phụ thuộc thứ
nằm NGOÀI hàm** (giá trị tham số, kết quả hàm được gọi).

## 3. Phân loại tay 99 check còn giữ trong `examples` (ĐÃ KIỂM bằng đọc từng dòng `--kept`)

| Nguyên nhân | Ví dụ | Hướng gỡ |
|---|---|---|
| Cần biết miền của tham số (tiền điều kiện) | `load_be(b, o)`: `b[o]..b[o+3]`; `utf8_len`: `b[i]`; `compress`: `h[0]..h[7]`, `k[i]`; `copy_tail`: `b[start + j]` | R3: hợp đồng giữa các hàm |
| Cần biết hàm được gọi trả gì (tóm tắt hàm) | `hexval`: `(c as u32) - 48` dưới `⎇ is_digit(c)`; `hex_digit(nib)` với `nib = band(…, 15)` | R3: tóm tắt/hậu điều kiện suy ra |
| Số học chia–nhân hằng (phi tuyến với zone) | `digest`: `rem ≔ b.len() - full * 64` với `full = b.len() / 64`; `tail[rem]` | R9 §1 (dưới đây) — ĐÃ GỠ |
| Bộ đếm bị chặn bởi chỉ số vòng | `wc`: `lines + 1`, `words + 1`; `stats`: `n + 1`; `json`: `n + 1`, `count + cnt` | R9: quan hệ `bộ đếm ≤ chỉ số ≤ len ≤ isize::MAX` (CHƯA LÀM) |
| Thật sự có thể sai | `usize as f64` (mất chính xác > 2^53), `(len_bytes as u64) * 8` | không gỡ được bằng chứng minh; là chính sách |
| Nhiên liệu vòng (`core::fuel_left`) | `json`: `string`, `arr`, `obj` | M8/R8 |

Phát hiện thêm (ĐÃ KIỂM, `/root/exp-r3/t1/t1.gt`): một tiền điều kiện `⊳ h.len() >= 8usize` trên hàm nhận `h: &![u32]`, gọi với `&!h[..]` mà
`h ≔ [0u32; 8]`, bị **E0902** (đối số `&!` không sao chép được nên không kiểm lúc chạy được, mà M7 lại không biết `[..]` của mảng 8 phần tử dài 8).
Hệ quả cho R3: tiền điều kiện suy tự động KHÔNG được thêm khi không chứng minh được ở mọi điểm gọi, nếu không sẽ biến chương trình xanh thành đỏ.

## 4. Thí nghiệm R3 bằng tay: thêm tiền điều kiện cho `sha256` (ĐÃ KIỂM)

Bản chép `examples/sha256/src` với ba tiền điều kiện chỉ trên hàm có đối số sao chép được:
`load_be ⊳ o < b.len() ∧ b.len() - o >= 4usize`, `hex_digit ⊳ n < 16u32`, `report ⊳ h.len() >= 8usize`.
- Check còn giữ: **24 → 17**. Bốn check biên trong `load_be` (chạy 16 lần mỗi khối 64 byte) đổi thành MỘT check tiền điều kiện ở điểm gọi;
  tiền điều kiện của `hex_digit` và `report` chứng minh được ở điểm gọi (không còn check nào).
- Khi thêm cả tiền điều kiện cho `compress`, `copy_tail`, `put_length`, `digest` (đối số `&!`): 5 lỗi E0902 — đúng phát hiện ở §3.

Kết luận SUY LUẬN (từ §2–§4): hướng có lợi lớn nhất cho việc xoá check là **hợp đồng giữa các hàm** (R3, 8.A), làm theo kiểu suy tự động
(người viết và AI hiếm khi viết `⊳`: corpus chỉ có 56 lần dùng `⊳`, 18 lần `⊲`).

## 5. R9 §1: sự kiện chia hằng chặt (ĐÃ KIỂM, nhánh nghiên cứu)

Trước: `q ← x / c` chỉ cho `q ≤ x` (hoặc `q < x`) vào zone; zone chỉ giữ hệ số đơn vị nên mất `c·q ≤ x`.
Sửa (`analysis.rs`, `assign_local`, sau cờ `set_div_facts`, MẶC ĐỊNH TẮT nên gritc trên nhánh không đổi hành vi): với `c` hằng ≥ 2 và `x ≥ 0`, thêm hai sự kiện tuyến tính (A2 bước 2) `c·q ≤ x` và `x ≤ c·q + c − 1`.
Đúng đắn: chia cắt về 0 với `x ≥ 0`, `c > 0` là chia lấy sàn, nên `c·⌊x/c⌋ ≤ x < c·⌊x/c⌋ + c`. Sự kiện chỉ thêm SAU khi đã xoá mọi sự kiện cũ
nhắc `q`, và bỏ nếu `x` nhắc chính `q`.

| Đo | Trước | Sau |
|---|---|---|
| `examples` M7 xoá | 252 | 254 (2 check của `digest`; gt-invcheck xác nhận cả 254) |
| `tests/pass` M7 xoá | 362 | 362 (không đổi, không mất) |
| `t1.gt`: `need(b, n * 64)` với `⊳ off <= b.len() ∧ b.len() - off >= 64` trong vòng `n < b.len() / 64` | N0901 (kiểm lúc chạy) | chứng minh được |
| `tailpos`: `rem ≔ b.len() - full * 64`; `t[rem]` với `t: [u8; 128]` | N0602 (kiểm lúc chạy) | chứng minh được |
| Đối chứng: vòng lệch một `n <= full` (tiền điều kiện SAI thật khi `len` chia hết cho 64) | N0901 | vẫn N0901 (đúng) |

Ghi chú (ĐÃ KIỂM): bộ chứng minh trần `ZoneProver` KHÔNG dùng được hai sự kiện này (cần nhân `n + 1 ≤ full` với 64; zone chỉ có hệ số
đơn vị). Chỉ đường của gritc, `CertifiedProver` (zone, rồi chứng chỉ Farkas do `gt-kernel` kiểm, `require_kernel = true`), mới chứng minh
được. Nghĩa là mọi check bị xoá nhờ §1 đều có chứng chỉ kernel, không thêm gì vào TCB ngoài hai dòng sinh sự kiện (đúng đắn ở trên).

Kiểm hồi quy: xem §7.

## 6. Thứ tự ưu tiên v2 (ĐỀ XUẤT)

1. **R3-a: suy tiền điều kiện tự động, chỉ dùng khi chứng minh được ở MỌI điểm gọi.** Với hàm không xuất (mọi điểm gọi đều thấy được trong
   chương trình): lấy check còn giữ chỉ phụ thuộc tham số, đẩy điều kiện của nó về đầu hàm thành ứng viên `⊳`; ở mỗi điểm gọi, hỏi M7 (kèm chứng
   chỉ kernel như mọi chứng minh khác). Đủ mọi điểm gọi ⇒ xoá check trong hàm; thiếu một ⇒ giữ nguyên như hiện nay. Không bao giờ sinh E0902.
   Đúng đắn chỉ cần hai bằng chứng đã có loại: (a) `giả thiết đầu hàm ⇒ điều kiện check`, (b) `trạng thái điểm gọi ⇒ tiền điều kiện`.
2. **R9 các mục nhỏ đo được**: §1 chia hằng (đã có mẫu); bộ đếm bị chặn bởi chỉ số vòng; độ dài `[..]` của mảng hằng (gỡ E0902 ở §3).
3. **R3-b: chứng minh `⊲` (hậu điều kiện) và `⋈`** — sau R3-a, vì cùng hạ tầng nhưng ít mã dùng.
4. Ghi nhận, chưa mở, kèm lý do: R4 (LRAT/bit-vector: kernel Farkas hiện đủ cho mọi chứng chỉ đang sinh), R5 (unsafe: E1001 đang từ chối
   hết, an toàn), R6 (đồng thời: cần giải ADR-C12 trước), R10–R13 (không ảnh hưởng tính đúng).

## 7. Kiểm hồi quy của R9 §1 (ĐÃ KIỂM, 2026-12-16)

Chạy với thay đổi BẬT VÔ ĐIỀU KIỆN (trước khi đặt cờ; tương đương `GT_DIV_FACTS=1`), `--test-threads=2`:

| Bộ | Kết quả |
|---|---|
| `cargo test -p gt-oblig -p gt-invcheck -p gt-term` (cả hai oracle "bản đã xoá check chạy y hệt bản kiểm đủ" của gt-oblig, hai oracle "check được xác nhận không bao giờ hỏng" của gt-invcheck kể cả ứng viên bị đầu độc, oracle dừng của gt-term) | 216 qua, 0 hỏng |
| `cargo test -p gt-driver --test corpus_e2e --test docs_lock --test kernel_coverage` | 5 qua, 0 hỏng |
| `invbench examples --pkg` tắt / bật cờ | xoá 252 / 254; xác nhận 252 / 254; giữ lớp "cả hai" 51 / 49 |

Sau khi đặt cờ: test mới `crates/gt-driver/tests/r9_div_facts.rs` (3 ca ở §5) qua; `cargo clippy -p gt-oblig -p gt-invcheck -p gt-driver
--tests --examples -- -D warnings` sạch. Hai oracle nhận `GT_DIV_FACTS=1` để chạy lại với cờ bật.

Giới hạn (CHƯA KIỂM): bộ sinh `obgen` có phép chia (`/`, `%`) nhưng chưa đếm bao nhiêu phép chia cho hằng ≥ 2 với số bị chia ≥ 0, nên
chưa biết oracle chạm tới §1 nhiều hay ít. Oracle `linear_facts` của gt-driver chưa chạy với cờ bật.

Đề xuất: bật mặc định cần Giang duyệt (đổi hành vi gritc: xoá thêm check). Lợi thấp trên kho hiện có (+2 ở `examples`, 0 ở `tests/pass`)
nhưng đúng mẫu thường gặp (đi theo khối cố định: băm, mã hoá, đệm). Chưa gửi PR vào main.

## 8. R9 §2: ghi chỉ số qua `&![T]` bị giữ check oan (ĐÃ KIỂM, nhánh nghiên cứu, cờ tắt)

Triệu chứng: `while k < a.len() { a[k] ← 0u8 }` với `a: &![u8]` giữ N0602, trong khi đọc `a[k]` cùng
vòng lặp thì xoá được.

Nguyên nhân: bảng `assigns` của phân tích cục bộ đếm cả lệnh ghi có phép chiếu `(*_1)[k] = v` là gán lại
`_1`. Vì thế `_1` không còn được coi là gán đúng một lần, phép mượn lại `_8 = &*_1` (đối số của `len`)
không quy về gốc `_1`, `a.len()` được nguyên tử độ dài riêng, và `k < a.len()` không nối với `Len(*_1)`
của check chỉ số. Đọc không có lệnh ghi chiếu nên không bị.

Bản sửa (cờ `gt_oblig::analysis::set_deref_write_len`, mặc định tắt): đếm riêng `rebinds`, chỉ tăng khi
chỗ ghi không có phép chiếu (gán cả biến, hoặc đích của lời gọi); `root_of` dùng bảng này khi cờ bật.
Ghi qua chỉ số không đổi độ dài lát, nên bỏ qua chúng là đúng. Các chỗ khác dùng `assigns` (tham số trong
hậu điều kiện, biến thiên) giữ nguyên.

| Đo | tắt | bật |
|---|---|---|
| `invbench examples --pkg` xoá / xác nhận bằng invcheck | 252 / 252 | 253 / 253 |
| `invbench tests/pass` xoá / xác nhận | 362 / 356 | 363 / 357 |
| `r3a_infer examples --strict` | 103 → 96 | 102 → 95 |
| cộng R9 §1 (`--div`) | 101 → 94 | 100 → 93 |

Test `crates/gt-driver/tests/r9_deref_write_len.rs`: ghi trong vòng `k < a.len()`; độ dài chụp trước rồi
mượn lại `&!*a` truyền cho hàm khác; và ca đối chứng `a[a.len()] ← 1u8` vẫn báo lỗi (E0603) khi cờ bật.
Hai oracle nhận `GT_DEREF_WRITE_LEN=1`.

Đề xuất: bật mặc định cần anh Giang duyệt (đổi hành vi gritc). Lợi nhỏ trên kho hiện có nhưng đây là mẫu
rất thường gặp (điền/ghi đè mảng qua tham chiếu ghi được).

## 9. R9 §3, §3b, §5: mẫu `merge_runs` trong msort (ĐÃ KIỂM, nhánh nghiên cứu, cả ba cờ tắt)

Mẫu thử: bản sao `examples/wordfreq/src` có hợp đồng "lý tưởng" (`merge_runs ⊳ lo <= mid ∧ mid <= hi ∧
hi <= src.len() ∧ hi <= dst.len()`, `pass ⊳ src.len() <= dst.len()`, `sort ⊳ a.len() <= b.len() ∧
b.len() <= a.len()`). Lời gọi `merge_runs(src, dst, lo, mid, hi)` trong `pass` không chứng minh được vì
ba lý do chồng nhau, mỗi lý do một bản sửa riêng:

- **§3 quan hệ tổng** (cờ `set_sum_rel`, `--sum`, `GT_SUM_REL=1`): `x ≔ y + e` với `e` nhiều biến làm
  zone quên `x`. Bản sửa thêm `lo(e) ≤ x − y ≤ hi(e)` từ khoảng của các biến còn lại (`Env::sum_relations`).
  Sửa được `lo < mid` khi `mid ≔ lo + w`.
- **§3b thế sự kiện** (cờ `set_fact_subst`, `--sub`, `GT_FACT_SUBST=1`): idiom lấy min
  `hi ≔ ⎇ lo + w < n { lo + w } ⇝ { n }` tính lại `lo + w`, nên lính gác là sự kiện 3 biến
  `lo + w − n ≤ −1` mà zone không giữ được. Khi gán `d ≔ l` (l nhiều biến), sự kiện `F ≤ 0` có chứa đúng
  các hạng của `±l` được viết lại theo `d` (`subst_fact`) và đưa vào zone. Sửa được `hi ≤ n`.
- **§5 gấp hằng logic** (cờ `set_goal_fold`, `--fold`, `GT_GOAL_FOLD=1`): đây là rào cản bất ngờ nhất. Tiền
  điều kiện `a ∧ b ∧ c ∧ d` qua `∧` ngắn mạch thành `(¬a ∧ false) ∨ (a ∧ ¬b ∧ false) ∨ ...`. Phủ định của
  mục tiêu có 2·3·4·4 = 96 ca DNF, vượt `MAX_CASES` = 64 của kernel; vì driver chạy `require_kernel`,
  nghĩa vụ bị hạ thành N0901 **dù giả thiết suy ra mục tiêu** (đã in giả thiết để xác nhận). `Prop::folded`
  bỏ các vế hằng (tương đương logic) trước khi chứng minh, còn 4 ca. Kernel và TCB không đổi.

| `/root/r3b/wf` (`--unique-pre`) | Assert | N0901 |
|---|---|---|
| tắt hết | 20 | 5 |
| `--fold` | 20 | 5 |
| `--dwl --sum --sub` | 17 | 3 |
| `--dwl --sum --sub --fold` | 16 | 2 |

Hai N0901 còn lại là `msort::sort(x, y)` trong `main`: cần `x.len() = y.len()` của hai `Vec` được `push`
song song; M7 không theo dõi độ dài `Vec` qua `push`, nên đây là giới hạn cứng hiện nay.

Trên kho hiện có (hợp đồng thật, không lý tưởng) ba cờ không đổi số liệu: `invbench examples` 49 (47 với
`--dwl`), `tests/golden` 16, `tests/pass` (26 tệp có `⊳`) Assert 14 / N0901 7 ở mọi tổ hợp cờ. Lợi ích chỉ
hiện ra khi người viết thêm hợp đồng nhiều vế, đúng chỗ R3 nhắm tới.

Một E0901 lạ khi bật `--sum`/`--sub` đã được kiểm: nó đến từ ứng viên suy ngược `merge_runs ⊳ src.len() <= 0`
(R3-a thử rồi bỏ), và bên gọi bác đúng vì `lo < mid ≤ hi ≤ src.len()`. Không phải lỗi đúng đắn.

Kiểm: test `crates/gt-driver/tests/r9_goal_fold.rs` (tắt cờ 1 N0901, bật 0; đối chứng không lính gác vẫn
N0901; hằng vi phạm vẫn E0901). Hai oracle xanh với `GT_DEREF_WRITE_LEN=1 GT_SUM_REL=1 GT_FACT_SUBST=1
GT_GOAL_FOLD=1`. Đề xuất: §5 rẻ và an toàn nhất, nên bật mặc định đầu tiên; cần anh Giang duyệt.

## §10. Độ dài `Vec` qua `push` (R9 §6) và siết zone bằng khoảng ở join (R9 §6b)

Hai N0901 cuối của §9 cần `x.len() = y.len()` cho hai `Vec` được `push` song song. Có hai rào cản
riêng, mỗi rào một cờ (mặc định TẮT):

- **§6 độ dài `Vec`** (cờ `set_vec_len`, `--vec`, `GT_VEC_LEN=1`): `vec_len_scan` chọn theo cú pháp, đóng
  khi nghi ngờ, các local `v` là đích trần của đúng một `Vec::new`, không phải tham số, và mọi lần nhắc tới
  `v` chỉ là StorageLive/Dead, FakeRead, Drop, hoặc `t ≔ &v` / `t ≔ &!v` với `t` ghi đúng một lần và chỉ
  dùng làm đối số 0 của một phương thức `Vec` (`push`, `reserve`, `len`, `as_slice`, `as_mut_slice`,
  `truncate`). Mọi cách dùng khác (truyền `&!v` cho hàm khác, gán lại, move) loại `v`. Độ dài là biến
  `LEN_BASE+v` (u64), có ô zone riêng ngoài ngân sách (tối đa `VEC_EXTRA_MAX` = 8). Chuyển đổi:
  `new` ⇒ `len := 0`; `push` ⇒ `len := len + 1` (push hết bộ nhớ hay tràn thì abort, nên sau lời gọi
  thành công độ dài tăng đúng 1); `truncate` ⇒ quên `len`; `reserve` không đổi; `len()` ⇒ `d := len`;
  `as_slice`/`as_mut_slice` ⇒ thêm `atom(d) = len` cho nguyên tử độ dài của lát trả về. Mọi chuyển đổi
  đều `purge` sự kiện/định nghĩa cũ nhắc tới `v`.
- **§6b siết bằng khoảng** (cờ `set_join_iv`, `--joiniv`, `GT_JOIN_IV=1`): hai `Vec` bắt đầu ở hằng 0,
  nên zone không có quan hệ `len_x − len_y`; join theo từng phần tử (max) làm mất `0 ≤ len_x − len_y ≤ 0`
  dù khoảng của cả hai là `[0,0]`. `Zone::tighten_unary` thêm `x_i − x_j ≤ hi_i − lo_j` từ khoảng rồi đóng
  bao Floyd–Warshall; `Env::join`, `widen` (phía `old`) và `leq` (thử thêm bản siết của `self`) dùng bản
  siết khi cờ bật. Đúng đắn: bản siết có cùng tập cụ thể như trạng thái gốc (mọi ràng buộc thêm vào đều
  suy ra từ khoảng của chính nó), nên join/leq vẫn là phép trừu tượng hoá hợp lệ. Dừng: widen vẫn chỉ giữ
  cận khi `new ≤ old`; hằng mới chỉ đến từ khoảng, mà khoảng đã được widen theo tập ngưỡng hữu hạn, và
  `MAX_BLOCK_STEPS` vẫn chặn trên.

| `/root/r3b/wf` (`--unique-pre`, cùng `--dwl --sum --sub --fold`) | Assert | N0901 |
|---|---|---|
| không thêm | 16 | 2 |
| `--vec` | 16 | 2 |
| `--joiniv` | 13 | 2 |
| `--vec --joiniv` | 11 | **0** |

Cần cả hai: `--vec` cho biến độ dài, `--joiniv` giữ quan hệ qua vòng lặp. Đối chứng âm (`--vec --joiniv`):
x được push hai lần mỗi vòng, chỉ x được push, hoặc `grow(&!x)` ở giữa: đều còn N0901/E0902.

Trên kho hiện có (`invbench`, cột: tổng, M7 xoá, invcheck xác nhận, invcheck thêm):

| | examples+apps --pkg | tests/pass |
|---|---|---|
| tắt | 355, 252, 252, 4 | 1081, 362, 356, 104 |
| `--joiniv` | 355, 258, 258, 5 | 1081, 362, 356, 104 |
| `--vec --joiniv` | 355, 258, 258, 5 | 1081, 368, 362, 104 |
| cả sáu cờ | 355, 259, 259, 5 | 1081, 369, 357, 103 |

(Số liệu sau §10c bên dưới; bản đầu của mục này ghi `--joiniv` 248 xác nhận và tests/pass 356 với `--vec`.)

Mọi check mới bị M7 xoá đã được đọc tay và đều đúng:

- `--joiniv` ở examples: `stats::count_tokens` (`n + 1`), `wc::count` (`lines + 1`, `words + 1`),
  `wordfreq::count_words` (`n + 1`), `wordfreq::run` (`&b[start..i]` cần `start ≤ i`; `cnt + 1u64` cần
  `cnt ≤ k`). Cùng một mẫu: bộ đếm và chỉ số cùng khởi đầu 0, bộ đếm tăng nhiều nhất một lần mỗi lần chỉ
  số tăng, chỉ số < độ dài. Đúng là quan hệ `n − i ≤ 0` mà join theo phần tử làm mất.
- `--vec` ở tests/pass (6 check, 4 tệp `sa_slice_of_a_held_across_push_to_b`, `vec_and_text_share_one_arena`,
  `vec_arena_reused_after_vec_dies`, `vec_slice_dead_before_push`): đều là `v.as_slice()[k]` với `k` nhỏ hơn
  số lần `push` đã thấy.

Bản đầu ghi invcheck xác nhận ít hơn 4 ở examples và chậm (6,6 s → 263 s); nguyên nhân và cách sửa ở
§10c. Sau §10c invcheck xác nhận đủ mọi check M7 xoá ở cả hai cấu hình.

Bản đầu ghi một mất chính xác với `--joiniv` (`wordfreq::run bb21`). Ở 4fe17ea không tái hiện: so danh
sách check còn giữ (`invbench --kept`) có và không có `--joiniv` trên examples (cả `--pkg` lẫn từng tệp),
apps, tests/golden, tests/pass và `/root/r3b/wf`: không check nào chỉ bị giữ khi bật cờ.

Kiểm: `crates/gt-driver/tests/r9_vec_len.rs` (lockstep: tắt cờ 1 E0902, bật 0; đẩy x hai lần, chỉ x, và
`grow(&!x)` vẫn 1 E0902). Oracle `gt-oblig` xanh với sáu cờ `GT_DEREF_WRITE_LEN GT_SUM_REL GT_FACT_SUBST
GT_GOAL_FOLD GT_VEC_LEN GT_JOIN_IV` = 1. §6b đụng join/widen/leq của mọi hàm nên rủi ro cao hơn §6; nên bật
§6 cùng §6b sau §5, và cần anh Giang duyệt trước khi bật mặc định.

### §10c. invcheck theo kịp §6/§6b (ĐÃ KIỂM, 2026-12-18)

- **Vì sao chậm**: với `--joiniv`, zone đã siết chứa thêm mọi `x − y ≤ hi_x − lo_y` suy từ khoảng.
  `block_candidates` đưa hết chúng cho invcheck làm ứng viên Houdini, nên số ứng viên tăng vọt (19 925 →
  43 277) mà các ứng viên này không mang thông tin gì hơn khoảng. Oracle `gt-invcheck` phần `poisoned`
  với sáu cờ chạy hơn 3 giờ không xong.
- **Sửa** (chỉ khi `join_iv_on()`): `block_candidates` bỏ ứng viên `x − y ≤ c` khi khoảng của `x`, `y`
  đều hữu hạn và `hi_x − lo_y ≤ c` (tính bằng `i128`, `checked_sub`). Bỏ ứng viên chỉ làm invcheck biết
  ít hơn, nên không ảnh hưởng đúng đắn; ứng viên khoảng vẫn được đưa riêng nên không mất gì. Kết quả:
  examples+apps `--joiniv` 263 s → 10 s, xác nhận 248 → 258/258; `wordfreq --pkg --joiniv` 84 s → 1 s.
- **invcheck hiểu độ dài `Vec`** (độc lập với `gt_oblig::analysis`, chỉ bật khi `vec_len_on()`):
  `Options::vec_fns` nhận diện các hàm prelude `Vec::{new, push, reserve, len, as_slice, as_mut_slice}`
  (`truncate` cố ý để ngoài: không nhận diện thì lời gọi bị havoc). `vec_shape` chọn biến `Vec` theo kiểu
  fail-closed: đúng một lần gán, bằng `new`, không phải tham số; mọi lần nhắc tới nó phải thuộc mẫu cho
  phép (`t = &!v` gán một lần rồi `t` chỉ làm đối số 0 của hàm `Vec` đã nhận diện; `FakeRead`/`Drop`
  trần; Storage). Một lần nhắc khác (truyền đi, trả về, chiếu, gán lại) làm biến đó mất mô hình. Trạng thái
  dùng lại phiên bản độ dài `lenv` của lát: `new` ⇒ phiên bản mới `= 0`; `push` ⇒ phiên bản mới `= cũ + 1`
  (push thất bại thì abort); `len` ⇒ đích `= len`; `as_slice`/`as_mut_slice` ⇒ độ dài lát đích `= len`.
  Mọi kết luận vẫn qua nhân Farkas như cũ.
- Số liệu: tests/pass `--vec --joiniv` xác nhận 356 → 362 (đủ 6 check `--vec`); tắt cờ không đổi
  (examples 355, 252, 252, 4; tests/pass 1081, 362, 356, 104). Oracle `gt-invcheck` với sáu cờ: 2/2 ok
  (`m7_candidates`, `poisoned_candidates`, ~120 s). Oracle `gt-oblig` sáu cờ: 2/2 ok.
- Mất chính xác `wordfreq::run bb21` ghi ở §10 không tái hiện ở 4fe17ea (xem trên); đóng mục này.

## §11. R9 §7: thu gọn số hạng tuyến tính quá cỡ thay vì bỏ định nghĩa (ĐÃ KIỂM, 2026-12-18, cờ tắt)

Khảo sát check còn giữ ở tests/pass khi bật cả sáu cờ: 206 check chỉ phụ thuộc biến cục bộ (c0), trong đó
147 nằm trong đúng một tệp, `V3_long_add_chain_250.gt` (`x ≔ 1u32 + 1u32 + …`, 250 hạng). Nguyên nhân: bản
sửa V3 bỏ mọi định nghĩa có hơn `MAX_DEF_NODES` = 32 nút (với `Chk`, kết quả hơn 16 nút) để tránh bộ nhớ
O(n³). Biến tạm của `CheckedBinaryOp` là bộ đôi, không nằm trong `env`, nên bỏ định nghĩa là mất hẳn giá trị:
từ phép cộng thứ ~9 trở đi mọi check tràn bị giữ, dù toàn là hằng.

- **Sửa** (cờ `set_lin_compact`, `--lincomp`, `GT_LIN_COMPACT=1`): trong `arith_term`, kết quả cộng/trừ
  sắp quá cỡ (`> MAX_DEF_NODES / 2`) được đưa qua `env::lin` (hệ số ±1, tối đa 4 biến, hằng `I256` cộng có
  kiểm tràn) và dựng lại thành `c ± v₁ ± …`. Hai số hạng bằng nhau trên ℤ nên định nghĩa và cờ tràn dựng từ
  nó giữ nguyên nghĩa; không tuyến tính (nhân, hàm không diễn giải, hệ số khác ±1, quá 4 biến) thì giữ
  nguyên và bị bỏ như trước. Bộ nhớ vẫn bị chặn: số hạng sau thu gọn có tối đa 9 nút.
- Số liệu (`invbench`, cột: tổng, M7 xoá, invcheck xác nhận, invcheck thêm):

| | examples+apps+golden --pkg | tests/pass |
|---|---|---|
| tắt | 355, 252, 252, 4 | 1081, 362, 356, 104 |
| `--lincomp` | 355, 252, 252, 4 | 1081, 604, 451, 9 |
| sáu cờ | 355, 259, 259, 5 | 1081, 369, 363, 103 |
| sáu cờ + `--lincomp` | 355, 259, 259, 5 | 1081, 611, 458, 8 |

  Toàn bộ phần tăng nằm trong `V3_long_add_chain_250.gt` (so danh sách `--kept` theo tệp: chỉ tệp này
  đổi, 147 → 0 check giữ). Tệp đó: M7 xoá 249/249 thay vì 7 (95 check trước đây chỉ invcheck tìm ra).
  invcheck vẫn chỉ xác nhận 102: từ khối thứ ~100 trở đi hệ ràng buộc vượt giới hạn hàng của kernel
  (`gt_kernel::search::MAX_ROWS` = 400); không đổi kernel trong mục này.
- Đánh giá thẳng: đây là sửa một hệ quả phụ của V3 trên một tệp kiểm sức chịu, không phải mẫu hay gặp
  trong mã thật (examples không đổi). Giá trị chính: bỏ một nguồn mất chính xác âm thầm, chi phí thấp.
- Kiểm: `crates/gt-driver/tests/r9_lin_compact.rs` (chuỗi 40 phép cộng rồi `need(x) ⊳ x == 40u32`: tắt cờ
  còn N0901 và các N0601; bật cờ không còn; đối chứng `x == 41u32` vẫn có chẩn đoán; chuỗi nhân vẫn N0901).
  Oracle `gt-oblig` và `gt-invcheck` với bảy cờ (sáu cờ trước + `GT_LIN_COMPACT`): đều 2/2 ok. Bật mặc định
  cần anh Giang duyệt.


## §12. R9 §8: tóm tắt khoảng giá trị trả về của hàm (ĐÃ KIỂM, 2026-12-18, cờ tắt)

Sau §11, nhóm check còn giữ lớn nhất trong examples là `json::string` dòng 90 và 94:
`hexval(b[i+2]) * 4096u32 + …` giữ 12 check tràn. M7 quên kết quả mọi lời gọi (⊤ của kiểu), dù `hexval`
chỉ trả một khoảng hữu hạn nhỏ với mọi `u8` (ba nhánh `c - 48`, `c - 87`, `c - 55`, mỗi phép trừ đã có
check tràn nên kết quả không âm, và `c ≤ 255`).

- **Sửa** (cờ `set_ret_summary`, `--retsum`, `GT_RET_SUMMARY=1`): `build_prog_info` dựng đồ thị gọi của các
  thân `BodyKind::Fn` (chỉ `Callee::Fn`), duyệt hậu thứ tự, đánh dấu mọi hàm nằm trên chu trình. Với hàm
  không đệ quy có kiểu trả về nguyên, chạy `DomainQuery` trên thân và hợp khoảng của `_0` tại mọi khối
  `Return`; nếu cả hai cận hữu hạn thì ghi vào `ProgInfo.ret_iv`. Ở lời gọi, sau `forget_local(dest)`,
  khoảng tóm tắt được gán cho `dest`. Đúng đắn: khoảng tại `Return` là bất biến M7 đúng với MỌI lời gọi
  (tham số là ⊤ của kiểu, không dùng ngữ cảnh gọi), và hàm được phân tích trước bên gọi nên tóm tắt của
  hàm được gọi đã có khi phân tích nó. Hàm trên chu trình, gọi qua giá trị hàm hay phương thức trait
  không có tóm tắt (giữ ⊤ như trước).
- Số liệu (`invbench`, cột: tổng, M7 xoá, invcheck xác nhận, invcheck thêm):

| | examples+apps+golden --pkg | tests/pass |
|---|---|---|
| tắt | 355, 252, 252, 4 | 1081, 362, 356, 104 |
| `--retsum` | 355, 264, 252, 4 | 1081, 366, 356, 104 |
| bảy cờ (§11) + `--retsum` | 355, 271, 259, 5 | chưa đo |

  examples: đúng 12 check tràn ở `json::string` dòng 90, 94 được xoá (lớp "cả hai" 51 → 39), không check
  nào mới bị giữ. Thời gian tests/pass 48,8 s → 62,4 s (mỗi hàm phân tích thêm một lần).
- Ở bản đầu, invcheck chưa có tóm tắt hàm nên không xác nhận được các check mới xoá; §12b sửa điều này.
- Kiểm: `crates/gt-driver/tests/r9_ret_summary.rs` (`pick` trả 3 hoặc 15; `pick(7u8) * 268435456u32`: tắt
  cờ giữ N0601, bật cờ xoá; đối chứng nhân 300000000 vẫn giữ; `id` trả lại tham số nên tóm tắt là cả miền
  u32, vẫn giữ). Oracle `gt-invcheck` với tám cờ: 2/2 ok. Oracle `gt-oblig` với tám cờ: không chương trình
  nào lệch hành vi giữa bản cắt check và bản đủ check, nhưng hụt ngưỡng độ phủ của ô (pre, giữ): 98 < 100
  nghĩa vụ, vì tóm tắt chứng minh thêm tiền điều kiện nên ô "giữ" ít đi. Đây là ngưỡng hiệu chỉnh cho cấu
  hình mặc định, không phải lỗi đúng đắn; nếu bật mặc định thì cần tăng số chương trình sinh hoặc sửa bộ
  sinh để ô này đủ. Bật mặc định cần anh Giang duyệt.
  Đo lại 2026-12-20 với `GT_OBLIG_PROGRAMS=2500` (tám cờ): 2/2 ok, không lệch hành vi, ô (pre, giữ) = 119
  nghĩa vụ ≥ 100, mọi ngưỡng khác đạt. Vậy hụt ngưỡng ở 2000 chương trình chỉ do cỡ mẫu.

### §12b. invcheck tự xác nhận tóm tắt trả về (ĐÃ KIỂM, 2026-12-18)

- **Cách làm**: `Options::ret_goal` (lấy từ `ProgInfo.ret_iv` của chính thân đó qua `ret_goal_of`) là MỤC TIÊU
  `lo ≤ _0 ≤ hi`, chứng minh bằng kernel ở mọi `Return` trong lượt cuối (đường không khả thi cũng tính là
  đúng); bỏ cuộc ở đâu thì không xác nhận (`Outcome::ret_ok`). `Options::ret_iv` là GIẢ THIẾT ở lời gọi
  `Callee::Fn` (sau havoc, thêm `lo ≤ đích ≤ hi`), và chỉ chứa tóm tắt mà bộ kiểm đã tự xác nhận trên thân
  hàm được gọi. invbench và oracle duyệt thân theo `ProgInfo.ret_order` (hậu thứ tự đồ thị gọi, hàm được
  gọi trước). Hàm trên chu trình không có mục tiêu, nên không có vòng lập luận.
- Số liệu (`invbench`, cột: tổng, M7 xoá, invcheck xác nhận, invcheck thêm):

| | examples+apps+golden --pkg | tests/pass |
|---|---|---|
| tắt | 355, 252, 252, 4 | 1081, 362, 356, 104 |
| `--retsum` | 355, 264, **264**, 4 | 1081, 366, **360**, 104 |
| tám cờ | 355, 271, **271**, 5 | 1081, 615, 462, 8 |

  Tóm tắt: examples 14/14 được xác nhận; tests/pass 914/989 (tám cờ: 913/989). Sau §12b, invcheck xác nhận
  lại TOÀN BỘ check M7 xoá trong examples, kể cả 12 check `json::string`.
- Oracle `gt-invcheck` (đã sửa để duyệt theo `ret_order` và dùng tóm tắt đã xác nhận; bản đầu độc thu hẹp
  một cận của mục tiêu đi 1..5): chỉ `--retsum`: 2/2 ok, xác nhận 548 tóm tắt thật, 8 tóm tắt bị thu hẹp
  (thu hẹp mà vẫn đúng vì M7 không khít; không assert nào sai bị xác nhận). Tám cờ: 2/2 ok (546 và 9).
- Kiểm: `crates/gt-invcheck/tests/ret_summary.rs` (`[3, 15]` của `pick` được xác nhận, `[3, 14]` thì không;
  check tràn ở `main` chỉ được xác nhận khi có tóm tắt đã xác nhận).

## §13. R9 §9 (thử, KẾT QUẢ ÂM, 2026-12-20): diễn giải hàm trả `bool` bằng thân của nó

Ý tưởng: `hexval` giữ check tràn `c - 48` dưới `⎇ is_digit(c)` vì `is_digit` là nguyên tử không diễn giải.
Thử: với hàm trả `bool` không có `⊳`, không ghi vào tham số, trích mệnh đề "thân chạy xong không abort và
trả `true`" bằng chính `extract_contract` (chỉ giữ mệnh đề thuần số học trên tham số), và ở lời gọi trực
tiếp định nghĩa đích là mệnh đề đó với đối số thế vào.

- examples+golden: M7 xoá 252 → 253 (đúng `hexval` bb2); bảy cờ + `--retsum` + thử này: 271 → 272.
- tests/pass: không đổi (362).
- Có hại: với tám cờ, invcheck xác nhận 271 → 259. Khoảng trả về của `hexval` hẹp lại nên tóm tắt §12
  của nó không còn được invcheck chứng minh (invcheck không có định nghĩa này), kéo theo 12 check
  `json::string` mất xác nhận.
- Quyết định: KHÔNG giữ mã (lợi 1 check, phải thêm mô hình tương ứng vào invcheck mới không mất xác nhận).
  Bản vá để tái lập: `docs/research/patches/r9s9_preddef.patch` (áp lên 62f8025).

## §14. Bật mặc định (2026-12-20, anh Giang duyệt)

Sáu cờ bật mặc định: §3 `set_sum_rel`, §3b `set_fact_subst`, §5 `set_goal_fold`, §6b `set_join_iv`,
§7 `set_lin_compact`, §8 `set_ret_summary`. Công cụ đo (`invbench`, `r3a_infer`) bật cả sáu, `--r9-off` tắt cả để
đối chứng; oracle đọc `GT_<CỜ>=0` để tắt từng cờ. §1 (`--div`) vẫn tắt như trước. §6 (`set_vec_len`) ban đầu cũng
bật nhưng CI bắt lỗi nên đã tắt lại (mục cuối dưới đây).

**§2 (`set_deref_write_len`) vẫn TẮT.** Bật nó (một mình cũng vậy) làm `lib/random` hỏng: vòng Fisher–Yates
`⟳ n > 1usize ↓ n { … n ← n - 1usize; … s[n] ← …; s[j] ← …; }` bị E0702 oan. Ví dụ thu nhỏ (ĐÃ KIỂM):

```
ƒ shuffle(s: &![u64]) ! ∅ {
  μn ≔ s.len();
  ⟳ n > 1usize ↓ n { n ← n - 1usize; s[n] ← 1u64; s[0usize] ← 2u64; }
}
```

Một phép ghi qua `*s` thì không sao; hai phép ghi thì có. Lần theo zone (in tạm trạng thái từng câu lệnh): cuối
khối của phép ghi thứ nhất vẫn có `n − bóng = −1` và `n ∈ [1, MAX−1]`, nhưng trạng thái điểm cố định ở đầu khối kế
(sau `Assert 0 < len(*s)`) chỉ còn `n ∈ [0, MAX−1]` và mất quan hệ `n − bóng`. Tức là bước hẹp (narrowing) không cập
nhật khối đó khi độ dài lát của `s` được nối vào zone. Giả thuyết CHƯA KIỂM: `check_descending` từ chối cả lượt hẹp (một cạnh vào không bảo đảm trạng thái
mới của một khối) nên mọi khối giữ trạng thái sau widening. Để mục sau. Đây là mất chính xác
(từ chối oan), không phải lỗi đúng đắn.

Số đo với sáu cờ mặc định: `tests/pass` M7 xoá 609, chế độ `--checks=cross` xác nhận 452 (bảy cờ: 615/458) (test
`cross_checked.rs` đổi ngưỡng theo). Các test đối chứng nay chứng minh được đã đổi cho đúng ý định:
- `tests/fail/E0902_field_fact_invalidated_by_call_write.gt` và `field_facts.rs`: `zero()` trả 0 nên §8 biết
  kết quả và tiền điều kiện chắc chắn sai (E0901, mẫu mới `E0901_pre_false_via_return_summary.gt`); ca E0902 dùng
  hàm trả lại tham số.
- `contracts.rs`: đối chứng "không có ⊲" dùng hàm trả lại tham số.
- `decisions.rs`: hai ca biến đếm khởi tạo bằng hằng (nay giữ được quan hệ nhờ §6b) đổi thành xoá; thêm đối chứng
  tích luỹ có thể tràn (`s ← s + 2`, 200 vòng, u8).
- golden `contracts.txt`: bất biến `⋈ i <= n` của `inv` nay chứng minh được.
- oracle `gt-oblig`: `FULL_PROGRAMS` 2000 → 2500 để ô (pre, giữ) đủ 100 nghĩa vụ.
- cổng `failopen`: 26 mẫu mới (mã nghiên cứu R2/R7/R8/R9 và bộ tìm chứng chỉ) đã đọc từng chỗ, đều AN TOÀN, ghi ở
  `docs/fail_open_classification.tsv`; `docs/errors/E0901.md` liệt kê mẫu mới.

Kiểm (2026-12-20, VPS): test lõi `gt-oblig`, `gt-invcheck`, `gt-term`, `gt-rank` (49 bộ, gồm mọi oracle) qua; các test
`gt-driver` đã đổi qua; clippy `-D warnings`, fmt, cổng `nul expect doc deletions failopen track` XANH. Bộ đầy đủ của
`gt-driver` và các test so sánh corpus qua LLVM để CI chạy.

**§6 (`set_vec_len`) tắt lại (2026-12-20, CI lượt 2 đỏ, ĐÃ KIỂM).** Với §6 bật, `gt-driver/tests/llvm_sort.rs` hỏng ở
`n = 0`: thư viện sắp xếp bị E0603 (chỉ số ngoài biên CHẮC CHẮN) oan tại `s[j]` trong `⟳ j < s.len()`. Chạy từng cờ
một (tắt riêng §6 thì hết lỗi, chỉ bật §6 thì có lỗi) cho thấy chỉ §6 gây ra. Nguyên nhân suy ra từ dấu vết, CHƯA chứng
minh: độ dài `Vec` mà §6 biết (0 sau `Vec::new`) được nối sang lát của `as_slice`, nhưng lời gọi `s.len()` qua một lần
mượn lại (reborrow) không được nối với cùng độ dài đó; kết quả là trên nhánh được coi là tới được, chỉ số bị coi là chắc
chắn ≥ độ dài. Đây là lỗi ĐÚNG ĐẮN của phán quyết "chắc chắn sai" (P5: không được từ chối bằng một khẳng định sai), không
chỉ mất chính xác, nên §6 không được bật mặc định cho tới khi sửa và có test hồi quy cho mảng rỗng. Cùng lượt CI,
`llvm_vec` (`v.push(1); v.as_slice()[1]` thành E0603 lúc biên dịch thay vì abort lúc chạy) là hệ quả đúng của §6 và sẽ
cần đổi test khi §6 bật lại.

Cũng trong lượt đó, fixture `t_check` của `crates/rig/tests/rig.rs` chia cho `zero()` trả hằng 0: với §8 (tóm tắt giá trị
trả về) phép chia thành E0602 chắc chắn lúc biên dịch, đúng triết lý (lỗi chắc chắn là lỗi biên dịch). Fixture đổi thành
`zero(x)` trả lại tham số để vẫn kiểm đường "check lúc chạy".

### §14b. Gốc lỗi E0603 oan của §6 và bản sửa (2026-12-21, ĐÃ KIỂM, cờ vẫn TẮT mặc định)

Ví dụ nhỏ nhất (ĐÃ KIỂM bằng `gritc` có cờ bật):

```
ƒ main() → u64 ! {mem} {
  μar1 ≔ Arena::new();
  μx ≔ Vec::new(&ar1);
  s ≔ x.as_slice();
  μh ≔ 0u64;
  ⎇ 0usize < s.len() { h ← s[0usize]; }
  h
}
```

Nguyên nhân (đọc `root_of` trong `analysis.rs`): một lát chỉ dùng chung nguyên tử độ dài với gốc của chuỗi tái mượn khi gốc là THAM SỐ
không bao giờ bị gán lại. Ở đây `s` là local (đích của `as_slice`), nên `s` có nguyên tử riêng, và bản tái mượn `&*s` truyền cho
`s.len()` cũng có nguyên tử riêng. §6 gắn độ dài `Vec` (0) vào nguyên tử của `s`, nên `s[0]` bị coi là chắc chắn ngoài biên, còn phép
so `0 < s.len()` nói về nguyên tử kia nên không làm nhánh chết. Tắt cờ thì không ai biết độ dài, nên không có lỗi, chỉ giữ check.

Bản sửa: khi cờ §6 bật, gốc là local không phải tham số và gán đúng một lần cũng được dùng chung nguyên tử. Khi gốc bị gán lại, nguyên tử
của nó bị quên (thành không biết), nên bản tái mượn cũ không thể mang một sự kiện sai. Cờ tắt thì mã cũ chạy y nguyên.

Kiểm (VPS): ví dụ trên, biến thể có một `push` với `⎇ 1 < s.len() { s[1] }`, vòng `⟳ j < s.len()` và cả repro `llvm_sort` n = 0 đều
xanh khi bật cờ; đối chứng `push` một lần rồi đọc `s[1]` không chặn vẫn E0603; biến thể đẩy 7 phần tử rồi `⎇ 3 < s.len() { s[3] }`
được xoá check (1 ghi chú `N06xx` khi tắt cờ, 0 khi bật) và chạy ra 3. Oracle `gt-oblig` (2 test, 468 s) và `gt-invcheck` (2 test, 131 s) với `GT_VEC_LEN=1` qua. Test hồi quy ĐỎ khi bỏ bản sửa, XANH khi có.
Test hồi quy: `crates/gt-driver/tests/r9_vec_len_reborrow.rs`. Chưa bật §6 mặc định: còn phải đổi `llvm_vec`
(`v.push(1); v.as_slice()[1]` thành E0603 lúc biên dịch, đúng hệ quả) và chạy lại toàn bộ cổng, rồi xin anh Giang duyệt.

### §14c. CI lượt 3 (fd049a31) đỏ: LSP quá ngân sách vì §8 (2026-12-21, ĐÃ KIỂM)

`lsp_oracle` báo `E9901` cho `tests/pass/V3_long_add_chain_250.gt` (LSP: "chưa kiểm xong", ngân sách `T_CHECK` = 10 s) trong khi
`check --json` sạch. Đo trên VPS (bản release, cùng tệp): sáu cờ mặc định 11,6 s; tắt hết 6,4 s; chỉ tắt §8 7,1 s. Nguyên nhân: §8
phân tích thêm một lần thân của MỌI hàm nguyên để lấy khoảng trả về, kể cả `main` (ở đây là chuỗi 250 phép cộng), dù tóm tắt chỉ
được đọc ở lời gọi trực tiếp và không ai gọi `main`. Sửa (`ret_summaries` trong `gt-oblig/src/driver.rs`): bỏ qua hàm không có lời
gọi trực tiếp nào từ bất kỳ thân nào. Không đổi phán quyết nào (tóm tắt của hàm không ai gọi không bao giờ được đọc). Sau sửa:
6,3–8,2 s ở bản debug (như CI), ngang mức tắt hết cờ (máy VPS dao động khoảng ±1 s giữa các lần đo).
