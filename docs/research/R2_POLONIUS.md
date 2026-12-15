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
