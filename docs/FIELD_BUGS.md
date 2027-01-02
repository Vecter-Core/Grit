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

## FB-V3-18 (bản cũ, ĐÃ THAY bằng mục "ĐÃ SỬA" ở cuối tệp): deadlock qua `spawn` trong `Mutex::with` + chờ `! {div}` vượt `E0502` (Gemini V3-18, TỰ TÁI HIỆN)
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
- **ĐÃ QUYẾT + CÀI (Q-V3-27, 2026-12-01):** hai ca còn lại (`Foo<>`, `t.00`) nay E1301 (không ICE, không ghi tệp) kèm gợi ý; test `v3_27_regressions.rs::empty_generic_args_and_leading_zero_tuple_index_are_e1301_not_ice_v3_27` (ĐỎ f35a267). Bản gốc ghi nhận: **(đã xử lý)** `Foo<>` (AST không phân biệt `Foo` và `Foo<>`) và `t.00` (AST giữ giá trị số 0, mất văn bản `00`) ⇒ token in ra ≠ token nguồn ⇒ ICE. Phương án: (1) parser từ chối `Foo<>` và chỉ số tuple có số 0 đứng đầu (E0101; SIẾT ngôn ngữ), (2) gt-fmt chuẩn hoá hai dạng này trong `align`/`verify` (nới bộ xác minh token), (3) giữ ICE (fail-closed, không ghi đè tệp).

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

