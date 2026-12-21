# R2 — Khoản vay sống theo vị trí (Polonius) và thử vi sai với borrowck NLL

Trạng thái: **mẫu thử xong, chỉ nghiên cứu** (feature `research-polonius` của `gt-borrowck`, KHÔNG bật mặc định, không có trong `gritc`).
Nhánh `research/open-problems`. Mọi số dưới đây ĐÃ KIỂM trên VPS (2026-12-15).

## 1. Câu hỏi

Borrowck hiện tại (M6, ADR-023) là NLL 2018: một khoản vay còn hiệu lực tại điểm P khi P thuộc *giá trị region* của nó — tập điểm
không phân biệt khoản vay đến region đó theo đường nào. Đó là gốc của dương tính giả "problem case #3" (ADR-023 §1: trả tham chiếu
có điều kiện). Câu hỏi: (a) một phân tích theo vị trí kiểu Polonius, dựng trên CÙNG ràng buộc, có luôn chặt bằng hoặc lỏng hơn NLL
một cách đúng đắn không; (b) nó gỡ được bao nhiêu dương tính giả; (c) borrowck thứ hai này có làm lộ lỗi của NLL không.

## 2. Thiết kế (`crates/gt-borrowck/src/polonius.rs`)

Giữ nguyên đầu vào của NLL: ràng buộc outlives `a : b` của `regions::Gen` (mỗi ràng buộc có vị trí, hoặc không vị trí = mọi điểm),
liveness theo local (`solve::live_before`), luật giết khoản vay của `LoanScope`. Chỉ thay câu hỏi "khoản vay L còn sống tại P":

```text
subset(a,b,P)   :- a : b tại P, hoặc không vị trí        (khoản vay chảy a → b)
subset(a,c,P)   :- subset(a,b,P), subset(b,c,P)
subset(a,b,Q)   :- subset(a,b,P), cạnh P→Q, sống(a,Q), sống(b,Q)
chứa_ra(o,L,P)  :- vay L vào o tại P
chứa_ra(o,L,P)  :- chứa_vào(o,L,P), ¬giết(L,P)
chứa_ra(b,L,P)  :- chứa_ra(a,L,P), subset(a,b,P)
chứa_vào(o,L,Q) :- chứa_ra(o,L,P), cạnh P→Q, sống(o,Q)
sống_vay(L,P)   :- chứa_vào(o,L,P)
```

`sống(o,P)`: o là region trong kiểu của một local sống trước P, hoặc o là region phổ quát (sống ở mọi điểm). Bộ kiểm truy cập
(`check.rs`) giữ nguyên; nó nhận một vị từ `live(khoản vay, điểm)` — NLL truyền "điểm thuộc giá trị region", R2 truyền `sống_vay`.
Lỗi region phổ quát (E0404 theo `end(U)`) vẫn tính bằng NLL cho cả hai. Phần sửa trong mã sản phẩm chỉ là truyền vị từ đó thay vì
`Values` (hành vi không đổi: toàn bộ test `gt-borrowck` mặc định qua, clippy sạch cả hai cấu hình).

## 3. Kết quả (`cargo test --release -p gt-borrowck --features research-polonius --test polonius_diff`)

| Bộ | Chương trình | Giống hệt NLL | Polonius nhận thêm (oracle sạch) | **Polonius nhận thêm mà oracle thấy vi phạm** | **Polonius báo THÊM lỗi** |
|---|---|---|---|---|---|
| Corpus `tests/fail` + `tests/pass` (qua M4/M5) | 942 | 942 | 0 | 0 | 0 |
| Bộ sinh ngẫu nhiên của oracle M6 (`progen`) | 6000 | 6000 | 0 | 0 | 0 |
| Bộ sinh nhắm mục tiêu (`polgen`, mới) | 6000 | 5248 | **358** (+394 ca bớt một phần mã lỗi) | **0** | **0** |

- Problem case #3 (`r ≔ &!m[0]; ⎇ c { ⏎ r; }; &!m[1]`): NLL báo E0402/E0403, Polonius chấp nhận. Biến thể có xung đột thật sau
  nhánh (`q ≔ &!m[1]; *r ← 1;`) vẫn bị Polonius báo E0402.
- `polgen`: hàm `h<'a>(m: &!'a W, c, d) → &!'a i32` với trả tham chiếu có điều kiện trong nhánh và vòng lặp, mượn lại `*m`, ghi qua `m`,
  gán lại biến tham chiếu, ghi qua `&!&i32`; `entry` dùng kết quả. Oracle động (thông dịch MIR có theo dõi khoản vay, 8 tổ hợp nhánh)
  thấy vi phạm ở 1860/6000 chương trình — bộ sinh có sức tấn công; NLL không chấp nhận chương trình vi phạm nào.
