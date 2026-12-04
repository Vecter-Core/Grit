# ROADMAP — hoàn thiện Grit (ĐỀ XUẤT, CHƯA DUYỆT; lập 2026-11-21, GÓI 12)

> Trạng thái: **đề xuất của người thực thi cho Giang.** Không mục nào ở đây là quyết định cho tới khi Giang duyệt. Mọi mục đụng `crates/`, `runtime/`, `lib/` đều cần lệnh bằng văn bản của Giang
> (AGENTS.md: Giai đoạn 2 và cú pháp/intrinsic mới bị cấm khi chưa có lệnh/ADR/hợp đồng TCB). Việc đã làm cùng gói này chỉ là tài liệu + test (xem `docs/STATUS.md` mục 8).
> Kế hoạch Giai đoạn 2 chi tiết (bốn dòng việc A–D, ADR nháp) vẫn ở `docs/PHASE2_PLAN.md` và `docs/PHASE2_ADR_DRAFTS.md`; tệp này là kế hoạch GẦN: từ `1.0.0-rc7` tới "viết được chương trình thật".

## 0. Phản biện danh sách "còn thiếu" của Giang (đã đối chiếu với mã, không chỉ với tài liệu)

| Ý trong danh sách | Kết luận | Bằng chứng đã kiểm |
|---|---|---|
| `Cap<Net>::connect`, `Cap<Env>::var`, `Cap<Clock>::now`, `Cap<Fs>::sub` "có chữ ký, check xanh, không chạy được" | **ĐÚNG** | khai báo ở `lib/core/prelude.gt:113,117,119,135`; backend chỉ hạ `arg/arg_count/open/read/write/read_all/write_*` (`gt-codegen-llvm/src/lower.rs:2156–2201`); còn lại rơi vào "hàm không có thân MIR" (`lower.rs:2252`) ⇒ thoát 3 |
| `Option::unwrap/is_some` cũng vậy | **ĐÚNG, thiếu trong danh sách** | `docs/SEED_LIMITATIONS.md` ("`check` XANH nhưng backend từ chối") |
| Backend từ chối `f32`, nhân/chia/kiểm tràn 128 bit, `Atomic<bool>`, `MulSat` | **ĐÚNG** | `lower.rs:718,1431` (f32), `1738,1745,1850` (128 bit), `1794` (MulSat), `2350` (Atomic bool). Riêng `f32`: **Giang đã cắt khỏi Phase 1 (Q79, 2026-10-14)** nên không phải thiếu sót |
| Không đọc stdin theo dòng | ĐÚNG | chỉ có `Cap<In>::read_all` |
| "Không có `?`" là lỗ hổng | **CẦN CHỈNH** | Giang đã **HOÃN** `?` (Q85) vì nhật ký capstone ghi "không cần": cả bốn capstone viết được không có `?` và không có phân rã tuple |
| "Không FFI là lỗ lớn nhất" | **ĐÚNG về tác động, SAI về thứ tự làm** | `⚠` ở mã người dùng hiện bị E1001 từ chối hoàn toàn (D21). Mở FFI trước khi có "unsafe có bằng chứng" (8.C) là phá fail-closed. FFI phải đứng SAU 8.C, không trước |
| `async`, `dyn`, macro | **KHÔNG nên làm** (hoặc để ngỏ vô hạn) | GRIT_PLAN D8 cấm macro/reflection; `dyn`/`async` đẩy đồng thời vào borrowck + effects + term + send, đổi mức tin cậy nhiều nhất cho ít lợi nhất |
| "Không kho gói" | ĐÚNG, nhưng **rủi ro chuỗi cung ứng** | kho gói cần chữ ký + capability manifest (GRIT_PLAN 8.F) trước khi cho phép cài; không làm sớm |
| "stdout không đệm" | ĐÚNG, nhưng **là quyết định của Giang (Q75)** | `KNOWN_LIMITATIONS.md:269`: đệm sẽ đổi ngữ nghĩa lỗi/abort. Cách đúng: thêm `flush` tường minh + bộ ghi đệm opt-in trong `lib/std`, KHÔNG đổi mặc định của `gt-rt` |
| "Máy này không dựng được vì không có rustc" | **KHÔNG ĐÚNG ở môi trường hiện tại** | `cargo 1.98.1` (đúng bản ghim) dựng được `gritc` không-LLVM trong 25 giây và chạy 160+ bộ test. Chỉ thiếu LLVM 20 (máy có 17/18) nên backend `llvm` và các test chạy nhị phân thật không dựng được ở đây |
| "Compiler lõi không đứng đầu danh sách" | **ĐỒNG Ý** | lõi đã có corpus 989 mẫu + oracle + đột biến; khoảng cách lớn nhất là bề mặt dùng được, không phải soundness |

Hai mục tôi **thêm** vào vì danh sách bỏ sót: (a) khoảng cách `check` xanh ↔ `build` đỏ (mục 1.1) là vấn đề trung thực của sản phẩm, không chỉ thiếu tính năng; (b) fuzz typechecker: đã có target `crates/gt-driver/fuzz/fuzz_targets/check.rs` nhưng `.github/workflows/fuzz.yml` chỉ chạy `lex` và `parse` ⇒ điều kiện cứng #2 chưa thể đạt.

## 0b. Kế hoạch hoàn thiện Giai đoạn 1 THEO TỪNG M (lệnh Giang 2026-11-21: "chỗ nào thừa gộp, chỗ nào thiếu viết", Giai đoạn 2 để sau)
Cách đo: viết chương trình theo idiom của Rust (thứ người viết sẽ thử trước), chạy `gritc check`, đếm cái bị từ chối oan; đọc nhật ký lỗi thật
(capstone/apps/USER_BUGS: E0702 ×11, E0902 ×4, E0301 ×3, E0403 ×2); dò mã lặp (cửa sổ 8 dòng chuẩn hoá trên `crates/*/src`: **2,6%** dòng —
mã nguồn KHÔNG thừa nhiều; phần thừa thật nằm ở test/tài liệu và đã dọn ở GÓI 12 phần đầu).

