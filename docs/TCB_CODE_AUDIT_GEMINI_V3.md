# Đọc mã đối kháng KHÁC HỌ model — Đợt 3 (V3): rà soát toàn bộ kho mã nguồn (Họ Gemini, 2026-12-01)

**Reviewer:** Họ model **Gemini** (**KHÁC HỌ** với tác giả chính Claude; nhánh `model-gemini-neon`).  
**HEAD đọc và xác minh thực nghiệm:** `82e13e5` (`origin/main` sau PR #21; đọc nền toàn bộ kho mã tại `e268cc1`, tiếp tục đọc trọn vẹn toàn bộ diff PR #21 `e268cc1..82e13e5` gồm `gt-glirllvm`, `field_facts`, `Eq`/`Ord`, `gt-glirgen`, `lsp.rs`, `gt-rt`, và **chạy xác minh lại toàn bộ mẫu tái hiện trên `82e13e5`**).  
**Nguyên tắc tuyệt đối:** **CHỈ ĐỌC — KHÔNG SỬA BẤT KỲ MÃ NGUỒN, TEST, CÔNG CỤ HAY TRẠNG THÁI TCB/STATUS NÀO** (chỉ thêm duy nhất báo cáo này).  
**Môi trường xác minh:** Linux Ubuntu 24.04 x86_64, `clang-20` / `llvm-20` (20.1.2), Rust 1.98.1, `runtime/gt-rt` release + `target/release/gritc` (`1.0.0-rc7`, `doctor: XANH`, exit 0) + `target/release/rig` dựng sạch trên `82e13e5`.

> **Tuyên bố trung thực (`docs/SAFETY_CLAIMS.md` §6):** Báo cáo này là kết quả đọc mã đối kháng độc lập (khác họ model) kết hợp thực nghiệm tái hiện trên Linux x86_64 — **KHÔNG phải chứng minh hình thức**, **KHÔNG đổi trạng thái TCB/STATUS**, và **KHÔNG thay thế kiểm tra trên Windows/ARM64 hay chạy cổng/fuzz đầy đủ**. Mọi khẳng định chưa chạy thực nghiệm được gắn nhãn rõ là **Xác nhận qua đọc mã** hoặc **`CHƯA KIỂM`**.

---

## 1. Bảng kiểm kê phạm vi đọc mã toàn kho (HEAD `82e13e5`)

Mọi tệp mã nguồn sản phẩm (không tính `tests/`) trong cả **27/27 crate**, runtime, thư viện chuẩn và extension VS Code đều đã được đọc trực tiếp từng dòng; riêng `tools/` đọc sâu 10 script cổng/xác minh cốt lõi (89 script phụ/test còn lại là `CHƯA KIỂM`).

| Thành phần | Tệp (`82e13e5`) | Dòng (`82e13e5`) | Phạm vi đọc |
|---|---:|---:|---|
| `crates/gt-ast/src` | 6 | 839 | 100% |
| `crates/gt-borrowck/src` | 4 | 1 867 | 100% |
| `crates/gt-codegen-llvm/src` | 2 | 4 207 | 100% (gồm diff PR #21) |
| `crates/gt-conc/src` | 1 | 235 | 100% |
| `crates/gt-dataflow/src` | 4 | 1 636 | 100% |
| `crates/gt-diag/src` | 7 | 901 | 100% |
| `crates/gt-driver/src` | 10 | 3 283 | 100% (gồm diff PR #21) |
| `crates/gt-effects/src` | 1 | 404 | 100% |
| `crates/gt-fmt/src` | 3 | 1 313 | 100% |
| `crates/gt-glir/src` | 6 | 2 966 | 100% (gồm diff PR #21) |
| `crates/gt-glirgen/src` | 2 | 3 634 | 100% (gồm diff PR #21) |
| `crates/gt-glirllvm/src` | 1 | 1 191 | 100% (crate mới PR #21) |
| `crates/gt-guard/src` | 1 | 525 | 100% (gồm diff PR #21) |
| `crates/gt-kernel/src` | 4 | 594 | 100% |
| `crates/gt-layout/src` | 1 | 174 | 100% |
| `crates/gt-lexer/src` | 4 | 1 225 | 100% |
| `crates/gt-llvm/src` | 2 | 70 | 100% |
| `crates/gt-mir/src` | 9 | 7 001 | 100% (gồm diff PR #21) |
| `crates/gt-oblig/src` | 10 | 7 500 | 100% (gồm diff PR #21) |
| `crates/gt-parser/src` | 6 | 2 529 | 100% |
| `crates/gt-resolve/src` | 6 | 2 305 | 100% |
| `crates/gt-secrets/src` | 1 | 591 | 100% |
| `crates/gt-span/src` | 1 | 231 | 100% |
| `crates/gt-stack/src` | 1 | 59 | 100% |
| `crates/gt-term/src` | 1 | 1 245 | 100% (gồm diff PR #21) |
| `crates/gt-types/src` | 16 | 7 998 | 100% (gồm diff PR #21) |
| `crates/rig/src` | 7 | 1 829 | 100% |
| `runtime/gt-rt/src` | 1 | 1 339 | 100% (gồm diff PR #21) |
| `lib/core` + `lib/std` | 4 | 1 047 | 100% (gồm diff PR #21) |
| `editors/vscode` | 4 | 77 | 100% |
| **Tổng mã sản phẩm đã đọc** | **126** | **58 815** | **100% mã sản phẩm** |
| `tools/` (10 script cổng cốt lõi) | 10 / 99 | ~1 680 / 8 106 | Đọc 10 script cổng (`gate.sh`, `main_check.sh`, `tsan_check.sh`, `unsafe_inventory.py`, `doc_test.py`, `check_expectations.py`, `fuzz_session.sh`, `mut.py`, `fail_open_scan.py`, `gen_docs.py`); **89 script còn lại: `CHƯA KIỂM`** |

---

## 2. Cập nhật nhanh các phát hiện Đợt 2 (`docs/TCB_CODE_AUDIT_GEMINI_R2.md`) trên `82e13e5`

Trong PR #21 (`e268cc1..82e13e5`), tác giả đã khắc phục nhóm `FB-G2-01..07` từ Đợt 2 (`const_cycles` mở rộng sang cả hợp đồng `⊳`/`⊲` ở `5f0cc84`, `impure_fns` duyệt thân `□` ở `528a22c`, `settle`/`check_descending` ở `30c880d`, siết verifier/interp GLIR ở `813442f`, sửa `lsp.rs` module-name & edition ở `528a22c`/`1d70e42`, cập nhật CI & `platform_tests_windows.list`). Đợt 3 dưới đây chỉ báo cáo **các lỗi MỚI chưa xuất hiện ở V1 và V2**, đồng thời chỉ ra **các lỗi phát sinh mới trong chính PR #21** (`V3-12d`, `V3-13`, `V3-14`, `V3-36`, `V3-37`, `V3-39`).

---

## 3. Tóm tắt toàn bộ phát hiện mới Đợt 3 (44 mục trên `82e13e5`)

### 3.1. Nhóm A — NGHIÊM TRỌNG (15 phát hiện: vỡ soundness, vượt fail-closed, lỗi bộ nhớ, biên dịch sai)

| Mã | Thành phần | Tóm tắt ngắn | Xác minh trên `82e13e5` |
|---|---|---|---|
| **V3-01** | `gt-diag`, `gt-driver`, `gt-oblig`, `gt-secrets` | **Vượt toàn phần cổng phán quyết fail-closed:** `Diagnostics::finish()` sắp theo `(file, span, code, msg)` (KHÔNG ưu tiên `Error`) rồi cắt ở 200 mục; `merge` xoá mất `truncated`. 210 ghi chú `N0601` xoá sạch `E0601` (ĐKC #11) + `E1001` (`⚠` thiếu `⊢`) + `E0901` → `verdict: green`, LLVM dựng & chạy exit 0! 205 `N1401` xoá sạch `E1401` + `S201` kể cả dưới `--deny-yellow`! | **Xác nhận thực nghiệm** |
| **V3-02** | `gt-mir`, `gt-borrowck` | **Đọc/ghi ngoài biên bộ nhớ (OOB) trong Grit thuần `! ∅`:** `ForSlice` (`⟳ x in s`) chụp `len` một lần, không mượn `s` qua các vòng lặp và truy cập `(*s)[i]` **không có assert biên**. Gán `s ← &empty` trong vòng qua `green`, thông dịch báo ICE (exit 2), LLVM dựng exit 0 và đọc bộ nhớ OOB! | **Xác nhận thực nghiệm** |
| **V3-03** | `gt-types`, `gt-mir`, `gt-dataflow`, `gt-codegen-llvm` | **`[v; N]` (`ArrayRepeat`) thiếu ràng buộc `Copy`:** `[o; 2]` trên `Owned<u32>` → **Double-Free** (LLVM dev `abort: heap_invalid_free` exit 70; release = double-free allocator im lặng); `[r; 2]` trên `&!u32` → **aliasing `&!T`** (trả `3`); `[o; 2]` trên `Cap<Out>` → nhân bản capability vi phạm ĐKC #12 (in `12`); `[o; 0]` → **rò rỉ heap / bỏ `Drop` / bỏ `Secret` wipe** (`gritrt_heap_alloc` không có `gritrt_heap_free`). | **Xác nhận thực nghiệm** |
| **V3-04** | `gt-types/validate.rs` | **`sig_matches` bỏ qua ràng buộc generic của phương thức trait:** `⊐ Dup for S { ƒ dup<U: Copy>(...) }` thêm ràng buộc `Copy`/`Send`/`Sync` không có ở trait `Dup` → **Double-Free / UAF** trên `Owned<u32>` qua gọi đa hình `call_dup` (LLVM dev `abort: heap_invalid_free` exit 70). | **Xác nhận thực nghiệm** |
| **V3-05** | `gt-types/validate.rs` | **`regions_compatible` thiếu ràng buộc lifetime `Self` và đồng nhất đầu vào–đầu vào:** trả về con trỏ treo tới biến cục bộ của hàm đã thoát (**Stack UAF** trong Grit thuần `! ∅`); cả 2 biến thể qua `green`, thông dịch **Rust panic (`interp.rs:651`, exit 101)**, LLVM dựng & chạy exit 0! | **Xác nhận thực nghiệm** |
| **V3-06** | `gt-borrowck/check.rs` | **`TerminatorKind::Drop` dùng `Depth::Shallow`:** `conflicts()` bỏ qua mọi mượn sau `Deref` (`*g.o`, `*m.r`) khi chạy `⊐ Drop` tuỳ biến → **Heap UAF (`Owned`)** (thông dịch ICE exit 2, LLVM dựng & chạy exit 0) và **ghi đè dữ liệu (`1 → 999`) sau `&u64` đang sống** (LLVM trả `999`)! | **Xác nhận thực nghiệm** |
| **V3-07** | `gt-types/check` | **Tham chiếu kép `&!&T` vượt D5:** `place_mutable` & `method_call` chỉ kiểm lớp `Ty::Ref` ngoài cùng trong khi autoderef bóc mọi lớp → ghi đè `■ G` bất biến, gọi `&!self`, đúc `&!u32` chồng lấn `&G` (LLVM trả `4`, sửa `G.x` từ `1` thành `4`)! | **Xác nhận thực nghiệm** |
| **V3-08** | `gt-types/validate.rs`, `send.rs` | **Trait lang `AtomicInt` không được đóng dấu (`sealed`):** người dùng viết `⊐ AtomicInt for Cell<u32> {}` → `Atomic<Cell<u32>>: Sync`; `⊐<'a> AtomicInt for &'a u32 {}` → `Atomic<&u32>: Send` truyền tham chiếu cục bộ vào `spawn` (dangling ptr đa luồng); `Atomic<Cap<Fs>>` qua `green`! | **Xác nhận thực nghiệm** |
| **V3-09** | `gt-codegen-llvm/lower.rs` | **LLVM SEGFAULT (`load i64, ptr null`, exit -11) khi chỉ số hoặc subslice bằng `■` static:** `fx.static_alias` ghi `ptr null` vào `fx.locals[i]`, nhưng `PlaceElem::Index` và `Subslice` nạp trực tiếp từ `fx.locals[i]`! Cả `a[IDX]` lẫn `a[0..IDX]` qua `green`, dựng exit 0, chạy **SIGSEGV**! | **Xác nhận thực nghiệm** |
| **V3-10** | `gt-codegen-llvm/lower.rs` | **LLVM `fx.static_alias` làm hỏng `■` static bất biến & vượt `has_interior_mut`:** (a) `peek(&GLOBAL)` chạy `Drop` trực tiếp trên `@static.GLOBAL` (sửa `10→11`, trả `1011`, data race đa luồng!); (b) `KEY.declassify()` xoá `@static.KEY` về `0` ngay lần đọc đầu (trả `4200` thay vì `4242`!); (c) `take({ M })` sao chép bitwise không nguyên tử trực tiếp một `Mutex` đang sống! | **Xác nhận thực nghiệm** |
| **V3-11** | `gt-codegen-llvm`, `gt-glirgen` | **Biên dịch sai im lặng phép gán aggregate tự tham chiếu `p ← (p.1, p.0)` và `a ← [a[1], a[0]]`:** ghi trường/phần tử 0 trực tiếp vào `dest` trước khi đọc toán hạng 1 → thông dịch MIR trả **`2010`**, LLVM trả **`2020`**! **CẢ `gt-glirgen` cũng mắc cùng lỗi**, nên oracle `LLVM ≡ GLIR` đồng thuận trên kết quả SAI! | **Xác nhận thực nghiệm** |
| **V3-12** | `gt-oblig`, `gt-term` | **5 lỗ hổng soundness M7/M8 gây treo vĩnh viễn (`exit 124`) / SEGFAULT (`-11`) trong `! ∅` dưới `--checks=all` mặc định (và xoá chốt biên OOB dưới `--checks=proven`):** (a) vòng lồng ghi đè `GHOST_BASE+v` (`f03`); (b) đệ quy trong `⊳`/`⊲` vượt FB-C35 (`f04`, LLVM SIGSEGV `-11`); (c) `conservative_graph` thiếu `Const::FnItem` cho `spawn` (`f05`); (d) ghi qua phép chiếu (`s.x←1`, `f.b←true`, `o.inn.x←1`) không xoá nguyên tử `PRED_BASE` trong `st.env` — **vẫn treo sau PR #21 `field_facts`** (`f06`, `p21_01`, `p21_01b`); (e) `slice_atom` & `prop_of` bỏ qua `aliased` (`f07b`, `f07c` OOB dưới `--checks=proven`, `f08`) và hệ số `i8` tràn `256*x ≡ 0` (`f09`). | **Xác nhận thực nghiệm** |
| **V3-13** | `gt-types` | **Gọi tường minh `Drop::drop` & `⊐ Copy for Buf` / `⊐ Eq for Buf/File`:** `r.drop(); Drop::drop(&!r);` qua `green` và chạy destructor **3 lần** trên một `Res` (`t07`, trả `3`); `⊐ Copy for Buf {}` qua `green` và vượt `E0318` của `Vec<Buf>` (`t06`); `⊐ Eq for Buf {}` và `⊐ Eq for File {}` (mới sau PR #21) qua `green` (`p21_02`). | **Xác nhận thực nghiệm** |
| **V3-14** | `gt-codegen-llvm` (PR #21), `gt-glirgen` (PR #21), `gt-dataflow` | **Rò rỉ `Secret` trên ngăn xếp (vi phạm D13 / ADR-P2-03):** (a) **Xác nhận đạt tới được lỗi nghi vấn `b9cff02`:** `⎇ o.is_some() { _s ≔ o.unwrap(); }` với `Option<Secret<u64>>` qua `green` (bác bỏ `"HIỆN KHÔNG TỚI ĐƯỢC"` trong `FIELD_BUGS.md`), LLVM IR lưu `Secret<u64>` vào `%opt.tmp` và **không bao giờ gọi `@gritrt_secret_wipe`**; (b) `gt-glirgen` `Secret::declassify` không xoá slot phụ `$sec{k}`; (c) `insert_secret_wipes` bỏ qua lời gọi phân kỳ `→ ! ! {div}` (`m04`), để `key` trên stack caller không bao giờ bị xoá trong suốt tiến trình. | **Xác nhận thực nghiệm (IR + `gritc`)** |
| **V3-15** | `gt-mir/build/expr.rs` | **`E0401` use-after-move bypass (và `E0401` oan) qua `StructLit`:** `is_read_only` trả `true` cho biểu thức có thể move; `StructLit` đảo thứ tự toán hạng theo thứ tự khai báo trường ⇒ `Pair { b: s, a: s.x }` và `P { b: r, a: *r }` (move `s`/`r` trước rồi đọc `s.x`/`*r`) **vượt `E0401` qua `green`**; ngược lại `Pair { a: s.x, b: s }` hợp lệ bị từ chối oan `E0401`! | **Xác nhận thực nghiệm** |

### 3.2. Nhóm B — CAO (15 phát hiện)

| Mã | Thành phần | Tóm tắt ngắn | Xác minh trên `82e13e5` |
|---|---|---|---|
| **V3-16** | `gt-parser/exprs.rs` | **Vượt `MAX_DEPTH` → tràn stack SIGABRT (exit -6 / 134):** các nhánh đệ quy trong biểu thức không gọi `enter()`/`leave()`, tệp 89 KB đánh sập tiến trình `gritc` với `fatal runtime error: stack overflow, aborting`. | **Xác nhận thực nghiệm** |
| **V3-17** | `gt-conc/lib.rs` | **Vượt hoàn toàn `E0503` (`AtomicOrdering`):** gán `o ← AtomicOrdering::Acquire` *sau* lệnh `a.load(o)` qua `green` và chạy `load(Release)` (vốn bất hợp lệ). | **Xác nhận thực nghiệm** |
| **V3-18** | `gt-effects/lib.rs` | **Deadlock AB-BA trong Grit an toàn vượt `E0502`:** `spawn` tước hiệu ứng `lock(Lo)` bên trong `HI.with` kết hợp vòng chờ `! {div}` → `green`, LLVM dựng exit 0, chạy **treo deadlock (`exit 124`)**! | **Xác nhận thực nghiệm** |
| **V3-19** | `gt-resolve/tables.rs` | **4 lỗi phân giải tên:** (a) `◈ ⇲ a::secret;` trong `◈ ▦ sub` công khai hàm riêng tư của cha (`vis_dir` → `green`, chạy trả `42`); (b) vượt chu trình `E0204` liên tệp `a::sub → b → a::other` (`cycle_dir2` → `green`, chạy trả `42`); (c) tệp `result.gt` làm hỏng mọi `⊲` (`res_dir` → `E0205`); (d) `module_name()` bỏ qua `lexed.errors` (nhận tên module homoglyph/không NFC). | **Xác nhận thực nghiệm (a,b,c) + đọc mã (d)** |
| **V3-20** | `gt-lexer/lexer.rs` | **Vượt `E1203` homoglyph `U+00B5` (micro sign `µ`):** `is_ident_continue` chấp nhận `U+00B5` nên `_µ`, `aµ`, `'µ` đều qua `green`! | **Xác nhận thực nghiệm** |
| **V3-21** | `gt-types`, `gt-dataflow` | **5 lỗ hổng kiểu / quy tắc ngôn ngữ:** (a) `⌥ x { 1.5 ↦ ... }` vượt D4 cấm so bằng `f64` (`t11`, trả `1`); (b) `-3u32` đổi dấu số không dấu quấn im lặng (`t12`, trả `4294967293`); (c) `Arena::alloc` nhận `Secret` qua generic (`t13`, không xoá); (d) bỏ qua ràng buộc generic của struct (`t09`); (e) `Cell<Owned/Secret>` + `core::exit` vượt `E0318`/FB-C42 (`cg10a`, `cg10b`). | **Xác nhận thực nghiệm** |
| **V3-22** | `gt-guard`, `gt-codegen-llvm`, `gt-types` | **IR Guard vừa thiếu chặn vừa báo giả + 6 lỗi hậu-xanh LLVM/ICE:** Guard bỏ lọt `call asm`/`module asm`/`@llvm.global_ctors`/`inttoptr`, thiếu `fp-contract`/`denormal-fp-math`, `.into_metadata_value()` panic; nhưng lại báo giả `E1101` cho `■ fast: i64 ≔ 1i64` (`cg06`)! Hậu-xanh: `i128 as f64` (`cg04`, verifier `red`), va chạm symbol impl (`t15`, ICE), generic trong `□` (`t16`, `E1101`), `t17`/`t08c` (`E9901`), `S as u32` (`t21`, `green` rồi Unsupported/ICE). | **Xác nhận thực nghiệm + đọc mã** |
| **V3-23** | `gt-codegen-llvm/lower.rs` | **UB `llvm.memcpy(..., ptr null, i64 %len)` không điều kiện** trong `Vec::push`/`Text::push_str("")` (`lower.rs:3551,3651`): LLVM LangRef coi `memcpy` với con trỏ `null` là UB ngay cả khi độ dài `0` (trên `-O2` hoặc libc/sanitizer). | **Xác nhận qua đọc mã** |
| **V3-24** | `gt-mir` | **2 lỗi ICE `E9901` hậu-xanh với `⏎` trong hợp đồng:** (a) `⏎` trong bất biến vòng lặp `⋈` rò rỉ storage của biến tạm `t` không đăng ký (`m05` → `ice ['E9901']`); (b) `⏎ 0u32` trong `⊳`/`⊲` gán kiểu trả của hàm bao vào `_0: bool` (`m06` → `ice ['E9901']`). | **Xác nhận thực nghiệm** |
| **V3-25** | `gt-dataflow/analyses.rs` | **Từ chối oan `E0401` mọi phép gán phần tử `arr[i] ← val` trên `[T; N]` với `T` có `Drop`:** `init_term` kiểm `!place.has_deref()` thay vì `movable(place)` ⇒ `Drop(arr[0])` đánh dấu toàn bộ mảng `arr` là `MaybeUninit` (`m07` → `red ['E0401']`). | **Xác nhận thực nghiệm** |
| **V3-26** | `gt-mir/interp.rs` | **Thông dịch MIR vứt bỏ `generics` của `V::Fn(NodeId)`:** gọi hàm generic qua biến hàm, `spawn` hay `Mutex::with` sập ICE `Bug("drop glue của kiểu chưa cụ thể")` (exit 2) trong khi LLVM chạy exit 0 (`m08`, `m08b`), và bỏ qua `Wipe` của `Secret` trên tham số kiểu `T`. | **Xác nhận thực nghiệm** |
| **V3-27** | `gt-fmt` | **3 ICE `E9901` + 1 báo giả `E1301` + 2 lỗi phá hỏng mã hợp lệ thành `E0101` (exit 0):** `& !`, `Foo<>`, `t.00` → ICE exit 2; `( 1 // c1 ) // c2` → `E1301` exit 1; `⟳ i in 0..({ 1 } + 2) { }` và Ed2 `(_) ≔ 1u32;` → `gritc fmt` exit 0 nhưng ghi đè thành mã không parse được (`E0101`)! | **Xác nhận thực nghiệm** |
| **V3-28** | `gt-types/exhaust.rs` | **DoS hàm mũ Edition 1 vượt ngân sách FB-C45:** ngân sách chỉ kiểm `Pat::Or`, không chặn tổ hợp nhánh nhiều cột trong Edition 1 (`t19_exhaust_ed1_dos2.gt` → timeout >3s, exit 124). | **Xác nhận thực nghiệm** |
| **V3-29** | `tools/tsan_check.sh`, `tools/unsafe_inventory.py` | **2 công cụ xác minh fail-open:** (a) `tsan_check.sh:77-93` luôn `exit 0` kể cả khi có data race thật hoặc `bad_exit`, chỉ tìm chuỗi `"data race"` (bỏ qua deadlock/UAF của TSan); (b) `unsafe_inventory.py` có 5 cách vượt (`"/*".."*/"` trong chuỗi, ký tự `'"'`, `// #![forbid(unsafe_code)]`, `#[unsafe (no_mangle)]`, không quét `build.rs`). | **Xác nhận qua đọc mã** |
| **V3-30** | `gt-secrets/lib.rs` | **Vượt cảnh báo `S202` qua deref (`*p ← raw`) & kênh đồng thời:** `f13c_s202_deref.gt` chỉ phát `S201` (0 cảnh báo `S202`) dù rò `Secret` ra `Out`; tương tự qua `Cell`/`Atomic`/`spawn`/`Mutex::with`. | **Xác nhận thực nghiệm (`f13c`) + đọc mã** |

### 3.3. Nhóm C — TRUNG BÌNH & THẤP (14 phát hiện)

| Mã | Thành phần | Tóm tắt ngắn | Xác minh trên `82e13e5` |
|---|---|---|---|
| **V3-31** | `gt-mir/build/expr.rs` | **Sai thứ tự đánh giá (§3a):** `for_in` (`Range`) và `quantifier_into` không `stabilize` cận đầu ⇒ `⟳ i in x..({ x ← 10u32; 5u32 })` trả **`0`** thay vì **`5`** ở cả thông dịch lẫn LLVM (`m09`). | **Xác nhận thực nghiệm** |
| **V3-32** | `gt-mir/build/expr.rs` | **`if_into` gấp literal bool bỏ qua hạ nhánh chết:** `⎇ false { 300u8 } ⇝ { 1u8 }` qua `green` (vượt `E0601` ĐKC `m7.const_bounds` và `E0902` `uncheckable`, `m10`). | **Xác nhận thực nghiệm** |
| **V3-33** | `gt-mir/build/expr.rs` | **Vòng `a..=b` bỏ qua bất biến `⋈ P` lúc rỗng và lúc thoát:** `⟳ i in 1u32..=0u32 ⋈ false { }` qua `green` và chạy exit 0 không abort (`m13`), trái với `1u32..0u32` và hợp đồng `expr.rs:2131`. | **Xác nhận thực nghiệm** |
| **V3-34** | `gt-mir/build/expr.rs` | **3 lỗi sinh MIR gây từ chối oan / mất siêu dữ liệu vòng lặp:** (a) `unsize_of` move `&![T; N]` khi ép sang `&[T]` (`m11` → `E0401` oan); (b) vòng lồng trong `iter` của `for` ghi đè `pending_loop`, làm vòng ngoài biến mất khỏi `Body.loops` (`m12`); (c) thiếu snapshot `Copy` trong `s.consume(s.f)` (`m14` → `E0401` oan) và `use_both(r, r.x)` (`m14b` → `E0403` oan). | **Xác nhận thực nghiệm** |
| **V3-35** | `gt-term/lib.rs` | **Hàm generic đệ quy vô hạn chưa được gọi qua `green`:** `◈ ƒ inf<T>(x: T) → T ! ∅ { inf(x) }` không bị `E0701`/`E0702` (`f12`). | **Xác nhận thực nghiệm** |
| **V3-36** | `gt-glirgen`, `gt-glirllvm` (PR #21) | **3 lỗi ở tầng GLIR/GLIR→LLVM:** (a) `body.rs:607` đặt tên global chuỗi chỉ theo `fnv1a64(&bytes)` (va chạm băm tạo con trỏ béo OOB); (b) `gt-glirllvm/src/lib.rs:199` chỉ kiểm *tên* `declare` trong `RUNTIME_DECLS`, không kiểm chữ ký tham số/trả về; (c) `check_abort_cover` (`lib.rs:1005`) tự bật `want_defined` cho `gt_entry`/`main` theo `m.get_function("gt_entry").is_some()` thay vì nhận tham số `has_entry`. | **Xác nhận qua đọc mã** |
| **V3-37** | `gt-driver/lsp.rs` (PR #21) | **LSP DoS & thiếu sót:** `read_msg` (`lsp.rs:17-47`) cấp phát `vec![0u8; len]` không trần theo `Content-Length` (OOM DoS); `AstSpans` (PR #21) đệ quy không giới hạn trên luồng chính; bỏ qua `ParamKind::Self_`. | **Xác nhận qua đọc mã** |
| **V3-38** | `gt-driver`, `rig` | **Che dấu crash Windows & `/tmp` đoán được:** `native.rs:389` + `rig/cli.rs:224` ép mã `NTSTATUS` âm (như `0xC0000005` access violation) về `ProgramExit(1)` thay vì crash/ICE; `cli.rs` dùng `/tmp/gritc-<pid>` đoán được. | **Xác nhận qua đọc mã** |
| **V3-39** | `runtime/gt-rt/src/lib.rs` | **`ffi_bytes` (`lib.rs:301`) không kiểm `p.is_null()` khi `n > 0`** trước `slice::from_raw_parts` (ảnh hưởng cả `gritrt_env_var` mới ở PR #21); `gritrt_env_var` (`lib.rs:406`) rò rỉ bộ nhớ & phình bảng `files()` không giới hạn nếu gọi lặp. | **Xác nhận qua đọc mã** |
| **V3-40** | `lib/std/src/std.gt` | **4 lỗi thư viện chuẩn:** `std::next_cap` (`std.gt:473`) abort `overflow` (exit 70) trên `2^63 + 1` (`std_nextcap`); `parse_i64("-")` trả `Empty` thay vì `Invalid`; `pow_u64` tốn thời gian O(`exp_`); `HashMap::rebuild(1)` công khai làm hỏng trường `live`. | **Xác nhận thực nghiệm (`next_cap`) + đọc mã** |
| **V3-41** | `crates/rig` | **Panic UTF-8 & trùng tên gói trong `rig`:** `rig/src/lock.rs:90` cắt `&hh[..hh.len().min(23)]` gây **Rust panic exit 101** khi băm `rig.lock` có ký tự đa byte cắt byte 23 (`rig_utf8`); giải phụ thuộc cho phép trùng tên gói tổ tiên–hậu duệ ghi hai mục `name = "foo"` vào `rig.lock` (`rig_dup`). | **Xác nhận thực nghiệm** |
| **V3-42** | `gt-mir`, `gt-dataflow` | **Tiểu tiết phòng thủ sâu MIR/Interp/Dataflow:** `AssertKind::DivisionByZero`/`RemainderByZero` (`expr.rs:1251`) ghi số bị chia `a` thay vì số chia `c`; `elaborate_drops` xoá mọi `Drop` trên tham số `1..=arg_count` trong `Pre`/`Post`; `interp.rs` (`cast Int→Char` bỏ qua `strict` & cho surrogate, `Move` không đánh dấu `Uninit`, phép toán `i128` không kiểm tràn). | **Xác nhận qua đọc mã** |
| **V3-43** | `gt-borrowck/regions.rs` | **Lỗi tiềm ẩn ghi nhớ vòng trong `adt_invariant` (`regions.rs:283-298`):** chèn trước `false` trước khi duyệt trường ADT. Chưa khai thác được trực tiếp qua chương trình Grit hợp lệ (3 biến thể thử đều bị `E0404` chặn); ghi nhận là lỗi tiềm ẩn qua đọc mã. | **Xác nhận qua đọc mã (chưa khai thác qua Grit)** |
| **V3-44** | `tools/` | **Điểm yếu ở các script kiểm tra khác:** `main_check.sh` không loại trừ tệp mới không phải tài liệu trong các mẫu biên nhất định nếu cấu hình đổi; `doc_test.py` bỏ qua khối không gắn nhãn `grit`; `check_expectations.py` / `fuzz_session.sh` / `mut.py` có cạnh xử lý trạng thái/mã thoát nhỏ cần rà lại khi mở rộng cổng. | **Xác nhận qua đọc mã** |

---

## 4. Chi tiết kỹ thuật và bằng chứng xác minh trên `82e13e5`

### 4.1. V3-01 [NGHIÊM TRỌNG]: Vượt toàn phần cổng phán quyết fail-closed qua `Diagnostics::finish()` cắt 200 mục
- **Vị trí:** `crates/gt-diag/src/report.rs:35-79`, `crates/gt-driver/src/pipeline.rs:180`, `crates/gt-oblig/src/driver.rs:146`, `crates/gt-secrets/src/lib.rs:588`.
- **Nguyên nhân:** `Diagnostics::finish()` sắp xếp mọi chẩn đoán theo `(file, span, code, msg)` — **KHÔNG ưu tiên mức độ nghiêm trọng (`Error` > `Warn` > `Note`)** — rồi cắt bỏ toàn bộ phần sau mục thứ `limit = 200` (chỉ giữ lại `is_ice()`). Sau đó `Report::errors()` chỉ đếm trên danh sách đã cắt (bỏ qua `truncated`), còn `pipeline::merge` ném bỏ hoàn toàn trường `truncated` (`truncated: None`).
- **Tác động:** Bất kỳ lỗi đỏ `E0601` (Điều kiện cứng #11), `E1001` (`⚠` thiếu `⊢`), `E0901`, `E1401` hay cảnh báo vàng `S201` (kể cả dưới `--deny-yellow`) đặt sau ~205 ghi chú `N0601` hoặc `N1401` trong cùng tệp đều **bị xoá sạch trước khi ra phán quyết**, biến chương trình sai thành **`verdict: "green"`, `errors: 0`, `truncated: None`** và được LLVM biên dịch thành binary chạy bình thường!
- **Bằng chứng thực nghiệm trên `82e13e5`:**
  - `v3_diag_trunc_bypass.gt` (210 phép cộng gây `N0601` ở đầu tệp, theo sau là `k: u8 ≔ 300;`, `⚠ { 0 }` không `⊢`, và `need_pos(-5)` qua con trỏ hàm):
    - `gritc check --json`: exit **0**, `verdict: "green"`, `total_diags: 200`, `truncated: None`, toàn bộ mã là `['N0601']` (**0 lỗi đỏ**).
    - `gritc build --backend=llvm --profile=dev`: exit **0**; chạy binary: exit **0**.
  - `v3_secrets_n1401_hides_e1401_s201.gt` (205 `#allow(S101)` thừa tạo `N1401`, theo sau là `#allow(E0601)` cấm và `Secret::declassify()`):
    - `gritc check --json --deny-yellow`: exit **0**, `verdict: "green"`, `total_diags: 200`, `truncated: None`, toàn bộ mã là `['N1401']` (**0 `E1401`, 0 `S201`**).
    - `gritc build --backend=llvm --profile=dev`: exit **0**; chạy binary: exit **0**.
- **Hướng sửa khuyến nghị:** Sắp xếp ưu tiên `Ice > Error > Warning > Note` trước khi cắt, không bao giờ cắt bỏ `Error` (hoặc ít nhất buộc `verdict = red` / ICE khi có `Error` bị cắt), và bảo toàn cờ `truncated` qua `pipeline::merge`.

### 4.2. V3-02 [NGHIÊM TRỌNG]: Đọc ngoài biên bộ nhớ (OOB) trong Grit thuần `! ∅` qua `ForSlice` (`⟳ x in s`)
- **Vị trí:** `crates/gt-mir/src/build/expr.rs:2126` (`LoopKind::ForIn` nhánh lát) + `crates/gt-borrowck`.
- **Nguyên nhân:** `ForSlice` tính `len = Len(*s)` một lần trước vòng lặp mà **không tạo mượn dùng chung `&*s` kéo dài suốt vòng lặp**, và mỗi lượt lập chỉ số `(*s)[i]` trực tiếp mà không có `Assert` kiểm biên. Gán lại `s ← &empty` bên trong thân vòng qua NLL của M6 mà không báo lỗi.
- **Mẫu tái hiện (`bonus01_forslice_oob.gt`):**
```text
ƒ main() → u64 ! ∅ {
  big ≔ [1u64, 2u64, 3u64, 4u64];
  empty: [u64; 0] ≔ [];
  μs: &[u64] ≔ &big;
  μacc ≔ 0u64;
  ⟳ x in s {
    acc ← acc +% *x;
    s ← &empty;
  }
  acc
}
```
- **Kết quả trên `82e13e5`:**
  - `gritc check --json`: **`verdict: "green"`, `[]`**, exit **0**.
  - `gritc run --backend=interpreter`: **ICE exit 2** (`chỉ số ngoài biên KHÔNG có assert`).
  - `gritc build --backend=llvm --profile=dev`: exit **0**; chạy binary: đọc bộ nhớ OOB ngoài `empty` và thoát exit **0**.
- **Hướng sửa khuyến nghị:** Chụp lát `s` vào biến tạm không đổi `snap: &[T] ≔ s;` một lần trước vòng lặp rồi lặp trên `snap` (đồng thời giữ mượn `snap` suốt thân vòng).

### 4.3. V3-03 [NGHIÊM TRỌNG]: `[v; N]` (`ArrayRepeat`) thiếu ràng buộc `Copy` → Double-Free, `&!T` Aliasing, nhân bản `Cap`, rò rỉ heap
- **Vị trí:** `crates/gt-types/src/check/expr.rs:86-104`, `crates/gt-mir/src/build/expr.rs:1032-1038`, `crates/gt-dataflow/src/analyses.rs:133`, `crates/gt-codegen-llvm/src/lower.rs:1585-1622`.
- **Nguyên nhân:** `[v; N]` không kiểm tra `T: Copy` (cũng không cấm `Operand::Move`). Với `N ≥ 2`, cả thông dịch lẫn LLVM sao chép bit thô của `v` thành `N` bản sao. Với `N == 0`, `v` bị đánh dấu đã move (bỏ `Drop(v)`) nhưng `[T; 0]` có `Glue::Nothing` ⇒ giá trị bị vứt bỏ mà không giải phóng heap / không gọi `Drop::drop` / không xoá `Secret`.
- **4 mẫu tái hiện (tất cả đều `verdict: "green"`, `[]` trên `82e13e5`):**
```text
// (a) Double-Free trên Owned<u32> (t01_repeat_owned.gt)
ƒ main() → u32 ! {mem} {
  a ≔ root_alloc();
  o ≔ Owned::new(&a, 42u32);
  arr ≔ [o; 2];
  0u32
}

// (b) Hai tham chiếu độc quyền &!u32 chồng lấn (t01_repeat_mutref.gt)
ƒ main() → u32 ! ∅ {
  μ x: u32 ≔ 1u32;
  r: &!u32 ≔ &!x;
  arr ≔ [r; 2];
  *arr[0usize] ← 2u32;
  *arr[1usize] ← 3u32;
  *arr[0usize]
}

// (c) Nhân bản capability Cap<Out> vi phạm ĐKC #12 (t01_repeat_cap.gt)
ƒ main() → u32 ! {io} {
  o ≔ root_out();
  arr ≔ [o; 2];
  arr[0usize].write_u64(1u64);
  arr[1usize].write_u64(2u64);
  0u32
}

// (d) Rò rỉ heap im lặng với N = 0 (m01_repeat_zero_leak.gt)
ƒ main() → u32 ! {mem} {
  a ≔ root_alloc();
  o ≔ Owned::new(&a, 1u32);
  _arr ≔ [o; 0];
  0u32
}
```
- **Kết quả trên `82e13e5`:**
  - `(a)` thông dịch: **ICE exit 2** (`heap: trả khối hai lần`); LLVM `--profile=dev`: dựng exit **0**, chạy **`abort: heap_invalid_free` (exit 70)** (release = double-free allocator!).
  - `(b)` LLVM chạy: **`main trả về 3`** (hai `&!u32` sống song song trên cùng `x`!).
  - `(c)` LLVM chạy: in **`12`** (exit 0).
  - `(d)` LLVM dựng exit **0**, chạy exit **0**; kiểm tra IR (`GRITC_DUMP_IR`) chỉ có `@gritrt_heap_alloc(i64 4, i64 4)` và **0 lời gọi `@gritrt_heap_free`**.
- **Hướng sửa khuyến nghị:** Đòi `T: Copy` trong `gt-types/src/check/expr.rs:86` (ít nhất cho mọi `N ≠ 1`, hoặc mọi `ArrayRepeat`), và phòng thủ trong `gt-mir/validate.rs` cấm `Rvalue::Repeat(Operand::Move(..), _)`.

### 4.4. V3-04 [NGHIÊM TRỌNG]: `validate.rs::sig_matches` bỏ qua ràng buộc generic của phương thức trait → Double-Free
- **Vị trí:** `crates/gt-types/src/validate.rs:221-244`.
- **Nguyên nhân:** Khi đối chiếu chữ ký phương thức của `⊐ Trait for S` với khai báo của `⊏ Trait`, `sig_matches` không kiểm tra các ràng buộc trên tham số kiểu của riêng phương thức (`<U: Copy>`). Người dùng có thể thêm `Copy`/`Send`/`Sync` trên phương thức `impl` dù trait gốc không đòi.
- **Mẫu tái hiện (`t03_trait_bound_copy.gt`):**
```text
▢ S {}
⊏ Dup { ƒ dup<U>(&self, x: U) → (U, U) ! ∅; }
⊐ Dup for S {
  ƒ dup<U: Copy>(&self, x: U) → (U, U) ! ∅ { (x, x) }
}
ƒ call_dup<T: Dup, U>(t: &T, x: U) → (U, U) ! ∅ { t.dup(x) }
ƒ main() → u32 ! {mem} {
  a ≔ root_alloc();
  o ≔ Owned::new(&a, 42u32);
  p ≔ call_dup(&S {}, o);
  0u32
}
```
- **Kết quả trên `82e13e5`:** `check` → **`green []`**; thông dịch → **ICE exit 2**; LLVM dev → dựng exit **0**, chạy **`abort: heap_invalid_free` (exit 70)**.
- **Hướng sửa khuyến nghị:** Đối chiếu chặt danh sách ràng buộc generic phương thức của `impl` phải là tập con của (hoặc tương đương với) trait gốc.

### 4.5. V3-05 [NGHIÊM TRỌNG]: `validate.rs::regions_compatible` thiếu ràng buộc `Self` và đầu vào–đầu vào → Stack UAF + Rust Panic
- **Vị trí:** `crates/gt-types/src/validate.rs:152-208`.
- **Nguyên nhân:** `regions_compatible` không kiểm tra (1) lifetime trong tham số đầu vào gắn vào `Self` của `impl`, và (2) việc `impl` đồng nhất hai lifetime đầu vào độc lập thành cùng `'a` để ghi tham chiếu ngắn hạn `val` vào khe sống dài `slot`.
- **2 mẫu tái hiện (`t05_trait_uaf_self.gt`, `t05_trait_uaf_in2in.gt`):**
```text
// (a) Rò lifetime qua Self (t05_trait_uaf_self.gt)
▢ Holder<'a> { ◈ p: &'a u32 }
⊏ Make { ƒ make(&self, x: &u32) → Self ! ∅; }
⊐<'a> Make for Holder<'a> {
  ƒ make(&self, x: &'a u32) → Self ! ∅ { Holder { p: x } }
}
ƒ dangling<T: Make>(seed: &T) → T ! ∅ {
  local: u32 ≔ 999u32;
  seed.make(&local)
}
ƒ main() → u32 ! ∅ {
  x: u32 ≔ 1u32;
  h ≔ dangling(&Holder { p: &x });
  *h.p
}

// (b) Đồng nhất lifetime đầu vào–đầu vào (t05_trait_uaf_in2in.gt)
▢ S {}
⊏ Store { ƒ put(&self, slot: &!&u32, val: &u32) ! ∅; }
⊐ Store for S {
  ƒ put<'a>(&self, slot: &!&'a u32, val: &'a u32) ! ∅ { *slot ← val; }
}
ƒ stash<T: Store>(t: &T, slot: &!&u32) ! ∅ {
  local: u32 ≔ 777u32;
  t.put(slot, &local);
}
ƒ main() → u32 ! ∅ {
  x: u32 ≔ 1u32;
  μ slot: &u32 ≔ &x;
  stash(&S {}, &!slot);
  *slot
}
```
- **Kết quả trên `82e13e5`:** Cả hai mẫu **`check` → `green []`**, thông dịch → **Rust panic exit 101** (`crates/gt-mir/src/interp.rs:651:32: index out of bounds`), LLVM → dựng exit **0** và deref khung stack đã giải phóng!
- **Hướng sửa khuyến nghị:** Trong `regions_compatible`, mọi lifetime xuất hiện trong tham số `impl` phải khớp đúng quan hệ đồng nhất/độc lập của trait sau khi thế `Self`, cấm gắn thêm ràng buộc giữa các lifetime đầu vào hoặc giữa đầu vào với lifetime của `Self`.

### 4.6. V3-06 [NGHIÊM TRỌNG]: `gt-borrowck` dùng `Depth::Shallow` cho `TerminatorKind::Drop` → Heap UAF & ghi đè sau `&T`
- **Vị trí:** `crates/gt-borrowck/src/check.rs:220-224, 259-274`.
- **Nguyên nhân:** `TerminatorKind::Drop` kiểm xung đột mượn với `Depth::Shallow`, khiến `conflicts()` bỏ qua hoàn toàn mọi mượn nằm sau `PlaceElem::Deref` (`*g.o`, `*m.r`). Khi `Drop` chạy thân `⊐ Drop` tuỳ biến, nó nhận `&!self` và tự do giải phóng `Owned` hoặc ghi đè `*self.r` dù một `&u64` trỏ vào bên trong vẫn còn sống.
- **2 mẫu tái hiện (`f02a2_drop_shallow_heap_uaf.gt`, `f02b_drop_shallow_mut_shared.gt`):**
```text
// (a) Heap UAF trên Owned<u64> (f02a2_drop_shallow_heap_uaf.gt)
▢ FreeOnDrop<'a> { o: &!'a Option<Owned<u64>> }
⊐ <'a> Drop for FreeOnDrop<'a> {
  ƒ drop(&!self) ! ∅ { *self.o ← Option::None; }
}
ƒ get_or<'a>(o: &'a Option<Owned<u64>>, fb: &'a u64) → &'a u64 ! ∅ {
  ⌥ o { Option::Some(ow) ↦ ow.get(), Option::None ↦ fb }
}
ƒ main() → u64 ! {mem} {
  al ≔ root_alloc();
  zero ≔ 0u64;
  μopt: Option<Owned<u64>> ≔ Option::Some(Owned::new(&al, 42u64));
  p: &u64 ≔ {
    g ≔ FreeOnDrop { o: &!opt };
    get_or(&(*g.o), &zero)
  };
  *p
}

// (b) Ghi đè sau &u64 đang sống (f02b_drop_shallow_mut_shared.gt)
▢ M<'a> { r: &!'a u64 }
⊐ <'a> Drop for M<'a> {
  ƒ drop(&!self) ! ∅ { *self.r ← 999u64; }
}
ƒ main() → u64 ! ∅ {
  μn ≔ 1u64;
  p: &u64 ≔ { m ≔ M { r: &!n }; &(*m.r) };
  *p
}
```
- **Kết quả trên `82e13e5`:**
  - `(a)`: `check` → **`green []`**; thông dịch → **ICE exit 2**; LLVM → dựng exit **0**, chạy đọc bộ nhớ heap đã giải phóng và thoát exit **0**.
  - `(b)`: `check` → **`green []`**; LLVM chạy → **`main trả về 999`** (giá trị qua `&u64` bị đổi từ `1` sang `999`!).
- **Hướng sửa khuyến nghị:** Dùng kiểm tra truy cập sâu (`Depth::Deep`, như mượn `&!place`) cho `TerminatorKind::Drop` khi kiểu có `Drop` tuỳ biến hoặc có drop glue đệ quy qua trường; đồng thời kiểm drop-check cho các lifetime trong kiểu có `Drop`.

### 4.7. V3-07 [NGHIÊM TRỌNG]: Tham chiếu kép `&!&T` vượt D5 — ghi đè `■` static bất biến
- **Vị trí:** `crates/gt-types/src/check/mod.rs:1061-1070`, `crates/gt-types/src/check/call.rs:587-610`.
- **Nguyên nhân:** `place_mutable` và kiểm tra receiver của `method_call` chỉ kiểm tra lớp `Ty::Ref` ngoài cùng (`&!`), trong khi phép chiếu trường và autoderef bóc toàn bộ chuỗi `Ty::Ref` kể cả lớp `&` bất biến bên trong.
- **Mẫu tái hiện (`t04_double_ref_mut.gt`):**
```text
▢ Box { ◈ x: u32 }
⊐ Box { ƒ set(&!self, v: u32) ! ∅ { self.x ← v; } }
■ G: Box ≔ Box { x: 1u32 };
ƒ main() → u32 ! ∅ {
  μ r: &Box ≔ &G;
  rr: &!&Box ≔ &!r;
  rr.x ← 2u32;
  rr.set(3u32);
  m ≔ &!(rr.x);
  *m ← 4u32;
  G.x
}
```
- **Kết quả trên `82e13e5`:** `check` → **`green []`**; LLVM chạy → **`main trả về 4`** (`G.x` bất biến bị sửa từ `1` thành `4`, đồng thời đúc `&!u32` chồng lấn `&G`!).
- **Hướng sửa khuyến nghị:** Mọi lớp `Ty::Ref` dọc chuỗi deref đều phải là `&!` (độc quyền) thì chỗ đích mới có quyền ghi / mượn `&!`.

### 4.8. V3-08 [NGHIÊM TRỌNG]: Trait lang `AtomicInt` không được đóng dấu (`sealed`)
- **Vị trí:** `crates/gt-types/src/validate.rs:20-70`, `crates/gt-types/src/send.rs:118-120`.
- **Nguyên nhân:** `send.rs:119` giả định `Atomic<T>` luôn `Send + Sync` vì tin `T` chỉ có thể là `bool`/số nguyên, nhưng `validate.rs` không cấm người dùng tự viết `⊐ AtomicInt for T {}`.
- **Mẫu tái hiện (`t02_atomic_cell.gt`, `t02b_atomic_ref_spawn.gt`):**
```text
// (a) Atomic<Cell<u32>> thành Sync (t02_atomic_cell.gt)
⊐ AtomicInt for Cell<u32> {}
■ G: Atomic<Cell<u32>> ≔ Atomic::new(Cell::new(0u32));
ƒ main() → u32 ! ∅ { 0u32 }

// (b) Atomic<&u32> thành Send, gửi tham chiếu cục bộ vào spawn (t02b_atomic_ref_spawn.gt)
⊐<'a> AtomicInt for &'a u32 {}
ƒ worker(a: Atomic<&u32>) ! ∅ { }
ƒ main() → u32 ! ∅ {
  {
    local: u32 ≔ 999u32;
    spawn(worker, Atomic::new(&local));
  };
  0u32
}
```
- **Kết quả trên `82e13e5`:** Cả `t02_atomic_cell.gt`, `t02b_atomic_ref_spawn.gt`, và `t02c_atomic_cap_clone.gt` đều **`check` → `green []`**; `t02` & `t02b` dựng và chạy LLVM exit **0**!
- **Hướng sửa khuyến nghị:** Cấm mọi `⊐ AtomicInt for ...` ngoài `lib/core/prelude.gt` (mã `E0313`), và phòng thủ trong `send.rs` kiểm tra trực tiếp `T` là nguyên thuỷ số nguyên/`bool`.

### 4.9. V3-09 [NGHIÊM TRỌNG]: LLVM SEGFAULT (`load i64, ptr null`) khi chỉ số hoặc subslice dùng `■` static
- **Vị trí:** `crates/gt-codegen-llvm/src/lower.rs:1052-1075, 1302-1350`.
- **Nguyên nhân:** Khi nạp `■ IDX: usize`, `fx.static_alias` ghi địa chỉ thật vào bảng alias và lưu **`ptr null`** vào `fx.locals[i]`. Tuy nhiên `PlaceElem::Index(idx)` và `PlaceElem::Subslice` nạp chỉ số trực tiếp từ `fx.locals[idx]` mà không tra `fx.static_alias`, sinh `load i64, ptr null`!
- **Mẫu tái hiện (`cg01_static_idx_null.gt`):**
```text
■ IDX: usize ≔ 1usize;
ƒ main() → i64 ! ∅ {
  a: [i64; 3] ≔ [10i64, 20i64, 30i64];
  a[IDX]
}
```
- **Kết quả trên `82e13e5`:** Cả `cg01_static_idx_null.gt` (`a[IDX]`) và `cg01b_static_subslice_null.gt` (`a[0..IDX]`) đều **`check` → `green ['N0602']`**, LLVM dựng exit **0**, chạy **SIGSEGV (exit -11)**!
- **Hướng sửa khuyến nghị:** Dùng hàm tra địa chỉ thống nhất `local_ptr(fx, idx)` (có kiểm `fx.static_alias`) ở mọi nơi đọc local trong `lower.rs`.

### 4.10. V3-10 [NGHIÊM TRỌNG]: `fx.static_alias` làm hỏng `■` static bất biến (`Drop`/`Wipe`) & vượt `has_interior_mut`
- **Vị trí:** `crates/gt-codegen-llvm/src/lower.rs:1052-1178, 1460-1520`.
- **Nguyên nhân:** `fx.static_alias` biến biến tạm nhận giá trị từ `■` thành con trỏ trực tiếp tới biến toàn cục `@static.*` mà không tạo bản sao cục bộ và không chặn `Drop`/`Wipe` trên bí danh đó; đồng thời đường gán qua khối `{ M }` bỏ qua kiểm tra `has_interior_mut`.
- **2 mẫu tái hiện (`cg02a_static_drop_mutate.gt`, `cg02b_static_secret_zeroed.gt`):**
```text
// (a) Drop ghi đè @static.GLOBAL bất biến (cg02a_static_drop_mutate.gt)
▢ Counter { n: i64 }
⊐ Drop for Counter {
  ƒ drop(&!self) ! ∅ { self.n ← self.n + 1i64; }
}
■ GLOBAL: Counter ≔ Counter { n: 10i64 };
ƒ peek(c: &Counter) → i64 ! ∅ { c.n }
ƒ main() → i64 ! ∅ {
  a ≔ peek(&GLOBAL);
  b ≔ peek(&GLOBAL);
  a * 100i64 + b
}

// (b) Wipe xoá @static.KEY về 0 ngay lần dùng đầu (cg02b_static_secret_zeroed.gt)
■ KEY: Secret<u64> ≔ Secret::new(42u64);
ƒ main() → u64 ! ∅ {
  a ≔ KEY.declassify();
  b ≔ KEY.declassify();
  a * 100u64 + b
}
```
- **Kết quả trên `82e13e5`:**
  - `cg02a`: `check` → `green`, LLVM chạy → **`main trả về 1011`** (sửa `GLOBAL.n` tại chỗ từ `10` sang `11`, data race nếu đa luồng!).
  - `cg02b`: `check` → `yellow ['S203', 'S201', 'S201']`, LLVM chạy → **`main trả về 4200`** (lần đọc thứ hai nhận `0` vì `@static.KEY` bị `gritrt_secret_wipe` xoá mất!).
  - `cg02c_static_mutex_copy.gt` (`take({ M })`): `check` → **`green []`**, LLVM dựng & chạy exit **0** (nạp bitwise không nguyên tử một `Mutex` đang sống!).

### 4.11. V3-11 [NGHIÊM TRỌNG]: Biên dịch sai im lặng `p ← (p.1, p.0)` và `a ← [a[1], a[0]]` ở CẢ `gt-codegen-llvm` lẫn `gt-glirgen`
- **Vị trí:** `crates/gt-codegen-llvm/src/lower.rs:1522-1584` và `crates/gt-glirgen/src/body.rs:2568-2675`.
- **Nguyên nhân:** Khi hạ `Rvalue::Aggregate` (tuple/struct/enum/mảng), cả hai bộ hạ đều đánh giá từng toán hạng `ops[i]` và **ghi ngay vào chỗ đích `dest.i`** trong cùng vòng lặp, nên nếu `ops[j]` (`j > i`) đọc từ `dest`, nó đọc phải giá trị vừa bị ghi đè!
- **2 mẫu tái hiện (`cg03_tuple_swap_miscompile.gt`, `p21_05_arr_swap_miscompile.gt`):**
```text
// Tuple swap (cg03_tuple_swap_miscompile.gt)
ƒ main() → i64 ! ∅ {
  μ p: (i64, i64) ≔ (10i64, 20i64);
  p ← (p.1, p.0);
  p.0 * 100i64 + p.1
}

// Array swap (p21_05_arr_swap_miscompile.gt)
ƒ main() → u32 ! ∅ {
  μ a: [u32; 2] ≔ [10u32, 20u32];
  a ← [a[1usize], a[0usize]];
  a[0usize] * 100u32 + a[1usize]
}
```
- **Kết quả trên `82e13e5`:**
  - Cả hai mẫu đều `check` → **`green`**; **thông dịch MIR trả `2010`**, trong khi **LLVM trả `2020`**!
  - Vì `gt-glirgen/src/body.rs:2575-2670` có y hệt lỗi này, bộ oracle so sánh `LLVM trực tiếp ≡ GLIR→LLVM ≡ GLIR interp` **đều cùng trả `2020` và không phát hiện ra lỗi**!
- **Hướng sửa khuyến nghị:** Đánh giá tất cả toán hạng vào một `Vec<Val>` (hoặc vào slot tạm) *trước* khi ghi vào `dest`.

### 4.12. V3-12 [NGHIÊM TRỌNG]: 5 lỗ hổng soundness M7/M8 (`gt-oblig` & `gt-term`) — treo vĩnh viễn / SEGFAULT trong `! ∅` dưới `--checks=all` mặc định
Tất cả 5 nhóm dưới đây đều đã xác minh trên `82e13e5`:

1. **V3-12a — Vòng lồng ghi đè biến ma `GHOST_BASE + v` (`gt-oblig/src/analysis.rs:529, 1944`):** Hai vòng lồng dùng chung biến thể `x` chia sẻ cùng `VarId = GHOST_BASE + x`; vòng trong ghi đè bản chụp của vòng ngoài (`f03_nested_ghost_infloop.gt`).
   - Kết quả `82e13e5`: `check` → **`green []`**; thông dịch & LLVM đều **treo vĩnh viễn (`exit 124 TIMEOUT`)**!
2. **V3-12b — Đệ quy trong thân hợp đồng `⊳`/`⊲` vượt FB-C35 (`gt-term/src/lib.rs:203, 983`):** `ƒ boom(n: u64) → bool ! ∅ ⊳ boom(n) ↓ n { true }` (`f04_pre_rec_variant_bypass.gt`) không được kiểm tra giảm biến thể trên cạnh `Pre`/`Post` → `check` → **`green ['N0901', 'N0901']`**, thông dịch exit **71**, LLVM dựng exit **0** và chạy **SIGSEGV (exit -11)**!
3. **V3-12c — `conservative_graph` bỏ sót `Const::FnItem` của `spawn` (`gt-term/src/lib.rs:757, 961-989`):** `f05_spawn_conservative_bypass.gt` vượt FB-C33/C34: `inf` đệ quy vô hạn qua `spawn(inf, x)` khi có một `spawn(g, 0)` gián tiếp trong hàm khác → `check` → **`green []`**, LLVM dựng exit **0**!
4. **V3-12d — Ghi qua phép chiếu không xoá nguyên tử `PRED_BASE` trong `st.env` — CÒN TỒN TẠI SAU PR #21 `field_facts` (`gt-oblig/src/analysis.rs:742-749, 806-817, 1344-1370`):**
   - Với `s.x ← 1u64` (`f06_proj_write_stale_pred.gt`), `self.purge(st, l)` chỉ xoá `st.defs`/`st.facts` mà **không xoá nguyên tử vị từ `PRED_BASE` trong `st.env`**.
   - Với `f.b ← true` (`p21_01_f06b_nonint_proj_stale.gt`) và `o.inn.x ← 1u32` (`p21_01b_f06c_nested_proj_stale.gt`), nhánh `_ => self.forget_fields(st, l)` thậm chí **không gọi `self.purge(st, l)`** khi `fvars_of` không chứa `l`!
   - Kết quả `82e13e5`: Cả **3 mẫu** (`f06`, `p21_01`, `p21_01b`) đều **`check` → `green []`**, LLVM dựng exit **0**, chạy **treo vĩnh viễn (`exit 124 TIMEOUT`)**!
5. **V3-12e — `slice_atom` & `prop_of` bỏ qua `aliased`, và tràn hệ số `i8` (`gt-oblig/src/analysis.rs:447, 959`; `gt-oblig/src/env.rs:14-78`):**
   - `f07b_aliased_slice_len.gt` (`p ≔ &!s; *p ← empty;`): `check` → **`green []`**, thông dịch & LLVM **treo vĩnh viễn (`exit 124`)**.
   - `f07c_proven_oob_empty.gt` dưới `--checks=proven`: `check` → **`green ['N0606']`**, **xoá chốt kiểm biên trên lát rỗng** → thông dịch **ICE exit 2**, LLVM dựng exit **0**, chạy đọc bộ nhớ OOB và thoát exit **0**!
   - `f08_aliased_bool_prop.gt` (`p ≔ &!b; *p ← false;`): `check` → **`green []`**, thông dịch & LLVM **treo vĩnh viễn (`exit 124`)**.
   - `f09_i8_coeff_wrap.gt` (tổng 256 lần `x` làm hệ số `i8` quấn về `0` trong bản release): `check` → **`green`** (0 lỗi), LLVM dựng exit **0**, chạy **treo vĩnh viễn (`exit 124`)**!

```text
// Ví dụ gọn cho V3-12d sau PR #21 (p21_01_f06b_nonint_proj_stale.gt)
▢ Flag { b: bool }
⊐ Copy for Flag { }
ƒ is_off(f: Flag) → bool ! ∅ { ¬f.b }
ƒ main() → u32 ! ∅ {
  μ f: Flag ≔ Flag { b: false };
  ⎇ is_off(f) {
    f.b ← true;
    ⎇ ¬is_off(f) {
      μ x: u32 ≔ 1u32;
      ⟳ true ↓ x { }
    }
  }
  0u32
}

// Ví dụ gọn cho V3-12e OOB dưới --checks=proven (f07c_proven_oob_empty.gt)
ƒ boom<'a>(μs: &'a [u64], empty: &'a [u64]) → u64 ! ∅ {
  ⎇ s.len() > 0usize {
    p ≔ &!s;
    *p ← empty;
    ⏎ s[0usize];
  };
  0u64
}
```

### 4.13. V3-13 [NGHIÊM TRỌNG]: Gọi tường minh `Drop::drop` & `⊐ Copy for Buf` / `⊐ Eq for Buf/File`
- **Vị trí:** `crates/gt-types/src/check/call.rs`, `crates/gt-types/src/validate.rs:246-380`.
- **Nguyên nhân:** Không cấm gọi trực tiếp phương thức `Drop::drop` (trái quy tắc an toàn kiểu Rust); `Buf` và `File` không thuộc tập `Lang::*` bị chặn trong `validate_copy_impl` và `validate_eq_impl` (PR #21).
- **Bằng chứng trên `82e13e5`:**
  - `t07_explicit_drop.gt` (`r.drop(); Drop::drop(&!r);` rồi thoát khối): `check` → **`green []`**, LLVM chạy → **`main trả về 3`** (destructor chạy 3 lần trên 1 `Res`!).
  - `t06_copy_buf.gt` (`⊐ Copy for Buf {}`): `check` → **`green []`**.
  - `p21_02_eq_buf_file.gt` (`⊐ Eq for Buf {}` và `⊐ Eq for File {}`): `check` → **`green []`**, LLVM dựng & chạy exit **0**!

### 4.14. V3-14 [NGHIÊM TRỌNG]: Ba đường rò rỉ `Secret` chưa xoá trên ngăn xếp (gồm bác bỏ `"HIỆN KHÔNG TỚI ĐƯỢC"` của `b9cff02`)
- **Vị trí:** `crates/gt-codegen-llvm/src/lower.rs:3891-3940` (`option_op`, PR #21), `crates/gt-glirgen/src/body.rs:2069-2085` (`Secret::declassify`, PR #21), `crates/gt-dataflow/src/elaborate.rs:592-678` (`insert_secret_wipes`).
- **(a) `Option<Secret<u64>>::unwrap()` ĐẠT TỚI ĐƯỢC (bác bỏ `docs/FIELD_BUGS.md` commit `b9cff02`):**
  Trong `b9cff02` (2026-11-30), dự án ghi nhận nghi vấn `%opt.tmp` không được xoá nhưng cho rằng *"HIỆN KHÔNG TỚI ĐƯỢC"* vì mọi thử với tham số `⊳ o.is_some()` đều gặp `E0902`. Thực tế, nhánh `⎇ o.is_some()` tự tạo sự kiện vị từ để M7 chứng minh `⊳ self.is_some()` trên `Option<Secret<u64>>` cục bộ:
```text
// p21_03b_option_unwrap_secret_green.gt
ƒ main() → u32 ! ∅ {
  o: Option<Secret<u64>> ≔ Some(Secret::new(987654321u64));
  ⎇ o.is_some() {
    _s ≔ o.unwrap();
    1u32
  } ⇝ { 0u32 }
}
```
  - **Kết quả trên `82e13e5`:** `check` → **`green []`**; `gritc build --backend=llvm --profile=dev` (`GRITC_DUMP_IR`) → exit **0**. Trong LLVM IR sinh ra:
    - `%opt.tmp = alloca { i64, [1 x i64] }, align 8` (dòng 13)
    - `store { i64, [1 x i64] } %ld3, ptr %opt.tmp, align 8` (dòng 58)
    - Các lệnh `@gritrt_secret_wipe` chỉ xoá `%l2`, `%l5`, `%l1`, `%dvf` — **KHÔNG có bất kỳ lệnh `@gritrt_secret_wipe(ptr %opt.tmp, ...)` nào**!
- **(b) `gt-glirgen/src/body.rs:2069-2085` (`Secret::declassify`):** chép toàn bộ `Secret<T>` vào slot phụ `$sec{k}` nhưng không bao giờ gọi `secret_wipe` cho `$sec{k}`.
- **(c) `insert_secret_wipes` bỏ qua lời gọi phân kỳ `→ ! ! {div}` (`m04_div_call_unwiped_secret.gt`):**
```text
ƒ forever(k: Secret<u32>) → ! ! {div} {
  { _used ≔ k; };
  ⟳ { }
}
ƒ main() → u32 ! {div} {
  key ≔ Secret::new(12345u32);
  forever(key)
}
```
  - **Kết quả trên `82e13e5`:** `check` → **`green []`**; LLVM dựng exit **0**; trong LLVM IR của `main`, `%call = call {} @forever({ i32 } %ld)` theo sau bởi `unreachable` với **0 lời gọi `@gritrt_secret_wipe` trong `main`** — bản sao `key` trên khung stack của `main` tồn tại vĩnh viễn không bị xoá dù `forever` đã drop & wipe bản sao của mình!

### 4.15. V3-15 [NGHIÊM TRỌNG]: `E0401` use-after-move bypass (và `E0401` oan) qua `StructLit`
- **Vị trí:** `crates/gt-mir/src/build/expr.rs:721-749, 1039-1064`.
- **Nguyên nhân:** `is_read_only` trả `true` cho `Path`/`Field`/`Index`/`Deref`/`StructLit` dù chúng có thể move giá trị không `Copy`; sau đó `StructLit` đảo mảng `Operand` về thứ tự khai báo trường trong `Rvalue::Aggregate`.
- **Mẫu tái hiện (`m02_structlit_uam_bypass.gt` & `m02b_structlit_uam_mutref.gt`):**
```text
▢ S { x: u32, o: Owned<u32> }
▢ Pair { a: u32, b: S }
ƒ bypass(s: S) → Pair ! ∅ {
  Pair { b: s, a: s.x } // Move `s` TRƯỚC rồi mới đọc `s.x` — nhưng đảo thứ tự thành [Copy(s.0), Move(s)]!
}
```
- **Kết quả trên `82e13e5`:**
  - `m02_structlit_uam_bypass.gt` và `m02b_structlit_uam_mutref.gt` (`P { b: r, a: *r }` trên `&!'a u32`): cả hai **`check` → `green []`**, LLVM dựng & chạy exit **0**!
  - Ngược lại `m02c_structlit_spurious.gt` (`Pair { a: s.x, b: s }` với thứ tự khai báo `b, a` — hợp lệ theo §3a): **`check` → `red ['E0401']`**!

---

### 4.16. Tóm lược chi tiết Nhóm B & Nhóm C (V3-16 .. V3-44)

- **V3-16 (`gt-parser/src/parser.rs:33,280`, `exprs.rs`):** `v3_parser_depth_bypass.gt` (89 KB) → `gritc check --json` thoát **exit -6 (`SIGABRT`)**, `fatal runtime error: stack overflow, aborting`.
- **V3-17 (`gt-conc/src/lib.rs:21-75`):** `f10_conc_e0503_bypass.gt` (`v ≔ a.load(o); o ← AtomicOrdering::Acquire;`) → `check` **`green []`**, LLVM dựng & chạy exit **0** với `AtomicOrdering::Release` trên `load`!
- **V3-18 (`gt-effects/src/lib.rs:281-404`):** `f11b_deadlock_e0502.gt` (`spawn(lock_lo)` bên trong `HI.with` + vòng quay `FLAG`) → `check` **`green []`**, LLVM dựng exit **0**, chạy **treo deadlock (`exit 124 TIMEOUT`)**!
- **V3-19 (`gt-resolve/src/tables.rs:203-225, 560-785`):**
  - `vis_dir` (`◈ ⇲ a::secret;` trong `◈ ▦ sub`): `check` → **`green []`**, LLVM chạy → **`main trả về 42`**.
  - `cycle_dir2` (`a::sub → b → a::other`): `check` → **`green []`**, LLVM chạy → **`main trả về 42`**.
  - `res_dir` (`result.gt` cùng dự án): `check` → **`red ['E0205']`** (`biến result của hậu điều kiện result che khuất tên`) — phá vỡ mọi `⊲` trong toàn dự án.
  - `module_name()` (`tables.rs:203-207`) bỏ qua `lexed.errors` (xác nhận qua đọc mã).
- **V3-20 (`gt-lexer/src/lexer.rs:136, 330-334`):** `v3_micro_homoglyph.gt` (`_µ`, `aµ`, `'µ`) → `check` **`green []`**, LLVM chạy exit **0**.
- **V3-21 (`gt-types`, `gt-mir/build/matching.rs`, `gt-dataflow`):**
  - `t11_float_match_d4.gt` (`⌥ x { 1.5 ↦ 1u32, _ ↦ 0u32 }`): `green []`, LLVM trả **`1`** (vượt D4).
  - `t12_unsigned_neg.gt` (`-3u32`): `green []`, LLVM trả **`4294967293`** (quấn không dấu im lặng).
  - `t13_arena_generic_secret.gt` (`alloc_any<Secret<u64>>`): `green []`, LLVM chạy exit **0** (Secret trong Arena không bị xoá).
  - `t09_struct_bound_ignored.gt`: `green []`, LLVM chạy exit **0**.
  - `cg10a_cell_owned_exit.gt` & `cg10b_cell_secret_exit.gt`: `green []`, LLVM dựng & chạy exit **0** (`prune_unreachable` trước `core::exit` xoá `Drop` nên `E0318` không chạy).
- **V3-22 (`gt-guard/src/lib.rs:67,249,276-290,405`, `gt-codegen-llvm`):**
  - Đọc mã `gt-guard`: thiếu chặn `call asm`/`module asm`, `@llvm.global_ctors`, `inttoptr`; `UNSAFE_FP_ATTRS` thiếu `fp-contract`/`denormal-fp-math`; `.into_metadata_value()` panic trên metadata lệch dạng.
  - Báo giả thực nghiệm: `cg06_static_fast_guard.gt` (`■ fast: i64 ≔ 1i64;`) → `check` **`green []`**, LLVM build **exit 1 (`red`, 2 lỗi `E1101`)** do khớp chuỗi `"fast"` trong tên symbol `@static.…fast…`!
  - Hậu-xanh thực nghiệm: `cg04_i128_as_f64.gt` (`green []`, LLVM build exit 1 `red` verifier); `t15_impl_symbol_collision.gt` (`green ['N0601']`, LLVM build exit 2 ICE va chạm symbol); `t16_generic_in_const.gt` (`green []`, LLVM build exit 1 `E1101`); `t17_assoc_method_syntax.gt` & `t08c_alias_static_launder.gt` (`ice ['E9901']`); `t21_struct_as_cast.gt` (`green []`, interp ICE / LLVM Unsupported).
- **V3-23 (`gt-codegen-llvm/src/lower.rs:3551, 3651`):** `build_memcpy(np, align, old, align, used)` và `build_memcpy(dst, 1, src, 1, n)` gọi không kiểm tra `len > 0` / `src != null` (LLVM UB với `null` kể cả khi `len == 0`).
- **V3-24 (`gt-mir/src/build/expr.rs:2131`, `gt-mir/src/build/mod.rs:525`):** `m05_inv_return_ice.gt` (`⏎` trong `⋈`) và `m06_pre_return_ice.gt` (`⏎ 0u32` trong `⊳`) đều `check` → **`ice ['E9901']`**.
- **V3-25 (`gt-dataflow/src/analyses.rs:206`):** `m07_arr_elem_assign_spurious_e0401.gt` (`arr[0usize] ← Owned::new(&a, 3u32);`) → **`red ['E0401']`** oan.
- **V3-26 (`gt-mir/src/interp.rs:324, 394, 1220, 1250`):** `m08_fn_val_generic_interp_bug.gt` và `m08b_fn_val_secret_wipe.gt` → `check` **`green []`**, LLVM dựng & chạy exit **0**, nhưng thông dịch MIR sập **ICE exit 2** (`drop glue của kiểu chưa cụ thể`).
- **V3-27 (`gt-fmt`):** Thực nghiệm trên `82e13e5`:
  - `v3_fmt_ref_never.gt` (`≡ T ≔ & !;`), `v3_fmt_empty_gen.gt` (`Foo<>`), `v3_fmt_tup00.gt` (`t.00`): `gritc fmt` **ICE exit 2**.
  - `v3_fmt_comments.gt` (`( 1 // c1 ) // c2`): `gritc fmt` **exit 1 (`E1301`)** trên mã `green`.
  - `v3_fmt_range_block.gt` (`⟳ i in 0..({ 1 } + 2) { }`): trước fmt `green`, `gritc fmt` **exit 0**, ghi ra `⟳ i in 0..{ 1 } + 2 { }` → sau fmt **`red ['E0101']`**!
  - `v3_fmt_ed2_letpat.gt` (Ed2 `(_) ≔ 1u32;`): trước fmt `--edition=2` **`green`**, `gritc fmt --edition=2` **exit 0**, ghi ra `_ ≔ 1u32;` → sau fmt **`red ['E0101']`**!
- **V3-28 (`gt-types/src/exhaust.rs`):** `t19_exhaust_ed1_dos2.gt` → `timeout 3 gritc check --json` → **exit 124 (`TIMEOUT`)**.
- **V3-29 (`tools/tsan_check.sh:77-93`, `tools/unsafe_inventory.py:8,71,93`):**
  - `tsan_check.sh`: đặt `bad_exit` nhưng kết thúc bằng `exit 0` vô điều kiện; chỉ `grep "data race"` nên bỏ lọt cảnh báo deadlock/UAF của TSan.
  - `unsafe_inventory.py`: bị đánh lừa bởi `"/*"`..`"*/"` trong chuỗi, ký tự `'"'`, dòng comment `// #![forbid(unsafe_code)]`, khoảng trắng `#[unsafe (no_mangle)]`, và không quét `build.rs`.
- **V3-30 (`gt-secrets/src/lib.rs:254-420`):** `f13c_s202_deref.gt` (`*p ← raw` rồi ghi ra `Out`) → `check` **`yellow ['S201']`** (0 cảnh báo `S202`), LLVM dựng & chạy in `42`!
- **V3-31..V3-35 (`gt-mir`, `gt-term`):**
  - `m09_for_range_eval_order.gt`: `green []`, cả thông dịch lẫn LLVM trả **`0`** thay vì **`5`**.
  - `m10_if_false_bypass_e0601.gt`: `green []`, LLVM dựng & chạy exit **0** (vượt `E0601`).
  - `m13_for_inclusive_skip_inv.gt`: `green []`, thông dịch & LLVM chạy exit **0** (không abort `⋈ false`).
  - `m11_unsize_mut_to_shared_move.gt`: `red ['N0601', 'E0401']` oan; `m12_nested_loop_in_iter.gt`: `green ['N0601']` (vòng ngoài bị mất khỏi `Body.loops`); `m14_method_val_copy_snap.gt`: `red ['E0401']` oan; `m14b_twophase_copy_snap.gt`: `red ['E0403']` oan.
  - `f12_uncalled_generic_inf.gt`: `green []`, LLVM dựng & chạy exit **0**.
- **V3-36..V3-44 (`gt-glirgen`, `gt-glirllvm`, `gt-driver`, `gt-rt`, `lib/std`, `rig`, `gt-borrowck`, `tools`):**
  - `std_nextcap` (`std::next_cap(9223372036854775809usize)`): cả thông dịch lẫn LLVM đều **abort exit 70 (`overflow`)**.
  - `rig_utf8` (`rig.lock` chứa băm `"sha256:aááá..."` cắt giữa ký tự tại byte 23): `rig check` **Rust panic exit 101** (`end byte index 23 is not a char boundary; it is inside 'á' (bytes 22..24 of string)`).
  - `rig_dup` (`root` phụ thuộc `dep_foo` trùng tên gói `"foo"`): `rig check` exit **0** và ghi **2 mục `name = "foo"`** vào `rig.lock`.
  - Chi tiết các lỗi đọc mã (`V3-36`, `V3-37`, `V3-38`, `V3-39`, `V3-42`, `V3-43`, `V3-44`) đã ghi rõ vị trí tệp/dòng trong Bảng 3.3.

---

## 5. Các giả thuyết đã kiểm chứng thực nghiệm và BÁC BỎ (không báo sai)

Để giữ tỷ lệ báo giả bằng 0, mọi nghi vấn đọc mã không tái hiện được trên `82e13e5` đều bị loại khỏi danh sách lỗi:
1. `shl` dùng làm con trỏ hàm qua cắt chẩn đoán: bị chặn sớm ở M4 (`E0313`).
2. `Atomic<Owned<u32>>` qua `⊐ AtomicInt`: bị chặn bởi `E0318` ở drop glue (khác với `Atomic<Cell<u32>>` và `Atomic<&u32>` đã xác nhận ở `V3-08`).
3. `#allow(E0401)` trên `⊐ S` và `Secret::declassify` làm con trỏ hàm: đã bị chặn bởi `E1401` / `E0313`.
4. Kiểu không cỡ (`[u8]` / `str`) trong tham số kiểu generic / `Option<[u8]>` / `□ S: str`: đã bị chặn bởi `E0301` / `E0407`.
5. `f ≔ core::fuel_left; f(0usize);`: đã bị chặn ở M4 (`E0301`, `E0313`).
6. PR #21 `field_facts` với `zero(b: &!Box)` trước `need_gt3(&*b)`: đã vô hiệu hoá đúng sự kiện trường (`N0901`, `abort: precondition` exit 70) vì `&!b` đánh dấu `aliased[b] = true`.
7. `gt-fmt` Edition 2 trên `Some(-(g()?))`: đổi thành `Some(-g()?)` nhưng vẫn giữ ngữ nghĩa `green` (chỉ vỡ trên literal `-(5?)`).
8. `■ S: Mutex<Cell<Option<Owned<u32>>>, L>`: bị chặn bởi `E0501` vì `Owned` chứa con trỏ thô không `Send`; `■ S: Mutex<Cell<Option<Secret<u64>>>, L>` bị chặn bởi `E0318`.

---

## 6. Phần `CHƯA KIỂM`

- **Windows (MSVC) & GUI VS Code thật:** toàn bộ thử nghiệm trong V3 chạy trên Linux x86_64; hành vi thực tế của `NTSTATUS` (`V3-38`), đường dẫn `lsp.rs` Windows, và extension VS Code trên Windows là **`CHƯA KIỂM`**.
- **Kiến trúc bộ nhớ yếu (ARM64 / RISC-V):** hành vi thực tế của `V3-17` (`load(Release)`), `V3-10c` (`Mutex` copy) trên ARM64 là **`CHƯA KIỂM`**.
- **Fuzz 24h / TSan / Cổng đầy đủ trên `82e13e5`:** không chạy cổng `gate_clean.sh` hay fuzz dài hạn trong lượt đọc mã này (`CHƯA KIỂM`).
- **89/99 script phụ và test trong `tools/`:** chưa đọc (`CHƯA KIỂM`).
- **Các crate kiểm thử (`*/tests/*.rs`) và bài toán capstone (`capstone/`, `examples/`):** chỉ đọc chéo cục bộ khi cần đối chiếu, chưa đọc 100% (`CHƯA KIỂM`).