- 122/6000 chương trình `progen` bị NLL từ chối mà oracle sạch: Polonius KHÔNG gỡ được ca nào. Đúng như dự đoán: nguyên nhân đã biết
  (KNOWN_LIMITATIONS: `RegionSig` mô-đun hoá, liveness theo biến) nằm ở RÀNG BUỘC, không ở cách đọc ràng buộc.

### Đối chứng (bộ kiểm có bắt được Polonius sai không)

Biến môi trường `GT_POLO_BREAK` làm hỏng có chủ ý:

| Đối chứng | Bộ bắt được | Số ca Polonius nhận mà oracle thấy vi phạm |
|---|---|---|
| `flow`: bỏ bao đóng subset (khoản vay không rời region của phép mượn) | `polgen` 6000 | 1860 |
| `edge`: không đưa subset qua cạnh CFG | `progen` 6000; `polgen` 6000 | 134 (Dangling, qua `Sl<'a>`); 19 (WriteWhileBorrowed, qua `&!&i32`) |

Cả hai luật đều cần cho tính đúng và cả hai bộ sinh đều bắt được khi chúng bị tắt (bản đầu của `polgen` không có ghi qua `&!&T` nên
không bắt được `edge`; đã thêm).

## 4. Kết luận và đề xuất

1. **Polonius ⊆ NLL trên mọi ca đo:** 0 lỗi thêm trên 12 942 chương trình — nhất quán với lý thuyết (cùng ràng buộc, chỉ đọc theo
   vị trí). Borrowck thứ hai KHÔNG tìm ra lỗi mới của NLL; nhưng vì dùng chung bộ sinh ràng buộc `Gen`, nó cũng KHÔNG kiểm độc lập
   được `Gen` (nơi hai lỗ hổng cũ nằm). Kiểm độc lập `Gen` cần bộ sinh ràng buộc thứ hai — việc tiếp theo nếu muốn đi sâu.
2. **Độ chính xác:** gỡ problem case #3 và 358/6000 chương trình có trả tham chiếu có điều kiện, 0 vi phạm. Không gỡ được dương tính
   giả của bộ sinh chung.
3. **Đề xuất (CẦN DUYỆT):** chưa thay NLL. Nếu muốn, đưa Polonius vào như đường chấp nhận thêm (giống R8): NLL vẫn chạy trước, chỉ khi
   NLL báo lỗi khoản vay mới chạy Polonius; Polonius cũng báo thì giữ lỗi. Chi phí thời gian: chưa đo riêng (cả 12 942 chương trình
   kèm oracle chạy 52 giây). Trước đó nên chạy đột biến trên `polonius.rs`.
4. **Điều kiện cứng mutability bên trong** (KNOWN_LIMITATIONS) vẫn áp dụng y nguyên: Polonius đọc cùng ràng buộc nên không gỡ hay làm
   nặng thêm điều kiện đó.

## 5. Kiểm thử đột biến `polonius.rs` (2026-12-16)

Biến môi trường `GT_POLO_MUT=<tên>` (chỉ trong feature `research-polonius`) bật đúng một đột biến; rỗng = mã thật. Mỗi đột biến chạy cả
5 test của `polonius_diff` với `GT_POLO_PROGRAMS=6000` (corpus 942 + `progen` 6000 + `polgen` 6000). Bản gốc: 5/5 qua, 56 giây.
Script: `/root/polo-mut.sh` trên VPS (log `/root/polo-mut.log`).

"Nới" = đột biến làm Polonius ít khoản vay sống hơn (nguy hiểm: có thể nhận chương trình sai). "Chặt" = nhiều khoản vay sống hơn
(chỉ mất độ chính xác).

| Đột biến | Loại | Kết quả | Bị bắt bởi |
|---|---|---|---|
| `first_succ`: terminator chỉ đi nhánh đầu | nới | BẮT | progen 71 vi phạm, polgen 122 |
| `noclose`: bỏ bao đóng bắc cầu subset | nới | BẮT | progen 905, polgen 1347 |
| `kill_local`: gán `x` giết MỌI khoản vay của `x` | nới | BẮT | progen 3, polgen 15 |
| `kill_proj`: gán `x.f` cũng giết khoản vay qua `*x` | nới | BẮT | progen 2, polgen 15 |
| `issue_after_flow`: khoản vay mới không đi qua subset tại điểm vay | nới | BẮT | cả ba bộ |
| `flow_live_p`: xét sống của origin tại P thay vì Q | trộn | BẮT | cả ba bộ (thêm 189 lỗi + 1688 vi phạm) |
| `flow_nolive`: bỏ điều kiện origin sống | chặt | BẮT | corpus 897 lỗi thêm, problem case #3 |
| `loan_once`: điểm cố định khoản vay chỉ một lượt | nới | BẮT | progen 72, polgen 110 |
| `nouniv`: region phổ quát không sống mọi nơi | nới | **SỐNG** → nay BẮT | corpus `fail/E0404_param_holds_inner_ref` (sau khi vá test) |
| `noevery`: bỏ ràng buộc không vị trí | nới | **SỐNG** → nay BẮT | như trên |
| `subset_once`: subset không quay lại qua cạnh lùi | nới | **SỐNG** → nay BẮT | test dựng tay `polonius_subset_must_flow_around_back_edge` (40 000 polgen không bắt được) |
| `kill_after_issue`: giết sau khi vay tại cùng điểm | nới | SỐNG (tương đương) | — (40 000 polgen: 0 vi phạm) |
| `subset_a` / `subset_or` / `subset_none`: nới điều kiện sống của cạnh subset | chặt | SỐNG | — |
| `nostoragedead`: không giết khi `StorageDead` | chặt | SỐNG (tương đương) | — (40 000 polgen: 0 khác biệt) |
| `nocallkill`: không giết khi gán đích của lời gọi | chặt | SỐNG | — (40 000 polgen: 0 khác biệt) |

