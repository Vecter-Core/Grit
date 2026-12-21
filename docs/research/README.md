# Dự án nghiên cứu Grit (nhánh `research/open-problems`)

Thư mục này là sổ nghiên cứu cho các vấn đề Grit còn để mở. Mỗi hướng có: câu hỏi, giả thuyết, cách kiểm chứng, tiêu chí thành công,
và kết quả ghi rõ **ĐÃ KIỂM** (đo/chạy thật, có lệnh tái lập) hay **SUY LUẬN** (lập luận, chưa đo). Không có số nào ngoài số đã đo.

Nguyên tắc: code nghiên cứu nằm trong crate riêng (hiện `crates/gt-invcheck`), KHÔNG nằm trên đường biên dịch, KHÔNG đổi hành vi của `gritc`.
Đưa vào trình biên dịch (thêm vào TCB, đổi mặc định `--checks`) là quyết định của chủ dự án.

## Danh mục vấn đề mở (nguồn trong repo)

| Mã | Vấn đề | Nguồn |
|---|---|---|
| R1 | Bất biến của M7 là TIN: kernel chỉ kiểm `giả thiết ⇒ mục tiêu`, giả thiết lấy từ điểm cố định của `analysis.rs` (~3000 dòng, 60–69 đột biến nguy hiểm) | `crates/gt-kernel/src/lib.rs`, `KNOWN_LIMITATIONS.md` (M7), `M7_DANGER_MUTANTS.md`, `GRIT_PLAN.md` §7 |
| R2 | Borrowck chưa có chứng minh; NLL đúng-nhưng-chưa-đủ, đột biến còn treo | `KNOWN_LIMITATIONS.md` (borrowck), tài liệu kế hoạch §6.2 |
| R3 | Hợp đồng tĩnh đầy đủ (SMT/WP) — 8.A | `GRIT_PLAN.md`; R3-a: `R3A_PRECONDITION_INFERENCE.md` |
| R4 | Chứng chỉ LRAT / bit-vector — 8.B | `GRIT_PLAN.md` |
| R5 | Chứng minh cho `⚠` (unsafe), hiện E1001 từ chối hết — 8.C | `GRIT_PLAN.md` |
| R6 | Đồng thời: race/deadlock, chưa có oracle — 8.D | `DECISIONS.md` (ADR-C12), `TSAN_FEASIBILITY.md` |
| R7 | Cận chi phí runtime — 8.I (bước 1–4: cận số vòng, cả thân, theo tham số từ R8, xem `R7_BOUNDS.md`) | `GRIT_PLAN.md` |
| R8 | M8 kết thúc: biến thể chỉ là tổng tuyến tính ±1, không nhân; `term_oracle` từ chối 555/1500 chương trình CÓ kết thúc (R8 gỡ được các chặn oan đã ghi, kể cả giới hạn 24 biến: `R8_RANKING.md` §11; nguyên nhân gốc và bản sửa cho E0702 với local chép từ trường: §12; vòng điều khiển bằng cờ bool và điều kiện ghép dùng như giá trị: §13) | `KNOWN_LIMITATIONS.md` (M8) |
| R9 | Độ chính xác M7 (khoảng + zone, `ZONE_MAX_VARS` = 24). Khảo sát check còn giữ và §1 sự kiện chia hằng (cờ tắt mặc định): `R9_SURVEY_KEPT_CHECKS.md` | `crates/gt-oblig` |
| R10 | In số thực ngắn nhất | `ROADMAP.md` |
| R11 | Bố cục/hiệu năng (8.G, D2/D4) | `GRIT_PLAN.md` |
| R12 | Bộ thông dịch bóng kiểu Miri | tài liệu kế hoạch §6.1 |
| R13 | Tự host / DDC (8.H) | `GRIT_PLAN.md` |
| R14 | Học từ Rattle (Anthropic, 12/2026), lọc theo P1–P8: nhận / đề xuất / không nhận; Agent Skill viết Grit | `R14_RATTLE_LESSONS.md`, `.claude/skills/grit-write/SKILL.md` |

## Thứ tự ưu tiên và lý do

1. **R1 — bất biến được chứng nhận.** Lợi lớn nhất cho tuyên bố an toàn: đưa `analysis.rs` ra khỏi TCB của việc XOÁ check, làm các đột biến
   nguy hiểm của M7 không còn nguy hiểm, mở đường cho `--checks=proven` thành mặc định. Dùng lại kernel Farkas có sẵn. → `R1_CERTIFIED_INVARIANTS.md`.
2. **R8 — hàm xếp hạng tuyến tính tổng hợp bằng Farkas** (Podelski–Rybalchenko 2004). Cùng loại chứng chỉ, cùng kernel; nền cho R7.
3. **R2 — borrowck thứ hai độc lập** (kiểu Datalog/Polonius) để kiểm thử vi sai với borrowck hiện tại.

Các hướng còn lại ghi nhận, chưa mở.