| M | Trạng thái | ĐÃ LÀM trong GÓI 12 (có test) | CÒN THIẾU — việc kế, theo thứ tự | Thừa / gộp |
|---|---|---|---|---|
| M1 lexer | đạt, đóng băng | golden `tests/lexer/all_tokens` (91 token) thay 2 test nội bộ | fuzz 24 giờ (điều kiện #2) | — |
| M2 parser/fmt | đạt, đóng băng | 11 mẫu compile-fail cho nhánh thông báo lỗi; bỏ test hình-dạng-AST | (edition) or-pattern `A \| B`, guard `⎇` trong nhánh, phân rã `(a, b) ≔`, `?` (Q85 hoãn): mỗi cái một ADR, gom MỘT đợt | — |
| M3 giải tên | đạt | — | — | — |
| M4 kiểu | đạt | **ép `&[T; N]` → `&[T]`** (ADR-C15) | `==`/`≠` cho tuple/`Option`/struct (E0301 ×3 trong nhật ký): suy `Eq` theo cấu trúc như `Copy` (ADR); `Ord` dùng toán tử `<` trên `T: Ord`; ép ở đuôi khối thân hàm | `TypesOutput` rỗng dựng 1 chỗ (`empty_output`) thay 2 |
| M5 MIR | đạt | hạ MIR khớp đặc tả §3a cho autoref/reborrow (gộp `stabilize`/`snapshot`) | — | — |
| **M6 mượn** | đạt có điều kiện | **mượn hai pha** (ADR-C14). Đo: 14/15 idiom Rust NLL đã qua TRƯỚC khi sửa; lỗ duy nhất là hai pha. Nay 15/15 | bộ sinh oracle sinh dạng `x.m(x.f)`; "problem case #3" (Polonius; Rust cũng từ chối) KHÔNG làm; region theo trường ADT (đang gộp mọi region của ADT: chặn oan hiếm) | — |
| M7 nghĩa vụ | đạt có điều kiện | quan hệ `/`, `%` (ADR-C16) | E0902 ×4: hợp đồng trên đối số KHÔNG Copy không hạ được lúc chạy ⇒ cho phép khi chứng minh được ở chỗ gọi, còn lại ĐỎ như cũ; nhân hằng (`x * 2`) bằng quan hệ tuyến tính có hệ số; đột biến tự động cho mã mới (đang chạy) | — |
| **M8 dừng** | đạt có điều kiện | vòng `x ← x / k`, Euclid `gcd(b, a % b)` | E0702 vòng nhân đôi (`x ← x * 2` tới cận); ngân sách 24 biến/hàm (AI_PITFALLS #2): cấp chỗ zone theo vòng thay vì theo hàm; vòng theo cờ bool (đúng là phải ĐỎ trừ khi có nhiên liệu) | — |
| M9 gritc/secret | đạt | — | — | — |
| M10 LLVM | đạt có điều kiện | — | **khai báo mà không hạ được** (`check` XANH, `build` mã 3): `Env::var`, `Clock::now`, `Fs::sub` (hạ), `Net::connect` (gỡ tới Giai đoạn 2), `Option::is_some/unwrap`; nhân/chia 128 bit; vòng khởi tạo `■` (NEXT_PRODUCT_BATCH #8) | — |
| M11 rig | đạt | — | — (kho gói là Giai đoạn 2) | — |
| M12 std | dở | `std::Slab` (ADR-C17); `Drop` người dùng chạy thật (ADR-C18 bước 1: cờ drop, glue thông dịch + LLVM) | `GlobalAlloc` + `Owned<T>` (ADR-C18 bước 2, cần hợp đồng TCB) ⇒ `Vec`/`HashMap` phần tử có Drop (bước 3); `split/trim/find/parse`, in/đọc `f64`, `read_line`, bộ ghi đệm opt-in (Q75 giữ mặc định) | — |
| M13 LSP | tối thiểu | — | hover kiểu, đi tới biến cục bộ (điều kiện #8) | — |

Những gì KHÔNG làm trong Giai đoạn 1 (đúng lệnh "Giai đoạn 2 cứ từ từ"): FFI, closure bắt biến, `async`/`dyn`, kho gói, SMT/kernel, backend x64, tối ưu ±5%.

## 0c. Kiểm kê GĐ1 2026-11-30 (Opus A; đối chiếu 0b + Đợt 1 + NEXT_PRODUCT_BATCH + STATUS với MÃ hiện tại bằng `target/release/gritc` dựng lại từ `9a38715`)
Giai đoạn 2 (GLIR→LLVM) do agent B làm song song; mục này CHỈ là GĐ1. "Đo" = lệnh đã chạy trong phiên này (mẫu ở thư mục tạm, kết quả ghi nguyên văn).

| Mục | Trước (đo 2026-11-30) | Sau phiên này | Bằng chứng |
|---|---|---|---|
| 1.1 khai mà không hạ: `Cap<Env>::var`, `Cap<Clock>::now`, `Option::is_some/unwrap`, `Host::fs` | `check` xanh, `build` mã 3 ("hàm không có thân MIR") | **LÀM** — hạ (TCB A2); `var` đổi chữ ký → `Option<&'static str>` | `9d901b6`; `prelude_lowered.rs` (quét MỌI hàm prelude không thân + mẫu `tests/pass/run_*.gt` chạy thật thông dịch + exe dev/release-o2) |
| 1.1 `Cap<Net>::connect`, `Cap<Fs>::sub` | `check` xanh, `build` mã 3 / ICE mã 2 | **GỠ** khỏi prelude ⇒ E0309 | `9d901b6`; `tests/fail/E0309_removed_*` |
| 1.1 fixture test trong prelude (`mk_buf`, `mk_guard`, `raw_read`, drop rỗng `Buf/Guard`) | `check` xanh, `build` mã 3 | **GIỮ** (danh sách khoá trong `prelude_lowered.rs`) | Quyết định Q-A3 dưới |
| 1.1b vòng khởi tạo `■` (NBP #8) | — | ĐÃ LÀM trước (FB-G2-01, E0703) | HISTORY, cổng `ab8e6fc` |
| NBP #1–#3 (`{detach}`, siết spawn, `declassify` cần `Cap`) | — | KHÔNG làm: quyết định cũ (ADR-C12 (b), ADR-C13 hoãn sang edition 2) | STATUS §8 |
| NBP #4 xoá `Secret` | — | ĐÃ LÀM (ADR-P2-03, TCB B6) | TCB_INTRINSICS B6 |
| NBP #6/#9 test giết đột biến gt-term | — | **LÀM một phần** (2026-12-01): `crates/gt-term/tests/mutants_gd1.rs` (chèn lỗi: đối số trỏ local ngoài bảng, callee không chữ ký ⇒ đồ thị bảo thủ). `has_back_edge` cụt = tương đương quan sát được (ghi `docs/MUT_GT_TERM_GOI10.md`). CHƯA chạy `tools/mut.py` trên gt-term sau thay đổi | `mutants_gd1.rs` |
| 1.2 đọc stdin theo dòng, `flush`, bộ ghi đệm | chỉ `read_all`; không có bộ ghi đệm | **LÀM một phần** (`67a0b9b`): `Vec<u8>::flush_to` (bộ ghi đệm opt-in, std); tách dòng/trường bằng `str::field_end` + `slice` trên `read_all` (không intrinsic). `read_line` tương tác (dòng-một từ tiến trình đang chạy) **DỪNG**: cần intrinsic runtime mới (Q-A6) | `std_bufout.rs`; đo in 1 triệu số release-o2: 0,749 s → 0,057 s ra tệp (×13), 0,334 → 0,069 s ra `/dev/null` (×4,8), stdout trùng md5 — ĐO MỘT LẦN, một máy |
| 1.3 nhân/chia 128 bit, `MulSat` | `u128 * u128` check xanh, build mã 3 | **LÀM một phần** (`2e9af22`): nhân 128 bit và `*^` mọi độ rộng hạ được (LLVM 18/20 x86-64, không cần `__multi3`); CHIA/dư 128 bit **LÀM** (2026-12-02, `14eef2f`): chia dài dịch-trừ 128 vòng INLINE trong `lower.rs` (`divrem128`), KHÔNG `__udivti3`/`__divti3` ⇒ không thêm thành phần liên kết, không hàm định nghĩa mới ngoài `!gt.instances` cho Guard; oracle `div128_oracle.rs` (30 ct × 16 phép, thông dịch ≡ LLVM dev/o2 ≡ Rust; đột biến `UGE→UGT` bị giết); sửa kèm: `MIN` có dấu 128 bit panic `1u64 << 127` trong codegen (chưa từng tới được vì chia 128 bị chặn). Backend `gt-glirllvm` CHƯA KIỂM (vẫn phát `udiv i128` trần ⇒ có thể cần `__udivti3` khi liên kết); CHƯA kiểm Windows | `mul128_sat_oracle.rs` |
| 1.4 / M4 `==`/`≠` tuple/Option/struct | E0301 "`==`/`≠` chưa hỗ trợ" | **LÀM** — `Eq` theo cấu trúc (Q-A1), `79a8794` | `struct_eq_oracle.rs` (40 ct × 16 cặp, thông dịch + exe dev/release-o2 ≡ mô hình Rust); 10 mẫu fail + 3 mẫu pass |
| M4 `Ord` dùng `<` trên `T: Ord` | E0301 | **LÀM** (`3487d47`): `#lang(ord)`, M4 `ord_compare`, M5 `ord_cmp` (gọi `Ord::cmp` rồi so thẻ `Ordering`) | `ord_cmp_oracle.rs` (30 chương trình × 16 phép) |
| M4 ép `&[T; N]` → `&[T]` ở đuôi thân hàm | E0301 | **LÀM** (`a1d10a1`); CHƯA cho đuôi từng nhánh `⎇`/`⌥` (ghi LANGUAGE_REFERENCE) | `tests/pass` |
| M7 E0902 (hợp đồng trên đối số không-Copy) | cho phép khi chứng minh được tại chỗ gọi | **LÀM** (`7449968`): sự kiện về TRƯỜNG nguyên của đối số (`⊳ v.n > 3`); chỉ local không bị mượn `&!`, không áp cho `⊲`; kết quả `CheckedBinaryOp` bị loại trừ tạm (nguyên nhân gốc CHƯA điều tra) | `field_facts_oracle.rs`, `field_facts.rs`, `docs/MUT_M7_FIELDS_GD1*.jsonl` (76 đột biến tự động, 23 sống đã phân loại) |
| M7 nhân hằng | ĐÃ CÓ cho hậu điều kiện (`x * 2` với `⊲ result < 2000` xanh) | — | `mulc.gt` |
| M8 vòng nhân đôi `x ← x * 2` | E0701/E0702 | **LÀM** (Q-A4), `6314175`; đột biến TỰ ĐỘNG 21: 18 giết, 2 sống tương đương có lập luận, 1 không biên dịch (`docs/MUT_M8_DOUBLING.jsonl`) | `tests/pass/term_doubling_loop.gt`, `E0701_doubling_from_zero`, `E0702_doubling_negative_start`; unit `scaled_self_assignment_shifts_the_zone_by_the_exact_range` |
| M8 ngân sách zone theo vòng (24 biến/hàm) | 20 vòng `i < n ↓ n − i` trong một hàm ⇒ E0702 + `limit_hint` | **DỪNG** (Q-A5) | `many_loops2.gt` |
| M12 `split/trim/find/parse` | `find`, `parse_*`, `[u8]::trim_ascii` có; `str::trim`, tách không có | **LÀM**: `str::trim/trim_start/trim_end/field_end`, `std::split_once` (`67a0b9b`) | `std2_lib.rs` (mô hình Rust ≡ thông dịch ≡ exe, ký tự nhiều byte) |
| M12 in/đọc `f64` | không có | **CHƯA** (in ngắn nhất đúng cần thuật toán lớn hoặc intrinsic) | — |
| M13 LSP hover kiểu / đi tới biến cục bộ | không có | **LÀM** (`1d70e42`): hover hiện kiểu biến/chỗ khai báo cục bộ; định nghĩa biến cục bộ trỏ chỗ khai báo | `tests/lsp.rs` |

### Quyết định (Opus A, 2026-11-30) — theo ủy quyền Giang cho Opus duyệt chính sách không vi phạm fail-closed/TCB nhỏ
- **Q-A1 `Eq` theo cấu trúc.** Chọn: trait đánh dấu `#lang(eq) ⊏ Eq { }`; tuple tự so được; `Option`/`Result`/`Ordering`/`IoError` có impl trong prelude; struct/enum người dùng CHỌN TƯỜNG MINH `⊐ Eq for X { }` (như `Copy`), M4 kiểm mọi trường so được (E0311), cấm kiểu secret/capability/bộ nhớ (E0313); M5 khai triển thành mượn chung hai vế + so lá/`BitAnd`/`Discriminant`+`SwitchInt` (đọc payload CHỈ khi thẻ bằng) ⇒ backend không đổi, KHÔNG thêm TCB. Chỗ so không được chứa tham số kiểu (MIR không đơn hình hoá). **Bỏ:** (a) suy `Eq` tự động cho MỌI struct (đổi nghĩa ngầm của kiểu có bất biến; lộ trường riêng); (b) so bằng ở backend (thêm TCB, hai backend phải khớp); (c) `T: Eq` generic (cần đơn hình hoá ở M5).
- **Q-A2 `Cap<Env>::var` đổi chữ ký** `→ usize` (vô nghĩa, không hạ được) thành `→ Option<&'static str>`; giá trị nằm trong bảng tay cầm `File` (rò rỉ có chủ đích ⇒ `'static` đúng). **Bỏ:** giữ `usize` (không có ngữ nghĩa); trả `Text` (cần Arena, nặng cho trường hợp thường).
- **Q-A3 Fixture test trong prelude** giữ, khoá bằng danh sách tên trong `prelude_lowered.rs` (build từ chối có kiểm soát, fail-closed). **Bỏ:** dời sang prelude riêng cho test (đúng hơn nhưng đụng golden MIR, E0407, E1001 — để đợt dọn).
- **Q-A4 Vòng nhân đôi:** M7 `Env::assign` nhận `x := k·x + c` (k ≥ 2, chỉ nhắc `x`) và dịch quan hệ zone của `x` trong khoảng `[(k−1)L + c, (k−1)H + c]` từ khoảng CŨ `[L, H]` (đúng toán học vì đường tràn đã abort). **Bỏ:** quan hệ đa diện/hệ số tổng quát (SMT — Giai đoạn 2).
- **Q-A5 DỪNG ngân sách zone theo vòng:** cấp chỗ zone khác nhau ở từng điểm chương trình là thiết kế lại miền trừu tượng của M7 (TCB lớn nhất); làm trong phiên ngắn có rủi ro soundness cao hơn lợi ích. Giữ giới hạn 24 + `limit_hint` (1.5).
- **Q-A6 DỪNG `read_line` tương tác:** cần intrinsic runtime mới (đọc tới `\n` không chặn toàn bộ stdin) = hợp đồng TCB riêng; dữ liệu đường ống dùng `read_all` + `field_end(…, 10u8)`. `Cap<Out>::flush` KHÔNG thêm: stdout không đệm (Q75) nên `flush` là no-op; bộ ghi đệm có `flush_to`.
- **Q-A7 CHƯA 128 bit:** hạ `mul/div i128` phụ thuộc `__multi3/__divti3/__muloti4` của compiler-rt/libgcc khi liên kết (thêm thành phần TCB, Windows chưa kiểm) — cần quyết định riêng về bộ liên kết; không làm trong phiên này.

## 1. Nguyên tắc xếp thứ tự
1. **Đóng khoảng "khai báo ≠ hạ được" trước khi thêm khai báo mới.** Một hàm trong prelude hoặc chạy được ở `build`, hoặc `check` phải ĐỎ.
2. **An toàn/bằng chứng trước tính năng**; cú pháp mới chỉ vào MỘT đợt "edition" (ADR-P2-01, đã ủy quyền 2026-11-20) sau khi lexer/parser mở băng và fuzz 24 giờ.
3. **Mỗi mục có tiêu chí xong đo được và test E2E** (mẫu corpus `.gt` + `gritc`; xem mục 4). Không báo xong khi chưa có cổng liền mạch xanh trên đúng mã đó.
4. Mỗi intrinsic/lang item mới cần dòng TCB + hợp đồng (`docs/TCB_INTRINSICS.md`) TRƯỚC khi viết mã.

## 2. Các đợt

### Đợt 1 — Khớp lời khai với thực tế (Phase 1, không cú pháp mới) — làm TRƯỚC
| # | Việc | Tiêu chí xong (đo được) | Phụ thuộc / TCB |
|---|---|---|---|
| 1.1 | Quyết định cho từng hàm khai báo mà chưa hạ: **hạ** (đề xuất: `Env::var`, `Clock::now`, `Fs::sub`) hoặc **gỡ khỏi prelude** (đề xuất: `Net::connect`, để Giai đoạn 2); `Option::is_some/unwrap` cần quyết định riêng (hợp đồng `⊳ self.is_some()` không kiểm được lúc chạy, FB-6) | Test E2E duy nhất: quét `lib/core/prelude.gt` và `lib/std`; mỗi hàm không thân phải có mẫu `tests/pass` chạy được ở `gritc build` HOẶC không còn trong prelude. `SEED_LIMITATIONS` hết dòng "`check` XANH nhưng backend từ chối" | mỗi intrinsic được hạ = một dòng TCB mới + hợp đồng; việc ĐỌC mã runtime cần reviewer |
| 1.1b | Cùng loại "check xanh, build đỏ": vòng khởi tạo `■ X ≔ f()` mà `f` đọc `X` (`NEXT_PRODUCT_BATCH` #8, GÓI 11) ⇒ thêm kiểm đồ thị khởi tạo static để ĐỎ ngay ở `check`; kèm `NEXT_PRODUCT_BATCH` #1–#4 (`{detach}`, `declassify`, xoá `Secret`) | mẫu `tests/fail` mới; `check` ĐỎ | M4/M8; ADR-C12/C13 |
| 1.2 | `Cap<In>::read_line`, `Cap<Out>::flush` (stdout **vẫn không đệm** theo Q75) và bộ ghi đệm opt-in trong `lib/std` | mẫu đọc stdin từng dòng chạy ở dev và release-o2; benchmark in 1 triệu số: ≥ 3× nhanh hơn không đệm | `gt-rt` (nhóm CAO) |
| 1.3 | Backend: nhân/chia/kiểm tràn 128 bit và `MulSat` (hoặc ĐỎ ở `check` nếu không hạ) | mẫu `u128` chạy và khớp mô hình Rust trong `llvm_diff*`; không còn "cần `__multi3`" | `lower.rs`; IR Guard phải biết lời gọi mới |
| 1.4 | `==`/`≠` cho tuple/struct/`Option` bằng derive tường minh hoặc impl `Eq` trong std | cần ADR trước (đổi ngữ nghĩa so sánh) | **cần Giang**: ADR |
| 1.5 | Thông báo E0702/E0701 khi vượt 24 biến nêu đúng nguyên nhân (đã có `limit_hint`): kiểm lại với `apps/` | 3 app mẫu không còn cần "nhiên liệu" ngoài ý muốn | `gt-term` |

### Đợt 2 — Thư viện chuẩn đủ cho công cụ ~500 dòng (`lib/std` viết bằng Grit; KHÔNG cú pháp mới)
`Drop` người dùng được hạ (ADR) → `Vec`/`HashMap` chứa phần tử không-Copy, xoá từng phần tử; in/đọc `f64`; `split/trim/find/parse`; JSON ra cây giá trị; `BTreeMap`. Tiêu chí: viết lại 2 capstone dùng `HashMap<K, V>` không-Copy, khớp bản tham chiếu Rust từng byte; thư viện đi qua CÙNG cổng như mã người dùng (không thuộc TCB).
Phụ thuộc: `Drop` (hiện "bị bỏ qua", `KNOWN_LIMITATIONS.md:233`) — **việc lớn nhất của đợt này**, cần ADR và oracle M6 mở rộng.

### Đợt 3 — "Edition": cú pháp mới trong MỘT đợt (cần ADR + Giang duyệt từng ký hiệu)
Thứ tự đề xuất theo rủi ro tăng dần: toán tử bit (đã có hàm, chỉ thêm cú pháp) → phân rã tuple trong `≔` → `?` (desugar thành `⌥`+`return`, **Q85 đang hoãn**) → closure KHÔNG bắt biến (con trỏ hàm có tên viết gọn) → closure bắt biến (đụng borrowck + effects + term + send: lớn nhất, đặt cuối).
Điều kiện vào (ADR-P2-01): lexer/parser mở băng, fuzz 24 giờ MỘT lần; corpus pass/fail + round-trip `fmt` cho từng cú pháp; không đổi phán quyết chương trình cũ.

### Đợt 4 — Ra ngoài thế giới (Giai đoạn 2; mỗi mục một ADR)
8.C `unsafe` có bằng chứng (mở `⚠`, nghĩa vụ `⊢`) → FFI/`extern` (libc, SQLite, OpenSSL…) → `Cap<Net>` thật → kênh/`join`/thread pool (8.D, sau ADR-C12). **FFI là mục tăng TCB nhiều nhất: không bắt đầu trước 8.C.**

### Đợt 5 — Hệ sinh thái
Kho gói có chữ ký + khai báo capability (8.F); `gritc lsp` đủ hover/định nghĩa cục bộ/hoàn thành; bản cài một lệnh (`tools/install.sh` đã có cho Linux); REPL (thấp nhất).

### Đợt 6 — Hiệu năng
Đưa `release-o2` thành mặc định chỉ khi cổng xanh cả hai backend (Q82, ADR-036); mục tiêu ±5% so với C/Rust (8.G) là Giai đoạn 2, chưa đo được.

## 3. Việc chặn mọi đợt (không phải tính năng)
- Cổng Linux rc7 CHƯA chạy; GitHub bị đình chỉ (Actions khoá, không push) — `docs/STATUS.md` mục 5.
- Fuzz 24 giờ cho lexer + parser (+ typechecker, chưa có trong `fuzz.yml`); đọc mã chéo cho ≈ 63.000 dòng checker; hai phiên capstone sạch. Đây là điều kiện nhãn `1.0.0-seed`, không phải của ROADMAP này.

## 4. Cách kiểm thử (áp dụng cho mọi mục ở trên)
Quyết định của Giang 2026-11-21: **E2E trước, test nội bộ sau cùng.**
1. Mỗi hành vi ngôn ngữ/thư viện mới = một hoặc vài mẫu `.gt` trong `tests/{pass,fail,warn}` (dòng `// expect:`). `crates/gt-driver/tests/corpus_e2e.rs` chạy `gritc check --json` trên TOÀN BỘ corpus và đòi **đúng một** mã lỗi kỳ vọng. Không viết Rust mới cho việc này.
2. Hành vi chạy (đúng/sai kết quả) = chương trình chạy ở `llvm`/`interpreter` so với MÔ HÌNH ĐỘC LẬP (bộ sinh + oracle đã có: `llvm_diff*`, `std_lib`, capstone).
3. Test hồi quy chi tiết CHỈ viết khi có lỗi thật (FB-xx hoặc USER_BUG): test ĐỎ trước, sửa sau trong commit riêng (AGENTS.md).
4. Tìm sập bằng fuzz (lexer/parser/**check**), không bằng test viết tay thêm.
5. Cấm: test chỉ kiểm cấu trúc dữ liệu nội bộ (hình dạng AST, tên trường, `NodeId`), test lặp lại logic của hàm vừa viết, test `#[ignore]` chỉ để in ra.

## 0d. Hạng mục còn lại của Giai đoạn 2 — thứ tự và người làm (Opus, 2026-12-02; XẾP LẠI cùng ngày theo "Quyết định ủy quyền 2026-12-02" ở `docs/PHASE2_ADR_DRAFTS.md` (QĐ-1…QĐ-6); không đổi nhãn TCB/READINESS) — CẬP NHẬT 2026-12-03 theo QĐ-7 (mục 1 ĐÃ LÀM, thêm 1b và 10a, mục 8 thêm lớp "lời gọi phân kỳ"); CẬP NHẬT 2026-12-03 theo ADR-P2-13 (10a ĐÃ LÀM; #10/#11 chi tiết hoá thành S1…S14, KHÔNG đổi thứ tự: I/O trước `spawn`)
Nguyên tắc xếp: (1) lỗ an toàn còn mở (D12/D13/deadlock) trước mọi thứ; (2) bằng chứng (đột biến/bộ sinh/fuzz/TSan/Windows) cho bản sửa đã vào trước tính năng mới; (3) tính năng nhỏ không TCB trước mở rộng IR. Nhãn: **S** = Sonnet làm theo kế hoạch có sẵn; **O** = Opus duyệt/thiết kế; **G** = cần Giang (máy/duyệt/chọn người). Trạng thái "đã làm" CHÉP từ `docs/HISTORY.md` (cổng xanh `2832efe`), không đo lại.
| # | Việc | Vì sao ở vị trí này | Tiêu chí xong (đo được) | Nhãn |
|---|---|---|---|---|
| 1 | ~~**V3-14c**~~ ĐÃ LÀM `cd9c205` (FB-V3-14c; cổng clone sạch `fb397f0` XANH theo HISTORY): luật một chỗ ở `gt_mir::secret` (không phải `gt-dataflow` — tránh chu trình; QĐ-7 (1) CHẤP NHẬN), codegen LLVM + thông dịch MIR tiêu thụ; Secret còn sống tại lời gọi phân kỳ = giới hạn chấp nhận (QĐ-7 (3)) | — | — | S |
| 1b | V3-14c bằng chứng + gia cố (QĐ-7 việc 1–2): ICE khi `divergent_wipes` khác rỗng ở nhánh intrinsic của `Cg::call`; `tools/mut.py` trên `gt-mir/src/secret.rs` + vùng V3-14c của `lower.rs`/`interp.rs` | bằng chứng cho bản sửa D13 đã vào (nguyên tắc 2); rẻ | sổ `docs/MUT_V3_14C.jsonl` ≥ 1/2 tự động, sống được giết hoặc có lập luận; cổng xanh | S |
| 2 | **ADR-P2-12**: E0502 khi hàm truyền cho `Mutex::with` có `div` (QĐ-2) | V3-18: chương trình XANH treo; sửa nhỏ một hàm (`check_lock_order`) | 4 mẫu fail + 1 pass (ĐỎ trước); đếm chương trình bị từ chối mới trên `tests/pass`/`apps`/`examples`/capstone = 0 (nếu > 0: dừng, báo O); đột biến tự động ≥ 1/2; KNOWN_LIMITATIONS/E0502 cập nhật | S |
| 3 | Rà lớp FB-P2-05 (kiểm tính chất kiểu trước khi suy diễn xong) + oracle cấu trúc xoá Secret cho MIR→LLVM (QĐ-1) | cùng lớp với hai lỗi D13 đã gặp; test hiện của V3-14a yếu | lưới `struct_eq_oracle` mở rộng `< ≤ > ≥`, `[v; N]`; oracle "mọi `alloca` chứa Secret có `store` ⇒ được xoá" xanh trên corpus + bộ sinh; mọi vi phạm ⇒ FB | S |
| 4 | Bằng chứng V3-12: `tools/mut.py` vùng `b696d7a`/`e34de76` + `gt-term`; mở rộng bộ sinh M7/M8; `f07c` dưới `--checks=proven`; đo E0702 mới | AGENTS: M7/M8 cần ≥ 1/2 đột biến tự động + bộ sinh — chưa có | sổ `docs/MUT_V3_12*.jsonl`; sống có lập luận; bộ sinh mới 0 lệch | S |
| 5 | Khoá `Atomic<i128>`/`<u128>` bị cấm bằng mẫu; gợi ý đường thoát trong thông điệp E0303 (f64 pattern) và E0309 (`[v; N]`) (QĐ-3/4/6) | rẻ; đã quyết, chỉ khoá hành vi + tài liệu | mẫu `tests/fail`/`tests/pass` mới xanh trong `corpus_e2e` | S |
| 6 | ~~`static` trong GLIR S6~~ ĐÃ LÀM 2026-12-03 (`docs/MUT_GLIR_STATIC.jsonl`: 150, 100% tự động, 11 sống: 8 tương đương có lập luận, 3 chưa giết; S5 không làm; cổng đầy đủ CHƯA KIỂM): `static` trong GLIR: S5 (chỉ nếu số đo cần), S6 đột biến tự động (ADR-P2-02 Q8); S1–S4 ĐÃ LÀM (`static_gen` 120 seed 0 lệch) | đang dở, thiết kế đã chốt | `docs/MUT_GLIR_STATIC*.jsonl` ≥ 1/2 tự động | S |
| 7 | `parse_f64` trong `std` (thuần Grit, đường chậm đúng làm tròn; QĐ-6) | khép vòng in↔đọc `f64`; không TCB | oracle ≥ 100 000 chuỗi so BIT với Rust; vòng `fmt_f64→parse_f64` đồng nhất 3396 giá trị; thông dịch ≡ LLVM | S |
| 8 | ~~(i′) vế 4~~ ĐÃ LÀM 2026-12-03 (bảng theo lớp + ngưỡng chỉ-giảm trong `corpus_exe`; số ở `GLIR_DIEU_KIEN_I.md` §2; cổng đầy đủ CHƯA KIỂM): (i′) vế 4: bảng "không hạ được qua GLIR theo lớp" (lớp "lời gọi phân kỳ" là một dòng riêng — QĐ-7) khoá ngưỡng chỉ-được-giảm (QĐ-5) | (i) chỉ được nói "toàn corpus" khi mẫu số công khai | `corpus_exe`/`glir_cover` in và khoá bảng; `GLIR_DIEU_KIEN_I.md` §2 cập nhật số đo | S |
| 9 | ~~Fuzz `check` vào CI + điều tra timeout 37 s~~ ĐÃ LÀM 2026-12-03 (workflow chưa chạy trên GitHub; timeout = mẫu FB-V3-45 chậm ≈ 25 lần dưới ASan, KHÔNG phải hồi quy; giờ tích luỹ vẫn ~13 phút): Fuzz `check` vào `.github/workflows/fuzz.yml`; điều tra timeout 37 s (chạy lại trên máy rảnh); fuzz cục bộ dài hơn | điều kiện #2 GRIT_PLAN | target `check` trong CI/cục bộ; timeout phân loại có số; giờ tích luỹ ghi STATUS | S (24 giờ qua đêm: G) |
| 10a | ~~Hạ lời gọi phân kỳ trong `gt-glirgen`~~ ĐÃ LÀM `f67ecca` (ĐỎ) + `ebad6b3` (theo HISTORY; nằm trong cổng clone sạch `f178b61` XANH 1153/0/259 — tổ tiên kiểm bằng `git merge-base`): `divergent_call_wipes` dùng chung, `core::abort` ⇒ `Abort("abort")`, hàm có thân ⇒ `call` + `Abort("unreachable")`; `core::exit` vẫn `Unsupported` có đếm ⇒ ADR-P2-13 S2 (nay ĐÃ LÀM) | — | — | S |
| 10 | I/O + `core::exit` qua GLIR — **thiết kế CHỐT ở ADR-P2-13** (`docs/PHASE2_ADR_DRAFTS.md`; danh sách 15 hàm runtime mô hình hoá ĐÃ DUYỆT §3.1; `Clock` không mô hình; thông dịch MIR có `core::exit`, không có I/O). Thứ tự bước: ~~S1 `exit` thông dịch MIR~~ ĐÃ LÀM 2026-12-03 (`eae6747` ĐỎ + sửa; cổng đầy đủ CHƯA KIỂM) → ~~S2 `exit` GLIR~~ ĐÃ LÀM 2026-12-03 (ĐỎ `2a12b14`, sửa `11befe8`; lớp "core::exit" của (i′) vế 4: 5 → 0; `docs/MUT_GLIR_EXIT.jsonl` 31, 16 tự động; cổng đầy đủ CHƯA KIỂM) → ~~S3 bộ so `Obs` (byte stdout/stderr + trạng thái)~~ ĐÃ LÀM 2026-12-03 (`support::{Obs, obs_eq, run_obs, glir_obs, mir_obs}`, `corpus_exe` so `Obs`; cổng đầy đủ CHƯA KIỂM) → ~~S4 W1 ra + đối số~~ ĐÃ LÀM 2026-12-03 (ĐỎ `567bb9e`, sửa: commit `feat(0d #10 S4)` kế tiếp; `corpus_exe` 110 so được (3 đường `Obs` ≡, `Unmodeled` 0), lớp "I/O capability" của (i′) vế 4: 11 → 10 (trong đó 2 là `Clock`, nay là lớp riêng "đồng hồ (không tất định)" theo D3 ⇒ 9 → 8 không tính `Clock`); cổng đầy đủ CHƯA KIỂM) → ~~S5 W2 vào (stdin/tệp/env)~~ ĐÃ LÀM 2026-12-03 (ĐỎ `98b1179`, sửa: commit `feat(0d #10 S5)` kế tiếp; `corpus_exe` 124 so được, lớp "I/O capability" của (i′) vế 4: 8 → 0; §3.4 31 = 31; cổng đầy đủ CHƯA KIỂM) → ~~S6 khung `apps/`+`examples/`~~ ĐÃ LÀM 2026-12-03 (ĐỎ `159a840`; hạ được 7/10 dự án, 28/28 ca ≡, 0 lệch; todo/json/sha256 chưa hạ được, ngoài phạm vi I/O; cổng đầy đủ CHƯA KIỂM) → ~~S7 W3 `fs_write`~~ ĐÃ LÀM 2026-12-03 (ĐỎ `b54b1ec`, sửa: commit `feat(0d #10 S7)` kế tiếp; `corpus_exe` 125 so được, `written` ≡ ba đường, `Unmodeled` 0; bảng `apps/` vẫn 7/10 — `apps/todo` chặn bởi `BinaryOp trên kiểu không nguyên` (`&str == &str`, ngoài ADR), `csv2json` không dùng `write`; cổng đầy đủ CHƯA KIỂM) → ~~S8 đột biến tự động I/O + exit~~ ĐÃ LÀM 2026-12-03 (`docs/MUT_GLIR_IO.jsonl` 146 = 130 `tự động` + 16 `tay`; 134 giết, 12 sống có lập luận; cổng đầy đủ CHƯA KIỂM) | mở khoá phần lớn `apps/`/`examples/` cho (i′); không lệnh GLIR mới | theo bảng §5 ADR-P2-13: bốn đường ≡ (không I/O) / ba đường `Obs` ≡ (có I/O) trên mọi chương trình corpus hạ được, `Unmodeled` đếm và = 0 trên corpus; lớp "core::exit"/"I/O capability" của (i′) vế 4 giảm đúng số đo; bảng `apps/`+`examples/` ngưỡng chỉ-được-tăng; `docs/MUT_GLIR_IO.jsonl` ≥ 1/2 tự động; cổng xanh sau S2, S6, S8 | S (O đã duyệt) |
| 11 | `spawn` trong GLIR — **thiết kế CHỐT ở ADR-P2-13 §4** (sửa QĐ-6: hộp `{a}`, bước đệm `gt.tramp.k` gọi TRỰC TIẾP; `Opd::Func` chỉ ở đối số 0 của `gritrt_spawn`, G0113/G0114; mô hình háo hức CHẶT D5; không luật Guard/TCB mới). Bước ~~S9 IR~~ ĐÃ LÀM 2026-12-04 (ĐỎ `b955277`, sửa `7dbe949`) — **S9 ĐÃ DUYỆT** (Opus 2026-12-04, ADR-P2-13 §10: giữ cạnh G0112-spawn, sửa FB-S9a ĐỎ `4ab2010`/sửa `ba69c68`, nhận 2 khoá tạm tới S10/S11; cổng đầy đủ CHƯA KIỂM) → ~~S10 mô hình interp~~ ĐÃ LÀM 2026-12-04 (ĐỎ `6299c19`, sửa `8c752d0`; cổng đầy đủ CHƯA KIỂM) → ~~S11 GLIR→LLVM~~ ĐÃ LÀM 2026-12-04 (ĐỎ `b31c013`, sửa `12243dd`) — **S10/S11 ĐÃ DUYỆT** (Opus 2026-12-04, ADR-P2-13 §11: mô hình D5′ + unlock theo người giữ, sửa FB-S10a/b/c ĐỎ `ac3e4b2`/sửa `0ebb1d0`, FB-S11a sửa `99d54b2`; cổng đầy đủ CHƯA KIỂM) → ~~S12 glirgen~~ ĐÃ LÀM 2026-12-04 (ĐỎ `832bca5`, sửa `5f4df4d` + commit kế; lớp "spawn" của (i′) vế 4: 7 → 0; `corpus_exe` 135 so được; cổng đầy đủ CHƯA KIỂM) → ~~S13 `spawn_gen` + TSan + corpus R = 5~~ ĐÃ LÀM 2026-12-04 (120 seed 0 lệch, TSan 0 báo cáo; corpus: 10 chương trình spawn ×5 lần, 0 phụ thuộc lịch; ĐỎ `cc38db4`, sửa `402a707`) → ~~S14 đột biến~~ ĐÃ LÀM 2026-12-04 (`docs/MUT_GLIR_SPAWN.jsonl` 314 dòng: 199 tự động/115 tay, 268 giết/35 sống có lập luận/11 không biên dịch; ca giết mutant `46aed00`; cổng đầy đủ CHƯA KIỂM) | mở rộng IR (ứng viên TCB) ⇒ sau I/O | ca âm verifier/interp đúng mã; `spawn_gen` ≥ 100 seed 0 lệch, 0 hết nhiên liệu/quá hạn; TSan cục bộ 0 báo cáo; corpus `spawn`: lớp "phụ thuộc lịch" đếm; đột biến tay §6 đều bị giết; `docs/MUT_GLIR_SPAWN.jsonl` ≥ 1/2 tự động | S (O đã duyệt S9, S10/S11) |
| 12 | Đột biến tự động còn thiếu (gt-glirllvm vùng `lower`: 8 sống L278…L899; glirgen f64/Atomic/Mutex; `gt-layout`); sửa `mut.py` chạy `ops_exe` trên Linux (`TEMP`) | `GLIR_DIEU_KIEN_I.md` §5 mục 4 | ≥ 1/2 tự động, sống được phân loại | S |
| 13 | Golden GLIR toàn corpus; GLIR ở release/release-o2 (Guard-post sau tối ưu) | điều kiện (ii) + §5 trước khi xét TCB | golden khoá từng byte; Guard-post sau tối ưu xanh | S (O duyệt) |
| 13b | ~~ADR-P2-13 §13 S15 (`Option::is_some/unwrap`) + S16 (`Repeat` n > 64 ⇒ vòng) + FB-S15a~~ ĐÃ LÀM 2026-12-04 (HISTORY; cổng đầy đủ CHƯA KIỂM): lớp "prelude chưa mô hình" 2 → 0, `glir_apps` 8/10; S17 (`&str ==`) + S18 (kiểu đệ quy qua `Ref`) + S19 (đột biến) ĐÃ LÀM 2026-12-04 (xem 13c) | — | — | S |
| 13c | ~~ADR-P2-13 §13 S17 (`&str ==`) + S18 (kiểu đệ quy qua `Ref`) + S19 (đột biến) + FB-S17a~~ ĐÃ LÀM 2026-12-04 (HISTORY; cổng đầy đủ CHƯA KIỂM): `glir_apps` 10/10 hạ được, ca ≡ 40/40; lớp "khác" 0; đột biến `docs/MUT_GLIR_S17_S19.jsonl` (37 tự động/17 tay) | — | — | S |
| 13d | ~~ADR-P2-13 §14.7 C1 (mẫu E2E đệ quy qua `Ref` có `Secret`/`Cell`) + C2 (KNOWN_LIMITATIONS chu trình `Vec`/`Owned`) + C3~~ ĐÃ LÀM 2026-12-04 (HISTORY; cổng đầy đủ trên mã này CHƯA KIỂM): 5 mẫu `glir_recursive_ref_*` mới, 0 lệch, không FB; `glir_cover` 3875/21972, `corpus_exe` so được 160, T1 18329/295, golden +5 dòng; hạn chế mới ghi: nút tự tham chiếu có Secret + Cell bị E0404 (bộ mượn bất biến theo vùng với `Cell`) | §14.7 ADR-P2-13 | 5 mẫu + 2 test ba đường/số xoá + ngưỡng nâng | S |
| 14 | COFF/Windows cho `gt-glirllvm` (`corpus_exe`, `ops_exe`, `statics_exe`) | điều kiện (iii) ADR-P2-02 | ba bộ xanh trên Windows, so số với Linux | G (máy) + S |
| 15 | Đọc chéo khác họ cho `gt-layout`/verifier GLIR/luật `irnorm`/vùng V3-12; Obligation-ID trong GLIR | điều kiện TCB; (i′) vế 5 | báo cáo đọc chéo; ADR Obligation-ID | G (đọc chéo), O (Obligation-ID) |
| — | ĐÃ LÀM (theo HISTORY, cổng `2832efe`): TSan `gt-rt` cục bộ (clone sạch `1710c44`, 0 báo cáo — CI CHƯA); chia/dư 128 bit LLVM + GLIR→LLVM (Windows CHƯA KIỂM) | — | — | — |
| — | KHÔNG xếp lịch: `f32` (E0319 giữ; mở lại khi có nhu cầu thật, ADR edition, theo khuôn f64); `Atomic<i128>` hỗ trợ thật (cấm, QĐ-6) | QĐ-6 | — | — |