## FB-V3-22 — ĐÃ SỬA (IR Guard + codegen LLVM, Gemini V3-22, TỰ TÁI HIỆN; Opus 5.5)
- **(a) Guard báo giả (cg06):** `■ fast: i64 ≔ 1i64;` — `check` xanh, `build --backend=llvm` ĐỎ `E1101` "cờ sinh poison/UB `fast`" ở cả 3 hồ sơ: luật 5 tách từ trên CẢ văn bản lệnh, kể cả tên `@"static.cg06::fast"`/`%fast` (cũng với `nsw`, `samesign`… làm tên). **Sửa:** cờ đọc qua API LLVM (`nsw nuw exact nneg disjoint` + 7 cờ fast-math); lưới chữ dự phòng chỉ trên văn bản đã BỎ mọi tên/chuỗi (cho `samesign`, `uitofp nneg` — LLVM-C 20 chưa có API — và cờ trong biểu thức hằng).
- **(a') Guard thiếu chặn (IR dựng tay, tái hiện được):** `call asm` (đích không phải hàm ⇒ `callee_name = None` ⇒ lọt luật đích), `module asm`, `@llvm.global_ctors/dtors`/`llvm.used`, alias/ifunc, `inttoptr`, thuộc tính `denormal-fp-math`/`fp-contract` (và mọi thuộc tính FP không an toàn TRƯỚC tối ưu: trước đây chỉ Guard-post xét), metadata `!gt.obl/!gt.attest/!gt.instances` không phải chuỗi ⇒ `.into_metadata_value()` PANIC. **Sửa:** luật G1–G9 (`docs/TCB_INTRINSICS.md` mục G, viết trước mã; quyết định + phương án bỏ ghi ở đó). `inttoptr` và thuộc tính chuỗi chỉ cấm TRƯỚC tối ưu (đo: SROA LLVM 20 sinh `inttoptr` ở 4/115 mẫu `release-o2`).
- **(b) cg04:** `i128/u128 as f64` (kiểm "chính xác" |x| ≤ 2^53, D1) sinh `add i128 %x, i64 2^53` ⇒ verifier ⇒ `E1101` hậu-xanh. **Sửa:** hằng cùng kiểu với `x` (`gt-codegen-llvm/src/lower.rs::cast_fits`).
- **Test (ĐỎ trước, commit 0a8d3e1):** `crates/gt-guard/tests/guard.rs` (10 test `*_v3_22` + đối chứng gọi gián tiếp), `crates/gt-driver/tests/v3_guard_llvm.rs` (2: tên trùng từ khoá cờ ở 3 hồ sơ; `i128/u128 as f64` giá trị + abort `cast_lossy` ≡ thông dịch). Sửa: c9113c6 (Guard), 5001c07 (cg04). Kiểm bằng tắt bản sửa: chính là trạng thái ĐỎ ở 0a8d3e1.
- **Hồi quy:** 115 mẫu `tests/pass` có `main` × {dev, release, release-o2} dựng lại bằng gritc mới: 0 `E1101` (346 qua; 5 timeout >90 s `e0317_*` và 3 "không có `main`" `e0318_vec_of_slice_refs` — GIỐNG HỆT trước sửa).
- **Đột biến Guard (`docs/MUTATION_GT_GUARD_V3_22.jsonl`, 1 worker, `cargo test -p gt-guard --test guard`, clone sạch tại 5001c07 + test a60092c):** 119 đột biến trên các dòng mới/đổi: **107 tự động** (`tools/mut.py`, `GRIT_MUT_LINES`): 96 giết / 7 sống TƯƠNG ĐƯƠNG (lập luận từng dòng trong sổ) / 4 không biên dịch (let-chain); **12 tay** (hướng chấp nhận thêm IR): 11 giết / 1 sống tương đương (nhánh 'dòng toàn cục không nhận dạng' không tới được bằng IR LLVM hợp lệ). Một con sống vòng 1 (`strip_names` không bỏ chuỗi `"…"`) bị giết bằng test đối chứng `section "inttoptr fast"` (a60092c).
- **Không tái hiện được trên HEAD (không sửa):** t15 (va chạm symbol impl: thử inherent+trait cùng tên, `S<u32>`/`S<u64>` cùng tên phương thức, `S::m_` vs `S_::m` — đều chạy đúng), t17 (`S::m(&s)`, `T::m(&s)`, `S::get` generic — xanh và chạy đúng), t08c (bí danh `≡` cho static `Cell` ⇒ E0501 đúng), t21 (`S as u32` với struct/enum/hàm ⇒ E0301; static `u8/bool/char` `as u32` chạy đúng). Tệp gốc của Gemini không có trong kho. **t16 (TÁI HIỆN, CHƯA SỬA — vùng gt-types/nhóm 3):** `ƒ id<T>…; □ K: u32 ≔ id(3u32);` ⇒ check xanh, LLVM `E1101` "hàm `…id_u32_…` không thuộc bảng instance của M4" (bảng instance của M4 không thu lời gọi generic trong thân `□`), thông dịch MIR ICE "hằng ngoài phạm vi thông dịch". Fail-closed (không có binary).

## FB-V3-24 — ĐÃ SỬA (ICE trên chương trình sai, M4): `⏎` trong hợp đồng / `⊠` trong `⋈` nhắm vòng ngoài ⇒ ICE E9901 ở M5 (Gemini V3-24, TỰ TÁI HIỆN; quyết định Opus 2026-12-01 Q-V3-24)
- **Số thật trước sửa:** `⟳ … ⋈ { ⏎ 7u32; true }`, `⊳ { ⏎ 0u32; x > 0u32 }`, `⊲ { ⏎ 1u32; result == x }`, `⋈ { ⊠; true }` ở vòng trong ⇒ cả 4 `check` ⇒ `ice ['E9901']` ("MIR … không hợp lệ").
- **Sửa (gt-types):** `⏎` khi `in_contract > 0` ⇒ E0301; khi kiểm hợp đồng (`⊳ ⊲` và `↓ ⋈`) ngăn xếp vòng ngoài bị ẩn ⇒ `⊠`/`⊡` nhắm vòng ngoài ⇒ E0301 sẵn có. `⊠` của vòng NẰM TRONG hợp đồng vẫn hợp lệ.
- **Test:** `tests/fail/E0301_return_in_loop_invariant.gt`, `E0301_return_in_precondition.gt`, `E0301_return_in_postcondition.gt`, `E0301_break_in_inner_invariant.gt` (ĐỎ trước sửa: ICE); `tests/pass/V3_break_in_loop_inside_contract.gt`. Commit `5a3366c` (test), `126698c` (sửa).

## FB-V3-33b — ĐÃ SỬA (hợp đồng bị bỏ qua lúc chạy): vòng `a..=b` không kiểm `⋈` lúc THOÁT (quyết định Opus 2026-12-01 Q-V3-33-exit)
- **Số thật trước sửa:** `μs ≔ 0u32; ⟳ i in 0u32..3u32 ⋈ s < 3u32 { s ← s + 1u32; }` ⇒ abort `invariant` (mã 70, LLVM); cùng thân với `0u32..=2u32` ⇒ chạy xong trả 3.
- **Sửa (`gt-mir::for_in`):** khi `i == hi` ở bước tăng, chạy `invariants_at_head` rồi mới thoát. Test `crates/gt-mir/tests/v3_gemini_batch.rs::inclusive_range_checks_the_invariant_on_exit_like_exclusive_range_v3_33` (ĐỎ trước sửa, gồm ca `254u8..=255u8` không tràn). Commit `b9616fd`.
- **Phát hiện kèm, CHƯA LÀM:** `⋈`/`↓` của for-in nhắc BIẾN LẶP (`⟳ i in 0u32..3u32 ⋈ i < 5u32 { … }`) ⇒ `check` ICE E9901 ("biến LocalId … chưa được khai báo trong MIR"). Quyết định (Q-V3-33-exit): biến lặp không ở trong phạm vi hợp đồng của chính vòng ⇒ E0201 ở M3/M4. Việc cho agent thực thi (mẫu `tests/fail/E0201_loop_var_in_own_invariant.gt` ĐỎ trước).

## FB-V3-14b — ĐÃ SỬA (D13, chỉ đường GLIR — ứng viên, chỉ trong test): `Secret::declassify` chép cả Secret vào ô phụ `sec{k}` không bao giờ xoá (quyết định Opus 2026-12-01 Q-V3-14b)
- **Sửa (`gt-glirgen::declassify_in_place`):** đọc trường 0 thẳng từ địa chỉ chỗ nguồn (chỗ đó được MIR `Wipe` sau move); đối số không phải chỗ ⇒ `Unsupported`. Không thêm lần xoá ⇒ oracle `glir_interpreter_agrees_with_the_mir_interpreter_on_generated_secrets` KHÔNG đổi và vẫn xanh.
- **Test (oracle mới, tổng quát):** `crates/gt-driver/tests/glir_cover.rs::glir_declassify_leaves_no_unwiped_whole_secret_copy_on_the_stack_v3_14b` — mọi ô nhận `Store` kiểu tổng hợp phải được đưa cho `gritrt_secret_wipe`; ĐỎ trước sửa (`["sec1"]`).

## FB-V3-36c — ĐÃ SỬA (chốt kiểm suy kỳ vọng từ chính sản phẩm): `gt_glirllvm::check_abort_cover` suy "có hàm vào" từ `m.get_function("gt_entry")` (quyết định Opus 2026-12-01 Q-V3-36c)
- **Sửa:** tham số `has_entry: bool` do người gọi khai (`Opts.entry.is_some()` trong `tests/support/mod.rs`). Test `crates/gt-glirllvm/tests/backend.rs::the_abort_cover_takes_the_entry_expectation_from_the_caller_v3_36c` (ĐỎ trước sửa: module thiếu `gt_entry` khi được yêu cầu vẫn được chấp nhận).

## FB-V3-32 — ĐÃ SỬA (âm tính giả rộng hơn báo cáo): nhánh chết theo literal `⎇ false { … }` không qua M6/M7/M8 (Gemini V3-32, TỰ TÁI HIỆN; quyết định Opus 2026-12-01 Q-V3-32)
- **Số thật (bản `126698c`, `gritc check --json`):** XANH cả: `⎇ false { 300u8 } ⇝ { 1u8 }` (E0601), `⎇ false { ⟳ { } }` (E0701), `⎇ false { r ≔ &!x; x ← 2u32; *r ← 3u32; }` (mượn), `⎇ false { talk(); }` với `talk ! {io}` trong `! ∅` (E0801), `x ≔ 0u32; ⎇ false { 7u32 / x }`.
- **Gốc:** `gt-mir::if_into` gấp literal (ADR-020 §4b) bằng cách KHÔNG hạ nhánh chết ⇒ mọi pass trên MIR không thấy nó.
- **Quyết định:** CFG giữ cả hai nhánh (`switchInt` trên hằng); chỉ `completeness` (E0307/`→ !`) dùng phép tới-được gấp `switchInt` hằng. Mã sau `⏎ ⊠ ⊡`/`→ !` vẫn bị `prune_unreachable` bỏ (tới-được về cấu trúc khác tới-được theo giá trị).
- **Việc cho agent thực thi:** mẫu ĐỎ trước `tests/fail/E0601_dead_literal_branch_out_of_range.gt`, `E0701_dead_literal_branch_loop.gt`, `E0801_dead_literal_branch_effect.gt`, `E0406_dead_literal_branch_borrow.gt` (hoặc mã M6 thực tế); giữ `validator_and_checks.rs::literal_true_and_false_conditions_are_folded_but_nothing_else` cho E0307/`→ !`; cập nhật có chủ đích `tests/golden/mir/control_flow.mir` (`folded`); kiểm `tests/golden_ll` không đổi (không mẫu pass nào dùng `⎇ true/false`), chạy `cargo test -p gt-driver --test llvm` (khối `FallOff` còn sau `⎇ true { ⏎ … }` phải hạ thành trap đúng mẫu Guard).

- **Đã sửa (2026-12-01):** test ĐỎ `6944f52` (4 mẫu `tests/fail/E0601|E0701|E0801|E0406_dead_literal_branch_*.gt`, trước sửa `gritc check` XANH cả bốn); sửa `a22ca3f`: `if_into` không còn gấp literal (CFG giữ cả hai nhánh, `switchInt(const true|false)`); `validate::reachable_folded` + `completeness` gấp `switchInt` hằng bool cho E0307/`→ !`; `prune_unreachable` vẫn dùng tới-được cấu trúc. Golden: `tests/golden/mir/control_flow.mir` (`folded`) đổi có chủ đích; `tests/golden/borrowck/diagnostics.txt` thêm 1 dòng mẫu E0406 mới. `golden_ll` KHÔNG đụng (CHƯA KIỂM `--test llvm`/golden_ll: không mẫu pass nào dùng `⎇ true/false`; `gritc run` LLVM trên `⎇ true { ⏎ 7 }` trả 7 và `⎇ false {⏎ 1} ⇝ {⏎ 9}` trả 9). Chạy: corpus_e2e, glir_cover (22 ok), gt-mir/borrowck/dataflow/oblig/term xanh trừ `gt-mir golden` đỏ do `loops.gt` (`↓ n - i` nhắc biến lặp ⇒ E0201 theo V3-33, agent khác — cần sửa mẫu golden loops).

## FB-V3-33c — ĐÃ SỬA (ICE trên chương trình sai): `⋈`/`↓` của for-in nhắc BIẾN LẶP (quyết định Opus Q-V3-33-exit)
- **Số thật trước sửa:** `⟳ i in 0u32..3u32 ⋈ i < 5u32 { … }` ⇒ ICE E9901 (M5); `⟳ i in 0u32..3u32 ↓ i { … }` ⇒ XANH (N0601). **Sửa (`gt-resolve::loop_expr`):** biến lặp chỉ được đưa vào phạm vi SAU khi phân giải `↓`/`⋈` ⇒ E0201. **Mẫu:** `tests/fail/E0201_loop_var_in_own_invariant.gt`, `E0201_loop_var_in_own_variant.gt` (ĐỎ f29f783).

## FB-V3-45 — ĐÃ SỬA (hết bộ nhớ ở M7, DoS biên dịch): chuỗi `1u32 + 1u32 + … ` dài 250 (gt-oblig `defs`)
- **Số thật:** 250 phép cộng literal ⇒ `gritc check` hết bộ nhớ (ulimit 8 GB: "memory allocation failed" sau ~61 s; n=100: 7 s). **Pass:** M7 (`gt-oblig::analysis`, gdb: `settle`/`check_descending` nhân bản `Term`). **Gốc:** `defs[tmp]` giữ biểu thức ĐÃ THẾ (cỡ O(k) cho phép cộng thứ k; `flag` của `Chk` chứa `res` hai lần), mọi trạng thái khối nhân bản chúng ⇒ O(n³).
- **Sửa:** định nghĩa có > 32 nút (`MAX_DEF_NODES`; `Chk`: res > 16) bị BỎ — `term_of` rơi về `Var(dst)`, môi trường vẫn giữ khoảng của `dst` ⇒ chỉ mất độ chính xác quan hệ, không mất đúng đắn. Sau sửa: 846 MB, 7 s, xanh. (Thử trần 256: vẫn 4,8 GB — không đủ.) **Mẫu:** `tests/pass/V3_long_add_chain_250.gt` (ĐỎ 5b0e5f7). Thời gian vẫn siêu tuyến tính (n=100: 7 s) — CHƯA tối ưu.

## FB-V3-12f — ĐÃ SỬA (dương tính giả E0702): bản sửa V3-12e quá chặt — `&!*a` làm mất sự kiện độ dài của `a`
- **Triệu chứng:** `touch(a); ⟳ i < a.len() ↓ a.len() - i {…}` với `a: &![u32]` ⇒ E0702 oan (gặp ở bộ sinh `std2_lib::new_std_functions_match_…`: `a.sort()` rồi vòng ⇒ 3×E0702 ở `sig_u32/sig_i64/sig_u8`). **Kết luận:** do V3-12e siết (`slice_atom` bỏ qua `aliased[i]`, mà `aliased` đặt cho MỌI mượn `&!` có gốc là local, kể cả tái mượn `&!*a`), KHÔNG phải lỗi bộ sinh/HELPERS.
- **Sửa:** chỉ mất sự kiện độ dài khi chính biến bị mượn (`&!a`, place trần — con trỏ có thể ghi đè cả con trỏ béo); `&!*a`/`&!(*a)[i]` mượn phần được trỏ, không đổi độ dài của `a`. Mẫu cũ `E0702_stale_len_fact_after_aliased_slice_write` VẪN đỏ đúng (đã kiểm). **Mẫu:** `tests/pass/V3_len_variant_after_mut_reborrow.gt` (ĐỎ 7eab958).

## FB-V3-42 (phần interp.rs) — KHÔNG TÁI HIỆN, không sửa (thông dịch ngoài TCB)
- `Int→Char`: bộ kiểm kiểu chỉ cho `u8 as char` (`gt-types/check/expr.rs:463`) ⇒ mọi giá trị là scalar hợp lệ, `strict` vô nghĩa; không tới được từ chương trình hợp lệ. `i128`: 8 chương trình (neg MIN, MIN/-1, MIN%-1, `+%`/`*%`/`-%`/`+^`, `+`/`*`/`-` tràn) thông dịch ≡ LLVM (abort `overflow` mã 70; chia 128 bit LLVM báo "chưa hỗ trợ", fail-closed). `Move` không đánh dấu Uninit: bộ kiểm mượn từ chối dùng sau move; ca move có điều kiện + Secret thông dịch ≡ LLVM. Không sửa.

## FB-V3-22 (t16) — ĐÃ SỬA: lời gọi generic trong thân `□`/`■` không vào bảng instance của M4 (2026-12-02)
- **Số thật trước sửa:** `ƒ id<T>(x: T) → T ! ∅ { x } □ K: u32 ≔ id(3u32);` ⇒ `check` xanh; LLVM `E1101` "hàm `…id_u32_…` không thuộc bảng instance của M4"; thông dịch ICE "hằng ngoài phạm vi thông dịch".
- **Gốc (gt-types::mono::collect_instances):** gốc hàng đợi chỉ là hàm có thân KHÔNG generic; `□`/`■` (cũng có `CallRec.caller`) không bao giờ là gốc ⇒ lời gọi của chúng không sinh instance. **Sửa:** `□`/`■` không thuộc prelude là gốc (không vào bảng instance — không phải hàm). Thông dịch (gt-mir::interp): `Const::Item` của `□` nay chạy thân hằng (trước: MỌI `□` ⇒ ICE trên thông dịch); `■` giữ ngoài phạm vi (trạng thái chung) — fail-closed.
- **Test:** `llvm_generics::generic_calls_inside_const_and_static_bodies_are_instantiated_v3_22` (ĐỎ trước sửa; `□` ≡ trên hai backend, `■` LLVM), mẫu `tests/pass/V3_generic_call_in_const.gt`.

## FB-V3-21e — ĐÃ SỬA (lọt E0318): `Cell<Owned>`/`Cell<Secret>` + `core::exit` (Gemini V3-21e, TỰ TÁI HIỆN 2026-12-02)
- **Số thật trước sửa:** `c ≔ Cell::new(Owned::new(&al, 3u64)); core::exit(0);` (`! {mem, div}`) ⇒ `check` XANH, LLVM chạy exit 0; bỏ `core::exit` ⇒ E0318. Tương tự `Cell::new(Secret::new(7u64))`.
- **Gốc:** E0318 cho kiểu CỤ THỂ do elaborate (gt-dataflow) báo khi gặp terminator `Drop`; `prune_unreachable` (gt-mir::build) bỏ khối sau `core::exit` ⇒ không còn `Drop` ⇒ không chẩn đoán. Luật là về KIỂU, không nên phụ thuộc đường tới được.
- **Sửa (gt-types::check, `check_vec_element`):** lời gọi thành viên `Cell`/`Mutex` với `T` cụ thể giữ nguồn glue (`holds_glue_source`: Owned/Secret/Drop người dùng) ⇒ E0318 ở M4, trừ trong thân `□`/`■` (`■ Mutex<Secret>` vẫn hợp lệ). Siết nhẹ: nay cũng từ chối `Cell<Owned>` chỉ được di chuyển đi không drop (trước lọt) — đúng tinh thần ADR-C18. Mẫu (ĐỎ 61ef5a4): `tests/fail/E0318_cell_of_owned_before_exit.gt`, `E0318_cell_of_secret_before_exit.gt`. Đã chạy: gt-types, gt-mir, corpus_e2e, llvm_generics xanh. CHƯA KIỂM: toàn bộ test gt-driver/gt-dataflow sau sửa (agent chính chạy cổng).

## FB-V3-45 (cập nhật 2026-12-02) — đo lại thời gian
- Bản dev HEAD (gritc debug dựng 02:29): chuỗi `1u32 + …` n=25 → 0,08 s; 50 → 0,22 s; 100 → 0,8–0,9 s; 200 → 3,5 s; 250 → 5,9 s (≈ n^2,1, tải máy 3/4 lõi); n ≥ 257 bị parser chặn (E0102 "> 256 mức") nên chi phí có cận trên ~6 s dev. Con số "n=100: 7 s" của mục trên đo bằng `target/release/gritc` CŨ (30-11, trước bản sửa; đo lại: 6,3 s n=100, 44 s n=200). Không đổi chính sách giới hạn; chưa tối ưu thêm (CHƯA định vị điểm nóng bằng profiler; độ siêu tuyến tính còn ~bậc 2 và bị chặn bởi E0102).

## FB-V3-14c — ĐÃ SỬA (D13, rò Secret trên khung người gọi): Secret MOVE vào lời gọi PHÂN KỲ không bao giờ bị xoá (Gemini V3 §4.14c; QĐ-1 2026-12-02)
- **Số thật trước sửa (đo 2026-12-02):** `key ≔ Secret::new(12345u32); sink(key)` với `sink(k) → ! ! {div}` (vòng quay hoặc `core::exit(0u32)`) ⇒ `check` xanh; IR `main` KHÔNG có `gritrt_secret_wipe` trước `call @sink` (bản sao `key` ở khung `main` sống tới hết tiến trình dù `sink` đã xoá bản của nó). Thông dịch MIR: 2 lần xoá, kỳ vọng 3 (`sink`: move 1 + drop 1; `main`: `key` 1).
- **Gốc:** `insert_secret_wipes` chỉ chèn `Wipe` trên cạnh TRỞ VỀ của `Call { target: Some }`; lời gọi phân kỳ không có cạnh đó ⇒ điểm hết sống của `key` bị bỏ — trái chữ hợp đồng B6 ("xoá tại MỌI điểm giá trị Secret hết sống"); không đổi hợp đồng.
- **Sửa (QĐ-1):** luật MỘT CHỖ `gt_mir::secret::{moved_secret_args, divergent_call_wipes}` (đặt ở `gt-mir` vì thông dịch MIR nằm trong `gt-mir` và `gt-dataflow` phụ thuộc `gt-mir` — đặt ở `gt-dataflow` sẽ tạo chu trình; `gt-dataflow` tái xuất công khai). `insert_secret_wipes` (đường có đích) cũng dùng `moved_secret_args`. Codegen LLVM: đọc đối số vào giá trị SSA ⇒ xoá từng chỗ ⇒ `call` (`wipe_place` dùng chung với `Wipe`); thông dịch MIR: đếm + `Uninit` sau khi đọc đối số, trước khi chạy callee. `gt-glirgen` chưa hạ lời gọi phân kỳ (`Unsupported "Call không trở về"`, đã chú thích: khi hạ phải dùng đúng hàm này).
- **Test:** ĐỎ trước `eb8341b` (`v3_codegen_llvm::secret_moved_into_a_divergent_call_is_wiped_before_the_call_v3_14c` — IR, `spin`/`exit` × 3 hồ sơ; `secret_wipe::secret_moved_into_a_divergent_call_is_wiped_in_the_interpreter_v3_14c` — đếm 3). Tắt bản sửa (`divergent_call_wipes` trả rỗng) ⇒ cả hai ĐỎ (đo lại 2026-12-02).
- **Còn lại:** secret CÒN SỐNG (không move) tại lời gọi phân kỳ cũng không bị drop/xoá — tiến trình dừng; không thuộc FB này (CHƯA KIỂM có phải giới hạn cần ghi). Exe không in `gritrt_secret_wipes=` khi thoát qua `core::exit`/abort ⇒ đối chiếu số đếm LLVM↔thông dịch cho ca này CHỈ bằng IR (CHƯA có so đếm động).

## FB-V3-18 — ĐÃ SỬA (ADR-P2-12, QĐ-2 2026-12-02): hàm truyền cho `Mutex::with` có `div` ⇒ E0502 (thay mục "CẦN OPUS" cũ)
- **Số thật trước sửa:** 4 mẫu `tests/fail/E0502_div_under_lock|div_via_callee_under_lock|div_via_fn_value_under_lock|spawn_div_worker_under_lock.gt` đều `check` XANH (corpus_e2e: "4 mẫu sai kỳ vọng", commit ĐỎ `5278b66`).
- **Sửa (`gt-effects::check_lock_order`, một khối):** `effs` của hàm đối số (đã bắc cầu) chứa `div` ⇒ E0502 "giữ khoá … trong khi hàm bên trong có thể không dừng (`div`)". Không mã/cú pháp mới; không đổi hiệu ứng `spawn`. Sau sửa: 4 mẫu đỏ đúng E0502; `tests/pass/E0502_ok_div_outside_lock.gt` xanh; corpus_e2e xanh; 536 chương trình (tests/pass, tests/warn, tests/ed2/pass, apps/*, examples/*, capstone/reference + solutions) 0 bị từ chối mới (đo bằng `gritc check --json`, tìm "ADR-P2-12").
- **Đột biến:** `docs/MUT_ADR_P2_12.jsonl` — 6 tự động (6 giết) + 3 tay (2 giết, 1 sống tương đương có lập luận). Một mutant tay (`spawn` bỏ `div`) từng SỐNG ⇒ thêm `tests/fail/E0801_spawn_div_worker_undeclared.gt`.

## FB-S9a — ĐÃ SỬA (âm tính giả verifier GLIR — ứng viên, chỉ trong test; duyệt diff S9 của Opus 2026-12-04): `fn @f` lọt ra ngoài `gritrt_spawn` runtime
- **Lỗi:** verifier S9 (`7dbe949`) nhận "đối số 0 của `call @gritrt_spawn`" chỉ theo TÊN callee. Module tự định nghĩa `fn @gritrt_spawn(%f: ptr, %p: ptr)` có thân (không `declare`) ⇒ `fn @gt.tramp.0` chảy vào thân người dùng thành `ptr` thường (`store ptr %f, $leak` — lưu/so/đọc qua được), đúng điều ADR-P2-13 §4.1(g) cấm; `declare @gritrt_spawn(ptr, ptr) -> ptr` (sai bảng đóng) cũng được chấp nhận. Chưa có đường sản phẩm sinh ra (glirgen chưa hạ `spawn`, S12; GLIR→LLVM chưa hạ `Opd::Func`, S11) — lỗ ở HỢP ĐỒNG verifier.
- **ĐỎ trước sửa (`4ab2010`):** `cargo test -p gt-glir --test corpus` ⇒ `G0113_spawn_callee_has_body.glir: kỳ vọng G0113, có []`; tách mẫu đó ra ⇒ `G0113_spawn_decl_wrong_sig.glir: kỳ vọng G0113, có []`.
- **Sửa (`gt-glir::verify::spawn_is_runtime_decl`):** `fn @t` ở đối số 0 chỉ hợp lệ khi module KHÔNG có `fn @gritrt_spawn` và có `declare @gritrt_spawn(ptr, ptr) -> void` đúng chữ ký; khác ⇒ G0113. Sau sửa: `cargo test -p gt-glir` xanh (7 bộ, 0 lỗi). Đột biến (tắt bản sửa) = commit ĐỎ trên. Bộ sinh/oracle: CHƯA mở rộng (chưa có bộ sinh GLIR cho `spawn`; `spawn_gen` S13 phải sinh cả hai dạng này như ca âm — ghi vào việc S13/S14).

## FB-S10a — ĐÃ SỬA (âm tính giả thông dịch GLIR — ứng viên, chỉ trong test; duyệt diff S10/S11 của Opus 2026-12-04): worker chạm vùng của người gọi hàm vào
- **Lỗi:** mô hình D5 của S10 (`8c752d0`) chỉ cấm slot của các khung trong `frames`; vùng `Arg::Ref`/`Arg::Fat` (ngăn xếp của NGƯỜI GỌI hàm vào, dùng khi so với thông dịch MIR) không thuộc khung nào ⇒ worker ghi vào đó qua con trỏ trong hộp vẫn chạy tiếp (ở exe: đua với người gọi).
- **ĐỎ (`ac3e4b2`):** `worker_writing_the_entry_callers_reference_is_ub_fb_s10a` (`cargo test -p gt-glir --test spawn`) ⇒ FAILED (không `Ub`).
- **Sửa (`0ebb1d0`):** vùng `Arg::Ref`/`Fat` là một khung đáy luôn sống trong `Glob::frames` ⇒ bị cấm như slot khi worker chạy. Sau sửa: `cargo test -p gt-glir` + `-p gt-glirllvm` xanh. Đột biến (tắt bản sửa) = commit ĐỎ. Bộ sinh/oracle: `spawn_gen` (S13) chưa có; ADR-P2-13 §11 ghi chỉ thị.

## FB-S10b — ĐÃ SỬA (âm tính giả thông dịch GLIR — ứng viên; duyệt diff S10/S11 2026-12-04): vùng đi qua hộp vẫn thuộc luồng tạo; Arena của luồng tạo chạm được qua hộp
- **Lỗi:** S10 chỉ đánh dấu HỘP là đã giải phóng sau worker. Khối heap (`Owned`), hộp chưa trao, vùng Arena mà con trỏ của chúng nằm trong hộp: luồng tạo vẫn đọc/ghi/trả (`heap_free`)/trao lại sau worker, và worker chạm được vùng Arena của luồng tạo — ở exe (không `join`) là đua dữ liệu/UAF; thông dịch háo hức báo khớp. `heap_free` không kiểm `freed`.
- **ĐỎ (`ac3e4b2`):** `main_reading_a_heap_block_it_moved_into_the_box_is_ub_fb_s10b`, `main_freeing_…`, `main_spawning_a_box_it_moved_into_another_box_…`, `worker_reading_an_arena_region_of_main_through_the_box_…` ⇒ FAILED.
- **Sửa (`0ebb1d0`, mô hình D5′ — ADR-P2-13 §11 điểm 2):** phân vùng CHIA SẺ/NGĂN XẾP/CHUYỂN tại điểm spawn; vùng khác của luồng tạo bị cấm trong lúc worker chạy; CHUYỂN không dùng được với luồng tạo sau worker; `heap_free` kiểm `freed`/CHUYỂN; `arena_reset` giải phóng thật. Ca dương `ok_a_heap_block_moved_through_the_box_is_used_and_freed_by_the_worker` xanh. Sau sửa: `gt-glir`, `gt-glirllvm` xanh.

## FB-S10c — ĐÃ SỬA (âm tính giả thông dịch GLIR — ứng viên; duyệt diff S10/S11 2026-12-04): mở khoá ô do luồng khác giữ
- **Lỗi:** `gritrt_mutex_unlock` của thông dịch chỉ đòi ô = 1, không xem ai giữ ⇒ worker mở ô `main` giữ vẫn chạy tiếp (runtime Linux không kiểm chủ ⇒ mất loại trừ tương hỗ ở exe). Worker kết thúc khi còn giữ ô cũng không bị báo (làm sai lập luận "người giữ mức thấp hơn là tổ tiên còn sống").
- **ĐỎ (`ac3e4b2`):** `worker_unlocking_a_cell_main_holds_is_ub_fb_s10c`, `worker_ending_while_holding_a_lock_is_ub_fb_s10c` ⇒ FAILED.
- **Sửa (`0ebb1d0`):** `unlock` đòi người giữ ghi trong `holders` = mức hiện tại, khác ⇒ `Ub` "mở khoá ô không do luồng này giữ"; worker trả `Value(None)` mà còn ô giữ ở mức của nó ⇒ `Ub` "worker kết thúc khi còn giữ khoá".

## FB-S11a — ĐÃ SỬA (âm tính giả verifier GLIR / bảng instance Guard — ứng viên; duyệt diff S10/S11 2026-12-04): hàm thường mang tên bước đệm
- **Lỗi:** S11 (`12243dd`) cho hàm tên `gt.tramp.<số>` giữ tên GLIR và loại khỏi `!gt.instances`; Guard miễn trừ theo TÊN (`support_fn`). Verifier chỉ kiểm đích CỦA `fn @…` ⇒ hàm thường tên `gt.tramp.<k>` (gọi trực tiếp, hoặc làm hàm khởi tạo static, chữ ký bất kỳ) lọt khỏi luật "mọi hàm định nghĩa thuộc bảng instance".
- **ĐỎ (`ac3e4b2`):** `cargo test -p gt-glir --test corpus` ⇒ `G0114_tramp_called_directly.glir: kỳ vọng G0114, có []`; tắt riêng kiểm chữ ký ⇒ `G0114_tramp_wrong_sig_not_spawned.glir: kỳ vọng G0114, có []`.
- **Sửa (`99d54b2`, `gt-glir::verify`):** mọi hàm tên bước đệm phải `(ptr) -> void` và không là callee của `call` trực tiếp ⇒ G0114. Sau sửa: corpus 7/7 xanh. Việc tiếp (S12, ADR-P2-13 §11 điểm 1): `lower` từ chối symbol instance mang tên hàm hỗ trợ; test hình dạng thân bước đệm.

## FB-S14a — ĐÃ SỬA (âm tính giả MÔ HÌNH thông dịch GLIR — ứng viên; duyệt diff S13/S14 2026-12-04, ADR-P2-13 §12 (4)): slot ngăn xếp / vùng Arena / hộp lưu vào static bị coi là CHIA SẺ
- **Lỗi:** `spawn_call` phân vùng ưu tiên CHIA SẺ trước NGĂN XẾP/CHUYỂN và `shared_closure` chỉ dừng ở vùng đã giải phóng ⇒ mọi vùng tới được từ static qua con trỏ là "chia sẻ", kể cả slot của khung đang sống, vùng Arena và chính HỘP. Hệ quả (thông dịch báo hợp lệ khi exe có đua dữ liệu): (a) worker ghi slot của `main` qua `@P` ⇒ `Value(9)` thay vì `Ub`; (b) hộp cũng nằm trong `@P` ⇒ `main` ghi lại hộp sau spawn không bị bắt; (c) worker đọc vùng Arena của `main` qua `@P`. Mã Grit hợp lệ không tạo được (borrowck cấm `&` tới local/Arena vào static; hộp do glirgen sinh) ⇒ không phải FB sản phẩm; là lỗ soundness của oracle/ngữ nghĩa tham chiếu GLIR (bắt lỗi glirgen và GLIR tay).
- **ĐỎ (`243bd9b`):** 3 ca `gt-glir/tests/spawn.rs`: `worker_writing_a_stack_slot_of_main_published_in_a_static_is_ub_fb_s14a` (được `Value(Some(9))`), `worker_reading_an_arena_region_of_main_published_in_a_static_is_ub_fb_s14a` (được `Value(Some(0))`), `main_writing_the_box_after_spawn_when_the_box_is_also_published_in_a_static_is_ub_fb_s14a` (được `Value(Some(2))`) ⇒ FAILED 3/50.
- **Sửa (`gt-glir::interp`):** `shared_closure` không đi vào và không đi qua vùng NGĂN XẾP (`stack_regions`: slot khung sống + Arena) và mọi hộp trong `boxes`; vùng này nằm ngoài CHIA SẺ nên worker chạm ⇒ `Ub` "ngăn xếp luồng tạo", hộp rơi vào `given` ⇒ "đã chuyển cho worker". Sau sửa: `gt-glir` xanh (spawn 50/50).

## FB-S15a — ĐÃ SỬA (khoảng trống ORACLE, không phải lỗ sản phẩm; phát hiện khi làm ADR-P2-13 S15, §13.5): thông dịch MIR (ngoài TCB) không đếm lần xoá V3-14a của `Option::unwrap`
- **Lỗi:** nhánh `$prelude::Option<T0>::unwrap` của `gt-mir/src/interp.rs` trả trường `Some` mà KHÔNG tăng `secret_wipes`, trong khi codegen (`option_op`) và GLIR xoá ô tạm `opt.tmp` khi `secret_used ∧ contains_secret(Option<T>)`. Hệ quả: (i) `glir_cover::glir_interpreter_agrees_with_the_mir_interpreter_on_boundary_inputs` đỏ trên `glir_option_unwrap_secret.gt` (`left: (9, 0)`, `right: (8, 0)`: GLIR 9, MIR 8); (ii) oracle `secret_wipe.rs` (exe ≡ thông dịch về số xoá) không bắt được một codegen BỎ xoá `unwrap` (exe = thông dịch cùng thiếu). `unwrap(Some(Secret))` TỚI ĐƯỢC từ chương trình qua cổng ⇒ không phải "không tới được" như §13.1 ban đầu viết. Exe đã xoá đúng (CHƯA KIỂM độc lập ngoài `.ll` theo hàm và số đếm tính tay); không đổi hành vi `gritc`.
- **ĐỎ (commit `test(FB-S15a DO)`):** `secret_wipe.rs::option_unwrap_of_a_secret_payload_wipes_its_temporary_on_every_backend_fb_s15a` — ba hồ sơ exe ĐÚNG kỳ vọng tính tay, thông dịch lệch: `some_unwrap (interp): xoá 3, kỳ vọng 4`; `loop3 (interp): xoá 9, kỳ vọng 12`; `tuple_payload (interp): xoá 4, kỳ vọng 5` (ca `none`, `plain_option_in_secret_module` xanh cả bốn backend). Kỳ vọng được Opus kiểm độc lập (2026-12-04): `none` = 1 (R3 `Return` của `none()`), `tuple_payload` = 5.
- **Sửa (commit `fix(FB-S15a)`, chỉ `gt-mir/src/interp.rs`):** trên đường `Some` của `unwrap`, `secret_wipes += 1` iff `secret_used ∧ TypeDb::contains_secret(Option<T>)` (kiểu `Option<T>` dựng từ `TypeDb` — adt `lang = Option` + `call_generics` — không vị từ tay). `is_some` và `unwrap(None)` (`Bug`) không đếm. Sau sửa: `secret_wipe` 8/8, `glir_cover` 26/26 với `==` nguyên, `glir_spawn` 7/7, `core_exit` 4/4; không kỳ vọng số xoá nào khác bị đổi.
- **Tắt bản sửa ⇒ ĐỎ:** bỏ dòng tăng ⇒ `glir_cover` (…boundary_inputs) ĐỎ `left: (9, 0) right: (8, 0)` và ca mới `secret_wipe` ĐỎ (đột biến tay, `docs/MUT_GLIR_S15_S16.jsonl`).

## FB-S17a — ĐÃ SỬA (khoảng trống ORACLE trong thông dịch MIR, NGOÀI TCB; không phải lỗ sản phẩm; phát hiện khi làm ADR-P2-13 §13.2 S17): `binop Eq/Ne` không đi qua `V::Ref` tới `V::Str`
- **Lỗi:** `gt-mir/src/interp.rs` `binop` rơi vào nhánh `(a, b) => a == b` (so cấu trúc `V`) cho `V::Ref(→ V::Str)` với `V::Str` ⇒ luôn khác. `&str` của thông dịch là `V::Str` (chương trình thật không tạo `V::Ref → V::Str`), còn các phép khác (`len`, `slice`, `str_op`) đi qua tham chiếu; bộ đầu vào biên của `glir_cover` truyền `&str` bằng `alloc_ref(V::Str)`. Trước S17 mọi hàm có `&str ==` không hạ được nên không bị so; sau S17 `45_match_exhaustive_forms.gt` `ƒ s(t: &str) { ⌥ t { "a" ↦ 1, _ ↦ 0 } }` hạ được và `glir_cover::…boundary_inputs` ĐỎ: `main::s [] [Fat([Some(97)], 1)]`, GLIR 1 (đúng), MIR 0.
- **ĐỎ (commit `test(FB-S17a DO)`):** `gt-mir/tests/interp_str_eq_ref.rs::a_str_reached_through_a_reference_compares_by_content` — `eq "a" ref=true: left Bool(false), right Bool(true)`.
- **Sửa (commit `fix(FB-S17a)`, chỉ `gt-mir/src/interp.rs`):** ở `Rvalue::BinaryOp` với `Eq/Ne`, mỗi toán hạng `V::Ref` trỏ tới `V::Str` được thay bằng `V::Str` đó (`through_str_ref`, như `str_op`). Không đổi `binop`, không đổi phép khác, không đổi giá trị trả của chương trình thật.
- **Tắt bản sửa ⇒ ĐỎ:** hoàn nguyên `through_str_ref` ⇒ test trên ĐỎ và `glir_cover` (…boundary_inputs) ĐỎ khi S17 đã bật.

## FB-V4-19 — ĐÃ SỬA (false-negative cảnh báo vàng M9, KHÔNG làm đỏ/xanh cổng; Gemini V4-19 a,b): points-to của `gt-secrets` không đi qua vật mang tham chiếu (tuple/struct/enum) và kết quả hàm
- **Lỗi (đo 2026-12-08):** `r ≔ &!x` bọc trong `(r, 1)`, struct, `Some(r)` hoặc trả về từ hàm nhận `&!x`, rồi `*r ← declassify(...)` ⇒ chỉ S201, thiếu S202 (ghi bí mật vào chỗ không-bí-mật qua tham chiếu). Gốc: vòng lặp điểm cố định `pts` trong `scan_body` chỉ lan truyền qua `Ref`/`Use`/`Cast`, bỏ `Aggregate` và đích của `Call`.
- **Sửa (`gt-secrets/src/lib.rs`):** nhánh `Aggregate` hợp `pts` của mọi toán hạng; `Call` hợp `pts` của các đối số vào `pts[dest]` (xấp xỉ quá mức: chỉ làm THÊM S202, không bao giờ bớt).
- **ĐỎ trước:** commit `test(V4-19)`: `tests/warn/S202_secret_via_{tuple,struct,option}_ref.gt`, `S202_secret_via_fn_returned_ref.gt` (trước sửa chỉ S201) + oracle `secret_taint_oracle` (taint qua vật mang).
- **Tác động đo được:** `examples/json` từ 14 lên 22 cảnh báo vàng (toàn S202 trong `main::report`/`main::main`) — vàng vẫn cho chạy; ĐÃ GHI là báo thừa có thể (xấp xỉ quá mức), không có chương trình xanh nào thành đỏ. Phần còn lại của `apps/`, `examples/`, `capstone` giữ nguyên phán quyết (rpn đã đỏ E0101 từ trước).
- **Đột biến (`docs/MUT_V4_19.jsonl`):** 6 đột biến (4 tự động + 2 tay); 1 SỐNG (`if true {break}` ở điểm cố định); nguồn từng dòng `tự động`/`tay`, lệnh test ghi nguyên văn trong sổ. Tắt bản sửa ⇒ ĐỎ (dòng `tay-*-01`).

## FB-V4-19d — ĐÃ SỬA (false-negative cảnh báo vàng M9, KHÔNG làm đỏ/xanh cổng; Gemini V4-19 d): taint không tới vật `■` tĩnh (Mutex/Atomic) giữa các lần dùng
- **Lỗi (đo 2026-12-14 trên HEAD `e4c4980`, `gritc check --json`):** `■ M: Mutex<u32, Lo>`; `M.with(set, s.declassify()); r ≔ M.with(rd, 0u32); log(r);` ⇒ chỉ `['S201']` (đối chứng không qua Mutex: `['S201','S202']`). Cùng hình với `■ A: Atomic<u32>`: `A.store(s.declassify(), …); A.load(…)` ⇒ chỉ S201; riêng `Atomic` CỤC BỘ (V4-19c) ĐÃ đúng `['S201','S202']` (báo cáo (c) SAI; thêm mẫu khoá). Gốc (`gt-secrets/src/lib.rs`, `scan_body`): mỗi lần dùng `■` là một BẢN SAO tạm riêng (`t ≔ Const::Item(M)`, `&t` vào `with`); taint của tạm lần ghi không tới tạm lần đọc.
- **Sửa:** ghi nhận (local ← `■` tĩnh) và nhiễm theo `■` (trong thân hàm): `■` nhiễm khi một tạm của nó nhiễm hoặc nó là đối số trực tiếp của lời gọi có đối số nhiễm; mọi tạm của `■` nhiễm ⇒ kết quả đọc lại (`with`, `load`) nhiễm. Chỉ THÊM S202 (vàng). GIỚI HẠN còn lại: taint vào `■` không xuyên hàm (ghi ở `g`, đọc ở `h` ⇒ vẫn không S202) — như giới hạn đã tuyên bố của M9.
- **ĐỎ trước:** commit `test(V4-19d)` `8567897`: `tests/warn/S202_secret_via_{mutex_with,static_atomic}.gt` (trước sửa chỉ S201) + `S202_secret_via_atomic.gt` (khoá hành vi (c), đã xanh).
- **Oracle:** `secret_taint_oracle::declassified_value_written_into_a_static_cell_taints_exactly_that_static_fb_v4_19d` (80 ca Mutex/Atomic, hai vật tĩnh A/B, mô hình độc lập: S202 ⇔ ghi và đọc cùng vật).
- **Đột biến (`docs/MUT_V4_19D.jsonl`):** 19 dòng: 17 tự động (`tools/mut.py`; 12 giết, 2 không biên dịch, 3 SỐNG — 454/458 `changed=false` và 495 nhánh `■` là đối số trực tiếp, đều nhãn tương đương theo hình MIR hiện có, CHƯA KIỂM chứng minh) + 2 tay. Nguồn từng dòng ghi `tự động`/`tay`.
- **Tắt bản sửa ⇒ ĐỎ:** hoàn nguyên `gt-secrets/src/lib.rs` về `8567897` ⇒ `cargo test -p gt-driver --test corpus_e2e` ĐỎ (exit 101; `S202_secret_via_mutex_with.gt`, `S202_secret_via_static_atomic.gt` chỉ S201). Không tác động `examples/json` (vẫn 22 cảnh báo).

## FB-V4-05 — ĐÃ SỬA (false-negative M6 + báo oan, KHÔNG soundness; Opus §17.2: FN+OAN, không có đường làm bộ nhớ đổi giữa đọc và move; Gemini V4-05): "move tại điểm đánh giá" (§3a) bị dời tới lúc gọi/dựng
- **Lỗi (đo 2026-12-08, `gritc check`/`run`):** `take(k, k.v + 1u64)` (`k: K` không Copy, `take(k: K, n: u64)`) XANH (N0601) và chạy in `169`: `k.v` đọc SAU khi `k` đã là đối số move; `sink((k, k.v + 1u64))` XANH. Ngược lại `tk3((k.v, (k, 1u64)))` ĐỎ E0401 OAN (§3a: `k.v` đọc trước khi `k` bị move). Gốc (`gt-mir/src/build/expr.rs`): `is_read_only` coi mọi `Path`/`Field` là chỉ-đọc, kể cả chỗ có kiểu không `Copy` (tức MOVE), nên `stabilize` không chụp toán hạng MOVE: nó bị dời tới `call`/aggregate, SAU các biểu thức đứng sau.
- **Sửa:** (1) `is_read_only` thành hàm CÓ KIỂU: chỗ (`Path/Field/Index/*r`) có kiểu không `Copy` khi dùng làm giá trị là move ⇒ KHÔNG chỉ-đọc; gốc của phép chiếu vẫn chỉ đọc nếu kiểu cả phép chiếu `Copy`. (2) `stabilize` chụp toán hạng `Operand::Move(chỗ)` vào tạm (`t = move k`) ngay tại điểm đánh giá khi còn biểu thức sau không phải literal. Kết quả: `take(k, k.v + 1u64)` và `(k, k.v + 1)` đỏ E0401; `(k.v, (k, 1u64))` xanh.
- **ĐỎ trước:** commit `test(V4-05)`: `tests/fail/E0401_move_arg_then_read_field_in_later_arg.gt`, `E0401_move_in_tuple_then_read_field.gt` (trước sửa XANH) + oracle `eval_order_oracle` (360 chương trình ngẫu nhiên: ba toán hạng `kI`/`kI.v + 1`/literal trong lời gọi 3 đối số, tuple phẳng, tuple lồng; mô hình độc lập duyệt trái→phải: vi phạm ⇔ E0401, còn lại XANH; ngưỡng phủ ≥ 30/lớp) ĐỎ ở ca #0; khoá V4-22: `E0401_method_by_value_self_then_field.gt` (đã đỏ đúng từ trước: giữ nghĩa §3a, không đổi mã).
- **Golden (đổi hình MIR, giải thích được bằng tạm move mới):** `tests/golden/mir/aggregates.mir` (`build`: `_3 = move _2` trước `[7;3]`/`[a,a]`), `tests/golden_glir/manifest.txt` 2 dòng (`204_bc_read_then_move_same_call`, `41_generic_recursion_finite`; số hàm hạ được/không hạ được KHÔNG đổi).
- **Bài học/giới hạn:** thêm mẫu `tests/pass` làm đổi manifest GLIR/`corpus_exe` nên KHÔNG thêm mẫu pass cho phần OAN; phần xanh của `(k.v,(k,1))` được khoá bằng oracle.
- **Đột biến (`docs/MUT_V4_05.jsonl`):** 24 đột biến (21 tự động + 3 tay); 9 SỐNG, đều làm is_read_only lỏng ở biểu thức phức (nợ: oracle so giá trị chạy); nguồn từng dòng `tự động`/`tay`, lệnh test ghi nguyên văn trong sổ. Tắt bản sửa ⇒ ĐỎ (dòng `tay-*-01`).

## FB-V4-10 — ĐÃ SỬA (false-negative gt-types, Opus §17.2 "đã thử khai thác: không"; Gemini V4-10; sót của FB-V3-21d): ràng buộc generic của ENUM bị bỏ qua khi dựng biến thể
- **Lỗi (đo 2026-12-08):** `⊔ E<T: Copy> { A(T), B }` + `E::A(Owned::new(&ar, 1u32))` ⇒ `gritc check` XANH (đúng: E0309); `v: E<Owned<u32>> ≔ E::B;` XANH; `ƒ mk<U>() → E<U> ! ∅ { E::B }` XANH. Đối chứng `W { v: owned }` với `▢ W<T: Copy>` ĐỎ E0309 (V3-21d chỉ thêm nghĩa vụ ở `struct_lit`). Gốc: `check/call.rs::def_value` nhánh `DefKind::Variant` tạo `fresh_args` nhưng không đẩy nghĩa vụ `bounds_of(adt.generics)`.
- **Sửa (`gt-types/src/check/call.rs`):** nhánh `Variant` đẩy `push_oblig` cho mọi ràng buộc của tham số kiểu enum (biến thể có trường lẫn không trường). Chú thích kiểu thuần (`x: E<Owned<u32>>` không có giá trị) KHÔNG thêm kiểm riêng: mọi giá trị kiểu `E<T>` đều xuất phát từ một chỗ dựng đã được kiểm (literal/biến thể), nên không có đường tạo giá trị vi phạm; chỉ chú thích đơn thuần không phải lỗ an toàn (quyết định theo §17.3 "tại dựng biến thể/struct literal").
- **ĐỎ trước:** commit `test(V4-10)`: `tests/fail/E0309_enum_variant_ctor_bound_unsatisfied.gt`, `E0309_enum_unit_variant_bound_unsatisfied.gt`, `E0309_enum_variant_in_generic_fn_unbounded.gt` (trước sửa XANH cả ba) + oracle `adt_bound_oracle` (240 chương trình: ADT có/không ràng buộc `Copy` × struct literal/biến thể có trường/biến thể không trường/hàm generic × đối số Copy/không; mô hình độc lập: E0309 ⇔ có ràng buộc và (đối số không Copy hoặc hàm generic không ràng buộc); ĐỎ ở ca #2).
- **Phủ:** `apps/`, `examples/` (trừ `rpn` đã đỏ E0101 từ trước), `capstone/solutions/*`: `gritc check` giữ nguyên phán quyết.
- **Đột biến (`docs/MUT_V4_10.jsonl`):** 6 đột biến (4 tự động + 2 tay), giết hết; nguồn từng dòng `tự động`/`tay`, lệnh test ghi nguyên văn trong sổ. Tắt bản sửa ⇒ ĐỎ (dòng `tay-*-01`).

## FB-V4-06 — ĐÃ SỬA (false-negative M6/M7/M8, kiểm độc lập Opus §17.1; mở rộng FB-V3-32): `cond_branch` gấp lá literal bool và `LoopKind::While` gấp `false`/`true` thành `Goto` ⇒ nhánh/thân chết biến mất khỏi M6/M7/M8
- **Lỗi (đo 2026-12-08, HEAD `a239b1f`, `gritc check --json`):** XANH cả: `⎇ ¬true { ⟳ { } }`, `⟳ false { }`, `⎇ false ∧ opq(true) { μr ≔ &!x; x ← 2u32; *r ← 3u32; }`, `⎇ true ∨ opq(false) { } ⇝ { <mượn sai> }`; đối chứng `⎇ false { ⟳ { } }` ĐỎ E0701 (FB-V3-32). Gốc: FB-V3-32 chỉ sửa `if_into`; `cond_branch` (lá `Lit(Bool)` ⇒ `Goto`, dùng cho `¬ ∧ ∨ ⇒` và điều kiện ghép của `⟳`) và nhánh `lit` của `LoopKind::While` (`Goto(body)`/`Goto(exit)`) vẫn gấp.
- **Sửa (`gt-mir/src/build/expr.rs`):** lá literal của `cond_branch` và `⟳ <literal>` phát `switchInt` trên hằng (như `if_into`); không còn `Goto` gấp literal ở nơi nào trong `gt-mir/src/build` (grep `LitKind::Bool`: còn `lit_const` chuyển giá trị và `if_into`/`short_circuit` đã dùng `switchInt`). `completeness`/`reachable_folded` vẫn gấp `switchInt` hằng cho E0307/`→ !`; `prune_unreachable` vẫn dùng tới-được cấu trúc. Hệ quả có chủ đích: `⟳ false { }` (thiếu `↓`) nay E0701 như `⟳ opq(false) { }`.
- **ĐỎ trước:** commit `de8e446` (5 mẫu: `E0701_dead_not_true_branch_loop`, `E0701_dead_while_false_loop`, `E0406_dead_not_true_branch_borrow`, `E0406_dead_false_and_branch_borrow`, `E0406_dead_true_or_else_borrow`; trước sửa `check` XANH cả năm) + oracle `dead_literal_oracle` (240 điều kiện bool ngẫu nhiên từ lá `true/false/opq(·)` qua `¬ ∧ ∨ ⇒`, ba dạng: nhánh then, nhánh else, `⟳ C { }`; mô hình độc lập: vòng vô hạn `⟳ { }` trong nhánh nào cũng là E0701 ⇒ mọi chương trình phải ĐỎ E0701; ngưỡng phủ ≥ 20 mỗi lớp). Trước sửa oracle ĐỎ ở ca #7 `(false ∨ ((false ⇒ opq(true)) ⇒ true))`.
- **Golden:** `tests/golden/borrowck/diagnostics.txt` +3 dòng (3 mẫu E0406 mới; không dòng cũ đổi).
- **Đột biến (`docs/MUT_V4_06.jsonl`):** 10 đột biến (7 tự động + 3 tay), giết hết; nguồn từng dòng `tự động`/`tay`, lệnh test ghi nguyên văn trong sổ. Tắt bản sửa ⇒ ĐỎ (dòng `tay-*-01`).

## FB-V4-04 — ĐÃ SỬA (D13/B6, SIGSEGV trong Grit an toàn; Gemini V4-04, kiểm độc lập Opus §17.1; hồi quy FB-V3-14c): lời gọi PHÂN KỲ xoá `Secret` TRƯỚC khi nạp `Callee::Value`
- **Lỗi:** `ƒ main() → u32 ! {div} { h ≔ Holder { t: (sink, Secret::new(42u64)) }; h.t.0(h) }` (`Holder.t: (ƒ(Holder) → ! ! {div}, Secret<u64>)`): `check` XANH; `gritc run` ở `dev`/`release`/`release-o2` ⇒ "chương trình bị hệ điều hành dừng" (SIGSEGV, `call null`); thông dịch MIR ⇒ ICE "đọc _1 chưa gán / đã chết" (đo 2026-12-07 trên HEAD `445d72d`). Gốc: V3-14c xoá chỗ nguồn của đối số MOVE trước `call`, nhưng con trỏ hàm `h.t.0` nằm CHÍNH trong chỗ đó và chỉ được đọc SAU vòng xoá (`Cg::call` `Callee::Value(o) => self.operand(..)` ở sau `divergent_wipes`; `interp.rs` cũng vậy).
- **ĐỎ trước (commit `test(V4-04)`):** `v3_codegen_llvm::divergent_call_loads_callee_before_wiping_secret_aggregate_v4_04` ⇒ `[llvm/dev] Some(2)`.
- **Sửa (commit `fix(V4-04)`; `gt-codegen-llvm/src/lower.rs` `Cg::call`, `gt-mir/src/interp.rs`):** nạp/đọc callee (Callee::Value) vào giá trị TRƯỚC vòng xoá (và trước đối số: §3a callee rồi đối số). `gt-glirgen` không bị: `Callee::Value` ⇒ `Unsupported("Call không phải hàm trực tiếp")`. Mẫu `tests/pass` KHÔNG thêm (main không hạ được GLIR ⇒ tăng lớp "không hạ được" của `corpus_exe`, ngưỡng chỉ-giảm); mẫu viết tại chỗ trong test (khuôn V3-14c).
- **Tắt bản sửa ⇒ ĐỎ (đo 2026-12-07):** (a) callee LLVM nạp sau vòng xoá ⇒ test ĐỎ `[llvm/dev] Some(2)`; (b) `interp.rs` nguyên bản ⇒ test ĐỎ `[interp] Some(2)` "đọc _1 chưa gán / đã chết".
- **Oracle mở rộng:** test trên kèm `ORACLE CẤU TRÚC` (callee của mọi lời gọi gián tiếp trong `main` phải được định nghĩa TRƯỚC `gritrt_secret_wipe` gần nhất, 3 hồ sơ) + `secret_wipe::divergent_call_through_fn_pointer_inside_moved_secret_aggregate_v4_04` (đếm xoá = 3, `ProgramExit(7)`).
- **Đột biến:** `docs/MUT_V4_04.jsonl`: 13 dòng = 10 `tự động` (`tools/mut.py`, `GRIT_MUT_LINES=lower.rs:2553,lower.rs:2565,interp.rs:345`; `GRIT_MUT_TEST="cargo test -p gt-driver --test v3_codegen_llvm --test secret_wipe -- --test-threads=2"`; `GRIT_RT_LIB` đặt tới `libgt_rt.a` của kho gốc) + 3 `tay`; 10 giết, 2 sống có lập luận (ICE phòng thủ không tới được; thứ tự callee/đối số tương đương quan sát được).
- **TCB:** mã B6 (xoá Secret) ĐỔI ở `Cg::call` và `Interp` (thông dịch ngoài TCB) — Giang xem diff khi duyệt TCB B6; trạng thái B6/READINESS/nhãn KHÔNG đổi.

## FB-V4-03 — ĐÃ SỬA (soundness M8, đệ quy vô hạn/SIGSEGV trong `! ∅`; Gemini V4-03, kiểm độc lập Opus §17.1): `const_cycles` bỏ `TerminatorKind::Drop`
- **Lỗi:** `▢ Bomb { x: u32 }  ⊐ Drop for Bomb { ƒ drop(&!self) ! ∅ { _u ≔ C; } }  □ C: u32 ≔ { b ≔ Bomb { x: 0u32 }; 0u32 };  ƒ main() → u32 ! ∅ { C }` ⇒ `check` XANH, exe SIGSEGV (exit 139, đo 2026-12-07), thông dịch MIR hết giới hạn (71). Gốc: `gt-term::const_cycles` (chu trình khởi tạo/đọc qua `□`/`■`) chỉ thu cạnh `Call`/`Const::Item|FnItem`; `Drop` gọi NGẦM `drop` người dùng nhưng không có cạnh (đồ thị gọi chính của M8 thì CÓ — đối chứng `drop_rec.gt` đỏ E0703).
- **ĐỎ trước (commit `test(V4-03)`):** `tests/fail/E0703_const_cycle_through_drop.gt` (mẫu gốc), `E0703_static_cycle_through_nested_drop.gt` (glue lồng, `■`), `E0703_const_cycle_through_generic_drop.gt` (Drop của kiểu THAM SỐ trong hàm đa hình) — `corpus_e2e`: "3 mẫu sai kỳ vọng … nhận phán quyết green".
- **Sửa (commit `fix(V4-03)`; `gt-term/src/lib.rs` `const_cycles`):** mỗi `Drop` trong thân (và thân `⊳`/`⊲`) thêm cạnh tới các `drop` của `drop_glue(place_ty)`; kiểu còn tham số/suy luận, glue lỗi, hoặc không biết kiểu ⇒ cạnh tới MỌI `drop` người dùng (fail-closed). Không mã/cú pháp mới (E0703).
- **Tắt bản sửa ⇒ ĐỎ (đo 2026-12-07):** hoàn nguyên `gt-term/src/lib.rs` ⇒ `const_cycle_oracle` ĐỎ ("ca 62: []" xanh sai) và corpus_e2e ĐỎ 3 mẫu.
- **Oracle mở rộng:** `gt-driver/tests/const_cycle_oracle.rs`: thêm nút `D` (`drop` của `Bomb`, đọc/gọi ngẫu nhiên các mục) và cạnh `thân → D` khi thân tạo `Bomb` cục bộ; 120 → 300 ca; thêm điều kiện phủ `via_drop ≥ 10` (ca đỏ mà chu trình CHỈ có nhờ cạnh Drop); các ngưỡng cũ không đổi.
- **Đo chương trình đang xanh:** `apps/*`, `examples/*`, `capstone/solutions/*` (gom `lib/std/src` + `src`, `gritc check`): 0 chương trình mới đỏ (rpn đỏ E0101 chỉ do cách gom trùng tên mô-đun; `rig check` bản debug xanh); corpus_e2e xanh (536 `tests/pass` không đỏ mới).
- **Đột biến:** `docs/MUT_V4_03.jsonl`: 10 = 7 `tự động` (`tools/mut.py`, `GRIT_MUT_LINES=lib.rs:261,lib.rs:263,lib.rs:276`, `GRIT_MUT_TEST="cargo test -p gt-driver --test const_cycle_oracle --test corpus_e2e -- --test-threads=2"`) + 3 `tay`; 4 giết, 6 sống đều CÓ lập luận tương đương (bộ lọc `has_param/has_infer` thừa vì `drop_glue` trả `Err`; `contract_targets` chỉ đổi nhãn thông báo vì đồ thị gọi chính đã bắt).

## FB-V4-02 — ĐÃ SỬA (soundness D5, UAF heap/SIGSEGV trong Grit an toàn; Gemini V4-02, kiểm độc lập Opus §17.1): chỗ nằm sau `&` chia sẻ vẫn "thay đổi được"
- **Lỗi:** `place_mutable` (nhánh `Deref` và nhánh Field/Index auto-deref) và receiver `&!self` (`check/call.rs`) chỉ xét lớp con trỏ NGOÀI CÙNG (`&!` ⇒ ghi được), không xét việc chính con trỏ đó nằm sau một `&` chia sẻ. Hệ quả: `&!(**s1)` với `s1: &&!Option<Owned<_>>` đúc hai `&!` chồng lấn ⇒ `check` XANH, exe SIGSEGV 139 (đo 2026-12-07); `*w.p ← 88u64` và `&!(*w.p)` với `w: &Wrap { p: &!u64 }` cũng xanh (ghi qua `&`); `w.p.set(..)` (`&!self`) và `s.q.n ← ..` cùng gốc. Thông dịch MIR ICE (exit 2).
- **ĐỎ trước (commit `test(V4-02)` 8e9546c):** 5 mẫu `tests/fail/E0308_{unique_borrow_through_shared_ref_to_unique,unique_borrow_through_shared_struct_unique_field,assign_through_shared_struct_unique_field,method_mut_self_through_shared_struct_unique_field,field_assign_through_shared_struct_unique_struct_field}.gt` — `corpus_e2e`: "5 mẫu sai kỳ vọng … nhận phán quyết green"; `unique_path_oracle` ĐỎ ca 1.
- **Sửa (commit `fix(V4-02)`; `gt-types/src/check/mod.rs`, `call.rs`):** hàm mới `unique_path(e)` = đường từ gốc tới chỗ KHÔNG có lớp deref nào qua `&` chia sẻ (duyệt Field/Index/Deref; con trỏ thô là điểm cắt; biểu thức không phải chỗ sở hữu giá trị ⇒ duy nhất). `place_mutable` (Deref: `m && unique_path(operand)`; Field/Index autoderef: `ref_chain_mut && unique_path(base)`) và receiver `&!self` qua tham chiếu (`call.rs`) dùng nó. Mã lỗi E0308 có sẵn, không cú pháp/mã mới, spec D5 không đổi ("duy nhất").
- **Tắt bản sửa ⇒ ĐỎ (đo 2026-12-07):** hoàn nguyên `crates/gt-types/src` ⇒ `corpus_e2e` ĐỎ 5 mẫu, `unique_path_oracle` ĐỎ ("ca 1: []").
- **Oracle mở rộng:** `gt-driver/tests/unique_path_oracle.rs` (mới): 240 ca, chuỗi lớp ngẫu nhiên {`&`, `&!`, struct-bọc} dài 1–5 (lớp ngoài cùng luôn là tham chiếu), 3 thao tác (ghi, `&!`, `&!self`); mô hình độc lập: ghi được ⇔ MỌI lớp tham chiếu là `&!` ⇔ xanh, ngược lại ĐỎ chỉ E0308; đòi phủ ≥60 đỏ, ≥40 xanh, ≥15 đỏ mỗi thao tác.
- **Đối chứng không OAN:** `tests/pass/unique_path_through_unique_refs.gt` (đường `&!` suốt dọc: `*w.p ←`, `&!(*w.p)`, `w.c.set`, `**r ←`, `&!(*pick(&!x))`) xanh.
- **Đo chương trình đang xanh:** `corpus_e2e` (toàn bộ `tests/pass`) xanh; `apps/{csv2json,difflite,todo}`, `examples/*`, `capstone/solutions/*` (gom `lib/std/src` + `src`, `gritc check`): 0 chương trình mới đỏ (examples/rpn đỏ E0101 do cách gom trùng tên mô-đun như L17-A2, không phải lỗi sản phẩm; `rig check` báo lock ≠ `std` hiện tại cho capstone — việc V4-37 đã biết, không liên quan).
- **Đột biến:** `docs/MUT_V4_02.jsonl`: 11 = 8 `tự động` (`tools/mut.py`, `GRIT_MUT_LINES=mod.rs:1161,1171,1187,1188,1196,1197,1199,call.rs:612`, `GRIT_MUT_TEST="cargo test -p gt-driver --test unique_path_oracle --test corpus_e2e -- --test-threads=2"`) + 3 `tay`; 9 giết, 2 sống CÓ lập luận (nhánh `Ty::Err` của Field không tới được; nhánh deref con trỏ thô chỉ trong `⚠`/lib) — CHƯA KIỂM bằng mẫu người dùng. Lần chạy đầu 1161 bị `invalid` (TRACK_CHANGED do tôi thêm tệp trong lúc chạy) rồi chạy lại.

## FB-V4-01 — ĐÃ SỬA (soundness ADR-023 §4 `regions_compatible`; UAF stack (a) và thoát Arena (b); Gemini V4-01, kiểm độc lập Opus §17.1): chữ ký region của impl hứa ít hơn trait
- **Lỗi (a):** `⊏ Leak { ƒ get<'a>(self, x: &'a i32) → &'a i32 ! ∅; }` + `⊐ <'s> Leak for Hold<'s> { … → &'s i32 { self.p } }` — `'s` (region của `Self`) không có trong tập đầu vào độc lập nên `rel(&ii, 's)` = `Some([])` ⊆ mọi thứ ⇒ chấp nhận; `exploit<T: Leak>(h, &x)` trả ô stack đã chết: `check` XANH, LLVM in `42`, thông dịch ICE (exit 2).
- **Lỗi (b):** vị trí kết quả BẤT BIẾN (`&!'a &'b str`, `Cell<&'b str>`) bị impl nới `'static` (`rel(_, 'static)` = `None` ⇒ `(_, None) => true`) ⇒ `put<T: Store>` ghi `&str` của `Text` trên `Arena` cục bộ vào `Global.r: &'static str`: `check` XANH, LLVM/thông dịch chạy xong (`value 26`/`100`); đối chứng ghi thẳng `g.r ← tx.as_str()` đỏ E0404/E0405.
- **ĐỎ trước (commit `test(V4-01)`):** `tests/fail/E0311_{impl_result_region_of_self_by_value,impl_invariant_result_widened_to_static,impl_invariant_adt_result_widened}.gt` — `corpus_e2e`: "3 mẫu sai kỳ vọng … green"; `region_sig_oracle` ĐỎ ca 0. (Thêm ở commit sửa, vì đã sống sau đột biến: `E0311_impl_narrows_invariant_result_regions.gt`.)
- **Sửa (commit `fix(V4-01)`; `gt-types/{region,collect,validate}.rs`; theo ADR §17.3 R1 + R2, KHÔNG mã/cú pháp mới — E0311 có sẵn):** `RegionSig` thêm `output_inv` (phương sai từng vị trí kết quả, `region::slot_invariance` song song `slots`: bất biến dưới `&!`/`*μ` và trong mọi tham số/vùng ADT trừ lang `Option`/`Result`; fail-closed — lệch độ dài ⇒ mọi vị trí bất biến). `regions_compatible`: (R1) region kết quả của impl thuộc `Self` (`'s`) chỉ hợp lệ khi vị trí hiệp biến VÀ region của trait gắn với một khoản mượn BAO NGOÀI `Self` (`&self`/`&!self`/`x: &Self`); (R2) ở vị trí bất biến impl không được nới `'static` hay đổi tập đầu vào (phải TRÙNG trait); vị trí hiệp biến giữ luật cũ.
- **Tắt bản sửa ⇒ ĐỎ (đo 2026-12-07):** hoàn nguyên `crates/gt-types/src` ⇒ `corpus_e2e` ĐỎ 3 mẫu và `region_sig_oracle` ĐỎ ("ca 0: []").
- **Oracle mở rộng:** `gt-driver/tests/region_sig_oracle.rs` (mới): 200 ca cặp trait/impl (họ F1 `self` theo giá trị + hai đầu vào, họ F2 `&self`; hình `&'r str`/`Option<&'r str>`/`Cell<&'r str>`; r' ∈ {a, b, 'static, 's, mượn-self}); mô hình ngữ nghĩa ĐỘC LẬP (an toàn ⇔ r'=r, hoặc r'=`'static` ∧ hiệp biến, hoặc r'=`'s` ∧ F2 ∧ r=mượn-self ∧ hiệp biến); thân `core::exit` + `{div}` để chỉ kiểm chữ ký. Đòi phủ ≥40 đỏ, ≥40 xanh, ≥10 rò-Self, ≥5 nới-bất-biến.
- **Đối chứng không OAN:** `tests/pass/trait_impl_region_ok.gt` (R1 hợp lệ `&self`→`&'s`; `Option<&'static str>`/`&'static str` thay phần tử elided; `Cell<&'b str>` trùng trait) và `trait_impl_region_covariant_ok.gt` (thu hẹp tập đầu vào, nới `'static` trong tuple có ADT mang vùng, `'s` khi `x: &'a Self` dùng chung `'a` với đầu vào khác) xanh.
- **Đo chương trình đang xanh:** `corpus_e2e` (toàn bộ `tests/pass`) xanh; `apps/{csv2json,difflite,todo}`, `examples/*`, `capstone/solutions/*` (gom `lib/std/src` + `src`, `gritc check`): 0 chương trình mới đỏ (examples/rpn đỏ E0101 do cách gom, như L17-A2); `lib/std` biên dịch xanh. Over-reject đã biết (bảo thủ, có chủ ý theo R2): impl dùng bí danh `type` cho kiểu kết quả của trait coi là bất biến ⇒ nới `'static` ở đó bị E0311 — CHƯA KIỂM có chương trình thật nào chạm.
- **Đột biến:** `docs/MUT_V4_01.jsonl`: 32 = 30 `tự động` (`tools/mut.py`, `GRIT_MUT_LINES=validate.rs:238,244,254,260,263,267,269,271,274,277,279,280,282,region.rs:99,102,114,120,134`, `GRIT_MUT_TEST="cargo test -p gt-driver --test region_sig_oracle --test corpus_e2e -- --test-threads=2"`) + 2 `tay`; 26 giết (5 sau khi thêm mẫu cho lần chạy đầu sống), 6 sống CÓ lập luận (`<`/`<=` tương đương; nhánh `unwrap_or` không tới được và `||`/`&&` chỉ khác ở bí danh `type`; `all`/`any` bị V3-05(b) chặn trước; nhánh `RawPtr` chỉ trong `⚠`).

## FB-V4-11 — ĐÃ SỬA (kết quả sai im lặng trong `std`; Gemini V4-11, Opus §17.2/§19.1): `parse_f64` cắt số mũ ở 65 536
- **Lỗi (đo 2026-12-07/08, `gritc run` thư mục `std.gt`+`std_ord.gt`+`std_ord_int.gt`+`main.gt`):** `"1" + "0"*65536 + "e-655360"` (đúng 0.0) ⇒ bit `4607182418800017408` (1.0); `"0." + "0"*65535 + "1e655360"` (đúng +inf) ⇒ 1.0; `"1" + "0"*66000 + "e-655360"` ⇒ `+inf`. Gốc (`lib/std/src/std.gt` `dec_read`): `⎇ e < 65536i64 { e ← e*10 + d }` dừng cộng chữ số khi e ≥ 65 536 nên số mũ ≥ 6 chữ số bị cắt cụt (655360 → 65536), sai khi mantissa đủ dài để dp cùng cỡ.
- **Sửa (quyết định §19.1: ĐÚNG TOÁN):** bão hoà khi `e > n + 1000` (n = `s.len()`); chứng minh ngay chỗ sửa: |dp| ≤ n ⇒ với mọi số mũ thật E > n+1000, `dp ± E` và `dp ± e_bão_hoà` cùng > 310 (⇒ inf) hoặc cùng < −330 (⇒ 0); nd = 0 ⇒ 0. Tài liệu std (`parse_f64`, `parse_f64_bits`, mục `F64Dec`) đổi thành "trùng bit `str::parse` trên mọi chuỗi mà Rust đúng toán; khác duy nhất: Rust cắt số mũ ở 65 536"; `docs/STD_REFERENCE.md` sinh lại.
- **Lệch CÓ CHỦ Ý so với Rust:** vùng mantissa ≥ 65 536 chữ số ∧ số mũ ≥ 65 536 (dec2flt của Rust cắt ở 0x10000 và cũng sai). Oracle 100k so `str::parse` giữ nguyên nhưng NAY khẳng định bộ sinh KHÔNG sinh chuỗi trong vùng đó; vùng đó có oracle riêng đúng toán độc lập.
- **ĐỎ trước:** `ae8e162` `std_f64_parse::parse_f64_long_mantissa_with_large_exponent_is_exact_fb_v4_11` (12 ca lệch). Mở rộng ở commit sửa: sát ngưỡng (số mũ = n+999/n+1000/n+1001, cả hai dấu), `"0"*z + "e±"` + 20 chữ số.
- **Tắt sửa ⇒ ĐỎ (đo 2026-12-08):** hoàn nguyên `lib/std/src/std.gt` về HEAD ⇒ `cargo test -p gt-driver --test std_f64_parse` ĐỎ (3 pass, 1 FAILED `…fb_v4_11`).
- **Đột biến (`docs/MUT_V4_11.jsonl`):** 8 = 4 `tự động` (`tools/mut.py` trên các dòng 982–988 0-based của `dec_read`: luật chỉ sinh được 4 đột biến vì dòng ngưỡng không có toán tử khớp luật) + 4 `tay` (ngưỡng → n, n−1000, `<=`→`<`, hằng cũ 65536). 7 giết, 1 TƯƠNG ĐƯƠNG có lập luận (lệch ngưỡng 1 đơn vị). Chủ yếu auto/tay = 4/4 (đúng một nửa). GRIT_MUT_TEST: `bash /tmp/mut_test_v411.sh` (nguyên văn trong sổ).


## FB-V4-24 — ĐÃ SỬA (kết quả sai im lặng trong `std`; Gemini V4-24, Opus §19.2): `HashMap::place` công khai không idempotent, chỉ đặt lại gây mất khoá
- **Lỗi (đo 2026-12-08):** `place(idx0)` luôn ghi `idx0+1` vào ô trống đầu tiên của chuỗi dò, kể cả khi `ents[idx0]` đã có ô. Gọi lại từ mã người dùng (`◈`, FREEZE) làm một chỉ số xuất hiện nhiều lần trong `slots`, bảng đầy tới mức `insert` không còn ô trống ⇒ khoá chèn sau không tìm lại được (`get` trả `None` dù đã `insert`; chương trình mẫu: 7 lần `place(0)` rồi `insert(2,20)` ⇒ `get(&2)` = `None`). `cap == 0` ⇒ chia cho 0 (abort).
- **Sửa (§19.2, GIỮ bề mặt std):** `place` toàn phần và IDEMPOTENT: `cap == 0` ⇒ không làm gì; dừng ngay khi gặp ô `== idx0 + 1`. Bất biến ghi ở chú thích `place` (mỗi chỉ số `ents` ≤ 1 lần trong `slots` ⇒ số ô dùng ≤ `ents.len()` ≤ cap/2 ⇒ luôn còn ô trống). Không đổi chữ ký.
- **ĐỎ trước:** `f0d38e3` (`hashmap_collide`: `hashmap_public_place_and_rebuild_are_total_fb_v4_24` — bộ sinh ngẫu nhiên có chuỗi tới 90 lần `place`; `seven_place_calls_then_insert_keeps_the_key_fb_v4_24` kỳ vọng `2102`).
- **Sửa xanh (đo 2026-12-08):** cả hai test `fb_v4_24` xanh (`2 passed`, 922 s do oracle ngẫu nhiên chậm), `public_f64…` xanh.
- **Tắt sửa ⇒ ĐỎ:** trạng thái `f0d38e3` (trước sửa) chạy ĐỎ khi ghi test (xem commit ĐỎ).
- **Đột biến (`docs/MUT_V4_24.jsonl`):** 10 = 8 `tự động` (`tools/mut.py`, dòng `place` + `ci_rest_eq`) + 2 `tay` (`f64_put_exp`); 10/10 GIẾT (3 đột biến `ci_rest_eq` ban đầu SỐNG ⇒ bổ sung ca hợp lệ vào test rồi giết). Lệnh test (nguyên văn trong sổ): `bash /tmp/mut_test_v424.sh` (`seven_place` + `public_f64`; oracle chậm loại khỏi vòng đột biến).
- **Gộp V4-30 (không FB riêng):** `f64_put_exp` với `i64::MIN` (độ lớn `(−(ex+1))+1`, như `fmt_i64`) và `ci_rest_eq` với `p > len` ⇒ `false`.

## FB-V4-44 — ĐÃ SỬA (oracle mù; Gemini V4-44, Opus §17.3): chuẩn hoá bậc 0 đồng nhất hai hàm đổi chỗ tham số
- **Lỗi (đo 2026-12-08, `normalized_functions` ở `crates/gt-glirllvm/tests/support/mod.rs`):** `define i64 @f(i64 %a, i64 %b) { %r = sub %a, %b }` và `… { %r = sub %b, %a }` cho CÙNG văn bản `%v1 = sub i64 %v2, %v3`. Gốc: `rename` bỏ cả danh sách tham số khỏi dòng `define` rồi đánh số theo thứ tự XUẤT HIỆN trong thân ⇒ thứ tự tham số mất; bất kỳ lỗi hạ nào đổi chỗ hai tham số (cùng kiểu) bị oracle "IR trùng" che.
- **Sửa:** `rename` đăng ký tham số theo VỊ TRÍ (`%v0`, `%v1`, …; tham số không dùng vẫn chiếm vị trí; tên trích dẫn `%"x y"` được tách đúng) và giữ danh sách `(%v0, %v1)` trong dòng `define` để lượt `rename` thứ hai (sau khi bỏ `alloca` chết) không mất.
- **ĐỎ trước:** `test(V4-44)` `level0_normalization_distinguishes_swapped_parameters_fb_v4_44` (ca âm đổi chỗ phải KHÁC; đổi tên cùng vị trí phải TRÙNG; tham số không dùng). Mở rộng ở commit sau: tên trích dẫn.
- **Tắt sửa ⇒ ĐỎ:** commit `test(V4-44)` chạy trên mã cũ ⇒ FAILED (`left == right`, `%v1 = sub i64 %v2, %v3` hai phía).
- **Không còn trượt:** toàn bộ `gt-glirllvm` xanh sau sửa (corpus_exe 371 s, corpus_exe_opt 569 s, golden_glir, irnorm 11 …): số đo "IR trùng" không đổi hướng xấu.
- **Đột biến (`docs/MUT_V4_44.jsonl`):** 27 tự động trên các dòng mới của `support/mod.rs`: 22 giết, 5 TƯƠNG ĐƯƠNG quan sát (tách tên trích dẫn/biên chuỗi). Chỉ `tự động` (0 tay). `GRIT_MUT_TEST`: `bash /tmp/mut_test_v444.sh` (nguyên văn trong sổ).

## FB-V4-21 — ĐÃ SỬA (công cụ làm hỏng mã người dùng; Gemini V4-21, Opus §17.3): `gritc fmt` bỏ ngoặc quanh mẫu hoặc ở vế trái `≔`
- **Lỗi (đo 2026-12-08, edition 2):** `(true | false) ≔ true;` — `check` xanh; `gritc fmt --edition=2` thoát 0 và ghi `true | false ≔ true;`, bản này đỏ E0101 ("mong đợi `;` hoặc `}`, gặp token PIPE"). Gốc: `gt-fmt::printer` (nhánh `LetPat`) chỉ bọc ngoặc mẫu khi nó không mở đầu bằng `(` hoặc chữ cái — `true`/`false` mở đầu như định danh, và AST không có nút ngoặc.
- **Sửa (§17.3):** (1) mẫu `Or` ở vế trái `≔` luôn in trong ngoặc; (2) BẤT BIẾN vòng khứ-hồi ngay trong `gritc fmt`: `check(fmt(x))` phải có cùng tập mã chẩn đoán với `check(x)`; vi phạm ⇒ KHÔNG ghi tệp, thoát 1, in lý do (kể cả `--check`).
- **Phần `-(1?)` (PHÂN VÂN ở triage):** KHÔNG đổi. Đo: `Option::Some(-(a?))` (edition 2, hợp lệ) ⇒ `fmt` in `-a?`, `check` giữ nguyên tập mã (`N0601`) ⇒ bất biến giữ; bản `-(1?)` gốc đỏ E0321 (không phải mẫu hợp lệ).
- **ĐỎ trước:** `test(V4-21)` `fmt_roundtrip`: `or_pattern_on_the_left_of_let_keeps_its_parentheses_fb_v4_21` (E0101 ≠ []) + `fmt_preserves_check_on_every_pass_sample_fb_v4_21` (bất biến trên 539 mẫu `tests/pass` + 15 `tests/ed2/pass`; XANH trước sửa — không còn lỗi fmt nào khác trong kho mẫu).
- **Tắt sửa ⇒ ĐỎ:** commit `test(V4-21)` trên mã cũ ⇒ FAILED (`left: Some(["E0101"]) right: Some([])`).
- **Đột biến (`docs/MUT_V4_21.jsonl`):** xem sổ: tự động trên `printer.rs`/`cli.rs`; 2 SỐNG ở `printer.rs:589` là mã CŨ (ngoặc dư `((a, b))` không đổi AST/check); mutant tay "bỏ ghi chặn trong `cmd_fmt`" xem kết quả trong sổ.

## FB-V4-38b — ĐÃ SỬA (hỏng bộ nhớ IM LẶNG từ Grit an toàn; Gemini V4-38, Opus §23): stack clash — khung lớn nhảy qua trang canh của luồng 256 MiB
- **Lỗi (đo 2026-12-08, Linux 6.18.44, glibc 2.39, `gritc` debug, mã `dd8a3f4`):** `gritc` đặt mọi `alloca` ở khối đầu ⇒ prologue hạ `rsp` MỘT lần cho cả khung và KHÔNG có stack probe; trên ELF x86-64 khung > 4 KiB có thể nhảy QUA trang canh 4 KiB của luồng `grit-main`/worker (`std::thread`, 256 MiB, `pthread_create` guard mặc định 1 trang) vào ánh xạ kề mà không chạm trang canh. PoC (chương trình Grit an toàn, không `unsafe`/cú pháp lạ): Vec nạn nhân 64 MiB đầy `7u8`; `deep(d)` đệ quy `↓d`, mỗi tầng có `[0u8; 1048576]` trong nhánh KHÔNG đi; lá có `[0u8; 65536]` trong nhánh không đi và gọi `count(&v)` TRƯỚC nhánh; `d` = độ dài đối số dòng lệnh. **Tái hiện hỏng im lặng: exit 0 và số byte nạn nhân ≠ 7 > 0**, ở dev: `ulimit -s 8192` d=256 → 171, d=283 → 1302; `ulimit -s unlimited` d=265 → 546, d=286 → 1428; release-o2: `8192` d=284 → 496, d=285 → 512; `unlimited` d=277 → 384 (7/244 lượt quét d ∈ 240..300 × 2 × 2; test `stack_clash_poc_never_corrupts_silently_v4_38b` trước sửa bắt 8/244, d khác nhau do bố cục thay đổi giữa các lần chạy). Phần còn lại của lượt quét: chạy sạch (đếm 0) ở d ≤ 254, SIGSEGV (exit 139) ở d lớn.
- **Đính chính tiền đề (§23.0):** mã Grit chạy trên luồng 256 MiB của gt-rt, KHÔNG phải luồng chính 8 MiB: `ulimit -s` không điều khiển stack mã Grit (đo: local 1 MiB exit 0 và local 300 MiB exit 2 "bị hệ điều hành dừng" GIỐNG HỆT ở `8192` và `unlimited`); số đo cũ "2 GiB ⇒ exit 2" không chứng minh an toàn (2 GiB rơi vào vùng chưa ánh xạ).
- **Bố cục đo (`/proc/<pid>/maps`, chương trình có 1 worker + Vec 64 MiB, `ulimit -s 8192`):** stack `grit-main` 256 MiB `rw-p`, ngay dưới nó đúng MỘT trang `---p` 4 KiB, rồi (ở ca đó) khoảng TRỐNG 24 MiB, rồi vùng dự trữ `---p` + heap arena `rw-p` của glibc (chứa Vec 64 MiB), rồi stack worker 256 MiB có trang canh riêng 4 KiB; `unlimited` cho cùng thứ tự tương đối (địa chỉ khác). Bố cục của chính PoC (không worker) CHƯA chụp.
- **Sửa (§23.2, `744a175`):** `compile` thêm `"probe-stack"="inline-asm"` cho MỌI hàm có thân (một vòng, trước `guard`); Guard G10 (trước VÀ sau tối ưu) đòi đúng giá trị, cấm `no-stack-arg-probe`/`stack-probe-size`; G7 cho phép đúng cặp đó. Hợp đồng G10 ghi TRƯỚC mã (`9af8203`, `docs/TCB_INTRINSICS.md` mục G). Sau sửa: tràn stack VẪN là "bị hệ điều hành dừng" (exit 2 của `gritc run`) nhưng sập ở trang canh TRƯỚC khi chạm ánh xạ khác; M8 không có cận stack nên không bảo đảm chương trình không tràn.
- **ĐỎ trước:** `73734ce` `test(V4-38b)`: Guard IR dựng tay `*_v4_38b` (5 ĐỎ + 1 bảo vệ), `every_defined_function_carries_probe_stack_v4_38b`, `machine_code_has_a_probe_loop_in_the_one_mib_frame_v4_38b`, `stack_clash_poc_never_corrupts_silently_v4_38b` (3 ĐỎ; test 300 MiB là bảo vệ, XANH trước sửa).
- **Sửa xanh (đo 2026-12-08):** `v4_38b_stack_probe` 4/4; PoC quét d ∈ 240..300 × `ulimit -s` {8192, unlimited} × {dev, release-o2}: **0/244 hỏng im lặng** (60 chạy sạch, 184 bị HĐH dừng exit 139); mã máy hàm khung 1 MiB: `sub rsp, 0x1000; mov qword ptr [rsp], 0x0; cmp rsp, r11; jne` (thuộc tính KHÔNG bị LLVM-C bỏ qua).
- **Tắt từng phần ⇒ ĐỎ (đo trong bản sao `mut.py`):** bỏ vòng thêm thuộc tính ⇒ 4 test driver ĐỎ (Guard từ chối mọi build, E1101); bỏ luật ĐÒI của G10 ⇒ `function_without_probe_stack_…` + `lookalike_…` ĐỎ; bỏ phần sau tối ưu ⇒ cùng hai test ĐỎ; nới G7 (mọi giá trị) ⇒ `probe_stack_with_any_other_value_…` ĐỎ.
- **Oracle không đổi sinh mã:** IR (`GRITC_DUMP_IR`) 180 mẫu `tests/pass|warn` có `main` × {dev, release, release-o2} + 14 dự án (`examples/*` 7, `capstone/solutions/*` 4, `apps/*` 3; dev, bản sao ngoài kho) = 554 tệp TRÙNG byte sau chuẩn hoá (bỏ ` #N` probe trên `define`, bỏ dòng `attributes #k` chỉ chứa probe, đánh số lại nhóm còn lại vì LLVM đánh số theo lần dùng đầu); mọi `define` mang probe (số define = số define có probe, từng tệp). Mẫu `e0318_vec_of_slice_refs` không có `main` cấp tệp (ICE sẵn có, ngoài mục này).
- **Đột biến (`docs/MUT_V4_38B.jsonl`):** 42 = 33 `tự động` (`tools/mut.py` trên `fn_attr_violations` + vòng ở `compile`) + 9 `tay`; 41 giết, 1 SỐNG có lập luận (bỏ probe ở hàm lỗi chèn sau tối ưu: chỉ thêm một thông điệp vào danh sách vi phạm đã không rỗng). Một đột biến tay ("khớp khoá theo tiền tố") SỐNG ở lô đầu ⇒ thêm `lookalike_probe_stack_key_is_rejected_v4_38b` ⇒ giết. `GRIT_MUT_TEST`: `bash /tmp/mut_test_v438b.sh` (nguyên văn trong sổ).
- **CHƯA KIỂM:** Windows/COFF (`__chkstk`; §23.3(a)4 đo ở máy Giang trước khi đẩy `main`); bố cục `maps` của chính PoC; hồ sơ `release` của PoC; đích khác x86-64 ELF/COFF.

## FB-V4-07 — ĐÃ SỬA (TCB phòng thủ, KHÔNG tới được từ nguồn Grit; Gemini V4-07, Opus §28.1/§28.3 GL1): verifier GLIR nhận `call @gritrt_spawn(null|%p|@g|$s, …)` — chỉ kiểm chiều thuận
- **Lỗi (đo 2026-12-15, GLIR dựng tay):** `call void @gritrt_spawn(null, %b)` (và `%p = load ptr $s`, `@g`, `$s` làm đối số 0) qua `verify` rỗng lỗi (chữ ký `(ptr, ptr)` khớp), trong khi thông dịch trả `Ub` ("đối số 0 phải là hằng `fn`") và bộ hạ hạ như mọi con trỏ ⇒ luồng mới có thể nhảy vào địa chỉ tuỳ ý. Nhãn: TCB phòng thủ, không tới được từ nguồn (đọc mã + đo D0); nguồn Gemini V4; kiểm Opus ADR §28. Không tới được từ nguồn: `gt-glirgen/src/body.rs:1794-1799` luôn phát `fn @gt.tramp.<n>`; D0 (xem dưới) 0 lệch.
- **Sửa (GL1):** `crates/gt-glir/src/verify.rs`: MỌI `Inst::Call` có `callee == "gritrt_spawn"` phải có `args[0]` là `Opd::Func`, ngược lại **G0113** (bất kể `@gritrt_spawn` có là `declare` runtime). Hai chiều: chiều thuận (G0113/G0114 cũ) giữ.
- **ĐỎ trước:** `07da352` `test(V4-07)` (`crates/gt-glir/tests/verify_v4.rs`: 4 đối số 0 sai + đảo đối số (2 lần G0113) + `fn @gritrt_spawn` có thân; ca dương `spawn_box`-dạng). Sửa `74be86a`. Test hiện có `spawn_whose_first_argument_is_not_a_function_constant_is_ub` (`tests/spawn.rs`) ghim đúng khe hở (module qua verifier rồi thông dịch `Ub`) ⇒ nay BỎ qua verifier + khẳng định thêm verifier trả G0113; thông dịch vẫn `Ub` (phòng thủ chiều sâu). Đây là thay đổi test hiện có, nêu rõ để Opus xem.
- **Tắt sửa ⇒ ĐỎ:** đột biến tay `tay-v4-d2-01` (`&& !matches!(args.first(), Func)` ⇒ `&& false`) ⇒ `verify_v4` ĐỎ; `mut.py` dòng 649-650: 2 giết (`==→!=`, bỏ phủ định), 2 không biên dịch (`&&→||`, không tính).
- **Oracle/bộ sinh:** không có bộ sinh GLIR cho verifier; "mở rộng" = ca dương toàn kho (D0). CHƯA LÀM bộ sinh ngẫu nhiên GLIR.
- **Đột biến:** `docs/MUT_V4_L17D.jsonl` (chung D2: 53 dòng, 42 `tự động` + 11 `tay`).

## FB-V4-40 — ĐÃ SỬA (TCB phòng thủ, KHÔNG tới được từ nguồn; Gemini V4-40, Opus §28.3 GL2): `condbr %c, X, X` — verifier ngược chuẩn LLVM (phi 1 mục được nhận, phi 2 mục bị G0401)
- **Lỗi:** `Term::CondBr(c, X, X)` đẩy `pred` TRÙNG; G0401 so TẬP ⇒ phi 1 mục qua (LLVM bác "one entry per predecessor"), phi 2 mục bị bác (LLVM nhận). Nhãn: TCB phòng thủ, không tới được từ nguồn (đọc mã + đo D0); nguồn Gemini V4; kiểm Opus ADR §28; `body.rs` luôn phát hai đích khác tên.
- **Sửa (GL2):** `condbr` hai đích trùng ⇒ **G0108** MỚI (mã nội bộ verifier, không phải mã chẩn đoán ngôn ngữ; dùng `br`). Hệ quả: danh sách tiền nhiệm không bao giờ có cặp trùng.
- **ĐỎ trước:** `6e92743` (không phi / phi 1 mục / phi 2 mục; ca dương phi 2 mục khối nối). Sửa `c50e8fa`. **Tắt sửa ⇒ ĐỎ:** tay `tay-v4-d2-02` (`a == b2` ⇒ `false`), mut.py `==→!=`, `&&→||` (một dòng không biên dịch: invalid).

## FB-V4-41 — ĐÃ SỬA (TCB phòng thủ, KHÔNG tới được từ nguồn; Gemini V4-41, Opus §28.3 GL3): `icmp` thứ tự trên `ptr`
- **Lỗi:** verifier nhận mọi `CmpPred` trên `Ty::Ptr`; thông dịch chỉ `Eq`/`Ne` (còn lại `Ub`); bộ hạ phát `icmp ult ptr` ⇒ oracle vi phân mù. Nhãn: TCB phòng thủ, không tới được từ nguồn (đọc mã + đo D0); nguồn Gemini V4; kiểm Opus ADR §28.
- **Sửa (GL3):** `icmp` trên `ptr` chỉ `eq`/`ne`; khác ⇒ **G0304**. **ĐỎ trước:** `016ba90` (vòng 8 vị từ thứ tự; ca dương `eq`/`ne` ptr và `ult i64`). Sửa `7d4f3ff`. **Tắt sửa ⇒ ĐỎ:** tay `tay-v4-d2-03` (thêm `Ult` vào tập cho phép) ĐỎ.

## FB-V4-42 — ĐÃ SỬA (a)(b); (c) KHÔNG SỬA — bỏ theo §28.8 (TCB phòng thủ, KHÔNG tới được từ nguồn; Gemini V4-42, Opus §28.3 GL4/GL5/GL6): (a) loại abort lạ, (b) chỉ số kiểu > `u32::MAX` — ĐÃ SỬA; (c) trùng tên hàm/dữ liệu — **KHÔNG SỬA, bỏ theo §28.8**
- **(a) GL4:** `Term::Abort(k)` với `k ∉ ABORT_KINDS` ⇒ **G0115** MỚI. Bảng `ABORT_KINDS` + `abort_code` DỜI cơ học từ `gt-glirllvm` sang `gt-glir` (MỘT nguồn; `gt-glirllvm` `pub use` lại cùng tên; `abort_kinds_match_codegen` xanh, nội dung/thứ tự bảng không đổi). ĐỎ `4e3bc47` → sửa `15c6819` (+ ca dương VÒNG 22 loại). Test hiện có `lowering_refuses_what_it_cannot_copy_one_to_one` (`gt-glirllvm/tests/backend.rs`) đòi thông điệp bộ hạ "loại abort lạ" nay nhận thông điệp verifier (`verifier` + `G0115`, vì verifier bác trước; nhánh của bộ hạ còn là phòng thủ chiều sâu). Tắt: tay `tay-v4-d2-04` ĐỎ.
- **(b) GL5:** mọi `[n x T]` có `n ≤ u32::MAX`, struct ≤ `u32::MAX` trường, duyệt MỌI `Ty` của module ⇒ ngược lại **G0309** (báo thêm vào G0308/G0309 cũ, không thay chúng; test hiện có `a_static_whose_type_overflows…` giữ nguyên). ĐỎ `7ce4cc8` → sửa `679ead4`. Tắt: tay `tay-v4-d2-05` ĐỎ. **CHƯA KIỂM bằng test:** nhánh số trường struct > `u32::MAX` (cần `Vec` > 100 GiB; đột biến `tay-v4-d2-11` và tự động dòng 215 SỐNG, tương đương không với tới).
- **(c) GL6 — DỪNG (điều kiện §28.6(1)):** luật "một không gian tên" (`declare ∪ fn` ∩ `global ∪ static` ⇒ G0107) làm ĐỎ hai mẫu corpus HIỆN CÓ `tests/glir/pass/io_read.glir` (global `@outside/@dotdot/@nul` trùng tên `fn` cùng tên) và `tests/glir/pass/io_write_file.glir` (`@outside/@dotdot`). Hai mẫu VIẾT TAY (không phải đầu ra bộ sinh: golden_glir/glir_apps/backend vẫn xanh với luật). Sửa mẫu (đổi tên global) để qua luật mới bị coi là đổi fixture hiện có ⇒ KHÔNG làm. Test ĐỎ `98ce5ea` đã hoàn tác bằng `6d33bc9` (revert, để nhánh không đỏ; thân bản sửa nằm trong thông điệp revert). **Cần Opus quyết:** (a) đổi tên global trong hai mẫu rồi áp GL6, hoặc (b) bỏ GL6 (ngữ nghĩa GLIR không mơ hồ; bộ hạ dùng tiền tố `glir.g.`/`glir.s.`; V4-42c chỉ là vệ sinh).
- **(c) Kết luận (Opus, ADR §28.8, 2026-12-15): chọn (b) — BỎ GL6; KHÔNG PHẢI LỖI, không FB riêng cho 42c; hai mẫu corpus không đổi. Va chạm tên ở LLVM do GL9 (D4) giữ.**

## FB-V4-43 — ĐÃ SỬA (TCB phòng thủ, KHÔNG tới được từ nguồn; Gemini V4-43, Opus §28.3 GL7/GL8): (1) SSA ở khối không tới được, (2) đệ quy không trần trên kiểu lồng sâu
- **(1) GL7:** (a) dùng giá trị định nghĩa CÙNG khối phải đứng SAU định nghĩa BẤT KỂ khối có tới được hay không (tự tham chiếu `%x = add %x, 1`, dùng-trước-định-nghĩa ở khối chết ⇒ **G0205**); (b) mọi `phi` có ≥ 1 mục vào (phi 0 mục ⇒ **G0401**). (c) Lựa chọn bảo thủ GIỮ: dùng CHÉO khối từ khối không tới được vẫn được nhận như LLVM (mẫu `unreachable_blocks_are_not_checked_for_dominance.glir` vẫn `pass`). ĐỎ `5582d9b` → sửa `5960903`. Tắt: tay `tay-v4-d2-06` (khôi phục `!reach[bi] ||`, bắt buộc §28.6) và `-07` (phi rỗng) ĐỎ. **CHƯA ĐO:** số khối chết trong toàn kho (D0 chỉ chứng minh 0 test hiện có đỏ).
- **(2) GL8:** `pub const MAX_TY_DEPTH: u32 = 64` (`gt-glir/src/verify.rs`; `parse.rs` dùng CHÍNH hằng này); `verify()` duyệt mọi `Ty` bằng `ty_check` có trần (đệ quy ≤ 65 tầng) TRƯỚC `has_void`/`size_ok`/`checked_layout`; kiểu lồng > 64 ⇒ **G0309** và `verify` TRẢ NGAY. Thông điệp lỗi không `Debug`-in kiểu sâu (sẽ tràn stack). Tái hiện (đo): kiểu lồng 5 000 tầng, luồng stack 256 KiB ⇒ `fatal runtime error: stack overflow` SIGABRT ở `has_void`/`size_ok` trước sửa. ĐỎ `9c3b9af` → sửa `2e26521`. Tắt: tay `-08` (trần ⇒ `u32::MAX`), `-09` (bỏ trả ngay), `-10` (trần parser 63) ĐỎ. **Rủi ro còn lại (ghi):** `Drop`/`Clone`/`Debug` của `Ty` lồng cực sâu là đệ quy Rust ngoài verifier; `Module` chỉ đến từ glirgen (kiểu Grit) hoặc parser (trần 64); test dùng `std::mem::forget` cho cây 5 000 tầng.

### Đo D0 chung cho GL1–GL8 (2026-12-15, Linux x86-64; luật áp lên mã, KHÔNG đổi sinh mã)
- Verifier mới (GL1,2,3,4,5,7,8 cùng áp) trên đầu ra THẬT của `gt-glirgen`/corpus: `gt-glir` 119/119; `gt-glirllvm`: `golden_glir` (509 tệp, manifest KHÔNG đổi), `backend` 12, `glir_apps`, `glirgen_statics`, `glir_option_repeat`, `spawn_gen`, `spawn_exe`, `static_gen`, `statics_exe`, `glir_io`, `irnorm`, `gen_exe`, `obs_eq`, `ops_exe`, `corpus_exe` (349 s), `corpus_exe_opt` (569 s): **0 lệch, 0 test hiện có đỏ trên đầu ra bộ sinh**. Ngoại lệ test viết tay bị luật làm đỏ (đã nêu): `spawn.rs` (GL1) và `backend.rs` (GL4, chỉ đổi thông điệp); GL6 DỪNG vì hai mẫu corpus viết tay (xem FB-V4-42(c)). Lô nặng (corpus_exe + corpus_exe_opt + 7 bộ) chạy một lượt 16 phút 42 giây (> trần 15 phút của §28.6, vì hai bộ không chia được; ghi nhận).
- **CHƯA KIỂM:** Windows/COFF; cổng đầy đủ trong clone sạch (Giang chạy); người đọc chéo KHÁC HỌ cho verifier sau L17-D (§16.4(2)).

## FB-V4-15 — ĐÃ SỬA (TCB phòng thủ, KHÔNG tới được từ nguồn Grit; Gemini V4-15, Opus §28.1/§28.4 G16): Guard PANIC (ICE) trên toán hạng `metadata`/`token`
- **Lỗi (ĐÃ ĐO L17-0 và lại ở D3, 2026-12-15):** hàm chỉ-khai-báo ngoài allowlist có use mang toán hạng `metadata`/`token` ⇒ `runtime_address_violations` gọi `get_operand` ⇒ inkwell 0.10 panic (`enums.rs:276 "The given type is not a basic type."`, `enums.rs:112`). Hệ quả: ICE thay vì E1101 có mã (fail-closed: không binary). Nhãn: TCB phòng thủ, không tới được từ nguồn (đọc mã + đo D0: 0 dòng `metadata`/`token` trong 559 tệp IR thật); nguồn Gemini V4; kiểm Opus ADR §28.
- **Sửa (G16):** `crates/gt-guard/src/lib.rs` `g16_violations` là bước ĐẦU của `check_common`: tiêu đề `define`/`declare` + văn bản mọi lệnh, sau `strip_names`, có từ khoá `metadata`/`token` ⇒ "G16 …" và trả NGAY (`check_module`/`check_post` cũng không chạy luật còn lại). Chỉ `print_to_string`, không `get_operand`; không `unsafe`/FFI mới.
- **ĐỎ trước:** `bd57a5f` (`g16_metadata_and_token_operands_are_rejected_without_panic_v4_15`: PANIC `enums.rs:276`, KHÔNG `catch_unwind`), `837e47f` (ca tiêu đề-chỉ). Sửa `944d42f`. Ca dương `g16_accepts_attached_metadata_and_lookalike_names_v4_15`.
- **Oracle/bộ sinh:** không có bộ sinh IR ngẫu nhiên cho Guard; ca dương toàn kho = mọi bộ chạy Guard trên đầu ra thật (xem HISTORY L17-D3).
- **Đột biến:** `docs/MUT_V4_L17D.jsonl` (mục "D3").

## FB-V4-12 — ĐÃ SỬA (TCB phòng thủ, KHÔNG tới được từ nguồn Grit; Gemini V4-12, Opus §28.1/§28.4 G14): `section` trên hàm/global không bị Guard xét
- **Lỗi:** Guard (G3) chỉ xét TÊN `llvm.*`; không đọc `section`. PoC gốc (`[1 x ptr]` trong `.init_array`) đã bị G12 chặn; còn hở: hàm `define … section ".init"` và global số nguyên/`zeroinitializer` đặt trong `.init_array`/`.fini_array`/`.CRT$XC*` ⇒ chạy mã/nhảy ngoài `gt_entry`. Nhãn: TCB phòng thủ, không tới được từ nguồn (đọc mã + đo D0: 0 `section` trong 559 tệp IR; codegen không phát `section`); nguồn Gemini V4; kiểm Opus ADR §28.
- **Sửa (G14):** `section_violations` (sau G12 trong `check_common`): API an toàn inkwell 0.10 (`GlobalValue::get_section`, `FunctionValue::get_section`; `Some("")` = không section) + LƯỚI VĂN BẢN dòng mức đỉnh `define`/`declare`/`@…` có từ khoá `section` sau `strip_names`. Không `unsafe`/FFI mới.
- **ĐỎ trước:** `cb9ed5a` `test(V4-12)` (`g14_rejects_section_on_functions_and_globals_v4_12`, 5 phản ví dụ gồm khai báo; ca dương tên chứa chữ `section`). Sửa `90ade1d`. **Test hiện có đổi vì chính luật:** `inttoptr_is_rejected_before_optimisation_only_v3_22` đặt chuỗi đối chứng `strip_names` ở `section "inttoptr fast"` ⇒ chuyển sang `c"inttoptr fast"` của `@str.q` (ý đồ giữ nguyên). Nêu rõ để Opus xem.
- **Đột biến:** `docs/MUT_V4_L17D.jsonl` (mục "D3").

## FB-V4-13 — ĐÃ SỬA (a); (b) KHOÁ (TCB phòng thủ, KHÔNG tới được từ nguồn Grit; Gemini V4-13, Opus §28.1/§28.4 G8′): lệnh GEP miễn lưới chữ cờ poison
- **Lỗi (a):** `check_common` miễn lưới chữ (`!is_gep && text_poison_flag`) cho lệnh GEP; `api_poison_flag` không thấy cờ của BIỂU THỨC HẰNG trong toán hạng ⇒ `getelementptr i8, ptr %p, i64 sub nuw (…)` lọt ⇒ LLVM được giả định không tràn. Miễn trừ thừa: `text_poison_flag` đã tự bỏ cụm `getelementptr inbounds nuw`/`getelementptr nuw`. Nhãn: TCB phòng thủ, không tới được từ nguồn (đọc mã + đo D0: cụm cờ GEP của lệnh chỉ `inbounds nuw` 25 746 và `inbounds` 1 386 trong 559 tệp IR).
- **Sửa (G8′):** bỏ `!is_gep &&`; lệnh GEP cũng qua `text_poison_flag`; không mở rộng cụm cờ GEP hợp lệ.
- **(b) bộ khởi tạo global:** ĐÃ ĐÓNG bởi G12 (`a71b1d4`); chỉ thêm test khoá `v4_13b_global_initializer_constant_expressions_stay_rejected_by_g12` (6 dạng, XANH ngay — G12 từ chối mọi biểu thức hằng; điều kiện DỪNG §28.6(4) KHÔNG xảy ra).
- **ĐỎ trước:** `a62213b` `test(V4-13)` (`g8_prime_rejects_poison_flags_inside_gep_operands_v4_13a`; ca dương `g8_prime_accepts_the_gep_forms_codegen_emits_v4_13a`). Sửa `479f5cb`.
- **Đột biến:** `docs/MUT_V4_L17D.jsonl` (mục "D3"), gồm đột biến tay khôi phục `!is_gep &&`.

## FB-V4-14 — ĐÃ SỬA (TCB phòng thủ, KHÔNG tới được từ nguồn Grit; Gemini V4-14, Opus §28.1/§28.4 G15 + §28.9 (a)): Guard không đọc thuộc tính ĐIỂM GỌI
- **Lỗi:** `fn_attr_violations` (G6/G7/G13) chỉ đọc thuộc tính của `FunctionValue`; một lời gọi mang `"unsafe-fp-math"`, `noalias`, `nonnull`, `noreturn` ở ĐIỂM GỌI lọt qua mọi luật (LLVM coi lời gọi `noreturn`/`nonnull` là lời hứa ⇒ UB nếu sai). Nhãn: TCB phòng thủ, không tới được từ nguồn (đọc mã + đo D0: codegen chỉ đặt `noreturn` ở `gritrt_abort`/`gritrt_exit` và `align` ở `llvm.memcpy/memmove`; 0 thuộc tính nguy hiểm). D0 lần đầu DỪNG vì `noreturn` ở `gritrt_abort` (5 518 lần) ngoài ngoại lệ đã đoán; Opus chọn (a) ở §28.9.
- **Sửa (G15):** `call_site_attr_violations` (`gt-guard/src/lib.rs`): trước tối ưu chỉ `noreturn` ở lời gọi TRỰC TIẾP `gritrt_abort`/`gritrt_exit` khi callee là khai báo mang `noreturn`, và `align` ∈ {1,2,4,8,16} ở `Param(0/1)` của `llvm.memcpy/memmove.p0.p0.i64`; mọi thuộc tính khác (chuỗi, enum, kiểu, ở `Function`/`Return`/`Param`) bị từ chối; sau tối ưu chỉ cấm chuỗi `UNSAFE_FP_ATTRS`. KHÔNG đổi `gt-codegen-llvm`; không `unsafe`/FFI mới.
- **ĐỎ trước:** `ebf9ee5` `test(V4-14)` (`g15_rejects_call_site_attributes_outside_the_closed_allowlist_v4_14` 15 ca, `g15_rejects_unsafe_fp_call_site_strings_before_and_after_optimization_v4_14`; ca dương `g15_accepts_the_call_site_attributes_codegen_emits_v4_14`). Sửa `494830b`. Tắt luật (xoá hai lời gọi `call_site_attr_violations`) ⇒ hai test từ chối ĐỎ (kiểm lại ở HEAD, rồi `git checkout`). Test thêm sau đột biến sống: `e764a70`, `8759ad4`.
- **Oracle/bộ sinh:** không có bộ sinh IR ngẫu nhiên cho Guard; ca dương toàn kho = 534 lượt dựng thật (tests/{pass,warn} × 3 hồ sơ, 0 vi phạm G15) + mọi bộ chạy Guard trên đầu ra thật (xem HISTORY L17-CI+G15).
- **Đột biến:** `docs/MUT_V4_L17D.jsonl` (mục "G15"): 57 dòng, 45 tự động.

## FB-V4-29 — ĐÃ SỬA (oracle GLIR; Gemini V4-29, L17-E): `abs_path` panic / ghi giả khi `IoFixture` không có root tuyệt đối
- **Lỗi (ĐÃ ĐO 2026-12-15):** `gt-glir/src/interp.rs` `abs_path` cắt `abs[1..]` giả định root bắt đầu bằng `/`; `IoFixture::default()` (root rỗng) hoặc root tương đối ⇒ PANIC `interp.rs:487 "range start index 1 out of range"` (ICE của oracle, không phải Unmodeled). Nhãn: oracle/test-only, không tới được từ `gritc`.
- **Sửa:** `abs_path` trả `Err("hộp cát không có thư mục gốc tuyệt đối")` ⇒ `Outcome::Unmodeled` (fail-closed, không ghi gì). Root `/` cũng Unmodeled (biên chặt hơn, chủ ý).
- **ĐỎ trước:** `b235b99` (`crates/gt-glir/tests/io.rs` `a_fixture_without_an_absolute_root_is_unmodeled_for_every_path_form_and_writes_nothing`). Sửa `f5756ab`. Tắt bản sửa ⇒ ĐỎ (panic).
- **Đột biến:** `docs/MUT_V4_L17D.jsonl` (id `L17E-*`, interp.rs): 11 `tự động`, 11 giết, 0 sống.

## FB-V4-49 — ĐÃ SỬA (công cụ đo irnorm, test-only; Gemini V4-49, L17-E): luật `switch`/`constbr` sinh CFG/phi hỏng
- **Lỗi (ĐÃ ĐO):** `crates/gt-glirllvm/tests/support/irnorm.rs`: `switch` rỗng mất terminator và khối đích; mở `switch` không viết lại phi của khối đích (tiền thân cũ); `constbr` bỏ cạnh nhưng giữ ô phi của khối đã mất ⇒ IR mà verifier LLVM từ chối. Nhãn: công cụ đo T1 (không phải TCB; không tới sản phẩm); ngưỡng T1 đo trên IR hỏng là đo sai.
- **Sửa:** phân tích/in phi (`Phi`, `parse_phi`, `retarget_phis`, `prune_phis`); `switch` từ chối nếu đích thiếu/phi không đọc được, xử lý switch rỗng (`br dflt`), viết lại phi theo cạnh mới; `constbr` gấp rồi `prune_phis`, hoàn nguyên khi phi lạ.
- **ĐỎ trước:** `24d7b77` (`crates/gt-glirllvm/tests/irnorm.rs`: 3 test, kiểm mọi bậc bằng verifier LLVM thật). Sửa `b285b45`; test bổ sung `3e40d21` (luật PHẢI bắn; phi lồng ngoặc; đích lặp; từ chối phi lạ). `corpus_exe` đầy đủ XANH (702,8 s) với bản sửa.
- **Đột biến:** 72 `tự động` (irnorm.rs): 68 giết, 4 sống = TƯƠNG ĐƯƠNG (phi luôn ở đầu khối; phi thiếu ô cạnh cũ không có trong IR hợp lệ).

## FB-V4-16 — ĐÃ SỬA (oracle GLIR ≠ exe trực tiếp; Gemini V4-16, L17-E): `gt-glirgen` vứt static bị nhắc-rồi-bỏ và giữ static của hàm chết
- **Lỗi (ĐÃ ĐO bằng `corpus_exe`):** (a) `BAD;` (nhắc static chỉ để vứt) — exe trực tiếp chạy bộ khởi tạo (abort 70), qua GLIR không (0); (b) static chỉ dùng trong `unused()` — exe trực tiếp bỏ (0), qua GLIR khởi tạo và abort (70). Hai chiều khác nhau ⇒ oracle bất đồng. Nhãn: oracle (`gt-glirgen` là đường kiểm, không phải sinh mã sản phẩm).
- **Sửa:** `gt-glirgen/src/body.rs`: (a) mọi static trong `lw.alias` được `static_ref` (khởi tạo dù giá trị bị vứt); (b) `lower_module` tính tập static `live` từ `main` (lời gọi, cạnh spawn, hàm khởi tạo của static sống); không có `main` ⇒ giữ hành vi cũ.
- **ĐỎ trước:** `b87669d` (`tests/pass/glir_static_discarded.gt`, `glir_static_dead_fn.gt`, `GT_GLIRLLVM_ONLY=glir_static_ cargo test -p gt-glirllvm --test corpus_exe`; SAU ĐÓ `glir_static_discarded.gt` và `glir_static_spawn_worker.gt` chuyển sang `crates/gt-glirllvm/tests/data/` + test `a_static_mentioned_and_discarded_is_still_initialised_v4_16` / `…spawned_worker…` trong `glirgen_statics.rs`, vì mỗi mẫu `■` thêm vào corpus làm tăng số 'MIR không so được' vượt `MIR_SKIP_MAX = 12` của `corpus_exe` — ngưỡng KHÔNG nới). Sửa `84de5ff`; `c5b1b3f` (`glir_static_spawn_worker.gt` + `a_static_used_only_by_a_spawned_worker_is_still_initialised_v4_16`); golden GLIR `8514b67` (+3 mẫu, KHÔNG hash cũ nào đổi). Tắt (a) ⇒ `glir_static_discarded` ĐỎ; tắt (b) ⇒ `glir_static_dead_fn` ĐỎ.
- **Đột biến:** 15 `tự động` (body.rs): 14 giết (một ca "bỏ cạnh spawn" sống ở lượt đầu, giết sau test mới), 1 không biên dịch; + 2 `tay` giết.

## FB-V4-23 — ĐÃ SỬA (builder MIR, không quan sát được từ người dùng; Gemini V4-23, L17-E): vòng lồng trong `⋈` của `a..=b` làm vòng NGOÀI mất khỏi `Body.loops`
- **Lỗi (ĐÃ ĐO):** `for_in` khối `empty` của dải bao gồm gọi `invariants_at_head` mà không cất `pending_loop`; vòng `⟳` lồng trong `⋈` ghi đè ⇒ `Body.loops` = `[While, While, While]` thay vì có một `ForRange`. Cùng họ V3-34b. Hệ quả: thông tin hình dạng vòng mất; người dùng hiện tại (gt-term bỏ qua `ForRange`) KHÔNG thấy sai kết quả.
- **Sửa:** `gt-mir/src/build/expr.rs`: `take()` trước, khôi phục sau `invariants_at_head`.
- **ĐỎ trước:** `ac80b56` (`crates/gt-mir/tests/v4_23_loops.rs`). Sửa `68cfd59`. Tắt khôi phục ⇒ ĐỎ.
- **Đột biến:** 2 `tay`: bỏ khôi phục = giết; `take()`→`clone()` = sống, TƯƠNG ĐƯƠNG. Không có đột biến `tự động` cho các dòng này (CHƯA có: ghi rõ).

## FB-LSP4-01 — ĐÃ SỬA (LSP ≠ `gritc check`; oracle chéo bước 4, `docs/LSP_DESIGN.md`): LSP luôn đồng nạp `std` vào lần kiểm của mọi tài liệu
- **Lỗi (ĐÃ ĐO 2026-12-15, oracle `lsp_oracle.rs` trên 1277 mẫu đơn tệp: 6 lệch):** `build_inputs` (`crates/gt-driver/src/lsp.rs`) luôn thêm `lib/std/src`, còn `gritc check <tệp>` chỉ kiểm tệp đó (không `std`; `rig check` chỉ có `std` khi `rig.toml` khai báo). Hệ quả quan sát được: (a) 3 mẫu `E0502_div_via_fn_value_under_lock`, `E0703_polymorphic_recursion_uncalled_v4_08`, `E0703_spawn_recursion_under_conservative_graph`: lỗi do chương trình kích hoạt ở `std.gt` (E0703 `<Bytes as Ord>::cmp`) chặn kiểm ⇒ LSP thêm `E9901` "chẩn đoán CÓ THỂ THIẾU" mà `check` không có; (b) 3 mẫu `E0317_{doubling,tripling,quadrupling}_chain`: cùng mã nhưng DÒNG khác (đếm instance gồm cả `std`); (c) tệp lẻ có `⇲ std::max;` — `check` báo E0201, LSP báo `[]` (LSP nuốt lỗi: `std` được cấp ngầm). Không dẫn tới phán quyết (LSP không có đường tới `Verdict`), nhưng (c) là "IDE báo 0 lỗi" trên mã mà `check` từ chối.
- **Sửa (chỉ `lsp.rs`, không chạm crate khác/TCB/phán quyết):** `declares_std(path)`: `std` chỉ đồng nạp khi `rig.toml` gần nhất ở thư mục tổ tiên có khoá `std =`; tệp lẻ/dự án không khai báo ⇒ không `std`. Thiếu `std` chỉ làm LSP báo THÊM lỗi (to), không bao giờ bớt.
- **ĐỎ trước:** `35a0a3a` (`tests/lsp_oracle.rs` ĐỎ 6/1277 mẫu; `tests/lsp_std_scope.rs` 3/4 ĐỎ trên mã cũ: loose E0703 có `E9901`, dự án không khai `std` có `E9901`, tệp lẻ `⇲ std::max` được `[]` thay vì E0201). Sửa `72f5c80` (đơn giản hoá `9b66466`, `4b3da4a`). Sau sửa: oracle 1277/1277 XANH (73 s), `lsp_std_scope` 6/6. "Tắt bản sửa" = chạy cùng bộ test trên mã cũ (`35a0a3a`): ĐỎ như trên.
- **Oracle/bộ sinh:** `lsp_oracle.rs` (toàn corpus đơn tệp, mỗi lần chạy lại khi thêm mẫu); đột biến `docs/MUT_LSP.jsonl` (`step` = 4): 3 `tự động` (2 giết, 1 không biên dịch) + 3 `tay` (2 giết, 1 tương đương ⇒ đã đơn giản hoá mã).


## FB-V4-28 — ĐÃ SỬA (TCB phòng thủ, GL9, ADR §28.5, 2026-12-16)

- **Lỗi.** Bộ hạ GLIR→LLVM chỉ tìm hàm trùng tên. Hàm `glir.g.s0` đụng global `s0`, LLVM có thể tự đổi tên. D0 qua `golden_glir` không thấy vi phạm trên đầu ra thật.
- **ĐỎ** khi chạy lại `2143247` (14 xanh, 1 đỏ), `gl9_reserved_symbols` lọt cả sáu ca (exit 101). **Sửa** `9bbe6e6` chặn symbol trùng và tiền tố dành riêng, kiểm tên sau Guard. `a760ae1` cập nhật đối chứng theo quyết định kiến trúc sư.
- **Oracle.** Đối chứng dương `gl9_trampoline_and_separate_namespaces` xanh cả trước sửa, kiểm tên đầu ra thật. `gl9_guard_rejects_duplicate_and_truncated_symbols` đưa tên trùng và tên chứa NUL qua bảng Guard. Bỏ riêng hậu điều kiện hoặc kiểm trùng hàm trên `ef97557` ⇒ exit 101 mỗi lần. Xem HISTORY L17-D4 và MUT_V4_L17D.jsonl.

## FB-V4-27 — ĐÃ SỬA (che dấu sập, Gemini V4, kiểm Opus §17, CHƯA KIỂM trên Windows)
- Sau FB-V3-38, trạng thái dương > 255 như `0x40000015` vẫn bị kẹp thành `ProgramExit(255)`. `gritrt_exit` giới hạn mã ở 255 trên mọi nền. Từ `992d7e5`, `run_end_from_exit` báo `Internal` (exit 2) kèm mã hex cho cả miền này trong `gritc run` và `rig run`.
- Test `native::transient_tests::exit_status_boundaries` truyền trực tiếp trạng thái vào hàm trên Linux. Trước sửa và khi tắt sửa, 256 cho `ProgramExit(255)` (test exit 101).

## FB-V4-26 — ĐÃ SỬA (rig, Gemini V4, Opus §17, TỰ TÁI HIỆN)
- Gốc khai a và b, b khai c trỏ tới ../a. DFS theo tên (BTreeMap) đã nạp a nên Loader trả chỉ số cũ trước khi kiểm tên. `rig check` thoát 0, ghi `deps = ["c"]` cho b vì lock lấy tên khai. Đồ thị chỉ có app, a, b. Kiểm tên mô-đun vẫn dựa vào tên thật a, không tạo bí danh c.
- `6b8c67e` kiểm từng cạnh bằng cùng hàm khi đọc manifest và khi dùng cache, sai tên thoát 11. **Test** trong `crates/rig/tests/rig.rs` gồm `cached_dependency_rejects_wrong_name`, `first_dependency_visit_rejects_wrong_name` và `diamond_loads_shared_package_once`.

## FB-V4-34 — ĐÃ SỬA (Gemini V4, L17-E, công cụ fuzz)
Đổi nguồn checker có thể giữ nguyên băm check/lsp nên giờ cũ vẫn tính cho mã mới. Test ĐỎ `cdbfa82` đọc Cargo.toml đệ quy. Bản sửa `87edee6` dùng chung danh sách cho phiên và báo cáo. Bỏ gt-types làm cả hai ca đỏ lại (exit 1). Xem HISTORY mục V4-34.

## FB-V4-45 — ĐÃ SỬA (oracle irnorm, test-only, Gemini V4-45, Opus §17.3, L17-E2a)
- **Lỗi đã đo** ở `crates/gt-glirllvm/tests/support/irnorm.rs`. Tách load/store làm mất align gốc và bỏ qua bí danh quan sát đệm. Chỉ ảnh hưởng công cụ đo T1.
- **Sửa** trong `2dc4e74b`. Chỉ tách khi align bằng ABI và có lá đạt căn lề đó. GEP phải chọn trường hằng đúng kiểu và chỉ dùng làm địa chỉ load/store đúng kiểu trường.
- **Hồi quy** trong `crates/gt-glirllvm/tests/irnorm.rs`. Commit ĐỎ `3eea4a4a` và lần tắt sửa đều exit 101. Sau sửa exit 0. Bộ hiện tại gồm ‘aggregate_alignment_v4_45’, ‘padding_alias_v4_45’, ‘padding_field_escape_v4_45’.
- **Đột biến** ghi theo dòng trong `MUT_V4_L17D.jsonl` (L17E2, xem HISTORY). CHƯA KIỂM T1 và cổng sạch.

## FB-V4-46 — ĐÃ SỬA (oracle irnorm, test-only, Gemini V4-46, Opus §17.3, L17-E2a)
- **Lỗi đã đo** ở `crates/gt-glirllvm/tests/support/irnorm.rs`. spill thay load i32 từ trường i64 bằng extractvalue sai kiểu. Chỉ ảnh hưởng công cụ đo T1.
- **Sửa** trong `2a83627b`. Kiểm kiểu trường, kiểu alloca tĩnh và align ABI của store trước khi chiếu.
- **Hồi quy** trong `crates/gt-glirllvm/tests/irnorm.rs`. Commit ĐỎ `b9176e10` và lần tắt sửa đều exit 101. Sau sửa exit 0. Bộ hiện tại gồm ‘spill_slot_v4_46’, ‘spill_type_v4_46’.
- **Đột biến** ghi theo dòng trong `MUT_V4_L17D.jsonl` (L17E2, xem HISTORY). CHƯA KIỂM T1 và cổng sạch.

## FB-V4-47 — ĐÃ SỬA (oracle irnorm, test-only, Gemini V4-47, Opus §17.3, L17-E2a)
- **Lỗi đã đo** ở `crates/gt-glirllvm/tests/support/irnorm.rs`. dead và dead_slot xoá truy cập ngoài biên hoặc lệch căn lề. Chỉ ảnh hưởng công cụ đo T1.
- **Sửa** trong `f2f40409`. Dùng chung access_in_alloca để chứng minh cỡ và căn lề tại độ dời qua GEP inbounds hằng bằng số học có kiểm tra tràn.
- **Hồi quy** trong `crates/gt-glirllvm/tests/irnorm.rs`. Commit ĐỎ `00cdd996` và lần tắt sửa đều exit 101. Sau sửa exit 0. Bộ hiện tại gồm ‘dead_access_v4_47’, ‘dead_gep_v4_47’, ‘dead_unproven_v4_47’.
- **Đột biến** ghi theo dòng trong `MUT_V4_L17D.jsonl` (L17E2, xem HISTORY). CHƯA KIỂM T1 và cổng sạch.

## FB-V4-48 — ĐÃ SỬA (oracle irnorm, test-only, Gemini V4-48, Opus §17.3, L17-E2a)
- **Lỗi đã đo** ở `crates/gt-glirllvm/tests/support/irnorm.rs`. sinkgep phát GEP trước phi định nghĩa toán hạng của nó. Chỉ ảnh hưởng công cụ đo T1.
- **Sửa** trong `833c3b8e`. Giữ nhóm phi đầu khối. Bỏ qua toán hạng phi khi tìm nơi dùng trong khối và khi phát đệ quy vì chúng được dùng trên cạnh.
- **Hồi quy** trong `crates/gt-glirllvm/tests/irnorm.rs`. Commit ĐỎ `a07b28c8` và lần tắt sửa đều exit 101. Sau sửa exit 0. Bộ hiện tại gồm ‘sinkgep_phi_v4_48’.
- **Đột biến** ghi theo dòng trong `MUT_V4_L17D.jsonl` (L17E2, xem HISTORY). CHƯA KIỂM T1 và cổng sạch.

## FB-V4-50 — ĐÃ SỬA (oracle irnorm, test-only, Gemini V4-50, L17-E). Phần gep0 SAI
- **Lỗi đã đo** — evfold nhầm đường dẫn lồng với trường ngoài, phát `ret i32 %v1, 0`. zst xoá định nghĩa còn dùng, verifier báo thiếu %v1.
- **ĐỎ trước và sửa** — 35fac4e6, f87dcd56 → a30147d0 chỉ gấp khi mỗi lần chèn và phép trích có đúng một chỉ số. fbbb9a22 → 2a2a5efc giữ các định nghĩa cần cho lệnh còn lại đến điểm bất động, kể cả kết quả lời gọi.
- **gep0 SAI** — LangRef LLVM 20.1.0 và opt-20 xác nhận mọi chỉ số bằng 0 luôn inbounds. Giữ nguyên, xem HISTORY L17-E2b.

## FB-V4-51 — ĐÃ SỬA (oracle irnorm, test-only, Gemini V4-51, L17-E)
- **Lỗi đã đo** — panic tràn cỡ lá, alloca động đứng trước định nghĩa số phần tử, smul mở rộng i8 128 thành i16 128.
- **ĐỎ trước và sửa** — bbd765e9 → 3240c235 dùng checked_mul và checked_add cho leaf_size (layout đã kiểm tràn). 9c2926ce → 50a42745 chỉ dời ô tĩnh. b13c1068 → 02b64aba mở rộng dấu từ bit dấu gốc, kiểm đủ 256 mẫu bit từng toán hạng cho cả smul và umul.

Cả hai FB chỉ ảnh hưởng công cụ đo T1. Tắt từng sửa đều ĐỎ lại. Sổ d8259de7 ghi 22 tự động và 8 tay đều bị giết. CHƯA KIỂM T1 và cổng sạch.

## FB-V4-17 — ĐÃ SỬA (Gemini V4, L17-E, công cụ main_check)
Glob cho phép mã sản phẩm trong crates/x/src/tests/evil.rs vượt kiểm tra. Test ĐỎ `4733888b`. Bản sửa `c066cf82` — Chỉ nhận crates/<một thành phần>/tests/ trong crates/. Tắt sửa có 2 thất bại (exit 1). Xem HISTORY mục V4-17.

## FB-V4-18 — ĐÃ SỬA (Gemini V4, L17-E, công cụ unsafe_inventory)
Chuỗi raw C che từ khoá unsafe và một gốc có forbid có thể che gốc thiếu lệnh cấm. Test ĐỎ `4dd6b18d`. Bản sửa `d58803b6` — Tách token Rust và kiểm từng gốc crate. Tắt sửa có 13 thất bại (exit 1). Xem HISTORY mục V4-18.

## FB-V4-20 — ĐÃ SỬA (Gemini V4, L17-E, công cụ TSan)
Hai pipeline bỏ sót ERROR/FATAL và có thể cho qua đối chứng thoát bất thường. Test ĐỎ `503418fd`. Bản sửa `04cb724c` — Dùng chung tsan_lib.sh để kiểm báo cáo, mã thoát, đối chứng và giữ log mẫu bất thường. Tắt sửa có 28 thất bại (exit 1). Xem HISTORY mục V4-20.

## FB-V4-33-1 — Mất CRLF khi hoàn nguyên (ĐÃ SỬA, review PR #42, ĐỎ `742b7817`, sửa `d81447ea`)
Thấp. `crates/rig/src/cli.rs` `cmd_add` đổi `\r\n` thành `\n` trong `original` nên sau lỗi, rig.toml khác bản gốc từng byte.

## FB-V4-33-2 — Báo hoàn nguyên thành công dù ghi lỗi (ĐÃ SỬA, review PR #42, ĐỎ `742b7817`, sửa `d81447ea`)
Trung bình. `crates/rig/src/cli.rs` `cmd_add` bỏ kết quả `let _ = std::fs::write(&manifest, original)`. Người dùng thấy “đã hoàn nguyên” dù rig.toml có thể vẫn hỏng.

## FB-V4-33-3 — Lỗi ghi khoá để lại manifest mới (ĐÃ SỬA, review PR #42, ĐỎ `742b7817`, sửa `d81447ea`)
Trung bình. `crates/rig/src/cli.rs` `cmd_add` trả lỗi ghi rig.lock mà không phục hồi rig.toml, khiến hai tệp có thể mất đồng bộ.

## FB-V4-33-4 — Đường dẫn std ngoài UTF-8 (ĐÃ SỬA, review PR #42, ĐỎ `742b7817`, sửa `d81447ea`)
Trung bình. `crates/rig/src/cli.rs` `cmd_new` dùng `display().to_string()` có thể thay byte không hợp lệ bằng ký tự thay thế, khiến đường dẫn sai hoặc trỏ nhầm gói.

## FB-V4-33-5 — Tạo dự án dở dang (ĐÃ SỬA, review PR #42, ĐỎ `742b7817`, sửa `d81447ea`)
Thấp. `crates/rig/src/cli.rs` `cmd_new` trả về khi `project::load` lỗi sau khi đã ghi tệp, để lại thư mục khiến lần tạo lại có thể thất bại.

## FB-V4-33-6 — Đổi dấu phân cách trên Unix (ĐÃ SỬA, review PR #42, ĐỎ `742b7817`, sửa `d81447ea`)
Trung bình. `crates/rig/src/cli.rs` `cmd_add` và `cmd_new` đổi `\` thành `/`. Thư mục thật `a\b` có thể bị thay bằng `a/b` trỏ tới gói khác cùng tên.

## FB-RIGAUTO-1 — Mất phản ví dụ khi bộ chạy lỗi (ĐÃ SỬA, ĐỎ `94fc0d86`, sửa `98fea436`)
2026-12-20, AI khác báo qua Giang, kiến trúc sư kiểm. Loại (c), công cụ ngoài TCB. Vòng thử trả ngay `Skipped` khi gặp lỗi dù đã ghi nhận `f(0) → abort overflow`. Nếu chỉ thử hàm này, CLI có thể thoát 0. Chưa dựng được lỗi bộ chạy xác định từ nguồn nên `autotest::tests::runner_error_preserves_counterexamples` tiêm lỗi sau một hoặc hai phản ví dụ. Nay `Failed` giữ đủ lời gọi và lý do dừng sớm. `runner_error_without_counterexamples_skips` kiểm trường hợp chưa có phản ví dụ. Không đổi cổng gritc.

## FB-RIGAUTO-2 — Hết nhiên liệu ở mọi ứng viên vẫn báo qua (ĐÃ SỬA, ĐỎ `94fc0d86`, sửa `98fea436`)
2026-12-20, AI khác báo qua Giang, kiến trúc sư kiểm. Loại (c), công cụ ngoài TCB. E2E `all_candidates_out_of_fuel_are_inconclusive` trong `crates/rig/tests/auto.rs` dùng `spin(b: bool)` lặp tới một tỷ với biến thể giảm. Hai đầu vào đều hết nhiên liệu. CLI chỉ loại trường hợp 0 lần chạy và 0 lần chậm nên in `ok (chạy 0, bỏ 0 vì ⊳ sai, 2 chậm …)`. Nay báo CHƯA KẾT LUẬN, tổng kết 0 qua, 1 bỏ qua, vẫn thoát 0. Không đổi cổng gritc.

### FB-MAINPRE-1 — main tin tiền điều kiện chưa kiểm (2026-12-21)

- Nguồn phát hiện là kiến trúc sư đo trên main. Âm tính giả M7/M8. Với `⊳ false`, `gritc check` nhận cả `tests/fail/E0701_mainpre_loop.gt` và `tests/fail/E0603_mainpre_index.gt` (green, exit 0). Kiến trúc sư ghi nhận vòng lặp hết nhiên liệu khi chạy (71).
- `gt_entry` gọi thẳng main mà không kiểm ⊳. Các bộ khởi tạo static chạy trước main có loại thân Static và không nhận giả thiết hàm. Tập `assume_pre` từng chứa main nên phân tích coi đầu hàm bất khả thi.
- Test 9c51e3e7, sửa 45e04aea tại `build_prog_info` theo tiêu chí `find_main` của runner và LLVM. Hai mẫu nhận E0701 và E0603 tương ứng. Oracle `mainpre_generated_bounds` phát hiện khi tắt sửa. Giữ nguyên cơ chế kiểm tại điểm gọi, mutability bên trong, `--checks=all` và cổng ĐỎ/ICE.

## FB-R8TRUNC-1 — Ranking nhận nhầm vòng vô hạn khi M8 cắt lỗi thứ 201 (2026-12-22)

R8PORT tái hiện trên nền `1888a002` bằng `ranking_keeps_truncated_report` (`af364343`, từ R8TRUNC). Bộ sinh tạo 200 hàm đếm lùi có hạng rồi thêm `main` với `⟳ true { }`. M8 giữ 200 E0701 và báo truncated=1. R8 gỡ cả 200 lỗi còn thấy, khiến `gritc check --term=ranking` trả 0 dù vòng cuối vô hạn.

Sửa `15b4c5cd` trong `ranking::apply_with` giữ nguyên báo cáo khi truncated > 0. CLI trả 1, mã lỗi khớp chế độ mặc định. Đúng 200 vòng đếm lùi vẫn qua. Tắt sửa (tay) làm CLI trả 0 và test đỏ lại (Cargo 101).

## FB-20 — R9 bỏ sót hàm đệ quy khi hai chu trình chung cạnh (2026-12-22)

- Codex, R9PROBE #4, nhóm (a) M7. Mẫu Grit trong `crates/gt-oblig/tests/contracts.rs::overlapping_cycles_keep_precondition_in_both_orders` (f303bdbd).
- Trước sửa, `gritc check` (interpreter) xanh, exit 0. Thứ tự a,b,c cho 0 N0901 ở `one(c(4u32))`, thứ tự a,c,b cho 1. Hàm c luôn trả 1 nên chưa thấy âm tính giả về an toàn.
- DFS chỉ đánh dấu đoạn ngăn xếp khi gặp cạnh lùi. Sau khi duyệt a → b → a, cạnh c → b gặp b đã xong. M7 lập tóm tắt cho c dù có chu trình a → c → b → a.
- b7334adb dùng Kosaraju không đệ quy trên lời gọi trực tiếp, loại cả thành phần nhiều đỉnh và hàm tự gọi khỏi tóm tắt. Không đổi chính sách giữ kiểm của `--checks=all`, mutability hay cổng ĐỎ/ICE.

### FB-TRAITPRE-1 — Gọi trực tiếp bỏ qua hợp đồng trait (2026-12-22)

Trên 7251723a, lời gọi qua kiểu cụ thể chỉ dùng chữ ký impl. Cả khi trait yêu cầu n > 0 mà người gọi truyền 0 và khi trait yêu cầu result < 2 mà impl trả 5, check đều xanh. FB-C25 chỉ chặn đường gọi qua tham số kiểu.

Test đỏ 2f91ae1a gồm E0901_trait_a1_pre, E0901_trait_a5_post_only_g và E0901_trait_diff. Sửa e417d53a đối chiếu tại impl, giữ trường hợp trait không khai hợp đồng. Mẫu trait_contract_copy đổi tên tham số và chép cả hai loại điều kiện. Bộ sinh tools/traitpre_oracle.py bắt được khi tắt sửa và khi thay phép hội bằng phép tuyển trong so sánh literal.

### FB-TRAITPRE-2 — Phương thức riêng che thành viên trait trong hợp đồng (2026-12-22)

Ở 13fd20bc, E0901_traitpre2_shadow qua check (exit 0). Trait đòi self.size() > 0, nhưng size của trait trả 0 còn phương thức riêng trả 1. So tên Field bỏ lọt việc đổi đích. Sửa e6a0f494 đối chiếu sau kiểm thân với MethodRes của lời gọi. Mẫu che tên bị chặn E0901, mẫu traitpre2_method giữ đúng đích qua check.
### FB-GLVER-C1 — 2026-12-22 — GL5 che kiểu quá sâu

- Module dựng tay có tham số mảng dài 2^32 chứa 50 000 tầng mảng. GL5 trả Index trước khi GL8 thấy phần tử sâu. Verifier tiếp tục gọi has_void và tràn stack.
- 336e92a7, verify_v4::index_before_deep chạy trong tiến trình con, giữ cây đến khi thoát để loại Drop. Đỏ trước sửa và khi dùng lại verify.rs cũ (exit 101, stack overflow), xanh sau sửa (exit 0).
- 6565b308 trả sớm cả khi GL5 lỗi, làm mất chẩn đoán G0309 của static (test statics đỏ). Bản cuối giữ lỗi chỉ số trong khi duyệt tiếp các trường, kiểm phần tử trước chỉ số mảng và ưu tiên GL8. Test fcb1d065 bổ sung trường sâu sau trường sai chỉ số. Drop cây do bên gọi sở hữu vẫn đệ quy.

## FB-BCK-STATIC-1 — trường ADT khai `'static` (2026-12-22)

**ÂM TÍNH GIẢ, UAF stack.** Điều phối viên đã chạy LLVM và ghi nhận đọc 7 thay vì 41 sau khi ghi đè stack. Ở u1, M6 không nối toán hạng với vùng nào khi dựng S nhưng lại coi s.r là tĩnh. Ở p2, bó không rỗng vì T chứa tham chiếu. a3 và a3b ghi sau khi dựng, trực tiếp hoặc qua mượn độc quyền. Theo ADR-023 §12, M4 giữ vùng khai của từng trường, M6 dùng chung phép tính slot cho dựng và phép chiếu, kể cả enum. Hồi quy `tests/fail/*_bckstatic_{u1,u5,u6,v3,v4,v8,p1a,p1b,p2,a3,a3b,mixed}.gt`, đối chứng `tests/pass/bckstatic.gt`.

## FB-BCK-STATIC-2 — mất điều kiện vùng của giá trị hàm (2026-12-22)

**ÂM TÍNH GIẢ, UAF stack.** Điều phối viên báo tái hiện khi chạy LLVM. Hàm need yêu cầu tham chiếu tĩnh nhưng khi lấy làm giá trị thì kiểu hàm xóa yêu cầu này. Cách nối mọi đối số với nhau ở lời gọi không tạo ra vùng tĩnh. Kiểm chữ ký tại toán hạng hàm trước khi mất danh tính, kể cả truyền qua hàm generic. Hồi quy `tests/fail/E0404_bckstatic_{v1,v9,p3b,p3c,same}.gt`. Không chạy lại mã gây UAF.
### FB-TRAITLT-1 (2026-12-22) — ÂM TÍNH GIẢ, UAF stack thực chạy

Điều phối viên chạy a1 và đọc 7 thay vì 41 sau khi ghi đè stack. Qua `T: Leak`, chọn impl cho `Hold<'static>` với dữ liệu cục bộ vì Ty xoá vùng. Kiểm đầu đề trước khi mất thông tin vùng, E0311. Hồi quy `E0311_traitlt_a1.gt`.

### FB-TRAITLT-2 (2026-12-22) — ÂM TÍNH GIẢ, UAF stack thực chạy

Điều phối viên chạy a5 và đọc 7 thay vì 41 sau khi ghi đè stack. Self chỉ ở kết quả nên tập vùng Self lấy từ đầu vào rỗng. Impl buộc tham chiếu cục bộ vào vùng đầu đề rồi trả trong Self. Kiểm nguồn vùng đầu vào theo khai báo phương thức, E0311. Hồi quy `E0311_traitlt_a5.gt`. Cả hai có bộ sinh `tools/traitlt_oracle.py`.

## FB-BCK-STATIC-3 — quan hệ vùng của giá trị hàm mất khi đi qua tham số kiểu (2026-12-22)

**ÂM TÍNH GIẢ, UAF stack thực chạy trên LLVM (trả 7 thay vì 41).** `map<T, U>(x: T, f: ƒ(T) → U)` gọi với `id` cho kết quả vùng tự do; cùng dạng `Option::map` của lib/std. Tìm ra khi đọc phản biện bản sửa BCKSTATIC. Gốc: `walk` trả true ngay ở `Ty::Fn`, còn thân generic không thấy vùng của `T`. Test đỏ 25d2ed77, sửa a2ef33e7, luật ở ADR-023 §14. Hồi quy `tests/fail/E0404_fngen_*.gt` (8), đối chứng `tests/pass/fngen_generic_fn_values.gt`.
- Biến thể tìm sau bản sửa đầu: hàm bậc cao generic lấy làm giá trị (`E0404_fngen_hof_value`, `_hof_builder`, `_hof_param`); trước sửa cả ba chạy LLVM trả 7 thay vì 41. Nay từ chối tại chỗ lấy giá trị.

## FB-TRAITSEL-1 — chọn impl phụ thuộc thứ tự (2026-12-22)

Với `Bx<?int>`, ứng viên đầu tiên ghi ràng buộc ngay trong lúc dò. Đảo hai impl đổi giá trị main từ 1 sang 2. 2792fa2e cô lập suy luận, báo E0309 khi mơ hồ. 840be3cb bỏ ứng viên không thoả ràng buộc đã biết trước khi xét mức deref tiếp theo (r6).

## FB-TRAITSEL-2 — M4 bỏ lọt kiểu theo giá trị (2026-12-22)

`Option<T>` sau khi suy ra `str` hoặc lát qua tham chiếu và kiểu hàm trả str/lát đều lọt check. 2f1cc364 kiểm trường sau thế kiểu, afa15ff1 kiểm kiểu hàm tại khai báo. Mẫu r5/r5f giữ hai đối chứng không chứa T theo giá trị.

## FB-TRAITSEL-3 — khai báo thiếu kiểm tra (2026-12-22)

Bí danh vòng chưa dùng qua check (r7). Tham số impl không xuất hiện trong đầu đề làm gọi trực tiếp ICE (w4), gọi qua ràng buộc lại qua check (v5). 4d4fb78b kiểm bí danh khi thu thập, 40424d0a báo E0311 tại tham số. Bộ sinh và phép đảo impl ở tools/traitsel_oracle.py.

## FB-SEC-1 — S202 sót khi giá trị từ Secret đi qua chỉ số, con trỏ hai tầng hoặc việc chọn hàm (2026-12-22)

- **ÂM TÍNH GIẢ CỦA CẢNH BÁO VÀNG** (không đổi đỏ/xanh; S201 vẫn báo ở mọi `declassify`). Tìm bằng đọc chéo khác họ mô hình.
- Dạng: `v ≔ t[i]` với `i` nhiễm; `**pp ← s.declassify()`; `*pp ← &!x` rồi `*p ← …`; `g ≔ fs[i]; g()` với `g` có `io`; đối số `■` đã nhiễm đưa thẳng vào lời gọi `io`.
- Gốc (`gt-secrets/src/lib.rs`): `operand_locals` chỉ lấy gốc của chỗ; tập trỏ-tới không bắc cầu; hàm được gọi không được xét.
- Sửa: lấy cả local chỉ số/đầu mút lát; trỏ-tới bắc cầu và cập nhật qua `Deref`; xét `Callee::Value` nhiễm. Chỉ thêm cảnh báo.
- Test: `tests/warn/S202_secret_via_{table_index,double_ref,reseated_ref,chosen_fn}.gt`, trước sửa chỉ có S201.
- Còn lại: luồng ngầm qua rẽ nhánh và xuyên hàm không theo dõi (KNOWN_LIMITATIONS).

## FB-LOCK-NAME — kiểu thiếu `#level` mượn cấp của kiểu trùng tên ngắn (2026-12-22)

- `Mutex<T, b::L>` với `b::L` không có `#level` được nhận nếu module khác có `a::L` mang `#level`. Không thấy đường tới khoá chết (hai kiểu dùng chung tên hiệu ứng `lock(L)` và cùng cấp, lồng nhau vẫn E0502), nhưng trái luật "mỗi cấp khoá phải khai `#level`".
- Sửa trong `call_effects` (gt-effects): kiểm `level` của chính ADT. Hồi quy `E0502_level_missing_same_short_name.gt`. Tìm bằng đọc chéo khác họ mô hình.

## FB-TRAITLT-3 — khoản mượn đứng cạnh `Self` bị coi là bao `Self` (2026-12-22)

- **ÂM TÍNH GIẢ, UAF stack thực chạy trên LLVM** (trả 42 từ biến cục bộ của hàm đã thoát). Tìm bằng đọc chéo khác họ mô hình.
- Dạng: trait `ƒ f<'a>(&self, p: (&'a i32, Self)) → &'a i32`, impl cho `S<'s>` trả `&'s i32`.
- Gốc (`gt-types/src/validate.rs`): vị trí vùng đứng TRƯỚC vị trí đầu tiên của `Self` theo thứ tự duyệt bị coi là khoản mượn bao ngoài, nên suy sai `'s: 'a`.
- Sửa: chỉ tính các `&` ngoài cùng của tham số. Khoản mượn nằm sâu hơn bị từ chối thừa.
- Hồi quy: `E0311_impl_self_beside_borrow{,_in_struct}.gt`, đối chứng `trait_impl_self_inside_borrow.gt`, họ F3 của `region_sig_oracle.rs`.

## FB-TRAITLT-4 — impl đổi chỗ `Self` với kiểu cùng tên mang lifetime khác (2026-12-22)

- **ÂM TÍNH GIẢ, UAF stack thực chạy trên LLVM** (ba dạng, đều trả 42 từ biến cục bộ của hàm đã thoát). Tìm bằng đọc chéo khác họ mô hình.
- Dạng: trait `(a: S<'a>, b: Self)`, impl `(a: Self, b: S<'a>)`; trait `(&'a S<'b>, Self)`, impl `(&'a Self, S<'b>)`; đổi chỗ trong tuple kết quả.
- Gốc: `sig_matches` so kiểu đã xoá vùng nên coi `Self` và `S<'a>` là một; `regions_compatible` bỏ vị trí của `Self` rồi so theo số thứ tự, nên hai bên lệch hàng mà vẫn khớp.
- Sửa: `RegionSig::self_at` ghi chỗ viết `Self`; khi `Self` mang lifetime thì impl phải viết `Self` ở đúng chỗ của trait.
- Hồi quy: `E0311_impl_swaps_self_and_named_param.gt`, `E0311_impl_self_under_foreign_borrow.gt`, `E0311_impl_swaps_self_in_result.gt`, đối chứng `trait_impl_self_or_name_without_lifetime.gt`, họ F4 của `region_sig_oracle.rs`.

## FB-SEC-2 — bản tạm `agg.tmp` chứa Secret không bao giờ được xoá (2026-12-22)

- **VI PHẠM VẾ XOÁ B6** (bí mật còn nguyên trên stack sau khi hàm trả về; không phải lỗi an toàn bộ nhớ). Tìm bằng đọc chéo khác họ mô hình.
- Dạng: giá trị lớn hơn 1 024 ô có chứa `Secret` được đặt vào struct, enum hoặc tuple khác: `W { b: b }`, `Some(b)`, `(a, b)`.
- Gốc (`gt-codegen-llvm/src/lower.rs`, `aggregate`): toán hạng lớn được chép qua một `alloca` tạm. Ô này không có trong MIR nên không lệnh xoá nào phủ nó. Các đường `repeat`, trả về và tham số đã loại kiểu chứa `Secret` từ trước, riêng `aggregate` thì chưa.
- Sửa: nguồn và đích là hai local khác nhau, không qua `Deref`, thì chép thẳng vào đích. Không chứng minh được rời nhau thì từ chối (exit 3). Số lần xoá không đổi.
- Test: `secret_wipe.rs`, bộ kiểm IR nay theo dõi cả `memmove`/`memcpy` và có ba chương trình lớn; trước sửa có 6 vi phạm, sau sửa 0.

## FB-PLACE-1 — ghi vào `f(..)[i]`/`f(..).x` rơi vào bản sao tạm (2026-12-22)

- **SAI KẾT QUẢ ÂM THẦM ở mọi backend** (chung MIR nên so chéo thông dịch/LLVM/GLIR không thấy). Tìm bằng đọc chéo khác họ mô hình.
- Dạng: `f` trả về `&!T`; `set(&!f(&!a)[0])`, `r ≔ &!f(&!o).x; *r ← 9`, `f(&!o).inner.m()` với `m(&!self)`. Phần tử `Copy` bị chép ra tạm rồi ghi vào tạm. Phần tử không `Copy` thì bị E0407 oan, kể cả khi chỉ đọc một trường.
- Gốc: `is_place_expr` (gt-mir) chỉ nhìn cú pháp, không biết autoderef đi qua tham chiếu do lời gọi trả về. `is_place` (gt-types) có cùng sai sót nên `&!` qua tham chiếu CHỈ ĐỌC trả về từ hàm cũng được nhận (vô hại khi còn ghi vào bản tạm, thành lỗ D5 nếu chỉ sửa MIR). Sửa cả hai cùng lúc.
- Oracle mới `autoderef_call_place.rs`: ba cách viết cùng một chỗ phải cho cùng kết quả, 72 chương trình; trước sửa 23 sai. Bản chỉ đọc: 23 được nhận sai, sau sửa đều E0308.
### FB-GLVER-C1 — 2026-12-22 — GL5 che kiểu quá sâu

- Module dựng tay có tham số mảng dài 2^32 chứa 50 000 tầng mảng. GL5 trả Index trước khi GL8 thấy phần tử sâu. Verifier tiếp tục gọi has_void và tràn stack.
- c7646715, verify_v4::index_before_deep chạy trong tiến trình con, giữ cây đến khi thoát để loại Drop. Đỏ trước sửa và khi dùng lại verify.rs cũ (exit 101, stack overflow), xanh sau sửa (exit 0).
- d47c0740 trả sớm cả khi GL5 lỗi, làm mất chẩn đoán G0309 của static (test statics đỏ). Bản cuối giữ lỗi chỉ số trong khi duyệt tiếp các trường, kiểm phần tử trước chỉ số mảng và ưu tiên GL8. Test 636705bc bổ sung trường sâu sau trường sai chỉ số. Drop cây do bên gọi sở hữu vẫn đệ quy.

## FB-SLICE-1 — hai `&!` vào cùng một ô qua lát của mảng; dùng bộ nhớ sau khi giải phóng (2026-12-22)

- **LỖ AN TOÀN BỘ NHỚ trong M6** (có từ khi có `Subslice`, có trên `main` 43aa4f0a). Tìm bằng đọc chéo khác họ mô hình trên `gt-borrowck/src/check.rs`.
- Dạng: `q ≔ &!x[0..2][0].a.v; p ≔ &!x[0].a.v` được nhận. Với `Owned`, gán `x[0].a.v` trả khối heap mà `r` còn mượn: đọc `*r` ra giá trị của khối cấp sau (55 thay vì 1).
- Gốc: `rel` so hai đường dẫn theo cùng chỉ số. `x[0..2][0]` dài hơn `x[0]` một nấc (`Subslice`), nên trường tầng ngoài bị so với trường tầng trong và ra "rời nhau". Chỉ lộ khi có từ hai tầng trường trở lên, vì vậy các mẫu lát một tầng đều đỏ đúng.
- Sửa: bỏ `Subslice` trước khi so (vùng con của chính chỗ đó). Hai nấc khác loại ⇒ coi là cùng chỗ.
- Oracle mới `slice_path_alias.rs`: 4 cách viết phần tử × 7 đường trường, mọi cặp (784). Cặp chồng nhau phải đỏ; trước sửa 8 cặp lọt. Cặp rời vẫn được nhận.

## FB-FNFIELD-1 — vùng không chảy qua trường kiểu hàm được gán lại (2026-12-22)

- **LỖ AN TOÀN BỘ NHỚ trong M6** (có trên `main` 43aa4f0a). Tìm bằng đọc chéo khác họ mô hình trên `gt-borrowck/src/regions.rs`.
- Dạng: `▢ PairFn<A, B> { f: ƒ(A) → B }`; `make<A, B>()` dựng `PairFn { f: die }` khi chưa biết vùng của A, B; nơi gọi gán `p.f ← id` rồi `run(p, &x)` trả tham chiếu tới `x` với vùng của B. Tham chiếu sống lâu hơn `x`. Với `Owned`: đọc khối heap đã trả (ra 55 thay vì 1). Thông dịch báo "đọc biến chưa gán / đã chết".
- Gốc: ADR-023 §14 chỉ nối vùng của các tham số kiểu ở nơi DỰNG struct. Giá trị dựng trong thân generic thì lúc đó chưa có vùng để nối, và phép gán trường không nối.
- Sửa: áp ràng buộc theo KIỂU của mọi biến cục bộ, kể cả trường lồng trong struct/enum khác (`ty_fn_fields`, `adt_links`). Tham số có kiểu như vậy với hai vùng khác nhau nay bị từ chối (E0404): đúng ý ADR, vì struct có trường hàm là bất biến.
- Oracle `fn_field_oracle.rs`: 6 dạng chứa × theo giá trị/tham chiếu × `x` chết sớm/sống đủ. Trước sửa 12/12 ca chết sớm lọt; sau sửa 24/24 đúng.

## FB-SEC-IDX-1 — ba đường lọt cảnh báo S202, một cảnh báo oan (2026-12-22)

- M9 (mức VÀNG, không phải lỗi bộ nhớ). Tìm bằng đọc chéo khác họ mô hình trên `gt-secrets`.
- Lọt: (1) `a[i] ← 1` với `i` bí mật rồi in `a[0]`; (2) hàm chọn theo bí mật ghi ra qua `&!x` rồi in `x`; (3) `arr ≔ [&c; 2]; arr[0].set(bí mật)` rồi in `c`.
- Gốc: chỉ số ở vế trái không được xét; điều kiện nhiễm của kết quả và của tham số ghi ra lệch nhau; tập trỏ-tới quên `[v; n]` và ép kiểu.
- Oan: kiểu tự chứa mình (`Node { next: Option<&Node> }`) chạm giới hạn độ sâu nên bị coi là có `Secret`. Nay nhớ ADT đã xét.
- Vẫn là giới hạn đã ghi: không theo luồng điều khiển (`⎇ bí_mật { x ← 0 } ⇝ { x ← 1 }`).

## FB-OBLIG-LEN-1 — M7 tưởng hai lát cùng độ dài dù lát ở giữa đã bị đổi qua con trỏ (2026-12-22)

- `μm ≔ long; set(&!m, short); t ≔ m; ⎇ 5 < long.len() { t[5] }`: M7 nói chỉ số trong biên. `--checks=proven` (THỬ NGHIỆM) xoá chốt ⇒ đọc ngoài
  mảng, in rác. Chế độ mặc định giữ chốt nên vẫn abort đúng.
- Gốc: `root_of` đi qua mắt xích `m` chỉ vì `m` được gán một lần; ghi qua `&!m` không tính là gán. V3-12e chỉ kiểm hai đầu chuỗi.
- Tìm bằng đọc chéo khác họ mô hình. Oracle `gt-driver/tests/slice_len_oracle.rs` (216 chương trình): 80 sai trước sửa, 0 sau sửa.

## FB-TYXR-1 — `&!` lên biến bất biến qua lời gọi phương thức (2026-12-22)

- Lỗi nhận sai ở M4 (D5). `⊐ Bump for &!'a i32 { ƒ bump(&!self) … }`, `p ≔ &!a; p.bump()` được nhận dù `p` không `μ`; `&!p` viết tay thì E0308.
- Gốc: `method_call` thấy người nhận là tham chiếu thì chỉ xét chuỗi tham chiếu, quên số tầng deref tự động. Khi phương thức thuộc chính kiểu tham chiếu, chỗ bị mượn là biến.
- Không gây lỗi bộ nhớ (M6 vẫn theo dõi khoản mượn), nhưng phá hứa hẹn "biến không `μ` thì không đổi".

## FB-CLI-1 — cờ bị bỏ qua hoặc bị nuốt im lặng (2026-12-22)

- `gritc fmt a.gt -o b.gt` ghi đè `a.gt`, không tạo `b.gt`. `gritc build a.gt -o --deny-yellow` lấy cờ làm tên tệp ra, tắt `--deny-yellow`. Nay cả hai thoát 3.
- Chạy/dựng tệp không có `main` thoát 2 (lỗi nội bộ); bảng mã thoát ghi 3. Nay 3 ở cả hai backend.
- `gritc fmt 01_add.gt`: tên không phải định danh làm phép kiểm khứ-hồi V4-21 so `None == None`. Nay chuẩn hoá tên như `check`.
- `gritc doctor` dùng thư mục tạm đoán được (sót của V3-38). Nay dùng `secure_temp_dir`.

## FB-INTERP-HEAP-1 — trình thông dịch báo "trả khối hai lần" với `Owned<Secret<T>>` (2026-12-22)

- `Owned::new(&a, Secret::new(42))` chết ⇒ lỗi nội bộ, mã 2; LLVM chạy đúng. Fail-closed nhưng làm mất tham chiếu so sánh.
- Gốc: "đã trả" suy từ giá trị `Uninit`, mà xoá `Secret` cũng để lại `Uninit`. Nay ghi khối đã trả riêng.

## FB-B6-DROP — `Drop` tự viết trong `Secret` trả khối heap chưa ghi 0 (2026-12-22)

- `Secret<Bad>` với `drop` gán `self.p ← E::B`: khối `Owned` cũ được trả bằng glue thường (không cờ xoá). Có trong bản B6 bước 1 đầu tiên, chưa lên `main`.
- Tìm bằng đọc chéo khác họ mô hình trên chính bản sửa B6. Nay E0318.

## FB-LEX-1 — ký tự vô hình và chữ biến thể lọt bộ chặn nhìn nhầm (2026-12-22)

- `U+180F`, `U+2065..206F`, `U+FFF9..FFFB` và vài điều khiển định dạng khác không bị E1202 trong chuỗi/chú thích.
- `𝜇 ≔ 1` (U+1D707) là tên hợp lệ dù trông như `μ`: chữ toán học mang script Common nên phép kiểm trộn bảng chữ bỏ qua. Nay tên phải có NFKC trùng NFC (E1203).

## FB-PARSE-1 — toán tử sau thân `⎇` của lượng từ rơi ra ngoài lượng từ (2026-12-22)

- `∃ i ∈ 0..0 : ⎇ b { true } ⇝ { false } ⇒ false` được hiểu là `(∃ …) ⇒ false`, đảo chân trị hợp đồng mà không báo gì. Nay E0101, đòi đặt ngoặc.

## FB-GLIR-STATIC-1 — `■` bị vứt giá trị mất khởi tạo ở đường GLIR (2026-12-22)

- `■ BAD: () ≔ z(0u32);` rồi `BAD;` trong `main`: MIR→LLVM khởi tạo `BAD` trước `main` và abort chia cho 0; `gt-glirgen` nuốt lỗi "static kiểu ()" và hạ `main` thành công, không có `BAD`. Đường GLIR chưa phải đường mặc định.
- Sửa: lỗi `static_ref` loại hàm nhắc static đó. Tìm bằng đọc chéo khác họ mô hình.

## FB-RIG-1 — `rig` lặng lẽ bỏ qua test và mã hỏng (2026-12-22)

- `rig test` / `rig fmt --check` không nhìn `tests/sub/*.gt`: in "0 test", thoát 0. Nay báo lỗi; thư mục con không có `.gt` vẫn được.
- `rig test --auto` với `src/` hỏng cú pháp in "0 hàm công khai", thoát 0. Nay khi không thấy hàm nào thì phải qua cổng `gritc`.
- Chuỗi trong `rig.toml` nhận ký tự điều khiển thô (kể cả ESC). Nay từ chối, trừ tab.

### FB-VERX-1 (2026-12-23)

Kiểm kiểu kết quả icall bị bỏ qua, trừ void, để chặn void lồng và cỡ quá lớn. Hồi quy đỏ ở 308b2bea.

### FB-VERX-2 (2026-12-23)

Duyệt tham số icall ở GL8 trước khi kiểm đệ quy để tránh tràn stack. Hồi quy đỏ ở 76d583e2.

### FB-VERX-4 (2026-12-23)

Chặn đích icall là địa chỉ global hoặc slot bằng G0117. Hồi quy đỏ ở 1b419974.

### FB-VERX-5 (2026-12-23)

Giữ cực đại byte và số ô trong memo để check_object bắt phần tử vượt trần dưới mảng rỗng. Hồi quy đỏ ở 60a8210f.

### FB-VERX-6 (2026-12-23)

Kiểm chiều cao còn lại khi dùng memo bố cục và trọng số để giữ trần 256 ở mọi thứ tự. Hồi quy đỏ ở f74902be.

## FB-FMT-C1 — Chú thích cuối dòng thứ hai đổi thụt lề (2026-12-22)

- Khi bỏ ngoặc trong `(1 // c1⏎) // c2⏎+ 2`, cả hai chú thích cùng gắn vào `1`. Lần đầu in `// c2` thụt 2 cách, lần sau thụt 4 cách.
- Sửa ở `b8fe718c`. Chỉ chú thích đầu tiên nằm cuối dòng. Các chú thích tiếp theo dùng quy tắc dòng riêng từ lần in đầu.
- Hồi quy `trailing_comments_on_removed_parens_are_stable` (đỏ ở `3bfa46bd`). Tắt riêng C1 làm test này và `comments_around_redundant_parens_roundtrip` thất bại, test C2 vẫn qua.

## FB-FMT-C2 — Đảo thứ tự chú thích quanh ngoặc thừa gây E1301 (2026-12-22)

- Trong `(1⏎// c1⏎) // c2⏎+ 2`, chú thích dòng riêng gắn trước `+`, còn chú thích cuối dòng gắn sau `1`. Khi bỏ ngoặc, printer in c2 trước c1 nên `verify` từ chối.
- Sửa ở `bf1addd0`. Nếu giữa hai token đã có chú thích dòng riêng thì thêm chú thích sau ngoặc vào cuối nhóm đó. Giữ nguyên `verify` và E1301.
- Hồi quy `mixed_comments_on_removed_parens_stay_in_order` và oracle `comments_around_redundant_parens_roundtrip` (đỏ ở `20aa39a3`). Oracle sinh cả hai dạng quanh ngoặc thừa, so AST, dãy chú thích và kết quả hai lần định dạng. Tắt riêng C2 làm cả hai test thất bại, test C1 vẫn qua.

## FB-LSPX-1 — kiểm lại tài liệu cùng thư mục khi bộ đệm đổi (2026-12-23)

Trước đây chỉ URI được sửa đổi thế hệ nên tài liệu gọi hàm có thể nhận kết quả cũ. Đổi thế hệ và gộp hàng chờ theo thư mục. Hồi quy trong `lsp_serve::lspx1_rechecks_dependents`.

## FB-LSPX-2 — báo E9901 khi mất đồng bộ văn bản (2026-12-23)

Máy chủ dùng đoạn thay đổi như toàn văn hoặc bỏ qua thay đổi rỗng. Đánh dấu thiếu văn bản cho đến lần đồng bộ đầy đủ và bỏ qua URI chưa mở. Hồi quy trong `lsp_serve::lspx2_requires_full_sync`.

## FB-LSPX-3 — đọc tệp thường ngoài khóa và giới hạn tổng byte (2026-12-23)

Đọc đĩa dưới khóa không có trần có thể làm treo máy chủ. Chụp bộ đệm trước khi đọc, trừ URI và đầu vào khỏi ngân sách, báo E9901 nếu không dựng được đầu vào. Hồi quy trong `lsp_serve::lspx3_bounds_disk_inputs`.

## FB-LSPX-4 — từ chối tiêu đề bị cắt và độ dài mâu thuẫn (2026-12-23)

EOF giữa tiêu đề từng kết thúc phiên bình thường và độ dài sau ghi đè độ dài trước. Chỉ chấp nhận EOF ở đầu khung và các độ dài nhất quán. Hồi quy trong `lsp_serve::lspx4_rejects_broken_headers`.

## FB-LSPX-5 — kẹp cột UTF-16 và nhận diện URI localhost (2026-12-23)

Hover bỏ sót cuối dòng và nhảy qua ký tự ngoài BMP. Lùi về biên ký tự, kẹp ở cuối dòng và chuẩn hóa localhost trước khi ghép mô-đun. Hồi quy trong `lsp_serve::lspx5_maps_localhost_and_utf16`.

### FB-GLIR-RESERVE-1 (2026-12-23)

`v.reserve(<hằng>)` qua GLIR bị chốt đếm abort từ chối ("n khối Abort loại 1 … chỉ n−1 lời gọi"): LLVM gấp phép kiểm tràn của hai hằng, GLIR giữ nhánh abort. Từ chối oan, không chạy sai; chỉ ở đường GLIR. Sửa ở bộ sinh (`umul_ovf` gấp hai hằng), chốt giữ nguyên. Hồi quy: `tests/pass/vec_reserve_constant.gt` qua `corpus_exe`. Chưa mẫu nào gọi `reserve` với hằng trước lô B6 bước 2.

## FB-INVCHECK-1 — nợ kiểm chứng gt-invcheck (R1/R8, cả hai mặc định TẮT) (2026-12-23)
- **Ngữ cảnh:** một lượt soát mã; tái hiện bằng test trên MIR (không phải lỗi người dùng gặp).
- **Âm tính giả (A1, chỉ khi `int_cuts` — nghiên cứu, không cờ `gritc` nào bật):** biến thương `q` của ứng viên đồng dư khai `i64`; với `u128`/`i128`/tổng nhiều `i64`, `t = m·q + s` mâu thuẫn giả ⇒ giữ ứng viên SAI, và ứng viên ĐÚNG làm vùng sống bị coi là chết (`1 / 0` được xác nhận). Sửa: chọn kiểu `q` (`i64`, `i128`) theo khoảng của `t`; không vừa thì bỏ ứng viên. Oracle thêm ca kiểu rộng (`cong_wide_types_oracle`), ĐỎ khi tắt sửa.
- **A2:** mã sản phẩm đọc `GT_BREAK_CONG` (lỗi cố ý). Sửa: `Options::break_cong` chỉ có khi bật tính năng `research-faults` (test/ví dụ của gt-rank); chỉ `rankbench` đọc biến môi trường.
- **A3:** `stable_params` bỏ sót `Wipe`/`StorageLive`/`StorageDead`.
- **A4:** hết `max_queries` ở lượt cuối thì `Assert` chưa duyệt không có dòng; MIR hỏng với `ret_goal` để `ret_ok = None`. Nơi gọi hiện tại đã fail-closed (thiếu dòng = không xác nhận).
- **A5:** `vec_fn_of` khớp tiền tố + hậu tố; nay khớp chính xác khoá. Prelude hiện tại không có khoá nào bị khớp nhầm.
- **A6:** đích `Call`/`Wipe` có phép chiếu trên local nguyên/logic không quên giá trị (MIR hợp lệ không sinh dạng này).
- **Test hồi quy:** `gt-invcheck/tests/debt_{cong,break_cong,mir,gave_up,vec_keys}.rs` (test đỏ commit trước commit sửa).
- **Chạm điều kiện cứng?** Không: `--checks=cross` và `--term=ranking` vẫn mặc định TẮT; không đổi TCB/READINESS.

### FB-LSPX-6 (2026-12-23, bắt khi soát trước lúc gộp)

Bản sửa LSPX-3 xem tệp bằng `symlink_metadata`, nên một `.gt` hay `rig.toml` là liên kết tượng trưng làm mọi tài liệu cùng thư mục báo E9901, trong khi `gritc check` nhận. Từ chối oan, chưa từng ở `main`. Sửa: theo liên kết rồi mới đòi tệp thường (vẫn kiểm trước khi mở để tránh FIFO, kiểm lại trên handle). Hồi quy: `symlinked_source_files_are_read_like_gritc_check`.

## FB-GUARDX-1 — Global khai báo ngoài (2026-12-23)
IR dựng tay hợp lệ qua cả hai Guard khi khai báo global thiếu initializer, kể cả khi dùng làm đích gọi ngoài hoặc trùng tên runtime. Từ chối khai báo đó ở cả hai bước. Test `guardx_external_globals`. G1 vẫn cho phép hằng, nên kiểm tra này không chứng minh đích gọi gián tiếp là mã hợp lệ.

## FB-GUARDX-2 — Thuộc tính hàm (2026-12-23)
Cả hai Guard bỏ qua thuộc tính hàm ngoài dạng chuỗi và dữ liệu prefix/prologue. Test `guardx_function_attributes` dựng từng trường hợp riêng. Chỉ nhận thuộc tính enum phù hợp khai báo runtime không trả về hoặc intrinsic LLVM, chặn prefix/prologue. Không đổi G6/G7/G10/G13/G15.

## FB-GUARDX-3 — Metadata trên lệnh (2026-12-23)
Cả hai Guard nhận metadata tạo giả định về giá trị, alias và số thực. Test `guardx_instruction_metadata` gồm tám trường hợp. Chỉ nhận tên metadata lệnh `gt.obl`, vẫn kiểm lớp cho thao tác nhạy cảm. Không đối chiếu từng điểm với checker vì GuardInput chỉ mang attestation và instance.

## FB-GUARDX-4 — GEP (2026-12-23)
`nusw` trên lệnh và `inrange` trong biểu thức hằng lọt lưới chữ cả trước và sau tối ưu. Bổ sung hai từ khoá vào lưới hiện có. Giữ nguyên FB-9 và G8′ cho `inbounds` và `nuw` trên GEP. Test `guardx_gep_flags`.

## FB-GUARDX-5 — Đồng bộ (2026-12-23)
Cả hai Guard nhận fence thiếu lớp E0503 và atomic có metadata đúng nhưng dùng unordered hoặc syncscope riêng. Test `guardx_atomic_scope_and_order`. Yêu cầu E0503 cho fence, chặn unordered và syncscope tường minh. Giữ mọi thứ tự của AtomicOrdering trong Grit, kể cả các thứ tự không xuất hiện trong corpus.

## FB-GUARDX-6 — Chuyển điều khiển và đối số biến thiên (2026-12-23)
Cả hai Guard nhận indirectbr và va_arg dù hai backend không sinh. Test `guardx_unsupported_instructions`. Chặn hai opcode này qua API. Không đóng tập opcode theo corpus vì các chương trình hợp lệ khác có thể dùng lệnh vắng trong mẫu đo (ví dụ cmpxchg). Giữ G5, quy tắc tên hàm hỗ trợ và R1 của ADR-036.

## FB-RESX-3 — ICE khi tên trường viết tắt là biến thể (2026-12-23, ĐÓNG)

`▢ S { Some: i32 } ƒ f(s: S) → i32 ! ∅ { ⌥ s { S { Some } ↦ 1, } }` gây E9901 (exit 2, không sinh mã). Viết `Some: Some` cho E0301 (1), lặp `Some, Some` cho E0304 (1). M3 ghi biến thể theo ADR-017 §8, M4 coi trường viết tắt là binding và wildcard, M5 cần định danh khai báo nên ICE. Xem RESX-3 trong OPEN_QUESTIONS, kể cả ca hợp lệ. Chuẩn hoá tại parser theo phương án A. Tắt sửa trong bản sao làm 10 ca refgen hợp lệ gặp lại E9901.
### FB-GUARDX2-1 (2026-12-23)

chặn global có linkage cho phép thay định nghĩa dù có bộ khởi tạo. Hồi quy trước và sau tối ưu trong guard.rs (guardx2_1).

### FB-GUARDX2-2 (2026-12-23)

kiểm giá trị memory trên khai báo intrinsic. Hồi quy trước và sau tối ưu trong guard.rs (guardx2_2).

### FB-GUARDX2-3 (2026-12-23)

chỉ cho metadata có tên gt.attest và gt.instances ở cấp module. Hồi quy trước và sau tối ưu trong guard.rs (guardx2_3).

### FB-GUARDX2-4 (2026-12-23)

chặn quy ước gọi khác C và gc, partition, personality trên hàm. Hồi quy trước và sau tối ưu trong guard.rs (guardx2_4).

## FB-LSPX-7 — danh sách thay đổi rỗng (2026-12-23)

Hai tệp hợp lệ bị E9901 vì mảng rỗng bị coi là mất đồng bộ. Bỏ qua mảng rỗng, vẫn từ chối bản từng phần. Hồi quy `lspx7_empty_change_keeps_buffers`.

## FB-LSPX-8 — mất dấu tài liệu vượt trần (2026-12-23)

Tài liệu thứ 257 bị quên, tệp anh em vẫn được kiểm với đầu vào thiếu hoặc cũ. Giữ riêng URI bị từ chối tới lúc đóng hoặc nhận đủ toàn văn trong trần. Chặn ảnh chụp cùng thư mục lúc thiếu bản mới. Nếu danh sách từ chối cũng vượt 256 URI hoặc 64 MiB thì báo E9901 và dừng phiên để không bỏ sót. Hồi quy `lspx8_refusal_blocks_disk_fallback_until_full_sync`.

## FB-LSPX-9 — thư mục mang tên rig.toml (2026-12-23)

`gritc check` tệp và thư mục đều trả 0, LSP báo E9901. Tiếp tục tìm manifest ở cấp trên khi gặp thư mục. Giữ lỗi đọc mục nguồn `x.gt/` và liên kết gãy vì kiểm cả thư mục trả 3. Hồi quy `lspx9_manifest_directory_is_not_a_project_file`.

## FB-LSPX-10 — lưu không loại kết quả cũ (2026-12-23)

Lưu a khi đang kiểm b vẫn phát `checked:stale` cho b. Tăng thế hệ và xếp kiểm lại cả thư mục cho mỗi didSave của tài liệu đang mở. Hồi quy `lspx10_save_discards_running_check_and_refreshes_siblings`.

## FB-LSPX-11 — trừ bộ đệm ngoài thư mục khỏi ngân sách ảnh chụp (2026-12-23)

Hai tệp ở thư mục khác chiếm gần 64 MiB làm dự án nhỏ bị E9901 dù kiểm thư mục xanh. Giữ trần tổng URI và văn bản mở, tính riêng ngân sách ảnh chụp gồm bộ đệm cùng thư mục, manifest, tên và văn bản đầu vào đĩa. Hồi quy `lspx11_other_buffers_do_not_consume_snapshot_budget`.

## FB-LSPX-12 — stdout đầy chặn cập nhật bộ đệm (2026-12-23)

Máy khách không đọc stdout (ống 65536 byte), chỉ ghi được 73728/183000 byte thông báo tiếp theo. Khoá đầu ra trước khi kiểm thế hệ, nhả khoá trạng thái trước I/O ở cả hai luồng. Các phản hồi vẫn phải chờ khách đọc. Hồi quy `lspx12_blocked_publish_allows_reading_changes`.

### FB-GUARDX2-5 (2026-12-23)

Sau tối ưu, ba thuộc tính nêu trong GUARDX2-5 có thể làm backend chèn lời gọi. Test a18de6e8 đỏ trước sửa. Kiểm khoá ngay cạnh G10 trên cả định nghĩa và khai báo.

### Kiểm lại FB-GUARDX2-1…5 (GUARDX3, 2026-12-23)

Tại 1ccaba2b, lần lượt đảo riêng diff lib.rs của từng commit rồi biên dịch lại và chạy test tương ứng (nguồn tay). Khôi phục trước mỗi lần.

| FB | Commit tắt | Test đỏ | Exit |
|---|---|---|---|
| GUARDX2-1 | 4e2b7fdb | guardx2_1_global_linkage | 101 |
| GUARDX2-2 | 5056cfe6 | guardx2_2_memory | 101 |
| GUARDX2-3 | 43f0d839 | guardx2_3_named_metadata | 101 |
| GUARDX2-4 | 2f92a02a | guardx2_4_calling_convention | 101 |
| GUARDX2-5 | 1ccaba2b | guardx2_5_backend_calls | 101 |

Quét lại IR lưu từ GUARDX và bổ sung resx3.gt (MIR, GLIR × Dev, Release, ReleaseO2, trước và sau nếu có tối ưu). Không thấy ba khoá của GUARDX2-5.

### FB-GUARDX3-6 (2026-12-23)

LLVM 20 in tên metadata `!m\20-prefix` không có ngoặc kép. Guard báo giả GUARDX-2 (test guardx3_escaped_metadata_names đỏ, exit 101). Khi bỏ tên metadata, tiêu thụ trọn từng escape gồm dấu gạch chéo ngược và hai chữ số hex. Test kiểm cả trước và sau tối ưu.

### FB-GUARDX4-1 (2026-12-23)

Cả hai Guard nhận IR hợp lệ có partition trên biến toàn cục. Test 16c7c296 đỏ trước sửa (exit 101). Kiểm từ khoá sau khi bỏ tên và chuỗi.

### FB-GUARDX4-2 (2026-12-23)

Cả hai Guard nhận IR hợp lệ có linkage hàm ngoài danh sách cho phép. Test 8bb591de đỏ trước sửa (exit 101). Đòi External trên định nghĩa và khai báo. LLVM 20 tự loại common trên hàm.

### FB-GUARDX4-3 (2026-12-23)

Cả hai Guard nhận IR hợp lệ có comdat và externally_initialized. Test 04423294 đỏ trước sửa (exit 101). Kiểm cả nhóm $ và thuộc tính trên biến hoặc hàm.

### FB-GUARDX4-4 (2026-12-23)

Cả hai Guard nhận IR hợp lệ có thuộc tính thay đổi liên kết hoặc địa chỉ ngoài phạm vi codegen. Test 37e1d1ef đỏ trước sửa (exit 101). Loại dllimport, dllexport, hidden, protected, thread_local, addrspace và local_unnamed_addr. Chỉ giữ unnamed_addr trên hằng str.*.

### Kiểm lại FB-GUARDX4-1…4 (2026-12-23, Linux LLVM 20)

Quét lại IR GUARDX lưu từ tests/pass, apps, examples và bổ sung drop_owned_beside_vec_and_text.gt, resx3.gt, secret_vec_of_plain_struct.gt. Có 231 mẫu MIR và 229 mẫu GLIR cho mỗi lượt Dev trước, Release và ReleaseO2 trước/sau tối ưu (2.300 bản IR). Hàm chỉ có External. Trong các thuộc tính cần soát chỉ thấy unnamed_addr trên hằng str.* của MIR. LLVM 20 loại hàm common, thread_local và biến dllimport có định nghĩa ngay ở bước đọc hoặc xác minh IR. Biến dllimport khai báo ngoài đã thuộc GUARDX-1.

26 mẫu hợp lệ (1, 8, 3, 14) đều qua check_module và check_post trước sửa. Chạy test tương ứng bằng tệp thực thi guard --test-threads=2.

| Mục | Test đỏ | Luật | Trước / sau / tắt riêng luật (exit) |
|---|---|---|---|
| 1 | 16c7c296 | 3d9cfbbd | 101 / 0 / 101 |
| 2 | 8bb591de | d70b6133 | 101 / 0 / 101 |
| 3 | 04423294 | 4dcf115a | 101 / 0 / 101 |
| 4 | 37e1d1ef | 76dedab3 | 101 / 0 / 101 |

Test biên 5177c2d7. tools/mut.py run --workers 1 trên dòng mới (exit 0) bắt 28, sống 1, không biên dịch 2 (đổi && let thành || let). Test 9cf30f58 với chuỗi chứa ` = comdat ` bắt 37c54f01b475 khi chạy lại --only-survivors (exit 0). Sổ ghi kết quả cuối của 31 đột biến tự động.

Trên 9cf30f58, preflight, cargo test --no-run từng bộ, chạy trực tiếp gt-guard (95), gt-driver llvm (29), gt-glirllvm backend (16), cargo fmt --all -- --check và cargo clippy -p gt-guard --all-targets -- -D warnings đều exit 0. Cổng đầy đủ, corpus_exe và Windows CHƯA KIỂM.

### FB-RTX-1 (2026-12-23) — abort của runtime chết bằng tín hiệu khi không ghi được stderr

Sáu đường abort (đối số ngoài phạm vi, đọc tệp lỗi, `GRITRT_ARENA_LIMIT` sai) in lời giải thích bằng `eprintln!`. Hàm này panic khi ghi lỗi, nên với `stderr` là `/dev/full` tiến trình thoát 134 (SIGABRT) thay vì 70 theo hợp đồng. Nay bỏ qua lỗi ghi như `gritrt_abort`. Test `abort_exit_code_does_not_depend_on_a_writable_stderr` đỏ trước, xanh sau. `stderr` đã đóng (`2>&-`) không bị: Rust coi EBADF là ghi được.

Cùng lô, phòng ngừa: `gritrt_secret_wipe` dừng với mã 70 khi độ dài quá `isize::MAX` (trước đó ghi tới khi SIGSEGV). Codegen chỉ truyền `size_of` hoặc `cap·size` đã kiểm tràn nên chưa thấy chương trình Grit nào chạm tới.

### FB-TOOLX-1 (2026-12-23) — công cụ kiểm báo xanh khi chưa kiểm gì

1. `fail_open_scan.py` và `mut.py` bỏ qua mọi dòng sau `#[cfg(test)]` đầu tiên. Vì `crates/gt-types/src/lib.rs` có `#[cfg(test)] mod testkit;` ở dòng 16, 402 dòng còn lại chưa từng được quét hay sinh đột biến. Nay `tools/rust_items.py` chỉ che đúng mục đó. Lộ ra 7 chỗ chưa rà, đọc từng chỗ: đều AN TOÀN, ghi ở `docs/fail_open_classification.tsv`.
2. `gate.sh` nhận tên giai đoạn lạ hoặc rỗng rồi in GREEN mà không chạy gì. Nay RED, thoát 2. `GATE_TEST_CMD` có 0 test chạy cũng RED. Đường chạy đầy đủ (không đặt `GATE_STAGES`) không bị ảnh hưởng.
3. `main_check.sh` nuốt mã thoát của `git diff`: lỗi đọc kho thành "không có tệp nào đổi" và OK. Nay NOT_OK.
4. `mut.py` ghi `killed` khi đột biến không biên dịch được mà đầu ra có chữ `panicked`, hoặc khi lệnh test bị giết vì hết bộ nhớ. Nay ghi `invalid`.

Test đỏ trước, xanh sau: `tools/test_gate.py`, `tools/test_main_check.py`, `tools/test_rust_test_items.py` (hai tệp sau nay nằm trong giai đoạn `expect`). CHƯA KIỂM: các sổ đột biến cũ có dòng nào bị ghi `killed` oan theo mục 4 không.
### FB-DRVX-1 (2026-12-23) — giữ nguyên byte của chương trình LLVM
drvx_raw_output kiểm byte 255 giữa hai chuỗi và UTF-8 thay thế trong JSON. Đọc/ghi lỗi trả Internal. Đo rec(1000000) có ↓ trên Linux dev, interpreter 71, LLVM 0 trả 1000000 (xem giới hạn ngăn xếp trong KNOWN_LIMITATIONS.md).

### FB-DRVX-2 (2026-12-23) — báo lỗi dùng sai khi đối số không phải UTF-8
drvx_bad_arg kiểm đối số Unix chứa byte FF, trước panic 101, nay thoát 3.

### FB-DRVX-3 (2026-12-23) — tệp tạm cạnh đích

fmt từng thay symlink và cùng build ghi đè tệp .tmp/.obj có sẵn. Tạo độc quyền, dọn bằng Drop, fmt theo đích thật. drvx_fmt_link và drvx_neighbors đỏ trên e3cb14ff, xanh sau sửa.

### FB-DRVX-4 (2026-12-23) — cờ CLI và báo cáo

Từ chối cờ ngoài lệnh kể cả giá trị mặc định, đối số thừa, in hạng khi run và báo đúng backend khi build đỏ. Bỏ --backend=interpreter thừa ở check trong tools/scale_probe.py và tools/limits_probe.py. drvx_flags, drvx_verbose, drvx_backend đỏ trước và xanh sau sửa.

### FB-DRVX-5 (2026-12-23) — không coi hai lượt check thất bại là bằng nhau

Tên bad-name.gt làm check trả None. fmt_preserves_check nay đòi có kết quả trước khi so sánh. Test fmt_refuses_an_output_that_changes_check_results đỏ rồi xanh. fmt --check trên tệp chuẩn đổi LF thành CRLF trả 0 vì chuẩn hoá trước khi so. Không đổi xử lý sản phẩm cũ khi check đỏ. Nếu không khởi chạy được linker, object tạm đã được Drop ở mục 3.

### FB-STDX-1 (2026-12-23) — csv ghi được tệp mà chính nó không đọc lại được

`write_field_into`/`write_record_into` nhận dấu phân cách `"`, CR, LF hoặc byte ≥ 128 trong khi `parse` từ chối chúng. Nay cả hai gọi `need_separator(sep)` có tiền điều kiện `⊳` (đặt thẳng `⊳` lên hàm nhận `&!Vec` thì E0902). Test 07948893 đỏ trước, xanh sau 981b04f0. Cùng commit: `string_into`/`write_doc_into` của json tách vòng đời của bộ đệm ra (trước đó bắt `out` sống bằng văn bản nguồn).

Phòng ngừa, chưa tái hiện được lỗi quan sát thấy: `dec_rounded_int` bão hoà từ dp = 20; khoảng Dragon4 của số chuẩn nhỏ nhất 2^-1022 đối xứng (chuỗi in ra không đổi); `gt-rank` dùng `unsigned_abs` cho hằng bước.

### FB-DRVX-7 (2026-12-23) — trait của người dùng cho `Atomic` bị E0503 oan khi gọi bằng dấu chấm

`c.mark(pick(false))` với `⊐ Tag for Atomic<u32>` phân giải thẳng tới thành viên impl, `gt-conc` coi đó là thao tác nguyên tử vì chỉ xét kiểu `Self`. Dạng `Tag::mark(&c, …)` không bị. Nay chỉ xét impl riêng của `Atomic`. Mẫu `E0503_ok_user_trait_on_atomic.gt` đỏ trước, xanh sau; `E0503_inside_user_trait_on_atomic.gt` khoá việc thân trait vẫn bị kiểm (chuyển tiếp ordering từ tham số vào `store`).

## FB-RIGX-2 — ghi nguyên tử manifest, khoá và nguồn qua tệp tạm duy nhất (2026-12-23)

Ghi trực tiếp có thể cắt cụt tệp, fmt làm mất .tmp và thay symlink. Dùng lại runner::replace_file sau khi lần theo liên kết. Hồi quy rigx_fmt_preserves_neighbor_and_lock_replaces_inode và rigx_fmt_follows_source_link.

## FB-RIGX-4 — nhận tên .gt khi định dạng và khi tìm nguồn lồng (2026-12-23)

fmt bỏ qua tên đúng .gt vì Path::extension trả None. Dùng cùng hậu tố với test và load. Hồi quy rigx_fmt_checks_dot_gt.

## FB-RIGX-5 — xoá cả liên kết target gãy và báo lỗi IO (2026-12-23)

exists() bỏ qua liên kết gãy và lỗi truy cập. Gọi remove_dir_all trực tiếp, chỉ bỏ qua NotFound. Hồi quy rigx_clean_removes_dangling_link.

## FB-RIGX-6 — báo trùng auto_probe.gt và lỗi cú pháp kể cả khi có hàm thử (2026-12-23)

Có hàm thử thì main.gt sai cú pháp hoặc trùng module thử vẫn có thể thoát 0. Hồi quy rigx_auto_reports_broken_main_with_targets và rigx_auto_rejects_probe_collision.

## FB-RIGX-7 — mất quyền khi thay tệp (2026-12-23)

Trên Unix, `gritc fmt` đổi 0750 thành 0644 và `rig lock` đổi 0600 thành 0644 (hai test `rigx_*_preserves_mode` đỏ, exit 101). Tệp tạm dùng quyền mặc định. Khi thay tệp có sẵn, tạo tệp tạm riêng tư trên Unix rồi chép quyền qua mô tả tệp sau khi ghi và trước khi đổi tên. Chỉ bỏ qua lỗi metadata khi đích chưa tồn tại.

## FB-OLDX-1 — ghi vào gốc vừa mượn trong cùng Assign (2026-12-23)

- `n.next ← &n` từng qua M6 vì tập khoản vay trước lệnh chưa chứa khoản vay của vế phải. Kiểm thêm ghi nông của đích với chính khoản vay mới bằng quy tắc xung đột hiện có. Mẫu E0406_self_field.
- Oracle động không tạo được seed đệ quy của mẫu. Bộ sinh tĩnh trong same_stmt đòi E0406 với tám độ sâu chiếu. Trước sửa đỏ ở độ sâu 0, sau sửa qua cả tám.

## FB-OLDX-2 — hai lát chung từ một tham chiếu độc quyền (2026-12-23)

- `sum(r, r)` với `r: &![i32; 2]` và hai đích `&[i32]` bị E0402 vì MIR tái mượn độc quyền hai lần trước khi tạo lát. Theo ADR-C15, mượn lát chung trực tiếp trên chỗ nguồn. Mẫu oldx_shared_slices.

### FB-RIGX-8 (2026-12-23) — tệp tạm bị bỏ lại trên Windows khi đích chỉ-đọc
FB-RIGX-7 chép quyền của đích sang tệp tạm. Trên Windows quyền đó là thuộc tính chỉ-đọc: `rename` bị từ chối và tệp tạm cũng không xoá được. Nay chỉ chép quyền trên unix. Test `rigx_readonly_target_leaves_no_temp` xanh trên Linux cả trước và sau sửa; CHƯA KIỂM đỏ trước sửa trên Windows thật.
### FB-RUNX-7 (2026-12-23)

Tên test chứa _error: bị tính là lỗi biên dịch. Chỉ nhận tiền tố error: và error[ ở đầu dòng. Sổ thêm exit_code và tail (400 ký tự cuối). Hồi quy trong test_mut_resume.py.

### FB-RUNX-1 (2026-12-23)

Nhiều tiến trình chạy cùng exe ghi đè tệp phụ của nhau. Mỗi lần chạy đặt chỗ ba tệp bằng neighbor và tự dọn khi ra khỏi phạm vi. Test runx_1_private_streams chạy đồng thời và kiểm tệp có sẵn.

### FB-RUNX-2 (2026-12-23) — dựng lỗi làm mất chương trình đã dựng
`link_object` liên kết thẳng lên tệp đích và xoá đích khi lỗi; hai lần dựng song song có thể xoá kết quả của nhau. Nay liên kết ra tệp tạm cùng thư mục rồi thay đích; lỗi thì giữ nguyên tệp cũ, mã thoát khác 0. Test `runx_2_bad_object_preserves_output`.

### FB-RUNX-3 (2026-12-23) — đầu đọc đóng ống sớm bị báo là lỗi trình biên dịch
`gritc run x.gt | head -1`: backend LLVM trả lỗi nội bộ (mã 2), backend thông dịch sập (101). Nay chỉ riêng `BrokenPipe` được bỏ qua và mã thoát của chương trình được giữ; lỗi ghi khác vẫn báo. Test `runx_3_closed_pipe_keeps_exit_code`.

### FB-RUNX-4 (2026-12-23) — `rig test --auto` bỏ lọt phản ví dụ khi `⊳` có ngoặc nhóm
`⊳ (x >= 0)` bị coi là có lời gọi, nên abort `precondition` của hàm con chỉ được đếm là "mơ hồ". Nay `(` chỉ là lời gọi khi đứng sau tên, `)` hoặc `]`. Test `runx_4_grouping_does_not_hide_callee_abort`.

### FB-RUNX-5 (2026-12-23) — `rig test --auto` thoát 0 khi gói có sẵn lỗi
Gói có E0901 trong hàm khác: mọi ứng viên bị coi là ngoài miền, báo "BỎ QUA" và thoát 0. Nay gói phải qua `gritc check` trước, và chỉ E0901 nằm trong tệp thử mới là ngoài miền. Test `runx_5_package_error_is_not_out_of_domain`. Mẫu của một test edition 2 cũ (gọi `checked_add` không tồn tại) phải sửa vì nó dựa vào lỗi này.

### FB-TOOLX-4 (2026-12-24) — `doc_test.py` và `adversarial_check.py` chấm bằng `gritc` cũ

Cả hai công cụ lấy ngay tệp có sẵn trong `target/release` hoặc `target/debug`, dù mã nguồn đã đổi. Gặp thật khi gộp PR 55: khối ví dụ của ADR-M8-01 bị báo E0702 vì `gritc` dựng trước lúc gộp; chiều ngược lại (tài liệu sai được báo đạt) cũng xảy ra được. Nay luôn gọi `cargo build` cho đúng hồ sơ sẽ dùng, dựng hỏng thì đỏ. CI dựng từ đầu nên không bị. Test: `tools/test_doc_test.py::FindGritc`.

### FB-TOOLX-2 (2026-12-23) — công cụ kiểm báo xanh khi chưa kiểm gì (lượt hai)

Nguồn: Gemini soát CI và công cụ (n17), kiến trúc sư tái hiện. Test đỏ `ae671a09`.

- `rust_items.py`: mục `#[cfg(test)]` xuống dòng mà không có thân (`const X: usize =⏎ 1;`, `type`, `static`) che luôn hàm sản phẩm phía sau khỏi quét fail-open và đột biến.
- `platform_tests.py`: bỏ sót `cfg(all(…, unix))`, `target_family`, `cfg_attr(windows, ignore)` và thuộc tính cách test một dòng trống. Bản sửa bắt ngay `drvx_timeout_api_forwards_non_utf8_bytes` chưa khai và nằm nhầm trong danh sách Windows.
- `adversarial_check.py`: thư mục rỗng, tệp trong thư mục con và mã lỗi thiếu chữ số đều được coi là đạt. Test của chính công cụ này tìm cứng `gritc.exe` nên 6/9 ca luôn bị bỏ qua trên Linux.
- `doc_test.py`: khối có `exit=` hoặc khối `output` mà không ghi `run` chỉ được `check`; hai khối cùng tên tệp trong một nhóm ghi đè nhau.
- `version_docs.py`: `rc1` khớp trong `rc10`.
- `ci.yml`: job `changes` so với lần đẩy trước. Lần đẩy sau huỷ lần chạy trước, nên thay đổi runtime ở lần bị huỷ có thể không qua TSan. Nay nhánh khác `main` so với gốc chung với `main`. Đã chạy thật: run 51383793047 (`f494cae0`) kích hoạt `tsan`.

Không sửa: khối trong hàng rào bốn dấu huyền (tài liệu không dùng), thiếu `gritc` debug khi chạy lẻ `version_docs.py` (cổng luôn dựng trước).

### FB-TOOLX-3 (2026-12-23) — công cụ kiểm báo xanh khi chưa kiểm gì (lượt ba)

Nguồn: Gemini (n18), kiến trúc sư tái hiện. Test đỏ ở commit `test(TOOLX-3)`.

- `gate.sh`: `GATE_STAGES` ngăn bằng tab hoặc xuống dòng thì không giai đoạn nào chạy mà vẫn GREEN. Thiếu `tools/doc_test.py` thì giai đoạn `doc` xanh. Danh sách test công cụ viết tay bỏ sót bốn tệp (`test_fixture_secret_check`, `test_fuzz_sources`, `test_mut_tmp`, `test_tsan_lib`); nay quét `tools/test_*.py`. Cổng đầy đủ không đặt `GATE_STAGES` nên không bị lỗi đầu.
- `fail_open_scan.py`: `//` trong chuỗi bị coi là chú thích, phần mã phía sau không được quét. Quét lại: không có mục mới, một mục cũ hiện đủ dòng.
- `tsan_check.sh`: chạy 0 lần, hoặc IR không có lời gọi `__tsan_`, vẫn thoát 0. Nay thoát 2 và 5. Đã chạy thật: run 51383793047, 8 mẫu × 50 lần, mẫu nào cũng có lời gọi `__tsan_`, 0 báo cáo đua; đối chứng dương đều bị bắt.
- `check_expectations.py`: không kiểm ca nhiều tệp trong `tests/ed2`; một mẫu ghi ba lần được tính là ba mẫu.
- `setup_cloud.sh`: `1.98.1` khớp `1.98.10`; mã thoát của `cargo build` bị ống dẫn nuốt. `nul_scan.py`: không đọc được tệp thì bỏ qua, nay chỉ bỏ qua tệp đã xoá.

Bác: baseline fail-open không đếm số lần lặp. Đúng với riêng `fail_open_scan.py`, nhưng `fail_open_sync.py` trong cùng giai đoạn đếm từng dòng và đỏ khi có dòng lặp mới.

### FB-REFX-1..4 (2026-12-23) — lưới kiểm nội bộ dễ dãi

Nguồn: Gemini (n21, n22), kiến trúc sư tái hiện. Không có chương trình Grit nào bị ảnh hưởng: bốn lỗi nằm ở lớp phòng thủ và bộ chạy tham chiếu, chỉ lộ khi bước hạ mã sai.

1. `gt-mir/validate.rs` không kiểm kiểu của hàm đích trong lời gọi gián tiếp, toán hạng của `Assert` và chuỗi phạm vi cha.
2. Thông dịch GLIR nhận `cmpxchg` thất bại trên vùng chỉ-đọc; LLVM coi đó là truy cập ghi.
3. Bộ đọc GLIR nhận dấu `+` ở số và hex của `global`.
4. Bộ mô phỏng I/O trả "thư mục" cho đường dẫn cha của hộp cát khi hộp cát có tệp.

Bác sau khi đọc mã: `shift_upper` với số âm (`div_rem_facts` đòi `a ≥ 0`, `b ≥ 1`), `assign_copy(x, x, c)` (`env.rs` rẽ sang `shift`), ép kiểu sai độ rộng, lời gọi và `ret` sai kiểu trong thông dịch GLIR (`verify.rs` chặn: G0302, G0305), chỉ số trong `successors` trùng đích (giữ nguyên bản trùng). Từ chối oan còn lại, chưa sửa: `⌥ x {}` với `x: !` đòi `_`.

### FB-PATX-1..2 (2026-12-23) — mẫu khoảng `u128` và vét cạn xuyên tham chiếu lồng

Nguồn: Gemini (n24), kiến trúc sư tái hiện.

1. **Nhận sai:** `2^127u128..='z'` hoặc `..=5i32` xanh ở `gritc check`: cận đầu vượt `i128::MAX` làm bộ kiểm thoát trước khi xét cận cuối. Với `'z'` bộ canh IR từ chối (E1101) nên không sinh binary; với `5i32` chương trình chạy với cận 5. Nay E0301.
2. **Từ chối oan:** `⌥` đã đủ nhánh vẫn E0305 khi `&T` nằm trong tuple, enum hoặc struct (`(&E, bool)`, `Option<&(u32, u32)>`): vét cạn coi `&T` là miền vô hạn dù bộ kiểm kiểu và bước hạ đã cho khớp xuyên tham chiếu một tầng (ADR-040). Oracle `match_oracle_composite` nay sinh cả `&T` lồng; tắt bản sửa thì đỏ.

Bác sau khi đọc mã (n23): `Env::leq`, `join` và `assign` trên biến thiếu ở một phía không tới được, vì mọi môi trường của một thân hàm sinh từ cùng một lần khai báo (`analysis.rs`, `init`); quên nguyên tử luôn đi kèm quên biến (`forget_local`). Bác (n24): hai `..` trong một mẫu bị bộ phân tích cú pháp chặn (E0101).

### FB-EXPX-1..6 (2026-12-23) — kiểm kiểu biểu thức và phân tích cú pháp

Nguồn: Gemini (n25, n26), kiến trúc sư tái hiện. Không lỗi nào làm chương trình chạy sai bộ nhớ; bốn lỗi đầu là nhận thừa.

1. Độ dài mảng nhận mọi kiểu nguyên: `[0u8; 200u8 + 100u8]` dài 300, `[u8; N]` với `N: i32`. Nay chỉ nhận `usize` hoặc literal không hậu tố, như chỉ số mảng (E0301).
2. `1i32 + (⎇ c { ⏎ 0; } ⇝ { ⏎ 0; })` được nhận: kiểu gợi ý của ngữ cảnh che mất `!` (trái ADR-018 §3.2). Nay E0301.
3. FB-PARSE-1 còn hở: `as`, `.`, `(`, `[`, `?`, `..`, `..=` đứng sau thân khối của lượng từ áp lên cả lượng từ. Nay E0101.
4. `S<>` được nhận và mất dấu trong AST. Nay E0101, theo ngữ pháp `type_args`.
5. **Từ chối oan:** `⟳ ⋈ …` không điều kiện, không `↓` bị E0101 dù ngữ pháp cho phép.
6. Báo lỗi: mẫu có hai `..` trỏ nhầm phần tử đầu; ghi chú `///` lạc chỗ nuốt luôn câu lệnh sau nó.

Bác hoặc đã biết: `x ∈ 0..n` không ngoặc theo đúng độ ưu tiên trong ngữ pháp và bị E0301; literal ngoài phạm vi có E0601; hậu tố lạ có E0101; `==` trên struct chứa `f64` có E0311; `Secret::declassify` làm giá trị hàm có E0313; gán tham chiếu qua lời gọi vẫn cảnh báo S202 (n27, bốn dạng đã thử); luồng điều khiển và xuyên hàm là giới hạn đã ghi của S202. `&W<NoMark>` với `W<T: Mark>` chỉ bị kiểm lúc dựng giá trị, không ở chỗ nhắc kiểu: không dựng được giá trị vi phạm nên không sửa.

### FB-TRTX-1..3 (2026-12-23) — ràng buộc trait bị quên: ba từ chối oan

Nguồn: Gemini (n28, n30), kiến trúc sư tái hiện. Không lỗi nào nhận sai chương trình.

1. `T: Copy` của hàm không có hiệu lực trong `⊳`/`⊲`: bước hạ hợp đồng tra ràng buộc bằng nút của hợp đồng thay vì của hàm, nên dùng `x` hai lần bị E0401.
2. Kiểu bọc từ bốn tầng (`W<W<W<W<P>>>>`) hoặc tuple tám tầng mất `Copy` và `Eq` (E0401, E0301): độ lồng kiểu bị tính vào hạn mức 8 của việc tìm impl, mỗi tầng tính hai lần. Nay chỉ tính số impl đi qua.
3. `⊐<T: A> B for T` không cho `U: B` khi hàm khai `U: A` (E0309), dù lời gọi phương thức `u.b()` cùng chỗ đã nhận.

Bác sau khi chạy thử: tham số impl không có trong kiểu đầu đề bị E0311; biến suy luận còn sót bị E0301; `Cell<Arena>`, `Owned<…>`, `Vec<…>` không qua được `spawn` (E0501); `spawn` và phương thức intrinsic không làm giá trị hàm được (E0313); `⎇ … ⇝ ⎇ …` thiếu nhánh cuối bị E0301; kiểu đệ quy qua `Vec` chạy đúng ở cả hai backend; `Drop::drop` khai `! ∅` nên drop ngầm không mang hiệu ứng; không có thao tác chờ luồng con nên không có deadlock kiểu "chờ trong khoá".

### FB-COLX-1..5 (2026-12-23) — thu thập khai báo và kiểu trong thân hàm

Nguồn: Gemini (n31, n32, n33), kiến trúc sư tái hiện. Không lỗi nào tạo tham chiếu treo: chữ ký bị đọc sai giống nhau ở nơi gọi và trong thân.

1. **Hiểu sai:** `≡ Sw<'a, 'b> ≔ (&'b u32, &'a u32)` ở chữ ký bị đọc là `(&'a, &'b)`: `x.0` được trả ra làm `&'a u32`, còn chương trình viết đúng bị E0404. Tương tự khi bí danh đảo tham số kiểu mang tham chiếu, hoặc `≡ St<'a> ≔ &'static u32`. Nay E0315 (đầu đề impl: E0311), cùng luật với bí danh che lifetime.
2. **ICE:** bí danh che lifetime trong trường của enum làm bộ kiểm mượn báo E9901. Nay E0315 tại khai báo, struct cũng vậy.
3. **ICE:** `ph()` với `ƒ ph<T>()` không suy ra được `T` tới bước hạ mới bị chặn (E9901). Nay E0301.
4. **Từ chối oan:** `x: T ≔ e` và `x ← e` với `e` phân kỳ không làm khối phân kỳ (E0301), trong khi `x ≔ e` thì có.
5. `#level` viết hai lần hoặc thừa đối số bị bỏ qua im lặng, lấy số đầu. Nay coi như không có cấp ⇒ E0502 khi dùng khoá.

Bác sau khi chạy thử: ghi chú không che lỗi khi vượt trần 200; hợp đồng của impl phải trùng trait (E0901, E0902); hiệu ứng impl rộng hơn trait có E0802; `⊲` nhắc tham số đã gán lại có E0902; `Cap` trong kiểu hàm bị E0310 theo hướng bảo thủ; lifetime của `⊐<'a> S` không có trong đầu đề vẫn được kiểm đúng (E0404). `main ⊳ …` không được kiểm: đang chờ quyết định, đã ghi.

Đọc thêm (n31 mục 6, n34, n35, n36, n37), không có lỗi soundness mới:

- Vị từ trên `&W` với `W` chứa `&!bool`: năm cách ghi qua `w.p` giữa hai lần gọi đều giữ kiểm `⊳` lúc chạy, chương trình sai bị abort.
- `Secret`: `s ← rot(s)` và `p ← P { a: p.a, … }` giữ đúng giá trị; move riêng trường có `Drop` thì trường `Secret` còn lại vẫn có lệnh drop trong MIR sau khai triển.
- `S { A }` với trường trùng tên biến thể: khớp như `S { A: A }`, không ICE.
- json và std: không tìm thấy lỗi.

### FB-FNTRAIT-1 (2026-12-23) — kiểu hàm nhắc `Self` trong chữ ký trait làm mất vùng

**ÂM TÍNH GIẢ, con trỏ treo.** Nguồn: Gemini (n38 mục 1), kiến trúc sư tái hiện. `⊏ Pr { ƒ produce() → ƒ(&i32) → Self ! ∅ ! ∅; }` cài cho `Rf<'a>` trả `mk`; hàm tổng quát `leak<T: Pr>` gọi `T::produce()(&x)` với `x` cục bộ và trả kết quả: `gritc` báo xanh, bộ chạy báo đọc ô đã chết. Trong thân tổng quát `Self` không mang vùng nên không có gì để kiểm, còn ở `⊐` luật ADR-023 §14 không được áp. Nay áp §14 cho từng kiểu hàm trong chữ ký trait tại mỗi hàm của impl, và từ chối (E0404) khi `Self` có từ hai vùng trong kiểu hàm đó. Hồi quy `tests/fail/E0404_fntrait_*.gt` (3), đối chứng `tests/pass/fntrait_no_own_reference.gt`.

### FB-IMPLREP-1 (2026-12-23) — impl lặp tham số kiểu trong đầu đề

**ÂM TÍNH GIẢ, con trỏ treo.** Tìm ra khi soát chỗ lân cận của FB-FNTRAIT-1. `⊐<T> Sw for (T, T)` được tráo hai phần tử; `go<U: Sw>(u)` gọi với `(&z, &y)` thì việc chọn impl xoá vùng nên quan hệ "hai tham chiếu cùng vùng" mất, kết quả `r.0` mượn từ `y` mà M6 nghĩ là từ `z`. Đầu đề impl có lifetime đã bị cấm lặp vùng (E0311), tham số kiểu thì không. Nay tại mỗi lời gọi, tham số kiểu có ràng buộc được đáp ứng bởi impl lặp tham số (trực tiếp hoặc sau ràng buộc của impl khác) thì mọi vùng trong kiểu thế vào được đồng nhất. Lời gọi qua giá trị hàm đã bảo thủ sẵn. Hồi quy `tests/fail/E0404_implrep_*.gt` (4), đối chứng `tests/pass/implrep_same_region_and_linear_header.gt`. Oracle động thêm bộ tổ hợp impl × thân × đường gọi (`trait_impls_reached_through_generic_functions_agree_with_the_oracle`).

### FB-FNTRAIT-2..4 (2026-12-23) — ba chỗ sai nhỏ, không chỗ nào nhận chương trình gây lỗi bộ nhớ

2. `⊐<'a> Drop for Gd<'a> { ƒ drop(&!self) → () … }` bị E0311 oan, trong khi bỏ `→ ()` thì qua.
3. `r ← &!*r` rồi ghi `*r` bị E0406/E0403 oan: khoản mượn mới được thêm sau khi diệt khoản cũ. Nay vế phải trước, vế trái sau, như NLL của Rust; sửa cả bộ đối chiếu Polonius.
4. `\ifđúng` được nhận như `\if đúng`. Nay E0101.

### FB-RIGZ-1..5 (2026-12-23) — `rig` bỏ qua im lặng

Nguồn: Gemini (n43), kiến trúc sư tái hiện.

1. `rig test`/`rig fmt --check` không thấy `.gt` trong thư mục con là liên kết tượng trưng: "0 test", thoát 0. Nay mã 11; liên kết vòng dừng ở độ sâu 32.
2. `rig new` với `GRIT_STD` tương đối luôn hỏng (đường dẫn bị tính từ thư mục gói mới).
3. `rig test --auto` coi `x / (…)` trong `⊳` là lời gọi hàm nên phản ví dụ thật bị xếp vào "mơ hồ" và thoát 0.
4. Cờ và đối số mà lệnh không dùng bị bỏ qua (`rig test --auto --deny-yellow` vẫn qua khi có cảnh báo; `rig clean x`). Nay `--auto` áp `--deny-yellow`, còn lại mã 12.
5. `rig fmt --check` có thể hạ mã thoát từ mã lỗi cao hơn xuống 1.

Bác: `write_file` đi theo liên kết `rig.lock` ra ngoài gói là chủ ý (FB-RIGX, có test); liên kết do người dùng tạo.

Bác hoặc đã biết (n38–n42): `x.consume(x.n)` bị E0401 là quyết định V4-22 (có mẫu khoá); thứ tự trường ADT, lifetime tráo qua ADT nhiều lifetime (vùng của ADT được gộp nên đã E0404); `Drop` tổng quát bị E0313; `&T == &T` và ghép kiểu lạ bị E0301.

### FB-GUARDX5-1..4 (2026-12-23) — IR ngoài phạm vi codegen mà Guard vẫn nhận

Nguồn: Gemini (n44). Codegen không sinh các dạng này; Guard là lớp chặn độc lập nên vẫn phải từ chối. (1) Đích gọi là hằng không phải hàm (`@static.x`, `null`, `poison`, GEP hằng). (2) Metadata gắn trên hàm hoặc biến toàn cục (`!absolute_symbol`, `!prof`). (3) `addrspace(N)` và `addrspacecast` trong thân hàm. (4) Hàm nhận số đối số tuỳ ý. Chưa làm: Guard chỉ so TÊN hàm runtime, chưa so chữ ký của khai báo `gritrt_*`. Giữ nguyên theo quyết định cũ: GEP `inbounds`/`nuw` (G8′, FB-9) và danh sách ba khoá chèn lời gọi (GUARDX2-5).

### FB-DRVY-1..3 (2026-12-23) — mã thoát và lỗi IO của `gritc`

Nguồn: Gemini (n46), kiến trúc sư tái hiện 1 và 2.

1. Không ghi được tệp ra hoặc không có `cc` bị báo mã 2 (ICE), và trên Linux nói nhầm `link.exe`. `docs/spec/FREEZE.md` ghi 3 cho lỗi IO. Trình liên kết chạy được mà thất bại vẫn là 2.
2. `gritc fmt` ghi tệp khi cả hai lượt `check` cùng ICE. Nay từ chối, mã 2.
3. Không đọc được tệp kết quả của `main` bị báo là `main` trả `()`. Nay là lỗi nội bộ. Chỉ đọc mã, chưa có test tái hiện.

Bác (n45, n47): `GRITRT_FAULT` và `GRITRT_RESULT_FILE` có trong bản phát hành là hành vi đã ghi (chỉ dẫn tới abort hoặc ghi giá trị `main`); `(true) ≔ b`, `⋈` trước `↓`, `P { x }` là E0101 ngay từ đầu; `-(1i32.ab())` và `-1i32.ab()` cùng nghĩa; ký tự thoát giữ nguyên bản gốc.

### FB-LSPZ-1..3 (2026-12-23) — LSP lệch `gritc check`

Nguồn: Gemini (n48), kiến trúc sư tái hiện cả ba. (1) Hai tệp cùng tên module (`my-util.gt` và `my_util.gt`, hoặc tệp trùng tên module của `std`): `gritc check` và `rig` từ chối, còn LSP bỏ một tệp rồi báo sạch. Nay đưa cả hai cho bộ kiểm nên ra E9901. (2) Tài liệu mở không phải `.gt` cùng thư mục bị coi là mã nguồn. (3) Tới định nghĩa trong tệp có tên khác tên module, hoặc trong tệp chưa lưu, trả về rỗng. Bác: `std = false` không phải cú pháp của `rig.toml` (phụ thuộc là bảng có `path`). Còn lại: lưu `rig.toml` không làm các tệp đang mở được kiểm lại cho tới lần sửa kế tiếp.

### FB-INVX-1..2 (2026-12-23) — bộ kiểm bất biến độc lập (`gt-invcheck`, mặc định tắt)

Nguồn: Gemini (n49). (1) Ứng viên đồng dư modulo `m` hỏi kernel `m - 1` lần mà không xem ngân sách. (2) Kết quả của phép có kiểm vẫn được coi là `a + b` sau khi bị ghi qua tham chiếu. Bộ hạ bậc hiện không mượn ô tạm này nên chỉ dựng lại được bằng MIR viết tay; bộ kiểm độc lập không được dựa vào điều đó.

### FB-LOWX-1 (2026-12-23) — `main` trả tổng hợp lớn không dựng được bằng LLVM

Nguồn: Codex (XRC-LOW). `ƒ main() → [i64; 1025]` qua `check` nhưng `build` ra E1101 ở cả ba hồ sơ: điểm vào không truyền ô đích ẩn của quy ước trả gián tiếp (V4-38d). Guard chặn nên không sinh tệp chạy sai.

### FB-IDXP-1 (2026-12-24) — mượn một phần của giá trị không phải biến bị coi là move

Nguồn: kiến trúc sư, khi thử enum có `i128` trong `■`. `&T[0]` (`■ T` có phần tử không Copy), `T[0].v`, `&f()[1]`, `f()[1].v`, `f()[1].m()` bị E0407 oan; `■` là struct chứa `Atomic` qua `check` nhưng `F.a.store(…)` không dựng được. Gốc: bộ hạ MIR move phần tử ra một ô tạm riêng rồi mới mượn. Nay `X[i]`/`X.f` luôn là chỗ trong ô tạm chứa cả `X` (sống hết câu lệnh, hoặc hết khối với `x ≔ &f()[i]`), nên mọi phần được huỷ theo thứ tự khai báo như Rust. Vẫn chặn: move `T[0]` ra khỏi `■` (E0407), `&!T[0]` (E0308), trả `&f()[i]` ra khỏi hàm (E0404). `b ≔ A` với `■ A` không Copy: xem FB-STM-1.

### FB-STM-1 (2026-12-24) — move giá trị không Copy ra khỏi `■` được chấp nhận

Nguồn: kiến trúc sư, khi rà phần còn lại của FB-IDXP-1. BỎ SÓT: với `■ S: Tok` (không Copy), `eat(S); eat(S)`, `d ≔ S`, `eat(P.a)`, mẫu gắn payload theo giá trị và `■` làm giá trị của một nhánh `⎇` đều qua `check`. Một giá trị bị dùng hai lần, `Drop` chạy hai lần, và `Secret` bị nhân đôi. Không thấy đường tới hỏng bộ nhớ: kiểu chứa con trỏ thô không `Sync` nên không đặt được trong `■` (E0501; đã thử `Owned` và struct chứa `Owned`). Gốc: MIR đọc `■` bằng cùng hằng `Const::Item` với `□` (mỗi lần dùng một giá trị mới) nên bộ kiểm mượn không thấy move. Nay `gt-borrowck` báo E0407; chỉ còn dạng ô tạm gán một lần rồi mượn hoặc đọc phần `Copy` là được, như Rust (E0507). Mẫu cũ `glir_static_array.gt` tự nó move `■ PT` nên khai thêm `Copy` cho `P`.

### FB-ENUMW-1 (2026-12-24) — enum có payload `i128`/`u128` qua `check` nhưng LLVM từ chối dựng

Nguồn: Codex (XRC-LOW2). `Option<i128>`, `⊔ E { A(i128), … }` ra E1101 ở cả ba hồ sơ vì mảng ô `i64` chỉ có căn lề 8, đường GLIR cũng vậy; không sinh tệp chạy sai. Nay ba nơi tính bố trí (`gt-layout`, codegen LLVM, `gt-glirgen`) dùng chung `gt_layout::EnumPayload`: biến thể cần căn 16 thì payload là `[k × i128]` ở byte 16, còn lại giữ nguyên `[k × i64]` ở byte 8 nên IR của enum cũ không đổi. Đối chiếu bằng `TargetData` của LLVM, ba mẫu `enumw_*` trên ba hồ sơ và ba đường GLIR, và bộ sinh refgen có enum `i128`.

## FB-OPTCOPY-1 — Copy có điều kiện và lỗi build khi gọi unwrap (2026-12-24, đã sửa)

- Trước `84b57e71`, prelude thiếu impl Copy cho Option và Result. Mẫu `tests/pass/option_result_copy.gt` ở `4df4fbb4` bị E0311 (trường struct) và E0309 (lặp phần tử mảng). Xem thêm FB-6 về E0902.
- Sau khi thêm hai impl, `gritc check` nhận mẫu trên. Bảy mẫu âm vẫn có đúng một E0401 mỗi mẫu. Truyền `Option<Secret<T>>` vào hàm đòi Copy vẫn bị E0309 dù `T: Copy`. Không sửa luật Copy.
- **Nguyên nhân.** Khi đối số trở thành Copy, M7 có thể chèn lời gọi kiểm tiền điều kiện lúc chạy. M4 bỏ qua callee prelude và danh sách symbol kỳ vọng chỉ xét hợp đồng prelude không generic. Vì vậy Guard chặn thân `Option<T0>::unwrap⊳0` đã đơn hình hoá.
- **Sửa ở `1c3d94b8`.** M4 thu thập riêng các lời gọi hợp đồng prelude generic đã thế kiểu cụ thể, khử trùng và tính chung trần E0317. LLVM chỉ cho phép symbol thân Pre/Post tương ứng. GLIR ánh xạ chữ ký sang node thân hợp đồng. Giữ nguyên Guard và bảng instance hàm của M8.
- **Hồi quy.** `prelude_lowered` kiểm hàm generic, impl trait, hằng, static, Option lồng và loại symbol thừa. `None` dừng ở tiền điều kiện với mã 70 trên thông dịch và LLVM dev, release, release-o2. Mẫu E0902 dùng struct không Copy để tiếp tục kiểm trường hợp không thể gọi hợp đồng lúc chạy.

### FB-IFTMP-1 (2026-12-24) — ô tạm của điều kiện `⎇` sống qua cả thân nhánh

Nguồn: kiến trúc sư, bộ sinh thứ tự huỷ có mô hình riêng. `⎇ f().x > 0 { … }` huỷ kết quả của `f()` SAU thân nhánh, trong khi điều kiện `⟳` và vế phải của `∧ ∨ ⇒` huỷ trước khi rẽ. Hệ quả: khoản mượn do ô tạm có `Drop` giữ kéo sang thân nhánh, nên chương trình đúng bị E0403/E0406 oan; tài nguyên và `Secret` trong ô tạm sống lâu hơn cần. Không nhận chương trình sai: M6 và hai backend dùng cùng một MIR. Quyết định (kiến trúc sư, 2026-12-24): huỷ trước khi rẽ, như Rust. Điều kiện không có ô tạm cần drop giữ nguyên MIR cũ. Test: `tests/pass/if_condition_temporary_scope.gt`, `glirgen_statics.rs::an_if_condition_drops_its_temporaries_before_the_branch_iftmp`. Bộ sinh: 240 chương trình trước bản sửa chỉ lệch mô hình ở đúng điểm này; sau bản sửa khớp 60/60 chương trình (dev và release-o2).

## FB-REBOR-1 — `&!` tái mượn NGẦM qua `&` chia sẻ được nhận (2026-12-24, đã sửa)
- **Mức:** soundness. `check` xanh, hai `&!` cùng sống trỏ một biến; quan sát được lúc chạy (`*x` vừa ghi 1 đọc ra 2).
- **Tái hiện:** `ƒ h(s: &&!u64, k: &&!u64) { w(*s, *k) }` với `w(x: &!u64, y: &!u64)`, gọi `h(&d, &d)`. Cũng lọt qua lát `s[0]`, trường struct/tuple sau `&`, binding của `⌥` trên `&E`, ép `&![T; N]` → `&![T]`, hàm generic, con trỏ hàm, `v[0]`/`v.as_slice()[0]`.
- **Nguyên nhân:** quyền ghi chỉ được M4 kiểm ở ba chỗ viết tường minh (gán, `&!`, người nhận `&!self`). Tái mượn ngầm do M5 chèn (ADR-023 §0.1) không qua chỗ nào, M6 không kiểm quyền ghi. Bộ sinh `unique_path_oracle` chỉ sinh dạng tường minh.
- **Sửa (M6, `check_unique_through_shared`):** mọi `Ref(Unique)` và mọi phép ghi trong MIR có chỗ đi qua `Deref` của `&T` ⇒ E0308. Con trỏ thô cắt đường.
- **Đã nới bộ sinh:** hai thao tác mới (đối số, `≔` có kiểu); tắt bản sửa thì oracle ĐỎ.
- Không mã nào trong corpus, `lib`, `apps`, `examples` dựa vào lỗ này.

### FB-SREF-1 (2026-12-24) — `&A` với `■ A` bị E0404 khi sống lâu hơn câu lệnh hoặc hàm

Nguồn: Codex soát lô `46af930c` (REVX-01). `■ A: u32 ≔ 7u32; ƒ get() → &'static u32 ! ∅ { &A }` bị từ chối, dù `docs/spec/semantics.md` §16 và `regions.md` cho phép. MIR đọc `■` vào một ô tạm rồi mượn ô đó; thông dịch, LLVM và GLIR đều coi ô tạm này là chính vùng nhớ của `■`, riêng bộ kiểm mượn thì không. Đây là từ chối oan, không nhận chương trình sai. Sửa: `static_places` (`gt-borrowck/src/check.rs`) bỏ qua khoản mượn trên ô tạm gán đúng một lần từ `■`, không bị ghi hay mượn `&!`; điều kiện này không rộng hơn `prescan` và `scan_alias`. Mẫu: `pass/static_ref_outlives_its_function`, và ba mẫu phải tiếp tục bị E0404: `const_ref_…`, `static_copy_ref_…`, `choice_of_statics_ref_…`.

### FB-PURX-1 (2026-12-24) — hợp đồng tự thay đổi trạng thái

Trước sửa, `⊲ A.fetch_add(1u32, AtomicOrdering::SeqCst) == 0u32` qua kiểm tra và có thể tăng A khi chạy hậu điều kiện. Hiệu ứng `∅` không loại trừ ghi qua tham chiếu chung. M7 cần xét cả lời gọi gián tiếp, hằng và hàm huỷ trước khi xoá hoặc chèn kiểm tra. Hồi quy trong `tests/fail/E0902_purx_*.gt`, đối chứng đọc và gọi thuần trong `tests/pass/purx_*.gt`.

### FB-PURX-2 (2026-12-24) — hợp đồng ghi biến của hàm bằng `←` hoặc `&!`

Nguồn: Codex rà độc lập (REVC-01) thấy `⋈ p(&!x)` được nhận dù `p` ghi vào `x`; mở rộng khi tái hiện. FB-PURX-1 chỉ xét ghi qua mutability bên trong. **Bảo đảm bị vi phạm:** ngoài việc đổi hành vi chương trình, `⊲ { v ← 5u32; result < v }` làm bộ chứng minh tin `result < v` với `v` là đối số CŨ: `f(v)` trả 4, nơi gọi tính `v - r - 1u32` với `v = 0`, `--checks=proven` xoá kiểm tra tràn và trả 4294967291, trong khi `--checks=all` (mặc định, và mọi hồ sơ release) abort đúng.

**Sửa:** `outside_write` (`gt-oblig/src/driver.rs`) báo E0902 khi hợp đồng gán hoặc mượn `&!` một biến không khai trong chính nó, hoặc khi `⋈` di chuyển biến đó. Biến khai trong hợp đồng vẫn ghi được. Hồi quy: mười mẫu `E0902_purx_{inv,pre,post}_*` (cả mười được nhận trước sửa), hai đối chứng `purx_local_writes`, `purx_reads_through_unique_reference`.

### FB-WIDEN-1 (2026-12-24) — bộ phân tích M7 không hội tụ, từ chối oan sau 7–17 giây

Nguồn: bộ sinh ngẫu nhiên so `all` với `proven`; một ca làm `gritc check` chạy hơn hai phút. Rút gọn: `⟳ i < n ↓ n - i { e ≔ u as u8; i ← i + 1usize; }` với `u: i32`. **Không phải lỗi soundness** (fail-closed), nhưng chương trình đúng bị E0702 và cả thân hàm mất mọi chứng minh M7.

**Nguyên nhân:** từ R9 §6b, phép hợp và widening làm chặt zone CŨ bằng khoảng. Widening ở đầu vòng bỏ một ràng buộc, lượt sau cạnh VÀO vòng lặp thêm lại nó với hằng lớn hơn, nên cận tăng mãi tới `MAX_BLOCK_STEPS`. **Sửa:** sau `TIGHT_VISITS` lần đổi của một khối, trạng thái cũ được giữ nguyên, chỉ trạng thái mới tới được làm chặt; mỗi ô zone chỉ nới ra. Hồi quy: `tests/pass/fixpoint_cast_in_loop.gt` (0,07 giây).

## FB-DEFREC-1 — thân mặc định đệ quy chưa ai gọi được nhận dù `↓` không giảm (2026-12-25, đã sửa)
- **Mức:** kiểm thiếu trên mã chết. `⊐<X> T for W<X> { }` với thân mặc định `ƒ down(&self, n) ↓ n { … self.down(n + 1) … }` và `main` rỗng qua `check` (đo trên main `c03e8636`); trait chưa có impl cũng vậy. Gọi cụ thể thì bị E0703, nên theo mã không có đường chạy nào tới được vòng không dừng (suy luận, không vét cạn).
- **Nguyên nhân:** cạnh "mẫu" của `own_head_target` được coi là gọi trực tiếp, nhưng M7 chỉ sinh nghĩa vụ giảm biến thể cho `Callee::Fn`.
- **Sửa:** cạnh đó là gián tiếp (E0703); tự đệ quy `self.m()` đổi thành gọi thẳng nên được kiểm `↓` (ADR-M8-17). Test: `gt-driver/tests/trait_default.rs`.

## FB-DEPTH32-1 — chuỗi struct sâu hơn 32 bị báo "chứa chính nó" (2026-12-25, chưa sửa, phần lõi)
- **Mức:** từ chối oan kèm thông báo sai. Không nhận chương trình sai.
- **Tái hiện:** 34 struct, `S0` chứa `S1`, …, `S32` chứa `S33`, không có đệ quy. Sinh bằng `python3 -c "print(''.join(f'▢ S{i} {{ a: S{i+1} }}\n' for i in range(33)) + '▢ S33 { v: u64 }\nƒ main() ! ∅ { }')"`.
- **Số đo:** `gritc check --edition=2`: chuỗi 32 `▢` (tính cả `▢` lá) và 33 `▢` xanh; 34 `▢` đỏ 1 lỗi E0301; 41 `▢` đỏ 8 lỗi E0301 ("kiểu `…::S0` chứa chính nó theo giá trị nên có kích thước vô hạn").
- **Vị trí nghi ngờ:** `gt-types/src/collect.rs::contains_itself_by_value`, `const DEPTH: usize = 32`: chạm trần được coi là vòng. Trần này đang chặn đệ quy đa hình (`▢ A<T> { x: A<Option<T>> }`), nên bản sửa phải giữ được ca đó (ví dụ chỉ coi là vòng khi cùng một ADT lặp lại trên đường đi, hoặc báo lỗi riêng "lồng quá sâu").

## FB-QUAD-1 — `check` chậm bậc hai theo số câu trong một hàm (2026-12-25, đã sửa phần câu gán nối tiếp 2026-12-26; phần nhiều vòng còn mở)
- **Mức:** hiệu năng. Phán quyết đúng.
- **Tái hiện:** `python3 -c "print('ƒ f(x: u64) ! ∅ { ' + ' '.join(f'a{i} ≔ x;' for i in range(4000)) + ' }\nƒ main() ! ∅ { }')"`.
- **Số đo (release, `gritc check --edition=2`):** 1000 câu 1,4 s; 2000 câu 4,4 s; 4000 câu 18,4 s; 8000 câu quá 60 s. Bộ nhớ dưới 110 MB.
- **Vị trí nghi ngờ:** `gt-oblig/src/analysis.rs::Ctx::purge` (gọi từ `forget_local` và `assign_local`): mỗi lần gán duyệt toàn bộ `st.defs` và `st.facts`, mỗi phần tử lại dựng một `Vec` local. Lấy mẫu bằng `gdb` hai lần đều rơi vào đây.
- **Thêm (2026-12-26):** nhiều vòng nối tiếp trong một hàm cũng chậm hơn tuyến tính, kể cả `for` (không qua phần tính dừng): `⟳ i in 0u64..n { s ← s +% i; }` lặp 40 lần 0,6 s, 80 lần 1,8 s, 160 lần 7,1 s. `callgrind` ở 80 vòng: `memcpy` 35%, `gt_oblig::env::Env::reduce` 29%. Nhóm 800 hàm gọi vòng tròn chỉ 0,65 s (tuyến tính).
- **Sửa (câu gán nối tiếp):** `purge` dựng lại danh sách local của MỌI định nghĩa ở MỖI phép gán. Nay mỗi định nghĩa nhớ local nó nhắc, `Defs` đếm local nào đang được nhắc và bỏ qua phép duyệt khi không ai nhắc. Release, `--edition=2`: 4.000 câu 16,5 s → 0,7 s; 8.000 câu 67 s → 1,4 s. Test `gt-driver/tests/dos_limits.rs::a_function_with_thousands_of_statements_is_checked_quickly_fb_quad_1` (đỏ trước).
- **Còn mở:** (a) biến bị NHIỀU định nghĩa nhắc rồi gán lại vẫn duyệt cả bảng; (b) hàm nhiều vòng nối tiếp (160 vòng 7 s): gộp, chép và thu gọn `Env` ở mỗi khối, cần đổi cách lưu trạng thái.

## FB-GATE-1 — một ghi chú/cảnh báo ở tầng trước làm MIR, mượn và nghĩa vụ bị bỏ qua (2026-12-26, đã sửa, tiềm ẩn)
- **Mức:** soundness, nhưng CHƯA chạm được trên main: lexer, parser, resolve và kiểm kiểu chưa phát ghi chú hay cảnh báo nào.
- **Tái hiện:** thêm một ghi chú ở tầng kiểu (bản thử `N0301`) thì chương trình dùng-sau-khi-move được báo `green`.
- **Gốc:** các cổng hỏi "có chẩn đoán nào không" thay vì "có lỗi ĐỎ không" (`gt-mir`, `gt-borrowck`, `gt-oblig/driver.rs`, `gt-types` lib.rs và check/mod.rs).
- **Test:** `gt-borrowck/tests/diag_gate.rs`, `gt-oblig/tests/diag_gate.rs`. Ba cổng trong `gt-types` chưa có test riêng (không chèn được từ ngoài).

## FB-GLUE-1 — `check` xanh nhưng `run`/`build` lỗi nội bộ khi instance generic vượt trần drop glue (2026-12-26, đã sửa)
- **Mức:** chẩn đoán sai chỗ (mã 2). Không nhận sai.
- **Tái hiện:** `tests/fail/E0318_generic_instance_glue.gt`.
- **Gốc:** trần `MAX_GLUE_NODES` (gt-types/db.rs) áp trên kiểu cụ thể, nhưng `check` chỉ dựng glue cho thân đa hình.
- **Sửa:** `gt-dataflow` kiểm thêm từng instance; trần nâng 100.000 → 150.000 để giữ kiểu cần 131.000 nút mà bản chưa có trần vẫn chạy.
- **Còn lại:** kiểu cần 262.000 nút trở lên trước đây dựng được (46 s, 1,3 GB) nay bị từ chối E0318. Chủ ý: chi phí LLVM tăng quá tuyến tính.

## FB-WILD-1 — `⌥` chỉ toàn biến trên biến thể tải lớn bị bác oan E0305 "mẫu quá lớn" (2026-12-26, đã sửa)
- **Mức:** bác oan.
- **Tái hiện:** `⊔ E { A(S, S), C }` với `S` gồm nhiều tuple `bool` lồng nhau; `⌥ e { E::A(x, y) ↦ {}, E::C ↦ {}, }`.
- **Gốc:** `gt-types/src/exhaust.rs` tách cả những cột toàn `_` theo hàm tạo, nổ theo cấp số nhân tới trần ngân sách.
- **Sửa:** có một hàng toàn `_` thì dừng ngay. Test: `gt-types/tests/match_exhaustive.rs`, `gt-driver/tests/dos_limits.rs`.
- **Hai kỳ vọng đổi:** chương trình V4-39c và V3-28 có nhánh bắt-mọi-thứ nên thật sự vét cạn; nay phải xanh (chuyển sang `tests/limits/`). Trần giữ nguyên, được canh bằng `tests/fail/E0305_exhaust_{node_budget,depth_cap}.gt` và hai test `dos_limits` viết lại.
- **Còn lại:** cột toàn `_` khi không hàng nào toàn `_` vẫn được tách (ví dụ nhánh `(true, _, …)`), vẫn có thể chạm trần.

## FB-COPYFIELD-1 — chép trường struct vào biến rồi so sánh thì mất sự kiện (2026-12-26, chưa sửa, phần lõi)
- **Mức:** thiếu đầy đủ (giữ kiểm lúc chạy, hoặc E0702 oan). Không nhận sai.
- **Tái hiện:** `▢ Nd { l: u64 }`, `⊐ Copy for Nd { }`, `ƒ h(d: Nd, i: u64) → u64 ! ∅ { l ≔ d.l; ⎇ l > i { l - i - 1u64 } ⇝ { 0u64 } }`: hai ghi chú N0601 (không chứng minh được không tràn).
- **So sánh:** thay `d: Nd` bằng `a: u64` (`l ≔ a`) thì không còn ghi chú. So thẳng `d.l > i`, hoặc lấy từ phần tử lát `t[i].l`, cũng chứng minh được.
- **Hệ quả cho tính dừng:** `↓ n - i` với `l ≔ d.l; ⎇ l > i ∧ l <= n { i ← l; }` bị E0702, cả trong vòng lẫn đệ quy. Có ở `a5053bd7`.
- **Vị trí nghi ngờ:** `gt-oblig/src/analysis.rs`, chỗ định nghĩa `l = biến trường` (chưa soi mã).

## FB-QUAD-2 — `check` chậm bậc hai theo số hàm, số impl và cỡ drop glue (2026-12-26, đã sửa một phần)
- **Mức:** hiệu năng. Phán quyết đúng.
- **Đã sửa** (release, `gritc check --edition=2`, chương trình sinh; trước → sau):
  - Drop glue dựng lại nguyên cây ở mỗi chỗ drop: 500 hàm nhận một struct lồng 16 tầng 5–6 s → 0,2 s; 2.000 hàm 25 s → 0,2 s.
  - Duyệt cả bảng ở mỗi hàm (`Ctx::new` lập `vec_ops`/`len_callee`, `sig_by_node`, `fn_params`, `scope_of`, instance theo hàm): 8.000 hàm 2,4 s → 1,0 s; 8.000 hàm gọi nối 3,7 s → 1,2 s.
  - Kiểm chồng lấn chép hai impl cho MỌI cặp: 8.000 impl 8,8 s → 1,4 s.
  - Test chống lùi (đếm số lần làm, không đo đồng hồ): `gt-dataflow/tests/scaling.rs`, `gt-types/tests/node_index.rs`.
- **Còn mở** (một hàm rất lớn; gói thật trong kho chậm nhất 2 s nên chưa gặp):
  - Trạng thái dataflow chép ở mỗi khối (`Env`, `Defs`, tập local): 2.000 khoản `drop` trong một hàm 13 s, 2.000 cặp `&` 6 s, 8.000 lời gọi phương thức 12 s. Muốn hết cần cấu trúc chia sẻ (persistent) hoặc bỏ local đã chết.
  - `⌥` trên enum rất nhiều biến thể có tải: 2.000 biến thể 5,6 s, 8.000 52 s (`Env::reduce`, chép `Env`).
  - Kiểm chồng lấn vẫn so mọi cặp impl (rẻ); tra phương thức duyệt mọi impl ở mỗi lời gọi.
  - Gói thật tốn nhất ở hằng số: `apps/logstat` 2 s, phần lớn trong `gt-oblig/src/env.rs::Env::reduce`.

## FB-CHARLOOP-1 — `⟳ c in 'a'..='z'` làm compiler ICE (2026-12-26, đã sửa)
- **Phát hiện:** rà việc đã duyệt mà chưa làm. M4 nhận range `char` làm đối tượng for-in (`semantics.md` §20-§21), M5 báo E9901 "lặp trên range không phải số nguyên chưa hỗ trợ ở M5". Fail-closed, không chấp nhận sai.
- **Sửa:** M5 đếm bằng `u32` rồi ép lại `char`, bước đếm nhảy 0xD7FF → 0xE000. Ép MIR `u32 → char` mới (codegen LLVM, glirgen) chỉ M5 sinh; `u32 as char` trong mã người dùng vẫn E0301. Vòng vẫn dừng theo cấu trúc: biến đếm tăng ngặt và không vượt cận trên.
- **Test:** `gt-driver/tests/for_char_range.rs` (đỏ E9901 trước sửa; mô hình là range `char` của Rust, gồm hai phía khoảng surrogate và 60 range ngẫu nhiên; thông dịch và exe ba hồ sơ), `tests/pass/for_char_range.gt`.

## FB-MONO-SIZE-1 — đệ quy đa hình nhân đôi kiểu làm compiler cạn bộ nhớ (2026-12-26, đã sửa)
- **Triệu chứng:** `ƒ f<T>(x: &T) ! {div} { f(&(x, x)); }` làm `gritc check` cạn bộ nhớ (hơn 8 GB) thay vì E0312. Ngưỡng E0312 chỉ đo độ lồng (64), mà cỡ kiểu là 2^độ-lồng.
- **Sửa:** trần 100 000 nút kiểu cho mỗi đối số instance (`gt-types/mono.rs`), cùng mã E0312; trần 2 000 000 nút cho TỔNG mọi instance, mã E0317 (mỗi đối số dưới trần nhưng hàng nghìn instance cộng lại từng cạn 5,7 GB). Chương trình xanh lớn nhất trong kho: 25 nút mỗi đối số, 188 419 nút tổng.
- **Test:** `tests/fail/E0312_type_doubling.gt`, `tests/fail/E0317_large_types_many_instances.gt`, `tests/fail/E0312_wide_tuple_of_large.gt` (đọc chéo tìm ra: phải đo cỡ TRƯỚC khi thế).
- **Không cần generic (sửa ở lô sau):** `a1 ≔ (a0, a0); …` trong MỘT hàm cũng làm bộ kiểm kiểu cạn bộ nhớ (kiểu lưu dạng cây, không chia sẻ nút). Sửa: trần 100 000 nút cho kiểu của mỗi biểu thức, mã E0312, đo qua biến suy diễn mà không dựng kiểu (`gt-types/check/expr.rs`, `infer.rs`). Test: `gt-driver/tests/local_type_size.rs`, `tests/fail/E0312_local_type_doubling.gt`.
- **Còn lại (chưa sửa):** chuỗi bí danh `≡ A(i+1) ≔ (A(i), A(i))` 40 tầng vẫn làm `check` cạn bộ nhớ lúc khai triển bí danh. Trần tính theo TỪNG biểu thức, không theo tổng: một kiểu ngay dưới trần (65 535 nút) rồi 1 000 dòng `u ≔ &a15` vẫn làm `check` cạn hơn 5 GB (đọc chéo đo; có từ trước bản sửa).

## FB-INTERPGEN-1 — thông dịch ICE E9901 khi hợp đồng của hàm generic gọi phương thức trait (2026-12-26, đã sửa)
- **Mức:** fail-closed (ICE, mã thoát 2). `check` xanh, `run --backend=llvm` đúng. Không nhận sai.
- **Tái hiện:** `ƒ need<T: S>(e: &T) → u32 ! ∅ ⊳ e.ok() { 1u32 }` rồi `need(&w)`, chạy `--backend=interpreter`.
- **Gốc:** kiểm lúc chạy là lời gọi tới thân hợp đồng (nút riêng); `gt-mir/src/interp.rs` tra tham số kiểu theo nút đó nên được danh sách rỗng và không thế được `T`. LLVM tra theo `sig_node`.
- **Sửa:** thông dịch cũng tra theo `sig_node`. Cùng gốc: hợp đồng tạo giá trị cần huỷ có chứa `T` báo "drop glue của kiểu chưa cụ thể". Test: `gt-driver/tests/interp_contract_generics.rs`.

## FB-POSTGEN-1 — `⊲` trên phương thức của impl generic không dựng được bằng LLVM (2026-12-26, đã sửa)
- **Mức:** fail-closed. `check` xanh, `run`/`build` (LLVM, `--checks=all`) báo "số đối số kiểu (0) không khớp số tham số (1)". `--checks=proven` và thông dịch vẫn chạy. Không nhận sai.
- **Tái hiện:** `⊐<T> H<T> { ƒ g(&self) → u32 ! ∅ ⊲ result == 1u32 { 1u32 } }` rồi gọi `h.g()`.
- **Gốc:** `gt-oblig/src/driver.rs` (`identity_generics`) chỉ lấy tham số kiểu của chữ ký hàm tự do, bỏ tham số của impl.
- **Sửa:** dùng `TypeDb::fn_params`. Test: `gt-driver/tests/interp_contract_generics.rs`.

## FB-WIN-PREFLIGHT-1 — windows-core đỏ một lần ở tools/test_preflight.py (2026-12-26, CHƯA RÕ NGUYÊN NHÂN)
- **Triệu chứng:** PR 69 (head 0335ed45, chỉ thêm test và tài liệu), 1 trong 14 test của `tools/test_preflight.py` đỏ trên Windows. Không còn thông báo lỗi vì `gate.sh` chỉ in 3 dòng cuối.
- **Bằng chứng:** diff không đụng `tools/`; test chỉ chạy trên kho git tạm; windows-core của 896c9cf2 xanh. Chạy lại job đỏ một lần thì xanh (cùng mã).
- **Sửa một phần:** `gate.sh` in đủ đầu ra của unittest đỏ. Đỏ lần sau thì đọc lỗi và sửa gốc.

## FB-BIGTY-1 — `check` xanh nhưng `build` treo với struct generic nhân đôi (2026-12-26, đã sửa)
- **Mức:** treo compiler. Không nhận sai.
- **Tái hiện:** `▢ P<T> { a: T, b: T }`, chuỗi `f0 → f1 → … → f31` không đệ quy, mỗi tầng gọi tầng sau với `P { a: x, b: x }`. Tầng 22: 44 giây, 1,4 GB; tầng 31: không kết thúc.
- **Gốc:** (1) `TypeDb::contains_lang` bung mọi trường, không nhớ (2^tầng); (2) codegen hạ struct vô danh, IR văn bản in lặp toàn bộ cấu trúc và IR Guard cùng băm chứng thực đọc văn bản đó.
- **Sửa:** nhớ kết quả theo `(ADT, độ sâu)`; struct hơn 64 ô lá được đặt tên (`%gt.big.N`). Quá trần đối tượng thì vẫn là lỗi sẵn có "kiểu quá lớn" ở `build` (V4-38, `check` vẫn xanh). Test: `gt-driver/tests/nested_generic_struct.rs`.
- **Còn lại:** đối tượng dưới trần nhưng rất lớn (ví dụ 256 MB) vẫn dựng được rồi hết ngăn xếp lúc chạy (LLVM) hoặc hết bộ nhớ (thông dịch).

## FB-CONSTFUEL-1 — thông dịch hết nhiên liệu vì tính lại `□` ở mỗi lần dùng (2026-12-26, đã sửa)

Tìm thấy khi đo cỡ n, 2n: `□ C(i+1) ≔ C(i) +% C(i)` 28 tầng, `check` xanh, LLVM chạy xong, `run --backend=interpreter` thoát 71 (đo: 24 tầng 2,05 s; 28 tầng hết nhiên liệu). Gốc: `Const::Item` trong `gt-mir/src/interp.rs` chạy lại thân hằng mỗi lần. Sửa: nhớ giá trị theo nút hằng (chỉ khi tính xong). Test: `crates/gt-driver/tests/interp_const_reuse.rs`.

Còn lại: chuỗi hơn 200 hằng phụ thuộc nối tiếp vẫn chạm giới hạn 200 khung đệ quy của thông dịch (mã 71), LLVM chạy được.

## FB-GUARDPRINT-1 — `build` tăng bậc hai theo số hàm vì IR Guard in từng lệnh (2026-12-26, đã sửa)

Đo cỡ n, 2n: chuỗi 200/400/800/1600 hàm có hợp đồng `build` 0,63/1,47/4,00/20,35 s; `perf` cho thấy đa phần là `print_to_string` từng lệnh, mỗi lần LLVM dựng bảng số ô cho cả module. Guard nay in module một lần rồi cắt theo lệnh (lệch số thì in từng lệnh như cũ). Sau sửa: 0,52/0,92/2,31/3,92 s. Đối chiếu trên 291 chương trình `tests/pass`: khác nhau duy nhất ở số ô metadata, không lần nào phải quay về in từng lệnh. Test: `instruction_texts_match_printing_each_instruction`.

## FB-OBLIGENV-1 — `check` tăng nhanh theo độ dài MỘT hàm (2026-12-26, CHƯA sửa; thuộc `gt-oblig`)

`perf`: phần lớn thời gian là sao chép, so và huỷ `Env` (`BTreeMap` các khúc khoảng) cho mỗi khối; biến đã chết không được bỏ khỏi `Env`, nên chi phí ≈ số khối × số biến.
- 200/400/800/1600 lời gọi `s ← s +% g(S_i { .. })` trong một hàm (kèm n struct): `check` 0,21/0,54/1,95/8,8 s (bậc hai).
- 200/400/800 biến có `Drop` tự viết, mỗi biến kèm một `⏎` sớm: `check` 1,34/10,3/>60 s, bộ nhớ 174/589 MB (bậc ba: MIR đã là bậc hai vì mỗi lối thoát huỷ mọi biến còn sống, nhân với cỡ `Env`). Chương trình nhân tạo; chưa thấy trong `tests/`, `examples/`.

## FB-CALLTEMP-1 — `i ← adv(i) + 1` bị từ chối oan dù `adv` có `⊲ result >= at` (2026-12-28, ĐÃ sửa, ADR-M8-21)

Kết quả lời gọi dùng ngay trong biểu thức nằm ở biến tạm mà miền quan hệ không theo dõi; viết qua `e ≔ adv(i);` thì được nhận. Nay hai cách như nhau (`gt-term`). Khảo sát cùng lượt còn thấy, CHƯA sửa vì cần đổi luật hoặc `analysis.rs`: (a) `⟳ par[x] < x ↓ x { x ← par[x]; }` (không nối hai lần đọc mảng; viết `p ≔ par[x]; ⎇ p >= x { ⊠; } x ← p;` thì qua); (b) `↓ n - i` ở vòng ngoài khi chỉ vòng trong tiến và lượt đầu của nó chắc chắn chạy (tăng `i` một lần trước vòng trong thì qua); (c) `a.len() - k` qua đệ quy trên `&![T]` (ADR-M8-18, chờ chủ dự án); (d) cận phi tuyến `(r+1)*(r+1) <= n`.

Đề xuất cho phiên giữ `gt-oblig/analysis.rs` (chưa viết mã, chưa chứng minh đúng đắn):
1. Vào vòng trong: khi điều kiện của vòng trong đã suy ra đúng ở điểm vào thì thân chạy ít nhất một lần. Gặp khi viết lexer (`⎇ số { ⟳ i < n ∧ số { i ← i + 1 } }`).
2. Hai lần đọc `a[x]` không có lần ghi nào ở giữa (và `x` không đổi) là cùng một giá trị, để `⟳ par[x] < x { x ← par[x]; }` giảm được.

LLVM: 607 chương trình mới được nhận, 2 428 lần chạy, khớp thông dịch cả đầu ra lẫn mã thoát.

## FB-SCALEVAR-1 — bước `2·i + 1` đi qua một biến thì vòng lặp bị từ chối oan (2026-12-26, ĐÃ sửa, ADR-M8-20)

Gặp khi viết `sift_down` của một heap. `i ← 2usize * i + 1usize;` và `c ≔ i + i + 1usize; i ← c;` qua; hai dạng sau bị E0702 (`⟳ i < n ↓ n - i`):

```
ƒ g(n: usize) ! ∅ {
  μi ≔ 0usize;
  ⟳ i < n ↓ n - i {
    μc ≔ 2usize * i + 1usize;
    i ← c;
  }
}
```

Gốc: `Env::assign` (`gt-oblig/src/env.rs`) chỉ ghi quan hệ zone cho `v := y + c` và `v := k·v + c`; `c := 2·i + 1` mất `c > i`. Sửa: `v := k·y + c` (k ≥ 2) giữ `v − y ∈ (k−1)·y + c` theo khoảng của `y`. Test: `gt-term/tests/scaled_step.rs`, `gt-oblig/tests/env_ref.rs`.

Còn lại: điều kiện chỉ `2*i + 1 < n` (không có `i < n`) vẫn từ chối, và `root < a.len() / 2` viết thẳng cũng vậy (đặt `n ≔ a.len()` thì qua). Cả hai thuộc ADR-M8-16 phần (2).

## FB-E0404SPAN-1 — E0404 đặt dấu chính ở chỗ giá trị chết, không ở chỗ trả tham chiếu (2026-12-26, ĐÃ sửa trong `gt-borrowck/check.rs`)

`t ≔ …Text::from_utf8(ar, raw)…; Some(U { name: t.as_str() })` trong hàm trả `U<'a>`: từ chối ĐÚNG, nhưng dấu `^` nằm ở dòng khai báo hoặc ở một vòng lặp `⟳` đứng giữa; với tham số `&'a` thì nằm ở dấu `{` đầu hàm. Người đọc không biết phải sửa chỗ nào.

Sửa: khi biến cục bộ chết sớm, E0404 gạch chân chỗ mượn và nhãn phụ chỉ vào khai báo của biến. Test: `gt-borrowck/tests/e0404_span.rs`, snapshot. CHƯA KIỂM: ca tham số `&'a` mà dấu gạch nằm ở `{` đầu hàm chưa dựng lại được ví dụ, chưa sửa.

## FB-E0902SELF-1 — E0902 "đối số không sao chép được" không nói đối số nào (2026-12-26, CHƯA sửa; `gt-oblig`)

Phương thức `ƒ next(&!self, n: u64) … ⊳ n > 0u64`, gọi `rng.next(x)` khi chưa chứng minh được `x > 0`: E0902 gạch cả lời gọi; đối số gây ra là `self` (`&!`), không được nêu.

Gốc: thông điệp được dựng ở `gt-oblig/src/analysis.rs` (hai chỗ "không sao chép được (không Copy)", quanh dòng 2870 và 3080), tệp của phiên cũ nên chưa sửa ở đây.

## FB-CHECKSLOW-1 — `check` chậm khi kiểu lớn đi qua nhiều chỗ gọi hoặc nhiều instance (2026-12-26, sửa MỘT PHẦN)

Đo trên `e917d1af`, mọi ca xanh và không cạn bộ nhớ: 3 000 chỗ gọi `g(&x)` với `x` kiểu bộ 65 535 nút: `check` 30 giây; 122 instance, mỗi cái một kiểu 16 384 nút (sát trần tổng 2 000 000): 67 giây. Gốc (đo bằng `perf`, 2026-12-27): kiểu lưu dạng cây (`Ty` không chia sẻ) nên mỗi lần sao chép hay so sánh tốn theo cỡ kiểu.
- 3 000 chỗ gọi: khoảng 70% thời gian ở `Env::collect_instances` (`gt-types/collect.rs`, tệp của phiên cũ), khoảng 20% ở `gt_term::instance_graph`. CHƯA sửa.
- 122 instance: `is_copy` giải lại cả cây con ở mỗi tầng (cỡ × độ sâu). Đã sửa phần này (giải một lần khi kiểu không còn biến): 62 giây còn 46 giây trên máy đo. Phần còn lại chủ yếu là `Checker::finish` giải và lưu kiểu của từng biểu thức; muốn giảm cần đổi biểu diễn kiểu sang chia sẻ.
- 2026-12-27, phần hai: `InferCtx::{resolve, unify, occurs}` sao cả cây con ở MỖI tầng đệ quy (`shallow` trả bản sao). Nay đọc qua tham chiếu (`gt-types/infer.rs`). Đo trên `e5b0b8da`, cùng máy, `x` kiểu bộ 65 535 nút: 25/100/200 chỗ gọi `r ← g(&x)` từ 15/60/134 s còn 5,3/19/40 s; 122 instance từ 29 s còn 13 s. `check --json` giống hệt bản cũ trên 2 002 tệp `.gt` của cây mã. CHƯA có test thời gian.
- CÒN LẠI: bộ nhớ không giảm (khoảng 33 MB mỗi chỗ gọi như trên; 3 000 chỗ gọi vượt 13 GB và bị hệ điều hành giết, ở cả `e917d1af`), vì kiểu lưu dạng cây ở mọi tầng. Con số "3 000 chỗ gọi 30 giây, không cạn bộ nhớ" ở trên KHÔNG đo lại được với dạng chương trình này.
- 2026-12-28, bộ nhớ (đo `massif`, 25 chỗ gọi, đỉnh heap 764 MB, tức khoảng 30 MB mỗi chỗ gọi, cỡ 11 bản cây kiểu): kiểu của từng biểu thức sau suy kiểu (`Checker::finish` → `out_types`) 204 MB, đối số generic của chỗ gọi (`out_sites`) 65 MB, MIR (toán hạng và `callee`) 130 MB, bản sao MIR trong `gt_oblig::driver::analyze_program_cross` 130 MB, còn lại rải rác. KHÔNG có chỗ thừa đơn lẻ nào đủ lớn: bỏ bản sao MIR chỉ bớt 17%, ca 3 000 chỗ gọi vẫn vượt 13 GB. CHƯA sửa.
- Hướng sửa: (a) `Ty` chia sẻ cây con (`Arc`), đụng mọi crate kể cả `gt-types/collect.rs`, `gt-oblig/analysis.rs`, `gt-borrowck/regions.rs`; (b) trần tổng số nút kiểu của cả chương trình (như `MAX_PROGRAM_TYPE_NODES` cho instance), rẻ nhưng làm chương trình đang được nhận thành bị bác, nên cần chủ dự án duyệt.

## FB-DIAGHINT-1 (2026-12-27): thông báo lỗi còn thiếu cho người mới
Rà 89 lỗi thường gặp. Đã sửa: `as _` khi trộn hằng số thực với số nguyên (lời khuyên sai), `mut x` ở edition 2, hợp đồng đặt trước
`!`, `loop`/`null`/`crate`, `E.A`, `.length()`. CHƯA sửa: (a) gõ nhầm tên hàm/biến (`helpr`) không có gợi ý "ý bạn là";
(b) `⟳ i ∈ 0u32..3u32` (khoảng không ngoặc) chỉ báo `i` chưa định nghĩa, không chỉ sang `⟳ i in a..b`.

## FB-BOUNDEXPR-1 — vòng `⟳ i < n + k` bị bác dù chắc chắn dừng (2026-12-27, CHƯA sửa; cơ chế ĐÃ TÌM RA)

Ví dụ nhỏ nhất (E0701; `↓ n + k - i` bị E0702). Cùng loại: `2u32 * n`, `n + n`, `n - k`. `n + 1u32` qua; đặt `m ≔ n + k` trước vòng cũng qua.

```
ƒ f(n: u32, k: u32) ! ∅ ⊳ n <= 10000u32 ⊳ k <= 100u32 { μi ≔ 0u32; ⟳ i < n + k { i ← i + 1u32; } }
```

**Cơ chế 1 (gốc của việc bác vòng), `gt-oblig/src/analysis.rs`, hàm gán (`assign_local`, chỗ gọi `self.purge(st, dst)`).** Cận là phép cộng biến nên điều kiện thành sự kiện ba biến `i < n + k`, zone không giữ được, chỉ còn trong `st.facts`. Khi thân gán `i ← i + 1`, `purge` BỎ mọi sự kiện nhắc `i`. Ở cạnh lùi không còn gì nối `i` mới với `n + k`, nên `0 ≤ biến thể cũ` không chứng được. (`i < n` qua vì zone giữ `i − n` và DỊCH nó theo phép cộng.)
Hướng sửa: khi `dst := dst + c` (c hằng, từ phép cộng CÓ KIỂM nên đẳng thức đúng toán học), viết lại các sự kiện nhắc `dst` bằng cách thế `dst → dst − c` thay vì bỏ. Đo bằng bản nháp (đã bỏ; chỉ c = 1, chỉ `Lt`/`Le`/`Not`): riêng sửa này làm `i < n + k`, `2u32 * n`, `↓ n + k - i`, `↓ 100000u32 - i` qua.

**Cơ chế 2 (riêng, `gt-oblig/src/env.rs`, `Env::assume_le`, nhánh `_ => {}`).** Ràng buộc tuyến tính từ 3 biến trở lên không học gì, kể cả khoảng, nên `i` mất cận số ở đầu vòng (check tràn ở sau vòng bị giữ; `↓ 100000u32 - i` cũng E0702). Hướng sửa: lan truyền khoảng, `s_t·x_t ≤ −c − Σ_{j≠t} min(s_j·x_j)`. Đo bằng bản nháp: `↓ 100000u32 - i` qua; một mình KHÔNG đủ cho E0701. Đây là TCB và làm mạnh cả việc xoá check, cần săn all↔proven riêng.

**Rủi ro nhận vòng vô hạn (cơ chế 1).** Thế sai chiều, thế cho phép QUẤN/bão hoà, hoặc còn giữ bản chưa thế của sự kiện sẽ cho chứng minh sai. Đã thử với bản nháp, tất cả VẪN bị bác: hai phía cùng tăng (`i`, `k` +1); cận tăng bằng `+%`; `i + 1; i - 1`; `i - 1` có điều kiện; đặt lại `i ← 0` có điều kiện; quấn `+%` hai lần; `⊡` trước khi tăng cận; `↓ m + j - i` mà `m` tăng trong thân. Đây mới là 9 ca viết tay, CHƯA phải săn ngẫu nhiên. Test đỏ phải có trước khi sửa: các ca đó giữ đỏ, ví dụ nhỏ nhất thành xanh.

## FB-ELIDEHINT-1 — E0315 cho `'_` khuyên khai báo `<'_>`, là điều không làm được (2026-12-27, CHƯA sửa; `gt-types/src/collect.rs`)

`ƒ f(a: &'_ u32) → u32 ! ∅ { *a }` → "lifetime `'_` chưa được khai báo; khai báo ở `<'_>`". Grit không có `'_`; cách viết đúng là bỏ lifetime (`&u32`). Sửa ở `check_lifetime`: nếu `l.name == "_"` thì nói "Grit không có `'_`: viết `&T` (chữ ký hàm) hoặc đặt tên `'a`". Tệp của phiên cũ.

## FB-TRAITSURVEY-1 — khảo sát trait, generic, hàm làm giá trị trên chương trình nhiều tệp (2026-12-28)

30 chương trình đúng viết theo thói quen Rust, so với rustc trên thông dịch và LLVM (Grit không có closure nên dùng hàm làm giá trị),
cùng 24 chương trình viết sai cố ý để đọc thông báo. 26 chương trình được nhận (có cái phải đổi tên hoặc viết lại theo lỗi) cho cùng kết quả ở cả ba;
4 cái còn lại: 2 cần `==` trên `T: Eq`, 1 cần gói `std` cho `Ord` (chưa chạy), 1 rustc cũng từ chối. Từ chối gặp ở lần viết đầu,
theo số chương trình: `◈` trước phương thức trong `⊐` (4, thông báo đã chỉ cách sửa); biến cục bộ trùng tên tệp module, D7 (4, `f.gt`/tham số
`f`, `stack.gt`/biến `stack`, là chỗ Rust cho phép); `↓` gọi phương thức (2); `::<T>` (1); tham số kiểu không suy được (1); gọi trường
kiểu hàm (1); `Ord` cho số nguyên khi không có gói `std` (1); `==` trên `T: Eq` (2). Đây là chương trình do tôi viết, không phải thống kê người dùng thật.

**ĐÃ sửa (chỉ chữ của thông báo, test `gt-driver/tests/survey_messages.rs`):** `$prelude::Ord` lộ tên nội bộ; E0301 khuyên "đối số kiểu tường
minh" là thứ Grit không có; `x.f(…)` với `f` là trường kiểu hàm chỉ nói "không có phương thức"; `↓ s.left()` không nói cách sửa; E0311 không in
người nhận nên `&self` và `&!self` in giống hệt nhau, và không in chữ ký của trait; `==` trên tham số kiểu không chỉ cách né; `dyn`,
`impl Trait`, `fn(…)`, `where`, `type` trong `⊏` chỉ báo "mong đợi …".

**CHƯA sửa, đề xuất:**
- `(c.lt)(x)` bị đọc như `c.lt(x)` vì ngoặc nhóm không tạo nút. Cho gọi trường kiểu hàm qua ngoặc là đổi ngôn ngữ nhỏ (thêm cách được nhận), cần ADR.
- D7 với tên tệp module: nới luật là đổi spec.
- `#derive(…)` và thuộc tính lạ viết đúng cú pháp được bỏ qua im lặng (`gt-types/collect.rs` chỉ đọc `level`; tệp của phiên cũ).
- `⊏ T<U>` khai mà không dùng được nhận, trong khi spec nói trait generics chưa dùng được.
- Tham số kiểu không xuất hiện ở tham số hay kết quả thì khai được nhưng không gọi được.
- `==` trên `T: Eq` vẫn chỉ có ADR.

## FB-LONECR-1 — `\r\r\n` được `check`/`run`/`fmt` nhận dù có `\r` lẻ (2026-12-27, đã sửa)
semantics §15 cấm `\r` lẻ (E1202). CLI và `rig` đổi CRLF thành LF trước khi lex nên `\r\r\n` thành `\r\n` và được nhận; `gritc lsp` đưa văn bản gốc cho lexer nên báo E1202, hai bề mặt lệch nhau. Tìm ra khi dò LSP bằng chuỗi sửa ngẫu nhiên. Sửa: `gt_span::normalize_newlines` giữ nguyên tệp có `\r\r\n`. Test: `gt-driver/tests/crlf_lone_cr.rs`.

## FB-MULTIFILE-1 — dò chia tệp và phân giải tên (2026-12-28)

Bộ sinh chương trình nhiều module (const, static, struct, enum, trait, impl, hàm generic, tái xuất, nhập tên) viết mỗi chương trình ba cách:
một tệp dùng `▦`, nhiều tệp, nhiều tệp đã đảo thứ tự item, import và tên tệp. 3.000 chương trình: cả ba cùng phán quyết, mã lỗi và kết quả
(một phần ba được cài một lỗi: kiểu, tên, move, mượn, hiệu ứng, vòng không dừng); 4.044 phép thử bỏ `◈` đều ra `E0203`; một phần mười chạy thêm
LLVM, không lệch. Đối chứng: bản `gritc` cho module anh em thấy item private bị bắt 66 lần trên 60 chương trình, bản bỏ phụ thuộc khi xếp thứ tự
khởi tạo `■` bị bắt 3 lần. Dò tay thêm khoảng 45 ca (import vòng, xuất lại item private, `⊐` ở tệp khác đọc trường private, trùng tên).

**ĐÃ sửa (chữ thông báo):** hai kiểu cùng tên ở hai module từng báo "sai kiểu: cần `S`, gặp `S`"; nay in đường dẫn đầy đủ.

**CHƯA sửa, ghi nhận:**
- `⊳ x < L` với `□ L` không bị kiểm như số viết thẳng: ĐÃ sửa, xem FB-CONSTPROVE-1.
- `⊐ Copy for a::S` viết được từ module khác (cùng gói). Liên quan câu hỏi về ranh giới gói đang chờ chủ dự án.
- `▢ a { … }` trong `main.gt` khi có tệp `a.gt`: `a::f()` báo "không có phương thức `f`" thay vì nói tên kiểu che module.

## FB-BIGPROJ-1 (2026-12-28) — dự án vài chục nghìn dòng: check chậm, LSP hết ngân sách
Đo trên chương trình sinh (nhiều tệp, hàm nhỏ, struct/enum/trait, `match` 8 nhánh), bản release, mọi chương trình xanh: `check` 5.000 / 20.000 /
50.000 dòng mất 1,3 / 5,5 / 16,5 s, đỉnh 120 / 320 / 710 MB; `build` (LLVM) 2,7 / 9,7 / 27 s.
**Đã sửa (không đổi phán quyết; 1.952 tệp `.gt` hai edition cho JSON y hệt):** mỗi lời gọi phương thức thử mọi `⊐` (bậc hai theo số impl) → tra theo
tên và bỏ impl của kiểu khác; `sig_by_node` duyệt cả bảng cho thành viên trait → lập chỉ mục; thông tin toàn chương trình của M7 bị M8 dựng lại lần
hai → dùng lại. Còn 1,1 / 4,6 / 12,5 s.
**Còn mở:** (1) LSP kiểm lại cả dự án sau mỗi lần gõ: 1,1 / 4,4 s mỗi phím; ở 50.000 dòng quá `T_CHECK` 10 s nên chỉ còn `E9901` "chưa kiểm xong",
mở tệp cũng vậy. (2) M7 chiếm khoảng nửa thời gian `check`, tăng gần tuyến tính; phần nặng là điểm cố định trong `analysis.rs` và mỗi hàm được gọi bị
phân tích thêm một lần để tóm tắt khoảng trả về. (3) Bộ nhớ khoảng 14 KB mỗi dòng.

## FB-CONSTPROVE-1 — hằng `□` bị coi là giá trị chưa biết (2026-12-28, ĐÃ sửa, ADR-M7-CONST)

Đo 29 tình huống: viết hằng và viết số thẳng khác nhau ở `⊳`, `⊲`, `↓`, bước vòng lặp, chỉ số mảng, tràn cộng/trừ, chia 0, ép hẹp, `i128`/`u128`,
số âm, `bool`, nhánh chết. Độ dài mảng và hằng làm pattern đã đúng từ trước. Không phải nhận sai bộ nhớ (kiểm vẫn giữ lúc chạy), nhưng lỗi chắc chắn
chỉ lộ lúc chạy. `□ K: u8 ≔ J + J` tràn từng được nhận; nay `E0601`. Đợt hai: hằng tính bằng `/`, `%`, `as`, `+% +^`, `⎇` cũng được đọc (chạy thân hằng bằng bộ thông dịch).

## FB-BOOLBIND-1 — đặt điều kiện `∧` vào biến thì mất bớt dữ kiện (2026-12-28, CHƯA sửa, thuộc `analysis.rs`)

Đo 10.841 cặp hai cách viết tương đương (đảo vế, `¬`, đổi nhánh, `⏎` sớm, tách `∧` thành `⎇` lồng, nhiều `⊳`/`⊲`, `a.len()`, `≤ K-1`, đặt biến).
Chỉ hai loại lệch:
- `c ≔ A ∧ B; ⎇ c { … }` so với `⎇ A ∧ B { … }`: 49 trên 500 (15 lệch xanh/đỏ, 34 lệch kiểm lúc chạy). Chỉ xảy ra khi điều kiện từ hai vế.
  Ví dụ: `c ≔ i == j ∧ j < 8usize; ⎇ c { a[i] } ⇝ { 0u64 }` giữ N0602, viết thẳng thì chứng minh được. Cả hai chiều: phần lớn bản đặt biến yếu
  hơn (lỗi chắc chắn `E0603` thành kiểm lúc chạy), 7 ca bản đặt biến bị `E0702` oan. Không thấy nhận sai (check vẫn giữ lúc chạy).
- `⊳ A ⊳ B` so với `⊳ A ∧ B` khi hợp đồng vô nghiệm: cùng `E0901`, bản tách thêm ghi chú `N0901` (8 trên 292). Không đổi phán quyết.

## FB-MAINPRE-2 — `⊳` trên `main` được nhận rồi bỏ qua (2026-12-28, ghi nhận, CHƯA đổi)

`ƒ main() → u64 ! ∅ ⊳ false { 777u64 }` xanh và chạy ra 777: `main` không có điểm gọi nên `⊳` không được kiểm ở đâu. Không phải nhận sai bộ
nhớ: thân `main` không được tin `⊳` đó (FB-MAINPRE-1). Muốn đổi thì nên báo lỗi khi `main` mang `⊳` (đổi phán quyết, chờ quyết định).

**Đợt dò hợp đồng qua trait và generic cùng ngày:** không tìm thấy nhận sai. Impl phải trùng hợp đồng với trait (chặt hơn hay lỏng hơn đều
`E0901`), gọi qua `T: Tr` tới thành viên có `⊳` bị `E0901` (FB-C25), dùng hàm có `⊳` làm giá trị bị `E0901` (FB-C6), thân mặc định không được
mang hợp đồng (`E0311`), bộ chứng minh không giả định `Ord` của người dùng là thứ tự. 2.500 chương trình ngẫu nhiên có cài lệch hợp đồng, chạy
thông dịch và LLVM, `--checks=all` và `proven`: không lọt. Tắt đối chiếu trait hoặc tắt FB-C6 thì bộ sinh bắt được trong 300 chương trình.


## FB-HINT-1 — "ý bạn là …?" nêu tên mà chỗ đó không dùng được (2026-12-28, ĐÃ sửa)
Dò bằng cách áp chính gợi ý rồi kiểm lại (5.000 tệp gõ sai một chữ): nêu hàm ở chỗ cần kiểu (`u18` → `o18`), nêu intrinsic `shl` ở chỗ
cần giá trị (`sel`, E0313 nếu làm theo), và theo mã, nêu phương thức chỉ cài cho đối số kiểu khác. Một struct 2.000 trường với 2.000 tên
sai làm `check` từ 0,35 s lên 3,9 s (nay 1,4 s). Không đổi phán quyết, chỉ đổi câu chữ.

## FB-CONSTFUEL-2 — nhiên liệu tính hằng `□` dùng chung cả chương trình (2026-12-28, đã sửa)

Sau ADR-M7-CONST, mọi `□` chia chung một hạn mức 100.000 bước: hằng đứng sau các hằng tốn kém bị coi là chưa biết (phán quyết phụ thuộc thứ tự
khai báo, check ở lại lúc chạy). Không nhận sai. Sửa: hạn mức theo từng hằng, kết quả nhớ đệm (`Interp::eval_const`); 40.000 hằng `check` từ 33 s về
22 s (bằng lúc chưa hạ hằng). Test `const_as_literal.rs::evaluation_fuel_is_per_constant_not_shared_across_the_program`.

## FB-COND-TEMP-1 — tạm vế trái của `∧ ∨ ⇒` chết sớm trong điều kiện `⎇`/`⟳` (2026-12-28, ĐÃ sửa)

semantics §3a: trong điều kiện có `∧`/`∨`, biến tạm của toán hạng trái sống đến hết điều kiện. Sau FB-IFTMP-1, `⎇ is(&d(1)) ∧ m(2) == 0 { … }` drop `d(1)` TRƯỚC khi
tính vế phải (thứ tự `123`, spec đòi `213`); `c ≔ a ∧ b` thì vẫn đúng. Sửa trong `gt-mir` (`cond_keeping_left`), chỉ khi chương trình có `Drop` người dùng.
Đổi phán quyết theo hướng chặt hơn: mượn mà ô tạm vế trái giữ nay còn sống khi tính vế phải (như Rust). Test `gt-driver/tests/semantics_claims.rs`.
Khác rustc (rustc huỷ tạm vế trái của `&&` ngay sau vế trái); spec §3a đã duyệt nên theo spec. `glirgen_statics.rs::an_if_condition_…_iftmp` đổi kỳ vọng.

## Đối chiếu semantics.md (2026-12-28): lệch còn lại, CHƯA sửa

- **§1 `f32` (ĐÃ SỬA 2026-12-28):** spec (Q79, Giang duyệt) đòi mọi dùng `f32` bị E0319; trước đây `f32` ở vị trí KIỂU được nhận và
  `x: Option<f32> ≔ None;` xanh rồi `--backend=llvm` báo "chưa hỗ trợ: f32". Sửa ở `gt-resolve` (`walk.rs`, trừ prelude). Test cũ
  `literals.rs` khoá `x: f32 ≔ 1.5` là sạch: không có quyết định nào cho phép nên đổi theo spec; các test D4 dùng `f32` đổi sang `f64`.
- **§22 `#noreturn`:** người dùng viết `#noreturn` (và thuộc tính bịa như `#gì`) được nhận rồi bỏ qua, spec đòi E1001. Xử lý thuộc tính nằm ở `collect.rs`
  (phiên "Hiểu toàn bộ dự án"). Nhỏ nhất, `check` đang xanh: `#noreturn ƒ f() ! ∅ { } ƒ main() ! ∅ { f(); }`.
- **§3 N0301** (mẫu thừa, còn [ĐỀ XUẤT]): chưa phát ghi chú (câu hỏi Q6 đang chờ).
- **§21:** compiler nhận `i ← i * 2` không cần `↓`, rộng hơn câu chữ "bước hằng" (M8 mở rộng sau; spec chưa cập nhật).



## FB-CONSTCHAIN-1 — chuỗi `□` dài làm thông dịch thoát 71 (2026-12-28, sửa phần số nguyên/`bool`/`char`)

`run --backend=interpreter` đệ quy theo độ dài chuỗi hằng và giới hạn 200 khung, nên chuỗi trên khoảng 200 thoát 71 trong khi LLVM chạy đúng
(trước khi hạ hằng: mọi chuỗi; sau ADR-M7-CONST: chuỗi khai báo ngược, vì chỗ sâu hơn 128 không được hạ). Nay hằng vô hướng được tính theo thứ
tự phụ thuộc, không giới hạn độ dài và không phụ thuộc thứ tự khai báo.
Hằng KHÔNG vô hướng (tuple, mảng, struct): `gritc run` tính trước các chuỗi sâu hơn 100 theo cùng thứ tự (`Interp::prime_deep_consts`).
Chuỗi dựa trên một hằng abort, khai báo ngược, từng làm `check` tính lại cả chuỗi ở mỗi mắt (20.000 mắt: 46 s; luồng khớp mẫu đo);
nay hằng không ra giá trị được đánh dấu trong lúc `check` (10.000 mắt: 8,5 s còn 1,1 s).
Bản tính trước đầu tiên (chưa lên main) còn lỗi, tìm ra khi dò phát hiện của bot ở PR 78: hằng đáy chuỗi tốn kém rồi hỏng mà `main` không
dùng bị chạy lại ở MỌI mắt, mỗi lần một ngân sách 50 triệu bước, nên `run` treo (main cũ: vài giây). Nay đánh dấu hỏng trong lúc tính trước và
cả lượt dùng chung một ngân sách (`priming_does_not_redo_a_failing_constant_for_every_link`: 137 s còn dưới 1 s).

## FB-FMTNEST-1 — `gritc fmt` chạy không dừng với khối lồng nhau (2026-12-28, đã sửa)

Khối chỉ có biểu thức đuôi được in một lần để thử một dòng rồi in lại cho dạng nhiều dòng, mỗi tầng nhân đôi: 30 `⎇` hoặc `⟳` lồng nhau (dưới
giới hạn lồng của bộ phân tích) làm `gritc fmt` chạy quá 40 s, thêm một tầng là gấp đôi. Nay in một lần. Chữ in ra không đổi.
Test `gt-fmt/tests/nested_tail_blocks.rs`.

## FB-MIRDUMP-1 — kiểu lồng sâu làm `build`/`run` LLVM chậm hàng giây (2026-12-28, đã sửa)

Bản đổ MIR dùng để băm attestation được in bằng `{:#?}`: thụt lề làm kích thước tăng theo lập phương độ sâu kiểu, 93% thời gian của
tuple một phần tử lồng 180 tầng (4,7 s) nằm ở đó. Nay in bằng `{:?}` (cùng nội dung, không thụt lề); giá trị băm attestation đổi.
Test `gt-driver/tests/mir_dump_size.rs`.

## Giới hạn đã đo, chưa sửa (dò độ sâu và độ dài, 2026-12-28)

Không chương trình nào làm sập hay tràn ngăn xếp ở `check`, thông dịch, LLVM, `fmt`, LSP (30 dạng, tới 5.000 mức hoặc phần tử; lồng cú
pháp quá mức báo E0102 có vị trí). Còn lại:

- Kiểu generic (`Option`, struct `W<T>`) lồng từ 33 tầng bị E0301 "chứa str, lát hoặc ! … hoặc vượt giới hạn kiểm kích thước", cùng gốc
  với chuỗi 34 struct (`gt-types/collect.rs`, `DEPTH = 32`); chương trình hợp lệ bị từ chối, thông báo có vị trí.
- Vòng lặp lồng 100 tầng: `check` 5 s, `fmt` 11 s (`fmt` kiểm trước và sau); thời gian nằm ở `gt-oblig` (`analysis.rs`, `env.rs`).
- Hàm 10.000 câu lệnh: `check` 10 s, `fmt` 20 s, tăng bậc hai (cùng họ FB-QUAD-1).
- Thông dịch dừng ở 200 khung gọi (mã 71, thông báo rõ); LLVM chạy được.

## FB-IMPLLT-1 — E0315 ở đầu `⊐` không chỉ cách viết `⊐ <'a>` (2026-12-28, CHƯA sửa: `gt-types/src/collect.rs`)

`⊐ Vm<'a> { … }` (thiếu `<'a>` sau `⊐`) báo "lifetime `'a` chưa được khai báo; khai báo ở `<'a>` của hàm/kiểu chứa nó" ở mỗi chỗ dùng
`'a`, không nói rằng chỗ cần khai là ngay sau `⊐`: `⊐ <'a> Vm<'a>`. Chỉ là lời báo; chương trình vẫn bị từ chối đúng. Chỗ phát thông
báo (`check_lifetime`) nằm trong tệp của phiên cũ.

## FB-PARLIMIT-1 — `ulimit -d` làm `check` song song chết ở mức bản tuần tự chạy được (2026-12-29, sửa trước khi lên main)

Tìm ra khi dò phát hiện của bot ở PR 80: dự án 5.000 dòng, `ulimit -d 380000`, bản tuần tự thoát 0 (8/8), bản song song chết vì SIGABRT (8/8).
`gt_stack::parallel_allowed` chỉ đọc "Max address space"; stack và vùng cấp phát của luồng con còn tính vào "Max data size". Nay đọc cả hai
(`a_memory_limit_is_read_from_the_soft_column`). Giới hạn bộ nhớ của cgroup không đọc được theo cách này: CHƯA KIỂM.

## FB-BUDGET-1 — hàm có vài trăm nhánh tuần tự làm bộ phân tích hết ngân sách (2026-12-29, sửa lời báo; giới hạn giữ nguyên)
Một vòng `⟳ i < n` đúng, thân có 450 `⎇` tuần tự: M7 vượt `MAX_BLOCK_STEPS`, bỏ quan hệ giữa các biến, vòng bị E0701 (300 nhánh thì qua). Đây là chặn nhầm fail-closed; trước đây E0701 không nói nguyên nhân (N0605 chỉ hiện khi bật ghi chú), nay lời báo nêu hàm quá lớn và khuyên tách hàm. `check` mất khoảng 5 s cho hàm này: phần thời gian nằm ở `gt-oblig/src/analysis.rs`, chưa sửa.
Nguyên nhân (đo 2026-12-29): widening ở đầu vòng leo MỖI LƯỢT MỘT NGƯỠNG (ngưỡng gồm mọi hằng trong thân, ở đây 1..450), mỗi lượt quét lại mọi khối, nên số bước tăng theo bình phương số nhánh: 100 nhánh 104 lượt 31.720 bước, 200 nhánh 123.420, 300 nhánh 275.120, 450 nhánh vượt 400.000. Đề xuất chỉ thử lại (khi đã vượt ngân sách) bằng widening thôi leo ngưỡng sau 8 lần đổi: bản thử nhận tới 4.000 nhánh. Chưa sửa mã vì tệp thuộc phiên khác.

## FB-E0902POST-1 — E0902 của `⊲` trên hàm có tham số `&!` không nhắc tới hợp đồng (2026-12-29, đã sửa lời báo)
- **Mức:** lời báo. Phán quyết đúng.
- **Tái hiện:** `▢ A { n: u32 } ƒ f(a: &!A, m: u32) → u32 ! ∅ ⊲ result > 0u32 { a.n ← m; m }`: E0902 chỉ vào `a.n ← m;`, không nói dòng đó là điểm trả về và không chỉ `⊲`.
- **Sửa:** `gt-oblig/src/driver.rs` thêm ghi chú và nhãn vào mọi `⊲` của hàm. Test `post_hint.rs`.
- Cùng lô: `&'a !u64` (viết nhầm `&!'a u64`) trước đây chỉ ra "mong đợi `}`, gặp `u64`"; nay parser nói cách viết.

## FB-PARPANIC-1 — nhiều thân cùng gây lỗi nội bộ: E9901 nêu thân tuỳ lịch luồng (2026-12-29, đã sửa trước khi gộp)
- **Mức:** lời báo (phán quyết và mã thoát đúng). Chỉ xảy ra khi compiler đã có lỗi nội bộ ở hai thân trở lên.
- **Tái hiện:** chèn `panic!` vào kiểm mượn hoặc hạ MIR cho vài thân trong tệp hơn 64 thân: bản tuần tự luôn nêu thân đầu, bản song song nêu thân của luồng được gom trước.
- **Sửa:** `gt-stack::map_parallel` giữ panic theo chỉ số và ném lại panic của chỉ số nhỏ nhất. Test `map_parallel_rethrows_the_panic_of_the_lowest_index`.

## FB-FLAGEXIT-1 — vòng thoát bằng cờ bị từ chối oan (2026-12-29, đã sửa)
Tìm nhị phân với `found` (E0702) và `⟳ ¬done ∧ i < n` (E0701) là chương trình đúng bị từ chối. Sửa: ADR-M8-28. Test: `gt-driver/tests/flag_exit.rs`.

## FB-AUTOPROBE-1 — module tên `r` làm `rig test --auto` bỏ qua mọi hàm (2026-12-29, đã sửa)
- **Mức:** mất kiểm (to tiếng: mỗi hàm in `BỎ QUA … E0205`), không báo sai.
- **Tái hiện:** `rig new --lib q`, thêm `src/r.gt` với một hàm công khai, `rig test --auto`: mọi hàm của cả gói bị bỏ qua.
- **Gốc:** tệp thử khai biến `r`, trùng tên module của người dùng ⇒ D7.
- **Sửa:** biến của tệp thử tên `auto_probe_value`. Test `a_module_with_a_short_name_is_still_auto_tested_fb_autoprobe_1`.

## FB-SIDECOND-1 — vế điều kiện phụ làm mất biến thể tự suy (2026-12-29, đã sửa)
`⟳ k < n / 2usize ∧ n <= s.len() { k ← k + 1usize; }` bị E0701. Sửa: ADR-M8-30. Test: `gt-driver/tests/side_condition.rs`.

## FB-WRITELEN-1 — ghi phần tử qua `&!` trong vòng làm vòng ngoài bị từ chối oan (2026-12-29, CHƯA SỬA; lời báo đã chỉ cách viết lại)
Nổi bọt, chèn, sàng, điền ma trận: `⟳ i < a.len() { … ⎇ … { a[j] ← x; } … }` bị E0701 vì độ dài bị quên sau phép ghi (cờ R9 §2 đang tắt).
Viết qua được: `n ≔ a.len();` trước vòng rồi so với `n`. Test lời báo: `gt-term/tests/diagnostic_hints.rs`.

## FB-NEWBIE-1 — 10 chương trình viết chỉ theo AI_GUIDE (2026-12-29)
Lần đầu 6 xanh, 4 đỏ; không lần nào nhận sai, cả 10 khớp bản tham chiếu Python sau khi viết lại. Nguyên nhân: viết `std::Vec` (lời E0201 nay chỉ cách),
đếm qua `*p` (E0701 nay chỉ cách), `Vec::len()` trong điều kiện/`↓`, `⟳ x in` cho `&T`, quét đoạn với `j` bắt đầu từ `i`. Đã bổ sung AI_GUIDE §4-§6.
Giới hạn bộ chứng minh (ba mục giữa và cuối) CHƯA sửa.

## FB-CONSTEXP-1 — chuỗi `□` gộp làm chương trình LLVM chạy theo cấp số nhân (2026-12-29, ĐÃ sửa cho giá trị ≤ 256 lá)
`□ C(i+1): (u32, u32) ≔ (C(i).0, C(i).1)`: `check` xanh, thông dịch 0,04 s, exe LLVM 30 hằng 1,0 s, gấp đôi mỗi hằng, 150 hằng quá 90 s.
Gốc: `gt-glirgen` gọi hàm của thân `□` ở MỖI lần dùng. Sửa (`gt-mir/src/const_values.rs::fold_aggregates`): hằng tuple/mảng/struct/enum dựng từ
hằng khác, tính ra được lúc biên dịch, được thay thân bằng việc dựng thẳng từ số. Chỉ khi thân chỉ có biến tạm, không rẽ nhánh/gọi/drop, không
mượn và không chuyển ra khỏi trường/chỉ số (bản đầu không có điều kiện này đã NUỐT lỗi E0407; bắt được bằng so bản cũ với bản mới).
CHƯA sửa: giá trị hơn 256 lá, lá `str`/`f64`, thân có biến hay rẽ nhánh. Test: `gt-mir/tests/const_aggregate.rs`.

## FB-DRAIN-1 — vòng rút `Vec` bằng `pop`/`truncate` tới rỗng bị từ chối oan (2026-12-29, đã sửa: ADR-M8-32)
`⟳ v.len() > 0usize { v.pop(); }` và `⟳ ¬v.is_empty() { … v.pop() … }` bị E0701. Cách vòng qua trước đây: `μn ≔ v.len(); ⟳ n > 0usize ↓ n`.
Cũng gồm `⟳ { ⌥ v.pop() … ⊠ }` (E0701 khi hàm không có `div`) và `Vec` là trường struct.

## FB-TRAITREC-1 — đệ quy đi qua phương thức trait bị từ chối oan (2026-12-30, ĐÃ sửa cho trường hợp một đích)
`walk<V: Visit>` ↔ `Visit::visit` có `↓` giảm bị E0703. Sửa: ADR-M8-33. Còn: hai đích trở lên, giá trị hàm, `Drop` trên chu trình. Test: `gt-term/tests/trait_recursion.rs`, `gt-driver/tests/trait_default.rs`.

## FB-DRAIN-2 — vòng rút `Vec` nhận oan khi độ dài đo qua tham chiếu trỏ chỗ khác (2026-12-30, đã sửa; lọt từ ADR-M8-32)
`r ≔ ⎇ c { &*v } ⇝ { pick(w) }; n ≔ Vec::len(r); v.truncate(n - 1usize);` và `μr ≔ &*v; p ≔ &!r; *p ← &*w; …` được M8 nhận (xanh) rồi chạy mãi.
Gốc: `drain.rs` coi `r` là `&v` khi local đó có đúng một phép GÁN bằng `&v`, bỏ sót đích lời gọi và ghi qua `&!r`. Sửa: "local này trỏ `v`"
là sự kiện theo luồng, mất khi local bị ghi hay bị mượn ghi, và phải đúng trên mọi đường. Test: `gt-term/tests/drain_loops.rs`,
`tests/fail/E0701_drain_ref_*.gt`.

`walk<V: Visit>` ↔ `Visit::visit` có `↓` giảm bị E0703. Sửa: ADR-M8-33. Hai đích trở lên: ADR-M8-34 (trần 16 bộ). Số đo để so sau (`gritc check`, 2026-12-30): một thân 15 vòng lặp gọi qua trait, dùng với 16 kiểu: 1,8 s; main c9bfd1d2 0,34 s nhưng main bác chương trình này nên hai số không cùng việc. 40 vòng: 15 s (main 5,7 s), cả hai đều bác. Còn: giá trị hàm, `Drop` trên chu trình. Test: `gt-term/tests/trait_recursion.rs`, `gt-driver/tests/trait_default.rs`.

## FB-ORLEN-1 — vòng `∨` đọc `.len()` trong thân bị từ chối oan (2026-12-30, ĐÃ SỬA)
`⟳ i < a.len() ∨ j < b.len() { … ⎇ i < a.len() … }` (vòng trộn của merge sort) bị E0701/E0702. Gốc: ADR-M8-14 chép khối thân theo từng đường vào mà giữ tên biến tạm, nên tạm `&*a` bị "gán hai lần", M7 không còn coi nó là cùng lát với `a`, mỗi lần đọc `a.len()` thành một độ dài riêng. Sửa trong `gt-term/src/split.rs`: tạm chỉ sống trong vùng chép được đặt tên mới ở mỗi bản. Test: `gt-term/tests/or_split.rs`. Lời gợi ý thêm ở f33e3bbd được bỏ vì không còn đúng.
Giới hạn còn lại: một hàm chứa từ khoảng 8 vòng trộn trở lên vẫn có vòng bị bác (trần biến của zone).

## FB-RAWREAD-1 — `raw_read` của prelude qua `check` nhưng không chạy được (2026-12-30, CHƯA sửa)
`ƒ main() → i32 ! ∅ { raw_read(0usize) }` được `gritc check` xanh; `run` thông dịch báo chưa hỗ trợ, backend LLVM từ chối
(`hàm không có thân MIR: $prelude::raw_read`). Không có exe nào được sinh nên không đọc được bộ nhớ (fail-closed).
`raw_read`, `Buf`, `Guard`, `mk_buf`, `mk_guard` là fixture cho test nằm trong prelude sản phẩm; bỏ hay giấu chúng phải sửa test trước.

## FB-REBORROW-1 — Gọi một hàm với `&!` làm mất biến trường trong cả hàm (2026-12-30; từ chối oan)

`ƒ f(p: &!P) { g(p); ⟳ p.pos < p.len { p.pos ← p.pos + 1usize; } }` bị E0701, kể cả khi `g` rỗng hay đứng sau vòng. Gốc: M7 bỏ biến trường của local bị mượn `&!` ở bất kỳ đâu (`analysis.rs`, `aliased`). Sửa trong gt-term cho nghĩa vụ dừng (ADR-M8-35). M7 (bỏ kiểm tra lúc chạy) vẫn mất theo dõi như cũ.

## FB-SIFT-1 — vòng đẩy xuống của đống `⟳ 2*i+1 < m` bị từ chối oan (2026-12-30)

`⟳ 2usize * i + 1usize < a.len() { … i ← c; }` bị E0701. Gốc: M7 không giữ được sự kiện về `2*i`. Sửa trong gt-term cho nghĩa vụ dừng (ADR-M8-36).

## FB-FIELDCOPY-1 — `q ≔ n.pos` (bất biến) từ kết quả lời gọi làm mất phép canh (2026-12-30, CHƯA sửa; từ chối oan)

`n ≔ one(pos); q ≔ n.pos; ⎇ q <= pos { ⊠; } pos ← q;` bị E0701; khai `μq` hoặc phân rã `(v, q) ≔ …` thì được nhận. So thẳng `n.pos <= pos` cũng bị bác.

## FB-SATSTEP-1 — bước `m ← m +^ p` dưới một cận bị từ chối oan (2026-12-30)

`μm ≔ p *^ p; ⟳ m < c.len() { c[m] ← true; m ← m +^ p; }` bị E0701, và lời nhắc lại chỉ sang độ dài lát. Gốc: M7 không giữ được "tổng bão hoà lớn hơn số hạng". Sửa trong gt-term cho nghĩa vụ dừng (ADR-M8-37).

## FB-TRAITREC-2 — ADR-M8-34 bác oan chương trình dừng mà trước đó được nhận (2026-12-30, CHƯA sửa)
Chương trình dưới được nhận trên `68c7e04d` và chạy xong (trả 7), bị E0702 từ `f49cede2`. Cạnh không giảm `u.visit(n)` chỉ có ở instance
`both<B, B>` (lối vào, không nằm trên chu trình), nhưng M8 gộp cạnh giữ nguyên biến thể theo HÀM nên thấy nó trên chu trình `both` ↔ `B::visit`.
Phía an toàn (bác), không phải lỗi soundness. Gặp ở fuzz đệ quy qua trait: 13 trên 30 000 chương trình sinh.

```
⊏ Visit { ƒ visit(&self, d: u64) → u64 ! ∅ ↓ d; }
▢ A { k: u64 }
▢ B { k: u64 }
ƒ both<V: Visit, U: Visit>(v: &V, u: &U, n: u64, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 { 0u64 } ⇝ { v.visit(d - 1u64) +% u.visit(n) } }
⊐ Visit for A { ƒ visit(&self, d: u64) → u64 ! ∅ ↓ d { self.k } }
⊐ Visit for B { ƒ visit(&self, d: u64) → u64 ! ∅ ↓ d { ⎇ d == 0u64 { self.k } ⇝ { both(self, &A { k: 1u64 }, 3u64, d - 1u64) } } }
ƒ main() → u64 ! ∅ { both(&B { k: 1u64 }, &B { k: 2u64 }, 5u64, 9u64) }
```

## FB-FLAGEXIT-2 — vòng trong có cờ chạy mãi mà `check` xanh (2026-12-31, đã sửa; lọt từ ADR-M8-28)
`⟳ i < n ∧ ¬done { μd ≔ false; ⟳ k < n ∧ ¬d { done ← j < n; ⎇ m == 77u64 { k ← k + 1u64; ⊡; } ⎇ m == 88u64 { d ← true; ⊡; } done ← true; } i ← i + 1u64; }`
với `f(3, 0)` được `gritc check` xanh và không dừng. Gốc: phép viết lại cờ chép đường sau `done ← true` của vòng ngoài đi qua đầu vòng trong, rồi khi mất
giá trị cờ thì rơi lại vào GIỮA thân vòng trong gốc. Chu trình đó không chạm đầu vòng trong gốc nên không bị đòi biến thể, còn vòng trong được phán
quyết trên chính thân đã viết lại. Sửa (`gt-term/flag_exit.rs`): đã chép đầu một vòng khác thì không được rơi vào giữa vòng đó; không chép được thì giữ
cạnh cũ, nên chỉ làm từ chối thêm. Test: `gt-term/tests/flag_exit_inner.rs`.

## FB-LOWBIT-1 — ADR-M8-43 nhận vòng chạy mãi khi biến mang phủ định bị ghi qua tham chiếu (2027-01-01, đã sửa trước khi vào main)
`⎇ a == 0u32 { ⊠; } μm ≔ 0u32 -% a; p ≔ &!m; *p ← 0u32; step ≔ band(a, m); i ← i + step;` trong `⟳ i < n` được `check` xanh và không dừng.
Gốc: luật đọc "`m` là `0 − a`" từ câu gán cuối, còn ghi `*p` không hiện thành câu gán vào `m`; cả bản viết lại lẫn bộ soát đều chỉ tìm câu gán.
Sửa (`gt-term/bits.rs`, `gt-term/step_check.rs`): biến bị mượn thì không tin câu gán của nó. Lọt qua lần đọc chéo vì chỉ thử đổi `a`, không đổi `m`;
bot review PR 101 chỉ ra. Test: `gt-term/tests/bit_steps.rs`.

## FB-LOWBIT-2 — ADR-M8-43 nhận vòng chạy mãi khi kết quả `bnot` bị ghi lại trước `+% 1` (2027-01-01; lỗ vào main qua PR 101, `1a8e161a`, sửa sau đó)
`μc ≔ bnot(i); c ← 0u32; μm ≔ c +% 1u32; i ← i + band(i, m);` trong `⟳ i <= 1000u32` được `check` xanh và không dừng (`m` là 1, `i` chẵn thì `band` bằng 0). Bản ghi `p ≔ &!c; *p ← 0u32` cũng vậy.
Gốc: nhánh `bnot(a) +% 1` kiểm đích lời gọi `bnot` là `c` nhưng không kiểm `c` còn nguyên tới phép cộng; cả bản viết lại lẫn bộ soát cùng thiếu. Thêm: bản viết lại lấy phép gán ĐẦU của biến mang phủ định (bộ soát lấy phép gán cuối nên chặn được).
Sửa (`gt-term/bits.rs`, `gt-term/step_check.rs`): `c` không bị gán, không bị mượn, không phải chính `a`; lấy phép gán cuối.

## FB-LOWBIT-3 — ADR-M8-43 nhận vòng chạy mãi khi đối số đọc giá trị cũ còn đối số sau ghi lại biến (2027-01-01; có trên main từ PR 101)
`μm ≔ z; ⟳ i <= 1000u32 { m ← z; i ← i + band(m, { m ← bnot(i) +% 1u32; i }); }` với `z = 0` được `check` xanh và không dừng: `band` nhận giá trị CŨ của `m` (0), bước là 0.
Gốc: cả luật lẫn bộ soát lần biến tạm về biến nguồn mà không hỏi biến nguồn có bị ghi sau lúc chép không, rồi đọc phép gán cuối của biến nguồn.
Sửa (`gt-term/bits.rs`, `gt-term/step_check.rs`): chỉ lần về khi không có phép ghi nào vào biến nguồn (gán hay đích lời gọi) sau lúc chép; bộ soát tự làm bằng cách đếm số lần ghi. Test: `gt-term/tests/bit_steps.rs`; tắt riêng một bên thì bên kia vẫn chặn.
Vì sao FB-LOWBIT-1..3 lọt: bộ soát được viết lại đúng giả định của luật ("giá trị biến = câu gán tìm thấy trong hai khối"), và bộ sinh chương trình chỉ đổi biến bằng câu lệnh đứng riêng, không bao giờ trong lúc tính đối số.

Oracle cho cả FB-LOWBIT-1..3: `gt-term/tests/lowbit_oracle.rs` (`GT_LOWBIT_PROGRAMS`, mặc định 1500): chương trình được nhận phải dừng khi thông dịch. Tắt riêng bản sửa của 1, 2 hay 3 thì oracle đỏ.