**Lỗ hổng tìm ra và đã vá.** Test corpus mang tên "keeps_every_bad_sample" nhưng KHÔNG kiểm điều đó: nó chỉ cấm Polonius báo thêm lỗi.
Hai đột biến nới `nouniv` và `noevery` làm `fail/E0404_param_holds_inner_ref` (ghi `&x` của biến cục bộ vào tham số `&!&i32`) mất lỗi
E0404, tức Polonius nhận một chương trình con trỏ treo, mà cả ba test vẫn qua. Đã thêm kiểm: mọi mẫu `tests/fail` có dòng
`// expect: fail EXXXX` mà NLL báo đúng mã đó thì Polonius cũng phải báo mã đó (716/716 mẫu fail có dòng này). Hai đột biến nay bị bắt.
Ghi chú: chỉ MỘT mẫu corpus canh hai luật này và cả hai bộ sinh không sinh được dạng "ghi tham chiếu cục bộ ra tham số" — đã thêm test
riêng `polonius_rejects_local_escaping_through_param` với ba biến thể (thẳng, trong nhánh, trong vòng lặp).

**Đột biến sống, đánh giá.**
- `kill_after_issue`: khoản vay `L` trên `*x` phát ra ở chính câu gán `x ← &!*x` bị giết ngay. Sau phép gán, đường dẫn `*x` chỉ tới
  đối tượng mới, nên không còn truy cập nào xung đột với `L` qua tên; khoản vay gốc vẫn được giữ qua subset. Polonius của rustc cũng
  xử lý như vậy (khoản vay bị giết tại điểm phát không lan sang điểm sau). Kết luận: tương đương.
- `nostoragedead`: sau `StorageDead(x)` không còn truy cập `x` hợp lệ, và khoản vay còn sống tại đó đã bị báo lỗi ngay tại điểm ấy, nên
  giữ khoản vay lâu hơn không đổi kết quả. Kết luận: tương đương.
- `subset_once` (nới, KHÔNG tương đương): 40 000 chương trình `polgen` không phân biệt được, nhưng một ca dựng tay thì có:
  `μpr ≔ &!s; ⟳ j in 0..2 { *pr ← &m.b.v; pr ← &!r; } m.b.v ← 1; use_i(*r);`. Ràng buộc từ `pr ← &!r` sinh ở CUỐI thân vòng; ở vòng
  thứ hai, `*pr ← &m.b.v` ghi vào `r` nên khoản vay `m.b.v` phải chảy vào region của `r`, việc này cần subset đi ngược qua cạnh lùi.
  Oracle xác nhận chương trình vi phạm (ghi `m.b.v` khi `r` còn trỏ vào nó); bản thật từ chối (E0406), đột biến nhận. Đã thành test
  `polonius_subset_must_flow_around_back_edge` (thẳng và trong nhánh). Bài học cho bộ sinh: `polgen` không gán lại biến `&!&` trong
  vòng lặp sau khi đã ghi qua nó; nên thêm dạng này nếu mở rộng `polgen`.
- `nocallkill`, `subset_a/or/none` (chặt): không bộ kiểm nào phân biệt được, kể cả 40 000 chương trình `polgen` (số chương trình
  Polonius nhận thêm giữ nguyên 2229). Chúng chỉ có thể làm Polonius kém chính xác hơn, không làm nó sai.

**Điểm đột biến:** 11/17 bị bắt sau khi vá (từ 8/17), 2 tương đương có lập luận, 4 sống không phân biệt được và cả 4 đều là đột biến
"chặt" (chỉ ảnh hưởng độ chính xác). **Mọi đột biến nới không tương đương đều bị bắt.** Ba đột biến nới từng lọt là dấu hiệu bộ kiểm
cũ thiếu: kiểm mẫu fail giữ lỗi, dạng thoát tham chiếu qua tham số, và subset qua cạnh lùi; cả ba đã có test.
