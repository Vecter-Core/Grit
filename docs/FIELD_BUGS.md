# Quy trình hồ sơ lỗi thật (ADR-029 Q65)

Mọi bug thật gặp khi dùng gritc/M10 trở đi đều có HỒ SƠ và TEST HỒI QUY trước khi sửa. Không sửa lặng lẽ.

## Mỗi bug = một mục dưới đây, theo mẫu
- **Mã:** `FB-<số tăng dần>`; **Ngày:**; **Người gặp / ngữ cảnh:** (chương trình đang viết, lệnh gritc, backend).
- **Triệu chứng (số thật):** đầu ra, mã thoát, backend (`llvm`/`interpreter`), phán quyết.
- **Chương trình tối thiểu tái hiện:** nguồn `.gt` ≤ 30 dòng (đưa vào `tests/` khi sửa).
- **Phân loại:** (a) sai tích cực/âm tính của checker (M4–M9) — nghiêm trọng nhất nếu âm tính giả (chương trình sai được chấp nhận); (b) codegen/gt-rt sai (E1101 hay kết quả sai khi chạy); (c) công cụ/môi trường; (d) tài liệu/thông báo.
- **Nguyên nhân gốc:** (không né bằng đổi tên / thêm ngoại lệ — truy ra gốc).
- **Sửa + test hồi quy:** commit, tên test (≥ 1 test mới mà TRƯỚC sửa thì đỏ).
- **Ảnh hưởng tới điều kiện cứng:** có chạm điều kiện mutability bên trong / `--checks=all` / cổng ĐỎ-ICE không? Nếu có phải báo Giang.

## Danh sách
### FB-1 — ICE giả (E9901) trong borrowck cho mọi hàm có `⊳`/`⊲` và tham số tham chiếu (2026-10-13)
- **Triệu chứng:** `ƒ h(xs: &[u32], p: u32) → u32 ! ∅ ⊳ p <= 3u32 { p }` ⇒ `gritc check` phán quyết ICE: "chốt chặn phòng thủ bị chạm tới: tham số không khớp RegionSig của chính hàm" (borrowck `main::h⊳0`). Fail-closed nên không có chương trình sai nào lọt, nhưng chương trình HỢP LỆ bị từ chối. ~40% chương trình của bộ sinh oracle M7 dính khi so sánh codegen.
- **Phân loại:** (a) checker M6 (sai tích cực dạng ICE), tìm thấy bằng so sánh ngẫu nhiên codegen ≡ thông dịch (không phải do người dùng).
- **Nguyên nhân gốc:** thân hợp đồng (`Body.kind = Pre/Post`) có `node` = nút của hợp đồng, nhưng `RegionSig` được lập theo nút của HÀM; `gt-borrowck/src/regions.rs::setup_universals` tra `regions.get(&body.node)` ⇒ không thấy ⇒ coi tham số có vị trí region là "không khớp". M6 không có mẫu `⊳` + tham số tham chiếu nên không lộ.
- **Sửa:** thêm `Body.sig_node` (nút của hàm có chữ ký; = `node` với hàm/const/static, = hàm chứa với `⊳`/`⊲`); borrowck tra theo `sig_node`; codegen dùng `sig_node` để lấy tham số kiểu.
- **Test hồi quy:** `tests/pass/FB1_ok_pre_with_slice_param`, `FB1_ok_pre_with_ref_param`, `FB1_ok_post_with_ref_param` (cả ba ĐỎ ICE trước sửa, XANH sau), chạy qua corpus của gt-driver; so sánh ngẫu nhiên `gt-driver/tests/llvm_diff.rs` giữ không cho ICE (coi ICE là bất đồng).
- **Vì sao lọt qua các lưới cũ (ghi theo lệnh của Giang 2026-10-13):** (1) bộ sinh của oracle M6 (`gt-borrowck/tests/support/progen`) KHÔNG sinh hợp đồng `⊳`/`⊲`; (2) bộ sinh của oracle M7 (`gt-oblig/tests/support/obgen`) CÓ sinh `⊳`/`⊲` cùng tham số lát/tham chiếu nhưng oracle chỉ chạy M4→M5→M7, KHÔNG chạy borrowck; (3) corpus M6 không có mẫu nào kết hợp hợp đồng với tham số tham chiếu. Không lưới nào chứa TỔ HỢP (hợp đồng × tham số tham chiếu/lát × borrowck).
- **Lưới mới:** oracle M7 (`gt-oblig/tests/oracle.rs`) nay chạy thêm `gt_borrowck::check_program` trên MỌI chương trình sinh ra và cấm E9901 (E04xx hợp lệ vẫn được phép vì chương trình ngẫu nhiên có thể bị từ chối đúng). KIỂM BẰNG TẮT BẢN SỬA: đổi `regions.rs` về tra `body.node` ⇒ oracle ĐỎ ngay ở seed #1 ("ICE trong borrowck `main::h1⊳0`: … tham số không khớp RegionSig"), bật lại ⇒ xanh (198 s cả bộ).
- **Chạm điều kiện cứng?** Không (chỉ bỏ từ chối thừa; không làm checker lỏng hơn cho chương trình sai: RegionSig đúng của hàm được dùng).


### (2026-10-13) Công cụ 2 (JSON): KHÔNG phát hiện bug sai-đúng nào của gritc/codegen
Viết `examples/json` (330 dòng) và so sánh với tham chiếu Rust + serde_json trên ~900 tài liệu (gồm 700 đột biến ngẫu nhiên, lồng tới 1 triệu tầng): 0 bất đồng. Các điểm vướng gặp là KHOẢNG TRỐNG/ràng buộc có chủ đích (E0702 bảo thủ, che tên biến thể, thiếu `Vec/String/f64`), ghi ở `docs/DOGFOOD.md` #11–#17, không phải bug cần test hồi quy. Số liệu "0 bất đồng" chỉ nói về lớp đầu vào đã thử; không chứng minh tool đúng với mọi tài liệu.

