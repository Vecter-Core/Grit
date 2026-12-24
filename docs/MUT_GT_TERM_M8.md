# MUT_GT_TERM_M8 — đo lại đột biến gt-term (M8), 2026-12-24

Đo toàn bộ `crates/gt-term/src/lib.rs` (không chỉ khoảng dòng GÓI 10) trên `main` `2499cba`, Linux, `tools/mut.py`, 3 worker trong container đám mây. Sổ từng đột biến: `docs/MUT_GT_TERM_M8.jsonl` (nguồn: 100% `tự động`, 0 tay).

| | số đột biến |
|---|---|
| tổng | 414 |
| không biên dịch (không tính) | 17 |
| bị giết bởi test có sẵn, lượt 1 (bộ nhanh) | 251 |
| bị giết lượt 2 (`limit_hint`, `ghost_limit_soundness`, `term_oracle` 150×3, cùng đợt test mới đầu) | 45 |
| bị giết lượt 3 (đợt test mới thứ hai) | 21 |
| còn sống | 80 |

Không tìm thấy chương trình không dừng nào bị mã gốc chấp nhận: mọi ca mới đều xanh trên mã gốc, nên không có FB mới.

Chưa chạy: `ghost_wide_oracle` (hơn 200 s mỗi lượt) không nằm trong bộ test đột biến; test ở crate khác (`llvm_diff_gtv::tiny_term_graph_batch`, corpus e2e) cũng không. Vài đột biến "bị giết" là do treo hoặc hết bộ nhớ (vòng Tarjan và union-find), tính là bị bắt như `mut.py` quy định.

## Lỗ hổng test theo hướng chấp-nhận-thêm đã đóng (`tests/mutants_m8.rs`)

- `↓` chỉ cần giảm ở MỘT cạnh lùi (`.all` → `.any`).
- Một vòng for-in che các vòng đứng sau trong thân hàm hoặc `□` (`continue` → `break`).
- Đệ quy qua hợp đồng của chính hàm, khi có `div`; đệ quy qua `Drop` khi mọi lời gọi tường minh đều giảm.
- Đệ quy generic chỉ tới được từ `□`; đệ quy sau một `drop` trong hàm generic chưa gọi.
- Hằng `□` bị tính sai phép cộng/trừ hoặc tràn kiểu rồi đưa cho bộ chứng minh.
- Chu trình hằng qua `drop` ngầm; `rankable` của vòng `⟳ { }` (R8 không được gỡ).

## 80 đột biến còn sống (dòng theo `lib.rs` tại `2499cba`)

Đây là lập luận đọc mã, CHƯA được chứng minh bằng máy.

**A. Không đổi phán quyết (chỉ thông điệp, giá trị không dùng, hoặc tương đương đại số)**
- 75 `<`→`<=`: `v <= 0` và `v < 0` chỉ khác ở `v = 0`, mà `0 <= max_val` nên vế sau đã đúng.
- 146, 184: biến không nguyên hoặc tích hai biến lọt vào `Term`; bộ chứng minh zone không chứng minh được nên vẫn đỏ, chỉ khác mã hoặc lời.
- 264: điều kiện `⟳` đã được kiểm kiểu là `bool`.
- 505, 539, 912: `size >= 1` đã suy ra từ `j != i` cùng SCC; `on[w]` luôn được ghi trước khi đọc; hợp nhất hai gốc trùng là phép rỗng.
- 848, 850: `edges` đã dài đúng `n` sau vòng dựng.
- 1177, 1325: `saw_const` được đặt lại trước mỗi lần dùng.
- 1358, 1411: `given` chỉ đổi loại nghĩa vụ (`Variant`/`LoopBound`), không đổi phán quyết.
- 1407, 1522, 1527, 1548: nội dung chuỗi, lời nhắc vượt giới hạn, đầu mút `span`.
- 1442, 1445, 1452 (`→ true`), 1455, 1480: thêm sự kiện "hằng `N` bằng giá trị của `N`" (vẫn đúng), chèn bảng rỗng, hoặc nhánh chỉ có một ứng viên.

**B. Thừa vì có lớp khác chặn cùng ca (phòng thủ nhiều lớp)**
- 429, 454: cạnh hợp đồng qua `drop` thì `drop` phải `! ∅` nên `bad_indirect` hoặc thiếu `↓` đã đỏ; lời gọi trait cụ thể trong hợp đồng hạ thành `Callee::Fn` (xử lý ở nhánh khác).
- 416, 447: nhánh lọc kiểu cụ thể; nhánh kia là tập cha.
- 672, 677, 686, 736, 786: instance đã được thêm từ `t.instances` (đo GÓI 11), thêm lần hai không tạo cạnh mới.
- 703: instance mẫu luôn có mọi đối số là tham số kiểu.
- 1234: `const_cycles` đỏ đệ quy qua hợp đồng độc lập với đồ thị instance.

**C. Chỉ chặt thêm (từ chối oan hoặc lùi về đồ thị bảo thủ), không nhận sai**
- 283, 284, 305, 291, 321: chỉ đổi tập ứng viên biến thể; M7 vẫn phải chứng minh ứng viên.
- 662, 815, 959, 1051: lùi bảo thủ sớm hơn hoặc thêm cạnh.

**D. Nhánh phòng thủ mà chương trình hợp lệ không tới (chưa có test chèn lỗi)**
- 709, 747, 755, 761, 767, 827, 830, 835, 900: instance không có thân, khối không terminator, kiểu còn tham số trong instance cụ thể, trait trong instance mẫu.
- 1108, 1120: MIR thiếu terminator (đã ghi ở GÓI 11: M7 phía sau vẫn chấp nhận nên không quan sát được).
- 1300 (`→ true`), 1312: thân không có chữ ký hàm.

**E. Chốt kiểm thử**
- 837: chốt `set_drop_trait_edges_for_test`, do `llvm_diff_gtv` (cần LLVM) kiểm.