**Thứ tự v2 (2026-12-16, sau khảo sát R9, ĐÃ KIỂM số):** R1, R8, R2 đã có mẫu thử. Khảo sát check còn giữ (`R9_SURVEY_KEPT_CHECKS.md`)
cho thấy trong một hàm M7 gần bão hoà; phần lớn check còn giữ phụ thuộc tham số (342/615 ở `tests/pass`, 39 + 51/99 ở `examples`).
Vì vậy tiếp theo là **R3-a** (suy tiền điều kiện tự động, chỉ dùng khi chứng minh được ở mọi điểm gọi), rồi các mục nhỏ của R9, rồi R3-b.
Chi tiết và lý do: `R9_SURVEY_KEPT_CHECKS.md` §6.

## Kế hoạch từng hướng

### R1
- Câu hỏi: có thể kiểm, bằng một bộ kiểm NHỎ dùng kernel Farkas, rằng mọi check M7 xoá đều đúng, mà KHÔNG tin bộ phân tích?
- Giả thuyết: bất biến của M7 (khoảng, zone, sự kiện tuyến tính) phần lớn là quy nạp; lọc Houdini + kernel đủ xác nhận phần lớn check bị xoá.
- Kiểm chứng: (a) đo tỉ lệ check M7 xoá mà bộ kiểm xác nhận trên `tests/pass`; (b) oracle: chương trình ngẫu nhiên, không check thất bại
  nào lúc chạy được xác nhận, kể cả khi ứng viên bị đầu độc.
- Thành công: ≥ 95% check xoá được xác nhận, oracle 0 lỗi trên ≥ 3000 chương trình. **Trạng thái: đạt (xem file R1).**

### R8
- Câu hỏi: tổng hợp hàm xếp hạng tuyến tính (kể cả không phải `n - i` đơn giản) cho vòng lặp của M8, chứng chỉ do kernel kiểm?
- Giả thuyết: phần lớn 555 chương trình bị từ chối có hàm xếp hạng tuyến tính trên biến vòng lặp; Farkas tìm được.
- Kiểm chứng: chạy trên đúng bộ `term_oracle`, đếm số được nhận thêm; oracle: chương trình không kết thúc không bao giờ được nhận.
- Thành công: nhận thêm ≥ 50% trong 555, 0 chương trình không kết thúc bị nhận. **Trạng thái: mẫu thử xong** — xem `R8_RANKING.md`: trên 3000 chương trình (kiểu u8/i8), trong 656 chương trình không đệ quy mà M8 bác và chạy thử đều dừng, R8 chứng nhận 509 (77,6 %); 0 chương trình R8 nhận mà chạy thử lặp mãi.

### R2
- Câu hỏi: một borrowck thứ hai viết theo quan hệ Datalog có đồng ý với borrowck hiện tại trên toàn bộ test và chương trình sinh ngẫu nhiên?
- Kiểm chứng: thử vi sai; mọi bất đồng được phân loại (lỗi borrowck cũ / lỗi borrowck mới / khác biệt chủ ý).
- **Trạng thái: mẫu thử xong** — xem `R2_POLONIUS.md`: 12 942 chương trình, Polonius không bao giờ báo thêm lỗi; nhận thêm 358/6000 chương trình nhắm mục tiêu, oracle sạch cả 358.

**Cập nhật 2026-12-16 (R3-a, ĐÃ KIỂM số):** mẫu thử suy `⊳` giảm check 103 → 96 trên `examples/` ở chế độ an
toàn (mọi điểm gọi phải chứng minh được), 103 → 87 ở chế độ dời check lên điểm gọi; `tests/pass` 732 → 732 (an toàn), 732 → 730 (dời)
(check ở `main` hoặc hàm không ai gọi). Chỉ chế độ an toàn giữ ngữ nghĩa; cộng R9 §1 thì 103 → 94. Đã đo và rút đề xuất
nới E0902 (chỉ giúp chế độ không an toàn). Thứ tự tiếp: suy ngược theo bất biến vòng lặp → rút gọn mệnh đề → các mục nhỏ của R9 → R3-b.

**Kế hoạch v3 (2026-12-21, sau R14):**
1. R9 §6 bật mặc định: gốc lỗi E0603 oan đã sửa (R9 §14b). Còn đổi `llvm_vec` (đọc ngoài biên chắc chắn thành lỗi biên dịch, đúng
   triết lý), chạy cổng đầy đủ, rồi xin anh Giang duyệt.
2. R14 B4: `--explain-kept`, in khoảng/zone của biến tại mỗi check còn giữ. Mẫu thử trước trong `gt-invcheck/examples` (không đổi
   `gritc`), đo trên `examples/`: bao nhiêu check có thể gỡ bằng một `⊳` hoặc một điều kiện chặn mà thông tin in ra gợi ý.
3. R14 B5: bắc cầu "không còn check chưa chứng minh" qua đồ thị gọi (160/238 hàm mới tính thân hàm) để biết dấu "không abort" phủ được
   bao nhiêu hàm thật; sau đó mới đề xuất cú pháp.
4. R14 B2: phán quyết JSON liệt kê thứ nó tin (check còn giữ theo loại, `#allow`, intrinsic trusted đã dùng).
5. R9 §2 (cờ `dwl`): tìm gốc E0702 oan ở Fisher–Yates (giả thuyết: `check_descending` từ chối lượt hẹp).
6. R14 B1 → R2-b: borrowck xuất chứng chỉ cho bộ kiểm nhỏ (hướng lớn, viết đặc tả trước).