### FB-2 — IR Guard từ chối nhầm lời gọi hàm hợp đồng (tên Unicode) (2026-10-13)
- **Triệu chứng:** sau khi thêm luật "mọi lời gọi tới hàm chỉ khai báo phải là `llvm.*`/runtime", `gritc build/run` (backend llvm) trên chương trình có `⊳`/`⊲` mà M7 giữ kiểm tra lúc chạy ⇒ ĐỎ E1101 "lời gọi hàm ngoài `main::h1\E2\8A\B20#3`", không có exe. Chương trình hợp lệ bị từ chối (fail-closed, không có chương trình sai lọt).
- **Phân loại:** (b) gt-guard (do chính luật mới của tôi): lấy tên hàm đích từ DẠNG CHỮ của lệnh (`print_to_string`) trong khi LLVM in tên có byte không ASCII ở dạng thoát `\E2\8A\B2` ⇒ `module.get_function(tên_thoát)` không thấy ⇒ coi là hàm ngoài.
- **Phát hiện bởi:** test so sánh `llvm_diff::permanent_and_small_fixed_batch` trong cổng đầy đủ (seed #4 của lô cố định). Các test Guard viết tay trước đó KHÔNG có hàm tên Unicode nên không lộ — cùng kiểu "tổ hợp chưa có trong lưới" như FB-1.
- **Nguyên nhân gốc / sửa:** lấy tên bằng API (`CallSiteValue::get_called_fn_value().get_name()`), không bằng chữ; cũng loại cách đoán `@tên(` khỏi `callee_name`.
- **Test hồi quy:** `gt-guard/tests/guard.rs::unicode_named_functions_are_resolved_by_api_not_by_printed_text` (có thân ⇒ chấp nhận; chỉ khai báo tên Unicode ⇒ từ chối), `gt-driver/tests/llvm.rs::contract_functions_with_unicode_symbol_names_pass_the_guard`.
- **Hệ quả:** bản đột biến gt-guard đã chạy TRƯỚC sửa (57 mutant, 56 giết) là của hàm `callee_name` CŨ ⇒ phải chạy lại sau sửa (xem PROGRESS).

## FB-3 — `⊐ <'a> Ord for Line<'a> { ƒ cmp(&self, o: &Line<'a>) … }` bị E0311 oan (2026-10-14, gặp khi viết kiểu bọc cho sortlines)
- **Ngữ cảnh:** bộ sinh `llvm_diff_gtv` (loại `vec_line_sort`), `gritc check`.
- **Triệu chứng:** `E0311 hứa về lifetime ít hơn trait: region của kết quả phụ thuộc vào đầu vào khác với chữ ký của trait` cho tham số viết tường minh `o: &Line<'a>`; viết `o: &Self` thì XANH. Kết quả trả về là `Ordering` (không có region) nên lỗi là SAI TÍCH CỰC (từ chối chương trình đúng); fail-closed, có cách né.
- **Tái hiện tối thiểu:** `▢ Line<'a> { b: &'a [u8] }` / `⊐ <'a> Copy for Line<'a> { }` / `⊐ <'a> Ord for Line<'a> { ƒ cmp(&self, o: &Line<'a>) → Ordering ! ∅ { … } }`.
- **Phân loại:** (a) sai tích cực của checker M4.5 (không phải âm tính giả ⇒ không mất soundness).
- **Nguyên nhân gốc:** `region.rs::slots` đánh dấu vị trí region "đến từ `Self`" CHỈ cho `TypeKind::SelfType`; trường hợp người dùng viết lại chính kiểu của impl (`Line<'a>`) không được nhận là `Self`, nên số vị trí region của tham số ở impl (2: `&` và `'a`) khác của trait (`&Self`: 1 vị trí không-Self + 1 vị trí Self bị lọc) ⇒ `regions_compatible` trả `false`.
- **Sửa:** CHƯA làm. Cần nhận ra "đường dẫn trùng kiểu của impl với đúng các lifetime của impl" là `Self` (cần DefId đã giải ở `slots`, hiện chỉ có AST) — là thay đổi trong kiểm tra chữ ký trait/impl liên quan soundness; để thiết kế riêng. Né: viết `&Self`. Test hồi quy sẽ viết cùng bản sửa; hiện ghi nhận ở `docs/KNOWN_LIMITATIONS.md`.
- **Ảnh hưởng điều kiện cứng:** không (không chạm mutability bên trong, `--checks=all`, cổng ĐỎ/ICE).

## FB-4 — `u8 as char` không hạ được ở codegen (2026-10-14, gặp khi dựng `examples/wordfreq`)
- **Triệu chứng:** `rig build` ⇒ `backend llvm chưa hỗ trợ: ép kiểu Int(U8) → Char` (thoát 3, không exe); `gritc check`/thông dịch XANH và chạy đúng. Khoảng cách giữa hai backend (fail-closed, không sai ngầm).
- **Tái hiện tối thiểu:** `ƒ main() → u32 ! ∅ { c ≔ 200u8 as char; c as u32 }` (backend llvm).
- **Phân loại:** (b) codegen thiếu (không phải sai tích cực/âm tính của checker); fail-closed.
- **Nguyên nhân gốc:** `Cg::cast` chỉ nhận cặp (số nguyên/bool/char → số nguyên); đích `Char` chưa được xử lý dù M4 cho phép `u8 as char` (mọi u8 là giá trị vô hướng hợp lệ) và thông dịch đã có.
- **Sửa + test hồi quy:** `Cg::cast` nới không dấu u8 → i32 (và `cast_fits` luôn đúng cho cặp này). Test `gt-driver/tests/llvm_text.rs::{u8_as_char_lowers_and_encodes_latin1_scalars, u8_char_round_trip}` (hai backend, số tính tay 6195 và 200): ĐỎ khi bỏ bản sửa (đã thử), XANH khi có.
- **Ảnh hưởng điều kiện cứng:** không.

## FB-5 — `x as i64` từ số thực được M4 CHẤP NHẬN trái Q70 (ÂM TÍNH GIẢ, tìm thấy muộn) (2026-10-14, gặp khi dựng `f64`)
- **Triệu chứng:** `x ≔ 1.5f64; x as i64` ⇒ `gritc check` xanh (chỉ ghi chú N0604); quyết định Q70 cấm `as` số thực → nguyên (chỉ `to_i64` trả `Option`). Tương tự `f32` và `%` trên số thực: M4 chấp nhận rồi mới hỏng ở codegen.
- **Phân loại:** ÂM TÍNH GIẢ của checker M4 (trái quyết định thiết kế). An toàn bộ nhớ không bị ảnh hưởng: cast mất thông tin vẫn bị `CastLossy` bắt lúc chạy (lớp phòng thủ thứ hai).
- **Vì sao lọt qua M4/M7:** KHÔNG có mẫu nào (fail hay pass) dùng `as` từ số thực sang nguyên; `cast` ở M4 coi mọi cặp số là hợp lệ; M5/M7 chỉ sinh/chứng minh `CastLossy`, nên không bao giờ sai ngầm nhưng cũng không phản ánh quyết định cấm. Không có test cho từng ô của bảng ép kiểu.
- **Sửa + hồi quy:** E0319 ở `check/expr.rs::cast`; test `float_restrictions_are_e0319` và 4 mẫu `tests/fail/E0319_*`.

## FB-6 — `Option::unwrap` không dùng được trên `Option` chưa chứng minh `is_some` (E0902) (2026-10-14, gặp khi kiểm "dùng được thật")
- **Triệu chứng:** `ƒ f(o: Option<u64>) → u64 ! ∅ { o.unwrap() }` ⇒ ĐỎ `E0902` ("đối số không sao chép được nên không gọi được hợp đồng lúc chạy"); `⎇ o.is_some() { o.unwrap() }` ⇒ xanh.
- **Phân loại:** FAIL-CLOSED (từ chối chương trình có hợp đồng không kiểm được lúc chạy), hạn chế thư viện/thiết kế: hợp đồng `⊳ self.is_some()` của `unwrap(self)` cần đối số `Copy` để chạy lúc chạy, mà `Option<T>` không `Copy`. Không phải bug an toàn.
- **Né:** `⌥` tường minh hoặc bọc trong `⎇ o.is_some()`. Ưu tiên thấp; ghi để người viết công cụ biết (STATUS.md mục b.5).

## FB-7 — gt-term/M7: "tập nghĩa vụ RỖNG hoặc BỊ CẮT" không được phân biệt với "đã chứng minh" (2026-10-15; lệnh Giang B)
- **Giả thuyết ban đầu của lệnh:** gt-term chấp nhận vòng lặp khi M7 không sinh nghĩa vụ nào ⇒ chương trình không dừng có thể lọt. **Đo thật:** (1) với M7 hiện tại KHÔNG tìm được chương trình thật nào bị chấp nhận sai theo đường này: tập `judged` rỗng ⇔ M7 chứng minh KHÔNG có cạnh lùi khả thi tới đầu vòng (vòng chạy tối đa một lượt, ví dụ thân không bao giờ vào được: `μi ≔ 19u8; ⟳ i <= 16u8 ∧ i < 12u8 ↓ i {…}`) — chấp nhận là ĐÚNG (và là hành vi mà bộ sinh `term_oracle` dựa vào: gom rỗng ⇒ từ chối làm số chương trình chấp nhận tụt 300+ ⇒ 121 trên 2000). (2) NHƯNG sự chấp nhận đó chỉ là hệ quả NGẦM của việc không có nghĩa vụ; không có khẳng định tường minh nào từ M7. Tiêm lỗi `set_drop_variant_obligations_for_test` (nuốt mọi nghĩa vụ biến thể) với logic CŨ: gt-term chấp nhận vòng lặp ĐỨNG YÊN (`⟳ i < n ↓ n - i { }`) và bộ sinh `term_oracle` tự bắt ở chương trình #6 ("ĐƯỢC CHẤP NHẬN nhưng không dừng"). ⇒ **fail-open CÓ THẬT khi nghĩa vụ bị mất/cắt do một lỗi M7 trong tương lai**, dù hiện không có đường tự nhiên.
- **Sửa:** `BodyReport::no_back_edge_heads` (M7 KHẲNG ĐỊNH TƯỜNG MINH đầu vòng nào không có cạnh lùi khả thi); gt-term chỉ chấp nhận tập rỗng khi đầu vòng nằm trong tập đó; rỗng mà không có khẳng định ⇒ E0701/E0702. Test: `gt-term/tests/fault_dropped_obligations.rs` (đỏ với logic cũ, xanh sau sửa), `term_oracle` với `GT_TERM_DROP=1` (đỏ với logic cũ ở #6, xanh sau sửa).
- **Phát hiện thêm (hành vi thật khác giả thuyết): vượt `GHOST_MAX_VARS = 8` KHÔNG bị chấp nhận mà bị CHẶN NHẦM** — vòng lặp ĐÚNG thứ 5 trở đi trong một hàm (mỗi vòng 2 biến bóng) bị E0702/E0701 (dương tính giả, fail-closed). Đã nâng `GHOST_MAX_VARS` 8→24 (= `ZONE_MAX_VARS`; **hiệu chỉnh 2026-10-15:** bản đầu của tôi nâng lên 32 và ghi "≈ 16 vòng" là SAI — đo thật cho thấy giới hạn hiệu dụng là 24 biến = 12 vòng hai biến vì chỉ 24 biến đầu vào zone); vượt 24 vẫn bị từ chối có kiểm soát (KNOWN_LIMITATIONS).
- **Cũng sửa (fail-open phụ):** gt-term `has_back_edge` coi khối thiếu terminator là "không có cạnh lùi" ⇒ nay coi là CÓ; thân có vòng lặp mà không có chữ ký hàm ⇒ E9901 thay vì bỏ qua; gt-effects: khối thiếu terminator ⇒ E9901 (trước: bỏ qua lời gọi ⇒ mất hiệu ứng), `Mutex::with` không xác định được hàm đối số ⇒ E9901 (trước: `return` im lặng ⇒ không kiểm thứ tự khoá), impl↔trait thiếu ⇒ E9901; gt-oblig: biến bóng không biết kiểu nguyên không còn bị khai báo `u64` (giả thiết "không âm" không cơ sở) mà để khoảng `top`.
- **Vì sao lọt qua M8 và bộ sinh:** bộ sinh chỉ kiểm "chấp nhận ∧ phân kỳ" trên chương trình mà M7 chạy BÌNH THƯỜNG; không có kịch bản "nghĩa vụ bị mất/cắt". Nay `term_oracle` có chế độ `GT_TERM_DROP=1` (tiêm lỗi) và `fail_closed_loops.rs` kiểm vòng lặp vượt giới hạn.

## FB-8 — thông dịch MIR không so sánh THỨ TỰ được trên `char` (2026-10-16; phát hiện bởi bộ kiểm std)
- **Triệu chứng:** `'a' < 'b'` qua cổng xanh, exe LLVM chạy đúng, nhưng `gt-mir::interp` trả `Flow::Bug("binop Lt trên Char(97) Char(98)")` (chỉ `==`/`≠` có nhánh chung). Bộ kiểm `std_lib` (`Ord for char`, ba nguồn) lộ ra ở lần chạy đầu: 4/4 chương trình ngẫu nhiên bất đồng.
- **Phân loại:** lỗi của CÔNG CỤ ĐỐI CHIẾU (thông dịch tham chiếu), KHÔNG phải của codegen hay checker an toàn; không phải false negative. Ảnh hưởng: mọi bằng chứng "thông dịch ≡ LLVM" trước đó không phủ so sánh thứ tự `char` (corpus/bộ sinh cũ không dùng).
- **Sửa:** nhánh `(V::Char, V::Char)` trong `binop`. Test hồi quy `crates/gt-mir/tests/interp_char_compare.rs` (13 so sánh), commit ĐỎ trước rồi sửa ở commit riêng.
- **Vì sao lọt:** bộ sinh MIR/`progen`/`obgen` chỉ sinh số nguyên, bool, Option; không có `char`.

## FB-9 — hồ sơ release/release-o2 từ chối MỌI chương trình có `static Mutex` (Guard-post: `nuw` trên biểu thức hằng GEP) (2026-10-16; phát hiện khi chạy lặp H8)
- **Triệu chứng:** `gritc build --profile=release tests/samples/threads.gt` ⇒ `E1101: cờ sinh poison/UB 'nuw' trong call void @gritrt_mutex_lock(ptr getelementptr inbounds nuw (i8, ptr @"static.threads::SUM", i64 8))`. Dev bình thường.
- **Phân loại:** FAIL-CLOSED (từ chối, không chấp nhận sai) nhưng là KHOẢNG TRỐNG: bằng chứng "dev ≡ release" trước đó không bao giờ phủ chương trình có Mutex tĩnh (sáu công cụ dogfood không dùng Mutex).
- **Nguyên nhân:** các pass danh sách trắng (mem2reg/sroa/early-cse) chuẩn hoá GEP struct trên static thành offset byte kèm cờ GEP `inbounds nuw` ở BIỂU THỨC HẰNG làm toán hạng của lời gọi; luật cờ UB của Guard miễn LỆNH `getelementptr` nhưng không miễn biểu thức hằng GEP nằm trong toán hạng lệnh khác.
- **Sửa (Guard, TCB):** trước khi tách token, bỏ cụm `getelementptr inbounds nuw` / `getelementptr nuw` (cờ GEP, cùng loại đã miễn cho lệnh GEP). `add nuw`/`nsw`... vẫn bị từ chối (test `nuw_on_arithmetic_is_still_rejected`). Hồi quy: `threads_repeat.rs` dựng và chạy mẫu `threads`, `two_locks` ở release-o2 (trước sửa: build đỏ E1101; sau sửa 4×300 lần chạy đúng).
- **Chưa làm:** đột biến chính thức cho thay đổi này (chứng cứ hiện có: trước sửa đỏ, sau sửa xanh; hai phía từ chối/chấp nhận có test). Cần ghi vào lô đột biến gt-guard lần sau.

## FB-10 — Guard-post chấp nhận gọi GIÁN TIẾP hàm `gritrt_*` qua con trỏ (FAIL_OPEN_AUDIT G1) (2026-10-17)
- **Phát hiện:** khi đọc đối kháng gt-guard cho `docs/FAIL_OPEN_AUDIT.md`: bảng RUNTIME chỉ kiểm lời gọi `call @gritrt_x` TRỰC TIẾP; một địa chỉ `@gritrt_*` đưa vào store/toán hạng khác (rồi gọi gián tiếp, hoặc qua `invoke`/`callbr`) KHÔNG bị rà ⇒ bỏ qua kiểm tên/chữ ký của bảng đóng.
- **Phân loại:** FAIL-OPEN tiềm tàng trong TCB (không có chương trình gritc sinh ra thực tế; thấy từ đọc mã). Chưa có phản ví dụ chạy thật nào ngoài test dựng tay.
- **Sửa:** test hồi quy commit ĐỎ trước (`runtime_function_addresses_may_only_be_called_directly`), rồi sửa: mọi lần dùng địa chỉ `gritrt_*` phải là callee trực tiếp của `call`; `invoke`/`callbr` bị từ chối. gt-guard 28/28.
- **Còn mở:** đột biến chính thức cho quy tắc mới (chưa chạy).

## FB-11 — năm chỗ "thiếu dữ liệu ⇒ coi là ổn" tìm thấy khi rà FAIL_OPEN_AUDIT (2026-10-17)
- **Nguồn:** `docs/FAIL_OPEN_AUDIT.md` (đọc mã gt-guard, gt-secrets, gt-borrowck, gt-driver; gt-mir/gt-types chỉ rà phần quyết định — xem "CHƯA RÀ"). Cả năm đều là NGHI/TIỀM TÀNG (đọc mã), không có chương trình thật nào đã lọt.
- **S1** gt-secrets: kiểu `Secret` lồng > 12 tầng ⇒ mất taint ⇒ không S201/S202. Sửa: quá sâu ⇒ cảnh báo bảo thủ. Test đỏ trước (độ sâu 13) rồi xanh.
- **B1** gt-borrowck `push`: mã chẩn đoán sai định dạng ⇒ chẩn đoán bị nuốt. Sửa: lùi về E9901. Test đơn vị (cùng commit với sửa).
- **B2/B3** gt-borrowck `place_slots`/`relate`/`walk`/`adt_invariant`: thiếu slot region, ADT thiếu trong cơ sở kiểu, tổ hợp (phép chiếu, kiểu) lạ ⇒ nới lặng lẽ. Sửa: `defend` (ICE E9901). KHÔNG dựng được test đỏ từ mã nguồn Grit; bằng chứng = bộ đếm phòng thủ vẫn (0,0) trên oracle/corpus.
- **D1** gt-driver `mir_dump`: instance thiếu khoá hàm bị bỏ khỏi băm của attestation. Sửa: dấu `?missing:<node>`; test bất biến mọi instance có khoá.
- **Vì sao lọt:** các nhánh "thiếu" không với tới được từ chương trình hợp lệ nên không bộ sinh/đột biến nào chạm; chỉ đọc mã đối kháng thấy. Cùng loại với FB-7.

## FB-12 — bằng chứng ĐỎ→XANH bổ sung cho B1/B2/B3/D1 (FB-11) (2026-10-17; lệnh Giang mục 0 a–c)
Phương pháp: viết test chạm đúng nhánh, hoàn nguyên CHỈ chỗ sửa (checkout tệp nguồn từ commit trước bản sửa hoặc sửa tay một dòng), chạy test, ghi kết quả, áp lại bản sửa, chạy lại. Tệp nguồn khôi phục đúng (`git status` chỉ còn tệp test mới).
- **B1** (`check.rs`, test lib `push_with_a_malformed_code_still_records_a_diagnostic`, đi qua `Checker::push` THẬT): hoàn nguyên `diag_code(code)` ⇒ `Code::parse(code).ok()?` ⇒ **ĐỎ** ("push trả None ⇒ chẩn đoán bị nuốt"); bản sửa ⇒ XANH.
- **B2/B3** (`crates/gt-borrowck/tests/fail_open_ice.rs`, 4 test; sửa MỘT thân MIR thật rồi gọi `check_body` công khai; đối chứng: thân nguyên vẹn không báo gì). Hoàn nguyên `regions.rs` về trước bản sửa (4137b75): cả 4 **ĐỎ** — Deref không slot ⇒ `[]` (im lặng chấp nhận); ADT lạ trong phép gán ⇒ `[]`; ADT lạ sau `&!` ⇒ `[]`; phép chiếu `Field` trên số nguyên ⇒ `["E0401"]` (chẩn đoán SAI trên dữ liệu rác, không phải ICE). Bản sửa ⇒ 4/4 XANH, mỗi ca ra E9901.
- **D1** (`crates/gt-driver/tests/instance_keys.rs`, test `an_instance_without_a_key_changes_the_attestation_hash_instead_of_disappearing`): so `mir_dump` của (a) thiếu khoá hàm của một nút với (b) bảng instance không có nút đó. Hoàn nguyên `mir_dump` về `filter_map` cũ ⇒ **ĐỎ** (hai băm trùng nhau); bản sửa ⇒ XANH.
- **Giới hạn nói thẳng:** dữ liệu thiếu được DỰNG bằng cách sửa cấu trúc trong bộ nhớ, không phải sinh bởi gritc (Phase 1 không sinh ra). Đây chứng minh nhánh phòng thủ hoạt động, không chứng minh có đường thật dẫn tới nhánh đó.

## FB-13 — gt-mir đệ quy vô hạn khi dùng hàm kết hợp làm giá trị (`B::get`) ⇒ gritc chết (tràn ngăn xếp) (2026-10-17; tìm thấy khi làm S-E)
- **Triệu chứng:** `f: ƒ(&B) → u32 ! ∅ ≔ B::get;` ⇒ `thread 'gt-big-stack' has overflowed its stack`. `Res::Assoc` rơi xuống nhánh mặc định của `as_operand`, gọi `expr_into` → `as_rvalue` → `as_operand`… vô hạn.
- **Phân loại:** đạt tới được từ Grit; FAIL-CLOSED (không ra mã) nhưng gritc chết thay vì báo lỗi/ICE. Không sinh mã sai.
- **Sửa:** `Res::Assoc` ⇒ `Const::FnItem` qua `fn_item_const`; đường dẫn không hạ được ⇒ ICE E9901 (không đệ quy). Test đỏ trước (`gt-mir/tests/assoc_fn_value.rs`, tràn ngăn xếp), corpus `pass/assoc_fn_as_value`.

## FB-14 — `⌥` trên `u128`: literal bị kẹp, miền bị cắt ở `i128::MAX` ⇒ `⌥` thiếu nhánh được coi là vét cạn (2026-10-17; S-B)
- **Triệu chứng:** `⌥ x { 0..=200000000000000000000000000000000000000 ↦ 1u32 }` trên `x: u128` ⇒ check XANH; chạy với `x = 3·10^38` ⇒ `abort: unreachable` (mã thoát 70) ở LLVM, "unreachable" ở thông dịch.
- **Phân loại:** lỗi THẬT (false negative của E0305), đạt tới được từ Grit; hậu quả là abort có kiểm soát (không UB), nhưng check đã nói "vét cạn" sai. Cũng: `-2^127` bị đọc thành `-(i128::MAX)`, `v - 1` tràn ở `..i128::MIN`.
- **Sửa (ADR-041):** không bao giờ kẹp; cận không biểu diễn chính xác ⇒ `Opaque`; miền `u128` vô hạn (cần `_`); `i128` chính xác. Test đỏ trước (`gt-types/tests/match_int128.rs`), oracle ngẫu nhiên `match_oracle.rs` (bắt lỗi cũ khi tắt bản sửa), corpus.
- **Đánh đổi:** `⌥` u128 phủ trọn bằng khoảng kín nay bị E0305 (KNOWN_LIMITATIONS).

## FB-15 — hàm kết hợp dùng làm giá trị MẤT hiệu ứng khai báo ⇒ hàm `! ∅` thực hiện được `io`/`mem` mà không bị E0801 (2026-10-17; tìm thấy khi tổng quát hoá S-E)
- **Triệu chứng:** `ƒ g(b: &B) ! ∅ { f ≔ B::talk; f(b) }` với `B::talk ! {io}` ⇒ check XANH. Tương tự `Cap::now`, `Arena::new`… (mọi hàm kết hợp, kể cả intrinsic của prelude).
- **Nguyên nhân:** `apply_pick_types` trả `Ty::Fn(ps, ret, Vec::new())` — hiệu ứng RỖNG; gt-effects lấy hiệu ứng của `Callee::Value` từ kiểu hàm.
- **Phân loại:** lỗi THẬT, đạt tới được từ Grit, FAIL-OPEN của hệ hiệu ứng (hiệu ứng là một điều kiện cứng: `io`/`mem`/`div`/`detach`/`lock`). Chưa kiểm xem `div`/`lock` có thể lách theo cách này không (hiệu ứng của thành viên được tra nguyên vẹn nay, nên cùng sửa).
- **Sửa:** `pick_effects` tra hiệu ứng khai báo của thành viên. Test đỏ trước (`gt-effects/tests/effects.rs`), corpus `fail/E0801_assoc_fn_value_effects` + `pass/assoc_fn_value_effects`. Hệ quả hành vi: chú thích kiểu hàm `! ∅` cho một hàm kết hợp có hiệu ứng nay là E0301 (đúng).
- **Vì sao lọt:** không bộ sinh nào sinh hàm kết hợp làm giá trị (xem mục 3 của lệnh: mở rộng bộ sinh).

## FB-16 — điều kiện cứng #12: hàm không phải `main` đúc capability qua hàm nguồn (`root_fs`) truyền như GIÁ TRỊ (2026-10-18; R2c, ĐO)
- **Triệu chứng (đo bằng feature `allow-intrinsic-values`, tắt E0313):** `ƒ h(g: ƒ() → Cap<Fs> ! ∅) ! {io} { c ≔ g(); x ≔ c.read("/etc/hostname"); } ƒ main() ! {io} { h(root_fs); }` ⇒ check XANH. `h` không phải `main` nhưng đúc được `Cap<Fs>` (vô hạn lần, bỏ qua thu hẹp quyền kiểu `Cap::sub`).
- **Nguyên nhân:** `check_caps` (E0310) chỉ xét `CapUse` ghi ở nơi đường dẫn `root_*` được NHẮC; không thấy lời gọi `g()` qua tham số kiểu hàm; `main` được phép nhắc `root_fs` làm giá trị.
- **Phân loại:** lỗi THẬT, đạt tới được từ Grit, FAIL-OPEN của mô hình capability (điều kiện cứng #12). Đã đóng từ mục 2 (E0313 cho mọi intrinsic, kể cả `root_*`); R2c ĐO xác nhận lỗ hổng tồn tại trước quy tắc.
- **Bằng chứng:** `tests/fail/E0313_cap_mint_via_value_param.gt` (ĐỎ E0313 với bản thường; XANH với feature đo), `gt-types/tests/capabilities.rs::passing_a_capability_source_as_a_value_to_mint_capabilities_elsewhere_is_rejected`.

## FB-17 — `⊐ <T> Copy for W<T>` không ràng buộc `T: Copy` làm W<Arena>/W<Cap<…>>/W<Secret<…>> thành Copy (2026-10-18; R3, ĐO)
- **Triệu chứng:** `▢ W<T> { v: T }  ⊐ <T> Copy for W<T> { }  ƒ main() ! {io} { a ≔ W { v: root_fs() }; b ≔ a; c ≔ a; }` ⇒ check XANH: `Cap<Fs>` (không bao giờ Copy, D13/D28) bị nhân đôi qua vỏ bọc Copy; tương tự `W { v: Arena::new() }` (hai tay cầm cùng một Arena ⇒ reset/drop chồng). Điều kiện cứng #12 (mô hình capability) + tuyến tính Arena.
- **Nguyên nhân:** `validate_copy_impl` (gt-types/src/validate.rs) kiểm trường Copy bằng BIẾN SUY LUẬN cho tham số của ADT (`fresh_args`) và `is_copy(Ty::Infer) = true`; riêng trường kiểu `Param` còn bị `continue` với lời giải thích "ràng buộc do impl tự khai báo" mà KHÔNG kiểm có khai báo thật. Chỗ dùng (`find_impl`) thì kiểm bound nên `<T: Copy>` đúng; chỉ impl KHÔNG bound bị lọt.
- **Phân loại:** lỗi THẬT, đạt tới được từ Grit (4 dòng), fail-open; phát hiện nhờ đọc mã trong R3 (validate.rs:230) rồi dựng thí nghiệm.
- **Sửa:** trường được thay bằng ĐỐI SỐ THẬT của impl (`self_ty` args) và `is_copy` xét với ràng buộc do impl khai báo (`scope_bounds`); không khai báo `T: Copy` ⇒ E0311. Kèm: thiếu ADT/trait trong db trong validate ⇒ E9901 (trước: bỏ qua lặng lẽ); thiếu region_sig ⇒ không tương thích (trước: `true`).
- **Bằng chứng:** `tests/fail/E0311_copy_impl_param_{unbounded,nested_unbounded,option_unbounded}.gt` (ĐỎ chủ ý ở commit 36ac79d với bản cũ: 2/3 xanh sai; Option<T> đã đỏ nhờ biến suy luận chưa giải), `tests/pass/copy_impl_param_bounded.gt`. Chưa chạy: bộ sinh chương trình cho lớp này (xem R3 báo cáo).

## FB-18 — thông dịch MIR tính `u128` ≥ 2^127 như số có dấu (2026-10-18; R3, ĐO)
- **Triệu chứng (đo):** `x ≔ 340282366920938463463374607431768211455u128; x > 5u128` ⇒ thông dịch `Bool(false)` (LLVM: 1); `x / 2u128` ⇒ `Int(0)` (đúng: 2^127−1; LLVM chưa hỗ trợ chia 128 bit ⇒ báo rõ); `a + a` với `a = 10^38` bị coi là tràn (i128 `checked_add`) dù vừa u128; `CastFits` u128→i128 coi mọi giá trị vừa.
- **Nguyên nhân:** `V::Int(i128, IntTy)` lưu u128 bằng bit; `binop`/`CheckedBinaryOp`/`cast` dùng số học i128.
- **Phân loại:** lỗi THẬT của backend thông dịch (kết quả SAI LẶNG LẼ, không phải lỗi bộ kiểm tra); đạt tới bằng `gritc run --backend=interpreter`; thông dịch là chuẩn đối chiếu của nhiều bộ test nên có thể che/lộ sai lệch. Tìm thấy nhờ rà R3 gt-mir/interp.rs:996–999 (clamp `u128` bằng `i128::MAX`).
- **Sửa:** `binop_u128` (so sánh/chia/%/bão hoà/quấn theo `u128`), kiểm tràn `Checked*` theo `u128::overflowing_*`, `cast` (u128→f64, vừa/không vừa giữa u128 và i128) — test `crates/gt-mir/tests/interp_u128.rs` (ĐỎ chủ ý ở 93aa345; kỳ vọng tính độc lập bằng `u128` của Rust).
- **Chưa làm:** so sánh thông dịch ≡ LLVM cho u128 (LLVM chưa có chia 128 bit); toán tử bit/dịch u128 trong thông dịch chưa có (báo `Bug`, đóng).

## FB-19 — `GRITRT_ARENA_LIMIT` sai định dạng bị coi là "không giới hạn" (2026-10-18; R3, ĐO)
- **Triệu chứng (đo với runtime cũ, trước khi dựng lại gt_rt.lib):** `GRITRT_ARENA_LIMIT=2MiB` ⇒ exe chạy bình thường, `exit 0`, không giới hạn nào được áp dụng (`.ok().and_then(parse().ok())`).
- **Phân loại:** lỗi THẬT nhưng nhẹ (núm điều khiển tài nguyên, KHÔNG phải kiểm tra an toàn bộ nhớ): người đặt giới hạn tưởng có mà không có; fail-open của một cấu hình.
- **Sửa:** giá trị sai hoặc không phải UTF-8 ⇒ `arena_exhausted` (abort, mã thoát 70) kèm thông báo; không đặt ⇒ không giới hạn như cũ.
- **Bằng chứng:** `crates/gt-driver/tests/llvm_vec.rs::malformed_arena_limit_is_not_silently_unlimited` (4 giá trị sai + 1 đúng). Test đỏ chứng kiến qua lần chạy với `gt_rt.lib` cũ (không commit riêng vì cần dựng lại runtime release).
## Hồ sơ nhánh `claude/gallant-darwin-m251cq` (tiền tố FB-C để merge không trùng số với bản Windows)
Phát hiện bằng kiểm toán ngoài 2026-10-20/21 (Linux). Mỗi mục: test hồi quy ĐỎ TRƯỚC sửa đã được kiểm bằng cách hoàn nguyên bản sửa (bảng ở `docs/FAIL_OPEN_AUDIT.md` mục "F-01..F-08"). Chi tiết tái hiện: `audit/ANALYSIS.md`.

### FB-C1 — M6 không thấy nhiều toán hạng cùng một câu lệnh (kiểu (a), âm tính giả, NGHIÊM TRỌNG) — ĐÃ SỬA
`(b, b)`, `two(b, b)`, `[b, b]`, `P { a: b, b: b }`, `g(b, b.v)` với `b` không-Copy được phán XANH ⇒ nhân đôi `&!`/`Cap`/tay cầm Arena; native: dùng-sau-reset đọc 99 thay vì 1234. Gốc: `check_uses` đối chiếu mọi truy cập với trạng thái chưa-khởi-tạo ĐẦU câu lệnh. Sửa: bản sao cục bộ + áp move sau mỗi truy cập `Move`. Test: `gt-borrowck/tests/same_stmt.rs`, 14 mẫu `tests/fail/E0401_{same_stmt,dup}_*`. Chạm điều kiện cứng #9 (mutability bên trong): không. Còn thiếu: kịch bản `dup_operand` trong bộ sinh progen (S1).
### FB-C2 — kiểu không biết/vô hạn kích thước được chấp nhận (kiểu (a)) — ĐÃ SỬA
`[T]`/`str` theo giá trị ở tham số/trả về/trường (chỉ `let` bị chặn); kiểu chứa chính nó theo giá trị ⇒ `gritc` tràn ngăn xếp (mã 134) ở codegen. Sửa: `sized_ty` trong `elem_ty`/tham số/trả về; `contains_itself_by_value` (kể cả qua ADT generic, đa hình bung vô hạn) ⇒ E0301. Test: 9 mẫu `tests/fail/E0301_*`, 1 mẫu pass.
### FB-C3 — nguồn capability gọi qua giá trị hàm (kiểu (a), điều kiện #12) — ĐÃ SỬA
`helper(mk: ƒ() → Cap<Out>)` + `main` gọi `helper(root_out)` ⇒ `helper` đúc `Cap<Out>` tuỳ ý. Sửa gốc: lời gọi qua giá trị hàm ghi `CapUse` (E0310), có test đo riêng khi bật feature `allow-intrinsic-values` để không bị E0313 che. Bản Windows sau hợp nhất mặc định từ chối mọi intrinsic lib/core làm giá trị với E0313; test corpus chuyển ca truyền trực tiếp sang E0313, còn ca gọi nguồn qua biến cục bộ ngoài `main` giữ E0310. Đo mới và giới hạn: `docs/INTRINSIC_AS_VALUE.md`. Test: `capabilities.rs::calling_a_root_source_through_a_function_value_is_e0310`, `E0313_intrinsic_root_out_fn_value`, `E0310_call_through_local_fn_value`, pass `206_fn_value_with_cap_param`.
### FB-C4 — tên biến ở vị trí kiểu ⇒ ICE E9901 thay vì chẩn đoán (kiểu (a)/(d), fail-closed) — ĐÃ SỬA
`ƒ f(b: i32) → b` ⇒ `Ty::Err` không chẩn đoán (`collect.rs`). Sửa: E0301. Test `E0301_local_name_in_type_position`.
### FB-C5 — hàm kết hợp `Kiểu::hàm` dùng làm giá trị MẤT hiệu ứng (kiểu (a), âm tính giả) — ĐÃ SỬA (S1.iii)
`Arena::new` (`{mem}`), `S::mk` (`{io}`) truyền vào tham số thuần hoặc gọi qua biến trong hàm thuần: XANH; gọi trực tiếp: E0801. Gốc: `call.rs` nhánh đường dẫn kết hợp dựng `Ty::Fn(ps, ret, Vec::new())`. Sửa: `Pick.effects` (traits.rs) → `Ty::Fn`. Test: 4 mẫu fail (`E0801_assoc_fn_value_*`, `E0301_assoc_fn_value_*`) + 3 mẫu pass; đỏ trước ở commit `a5da840` (corpus lệch 5), xanh ở `fdce836`.
### FB-C6 — tiền điều kiện `⊳` không được kiểm khi gọi qua giá trị hàm (kiểu (a), âm tính giả) — ĐÃ SỬA (S1.ii)
`f ≔ shl; f(1u32, 40u32)` XANH (trực tiếp: E0901); native: `shl` với n ≥ 32 là poison/UB của LLVM; thông dịch: ICE "MIR không hợp lệ". Cùng `rotr`, hàm người dùng có `⊳` (chạy ra 0, ⊳ bị bỏ qua), `Option::unwrap`. Sửa (`gt-oblig/src/driver.rs`): hàm có `⊳` dùng làm giá trị ⇒ E0901 (fail-closed; cách né: bọc trong hàm không có `⊳` tự kiểm). ADR-C02. Test: 4 mẫu fail `E0901_pre_fn_value_*` + 3 pass; đỏ trước `a5c4295`, xanh `f000546`.

**Ghi chú hợp nhất Windows (2026-11-12):** do E0313 chặn intrinsic lib/core làm giá trị sớm hơn, hai mẫu intrinsic `shl` và `Option::unwrap` nay khóa E0313; E0901 giữ cho lời gọi trực tiếp và hàm Grit có hợp đồng.
### FB-C7 — `gritc` hoàn toàn không dựng được ngoài Windows / `--no-default-features` hỏng (kiểu (c)) — ĐÃ SỬA
Kiểu `Opt` thay thế khi tắt feature `llvm`; test `release_*` gắn cfg; port Linux (LLVM 20 `.so`, `libgt_rt.a`, `cc`). Windows: chưa kiểm sau sửa.
### FB-C8 — chương trình hợp lệ bị HĐH giết do ngăn xếp (kiểu (b)) — ĐÃ SỬA (giới hạn 256 MiB)
Đệ quy 2 triệu tầng có `↓`, mảng 20 MB cục bộ ⇒ SIGSEGV, `gritc run` báo mã 2. Sửa: `gritrt_start` chạy `main` trên luồng 256 MiB. Test `gt-driver/tests/stack_depth.rs`. Còn: tràn quá 256 MiB vẫn bị giết (KNOWN_LIMITATIONS).
### FB-C9 — M6: lát lấy từ `Vec` sống qua `Arena::reset` (kiểu (a), âm tính giả, dùng-sau-reset) — ĐÃ SỬA
Tồn tại TRƯỚC R6 (ĐO ở bản `53bfb4d`, `Vec::new(&!ar)`): `s ≔ v.as_slice(); ar.reset(); s[0]` ⇒ XANH. Gốc: `Rvalue::Ref` không thêm ràng buộc WF (`'a: 'b` cho mọi region bên trong kiểu `T` của `&'b T`) nên khoản vay Arena giữ trong `v` không sống tới lần dùng `s`. Sửa: `regions.rs::assign` thêm `outl(region bên trong pslots, [region của khoản vay])`. Test: `E0405_vec_view_alive_across_reset` (đỏ ở commit WIP `R6 (WIP)`, xanh sau sửa); oracle `arena_vec` TỰ bắt khi tắt sửa (`#1241`). Chạm điều kiện #9: không (không đổi mutability bên trong); chạm D27 (Arena): có — đã đóng.

### FB-C10 — ADT `Copy` generic không được coi là Copy dưới `K: Copy` trong phạm vi (kiểu (b), từ chối chương trình hợp lệ; chặn HashMap trong std) — ĐÃ SỬA
`▢ E<K> { k: K } ⊐ <K: Copy> Copy for E<K> { }` + `ƒ f<'a, K: Copy>(v: &Vec<'a, E<K>>)` ⇒ E0318 sai. Gốc: `TypeDb::find_impl` kiểm ràng buộc inline của impl với phạm vi RỖNG. Sửa: truyền `scope` (`db.rs`). Fail-closed giữ nguyên (không có `K: Copy` ⇒ vẫn E0318). Test ĐỎ trước: `traits_generics::generic_copy_adt_is_copy_under_its_scope_bounds_fb_c10` (commit riêng trước bản sửa).

### FB-C12 — thông dịch MIR không ghi được qua lát (`s[i] ← x`, `s = &!a[from..to]`) (kiểu (c), thông dịch ≠ LLVM; ICE fail-closed) — ĐÃ SỬA
Phát hiện bởi bộ kiểm std2 (`[T]::sort` trên mảng): thông dịch `Bug("ghi vào lát")` ⇒ "MIR không hợp lệ", LLVM đúng. Sửa: `interp.rs::set_at` ghi qua cửa sổ `Step::Sub` (chép cửa sổ, ghi, chép lại; kiểm độ dài). Test ĐỎ trước: `gt-mir/tests/interp_slice_write.rs`. Thông dịch nằm NGOÀI TCB (công cụ test): lỗi này là khoảng trống của công cụ đối chiếu, không phải lỗ hổng an toàn.

### FB-C13 — `==`/`≠` trên `&str`, tuple, `&T`: M4 chấp nhận nhưng backend LLVM từ chối; thông dịch so ĐỊA CHỈ cho `&T` (kiểu (b)/(c)) — ĐÃ SỬA
Phát hiện khi viết K4 (`a == "-c"` trên `&str`): cổng XANH, `rig build` ⇒ "backend llvm chưa hỗ trợ: phép hai ngôi Eq trên Ref(false, Str)" (mã 3). Thăm dò thêm: tuple cũng bị LLVM từ chối; `&2u32 == &2u32` trong thông dịch ra `false` (so địa chỉ) — thông dịch và LLVM (nếu cài) sẽ bất đồng. Sửa: (1) `&str == &str` cài ở LLVM bằng `gritrt_bytes_eq` (thuần, so BYTE; Guard + TCB row; ≥ 144 cặp × 2 backend × 3 hồ sơ; đột biến Eq↔Ne bị bắt); (2) M4 chỉ nhận `==` cho số nguyên/bool/char/`&str`; tuple và `&T` (T ≠ str) ⇒ E0301 ("chưa hỗ trợ", dùng `*a == *b`). Hai test cũ (`equality_is_limited_to_comparable_types`, `…floats…d4`) từng khẳng định tuple `==` hợp lệ: ĐÃ SỬA có ghi chú (thu hẹp bề mặt ngôn ngữ, fail-closed). Test ĐỎ trước: `gt-driver/tests/str_eq.rs`, `gt-types/tests/traits_generics.rs::equality_is_limited_to_scalars_and_str_fb_c13`.

### FB-C14 — `as` từ số thực suy diễn sang số nguyên lọt qua M4 (kiểu (a), cấm D1/Q70 bị lách; fail-closed ở backend) — ĐÃ SỬA
Phát hiện bởi người viết LANGUAGE_REFERENCE khi thử: `x ≔ 1.5; x as i32` ⇒ gritc check XANH (chỉ N0604), `gritc run` thoát 3 "backend llvm chưa hỗ trợ: kiểm ép kiểu Float → Int". `x: f64`/`1.5f64` thì E0319 đúng. Gốc: `cast()` so `Ty::Float(_)` sau `shallow`, bỏ sót biến suy diễn số thực. Sửa: dùng `is_float`. Test ĐỎ trước: `traits_generics::float_to_int_cast_through_an_inferred_float_literal_is_e0319_fb_c14`.

### FB-C15 — đệ quy qua `[f; N]` (`Rvalue::Repeat`) không bị E0703 (kiểu (a), âm tính giả; gt-term) — ĐÃ SỬA
Phát hiện bởi đọc mã đối kháng nhóm gt-term (S7). Gốc: tập toán hạng "hàm thoát làm giá trị" (đồ thị instance và tập escaped) bỏ sót `Rvalue::Repeat`. Sửa: `gt-term/src/lib.rs` thêm `Repeat(o,_)` ở cả hai chỗ. Test ĐỎ trước: `gt-term/tests/instance_graph.rs` (commit `7312474`), xanh `de29fc8`.

### FB-C16 — `⊐ <T> Copy for W<T>` không đòi `T: Copy` (kiểu (a), âm tính giả; chạm bất biến Copy ⇒ nhân đôi tài nguyên) — ĐÃ SỬA
`validate_copy_impl` kiểm trường với tham số kiểu chưa thế và phạm vi rỗng. Sửa: thế đối số của `imp.self_ty`, dựng `scope` từ ràng buộc của impl, kiểm từng trường (E0311). Test ĐỎ trước: `traits_generics.rs` (commit `fec1768`), xanh `8ba2da0`.

### FB-C17 — `Copy` cho `Arena/Mutex/Atomic/Cell`, và `Cell::get` không đòi `T: Copy` (kiểu (a)) — ĐÃ SỬA
Cùng commit với FB-C16: `validate_copy_impl` cấm Copy cho `Lang::{Secret,Cap,Vec,Text,Arena,Mutex,Atomic,Cell}` (E0313); prelude tách `Cell::get` sang `impl<T: Copy>`. Hệ quả: băm attestation của prelude đổi (golden `tests/golden_ll` phải bless lại ở lần chốt).

### FB-C18 — `main` có tham số ở tệp khác được miễn E0310; `Cap` bọc trong struct không bị coi là capability (kiểu (a), điều kiện #12) — ĐÃ SỬA
Sửa: `entry` đòi `params.is_empty()` (như `find_main`); `has_cap` đệ quy vào trường struct/enum (có tập `seen` chống vòng). Test ĐỎ trước commit `9711062`, xanh `0b7e60e`.

### FB-C19 — `==` trên biến suy diễn CHƯA giải lúc gặp toán tử lọt qua cấm float (D4, E0303) và cấm tuple (kiểu (a)) — ĐÃ SỬA
`x ≔ None; … v == v …; x ← Some(1.5)` XANH (`eq_ok(Infer) = true`, `is_float` thấy biến chung). Sửa: `Checker.eq_deferred` ghi (node, span, kiểu) khi toán hạng là biến suy diễn chưa biết; `finish` kiểm lại bằng `check_eq_operand` sau `default_literals`. Test ĐỎ trước `1a5d2ae`, xanh `f0188d2`.

### FB-C20 — kiểm biên lát/chỉ số dùng độ dài CŨ khi `s` bị gán lại trước lúc dùng chỗ ⇒ đọc/ghi ngoài mảng ở LLVM (kiểu (a), NGHIÊM TRỌNG: an toàn bộ nhớ) — ĐÃ SỬA
Phát hiện bởi đọc mã đối kháng nhóm C (S7): `μs ≔ &big[0..4096]; t ≔ &s[0..{ s ← &small[0..2]; 2000 }]` ⇒ XANH, native đọc 2000 byte từ mảng 2 phần tử (`2000000013989`); cùng dạng GHI qua `&!` (`victim` bị đè), gán `s[50] ← { s ← …; 9 }`, người nhận `s[50].get({ s ← …; 1 })`. Thông dịch: "MIR không hợp lệ". Gốc (`gt-mir/src/build/expr.rs`): (1) lát tính `Len` TRƯỚC khi đánh giá đầu mút `to`; (2) chỗ `(*s)[i]` đọc `s` ở lúc DÙNG, còn kiểm biên làm lúc DỰNG chỗ — giữa hai thời điểm (giá trị vế phải của gán, đối số của lời gọi phương thức, chỉ số của chỉ số lồng) có thể đổi `s`. Sửa: `index_place` đánh giá `from`/`to` rồi mới đọc `Len`; `recheck_place` phát lại `Len`+`Assert` (dùng lại tạm chỉ số, KHÔNG đánh giá lại biểu thức) cho mọi `Index`/`Subslice` của chỗ ngay trước chỗ dùng bị hoãn (gán, người nhận phương thức, tiền tố của chỉ số không "chỉ đọc"). Chỉ phát khi biểu thức đứng giữa KHÔNG `is_read_only` ⇒ không tốn gì cho mã thường. Test ĐỎ trước: `gt-driver/tests/slice_stale_len.rs` (5 ca × llvm dev/release/release-o2 + thông dịch; commit riêng). Golden `aggregates.mir` đổi thứ tự `Len` (chủ đích) và 3 golden IR bless lại (băm attestation đổi do FB-C17 + sửa này; giữ dòng `target` Windows).

### FB-C21 — thứ tự khởi tạo `■` chỉ theo phụ thuộc TRỰC TIẾP: static đọc qua hàm (kể cả giá trị hàm) bị đọc khi còn ZERO-INIT (kiểu (a), NGHIÊM TRỌNG: gọi con trỏ hàm NULL từ chương trình "xanh") — ĐÃ SỬA
Phát hiện bởi đọc mã đối kháng nhóm D (D10): `■ A ≔ f(); ■ Z ≔ 9; ƒ f() { Z + 1 }` ⇒ A = 1 (đúng: 10); `■ A ≔ run(); ■ F: ƒ(u32)→u32 ≔ id; ƒ run() { F(41) }` ⇒ SIGSEGV (gọi con trỏ NULL); luồng sinh trong initializer thấy Z = 0. Gốc (`lower.rs`): `static_refs` chỉ thu thập static nhắc trong thân initializer. Sửa: codegen ghi cạnh instance→instance (mọi `get_fn`: gọi trực tiếp, giá trị hàm, `spawn`) và instance→static; thứ tự = DFS hậu thứ tự trên BAO ĐÓNG BẮC CẦU; vòng phụ thuộc (kể cả static đọc chính nó qua hàm) ⇒ `Unsupported` (mã 3, KHÔNG chạy). Bảo thủ: một hàm chỉ NHẮC tới `g` mà không gọi cũng tạo cạnh (chỉ làm thêm ràng buộc thứ tự/vòng giả, không bao giờ bỏ sót). Test ĐỎ trước: `gt-driver/tests/static_init_order.rs` (4 ca × 3 hồ sơ).

### FB-C22 — ordering của `Atomic` là local bị mượn `&!` (kiểu (a); lệch bất biến TCB "ordering đúng như mã nguồn") — ĐÃ SỬA
`μo ≔ Relaxed; weaken(&!o); A.store(7, o)` ⇒ M8 và codegen coi là Relaxed (IR `monotonic`) dù lúc chạy `o` = SeqCst. Sửa: `gt-conc::variant_of` và `prescan` của codegen coi local bị `&!` (hay thành phần của nó) là KHÔNG truy ngược được ⇒ E0503. Test ĐỎ trước: `tests/fail/E0503_ordering_mut_borrowed{,_copy}.gt`.

### FB-C23 — `alloca` của `io.res`/`cas.res`/`rep.i` đặt tại chỗ gọi ⇒ cấp ngăn xếp mỗi vòng lặp (kiểu (b), chương trình hợp lệ chết SIGSEGV) — ĐÃ SỬA
40 triệu lần `fs.open("/không-tồn-tại")` trong vòng lặp có `↓` ⇒ SIGSEGV (exit 139) ở dev và release-o2. Sửa: `entry_alloca` (khối đầu hàm). Test ĐỎ trước: `gt-driver/tests/alloca_entry.rs` (mọi `alloca` của IR ở khối entry; dev + release-o2).

### FB-C24 — `imut` coi ADT lạ là "không có mutability bên trong" (kiểu (a), fail-open phòng thủ) — ĐÃ SỬA
`db.rs::imut` trả `false` khi ADT không có trong db ⇒ vị từ trên kiểu đó bị coi là sự kiện ổn định ở M7. Sửa: trả `true` (bảo thủ). Test ĐỎ trước: `db::imut_tests` (không có đường thật dẫn tới đây; chứng minh nhánh phòng thủ).

### FB-C25 — `⊳` của thành viên trait KHÔNG được kiểm khi gọi qua tham số kiểu (kiểu (a), âm tính giả; trái tài liệu "mỗi lời gọi trực tiếp vẫn bị kiểm") — ĐÃ SỬA
`⊏ Tr { ƒ f(&self, n: i32) → i32 ! ∅ ⊳ n > 0; } … ƒ g<T: Tr>(t: &T) { t.f(0) }` ⇒ XANH, chạy ra 0 (gọi trực tiếp `s.f(0)` thì E0901). Hợp đồng ở khai báo trait (không thân) không hề được lowering; hợp đồng ở impl không được áp tại điểm gọi `Callee::TraitMethod`. Sửa (fail-closed, `gt-oblig/src/driver.rs`): lời gọi `Callee::TraitMethod` tới thành viên có `⊳`/`⊲` (ở trait HOẶC ở bất kỳ impl nào) ⇒ E0901 (cách né: gọi trên kiểu cụ thể, hoặc cho thân tự kiểm điều kiện). `FnSigInfo.has_contracts` mới. Test ĐỎ trước: `tests/fail/E0901_pre_trait_method_{via_generic,impl_via_generic}.gt`.

### FB-C26 — nguyên tử "nghĩa vụ không biểu diễn được" tràn sang dải nguyên tử vị từ khi hàm ≥ 1024 khối (kiểu (a), điều kiện #… M7; CHỈ `--checks=proven`) — ĐÃ SỬA (hardening, chưa có PoC)
`unrep_atom = UNREP_BASE + bb*1024 + idx.min(1023)`, `UNREP_BASE + 1024*1024 = PRED_BASE` ⇒ ở khối ≥ 1024 nguyên tử có thể trùng nguyên tử vị từ thuần (pi, local) đã được giả định đúng ⇒ một `⊳` không biểu diễn được bị "chứng minh" sai. 33 cỡ hàm thử bởi người đọc đối kháng KHÔNG tái hiện được; bằng chứng duy nhất là số học (xem `unrep_tests`). Sửa: `unrep_atom_id(bb, idx)` đơn ánh, `UNREP_SLOTS = 32` ô/khối, nằm trọn trong `[UNREP_BASE, PRED_BASE)`; thân vượt `UNREP_MAX_BLOCKS` (32768 khối) ⇒ `fixpoint` từ chối (giữ MỌI check). Test: `analysis::unrep_tests`.

### FB-C27 — IR Guard: địa chỉ của khai báo ngoài không phải `gritrt_*` (vd `@system`) có thể lưu rồi gọi gián tiếp (kiểu (a), phòng thủ; cần lỗi codegen khác để có IR như vậy) — ĐÃ SỬA
Luật "địa chỉ chỉ làm đích gọi trực tiếp" chỉ áp cho `gritrt_*`. Sửa: áp cho MỌI hàm chỉ khai báo trừ `llvm.*`. Test ĐỎ trước: `gt-guard/tests/guard.rs::external_declarations_may_only_be_called_directly_fb_c27`. Không có chương trình Grit nào sinh được IR như vậy (Guard là lớp thứ hai).

### FB-C28 — đường dẫn rỗng `null + 0` thành Rust slice không hợp lệ trong I/O (UB ở ranh giới FFI) — ĐÃ SỬA
`Text::new(&arena).as_str()` có thể là `{ptr: null, len: 0}`; `gritrt_fs_read/open/write` trước đây gọi `slice::from_raw_parts` trực tiếp. Rust yêu cầu con trỏ khác null cả khi độ dài bằng 0. **Đo đỏ trước sửa:** unit test gọi `gritrt_fs_open(null, 0)` dừng ở thông báo tiền điều kiện `slice::from_raw_parts requires the pointer to be aligned and non-null` (Windows status `0xc0000409`). Sửa: dùng `ffi_bytes`, trả `&[]` cho độ dài 0 và từ chối độ dài không thể biểu diễn thành Rust slice; cả ba đường dẫn và dữ liệu ghi cùng dùng helper. Test `gt-rt::tests::fs_empty_paths_accept_null_zero_ffi_slices` xanh sau sửa; kiểm nguồn cho thấy Grit truyền nguyên cặp `{ptr,len}`.

### FB-C29 — worker `spawn` dùng stack mặc định quá nhỏ cho chương trình hợp lệ — ĐÃ SỬA
`gritrt_spawn` trước đây dùng `std::thread::Builder::spawn` không đặt stack; chương trình D14 có mảng cục bộ 3 MB trong worker bị kết thúc bất thường trên Windows (trả 101 qua `gritc run`). Sửa: `main` và mọi worker dùng chung `GRIT_THREAD_STACK_BYTES = 256 MiB`. Test `gt-driver/tests/stack_depth.rs::spawned_worker_large_local_array_runs_natively` đỏ trước sửa (101), xanh sau sửa (main trả 1). Giới hạn còn lại: 256 MiB mỗi thread được reserve; quá nhiều worker có thể làm cạn tài nguyên, và một worker cần hơn 256 MiB vẫn có thể bị HĐH giết.

### FB-C30 — IR Guard cho phép mọi `llvm.*`, gồm intrinsic có thể phát poison — ĐÃ SỬA
Guard coi mọi tên `llvm.*` là hợp lệ nếu LLVM verifier nhận lời gọi. `llvm.abs.i32(x, true)` là lời gọi verifier chấp nhận nhưng cờ `is_int_min_poison` có thể tạo poison. **Đo đỏ trước sửa:** `rejects_non_allowlisted_llvm_intrinsic_with_poison_flag` nhận danh sách vi phạm rỗng `[]`. Sửa: allowlist đóng chỉ gồm các intrinsic/họ độ rộng codegen hiện phát; `llvm.assume` và FMA vẫn bị luật chuyên biệt từ chối. Test đỏ→xanh; `cargo test -p gt-guard --test guard -- --test-threads=2` xanh 35/35. Đây là hardening của lớp Guard; không tìm thấy chương trình Grit hiện hành phát `llvm.abs`.

## FB-C31 — gt-rt: bốn đường ABI còn gọi `slice::from_raw_parts` với độ dài > isize::MAX (2026-11-17; R11b, Claude đọc diff FB-C28)
- **Phát hiện bởi:** đọc diff `1c7deef` (FB-C28: `ffi_bytes` chỉ áp cho `gritrt_fs_read/open/write`): `grep from_raw_parts` ⇒ `gritrt_write_str`, `gritrt_ewrite_str`, `gritrt_utf8_valid`, `gritrt_bytes_eq` vẫn dựng lát bằng `usize::try_from(n).unwrap_or(0)` (trên 64-bit không bao giờ lỗi) rồi `from_raw_parts` — tiền điều kiện Rust "độ dài ≤ isize::MAX" bị vi phạm nếu `n` lớn (UB).
- **Phân loại (nói thẳng):** SIẾT PHÒNG THỦ NHẤT QUÁN, KHÔNG có đường tới được từ Grit (độ dài lát/`&str` bị chặn bởi kích thước cấp phát nên không bao giờ > isize::MAX). Không phải lỗi an toàn bộ nhớ đạt tới từ chương trình Grit; là rủi ro của runtime khi codegen sai.
- **Test ĐỎ trước (commit `262008e`):** `gt-rt::tests::oversized_ffi_lengths_are_rejected_before_from_raw_parts` — bản debug: "unsafe precondition(s) violated: slice::from_raw_parts" ⇒ `panic = "abort"` ⇒ tiến trình test chết `STATUS_STACK_BUFFER_OVERRUN`.
- **Sửa:** bốn đường dùng `ffi_bytes`; `write_str`/`ewrite_str` ⇒ `abort(14)` (io_error); `utf8_valid` ⇒ 0 (không hợp lệ); `bytes_eq` ⇒ 0 (khác). `cargo test --manifest-path runtime/gt-rt/Cargo.toml` 11/0, clippy `-D warnings` sạch.

## FB-C32 — NGHIÊM TRỌNG (âm tính giả): vòng lặp KHÔNG dừng được chứng minh "dừng" khi hàm vượt 24 biến bóng (2026-11-19, GÓI 7 S2.a) — ĐÃ SỬA
- **Phát hiện bởi:** truy vấn "gt-term:908 vì sao 30 biến không bị từ chối" của báo cáo GÓI 6: đọc `crates/gt-oblig/src/analysis.rs` (cấp biến bóng `ghost_count < GHOST_MAX_VARS`, `judge_variant_edge`) rồi dựng thí nghiệm.
- **Cơ chế:** mỗi vòng có biến thể được cấp biến bóng `ghost(v)` chụp giá trị `v` ở đầu vòng; nghĩa vụ ở cạnh lùi là `biến_thể(v) < biến_thể(ghost(v))`. Chỉ 24 biến bóng mỗi hàm; vòng sau đó KHÔNG có biến bóng riêng, nhưng `ghost(v)` CŨ (từ vòng trước dùng cùng `v`) vẫn nằm trong trạng thái và `judge_variant_edge` vẫn thay `v → ghost(v)`. Nếu `v` đã giảm chặt sau vòng trước (`y ← y - 1`), `y < ghost(y)` đúng và vòng cuối (không đổi gì) được "chứng minh" dừng.
- **Tái hiện (xanh trước sửa):** `tests/fail/E0702_ghost_limit_stale_ghost.gt` (31 dòng thu nhỏ bằng script xoá-từng-dòng, giữ điều kiện "xanh và thông dịch không dừng sau 4 s"): vòng đầu `⟳ k0 < 5 ↓ y + 5 - k0`, 22 vòng lót mỗi vòng một biến, `y ← y - 1`, `⟳ z < 5 ↓ y { }` (z không đổi ⇒ không dừng). `gritc check` ⇒ green; `gritc run --backend=interpreter` ⇒ không dừng (timeout 10 s, mã 124). 21 vòng lót ⇒ E0702 (đúng), 22 ⇒ GREEN (sai), 23+ ⇒ E0702 (vòng lót thứ 23 hết bóng).
- **Test ĐỎ trước (commit `48f9fd6`):** `crates/gt-term/tests/ghost_limit_soundness.rs` (2 test) và mẫu corpus `tests/fail/E0702_ghost_limit_stale_ghost.gt`.
- **Sửa (fail-closed):** `judge_variant_edge`: nếu BẤT KỲ biến của biến thể không có biến bóng RIÊNG tại đầu vòng đó thì mục tiêu thành "không biểu diễn được" (Unknown ⇒ E0702), không bao giờ dùng bóng cũ. Hậu quả: không mất chương trình đúng nào mà trước đó được chấp nhận ĐÚNG (vòng thiếu bóng trước đây vốn bị từ chối, trừ trường hợp lỗi này); kết quả của `limit_hint` (25/26 vòng ⇒ E0702) giữ nguyên.
- **Mở rộng oracle:** `crates/gt-term/tests/ghost_wide_oracle.rs` (hàm 8–32 vòng, y dùng chung, giảm y chặt rồi vòng đứng yên). Lần đầu viết RỖNG NGHĨA (400/400 chương trình phân kỳ bị bác; sau đó 0 chương trình được chấp nhận); chỉnh tới khi có cả ba nhóm (chấp nhận+dừng 8, bác+dừng 43, bác+phân kỳ 99 trong 150). **Tắt bản sửa** (`filter(|_| true || all_ghosted)`): oracle ĐỎ ở seed #139 "ĐƯỢC CHẤP NHẬN nhưng không dừng"; bật lại: xanh.
- **Lý do lọt:** bộ sinh `loopgen` chỉ tạo 1–2 vòng nên không bao giờ chạm giới hạn 24; LIMITS_AUDIT (GÓI 6) chỉ thử 24/25/26 vòng *đúng* ("giới hạn ⇒ từ chối oan") mà không thử vòng SAI sau khi hết bóng. Bài học: mỗi giới hạn số phải được thử bằng chương trình SAI vượt giới hạn, không chỉ chương trình đúng.

## FB-C33 — NGHIÊM TRỌNG (âm tính giả, D12): lời gọi đệ quy qua `spawn` không được xét trong kiểm dừng — ĐÃ SỬA (2026-11-19, phát hiện bởi bộ tấn công `attack/`; sửa ở GÓI 7)
- **Hiện tượng:** `ƒ f(n: u64) → () ! ∅ ↓ n { spawn(f, n); }` (biến thể KHÔNG giảm) và `ƒ a(n) → () ! ∅ { spawn(b, n); }` + `ƒ b(n) → () ! ∅ { a(n); }` (không `↓`/`div`) đều được `gritc check` chấp nhận ("phán quyết green"). Cùng cấu trúc gọi trực tiếp, hoặc qua giá trị hàm, đều bị E0702/E0703 (`attack/a03`, `a13`, `b02`).
- **Vi phạm:** D12 (mọi đệ quy phải có `↓` hoặc `div`; đệ quy tương hỗ cần `↓` cho cả SCC); M8 (kiểm giảm nghiêm ngặt).
- **Nguyên nhân (ĐÃ XÁC NHẬN ở GÓI 7):** `crates/gt-term/src/lib.rs` ~680–711 chỉ thêm FnItem làm arg của Call vào tập `escaped`; đồ thị theo instance chỉ nối cạnh tới callee CÓ THÂN. `spawn` là intrinsic bodiless nên cạnh "người gọi → worker" không được dựng.
- **Hệ quả:** chương trình không dừng được bảo đảm; mỗi lượt spawn để lại một luồng 256 MiB, có thể dẫn tới `spawn_failed` (abort 70) khi cạn tài nguyên. Không phải UB bộ nhớ, nhưng là hứa "đã chứng minh dừng" sai.
- **Mức:** âm tính giả của kiểm an toàn ⇒ nghiêm trọng nhất theo grit-contract §3.3.
- **Việc cần làm (kế hoạch của phiên kiểm toán; trạng thái ở mục "Xử lý GÓI 7" dưới):** (1) test ĐỎ: đưa `c01`, `c02`, `a02` vào `tests/fail/` với `E0702`/`E0703` (commit riêng); (2) sửa: coi arg FnItem của `spawn` là cạnh gọi tới worker; (3) mở rộng bộ sinh loopgen/term_oracle có `spawn`; (4) kiểm bằng cách tắt bản sửa.
- **Nghi vấn đi kèm (chưa khẳng định):** `attack/b01_spawn_in_pure_fn.gt` — hàm `! ∅` gọi `spawn` vẫn GREEN; TCB_INTRINSICS ghi spawn có hiệu ứng `detach`, M8 ghi hiệu ứng = worker trừ `lock`. Cần Giang chốt `detach` có bị kiểm hay không.
- **Xử lý GÓI 7 (2026-11-19):** tái hiện độc lập (`attack/a02` ⇒ GREEN trước sửa). **Test ĐỎ trước (commit `f79296e`):** `crates/gt-term/tests/spawn_recursion.rs` (3 chương trình phải bị từ chối + đối chứng worker không đệ quy vẫn xanh) và 3 mẫu `tests/fail/E0703_spawn_*.gt`. **Sửa:** `crates/gt-term/src/lib.rs` `instance_graph` và `conservative_graph`: callee KHÔNG có thân (intrinsic như `spawn`) ⇒ thêm cạnh GIÁN TIẾP tới mọi hàm `FnItem` trong đối số; chu trình qua cạnh này không có `div` ⇒ E0703 (cả khi có `↓`, vì không kiểm được biến thể qua cạnh gián tiếp — fail-closed). Phán quyết đổi: chỉ chương trình đệ quy qua `spawn`/intrinsic nhận hàm. **CHƯA làm:** mở rộng bộ sinh `loopgen`/`term_oracle` với `spawn` (thông dịch MIR không chạy luồng thật: CHƯA KIỂM bằng oracle); nghi vấn `b01` (hàm `! ∅` gọi `spawn`) là câu hỏi thiết kế cho Giang (`docs/STATUS.md`).

## FB-C34 — NGHIÊM TRỌNG (âm tính giả, D12): đệ quy qua `spawn` khi hàm được truyền qua một lời gọi generic — ĐÃ SỬA (2026-11-19, GÓI 8 S1b)
- **Phát hiện bởi:** bộ sinh spawn-đệ quy (`tests/spawn_recursion.rs::spawn_family_recursion_without_variant_is_rejected`) khi thêm hình dạng `ƒ f(n) → () ! ∅ { spawn(id(f), n); }` với `ƒ id<T>(x: T) → T ! ∅ { x }`: CHẤP NHẬN (XANH).
- **Cơ chế:** sau FB-C33, cạnh gián tiếp chỉ được thêm khi ĐỐI SỐ của `spawn` là hằng `FnItem` trực tiếp. Ở đây đối số là KẾT QUẢ của lời gọi `id(f)` (biến cục bộ), nên không có cạnh f→f; `f` vẫn bị dùng làm đối số của `id` nhưng `id` không có cạnh tới `spawn`/`f`.
- **Tái hiện (đã chạy `gritc check`):** `ƒ id<T>(x: T) → T ! ∅ { x }` + `ƒ f(n: u64) → () ! ∅ { spawn(id(f), n); }` + `ƒ main() → i32 ! ∅ { f(1u64); 0 }` ⇒ GREEN trước sửa (mỗi lượt để lại một luồng 256 MiB; không chạy).
- **Test ĐỎ trước (commit `a994da9`):** `spawn_family_recursion_without_variant_is_rejected` (4 hình dạng, 4 độ sâu đệm; chấp nhận sai đầu tiên: hình dạng 3, độ sâu 0–3).
- **Sửa (fail-closed):** `crates/gt-term/src/lib.rs` `instance_graph`: callee KHÔNG có thân nhận đối số không phải hằng ⇒ `None` (lùi về đồ thị bảo thủ, không bao giờ bỏ cạnh); `conservative_graph`: callee không có thân ⇒ cạnh gián tiếp tới MỌI hàm bị thoát.
- **Phạm vi:** chỉ ảnh hưởng chương trình có lời gọi intrinsic/không thân với đối số không phải hằng VÀ có hàm bị thoát trong cùng chu trình. Không đổi phán quyết chương trình không đệ quy.
- **CHƯA:** oracle thông dịch với `spawn` (bộ sinh chỉ kiểm phán quyết, không chạy); kiểm bằng cách tắt bản sửa đang làm bằng tay (xem RUN_REPORTS GÓI 8).

## FB-C35 — NGHIÊM TRỌNG (âm tính giả, D12): đệ quy qua THÂN HỢP ĐỒNG `⊳`/`⊲` — PHÁT HIỆN GÓI 11 (2026-11-20); sửa ở commit riêng
- **Phát hiện bởi:** kiểm kê MIR của gt-term (S1.f, `docs/CONTROL_TRANSFER_INVENTORY.md`): `bodies` của `check_termination` chỉ gồm `BodyKind::Fn`; thân hợp đồng (`Pre`/`Post`) không nằm trong đồ thị gọi.
- **Tái hiện (đã chạy, `gritc 1.0.0-rc6`, Windows):** `ƒ f(n: u32) → u32 ! ∅ ⊳ g(n) { n }` + `ƒ g(n: u32) → bool ! ∅ { f(n) > 0u32 }` + `ƒ main() → i32 ! ∅ { r ≔ f(1u32); 0 }` ⇒ `gritc check`: **XANH** (1 ghi chú N0901); `gritc run --backend=interpreter`: "chưa kết thúc (mã thoát 71)"; `gritc run` (LLVM dev): thoát với trạng thái 1 (mã 101). Hai biến thể khác (hậu điều kiện `⊲ g(result)`; hợp đồng gọi chính hàm: `⊳ f(n) > 0u32`) cũng XANH và cùng không dừng.
- **Cơ chế:** kiểm tra hợp đồng lúc chạy được chèn SAU M8 (gt-oblig) tại điểm gọi (tiền điều kiện) và cuối hàm (hậu điều kiện) và gọi thân hợp đồng, rồi hàm người dùng trong đó; đồ thị của gt-term không có cạnh "hàm → hàm gọi trong hợp đồng của nó" nên chu trình `g → f → (⊳) g` không được thấy.
- **Vi phạm:** D12 (mọi đệ quy phải có `↓` hoặc `div`).
- **Test ĐỎ trước:** `crates/gt-term/tests/contract_recursion.rs` (4 chương trình bị chấp nhận sai + 1 đối chứng).
- **Mức:** âm tính giả của kiểm an toàn ⇒ nghiêm trọng nhất theo grit-contract §3.3 ⇒ sửa ngay theo luật đóng băng (rc7, cổng đầy đủ lại).
- **ĐÃ SỬA (GÓI 11, commit `7c6334c`; rc7 `41ae5e7`):** `gt-term` gộp cạnh gọi của thân `Pre`/`Post` vào nút của hàm sở hữu (cả đồ thị instance và bảo thủ). Test: `contract_recursion` 6 xanh; bộ sinh 5 hình dạng × 32 = 160 chương trình: **tắt bản sửa ⇒ 160/160 bị chấp nhận sai; bật ⇒ 0/160**. Regression: toàn bộ test gt-term xanh; `gritc check` trên 437 tệp tests/pass+samples: 0 đỏ mới. Cổng đầy đủ rc7: xem RUN_REPORTS GÓI 11.

## FB-P2-01 — ICE/fail-open quanh `?` (edition 2) — PHÁT HIỆN BỞI ĐỌC KIỂM OPUS 2026-11-24 (không phải lỗi an toàn bộ nhớ)
- **F1 (ICE E9901, fail-closed):** `?` ở vế phải `∧ ∨ ⇒`, sau `¬`, hoặc trong điều kiện ghép của `⟳`: temp điều kiện của `cond_branch` không thuộc frame nào ⇒ thoát sớm để `StorageLive` sống ⇒ validator MIR từ chối. Sửa: `cv` vào frame riêng (`gt-mir/src/build/expr.rs`). Mẫu: `tests/ed2/pass/qm_in_short_circuit_condition.gt`.
- **F2 (ICE, nguy cơ soundness nếu "sửa" bằng cách cho hạ được):** `?` trong hợp đồng `⊳ ⊲ ⋈ ↓`/lượng từ không bị M4 chặn. Sửa: E0320 khi `in_contract > 0`. Mẫu: `tests/ed2/fail/E0320_in_{precondition,postcondition,loop_invariant}.gt`.
- **F3 (fail-open so với ADR-P2-09):** `?` trong `□`/`■` được chấp nhận. Sửa: E0320 (`Checker.in_const`). Mẫu: `E0320_in_const.gt`.
- **F4 (công cụ):** `rig test --auto` parse theo edition 1; nay theo edition của gói gốc. KHÔNG tái hiện được lỗi thật (parser hồi phục theo mục) nên chỉ có test khói.
- **Kiểm "tắt bản sửa":** tắt guard M4 và frame của `cv` ⇒ 4 mẫu fail ra E9901/N0601 (không phải E0320) và mẫu pass ra E9901 (đã chạy). Hai bản sửa nằm CÙNG commit với mẫu (không tách đỏ-trước-xanh-sau).
- **Còn mở (đã ghi từ báo cáo, CHƯA sửa/CHƯA chạy):** F5 `let` phân rã có chú thích kiểu với vế phải `!` có thể ICE; F6 `(a, b) ≔ &mk();` không kéo dài tạm (fail-closed); F7 `..` làm alternative của or-pattern (ngữ pháp lỏng); F8 phụ thuộc edition 1 dùng cú pháp edition 2.

## FB-C36…FB-C51 — ĐỌC MÃ ĐỐI KHÁNG KHÁC HỌ (Gemini, `docs/TCB_CODE_AUDIT_GEMINI.md`) — XÁC MINH VÀ XỬ LÝ 2026-11-24 (Claude)
Quy trình: mỗi phát hiện được TÁI HIỆN trên mã hiện tại trước khi sửa; mẫu E2E/test mới nằm trong cùng commit với bản sửa (không tách đỏ-trước/xanh-sau từng commit; riêng test động `impure_pred`, `secret_wipe::owned_into_inner_and_spawn…` đã kiểm ĐỎ khi tắt bản sửa).
| Mã | Phát hiện Gemini | Kết luận | Sửa / bằng chứng |
|---|---|---|---|
| FB-C36 | G-01 UAF stack+heap qua `Callee::Value` (`Cell<&T>` bất biến) | **ĐÚNG, nghiêm trọng** (M6 fallback chỉ có cạnh một chiều `a : x`) | `gt-borrowck/src/regions.rs`: thêm `x : a` (đẳng thức). `tests/fail/E0404_fnptr_invariant_cell_{heap,stack}_uaf.gt` |
| FB-C37 | G-03b/c/e: gt-effects, gt-conc, gt-secrets chỉ duyệt `BodyKind::Fn` | **ĐÚNG** | duyệt MỌI thân; thân `■ □ ⊳ ⊲` khai báo hiệu ứng ∅. `E0801_contract_calls_effectful_fn`, `E0503_static_atomic_ordering`, `warn/S201_static_declassify` |
| FB-C37 (G-03d) | `unsafe_check` bỏ `Static/Const/Pre` — mẫu `■ BAD ≔ raw_read(0usize)` | **PHẢN BIỆN MỘT PHẦN:** mẫu KHÔNG phải vi phạm E1001 — `raw_read` là hàm fixture của prelude (`usize → i32`, không con trỏ thô) và KHÔNG báo E1001 cả trong thân `ƒ` thường. Bỏ lọc `Fn` ở `unsafe_check` vẫn đúng (con trỏ thô trong `■`/hợp đồng phải bị E1001) nhưng chưa dựng được mẫu cú pháp hợp lệ để tái hiện ⇒ CHƯA có mẫu riêng | |
| FB-C38 | G-03a: gt-term bỏ `⟳` trong `■ □ ⊳ ⊲` ⇒ treo | **ĐÚNG** (5/5 mẫu XANH rồi treo) | `gt-term`: chỉ chấp nhận vòng for-in hữu hạn/không cạnh lùi trong thân không phải hàm, còn lại E0701. `E0701_static_infinite_loop`, `E0701_contract_infinite_loop`, `E0801_static_calls_div_fn` |
| FB-C39 | G-02 `pure_preds` coi hàm `! ∅` chạm `■ Atomic` là thuần | **ĐÚNG, nghiêm trọng** (xác nhận: kernel chứng minh vòng lặp không chạy ⇒ treo; `--checks=proven` xoá nhầm `⊳`) | `gt-oblig/src/driver.rs::impure_fns` (tham chiếu `■` có mutability bên trong, `Callee::Value`, `Drop`, bao đóng theo đồ thị gọi). `E0702_impure_atomic_predicate_not_an_atom`; test động `impure_pred.rs` (ĐỎ khi tắt sửa) |
| FB-C40 | G-06 `check_post_fixpoint` không kiểm `facts/defs` | **ĐÚNG là thiếu hàng rào**; CHƯA có phản ví dụ khai thác | thêm kiểm `t.facts ⊆ out.facts`, `t.defs ⊆ out.defs` cho điểm cố định thuần WIDENING. ĐO: áp cả cho trạng thái đã narrowing làm narrowing bị loại ở std (`end_after_last_non_ws` ⇒ E0702 giả, gate đỏ) vì `facts` sau narrowing là giao các `out` của trạng thái cũ chứ không là điểm cố định ⇒ narrowing vẫn chỉ kiểm `env` |
| FB-C41 | G-04 `Owned::into_inner`/`spawn` không xoá bản Secret trên heap | **ĐÚNG** | `lower.rs` (LLVM) + `interp.rs`: xoá trước `heap_free` và sau nạp ở bước đệm spawn. `secret_wipe.rs::owned_into_inner_and_spawn_wipe_their_heap_copies` (ĐỎ khi tắt sửa). Mục `■ Mutex<Secret>` của G-04: CHƯA xử lý (cần chính sách) |
| FB-C42 | G-05 `Cell<T>/Mutex<T,L>` generic vượt E0318 ⇒ ICE sau XANH | **ĐÚNG** (ICE, fail-closed) | M4: E0318 khi `T` giữ nguồn glue hoặc là tham số không `Copy`. `E0318_generic_cell_may_hold_owned`, `E0318_ok_generic_cell_copy_bound` |
| FB-C43 | G-07a `poly/detach` lọt qua `impl/trait` | **ĐÚNG** | `check_marker_effects` cho thành viên trait/impl. `E1002_impl_member_detach` |
| FB-C44 | G-07b `..` trong `\|` | **ĐÚNG** (không mất an toàn, chỉ ngữ pháp lỏng) | parser: E0101. `ed2/fail/E0101_or_pattern_rest_alternative` |
| FB-C45 | G-07c or-pattern nổ mũ treo `check` | **ĐÚNG** | ngân sách 20 000 hàng khai triển ⇒ E0305 (không treo). `ed2/fail/E0305_or_pattern_expansion_too_large`, `ed2/pass/or_pattern_moderate_expansion` |
| (đã sửa trước) | G-07d `?` trong `□` | ĐÚNG, ĐÃ SỬA từ a45d7a5 (F3 của đọc kiểm Opus) — HEAD của Gemini cũ hơn | |
| FB-C46 | G-08b `GRITC_FAULT=mir:pat-field[-swap]` mở ở release | **ĐÚNG** (hai chốt sinh MIR sai mà XANH) | chỉ bật khi `debug_assertions` |
| FB-C47 | G-08a `gritrt_alloc(0)` | **ĐÚNG** (UB tiềm tàng, chưa đạt được từ Grit) | `size.max(1)` |
| FB-C48 | G-09b attestation không băm `edition`; `find_main` không lọc `Fn` | **ĐÚNG** | `edition N` vào attestation khi ≠ 1 (băm edition 1 giữ nguyên); `find_main` chỉ `BodyKind::Fn` (`■ main` nay báo lỗi thay vì chạy như hàm) |
| FB-C49 | G-09a 3 fuzz target chỉ edition 1 | **ĐÚNG** | lex/parse/check fuzz chạy cả edition 1 và 2 (CHƯA chạy lại fuzz) |
| FB-C50 | G-09b `shim.rs` thiếu cfg x86_64 | ĐÚNG (nhỏ) | `compile_error!` ngoài x86_64 |
| FB-C51 | G-09b `i128::MIN` ở `search.rs`; tràn `usize` ở `autotest::combos` | ĐÚNG (nhỏ; ngoài TCB) | `unsigned_abs`/`checked_neg`; `saturating_mul` |
| — | G-09a `scan_text` edition 1; `rig test --auto` edition 1; LSP edition 1 | **PHẢN BIỆN MỘT PHẦN:** `scan_text` vẫn tìm được secret trong tệp edition 2 (lexer hồi phục sau `?`, đã chạy: S101 vẫn ra); `rig test --auto` nay theo edition (a45d7a5, nhưng parser hồi phục theo mục nên chưa tái hiện được lỗi thật); LSP: giới hạn đã biết | |
**Chưa xử lý / CHƯA KIỂM:** (a) `■ Mutex<Secret<T>>` không bao giờ bị xoá (cần chính sách D13 cho static); (b) mẫu E1001 trong `■`/`⊳` (xem G-03d); (c) fuzz và TSan chưa chạy lại trên mã đã sửa; (d) cổng đầy đủ trong clone sạch cho các commit này — xem HISTORY.

## FB-P2-02 — ICE `sl: &[T] ≔ &[a, b, c]` (phép ép unsize bị nhánh kéo dài tạm bỏ qua) — PHÁT HIỆN 2026-11-24 khi viết test layout (ADR-P2-02)
- **Triệu chứng (fail-closed, ICE E9901):** `sl: &[u32] ≔ &[1u32, 2u32, 3u32];` ⇒ "MIR không hợp lệ: kiểu phép gán không khớp (chỗ `&[u32]`, giá trị `&[u32; 3]`)". Truyền `f(&[1,2,3])` và `sl ≔ &a` (a là chỗ) vẫn đúng.
- **Nguyên nhân:** `lower_stmt` (`gt-mir/src/build/expr.rs`): nhánh luật kéo dài tạm (`x ≔ &V`, V không là chỗ) đứng TRƯỚC `expr_into` nên không áp ép unsize M4 đã ghi.
- **Sửa:** sau khi mượn tạm kéo dài, nếu nút có `unsize_target` thì ép bằng `unsize_from` (tách từ `unsize_of`). Mẫu `tests/pass/unsize_borrow_of_array_literal_in_let.gt`; chạy đúng trên interpreter và LLVM (=60).
- **Ghi chú trung thực:** sửa và mẫu cùng một commit (không tách đỏ-trước); bắt được nhờ test `layout_diff` mới chứ không nhờ bộ sinh/oracle có sẵn ⇒ oracle unsize chưa phủ `&[literal]` có chú thích.

## FB-G2-* — ĐỌC MÃ ĐỐI KHÁC HỌ ĐỢT 2 (Gemini, `docs/TCB_CODE_AUDIT_GEMINI_R2.md` trên nhánh `model-gemini-neon`) — XÁC MINH 2026-11-26 (Claude)
Mỗi phát hiện được TÁI HIỆN trên HEAD `b6cefa4` trước khi sửa; G2-01/02 có test ĐỎ ở commit riêng (`5822e2c`) trước bản sửa.
| Mã | Phát hiện Gemini | Kết luận | Sửa / bằng chứng |
|---|---|---|---|
| FB-G2-01 | G2-01 chu trình `□ A ≔ get_a()` + `get_a` đọc `A` ⇒ check XANH, LLVM build 0, chạy segfault 139 | **ĐÚNG, nghiêm trọng** (tái hiện: green; exit 139) | `gt-term::const_cycles`: đồ thị mức nút gồm thân `ƒ □ ■`; SCC có chu trình chứa `□`/`■` ⇒ E0703 (cũng chặn sớm vòng khởi tạo `■` mà trước đây chỉ LLVM từ chối). `tests/fail/E0703_const_init_cycle_through_fn.gt` |
| FB-G2-02 | G2-02 `□ TICK ≔ A.fetch_add(..)` vượt `impure_fns` (FB-C39) ⇒ treo | **ĐÚNG, nghiêm trọng** (tái hiện: green; chạy treo exit 124 ở cả `--checks=all` và `proven`; số "exit 0" của Gemini ở `proven` KHÔNG tái hiện — treo) | `gt-oblig/driver.rs::impure_fns`: thân `□` là nút, đọc `□` là cạnh gọi. `tests/fail/E0702_impure_const_atomic_predicate.gt` |
| FB-G2-03, G2-04 | strict_meta bị tắt khi narrowing thành công; lỗi oracle/verifier GLIR | xem mục Opus (commit riêng) | |
| FB-G2-05 | G2-05 LSP: tên tệp `a/ok/res/s/v/n/i.gt` ⇒ `[]` trên mã sai | **ĐÚNG** (tái hiện 7/7 tên; `gritc check`/CLI không bị — nguyên nhân: LSP nạp `lib/std` như tệp thường nên tên module-tệp bị D7 so với biến cục bộ của std ⇒ E0205 ở `std.gt`, bị lọc `d.file == me`). `rig check` trong dự án có dependency `std` và `src/a.gt` cũng ĐỎ E0205 (to tiếng, không im lặng) | LSP: lỗi Error ở tệp khác ⇒ thêm chẩn đoán E9901 "CÓ THỂ THIẾU" (fail-closed). **Chưa sửa gốc ngữ nghĩa D7 (tên module-tệp người dùng vs biến cục bộ của std): cần quyết định kiến trúc** — ghi KNOWN_LIMITATIONS |
| FB-G2-06 | G2-06 LSP: `my-app.gt`/`123.gt` E9901; edition 2 hỏng; URI Windows; grammar | **ĐÚNG** (tái hiện E9901 BadModuleName) | `module_file_name_for` cho mọi tệp; edition đọc từ `rig.toml` gần nhất (diagnostics, resolve, format); bỏ `/` trước ổ đĩa trên Windows (CHƯA KIỂM trên Windows); bổ sung kiểu/toán tử vào `grit.tmLanguage.json`. Test `lsp.rs::lsp_file_names_and_edition_do_not_hide_diagnostics` |
| FB-G2-07 | G2-07a fuzz.yml thiếu `+nightly`; b `deny.toml` thiếu GPL-3.0-only; c `platform_tests_windows.list` cũ; d `bcryptprimitives.dll` | **ĐÚNG (đọc mã/log của Gemini; CHƯA KIỂM trên CI)** | a: `cargo +nightly-2026-10-04 fuzz run`; b: `[licenses.private] ignore = true` (crate workspace `publish=false`; giấy phép bên thứ ba vẫn kiểm; máy này không có cargo-deny); d: thêm vào allowlist DLL hệ thống; c: sinh lại sau khi mọi test mới đã vào |
| FB-G2-08 | G2-08 `□ C: Secret<u32>` không có S203 | **PHẢN BIỆN:** `□` được hạ thành lời gọi, giá trị `Secret` là tạm mỗi lần đọc và bị xoá khi drop; literal `42` nằm trong binary y như `Secret::new(42u32)` trong một hàm bất kỳ. Khác `■` (vùng nhớ sống suốt tiến trình, không bao giờ xoá) nên S203 không áp. | không đổi |


## FB-G2-03, FB-G2-04 — ĐỌC MÃ ĐỐI KHÁNG KHÁC HỌ, ĐỢT 2 (Gemini, `TCB_CODE_AUDIT_GEMINI_R2.md` trên `origin/model-gemini-neon`) — KIỂM 2026-11-25 (Claude)
| Mã | Phát hiện Gemini | Kết luận | Sửa / bằng chứng |
|---|---|---|---|
| FB-G2-03 | G2-03: khi narrowing được chấp nhận, `facts`/`defs` của trạng thái cuối không được kiểm trước khi nạp gt-kernel (FB-C40 chỉ kiểm khi narrowing bị bác) | **ĐÚNG là thiếu hàng rào độc lập; KHÔNG khai thác được (bác phần "vô hiệu hoá FB-C40")**. Lập luận: (1) `fixpoint` chỉ dừng khi mọi cạnh cho `join`/`widen(old, out) == old`, mà `merge_meta` lấy GIAO ⇒ `old.facts ⊆ out.facts`, `old.defs ⊆ out.defs`: điểm cố định widening LUÔN là hậu-điểm-cố-định chặt; (2) mỗi lượt narrowing đặt `S(k)[b] = ⊔ out(S(k-1)[p])` (hoặc giữ `S(k-1)[b]`) — ảnh của một trạng thái đúng qua hàm chuyển đúng là đúng (quy nạp, không cần đơn điệu) ⇒ trạng thái narrowing đúng mà KHÔNG cần là điểm cố định của `facts`. Đo: chèn tạm `eprintln` vào hai kiểm mới, chạy `gritc check --json` trên 1054 tệp `tests/{pass,fail,warn}` (mỗi lần gồm std) và `cargo test -p gt-oblig` + `gt-driver` (`corpus_e2e`, `linear_facts`, `std_lib`, `std2_lib`, `kernel_coverage`): **0** lần `pre` trượt kiểm chặt, **0** lần narrowing bị bác thêm ⇒ không mất độ chính xác, không E0702/ICE mới | `analysis.rs::settle` (dùng cho `analyze_body` VÀ `DomainQuery::new`): kiểm chặt `pre` LUÔN LUÔN (trượt ⇒ ICE); `check_descending` kiểm từng lượt narrowing độc lập với `narrow_pass` (khối đổi trạng thái phải được MỌI cạnh vào sống tính từ lượt trước bảo đảm `env ⊑`, `facts ⊆`, `defs ⊆`; khối vào/khả năng tới được không đổi); trượt ⇒ dùng `pre`. Đột biến **tay**: narrowing lấy `facts`/`defs` của cạnh vào ĐẦU thay vì giao (mã cũ chỉ kiểm `env` nên chấp nhận) ⇒ `check_descending` từ chối **211** lần trên corpus (rơi về `pre`). Không có mẫu `.gt` đỏ vì không dựng được phản ví dụ trên mã hiện tại |
| FB-G2-04a | interp: slot của khung đã `ret` không bị đầu độc ⇒ oracle không bắt con trỏ treo vào ngăn xếp | **ĐÚNG** (oracle; chưa thấy đường hạ nào sinh ra — hạ đúng không bao giờ trả `&local`) | `interp.rs`: `exec` đánh dấu vùng slot của khung đã giải phóng (mọi kết quả); đọc/ghi/`fieldptr`/`indexptr` qua chúng ⇒ `Ub`; trả con trỏ treo ra mức cao nhất ⇒ `Ub`. `crates/gt-glir/tests/interp_hardening.rs::dangling_pointer_into_a_returned_frame_is_ub` (ĐỎ trước sửa: `@read: Value(Some(7))`) |
| FB-G2-04b | verify chấp nhận phi ở `bb0` có cạnh lùi; interp báo `Ub("phi ở khối vào")` | **ĐÚNG** (lệch verifier/interp; LLVM cấm khối vào có tiền nhiệm) | G0106: khối vào không được là đích cạnh; G0401: phi ở khối vào (kể cả phi không nguồn — tập rỗng = tập tiền nhiệm rỗng từng lọt). `tests/glir/fail/G0106_branch_to_entry_with_phi.glir`, `G0401_phi_in_entry_without_inputs.glir` |
| FB-G2-04c | trùng tên `declare`, `declare`/`fn` cùng tên | **ĐÚNG** (verifier dùng chữ ký `declare`, interp chạy thân `fn`) | G0107. `G0107_declare_twice.glir`, `G0107_declare_and_fn_same_name.glir` |
| FB-G2-04d | `%x = call void` được nhận | **ĐÚNG** | G0302. `G0302_call_void_assigned.glir` |
| FB-G2-04e | `void` ở tham số/slot/load/store/select/phi; `Opd::Int` không kiểm `is_int` | **ĐÚNG** (parser chặn hằng không nguyên, nhưng module dựng bằng mã — glirgen — thì không) | G0308 cho mọi kiểu giá trị (đệ quy vào struct/mảng, cả `declare`), hằng không nguyên, `ret void <v>`. `G0308_void_{param,slot_load_store,struct_field}.glir`; `interp_hardening.rs::verifier_rejects_non_integer_constants_built_in_code` (ĐỎ trước sửa) |
| FB-G2-04f | `layout.rs`: `saturating_mul` + `round_up`/`+` tràn; `interp.rs` `off + total` | **ĐÚNG** (bản debug panic, bản release quấn; chỉ với kiểu khổng lồ — glirgen dùng `gt-layout` có `checked_mul` cho mảng) | `layout` bão hoà mọi phép (không panic), `checked_layout` mới; G0309 (cỡ tràn hoặc > `isize::MAX`); interp `checked_add` ở `fieldptr`, slot > 4 MiB ⇒ `OutOfFuel` (giới hạn tài nguyên oracle, trước đây `vec!` panic "capacity overflow"). `G0309_slot_size_overflow.glir`; `interp_hardening.rs::huge_types_never_panic_the_layout_or_the_interpreter` (ĐỎ trước sửa) |
| FB-G2-04g | `parse.rs` nuốt `%x = store`; nhận `slot` giữa khối | **ĐÚNG** (lỏng ngữ pháp, không mất an toàn) | lỗi đọc (G0001). `G0001_store_with_result.glir`, `G0001_slot_inside_block.glir` |
| FB-G2-04h | glirgen `ok.insert` ghi đè im lặng khi trùng tên (băm 24 bit) | **ĐÚNG** (chưa gặp va chạm thật; nếu xảy ra lời gọi theo tên trỏ nhầm thân) | `lower_module`: trùng tên ⇒ loại CẢ HAI instance vào `bad` (lời gọi tới chúng bị loại theo vòng `callee không hạ được`). CHƯA có test dựng va chạm thật |
| FB-G2-04i | `check_abort_cover`: `condbr` hằng vẫn đếm cả hai nhánh | **ĐÚNG** | `condbr i1 c` hằng chỉ đi một nhánh (một `Assert` hạ thành `condbr i1 1, ok, abort` không còn được tính là có chốt). Giới hạn còn lại (như GUARD-02): chỉ so SỐ khối `Abort` theo loại, không ánh xạ từng `Assert` |
| — | glirgen bỏ `StorageLive/Dead` ⇒ slot giữ byte cũ giữa các lượt lặp | **ĐÚNG về quan sát, KHÔNG sửa:** GLIR (như LLVM, alloca ở khối vào — FB-C23) không có lệnh kết thúc sống của slot; MIR hợp lệ không đọc local chưa khởi tạo (M5/M6), nên chỉ một bước hạ sai (đọc nhầm local) mới chạm byte cũ — và khi đó giá trị thường đã lệch oracle MIR. Thêm lệnh `dead $s` là đổi thiết kế IR (cần quyết định kiến trúc) | ghi nhận giới hạn oracle |
Kiểm: `cargo test -p gt-glir -p gt-glirgen` (corpus 5, interp_hardening 3), `glir_cover`/`layout_diff` của gt-driver — số liệu xem HISTORY. CHƯA: đột biến tự động (`tools/mut.py`) cho các kiểm mới; `gt-layout::struct_layout` vẫn cộng không kiểm tràn (ngoài phạm vi gói này; mảng đã `checked_mul`).

## FB-P2-03 — GLIR được hạ từ MIR TRƯỚC M7, còn codegen LLVM hạ MIR SAU M7 (`obl.bodies`) — PHÁT HIỆN 2026-11-26 khi hạ intrinsic `shl` (ADR-P2-02)
- **Triệu chứng (âm tính giả của oracle, KHÔNG phải lỗi sản phẩm: GLIR chưa sinh mã):** `glir_cover` (độ phủ, kiểm (d), oracle vi sai) gọi `lower_module(&art.types, &art.mir)` và `Interp::new(&art.mir)`; codegen (`native.rs`) và bộ chạy tham chiếu (`runner.rs`) dùng `art.obl.bodies`. Hệ quả: `Assert(precondition)` mà M7 chèn tại điểm gọi (N0901) KHÔNG có trong GLIR, và kiểm (d) so với thân thiếu chốt nên không báo; Assert M7 đã xoá (chứng minh được) vẫn bị đếm. Phát hiện khi oracle `shl(x, n)` với `n ≥ 32` cho thông dịch MIR `Bug("n ≥ 32 không có Assert")` thay vì abort `precondition` như exe.
- **Test đỏ:** `glir_cover::glir_is_lowered_from_the_post_m7_mir_that_codegen_consumes` (`g ⊳ x < 10`, `f(x) = g(x)`): G0501 `precondition` MIR 1, GLIR 0.
- **Sửa (commit riêng):** `glir_input_mir` = MIR với thân SAU M7 cho MỌI test GLIR (hạ, kiểm (d), thông dịch MIR của oracle); `lower_module` hạ cả thân hợp đồng `Pre`/`Post` khi được gọi (như codegen). Đo lại: thân 3524→3523 (−1, đổi cơ sở đo), instance 13385→13404 (gồm instance thân hợp đồng; tổng 21715→21736); oracle corpus abort khớp 436→593. Kiểm bằng cách tắt bản sửa: chính commit test đỏ.

## FB-P2-04 — test FB-C41 `owned_into_inner_and_spawn_wipe_their_heap_copies` CHẠY ĐUA ở ca `spawn` (2026-11-26, cổng đỏ 97dd7c5)
- **Triệu chứng:** ca 1 (`spawn(w, Secret::new(7u64))`, llvm-release) đôi khi đếm 1 lần xoá thay vì 3 (đo 2/30 lần chạy trực tiếp). Cổng trước xanh, cổng này đỏ, chạy riêng xanh ⇒ chập chờn.
- **Nguyên nhân:** `spawn` không có `join` (ngữ nghĩa M8, `runtime/gt-rt/src/lib.rs`): `main` có thể thoát trước khi luồng con chạy xong lần xoá của nó. Lỗi nằm ở TEST (không đồng bộ), không phải ở sản phẩm hay ở thay đổi GLIR của Opus (`97dd7c5` không đụng runtime/codegen).
- **Sửa:** ca có `spawn` chạy lại tối đa 8 lần; KHÔNG lần nào được xoá nhiều hơn kỳ vọng và ít nhất một lần phải đạt ĐỦ (tắt bản sửa FB-C41 ⇒ không bao giờ đủ nên vẫn ĐỎ — lập luận, CHƯA chạy tắt-sửa). Sau sửa 0/30 lỗi.
- **Còn lại:** sản phẩm chưa bảo đảm xoá bản Secret của luồng con nếu tiến trình thoát trước (không có join); là hệ quả ngữ nghĩa `spawn` không join, đã nằm trong giới hạn S203/Secret.

## FB-P2-05 — NGHIÊM TRỌNG (âm tính giả, D13): `==` trên `Option<_>` khi `_` chưa giải lúc gặp toán tử so NỘI DUNG `Secret` (2026-11-30, agent rà soát Kiểm kê GĐ1, đọc `79a8794`)
- **Triệu chứng (số thật, gritc debug):** `μa ≔ None; μb ≔ None;` rồi trong vòng `⌥ a == b {…}` TRƯỚC `a ← Some(Secret::new(7u64)); b ← Some(Secret::new(g));` ⇒ `gritc check` XANH, 0 cảnh báo (không S201); `gritc run --backend llvm` với `main = leak(7)*10 + leak(8)` trả về 21 (lượt 2 so hai secret ⇒ lộ bằng/khác ra `i32` công khai). Cùng gốc: `Option<_>` thành `f64` (D4) hoặc `&i32` (FB-C13) sau `==` ⇒ ICE E9901 ở M5 ("so cấu trúc trên kiểu không so được sau M4").
- **Phân loại:** (a) M4, âm tính giả (Secret) + ICE (f64, `&T`).
- **Nguyên nhân gốc:** FB-C19 chỉ hoãn kiểm `==` khi kiểu toán hạng ở NGỌN là biến suy diễn; với `Option<?T>` (ngọn là ADT) `eq_ok` chạy ngay và `eq_able(Infer) = true` ⇒ chấp nhận; `?T` hợp nhất với `Secret<u64>` SAU đó không ai kiểm lại. M5 `struct_eq` tin M4, khai triển mọi struct theo trường (kể cả `Secret { v }`).
- **Sửa (commit riêng sau commit test đỏ `b2d0842`):** `check/expr.rs` hoãn kiểm cả khi kiểu đã giải còn biến suy diễn LỒNG (`has_infer`), kiểm lại ở `finish` sau mặc định hoá literal; phòng thủ M5: `struct_eq` đòi `TypeDb::eq_usable` trên kiểu cụ thể, không thì ICE (không bao giờ so nội dung kiểu không `Eq`).
- **Test hồi quy:** `tests/fail/E0301_eq_nested_infer_{secret,float,ref}.gt` (trước sửa: secret XANH, float/ref ICE — corpus_e2e ĐỎ 3 mẫu). **Lưới mới:** `struct_eq_oracle.rs::equality_on_late_resolved_types_is_rechecked_after_inference` — vét cạn 5 vỏ × 13 lõi (7 so được, 6 không) × so trước/sau khi giải × `==`/`≠` = 260 chương trình qua `gritc check --json`: lõi so được ⇒ xanh, không ⇒ ĐỎ chỉ E0301/E0303. **Tắt bản sửa M4** (giữ phòng thủ M5) ⇒ lưới ĐỎ (ICE thay vì E0301), bật lại ⇒ xanh; tắt cả hai ⇒ các mẫu corpus như trước sửa (đã chạy ở commit test đỏ).
- **Chạm điều kiện cứng?** Có — D13 (secret không được so/lộ khi chưa `declassify`); báo Giang. Không có trong nhãn phát hành nào (tính năng `Eq` cấu trúc mới từ `79a8794`, cùng ngày).

## FB-P2-06 — ĐÃ SỬA (2026-11-30/12-01, Opus B): chốt (d)-tương đương GLIR→LLVM (`gt_glirllvm::check_abort_cover`) đếm cả `gritrt_abort` trong khối LLVM KHÔNG TỚI ĐƯỢC (2026-11-30, agent rà soát, đọc `2b17681`)
- **Quan sát (số thật):** test dựng tay — `want` = GLIR có `condbr %c, bad, ok` (chốt overflow tới được); LLVM hạ từ GLIR `condbr i1 0, bad, ok` (nhánh abort chết) ⇒ `check_abort_cover` trả RỖNG (chấp nhận). Tức là một bộ hạ lỗi biến điều kiện chốt thành HẰNG (hoặc bỏ cạnh vào khối abort mà vẫn giữ khối) không bị bắt — cùng lớp FB-G2-04i (đã sửa phía MIR→GLIR ở `gt_glirgen::check_abort_cover`).
- **Thử sửa và vì sao BỎ:** đếm chỉ khối LLVM tới được (`br i1 <hằng>` đi một nhánh) làm test dựng tay xanh nhưng `corpus_exe` ĐỎ ở `text_from_utf8_option_and_slice.gt` ("5 khối Abort loại 13 trong GLIR nhưng chỉ 4"): IRBuilder của LLVM TỰ GẤP `icmp ule i64 0, 1` (biên cắt hằng) thành `br i1 true, …` — chốt chết HỢP LỆ vì điều kiện hằng đúng. Phân biệt "gấp hợp lệ" với "bộ hạ làm mất chốt" cần ánh xạ từng chốt GLIR ↔ LLVM (như GUARD-02) hoặc tự gấp hằng phía GLIR — quyết định thiết kế, không sửa vội. Bản sửa + test đỏ đã bỏ trước khi đẩy (không có commit).
- **Phạm vi:** gt-glirllvm CHỈ có trong test (ADR-P2-02 điều kiện (i)); Guard-post của sản phẩm (`gt_guard::check_post` R1) cũng đếm lời gọi không theo khả năng tới được — cùng giới hạn đã biết (GUARD-02). Không phải lỗi sản phẩm. CHƯA KIỂM: có đường hạ nào thật sự sinh `condbr` hằng sai.
- **Việc kế (hỏi Opus/Giang):** chọn (1) ánh xạ chốt theo id (cần Obligation-ID trong GLIR — ADR-P2-02 CHƯA KIỂM) hay (2) gấp hằng `icmp` hai toán hạng hằng phía GLIR trước khi đếm.
- **Quyết định + test đỏ (2026-11-30, Opus B, theo ủy quyền):** chọn (2) — đếm theo khả năng tới được ở CẢ HAI phía với CÙNG phép gấp hằng tối thiểu (`condbr` trên hằng `i1`, hoặc trên `icmp` hai toán hạng hằng nguyên — đúng thứ IRBuilder gấp); GLIR nói chốt tới được mà LLVM không ⇒ vi phạm. Phép gấp phía GLIR yếu hơn LLVM ⇒ báo giả (đỏ, an toàn); mạnh hơn ⇒ chỉ bỏ chốt chết theo ngữ nghĩa GLIR. Bỏ (1) vì GLIR chưa mang Obligation-ID. Test đỏ: `crates/gt-glirllvm/tests/backend.rs` `the_abort_cover_rejects_an_abort_made_dead_by_a_constant_branch` (trước sửa: `check_abort_cover` trả rỗng).
- **Sửa (commit riêng sau test đỏ `6bfde13`):** `gt_glirllvm::check_abort_cover` — phía GLIR `reachable` gấp `condbr` trên hằng `i1` hoặc `icmp` hai hằng nguyên (`null`/`null` với eq/ne) (`const_cond`); phía LLVM chỉ đếm `gritrt_abort` trong khối tới được, `br i1 <hằng>` đi một nhánh (`llvm_reachable`, toán hạng `br` = [đk, đích sai, đích đúng] — chiều đúng được test đỏ kiểm). Kiểm: `backend` 6/6 (test đỏ nay xanh; **tắt bản sửa** = trạng thái `6bfde13` ⇒ đỏ); `corpus_exe` 460 tệp, 70/70 ≡, 0 vi phạm Guard/chốt (d) — gồm `text_from_utf8_option_and_slice.gt` (ca gấp hợp lệ đã làm đỏ bản sửa thử trước). Giới hạn: phép gấp tối thiểu; bộ hạ biến điều kiện thành hằng ĐÚNG giá trị GLIR gấp được thì không phân biệt (tương đương ngữ nghĩa).

## FB-P2-07 — NGHIÊM TRỌNG (âm tính giả, D12): chu trình khởi tạo/đọc `□`/`■` đi qua THÂN HỢP ĐỒNG `⊳`/`⊲` lọt kiểm dừng (2026-11-30, agent rà soát, đọc `528a22c` FB-G2-01)
- **Triệu chứng (số thật):** `□ C: u64 ≔ f(1); ƒ g(x: u64) → bool ! ∅ { C > x } ƒ f(x: u64) → u64 ! ∅ ⊳ g(x) { x }` ⇒ `gritc check` XANH (1 ghi chú N0901: kiểm `⊳` lúc chạy); `gritc build` + chạy exe ⇒ **Segmentation fault, mã 139** (đệ quy vô hạn C → f → ⊳ → g → C). Biến thể `■ S ≔ f(1)` với `⊲ g(result)` đọc S: check XANH, backend llvm từ chối muộn ("vòng phụ thuộc khởi tạo").
- **Phân loại:** (a) M8 gt-term, âm tính giả.
- **Nguyên nhân gốc:** `const_cycles` (FB-G2-01) chỉ dựng đồ thị trên thân `Fn`/`Const`/`Static`; thân `Pre`/`Post` (chạy lúc chạy mỗi lần gọi khi M7 không chứng minh được) bị bỏ. FB-C35 đã gộp thân hợp đồng vào nút hàm cho đồ thị đệ quy HÀM nhưng không cho đồ thị khởi tạo.
- **Sửa (commit riêng sau commit test đỏ `f4c33ab`):** `const_cycles` gộp cạnh của thân hợp đồng vào nút hàm sở hữu (`sig_node`) như FB-C35 — bảo thủ: kể cả hợp đồng M7 chứng minh được tĩnh.
- **Test hồi quy:** `tests/fail/E0703_const_cycle_through_precondition.gt`, `E0703_static_cycle_through_postcondition.gt` (trước sửa: XANH — corpus_e2e ĐỎ 2 mẫu). **Lưới mới:** `crates/gt-driver/tests/const_cycle_oracle.rs` — bộ sinh 120 chương trình (3 `□`/`■` + 3 hàm, mỗi thân/`⊳`/`⊲` đọc/gọi ngẫu nhiên) ⇄ mô hình Rust độc lập (chu trình trong đồ thị gộp ⇔ ĐỎ chỉ E0703, không ⇔ xanh). **Tắt bản sửa** ⇒ lưới ĐỎ ngay ca 0; bật lại ⇒ xanh.
- **Chạm điều kiện cứng?** Có — D12 (chương trình được chấp nhận phải dừng); báo Giang. Có từ khi `const_cycles` ra đời (`528a22c`, 2026-11-26).

## Nghi vấn 2026-11-30 (agent rà soát `9d901b6`, CHƯA KIỂM, không sửa): `Option::unwrap` ở codegen chép `Option<T>` vào ô `opt.tmp` và KHÔNG xoá
`option_op` (`gt-codegen-llvm/src/lower.rs`) `store` đối số vào alloca rồi nạp payload; với `T` chứa `Secret` bản sao bit ở lại trên ngăn xếp (khác FB-C41: `Owned::into_inner` xoá khối heap). HIỆN KHÔNG TỚI ĐƯỢC: `Option<T>` không `Copy` nên `unwrap` chỉ qua khi M7 chứng minh `⊳ self.is_some()`; mọi thử với `Option<Secret<u64>>` (`s3.gt`: tham số `⊳ o.is_some()`) đều E0902. Nếu sau này `unwrap` được dùng với Secret, cần `secret_wipe` ô tạm (như `OwnedIntoInner`) và test đếm xoá trong `secret_wipe.rs`.

## FB-V3-01 — ĐÃ SỬA (2026-12-01): `Diagnostics::finish` cắt 200 mục theo vị trí, không theo mức độ ⇒ ghi chú N0601/N1401 xoá sạch lỗi đỏ/vàng đứng sau (Gemini V3-01, đã TỰ TÁI HIỆN)
- **Hiện tượng:** 210 hàm sinh `N0601` đứng trước một `255u8 + 1u8` ⇒ `check` → `green`, `notes: 200`, `E0601` biến mất (cũng với `E1401` sau 205 `N1401`). Cổng fail-closed bị vượt.
- **Nguyên nhân:** `finish()` sắp theo (tệp, vị trí, mã, msg) rồi giữ 200 mục ĐẦU không phân biệt mức độ; `pipeline::merge` bỏ trường `truncated`.
- **Sửa:** cắt theo ưu tiên ICE > Error > Warn > Note (chỉ cắt lỗi đỏ khi đã đầy bởi ICE+đỏ; vẫn đỏ), kết quả giữ thứ tự vị trí; `Diagnostics::add_truncated` + `merge` cộng dồn `truncated`.
- **Test:** `tests/fail/E0601_after_many_notes_not_truncated.gt` (ĐỎ trước sửa: green), `tests/fail/E1401_after_many_unused_allow_notes.gt`, `gt-diag/tests/code_and_report.rs::report_limit_keeps_errors_over_notes_regardless_of_position`.

## FB-V3-20 — ĐÃ SỬA (âm tính giả, M1): MICRO SIGN U+00B5 trong định danh/đời sống lọt `E1203` (2026-12-01, báo cáo Gemini V3)
- **Triệu chứng (số thật):** `aµ ≔ 1;` và `'µ` (đời sống) ⇒ `gritc check` XANH. U+00B5 là `XID_Start`/`XID_Continue` nhưng trông giống `μ` (KW_MUT, ký hiệu dành riêng); lexer chỉ chặn nó khi nó mở đầu một token ngoài định danh.
- **Sửa:** `is_ident_start`/`is_ident_continue` loại U+00B5; `quote()` báo `E1203` cho `'µ`. **Test:** `tests/fail/E1203_micro_in_ident.gt`, `E1203_micro_in_lifetime.gt` (ĐỎ trước sửa — commit riêng).

## FB-V3-09/10/11/14a/23/36 — ĐÃ SỬA (2026-12-01, Sonnet 5.5, từ báo cáo Gemini V3 `docs/TCB_CODE_AUDIT_GEMINI_V3.md`; cùng gốc: bí danh `■` + hạ aggregate của `gt-codegen-llvm`/`gt-glirgen`)
- **Tái hiện (số thật, `gritc run --backend=llvm`, bản `670fe31`):** V3-09 `■ IDX: usize ≔ 1usize; a[IDX]` ⇒ `check` xanh, exe SIGSEGV (`load i64, ptr null`: `fx.static_alias` để `ptr null` ở `fx.locals`, `Index`/`Subslice` nạp thẳng); V3-10a `peek(&GLOBAL)` ×2 với `Drop` ⇒ `main` trả 1011 (đúng 1010: `Drop` chạy lên `@static.GLOBAL`); V3-10b `KEY.declassify()` ×2 ⇒ 4200 (đúng 4242: `Wipe` xoá global); V3-11 `p ← (p.1, p.0)` / `a ← [a[1], a[0]]` ⇒ LLVM 2020 (thông dịch MIR 2010 — đúng); V3-14a `Option<Secret<u64>>::unwrap` ⇒ không `gritrt_secret_wipe` ô `opt.tmp` (bác "HIỆN KHÔNG TỚI ĐƯỢC" của nghi vấn `b9cff02`: `⎇ o.is_some() { o.unwrap() }` xanh).
- **Sửa:** `lower.rs` — hàm `local_ptr` (tra bí danh) cho `Index`/`Subslice`; `Drop`/`Wipe` lên local bí danh static bị bỏ qua (static không bị chạy `Drop`/xoá); `operand` trên bí danh có `has_interior_mut` ⇒ `Unsupported` (chặn sao chép bitwise `Mutex`/`Atomic`, V3-10c); `aggregate` đọc HẾT toán hạng rồi mới ghi (V3-11); `option_op` `unwrap` xoá `opt.tmp` khi kiểu chứa Secret (V3-14a); `memcpy_nonempty` bọc `llvm.memcpy` (V3-23: không gọi khi `len == 0`, tránh `null` UB). `gt-glirgen/body.rs` — đọc hết toán hạng trước khi ghi (V3-11, cả tuple/struct/enum lẫn mảng), tên global chuỗi chống va chạm băm (`s.<hash>.<k>` khi cùng băm khác nội dung; V3-36a). `gt-glirllvm` — `declare` phải ĐÚNG chữ ký bảng runtime (V3-36b).
- **Test hồi quy:** `crates/gt-driver/tests/v3_codegen_llvm.rs` (4 test, 3 hồ sơ LLVM + thông dịch ở ca không `■`; ĐỎ cả 4 trước sửa, xanh sau) + mẫu `tests/pass/v3_11_self_ref_aggregate.gt` (vào oracle GLIR≡MIR của `glir_cover`), `tests/pass/v3_09_static_index.gt`.
- **Chưa làm / ngoài phạm vi:** V3-14b (GLIR `declassify` để lại ô phụ `$sec{k}`) CHƯA LÀM có chủ ý: GLIR→LLVM chỉ trong test, và xoá thêm làm lệch số lần xoá so với thông dịch MIR (oracle `generated_secrets` ĐỎ khi thử) — cần chỉnh oracle đếm trước; V3-14c (`insert_secret_wipes` bỏ qua lời gọi phân kỳ) thuộc `gt-dataflow`; V3-36c (`check_abort_cover` tự bật `want_defined` theo `gt_entry`) CHƯA LÀM (đổi chữ ký công khai, nhiều test gọi); V3-22 (Guard) CẦN OPUS.
- **Chạm điều kiện cứng?** Có — D13 (V3-14a: bản Secret còn trên ngăn xếp), D5/D12 (V3-09 SIGSEGV từ chương trình xanh, V3-11 biên dịch sai im lặng); báo Giang.

## FB-V3-03 — NGHIÊM TRỌNG (âm tính giả, D13/ĐKC #12): `[v; N]` không đòi `T: Copy` ⇒ double-free / `&!` chồng lấn / nhân bản `Cap` / rò rỉ N=0 (2026-12-01, kiểm toán Gemini V3 mục 4.3, đã TỰ TÁI HIỆN)
- **Triệu chứng (số thật):** `o ≔ Owned::new(&a, 42u32); arr ≔ [o; 2];` ⇒ `gritc check` XANH `[]` (trước sửa); LLVM dev `abort: heap_invalid_free` (báo cáo V3). `[r; 2]` với `r: &!u32` XANH (hai `&!` sống song song); `[cap; 2]` XANH (nhân bản `Cap<Out>`); `[o; 0]` XANH (vứt `Owned` không drop).
- **Phân loại:** (a) M4 gt-types, âm tính giả. **Nguyên nhân gốc:** `ExprKind::ArrayRepeat` trong `check/expr.rs` chỉ suy kiểu phần tử, không có ràng buộc `Copy`.
- **Sửa (commit riêng sau commit test đỏ):** `[v; N]` với `N ≠ 1` đòi phần tử `Copy` (E0309, tái dùng mã "ràng buộc trait không thoả" — KHÔNG thêm mã mới); kiểm hoãn ở `finish` (kiểu có thể còn biến suy diễn; tham số kiểu cần `T: Copy` trong phạm vi). `N = 1` chỉ di chuyển nên giữ hợp lệ. Quyết định/phương án bỏ: bắt `Copy` cho MỌI `N` (đơn giản hơn nhưng cấm `[o; 1]` vô hại).
- **Test hồi quy:** `tests/fail/E0309_array_repeat_{owned,mutref,cap,zero_leak,unbounded_param}.gt` (trước sửa XANH), `tests/pass/array_repeat_copy_ok.gt`.
- **Chạm điều kiện cứng?** D13 (Secret/Owned không nhân bản), ĐKC #12 (Cap không nhân bản) — báo Giang.

## FB-V3-04 — NGHIÊM TRỌNG (âm tính giả): `sig_matches` bỏ qua ràng buộc generic của phương thức trait ⇒ impl thêm `U: Copy` ⇒ double-free qua gọi đa hình (2026-12-01, V3 mục 4.4, đã TỰ TÁI HIỆN)
- **Triệu chứng:** `⊏ Dup { ƒ dup<U>(&self, x: U) → (U, U) ! ∅; } ⊐ Dup for S { ƒ dup<U: Copy>(…) { (x, x) } }` + `call_dup<T: Dup, U>` với `Owned` ⇒ check XANH (trước sửa).
- **Nguyên nhân gốc:** `validate.rs::sig_matches` chỉ so số lượng generics, không so `GParam::bounds`.
- **Sửa:** ràng buộc của impl trên mỗi tham số kiểu phương thức phải là TẬP CON của trait (so theo `trait_def`, không xét siêu trait — fail-closed); vi phạm ⇒ E0311 sẵn có.
- **Test hồi quy:** `tests/fail/E0311_impl_method_extra_generic_bound.gt` (trước sửa XANH), `tests/pass/impl_method_same_generic_bound.gt`.

## FB-V3-05 — NGHIÊM TRỌNG (âm tính giả): `regions_compatible` thiếu ràng buộc lifetime `Self` và đồng nhất đầu vào–đầu vào ⇒ stack UAF (2026-12-01, V3 mục 4.5, đã TỰ TÁI HIỆN)
- **Triệu chứng:** (a) `⊐<'a> Make for Holder<'a> { ƒ make(&self, x: &'a u32) → Self }` (trait: `x: &u32`) ⇒ XANH, trả `Holder` trỏ biến cục bộ; (b) `put<'a>(slot: &!&'a u32, val: &'a u32)` đồng nhất hai đầu vào độc lập của trait ⇒ XANH, ghi `&local` vào khe sống dài.
- **Nguyên nhân gốc:** `regions_compatible` chỉ so quan hệ kết quả→đầu vào (không-Self); bỏ qua đầu vào↔`Self` và đầu vào↔đầu vào.
- **Sửa:** thêm (1) lifetime của `Self` (impl) không được xuất hiện ở vị trí đầu vào không-Self; (2) hai vị trí đầu vào mà impl đồng nhất thì trait cũng phải đồng nhất; (3) impl đòi `'static` ở đầu vào mà trait không đòi ⇒ từ chối. Tất cả ⇒ E0311 sẵn có.
- **Test hồi quy:** `tests/fail/E0311_impl_leaks_self_lifetime.gt`, `E0311_impl_unifies_input_lifetimes.gt` (trước sửa XANH).

## FB-V3-07 — NGHIÊM TRỌNG (âm tính giả, D5): `&!&T` vượt D5 (2026-12-01, V3 mục 4.7, đã TỰ TÁI HIỆN)
- **Triệu chứng:** `rr: &!&Box ≔ &!r; rr.x ← 2u32; rr.set(3u32); &!(rr.x)` ⇒ XANH; ghi đè `■ G` bất biến.
- **Nguyên nhân gốc:** `place_mutable` (Field/Index) và kiểm người nhận `&!self` ở `method_call` chỉ xét lớp `Ref` ngoài cùng trong khi autoderef bóc mọi lớp.
- **Sửa:** `Checker::ref_chain_mut` — mọi lớp `Ref` của chuỗi phải là `&!` mới ghi/gọi `&!self`/mượn `&!` trường (E0308 sẵn có). `Deref` thẳng (`*rr ← …`) vẫn chỉ xét lớp ngoài (gán lại chính tham chiếu bên trong là hợp lệ).
- **Test hồi quy:** `tests/fail/E0308_double_ref_{assign_field,method_mut_self,unique_borrow_field}.gt`, `tests/pass/double_ref_mut_chain_ok.gt`.

## FB-V3-08 — NGHIÊM TRỌNG (âm tính giả, M8): `AtomicInt` không đóng dấu ⇒ `Atomic<Cell<_>>: Sync`, `Atomic<&T>: Send` (2026-12-01, V3 mục 4.8, đã TỰ TÁI HIỆN)
- **Nguyên nhân gốc:** `send.rs` coi `Atomic<T>` luôn `Send+Sync` (tin `T` chỉ bool/số nguyên) nhưng `validate.rs` cho người dùng `⊐ AtomicInt for X`.
- **Sửa:** `⊐ AtomicInt for …` ngoài prelude ⇒ E0313 ("kiểu lang dùng sai").
- **Test hồi quy:** `tests/fail/E0313_user_atomicint_{cell,ref_spawn}.gt` (trước sửa XANH).

## FB-V3-13 — NGHIÊM TRỌNG (âm tính giả): gọi tường minh `Drop::drop`; `⊐ Copy for Buf`; `⊐ Eq for Buf/File` (2026-12-01, V3 mục 4.13, đã TỰ TÁI HIỆN)
- **Sửa:** (1) `check_explicit_drop` (gt-types): mọi lời gọi (`x.drop()`, `Drop::drop(&!x)`, qua ràng buộc `T: Drop`) tới thành viên của trait lang `Drop` ⇒ E0313 (drop chỉ chạy ngầm; prelude không dùng gọi tường minh — kiểm bằng grep); (2) `⊐ Copy/Eq for X` do người dùng viết cho ADT khai trong prelude (`Buf`, `File`, …) ⇒ E0313 (luật mồ côi); (3) `⊐ Copy for X` khi X đã có `⊐ Drop` ⇒ E0313.
- **Test hồi quy:** `tests/fail/E0313_explicit_drop_{method_call,path_call}.gt`, `E0313_copy_for_prelude_buf.gt`, `E0313_eq_for_prelude_file.gt`.

## FB-V3-21 — (a) `⌥` với pattern literal f64 vượt D4; (b) `-x` u32 suy diễn muộn quấn im lặng; (d) ràng buộc generic của struct bị bỏ qua ở literal (2026-12-01, V3 mục 4.16, đã TỰ TÁI HIỆN; (b) mẫu gốc `-3u32` đã đỏ E0601 sẵn — tái hiện bằng biến thể `x ≔ 3; y ≔ -x; y → u32`)
- **Sửa:** (a) `lit_pat` báo E0303 cho `LitKind::Float`; (b) `neg_deferred` kiểm ở `finish` biến suy diễn thành số nguyên không dấu ⇒ E0301; (d) `struct_lit` đẩy nghĩa vụ `T: Bound` cho từng tham số kiểu của struct. (c) `Arena::alloc` generic nhận `Secret` = giới hạn ĐÃ BIẾT (ADR-C18/KNOWN_LIMITATIONS: chỉ rò rỉ) — không sửa; (e) `Cell<Owned>` + `core::exit` do `prune_unreachable` trong gt-dataflow — NGOÀI phạm vi gt-types, CHƯA LÀM.
- **Test hồi quy:** `tests/fail/E0303_float_literal_match_pattern.gt`, `E0301_neg_unsigned_inferred.gt`, `E0309_struct_literal_bound_unsatisfied.gt`; pass: `neg_inferred_signed_ok.gt`, `struct_literal_bound_satisfied.gt`.

## FB-V3-12 — NGHIÊM TRỌNG (âm tính giả, D12/D13): 5 lỗ hổng M7/M8 (`gt-oblig`/`gt-term`) làm vòng/đệ quy vô hạn lọt `green` (Gemini V3-12, TỰ TÁI HIỆN a, b, c, d(f06b/f06c), e(f07b/f08/f09); ĐÃ SỬA 2026-12-01)
- **(a) biến bóng dùng chung:** `GHOST_BASE + v` chung cho mọi vòng ⇒ vòng trong ghi đè bản chụp của vòng ngoài. Sửa: biến bóng RIÊNG theo (đầu vòng, biến gốc) — `Ctx::ghosts` cấp `GHOST_BASE + số_thứ_tự`, `judge_variant_edge` tra đúng bóng của vòng. Mẫu: `E0702_nested_loops_shared_ghost` (vòng ngoài `x=9→10→9…` trước sửa green).
- **(b) đệ quy qua thân `⊳`/`⊲`:** cạnh hợp đồng gộp vào nút hàm nhưng không có nghĩa vụ giảm biến thể. Sửa (`gt-term::const_cycles`): hàm đệ quy qua thân hợp đồng của chính nó/cùng chu trình ⇒ E0703. Mẫu: `E0703_fn_recursion_through_precondition`.
- **(c) `conservative_graph` thiếu cạnh `spawn(f, ..)`:** thêm cạnh gián tiếp tới đối số `Const::FnItem` của callee không thân. Mẫu: `E0703_spawn_recursion_under_conservative_graph`.
- **(d) ghi qua phép chiếu không xoá nguyên tử vị từ trong `st.env`:** sau mọi ghi có phép chiếu: xoá nguyên tử bool + vị từ `PRED_BASE` của local và `purge`. Mẫu: `E0702_stale_pred_after_nonint_field_write`, `E0702_stale_pred_after_nested_field_write`.
- **(e) `slice_atom`/`prop_of` bỏ qua `aliased`; hệ số `i8` quấn vòng:** local/gốc bị mượn `&!` không còn nguyên tử độ dài/bool; `merge_coeffs` tích luỹ `i64` (trước: debug ICE tràn, release `256·x ≡ 0`). Mẫu: `E0702_stale_len_fact_after_aliased_slice_write`, `E0702_stale_bool_fact_after_aliased_write`, `E0702_i8_coeff_wrap_hides_loop`. `f07c` (OOB dưới `--checks=proven`): cùng nguyên nhân với f07b (sự kiện độ dài cũ) — CHƯA KIỂM riêng dưới `--checks=proven`.
- **Chạm điều kiện cứng?** Có — D12 (chương trình được chấp nhận phải dừng); báo Giang.

## FB-V3-28 — ĐÃ SỬA (2026-12-01): `exhaust.rs` ngân sách chỉ tính khai triển or-pattern; tuple nhiều cột + nhánh bắt-mọi-thứ nổ 2^k nút (Gemini V3-28, TỰ TÁI HIỆN: 20 cột bool ≈ 6 s debug)
- **Sửa:** mỗi nút `missing` trừ 1 ngân sách (50 000); hết ⇒ coi chưa chứng minh vét cạn (E0305, fail-closed). Mẫu: `tests/fail/E0305_exhaust_wide_tuple_budget.gt` (22 cột; trước sửa: xanh sau ~25 s).

## FB-V3-30 — ĐÃ SỬA (2026-12-01): taint `Secret` không lan qua `*p ← raw` và đối số tham chiếu của lời gọi (`Cell::set(&c, raw)`) (Gemini V3-30, TỰ TÁI HIỆN)
- **Sửa (`gt-secrets::scan_body`):** điểm-trỏ-tới phi luồng (`pts`); ghi nhiễm qua deref hoặc lời gọi có đối số nhiễm ⇒ nhiễm mọi local được các đối số tham chiếu trỏ tới. Quá-xấp-xỉ có chủ ý (chỉ thêm cảnh báo vàng). Mẫu: `tests/warn/S202_secret_via_deref_write.gt`, `S202_secret_via_cell_set.gt`. `spawn`/`Mutex::with`/`Atomic`: đi qua cùng cơ chế đối số — CHƯA kiểm riêng từng kênh.

## FB-V3-35 — ĐÃ SỬA (2026-12-01): hàm generic đệ quy vô hạn CHƯA được gọi không vào đồ thị instance ⇒ không E0703 (Gemini V3-35, TỰ TÁI HIỆN)
- **Sửa (`gt-term::instance_graph`):** hàm generic không có instance nào được thêm làm instance "mẫu" (đối số = chính tham số kiểu); với mẫu, `TraitMethod`/`Drop` phụ thuộc tham số bị bỏ (hàm chưa gọi không chạy được) thay vì rơi về đồ thị bảo thủ. Mẫu: `E0703_uncalled_generic_infinite_recursion`.

## FB-V3-02 — NGHIÊM TRỌNG (OOB trong Grit thuần `! ∅`): `⟳ x in s` không chụp tham chiếu lát; `s ← &khác` trong thân đổi `*s` dưới chân `len` đã chụp (Gemini V3-02, TỰ TÁI HIỆN; ĐÃ SỬA 2026-12-01)
- **Triệu chứng (số thật, trước sửa):** `bonus01_forslice_oob` (`μs: &[u64] ≔ &big; ⟳ x in s { acc ← acc +% *x; s ← &empty; }`) ⇒ check XANH; thông dịch ICE "chỉ số ngoài biên"; LLVM chạy đọc ngoài biên.
- **Nguyên nhân gốc:** `for_in` (nhánh lát) dùng thẳng CHỖ `s` làm gốc: `len` chụp một lần nhưng mỗi vòng `(*s)[i]` đọc lại `s` (không assert biên vì `i < len` được coi là hiển nhiên).
- **Sửa (`gt-mir/build/expr.rs::for_in`):** khi `iter` là chỗ, chụp vào biến tạm bất biến (`&T`: Copy; `&!T`: tái mượn `&!*s` sống suốt vòng ⇒ M6 chặn ghi `*s` trong thân). Giá trị đúng: duyệt đúng lát ban đầu (10).
- **Test:** `crates/gt-mir/tests/v3_gemini_batch.rs::for_slice_iterates_a_snapshot_of_the_slice_ref_v3_02` (đỏ trước sửa; **tắt bản sửa** ⇒ đỏ). Chưa mở rộng bộ sinh/oracle (CHƯA LÀM).

## FB-V3-06 — NGHIÊM TRỌNG (UAF/ghi đè sau `&T`): `TerminatorKind::Drop` kiểm xung đột `Depth::Shallow` ⇒ bỏ qua mượn sau `*` của trường khi chạy `⊐ Drop` tuỳ biến (Gemini V3-06, TỰ TÁI HIỆN; ĐÃ SỬA 2026-12-01)
- **Triệu chứng:** `FreeOnDrop { o: &!Option<Owned<u64>> }` có `drop` ghi `*self.o ← None` trong khi `&u64` trỏ vào `Owned` sống tiếp ⇒ check XANH, heap UAF; `M { r: &!u64 }` ghi `999` qua `&u64` sống.
- **Sửa (`gt-borrowck/check.rs`):** `Drop` của kiểu có nguồn glue (`holds_glue_source`: `Drop` người dùng/`Owned`) hoặc còn tham số kiểu ⇒ truy cập SÂU (`Depth::Deep`) ⇒ E0404. Kiểu không có glue giữ drop nông (không báo oan khi trả `&*g.r` từ struct chứa tham chiếu thường).
- **Test:** `tests/fail/E0404_drop_impl_frees_owned_behind_live_ref.gt`, `E0404_drop_impl_overwrites_behind_live_ref.gt` (trước sửa: XANH).

## FB-V3-15 — NGHIÊM TRỌNG (âm tính giả E0401 + dương tính giả): `StructLit` xếp lại toán hạng theo thứ tự KHAI BÁO trước khi dataflow thấy (Gemini V3-15, TỰ TÁI HIỆN; ĐÃ SỬA 2026-12-01)
- **Triệu chứng:** `Pair { b: s, a: s.x }` / `P { b: r, a: *r }` XANH (move rồi đọc); `Pair { a: s.x, b: s }` (hợp lệ) bị E0401 oan.
- **Sửa (`gt-mir/build/expr.rs`):** khi thứ tự viết ≠ khai báo, chụp từng toán hạng vào tạm THEO THỨ TỰ VIẾT rồi mới xếp lại. Test: `tests/fail/E0401_structlit_move_then_read_field_reordered.gt`, `E0401_structlit_move_then_deref_reordered.gt`, `tests/pass/V3_structlit_read_then_move_reordered.gt`.

## Đợt V3 (gt-mir/gt-dataflow/gt-borrowck, 2026-12-01) — các sửa nhỏ kèm
- **V3-25 (dương tính giả E0401 `arr[i] ← v`, `T` có Drop):** `init_term` coi `Drop(arr[i])` là move path cả `arr`; sửa: chỉ chỗ qua `Field/Downcast` (`gt-dataflow/analyses.rs`). Mẫu: `tests/pass/V3_array_elem_assign_drop_type.gt`.
- **V3-31 (§3a):** `for i in x..({x ← 10; 5})` / lượng từ dùng `as_operand` hai cận không chụp ⇒ 0 vòng thay vì 5; sửa: `seq_operands`. Test `v3_gemini_batch::for_range_start_is_evaluated_before_the_end_expression_v3_31` (đỏ trước sửa).
- **V3-33:** `a..=b` rỗng bỏ qua `⋈`; sửa: nhánh rỗng chạy `invariants_at_head` rồi thoát. Mẫu `tests/fail/E0901_inclusive_empty_range_invariant_false.gt`; test chạy `empty_inclusive_range_still_checks_the_invariant_v3_33`. CHƯA XỬ LÝ: kiểm `⋈` ở lúc THOÁT `i == hi` (ngữ nghĩa bất biến tại điểm thoát của `..=` chưa quy định — xem báo cáo CẦN OPUS).
- **V3-34a:** nguồn `&!` ép sang `&[T]` dùng chung bị MOVE thay vì tái mượn ⇒ E0401 oan; sửa `unsize_of`. Mẫu `tests/pass/V3_unique_array_ref_unsize_to_shared_reborrows.gt`.
- **V3-34b:** vòng lồng trong `iter` của `for` ghi đè `pending_loop` ⇒ vòng ngoài mất khỏi `Body.loops`; sửa: cất/trả `pending_loop`. Test `loop_inside_for_iter_keeps_the_outer_loop_recorded_v3_34b` (đỏ trước sửa).
- **V3-34c:** `use_both(r, r.x)` (mượn hai pha hoãn tái mượn `&!*r`) bị E0403 oan vì `r.x` đọc lúc gọi; sửa: chụp toán hạng chỗ khác khi có toán hạng hoãn. Mẫu `tests/pass/V3_unique_ref_arg_with_field_read_arg.gt`.
- **V3-43 (tiềm ẩn, CHƯA khai thác được):** `adt_invariant` đóng băng `false` cho nút trong chu trình ADT; sửa: không ghi nhớ `false` phụ thuộc nút ngoài đang tính (`gt-borrowck/regions.rs`). Không có mẫu tái hiện.

## FB-V3-16 — ĐÃ SỬA (D12/stack, M2): chuỗi toán tử/postfix lồng trong ngoặc cộng dồn vượt `MAX_DEPTH` ⇒ tràn stack `gt-big-stack` SIGABRT (Gemini V3-16, TỰ TÁI HIỆN)
- **Triệu chứng (số thật):** `ƒ main(b: bool) → bool ! ∅ { ((…(b) ∧ b ∧ … ∧ b) ∧ b …) }` — 120 mức ngoặc × 120 toán tử `∧` (~87 KB) ⇒ `gritc check` thoát 134 `thread 'gt-big-stack' has overflowed its stack`; cỡ 3×200 (độ sâu cây 600 > 256) ⇒ XANH (không E0102).
- **Nguyên nhân gốc:** `chain_check` chỉ cộng `depth + chain` CỦA MỘT chuỗi; mỗi mức ngoặc đặt lại bộ đếm chuỗi ⇒ độ sâu CÂY = tổng các chuỗi ≈ 256·256/2 ≈ 33 000, các pass đệ quy sau (types/resolve/…) cạn stack 64 MiB. (Một chuỗi `+1u32` dài 250 còn gây OOM ở pass sau — vấn đề riêng, CHƯA ĐIỀU TRA.)
- **Sửa:** parser đo chiều cao có trọng số của cây con (`hw`, mỗi `enter`/`leave` và mỗi mắt xích chuỗi); `parse_bin`/`parse_cast`/`parse_postfix` tính chiều cao cả chuỗi `chain + max(nhánh trái, nhánh k + 1 - k)` và đòi `depth + chiều cao ≤ MAX_DEPTH` (E0102). Hệ quả: chương trình lồng cả ngoặc lẫn chuỗi nay bị từ chối sớm hơn trước (đếm bảo thủ; chỉ SIẾT).
- **Test:** `tests/fail/E0102_chain_nest_tree_depth.gt`, `E0102_chain_nest_stack_overflow.gt` (ĐỎ trước sửa: XANH).

## FB-V3-17 — ĐÃ SỬA (âm tính giả, M8): tham số `AtomicOrdering` bị gán lại SAU lời gọi lọt `E0503` (Gemini V3-17, TỰ TÁI HIỆN)
- **Triệu chứng:** `ƒ f(μo: AtomicOrdering) → u32 ! ∅ { v ≔ A.load(o); o ← AtomicOrdering::Acquire; v }` + `f(AtomicOrdering::Release)` ⇒ `check` XANH; `load(Release)` bất hợp lệ chạy được.
- **Nguyên nhân gốc:** `gt_conc::variant_of` coi phép gán duy nhất trong thân là định nghĩa của local, nhưng THAM SỐ mang giá trị do người gọi truyền (không có phép gán nào trong thân).
- **Sửa:** `variant_of` trả `None` cho local 1..=`arg_count` (fail-closed ⇒ E0503). **Test:** `tests/fail/E0503_ordering_param_reassigned_after_use.gt` (ĐỎ trước sửa).

## FB-V3-18 — CẦN OPUS (không sửa): deadlock qua `spawn` trong `Mutex::with` + chờ `! {div}` vượt `E0502` (Gemini V3-18, TỰ TÁI HIỆN)
- **Số thật:** `HI.with(wait_worker)` với `wait_worker ! {div}` = `spawn(lock_lo)` rồi vòng `⟳ { ⎇ FLAG.load(Acquire) != 0 { ⊠; } }`; `lock_lo` = `LO.with(inner)` trong đó `HI.with(set_flag)` ⇒ `check` XANH. Luồng chính giữ HI chờ cờ do worker đặt, worker giữ LO chờ HI ⇒ treo (đọc mã; CHƯA chạy exe đến cùng).
- **Gốc:** `detach` (spawn) cố ý BỎ `lock(*)` khỏi hiệu ứng worker (ADR-C12, mẫu `tests/pass/E0502_ok_spawn_worker.gt`): E0502 chỉ bảo đảm thứ tự khoá TRONG MỘT luồng, không bảo đảm gì khi luồng giữ khoá chờ luồng khác.
- **Phương án (quyết định kiến trúc, KHÔNG tự quyết):** (a) coi là giới hạn đã biết, ghi `KNOWN_LIMITATIONS`; (b) E0502 khi hàm truyền cho `Mutex::with` có hiệu ứng `div` (chờ vô hạn khi giữ khoá; hiệu ứng `div` còn dùng cho hàm chỉ `abort` ⇒ quá chặt?); (c) E0502 khi `spawn` xuất hiện bên trong hàm truyền cho `with` (loại luôn `E0502_ok_spawn_worker`).

## FB-V3-19 — ĐÃ SỬA (M3): bốn lỗi phân giải tên (Gemini V3-19, a/b/c TỰ TÁI HIỆN, d đọc mã)
- (a) `◈ ⇲ a::secret;` trong `◈ ▦ sub` công khai hàm private của `a` ⇒ tệp khác gọi `a::sub::secret()` XANH (chạy trả 42). **Sửa:** `lookup_in` (nhánh `Entry::Use`) đòi chính mục đích thấy được từ chỗ tra (`target_visible`), nếu không ⇒ `Hidden` ⇒ E0203. Mẫu `tests/fail/E0203_reexport_private_nested/`.
- (b) vòng `a::sub → b → a::other` giữa hai tệp qua module con XANH (cạnh nằm giữa module con nên không thành vòng). **Sửa:** `note_edge` thêm cạnh mức module-tệp (con trực tiếp của gốc). Mẫu `tests/fail/E0204_cycle_via_nested_module/`. Hệ quả: tệp `a` có module con dùng `b` mà `b` dùng `a` nay là E0204 (đúng: vòng a↔b).
- (c) tệp `result.gt` làm `E0205` mọi hậu điều kiện `⊲` (biến ngầm `result` va tên module-tệp). **Sửa (quyết định nhỏ, nêu để duyệt):** biến NGẦM `result` không va chạm tên module-tệp ở gốc (người dùng không đổi tên được biến này; các va chạm khác vẫn E0205). Mẫu `tests/pass/V3_result_file_module/`.
- (d) `module_name()` bỏ qua `lexed.errors` ⇒ tên module homoglyph/không NFC được nhận. **Sửa:** đòi `lexed.errors.is_empty()`. CHƯA có test riêng (đầu vào là tên TỆP; `module_file_name_for` đã ép về ASCII nên đường người dùng khó chạm).

## FB-V3-26 — ĐÃ SỬA (M5 thông dịch, ngoài TCB): `V::Fn(NodeId)` vứt `generics` ⇒ ICE "drop glue của kiểu chưa cụ thể" / mất `Wipe` Secret (Gemini V3-26, TỰ TÁI HIỆN)
- **Sửa:** `V::Fn(NodeId, Vec<Ty>)`: `Const::FnItem` cụ thể hoá generics theo khung tạo giá trị; gọi qua giá trị/`spawn`/`Mutex::with` chạy bằng `run_env` với môi trường kiểu đó. **Test:** `crates/gt-driver/tests/v3_interp_fnval.rs` (ĐỎ trước sửa: ICE).

## FB-V3-27 — ĐÃ SỬA MỘT PHẦN (gt-fmt, Gemini V3-27, TỰ TÁI HIỆN từng ca bằng đọc mã)
- ĐÃ SỬA: `& !` (ICE E9901 vì `&!` bị lex thành một token) ⇒ in `& !`; `( 1 // c1 ) // c2` (E1301 oan: hai comment cuối dòng cùng một token bị nối vào nhau) ⇒ xuống dòng; `⟳ i in 0..({ 1 } + 2) { }` (fmt bỏ ngoặc ⇒ E0101) ⇒ bọc khi toán hạng trái ngoài cùng là khối; Ed2 `(_) ≔ …` ⇒ bọc `(_)` khi mẫu không mở bằng `(`/định danh. **Test:** `crates/gt-fmt/tests/v3_27_regressions.rs`.
- **CẦN OPUS (2 ca còn lại, ICE):** `Foo<>` (AST không phân biệt `Foo` và `Foo<>`) và `t.00` (AST giữ giá trị số 0, mất văn bản `00`) ⇒ token in ra ≠ token nguồn ⇒ ICE. Phương án: (1) parser từ chối `Foo<>` và chỉ số tuple có số 0 đứng đầu (E0101; SIẾT ngôn ngữ), (2) gt-fmt chuẩn hoá hai dạng này trong `align`/`verify` (nới bộ xác minh token), (3) giữ ICE (fail-closed, không ghi đè tệp).

## FB-V3-29 — ĐÃ SỬA (công cụ xác minh fail-open, Gemini V3-29, đọc mã + thử từng ca)
- `tools/tsan_check.sh`: luôn `exit 0` ⇒ nay `exit 1` khi có báo cáo TSan (mọi loại trừ "thread leak": gồm lock-order-inversion/heap-use-after-free) hoặc mã thoát lạ ở bất kỳ lần chạy nào; `.github/workflows/ci.yml` thêm `set -o pipefail` (nếu không `| tee` che mã thoát). CHƯA CHẠY lại TSan (cần clang-20 + gt-rt dựng với TSan).
- `tools/unsafe_inventory.py`: bộ bỏ chú thích/chuỗi viết lại thành một lượt từ vựng (chú thích lồng, chuỗi thường/raw/byte, literal ký tự `'"'`, lifetime); `forbid(unsafe_code)` chỉ tính ngoài chú thích; mẫu `#[unsafe (…)]` có khoảng trắng; quét `build.rs` ở gốc crate. Thử 6 ca (`"/*"…"*/"`, `'"'`, thuộc tính cách, chú thích, lồng, raw): đúng cả 6; số `unsafe` của HEAD không đổi (89).
- **Việc cho agent chính:** thêm 1 khối `unsafe` trong test của `runtime/gt-rt/src/lib.rs` (FB-V3-39) ⇒ `docs/unsafe_baseline.json` cần `runtime/gt-rt/src/lib.rs`: 89 → 90 (`python3 tools/unsafe_inventory.py --write` sau khi đọc).

## FB-V3-37 — ĐÃ SỬA (DoS, gt-driver LSP, Gemini V3-37, đọc mã)
- `read_msg` cấp `vec![0u8; Content-Length]` không trần ⇒ abort/OOM. **Sửa:** trần 64 MiB, dòng tiêu đề ≤ 8 KiB, đọc qua `take` (bộ nhớ theo dữ liệu thực nhận); vượt ⇒ thoát mã 1. **Test:** `crates/gt-driver/tests/lsp.rs::lsp_rejects_absurd_content_length_without_crashing`. `AstSpans` đệ quy chạy trong `run_with_big_stack` và độ sâu nay bị FB-V3-16 chặn; việc bỏ qua `ParamKind::Self_` chỉ ảnh hưởng hiển thị (hover/định nghĩa), CHƯA sửa.

## FB-V3-38 — ĐÃ SỬA (che dấu sập, Gemini V3-38, đọc mã; CHƯA KIỂM trên Windows)
- Mã thoát ÂM (NTSTATUS như `0xC0000005` = số âm) bị `clamp(1,255)` thành `ProgramExit(1)`. **Sửa:** `gt_driver::verdict::run_end_from_exit` ⇒ `Internal` (ICE, exit 2) cho mã âm; dùng ở `native::run_exe_timeout` và `rig run`. Thư mục tạm của `gritc run`: `native::secure_temp_dir` (tên pid+thời gian+bộ đếm, `create_dir` nguyên tử, 0700) thay cho `/tmp/gritc-<pid>` đoán được. **Test:** `native.rs::transient_tests::negative_status_is_internal_and_temp_dirs_are_unique`.

## FB-V3-39 — ĐÃ SỬA (gt-rt, Gemini V3-39, đọc mã)
- `ffi_bytes(p, n>0)` không kiểm `p.is_null()` ⇒ UB `from_raw_parts` (nay trả `None` ⇒ `gritrt_env_var` trả −1); `gritrt_env_var` rò rỉ + phình `files()` mỗi lần gọi ⇒ nay dùng lại tay cầm khi giá trị không đổi. **Test:** `runtime/gt-rt/src/lib.rs::env_var_null_nonzero_len_is_rejected_and_repeat_calls_do_not_grow_table`.

## FB-V3-40 — ĐÃ SỬA (lib/std, Gemini V3-40)
- `next_cap(2^63+1)` abort `overflow` ⇒ bão hoà 2^63; `parse_i64("-")` ⇒ `Invalid` (quyết định nhỏ, như Rust; trước là `Empty`); `pow_u64` O(exp_) ⇒ bình phương liên tiếp ≤ 32 vòng (cùng kết quả); `HashMap::rebuild(n)` công khai tự giữ bất biến (`live`, số ô ≥ 4·(live+1) luỹ thừa 2). **Test:** `std2_lib.rs` (mô hình `m_pi64` cho `"-"`, số mũ khổng lồ ở `pow_u64`, `next_cap_saturates_and_public_rebuild_keeps_the_map_consistent`).

## FB-V3-41 — ĐÃ SỬA (rig, Gemini V3-41, TỰ TÁI HIỆN)
- `rig.lock` có băm đa byte cắt giữa ký tự ở byte 23 ⇒ panic exit 101 ⇒ cắt theo KÝ TỰ. Gói gốc và gói phụ thuộc cùng tên (tổ tiên–hậu duệ) ⇒ hai mục `name = "foo"` trong `rig.lock` ⇒ nay lỗi mã 11. **Test:** `crates/rig/tests/rig.rs::lock_with_multibyte_hash_is_a_mismatch_not_a_panic`, `ancestor_and_descendant_with_same_package_name_are_rejected`.

## FB-V3-44 — ĐÃ SỬA MỘT PHẦN (công cụ, Gemini V3-44, đọc mã)
- `tools/main_check.sh`: `*.md` chỉ tính ở GỐC kho (một `crates/x/src/y.md` có thể được `include_str!`); `git diff --no-renames` (đổi tên mã sản phẩm sang `docs/` không còn bị che). `doc_test.py` bỏ qua hàng rào không nhãn `grit` là THIẾT KẾ đã ghi ở đầu tệp; `check_expectations.py`/`fuzz_session.sh`/`mut.py`: báo cáo không nêu lỗi cụ thể ⇒ CHƯA RÀ.
