# Đặc tả cho Claude Code: đưa R1 và R8 vào Grit

Người viết: Claude (nghiên cứu). Người làm: Claude Code. Nguồn sự thật: nhánh `research/open-problems`, commit `fb6229b` trở về trước.
Người dùng đã duyệt "Cả hai" (2026-12-15). KHÔNG merge vào `main` khi chưa hỏi người dùng.

## Quy tắc chung (cả hai đặc tả)

- Mỗi đặc tả một nhánh riêng tách từ `main`: `feat/r1-invcheck-crosscheck`, `feat/r8-ranking-accept`. Mỗi nhánh một PR nháp.
- Mã nguồn lấy từ `research/open-problems`: crate `crates/gt-invcheck`, `crates/gt-rank` (cherry-pick hoặc chép; giữ nguyên lịch sử tài liệu ở `docs/research/`).
- Kernel (`gt-kernel`) là TCB duy nhất: mọi "chứng minh" phải là chứng chỉ Farkas được `gt_kernel::check` chấp nhận. Bộ tìm và bộ đoán ở ngoài TCB.
- Fail-closed: bỏ cuộc (vượt ngân sách, `gave_up`) ⇒ hành vi cũ, không bao giờ nhận thêm.
- Quy tắc repo: không chạy hai `cargo` cùng lúc, `CARGO_BUILD_JOBS=2`, `--test-threads=2`; không `#[ignore]`, không force-push, không `reset --hard`.
  Chỉ số đo được mới ghi; chưa đo ghi "CHƯA KIỂM".

## Đặc tả R1: kiểm chéo việc M7 xoá kiểm tra

**Mục tiêu.** M7 (`gt_oblig::driver::analyze_program_with`) xoá một `Assert` khi bộ chứng minh của nó nói "luôn đúng". R1 thêm một người kiểm thứ hai,
độc lập về cách sinh bất biến: `gt_invcheck::check_body` (SSA theo vùng + Houdini + kernel).

**Hành vi.**
1. Thêm `Checks::CrossChecked` (hoặc cờ tương đương trong `gt_oblig::driver::Checks`), KHÔNG phải mặc định. Mặc định giữ nguyên từng byte đầu ra.
2. Ở chế độ đó, một `Assert` chỉ bị xoá khi CẢ HAI đồng ý: M7 xoá VÀ `check_body` báo `(bb, kind, true)` cho đúng khối đó.
   M7 xoá mà gt-invcheck không xác nhận ⇒ giữ `Assert` (an toàn hơn, chậm hơn một chút).
3. gt-invcheck chứng minh mà M7 không xoá ("thêm", hiện 104 trên `tests/pass`): KHÔNG xoá trong PR này, chỉ ghi số liệu.
4. Ứng viên bất biến: `DomainQuery::block_candidates(bb)` như `crates/gt-invcheck/examples/invbench.rs`. Tuỳ chọn: `gt_invcheck::options_for(b, &info)`
   (giữ `dead_paths = true`).

**Kiểm thử bắt buộc.**
- Toàn bộ test hiện có qua ở chế độ mặc định và ở chế độ mới.
- Test số liệu: chạy như `invbench tests/pass`, khẳng định "xác nhận" ≥ 356 trên 362 M7 xoá (số đo 2026-12-15).
- Test oracle hiện có của gt-invcheck (2 test, ~106 s release) phải qua.
- Test đột biến nhỏ: làm `check_body` luôn trả `false` ⇒ không `Assert` nào bị xoá ở chế độ mới (chứng tỏ cổng AND thật sự nối).

**Ngoài phạm vi.** Xoá thêm 104 kiểm tra; thay M7.

## Đặc tả R8: nhận thêm vòng lặp có hàm xếp hạng được chứng nhận

**Mục tiêu.** M8 (`gt_term::check_termination`, lỗi E0701 "biến thể tự suy luôn không giảm") hiện bác nhiều vòng dừng thật. R8 là một ĐƯỜNG NHẬN THÊM:
chỉ được gỡ E0701 của một vòng khi kernel chứng nhận vòng đó dừng. Không bao giờ thêm lỗi, không đổi E0702 (biến thể người viết `↓`).

**Hành vi.**
1. Với mỗi thân hàm có E0701 sau M8: `gs = gt_rank::guess(b)`; ứng viên bất biến = `block_candidates` + `gs.cands`;
   `(_, t) = gt_invcheck::check_body_term(b, &cv, &gs.rf, &opts)` với `opts = options_for(b, info)`.
2. Gỡ E0701 của vòng có đầu `h` CHỈ khi `t.heads` có mục `head == h` với `rank.is_some()`. Ánh xạ E0701 ↔ đầu vòng phải theo khối MIR, không theo span.
   Nếu không ánh xạ chắc chắn được ⇒ giữ lỗi.
3. Giả thiết cạnh vào (`entry_assumptions`): GIỮ như `options_for` trả về trong trình biên dịch (đúng chính sách M7: `⊳` được kiểm ở mọi nơi gọi).
   Chỉ rankbench mới xoá chúng vì oracle chạy `entry` với đầu vào tuỳ ý.
4. Đệ quy: R8 không xét; giữ nguyên xử lý của M8.
5. Bật sau cờ `--term=ranking` (hoặc tương đương), mặc định TẮT ở PR đầu. Đầu ra mặc định không đổi.
6. Thông báo khi R8 gỡ lỗi: không in gì ở chế độ thường; ở chế độ verbose in hàm xếp hạng `rank` đã chứng nhận.

**Ngữ nghĩa cần ghi vào tài liệu.** Chạm cận kiểu là abort, coi là dừng (giống M8). Lời gọi hàm coi như dừng (đệ quy do M8).
Lập luận đúng ở `docs/research/R8_RANKING.md` §2 và §8 (cạnh lùi không khả thi không cần giảm).

**Kiểm thử bắt buộc.**
- `rankbench 3000 strip narrow` (crate gt-rank, example): "R8 nhận mà cạn nhiên liệu" = 0; "M8 nhận, R8 bác" = 0; R8 nhận ≥ 1182.
  Chuyển phần khẳng định này thành test (có thể với N nhỏ hơn cho thời gian CI, ghi rõ N).
- Test ca cụ thể: một vòng không bao giờ vào (`μi ≔ 19u8; ⟳ i <= 14u8 { i ← a0; }`) và một vòng đếm lên tới cận — cả hai được nhận khi bật cờ.
- Test âm: một vòng vô hạn thật (`⟳ i < 10u8 { i ← i + 0u8; }` khi vào được) vẫn E0701 khi bật cờ.
- Đột biến: bỏ điều kiện `0 ≤ f(ghost)` trong `check_rf` ⇒ rankbench phải bắt được nhận sai. Ghi kết quả vào PR.

**Ngoài phạm vi.** Xếp hạng từ điển, tổng hợp hàm xếp hạng bằng LP (nghiên cứu tiếp, xem R8_RANKING.md §8 "Còn lại").
