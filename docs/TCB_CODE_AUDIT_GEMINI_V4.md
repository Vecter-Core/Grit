# Đọc mã đối kháng KHÁC HỌ model — Đợt 4 (V4): chạy kiểm thử toàn dự án, rà soát toàn kho & đọc chéo chuyên sâu `gt-layout`, Verifier GLIR và `irnorm` trên `363d430` (Họ Gemini, 2026-12-06)

**Reviewer:** Họ model **Gemini** (**KHÁC HỌ** với tác giả chính Claude; nhánh `model-gemini-neon`).  
**Tiếp nối:** Đợt 1 (`docs/TCB_CODE_AUDIT_GEMINI.md`), Đợt 2 (`docs/TCB_CODE_AUDIT_GEMINI_R2.md`), Đợt 3 (`docs/TCB_CODE_AUDIT_GEMINI_V3.md` tại `5ccceb3`).  
**HEAD đọc và xác minh thực nghiệm:** `363d430` (`origin/main` sau PR #22–#26; `+15 035 / -482` dòng trên 110 tệp kể từ V3 `5ccceb3`, cộng đọc chéo 100% từng dòng `gt-layout`, `gt-glir/src/layout.rs`, `gt-glir/src/verify.rs`, `gt-glirllvm/tests/support/mod.rs` (Bậc 0), `gt-glirllvm/tests/support/irnorm.rs` (Bậc 1), `gt-glirllvm/tests/irnorm.rs`, `lib/std/src/std.gt`, `capstone/`, `examples/`, `tools/`).  
**Nguyên tắc tuyệt đối:** **CHỈ ĐỌC — KHÔNG SỬA BẤT KỲ MÃ NGUỒN, TEST, CÔNG CỤ HAY TRẠNG THÁI TCB/STATUS NÀO** (chỉ thêm duy nhất báo cáo này).  
**Môi trường xác minh:** Linux Ubuntu 24.04 x86_64, `clang-20` / `llvm-20` / `opt-20` (20.1.2), Rust 1.98.1, `runtime/gt-rt` release + `target/release/gritc` (`1.0.0-rc7`, `doctor: XANH`, exit 0) + `target/release/rig` dựng sạch trên `363d430`.

> **Tuyên bố trung thực (`docs/SAFETY_CLAIMS.md` §6):** Báo cáo này là kết quả chạy kiểm thử và đọc mã đối kháng độc lập (khác họ model) kết hợp thực nghiệm tái hiện trên Linux x86_64 — **KHÔNG phải chứng minh hình thức**, **KHÔNG đổi trạng thái TCB/STATUS**, và **KHÔNG thay thế kiểm tra trên Windows/ARM64 hay chạy cổng/fuzz đầy đủ**. Mọi khẳng định chưa chạy thực nghiệm được gắn nhãn rõ là **Xác nhận qua đọc mã** hoặc **`CHƯA KIỂM`**.

---

## 1. Kết quả chạy kiểm thử toàn dự án trên bản clone sạch `363d430`

| Giai đoạn / Crate | Lệnh / Phạm vi | Kết quả thật |
|---|---|---|
| Preflight & build release | `preflight.sh` + `gt-rt` + `gritc` + `rig` + `gritc doctor` | **XANH** (`PREFLIGHT_OK`, `doctor: XANH`, exit 0) |
| Runtime `gt-rt` | `fmt` + `clippy -D warnings` + `build --release` + `test` | **XANH** (18 passed, 0 failed, exit 0) |
| Format & Clippy toàn workspace | `cargo fmt --all --check` & `cargo clippy --workspace --all-targets -- -D warnings` | **XANH** (`FMT_OK`, `CLIPPY_EXIT=0`) |
| Kiểm tra phi-Cargo & 25 unittest `tools/` | `version_docs`, `nul_check` (2 175 tệp), `deletions_check` (397 dòng), `unsafe_inventory` (113 chỗ / 4 tệp), `fail_open_scan` (576 mục, 0 mới), `fail_open_sync`, `check_expectations` (1 311 tệp `.gt`, 76 mã lỗi), 25/25 `tools/test_*.py` | **XANH** (tất cả exit 0) |
| 21/27 crate chạy trọn vẹn `cargo test -p <pkg> -- --test-threads=2` | `gt-span` (0/0), `gt-lexer` (13/0), `gt-diag` (41/0), `gt-ast` (0/0), `gt-parser` (15/0), `gt-stack` (0/0), `gt-layout` (1/0), `gt-resolve` (50/0), `gt-types` (133/0), `gt-mir` (36/0), `gt-dataflow` (14/0), `gt-borrowck` (63/0; riêng một oracle chạy 422,7s), `gt-kernel` (8/0), `gt-effects` (17/0), `gt-conc` (4/0), `gt-secrets` (15/0), `gt-llvm` (0/0), `gt-guard` (48/0), `gt-codegen-llvm` (0/0), `gt-glir` (101/0), `gt-glirgen` (0/0), `rig` (65/0, 3 ignored) | **XANH** (tất cả exit 0, 0 failed) |
| `gt-glirllvm` (8 bộ mục tiêu) | `backend`, `glir_option_repeat`, `glir_io`, `glirgen_statics`, `irnorm`, `obs_eq`, `spawn_exe`, `statics_exe` | **XANH** (57 passed, 0 failed, exit 0) |
| `gt-driver` (13 bộ cốt lõi) | `--lib`, `corpus_e2e`, `v3_codegen_llvm`, `v3_guard_llvm`, `v3_interp_fnval`, `v3_12_proven_oob`, `core_exit`, `lsp`, `prelude_diverging`, `secret_wipe`, `div128_oracle`, `std_f64_fmt`, `std_f64_parse` | **XANH** (42 passed, 0 failed, exit 0) |
| `examples/*` (7 ứng dụng) | `rig check` tại `json`, `rpn`, `sha256`, `sortlines`, `stats`, `wc`, `wordfreq` | **XANH** 7/7 (exit 0; `json` là `yellow`, 14 cảnh báo) |
| **`capstone/solutions/*` (4 ứng dụng)** | `rig check` tại `calc`, `csvstat`, `grep_lite`, `kvstore` | **ĐỎ 4/4 (exit 10)** — `rig.lock` lỗi thời sau khi `lib/std/src/std.gt` thêm `fmt_f64`/`parse_f64` (**V4-37**) |
| `cargo audit`, 4 oracle debug dài & các bộ phụ | `cargo-audit` không cài trong VM (`AUDIT_EXIT=101`); 4 bộ oracle debug vượt giới hạn 600s/lệnh (`gt-fmt/comments` chạy >7m44s do `tests/pass/` 279 KB gồm `div128_glir_exe.gt` 9,9 KB; `gt-oblig/oracle`; `gt-term/term_oracle`; `gt-glirllvm/{corpus_exe*,ops_exe,golden_glir}`); các suite phụ còn lại của `gt-driver` | **`CHƯA KIỂM`** hoàn tất |

---

## 2. Tóm tắt toàn bộ 51 phát hiện MỚI trên `363d430` (7 Nghiêm trọng · 19 Cao · 17 Trung bình · 8 Thấp)

### 2.1. Nhóm A — NGHIÊM TRỌNG toàn kho (7 phát hiện: UAF, SIGSEGV, vượt soundness / kiểm soát mượn / dừng / Guard)

| Mã | Thành phần | Tóm tắt ngắn | Xác minh trên `363d430` |
|---|---|---|---|
| **V4-01** | `crates/gt-types/src/validate.rs:163-243` | **Vượt V3-05 (`regions_compatible`) — 2 đường gây Stack/Arena UAF:** (a) lifetime `'s` của `Self` rò qua kiểu trả về không phải `Self` (`rel(&ii, b)` ra `Some([])` đúng tầm thường); (b) vị trí trả về bất biến (`&!'a &'b str`) bị nới lên `'static`, cho phép ghi `&str` từ `Arena` vào `Global.r: &'static str`. | **Xác nhận thực nghiệm** (`v4_01a`: `green`, interp ICE exit 2, LLVM `bld=0`; `v4_01b`: `green`, LLVM `bld=0`) |
| **V4-02** | `crates/gt-types/src/check/mod.rs:1151-1176`, `check/call.rs:609-624` | **Vượt V3-07 (đối ngẫu `&&!T` và `&Wrap { p: &!T }`) → 2 `&!T` sống song song & Heap UAF SIGSEGV:** `place_mutable` và `method_call` không kiểm xem chuỗi biểu thức gốc có đi qua `&` dùng chung ở lớp ngoài không. `&!(**s1)` & `&!(**s2)` tạo 2 `&!Option<Owned<i32>>` chồng lấn trong Grit an toàn! | **Xác nhận thực nghiệm** (`v4_02a`: `green`, interp ICE exit 2, **LLVM SIGSEGV exit -11**; `v4_02b`: `green`, LLVM trả **`88`**) |
| **V4-03** | `crates/gt-term/src/lib.rs:250-260` | **`const_cycles` bỏ sót `TerminatorKind::Drop` → đệ quy vô hạn SIGSEGV trong `! ∅`:** `□ C: u32 ≔ { b ≔ Bomb { x: 0 }; 0 }` mà `Bomb::drop` đọc `C` không bị `E0703`. | **Xác nhận thực nghiệm** (`v4_03`: `green`, interp exit 71, **LLVM SIGSEGV exit -11**) |
| **V4-04** | `crates/gt-codegen-llvm/src/lower.rs:2536-2588`, `gt-mir/src/interp.rs:324-366` | **Hồi quy V3-14c — lời gọi phân kỳ xoá `Secret` TRƯỚC khi nạp `Callee::Value(o)` → SIGSEGV trên cả 3 hồ sơ LLVM:** Với `h.t.0(h)` (`h` chứa `(fn ptr, Secret<u64>)`), `divergent_call_wipes` xoá `h` về `0`/`Uninit` trước khi đọc `h.t.0`, rồi gọi `call void null(...)`! | **Xác nhận thực nghiệm** (`v4_09`: `green`, interp ICE exit 2, **LLVM SIGSEGV exit -11 ở cả `dev`, `release`, `release-o2`**) |
| **V4-05** | `crates/gt-mir/src/build/expr.rs:721-796` | **V3-15 chưa trọn (`is_read_only`/`stabilize`) → vượt `E0401` use-after-move & báo oan `E0401`:** `is_read_only` trả `true` cho biểu thức có thể move (`Tuple`/`StructLit`/`Path`) hoặc gọi `Ord::cmp`/`struct_eq`; `take(k, k.v + 1)` và `(k, k.v + 1)` move `k` trước rồi đọc `k.v` nhưng qua `green`, còn `(k.v, (k, 1))` hợp lệ bị báo oan `E0401`. | **Xác nhận thực nghiệm** (`v4_10a/b`: `green`, LLVM trả `85`; `v4_10c`: `red ['E0401']`) |
| **V4-06** | `crates/gt-mir/src/build/expr.rs:208-213, 2127-2129` | **Vượt FB-V3-32 qua `cond_branch` & `LoopKind::While`:** `⎇ ¬true { ... }`, `⎇ false ∧ x { ... }`, và `⟳ false { ... }` vẫn gấp hằng thành `Goto`, khiến `prune_unreachable` xoá nhánh chết trước M6/M7/M8 ⇒ **vượt `E0401` (use-after-move) và `E0701` (vòng vô hạn không `div`)**! | **Xác nhận thực nghiệm** (`v4_11a2/a3/a4/b/c`: tất cả **`green []`**, LLVM `bld=0`, `run=0`) |
| **V4-07** | `crates/gt-glir/src/verify.rs:546-564`, `crates/gt-glirllvm/src/lib.rs:1051-1082` | **Lỗ hổng Verifier GLIR + Guard/GLIR→LLVM với `@gritrt_spawn`:** `verify.rs` chỉ kiểm chiều thuận (`Opd::Func(t) ⇒ đối số 0 của gritrt_spawn`), KHÔNG kiểm chiều ngược (`call @gritrt_spawn(a0, a1) ⇒ a0 phải là Opd::Func(t)`); `gt-glirllvm::lower` vẫn hạ `call @gritrt_spawn(null, null)` (hoặc con trỏ tuỳ ý) và gắn `!gt.obl !E0501` ⇒ vượt trọn bộ `gt_glir::verify` + LLVM verify + `gt_guard::check_module` + `check_abort_cover` rồi nhảy vào `null`/con trỏ tuỳ ý lúc chạy! | **Xác nhận qua đọc mã** |

### 2.2. Nhóm B — CAO toàn kho (11 phát hiện: `V4-08`..`V4-18`)

| Mã | Thành phần | Tóm tắt ngắn | Xác minh trên `363d430` |
|---|---|---|---|
| **V4-08** | `crates/gt-term/src/lib.rs:506-518` | **Hồi quy V3-35 — sập OOM/stack overflow compiler trên 2 dòng mã:** `ƒ f<T>(x: T) ! ∅ { f(Option::Some(x)) }` (chưa gọi) mở rộng đệ quy đa hình tới `20 000` mức vì thiếu kiểm `MAX_INSTANCE_DEPTH`. | **Xác nhận thực nghiệm** (`v4_04`: **SIGABRT exit -6** dưới giới hạn 1,5 GB) |
| **V4-09** | `crates/gt-types/src/exhaust.rs:210-234` | **Vượt ngân sách V3-28 — sập OOM compiler bằng tệp Ed2 5 KB:** `missing()` cấp phát toàn bộ `expanded` (`40 000 × 2 000 = 80M` dòng `Vec<Pat>`) *trước* khi kiểm `expanded.len() > *budget`. | **Xác nhận thực nghiệm** (`v4_05`: **SIGABRT exit -6** dưới giới hạn 1,5 GB) |
| **V4-10** | `crates/gt-types/src/check/call.rs:114-137`, `collect.rs:649-666` | **Sót V3-21d — tạo biến thể enum & chú thích kiểu bỏ qua ràng buộc generic của ADT:** `⊔ E<T: Copy> { A(T), B }` chấp nhận `E::A(Owned::new(&a, 1))` không báo `E0309`. | **Xác nhận thực nghiệm** (`v4_06`: **`green []`**, LLVM `bld=0`, `run=0`) |
| **V4-11** | `lib/std/src/std.gt:987` | **Lỗi biên `parse_f64` (PR #26) — bão hoà số mũ tại `e < 65536` làm đọc sai hoàn toàn chuỗi 64 KB:** `"1" + "0"*65536 + "e-655360"` (giá trị thật `0.0`) trả **`1.0`** (`0x3ff0...`); `"0." + "0"*65535 + "1e655360"` (`+inf`) trả **`1.0`**; `"1" + "0"*66000 + "e-655360"` (`0.0`) lật thành **`+inf`** (`0x7ff0...`)! | **Xác nhận thực nghiệm** (`std_f64_exp`: `4607182418800017408`; `std_f64_exp_flip`: `9218868437227405312`; `std_f64_exp_zero_to_one`: `4607182418800017408`) |
| **V4-12** | `crates/gt-guard/src/lib.rs:625-633` | **Vượt IR Guard G3 (V3-22):** không kiểm `section` trên global/hàm ⇒ `@ctor = internal constant [1 x ptr] [ptr @f], section ".init_array"` (`.CRT$XCU`) qua cả `check_module` lẫn `check_post` và chạy mã trước `gt_entry`/`main`. | **Xác nhận qua đọc mã + `opt-20 -passes=verify`** |
| **V4-13** | `crates/gt-guard/src/lib.rs:716-727` | **Vượt IR Guard luật 5:** `GetElementPtr` bỏ qua `text_poison_flag` (`!is_gep`) và global initializer không bao giờ bị quét `UB_FLAGS` ⇒ `ConstantExpr` `add nsw`/`nuw` trong GEP hoặc global vượt cả `check_module` lẫn `check_post`. | **Xác nhận qua đọc mã + `opt-20 -passes=verify`** |
| **V4-14** | `crates/gt-guard/src/lib.rs:442-463` | **Vượt IR Guard G6/G7:** `fn_attr_violations` chỉ đọc thuộc tính trên `FunctionValue`, bỏ qua hoàn toàn thuộc tính chuỗi trên **call-site** (`call double @g(...) #0` với `"unsafe-fp-math"="true" "fp-contract"="fast"`). | **Xác nhận qua đọc mã + `opt-20 -passes=verify`** |
| **V4-15** | `crates/gt-guard/src/lib.rs:199-221` | **Panic chưa bắt trong `gt-guard` trên LLVM 20 IR hợp lệ:** `runtime_address_violations` gọi `use_.get_user()` / `i.get_operand(k)` trên intrinsic ngoài danh sách cho phép (như `@llvm.experimental.noalias.scope.decl(metadata !0)` mà LLVM `-O2` tự sinh, hoặc `@llvm.coro.id` trả `token`), làm inkwell `0.10.0` **panic** thay vì fail-closed `E1101`. | **Xác nhận qua đọc mã + inkwell `0.10.0` + `opt-20`** |
| **V4-16** | `crates/gt-glirgen/src/body.rs:3048-3052, 4000-4157` | **2 lệch ngữ nghĩa `static` giữa LLVM trực tiếp và GLIR:** (a) câu lệnh vứt bỏ static `BAD;` bị `scan_alias` bỏ qua khỏi `Module::statics` (LLVM abort `overflow`, GLIR trả `0`); (b) hàm chết `unused() { BAD }` lại kéo `BAD` vào `Module::statics` (LLVM trả `0`, GLIR abort `overflow`). | **Xác nhận thực nghiệm phía LLVM (`v4_20` abort 70, `v4_21` trả 0) + đọc mã `gt-glirgen`** |
| **V4-17** | `tools/main_check.sh:18` | **Vượt V3-44 `main_check.sh`:** trong `case` Bash, `*` khớp cả `/`, nên mã sản phẩm `crates/gt-types/src/tests/evil.rs` khớp `crates/*/tests/*` và được báo **`MAIN_CHECK OK`**. | **Xác nhận thực nghiệm** (`MATCHED_AUX`) |
| **V4-18** | `tools/unsafe_inventory.py:20, 48, 116` | **Vượt V3-29 `unsafe_inventory.py`:** raw C-string Rust 2024 `cr#"hello " world"#` lật tính chẵn lẻ dấu `"` trong `strip()`, che giấu tuỳ ý `unsafe { ... }` (đếm = `0`); `#[cfg_attr(all(), unsafe(no_mangle))]` đếm = `0`; `forbid(unsafe_code)` chỉ cần 1 trong các root hoặc nằm trong submodule `#[cfg(test)]`. | **Xác nhận thực nghiệm** (cả 2 mẫu đều trả **count = 0**) |

### 2.3. Nhóm C — TRUNG BÌNH & THẤP toàn kho (19 phát hiện: `V4-19`..`V4-37`)

| Mã | Mức | Thành phần | Tóm tắt ngắn & bằng chứng trên `363d430` |
|---|---|---|---|
| **V4-19** | Trung bình–Cao | `crates/gt-secrets/src/lib.rs:321-472` | **4 đường vượt V3-30 `S202`:** (a) tuple `(&!dst, 0)` (`Rvalue::Aggregate`); (b) `id(&!dst)` / `o.get_mut()` (giá trị trả về của `Call`); (c) `■ Atomic::store/load`; (d) `Mutex::with`/`spawn` (hiệu ứng `poly`/`detach`). Cả 4 mẫu (`v4_07a..d`) đều `yellow ['S201']` (**0 `S202`**), LLVM in **`42`**. |
| **V4-20** | Trung bình–Cao | `tools/tsan_check.sh:24-88`, `tools/tsan_glir.sh:24-73` | **V3-29 fail-open còn sót:** `races()` chỉ tìm `WARNING: ThreadSanitizer:`, bỏ sót `ERROR:`/`FATAL:`; tiến trình chết mã `66` không có `thread leak` bị bỏ qua và xoá log; `run_rate` của đối chứng âm bỏ qua mã thoát crash. |
| **V4-21** | Trung bình | `crates/gt-fmt/src/printer.rs:574-591`, `gt-parser/src/exprs.rs:275-284` | **Vượt V3-27 `gt-fmt` — phá hỏng mã Ed2 hợp lệ với exit 0:** `(true \| false) ≔ b;` → `true \| false ≔ b;` (`E0101`) và `(Self { x }) ≔ self;` → `Self { x } ≔ self;` (`E0101`) do `c0.is_alphabetic()` khớp từ khoá; thêm `-(1?)` → `-1?` (xác nhận thực nghiệm `v4_08a/b/c`). |
| **V4-22** | Trung bình | `crates/gt-mir/src/build/expr.rs:1918-1930` | **Sót V3-34c:** `s.consume(s.f)` với `self` theo giá trị vẫn báo oan **`E0401`** (`v4_12`). |
| **V4-23** | Trung bình | `crates/gt-mir/src/build/expr.rs:2298-2327` | **Tương tác V3-34b/V3-33:** vòng lặp lồng trong `⋈` của `a..=b` ghi đè `pending_loop`, làm vòng ngoài mất khỏi `Body.loops` (`v4_13`). |
| **V4-24** | Trung bình | `lib/std/src/std.gt:1138-1150` | **Sót V3-40 — `HashMap::place` công khai:** 7 lần `m.place(0)` lấp đầy bảng → `m.insert(2, 20)` tăng `len` lên `2` nhưng `m.get(&2)` trả **`None`** (thực nghiệm `std_hashmap_place` trả **`2999`**). |
| **V4-25** | Trung bình | `lib/std/src/std.gt:511-534` | **CPU DoS O(n) ở `bn_mul_pow2` / `bn_mul_pow10` cho `n ≥ 1280`:** dù kết quả mod `2^1280` là `0` trong O(1), `std::bn_mul_pow2(&!a, 10_000_000_000)` treo vượt 2s (`exit 124 TIMEOUT`) ngay ở `--profile=release`. |
| **V4-26** | Trung bình | `crates/rig/src/project.rs:232-234` | **`Loader::load` bỏ qua kiểm `expect_name` khi gói đã cache trong `self.seen`:** `rig check` thoát 0 và ghi phụ thuộc ma `deps = ["c", "z_wrong"]` vào `rig.lock` (xác nhận thực nghiệm `rig_expect_name`; phụ thuộc thứ tự chữ cái!). |
| **V4-27** | Trung bình | `crates/gt-driver/src/verdict.rs:115-119` | **Vượt V3-38 Windows:** mã crash dương `> 255` (như `STATUS_FATAL_APP_EXIT = 0x40000015`) vẫn bị kẹp thành `ProgramExit(255)` thay vì `Internal` dù `gritrt_exit` giới hạn mã người dùng ở `0..=255`. |
| **V4-28** | Trung bình | `crates/gt-glirllvm/src/lib.rs:328-334` | **Va chạm không gian tên global vs hàm trong LLVM:** hàm tên `glir.g.<x>`, `glir.s.<s>`, hoặc `gt.attestation` bị LLVM âm thầm đổi tên thành `.1` trong khi `lower()` trả `Ok`. |
| **V4-29** | Trung bình | `crates/gt-glir/src/interp.rs:470-500` | **Panic & lỗi sandbox `abs_path` trên `IoFixture::default()` (`root == b""`):** `gritrt_fs_open(".")` panic tại `abs[1..]` (`index 1 out of range`); ghi tệp thành công giả trên `root` rỗng; `root` tương đối bị cắt mất byte đầu. |
| **V4-30** | Thấp–TB | `lib/std/src/std.gt:683, 864, 934` | **~20 hàm nội bộ `f64` bị xuất công khai `◈` + lỗi biên trực tiếp:** `std::f64_put_exp(..., i64::MIN)` và `std::ci_rest_eq("a", 5, "a")` đều abort `overflow` (xác nhận thực nghiệm exit 70); `dec_rounded_int` chặn lệch 1 (`dp > 20` thay vì `19`, hiện bị che bởi trường private của `F64Dec`). |
| **V4-31** | Thấp | `crates/gt-mir/src/build/expr.rs:852-864` | **Siết quá tay V3-34a:** `unsize_of` phát `BorrowKind::Unique` khi ép `&![T; N]` → `&[T]`, làm `f(r, r)` báo oan **`E0402`** (`v4_14`). |
| **V4-32** | Thấp | `crates/gt-resolve/src/lib.rs:166-178`, `gt-driver/src/lsp.rs:25-42` | `gt-resolve` không chuyển tiếp `out.report.truncated` của parser; `lsp.rs::read_msg` giới hạn độ dài từng dòng tiêu đề (8 KB) nhưng không giới hạn **số dòng tiêu đề** (DoS treo). |
| **V4-33** | Thấp | `crates/rig/src/cli.rs:488-558` | `rig add` hỏng trên `[dependencies] # comment`; `rig add`/`rig new` chèn đường dẫn vào TOML không thoát dấu `"`. |
| **V4-34** | Thấp | `tools/fuzz_total.py:15` | `SRC_DIRS["check"]` chỉ băm `crates/gt-driver/src`, bỏ qua mọi crate biên dịch mà `gt_driver::check()` gọi. |
| **V4-35** | Thấp | `crates/gt-glir/src/interp.rs:1141, 1375-1424` | Lệch đếm `secret_wipes` cho `Secret<()>` (`gt-glir` đếm `1`, `gt-rt` đếm `0`); bất đối xứng mô hình D5' khi worker `spawn` ghi vùng Arena/`gritrt_alloc` vừa tạo vào static. |
| **V4-36** | Thấp | `crates/gt-glirllvm/src/lib.rs:1322-1371` | `check_abort_cover` báo giả (fail-closed) khi LLVM gấp hằng `fcmp`/`bin`/`cast`/`select` mà `const_cond` chưa gấp. |
| **V4-37** | Trung bình (vận hành) | `capstone/solutions/{calc,csvstat,grep_lite,kvstore}/rig.lock` | Cả **4/4 ứng dụng capstone** đều thất bại `rig check` (**exit 10**: `gói 'std' đã đổi nội dung`) do `rig.lock` chưa được cập nhật lại sau PR #26 thêm `fmt_f64`/`parse_f64` vào `std.gt`. |

### 2.4. Nhóm D — ĐỌC CHÉO CHUYÊN SÂU `gt-layout`, Verifier GLIR (`verify.rs`) và `irnorm` (14 phát hiện: `V4-38`..`V4-51`)

| Mã | Mức | Thành phần | Tóm tắt ngắn | Xác minh trên `363d430` |
|---|---|---|---|---|
| **V4-38** | **Cao** | `crates/gt-layout/src/lib.rs:13-30, 107-113, 136-154`, `gt-glirgen/src/lib.rs:103`, `gt-codegen-llvm/src/lower.rs:673-748` | **`gt-layout` bỏ sót toàn bộ bản sửa chống tràn `FB-G2-04` (panic chia 0 & tràn/quấn `u64`) + `gt-codegen-llvm` thiếu chặn cỡ đối tượng:** `round_up` panic khi `a == 0` và tràn `u64` (panic debug / quấn về `0` ở release) trên `([u8; u64::MAX], u16)`, `([[u8; u32::MAX]; u32::MAX], ...)`, `Enum`; `lower_ty` bỏ qua kiểm đối chiếu khi `layout_of` trả `Err`; `huge_tup.gt` qua `check` **`green`** và làm `gritc build` release **treo >15s**! | **Xác nhận đọc mã + thực nghiệm `huge_tup.gt`** |
| **V4-39** | Trung bình | `crates/gt-layout/src/lib.rs:94-161`, `gt-glirgen/src/lib.rs:56-117`, `gt-glir/src/layout.rs:52-99` | **Phình hàm mũ `O(2^d)` & đệ quy không giới hạn:** `gt-layout` và `gt-glirgen::lower_ty` chỉ chặn `depth > 256` (không memoize/ngân sách nút) ⇒ chuỗi 27 dòng `S0..S25` phình `2^n` (`S16=0,17s`, `S18=0,48s`, `S20=1,74s`, `S25` **timeout >10s** trên release `gritc check`); `gt-glir/src/layout.rs` không có cả giới hạn độ sâu. | **Xác nhận đọc mã + thực nghiệm `tree_{16,18,20,25}.gt`** |
| **V4-40** | **Cao** | `crates/gt-glir/src/verify.rs:378-384, 779-790`, `gt-glirllvm/src/lib.rs:564, 585-593` | **Verifier GLIR ngược chuẩn LLVM trên `CondBr(c, join, join)` + `Phi`:** `want: BTreeSet` khử trùng `pred[join] = [0, 0]` thành `{"entry"}` và **đòi đúng 1 nhánh vào** (từ chối 2), nhưng `gt-glirllvm` phát `br i1 %c, label %g.join, label %g.join` với 1 incoming ⇒ **LLVM Verifier bác bỏ cứng** (`opt-20 -passes=verify`: `rc=1`, `PHINode should have one entry for each predecessor...`). | **Xác nhận đọc mã + `opt-20 -passes=verify`** |
| **V4-41** | **Cao** | `crates/gt-glir/src/verify.rs:645-651`, `gt-glir/src/interp.rs:1613-1620` | **Verifier GLIR chấp nhận 8 phép so sánh thứ tự trên `Ty::Ptr` mà `gt-glir::interp` bác bỏ là `Ub`:** `verify.rs` cho phép mọi `CmpPred` trên `Ty::Ptr`, trong khi `interp.rs` chỉ cho `Eq \| Ne` và trả `Ub("so sánh thứ tự trên con trỏ")` cho `Slt..Uge` (còn `gt-glirllvm` hạ bình thường ra `icmp slt/ult ptr`). | **Xác nhận qua đọc mã** |
| **V4-42** | Trung bình | `crates/gt-glir/src/verify.rs:133-135, 195-235, 608` | **Verifier GLIR bỏ kiểm 3 bất biến cấu trúc:** (a) `Term::Abort(kind)` không kiểm thuộc bảng 12 mã `abort_code` (qua `verify()` nhưng chết ở `gt-glirllvm`); (b) mảng ZST `[{} x 5000000000]` có `size == 0` qua `verify()` nhưng lỗi `u32::try_from` ở `gt-glirllvm`; (c) không chặn va chạm tên giữa `globals`/`statics` và `funcs`/`decls`. | **Xác nhận qua đọc mã** |
| **V4-43** | Trung bình | `crates/gt-glir/src/verify.rs:123-135, 488-495, 779-790` | **Khối không tới được trong Verifier GLIR bỏ qua hoàn toàn SSA dominance + đệ quy kiểu không giới hạn:** `!reach[bi]` cho qua `%x = add i64 %x, 1` (tự dùng trước định nghĩa) và `%x = phi i64` rỗng (0 đầu vào) trong khối chết; `has_void`/`size_ok` không có giới hạn độ sâu ⇒ tràn stack trên kiểu lồng sâu. | **Xác nhận qua đọc mã** |
| **V4-44** | **Cao** *(vỡ bất biến gốc `irnorm`)* | `crates/gt-glirllvm/tests/support/mod.rs:770-829` | **Bậc 0 (`normalized_functions`/`rename`) vứt bỏ toàn bộ danh sách tham số ở dòng `define` ⇒ đồng nhất hàm khác ngữ nghĩa ngay từ Bậc 0:** `l.split('@').next()` xoá kiểu, số lượng và thứ tự tham số; `%p0`, `%p1` nhận số `%v1`/`%v2` theo thứ tự *xuất hiện trong thân* ⇒ **`f(a, b) = a` ≡ `f(a, b) = b`**, **`sub(a, b)` ≡ `sub(b, a)`**, **`memcpy(dst, src, n)` ≡ `memcpy(src, dst, n)`** đều báo **trùng IR 100%** ở cả Bậc 0 lẫn Bậc 1! | **Xác nhận qua đọc mã (truy vết từng dòng `mod.rs:770-829`)** |
| **V4-45** | **Cao** *(đồng nhất hàm khác ngữ nghĩa)* | `crates/gt-glirllvm/tests/support/irnorm.rs:690-722, 761-828, 1005-1054` | **`aggstore` & `loadsplit` vứt bỏ `align N` gốc + `padding_unobserved` bỏ sót alias từ `getelementptr`:** cả hai luật thay `align N` bằng căn lề ABI (đồng nhất `align 1` hợp lệ với `align 8` UB); `padding_unobserved` coi mọi GEP trên `%alloca` là an toàn mà không lần theo `%g` ⇒ tách `store { i32, i1 }` kể cả khi `%g = gep i8, ptr %v1, 0; call @f(ptr %g)` quan sát trực tiếp byte đệm! | **Xác nhận qua đọc mã** |
| **V4-46** | **Cao** *(đồng nhất hàm khác ngữ nghĩa + IR sai kiểu)* | `crates/gt-glirllvm/tests/support/irnorm.rs:908-1001` | **`spill` không đối chiếu kiểu `load <T>` với kiểu trường `fs[idx]` và bỏ qua cỡ/căn lề `alloca`:** thay `load i32, ptr %gep_i64` (hay `load i8`) thành `extractvalue { ptr, i64 } %v0, 1` (kiểu `i64`!), vừa đồng nhất type-punning với `extractvalue` 64-bit, vừa sinh LLVM IR lỗi kiểu (`opt-20 -passes=verify`: `rc=1`, `defined with type 'i64' but expected 'i32'`), và xoá UB ghi tràn trên `alloca i8`. | **Xác nhận đọc mã + `opt-20 -passes=verify`** |
| **V4-47** | **Cao** *(đồng nhất UB/SEGFAULT với `ret void`)* | `crates/gt-glirllvm/tests/support/irnorm.rs:867-902, 1120-1177` | **`dead` & `dead_slot` xoá `load`/`store` ngoài biên (OOB) hoặc lệch căn lề trên `alloca`:** `alloca_rooted` không kiểm `inbounds`, biên độ dời hay căn lề ⇒ xoá `%p = gep i8, ptr %a, i64 999999999; %x = load i64, ptr %p, align 8`; `dead_slot` không kiểm cỡ/căn lề ⇒ xoá `store i64 0, ptr %alloca_i8, align 8`! | **Xác nhận qua đọc mã** |
| **V4-48** | **Cao** *(tạo LLVM IR hỏng SSA/PHI)* | `crates/gt-glirllvm/tests/support/irnorm.rs:1266-1331` | **`sinkgep` kéo GEP tiêu đề vòng lặp lên TRƯỚC `phi`:** với `%p = phi ptr [%init, %entry], [%next, %loop]` và `%next = gep i8, ptr %p, i64 1`, `emit(0)` đệ quy phát `%next = gep ... %p` **trước** `%p = phi ...` ⇒ phá vỡ cả vị trí PHI lẫn SSA dominance (`opt-20 -passes=verify`: `rc=1`, `Instruction does not dominate all uses!`). | **Xác nhận đọc mã + `opt-20 -passes=verify`** |
| **V4-49** | Trung bình | `crates/gt-glirllvm/tests/support/irnorm.rs:416-513` | **`switch` & `constbr` sinh LLVM IR hỏng CFG/`phi`:** `switch` rỗng (`[ ]`) xoá terminator để lại khối trống (`opt-20`: `rc=1`); `switch` tách khối không cập nhật nhãn tiền nhiệm của `phi` trong `%tgt`/`%dflt`; `constbr` xoá khối chết nhưng giữ nguyên `[val, %dead]` trong `phi` ở khối còn sống (`opt-20`: `rc=1`, `use of undefined value '%dead'`). | **Xác nhận đọc mã + `opt-20 -passes=verify`** |
| **V4-50** | Trung bình | `crates/gt-glirllvm/tests/support/irnorm.rs:391-412, 609-677, 1057-1086` | **`insert_chains` hỏng trên `insertvalue` nhiều chỉ số, `zst` xoá `alloca {}`/`call {}` đang dùng, `gep0` làm mịn `inbounds`:** `insertvalue { { i32, i32 }, i32 } undef, i32 %v1, 0, 1` bị `rsplit_once(", ")` ghi `fields[1] = Some("%v1, 0")` làm `evfold` phát `ret i32 %v1, 0` (sai cả trường lẫn cú pháp); `zst` để lại `%x` mồ côi khi `alloca {}` thoát hoặc `%x = call {}` bị chèn vào struct; `gep0` bỏ `poison` của `inbounds` trên con trỏ khác-null ngoài đối tượng. | **Xác nhận qua đọc mã** |
| **V4-51** | Thấp–TB | `crates/gt-glirllvm/tests/support/irnorm.rs:349-367, 581-586, 1376-1401` | **Tràn `u64` chưa kiểm trong `irnorm::layout`/`leaf_size`, `alloca_order` nâng dynamic `alloca`, `ovf` sai hằng `smul` không dấu:** `s * n` / `div_ceil * a + s` không `checked_*`; `alloca_order` đẩy `%p = alloca i8, i64 %n` lên trước lệnh định nghĩa `%n`; `ovf` giữ nguyên hằng `i8 255` thành `i16 255` thay vì `-1` trong `smul`. | **Xác nhận qua đọc mã** |

### 2.5. Các mục từ V3 kiểm lại vẫn còn mở trên `363d430`
- `V3-21c` (`Arena::alloc` nhận `Secret` qua generic `alloc_any<Secret<u64>>`): vẫn **`green []`** (không xoá `Secret` trong `Arena`).
- `V3-22` các ca hậu-xanh nhỏ: `t15` va chạm symbol impl (`green` → LLVM ICE exit 2), `t17` / `t08c` (`ice E9901`), `t21` `S as u32` (`green` → LLVM exit 3).

---

## 3. Chi tiết kỹ thuật đọc chéo chuyên sâu: `gt-layout`, Verifier GLIR và `irnorm` (`V4-38`..`V4-51`)

### 3.1. `gt-layout` & đối chiếu `gt-glir/src/layout.rs` / `gt-codegen-llvm` (`V4-38`..`V4-39`)

#### V4-38 [CAO]: `gt-layout` thiếu kiểm tràn `u64` / chia 0 (`FB-G2-04`) & `gt-codegen-llvm` thiếu chặn cỡ đối tượng
- **Vị trí:** `crates/gt-layout/src/lib.rs:13-30, 107-113, 136-154`; `crates/gt-glirgen/src/lib.rs:103`; `crates/gt-codegen-llvm/src/lower.rs:673-748`.
- **Chi tiết lỗi:**
  1. Khi sửa `FB-G2-04`, số học kiểm tràn (`checked_round_up`, `checked_layout`, `a.max(1)`) chỉ được thêm vào `crates/gt-glir/src/layout.rs`, còn `crates/gt-layout/src/lib.rs` vẫn dùng:
     - `round_up(n, a) = n.div_ceil(a) * a` (`L13-15`): panic chia 0 khi `pub fn struct_layout` nhận `Layout { size: 0, align: 0 }`; tràn `u64` khi `n > u64::MAX - (a - 1)` (vd `([u8; u64::MAX], u16)` qua `el.size.checked_mul(*n)` tại `L110` rồi tràn ở `round_up(u64::MAX, 2)` — panic ở debug, quấn về `size = 2` ở release!).
     - `off = round_up(off, f.align) + f.size` (`L23`): tràn `u64` trên `([[u8; 4294967295]; 4294967295], [[u8; 4294967295]; 4294967295])` dù mỗi chiều mảng đều `≤ u32::MAX` (qua `u32::try_from(*n)` của `lower.rs:703`)!
     - `AdtKind::Enum` (`L146-153`): `8 * k` tràn `u64` khi `max > u64::MAX - 7` và `8 + 8 * k` tràn khi `max > u64::MAX - 15`.
  2. `crates/gt-glirgen/src/lib.rs:103` tính kích thước biến thể enum qua `gt_layout::glir_layout(&st)` (hàm bão hoà `u64::MAX`, không gọi `checked_layout`).
  3. `crates/gt-codegen-llvm/src/lower.rs:675-676` chỉ đối chiếu `gt_layout::layout_of` trong `cfg!(debug_assertions)` và **im lặng bỏ qua** khi `layout_of` trả `Err`, đồng thời không kiểm cỡ đối tượng LLVM `≤ isize::MAX` cho tuple/struct/mảng lồng nhau.
- **Mẫu tái hiện thực nghiệm (`huge_tup.gt`):**
```text
ƒ f(x: ([[u8; 4294967295]; 4294967295], [[u8; 4294967295]; 4294967295])) → u32 ! ∅ { 0u32 }
ƒ main() → u32 ! ∅ { _g ≔ f; 0u32 }
```
- **Kết quả trên `363d430` (`./target/release/gritc`):** `gritc check --json` trả **`verdict: green`, exit 0**; `gritc build` (release) **treo vượt 15 giây (`TimeoutExpired`)** (và trong bản dựng debug, `gt-layout::struct_layout` tràn `u64` tại `L23`).

#### V4-39 [TRUNG BÌNH]: Phình hàm mũ `O(2^d)` & đệ quy không giới hạn độ sâu trong hệ bố cục kiểu
- **Vị trí:** `crates/gt-layout/src/lib.rs:94-161`; `crates/gt-glirgen/src/lib.rs:56-117`; `crates/gt-glir/src/layout.rs:52-99`.
- **Chi tiết lỗi:** `gt-layout::layout_inner` và `gt-glirgen::lower_inner` chỉ kiểm `depth > 256` nhưng không memoize theo `(DefId, args)` và không có ngân sách nút (trong khi `gt-glirgen/src/body.rs` đã đặt giới hạn 4 096 nút ở `25a710a`). Chuỗi 27 dòng `▢ S0 { a: u8, b: u8 } ... ▢ S25 { a: S24, b: S24 }` cùng `_x: Option<S25> ≔ Option::None;` có độ sâu chỉ `26 << 256` nhưng số lá là `2^25 = 33 554 432`.
- **Kết quả thực nghiệm trên `./target/release/gritc check --json`:** `S16`: **0,169s**; `S18`: **0,482s**; `S20`: **1,738s** (tăng ~4× mỗi +2 bậc); `S25`: **timeout >10s** ngay ở release! Riêng `crates/gt-glir/src/layout.rs` (`layout`, `checked_layout`, `field_offset`) không có cả giới hạn độ sâu lẫn ngân sách nút.

---

### 3.2. Verifier GLIR (`crates/gt-glir/src/verify.rs` — `V4-07`, `V4-40`..`V4-43`)

#### V4-40 [CAO]: Ngược chuẩn LLVM trên `CondBr(c, join, join)` + `Phi`
- **Vị trí:** `crates/gt-glir/src/verify.rs:378-384, 779-790`; `crates/gt-glirllvm/src/lib.rs:564, 585-593`.
- **Cơ chế:** Khi khối `entry` kết thúc bằng `condbr %c, join, join`, `pred[join]` là `[0, 0]`, nhưng `verify.rs:781` thu gọn `want` vào `BTreeSet<&str> = {"entry"}` và yêu cầu `names == want && names.len() == ins.len()` — tức **chỉ chấp nhận đúng 1 nhánh vào** `[0, entry]` và **từ chối 2 nhánh vào**. Khi hạ sang LLVM, `gt-glirllvm` phát `br i1 %c, label %g.join, label %g.join` (2 cạnh tiền nhiệm) kèm `%x = phi i64 [ 0, %g.entry ]` (1 nhánh vào).
- **Xác minh thực nghiệm bằng `opt-20 -passes=verify`:**
```text
// 1 nhánh vào (verify.rs CHẤP NHẬN, LLVM BÁC BỎ):
condbr_same_target_1phi: rc=1 | PHINode should have one entry for each predecessor of its parent basic block!
// 2 nhánh vào (verify.rs TỪ CHỐI G0401, LLVM CHẤP NHẬN):
condbr_same_target_2phi: rc=0
```

#### V4-41 [CAO]: Lệch verifier vs `interp` vs LLVM trên so sánh thứ tự con trỏ (`Ty::Ptr`)
- **Vị trí:** `crates/gt-glir/src/verify.rs:645-651` vs `crates/gt-glir/src/interp.rs:1613-1620`.
- **Cơ chế:** `verify.rs:646` chỉ kiểm `if !ty.is_int() && *ty != Ty::Ptr`, chấp nhận cả 8 vị từ có thứ tự (`Slt`/`Sle`/`Sgt`/`Sge`/`Ult`/`Ule`/`Ugt`/`Uge`) trên `Ty::Ptr`. Trong khi đó `interp.rs:1614-1620` chỉ xử lý `CmpPred::Eq | CmpPred::Ne` và trả `Err("so sánh thứ tự trên con trỏ")` (`Outcome::Ub`) cho 8 vị từ còn lại — còn `gt-glirllvm` vẫn hạ trực tiếp sang LLVM `icmp slt/ult ptr`.

#### V4-42 & V4-43 [TRUNG BÌNH]: Các lỗ hổng kiểm tra còn thiếu trong `verify.rs`
- **V4-42 (`verify.rs:133-135, 195-235, 608`):**
  1. `Term::Abort(_) => {}` (`L608`) không kiểm `kind` thuộc bảng 12 mã `abort_code` ⇒ `abort bogus` qua `verify()` nhưng lỗi ở `gt-glirllvm::lower` (`lib.rs:574-575`).
  2. `size_ok` (`L133-135`) chấp nhận `[{} x 5000000000]` vì `size == 0 <= isize::MAX`, nhưng `gt-glirllvm/src/lib.rs:266` bác bỏ ở `u32::try_from(*n)`.
  3. `verify()` (`L195-235`) tách riêng bảng `dseen`/`funcs` và `gseen` (`globals`/`statics`), chấp nhận `global @foo` / `static @foo` trùng tên với `fn @foo` / `declare @foo`.
- **V4-43 (`verify.rs:123-135, 488-495, 779-790`):**
  1. Với khối không tới được (`!reach[bi]`), `opd_ty` (`L488-495`) bỏ qua kiểm dominance hoàn toàn ⇒ `%x = add i64 %x, 1` (tự tham chiếu / dùng trước định nghĩa) và `%p = phi i64` (0 đầu vào khi `pred[bi].is_empty()`) đều qua `verify()` với 0 lỗi.
  2. `has_void` (`L123-130`) và `size_ok` (`L133-135`) đệ quy không có giới hạn độ sâu.
- *(Cùng với **V4-07** ở `verify.rs:546-564`: `call @gritrt_spawn(null, null)` không bị đòi `Opd::Func` ở đối số 0.)*

---

### 3.3. Bộ chuẩn hoá IR `irnorm` — Bậc 0 (`support/mod.rs`) & Bậc 1 (`support/irnorm.rs`) (`V4-44`..`V4-51`)

Bất biến nền tảng của `irnorm` (nêu ở đầu `crates/gt-glirllvm/tests/support/irnorm.rs:2-5` và `crates/gt-glirllvm/tests/irnorm.rs:1-2`) là **mỗi bước chuẩn hoá phải giữ nguyên ngữ nghĩa LLVM IR và KHÔNG được đồng nhất hai hàm khác ngữ nghĩa**. Dưới đây là các vi phạm cụ thể đã xác minh trực tiếp trên mã `363d430`:

#### V4-44 [CAO — Phá vỡ bất biến gốc ngay ở Bậc 0]: `normalized_functions` / `rename` vứt bỏ toàn bộ danh sách tham số
- **Vị trí:** `crates/gt-glirllvm/tests/support/mod.rs:770-829` (cụ thể `L778-785`).
- **Cơ chế:** Khi `k == 0` (dòng `define`), `rename()` thực thi `l = l.split('@').next().unwrap_or("").to_string();`, cắt sạch `@ten(T0 %p0, T1 %p1, ...)`. Vì tham số không được nạp sẵn vào `map` theo thứ tự chữ ký:
```text
// Hàm A: trả a - b                       // Hàm B: trả b - a
define i64 @f(i64 %a, i64 %b) {           define i64 @f(i64 %a, i64 %b) {
entry:                                    entry:
  %r = sub i64 %a, %b                       %r = sub i64 %b, %a
  ret i64 %r                                ret i64 %r
}                                         }

// Cả A lẫn B sau normalized_functions() (Bậc 0) ĐỀU thành:
define i64
%v0:
%v1 = sub i64 %v2, %v3
ret i64 %v1
```
- **Tương tự:** `define i64 @f(i64 %a, i64 %b) { entry: ret i64 %a }` ≡ `define i64 @f(i64 %a, i64 %b) { entry: ret i64 %b }`; `define i64 @f(i64 %a)` ≡ `define i64 @f(ptr %x)` (cùng ra `define i64`); và `L779-781` (`if let Some(p) = l.find(" #") { l.truncate(p); }`) cũng xoá luôn thuộc tính nhóm `#N` ở call-site.
- **Tác động:** Mọi phép đo `fns_equal` (Bậc 0) và `tier1` (Bậc 1) trong `corpus_exe.rs:276-295` và `glir_option_repeat.rs:61` đều mù hoàn toàn trước lỗi đổi thứ tự tham số hoặc sai kiểu tham số ở dòng `define`!

#### V4-45 [CAO — Đồng nhất sai ngữ nghĩa]: `aggstore` & `loadsplit` vứt bỏ `align N` gốc; `padding_unobserved` bỏ sót GEP-alias
- **Vị trí:** `crates/gt-glirllvm/tests/support/irnorm.rs:690-722, 761-828, 1005-1054`.
- **Cơ chế:**
  1. `split_store` (`L777`: `let (ptr, _) = ptr.split_once(", align ")?;`) và `loadsplit` (`L1018`: `let Some((p, _)) = p.split_once(", align ")`) bỏ qua giá trị căn lề gốc và viết lại bằng `layout(t).1` (căn lề ABI) ⇒ đồng nhất `store/load { ptr, i64 }, ptr %p, align 1` (an toàn với con trỏ không căn lề) với `align 8` (UB trên con trỏ không căn lề!).
  2. `padding_unobserved` (`L711-712`) chấp nhận mọi `getelementptr` nhận `%alloca` là `fine = true` mà không kiểm con trỏ kết quả `%g` đi đâu. Nếu thêm 1 dòng `%g = getelementptr i8, ptr %v1, i64 0` rồi `call void @f(ptr %g)` (hoặc `load i64, ptr %g` đọc cả 3 byte đệm của `{ i32, i1 }`), `padding_unobserved` vẫn giữ `%v1` trong `ok` và cho `aggstore` tách `store { i32, i1 } zeroinitializer` — vượt chính ca âm `aggregate_store_split_only_without_observable_padding` (`tests/irnorm.rs:228-243`)!

#### V4-46 [CAO — Đồng nhất type-punning & sinh IR lỗi kiểu]: `spill` bỏ qua kiểu của `load` và cỡ/căn lề `alloca`
- **Vị trí:** `crates/gt-glirllvm/tests/support/irnorm.rs:908-1001` (cụ thể `L961-989`).
- **Cơ chế:** `spill` khớp `%d = load <T>, ptr %gep` mà **không kiểm `<T> == fs[idx]`**:
```text
%v1 = alloca { ptr, i64 }, align 8
store { ptr, i64 } %v0, ptr %v1, align 8
%v2 = getelementptr inbounds nuw { ptr, i64 }, ptr %v1, i32 0, i32 1
%v3 = load i32, ptr %v2, align 4        // đọc 4 byte thấp (i32)
ret i32 %v3
// spill biến thành: %v3 = extractvalue { ptr, i64 } %v0, 1  (kiểu i64!) → ret i32 %v3
```
- **Xác minh bằng `opt-20 -passes=verify`:** `rc=1 | error: '%v' defined with type 'i64' but expected 'i32'`. Ngoài ra `spill` không kiểm cỡ/căn lề của `alloca %p` (nếu `%p = alloca i8, align 1`, `spill` xoá mất UB ghi tràn 16 byte!).

#### V4-47 [CAO — Đồng nhất UB/SEGFAULT với `ret void`]: `dead` & `dead_slot` xoá `load`/`store` OOB hoặc lệch căn lề trên `alloca`
- **Vị trí:** `crates/gt-glirllvm/tests/support/irnorm.rs:867-902, 1120-1177`.
- **Cơ chế:**
  - `alloca_rooted` (`L1158-1177`) chỉ lần `getelementptr` ngược tới `alloca` mà không kiểm `inbounds`, biên cỡ hay căn lề ⇒ `%g = getelementptr i8, ptr %a, i64 999999999; %x = load i64, ptr %g, align 8` (không dùng `%x`) bị `dead` xoá sạch thành `ret void`.
  - `dead_slot` (`L879-900`) không kiểm cỡ/căn lề của `store` so với `alloca` ⇒ `%a = alloca i8, align 1; store i64 0, ptr %a, align 8` (ghi đè ngăn xếp = UB) bị xoá sạch thành `ret void`.

#### V4-48 [CAO — Phá vỡ SSA dominance & vị trí PHI]: `sinkgep` đẩy GEP vòng lặp lên trên `phi`
- **Vị trí:** `crates/gt-glirllvm/tests/support/irnorm.rs:1266-1331`.
- **Cơ chế:** Trong khối vòng lặp:
```text
%loop:
%p = phi ptr [ %init, %entry ], [ %next, %loop ]
%next = getelementptr i8, ptr %p, i64 1
br i1 %c, label %loop, label %exit
```
`used_here` đánh dấu `%next` (được dùng bởi `phi` ở dòng 0). Khi `emit(0)` duyệt toán hạng của `%p = phi ...`, nó thấy `%next` trong `used_here` và đệ quy phát `%next = getelementptr i8, ptr %p, i64 1` **TRƯỚC** `%p = phi ...`!
- **Xác minh bằng `opt-20 -passes=verify`:** `rc=1 | Instruction does not dominate all uses! / %p = phi ptr [ %init, %entry ], [ %next, %loop ]`.

#### V4-49, V4-50, V4-51 [TRUNG BÌNH / THẤP–TB]: Các lỗi biến đổi còn lại trong `irnorm.rs`
- **V4-49 (`switch` `L416-464`, `constbr` `L467-513`):**
  - `switch i64 %c, label %d [ ]` (rỗng) bị `pop()` rồi không phát lệnh nào (`opt-20`: `rc=1`, `expected instruction opcode`). `switch` tách khối không cập nhật nhãn tiền nhiệm mới trong các `phi` của `%tgt`/`%dflt`.
  - `constbr` gọi `drop_unreachable` xoá khối `%dead` nhưng giữ nguyên `[2, %dead]` trong `phi` của khối `%join` còn sống (`opt-20`: `rc=1`, `use of undefined value '%dead'`).
- **V4-50 (`insert_chains`/`evfold` `L609-677`, `zst` `L391-412`, `gep0` `L1057-1086`):**
  - `%v2 = insertvalue { { i32, i32 }, i32 } undef, i32 %v1, 0, 1`: `rsplit_once(", ")` (`L624`) tách `k = 1` và `val = "i32 %v1, 0"`, khớp `ft == fs[1] == i32` ⇒ gán **`fields[1] = Some("%v1, 0")`**! Khi `%v3 = extractvalue { { i32, i32 }, i32 } %v2, 1`, `evfold` thay `%v3` thành `%v1, 0` (vừa sai trường, vừa làm hỏng cú pháp `ret i32 %v1, 0`).
  - `zst` (`L398-410`) xoá `%x = alloca {}, align 8` dù `%x` được truyền vào `call @f(ptr %x)` hay so với `null`, và xoá định nghĩa `%x` của `%x = call {} @f()` dù `%x` được dùng ở `insertvalue`.
  - `gep0` (`L1057-1086`) bỏ `getelementptr inbounds S, ptr %p, i32 0, i32 0` thành `%p`; theo LLVM LangRef, GEP `inbounds` độ dời 0 vẫn sinh `poison` khi `%p` khác `null` và không nằm trong đối tượng cấp phát.
- **V4-51 (`layout`/`leaf_size` `L349-367`, `alloca_order` `L1376-1401`, `ovf` `L581-586`):**
  - `s * n`, `off.div_ceil(a) * a + s`, `n * leaf_size(e)?` không kiểm tràn `u64`.
  - `alloca_order` kéo mọi `alloca` ở khối vào lên đầu, kể cả dynamic `%p = alloca i8, i64 %n` lên trước định nghĩa `%n`.
  - `ovf` trên `smul` với hằng không dấu hợp lệ của LLVM (vd `i8 255`) giữ nguyên `255` thành `i16 255` thay vì `-1`.

---

## 4. Các mẫu tái hiện trọng yếu của phát hiện toàn kho (`V4-01`..`V4-37`)

### V4-01a & V4-01b (Vượt V3-05 → Stack UAF & Arena UAF)
```text
// V4-01a: `Self` lifetime 's rò qua kiểu trả về (check: green, interp: ICE exit 2, LLVM: bld=0)
⊏ Leak { ƒ get<'a>(self, x: &'a i32) → &'a i32 ! ∅; }
▢ Hold<'s> { p: &'s i32 }
⊐ <'s> Leak for Hold<'s> { ƒ get<'a>(self, x: &'a i32) → &'s i32 ! ∅ { self.p } }
ƒ exploit<'a, T: Leak>(h: T, long: &'a i32) → &'a i32 ! ∅ { h.get(long) }
ƒ main() → i32 ! ∅ {
  x: i32 ≔ 1i32;
  r: &i32 ≔ { local: i32 ≔ 42i32; h ≔ Hold { p: &local }; exploit(h, &x) };
  *r
}

// V4-01b: trả về bất biến `&!'a &'b str` bị nới thành `'static` (check: green, LLVM: bld=0)
⊏ Store { ƒ slot<'a, 'b>(s: &!'a Self, tag: &'b str) → &!'a &'b str ! ∅; }
▢ Global { r: &'static str }
⊐ Store for Global { ƒ slot<'a, 'b>(s: &!'a Self, tag: &'b str) → &!'a &'static str ! ∅ { &!s.r } }
```

### V4-02 (Vượt V3-07 `&&!T` → Heap UAF SIGSEGV exit -11 trong Grit an toàn)
```text
ƒ main() → i32 ! {mem} {
  alloc ≔ root_alloc();
  μ opt: Option<Owned<i32>> ≔ Option::Some(Owned::new(&alloc, 42i32));
  r: &!Option<Owned<i32>> ≔ &!opt;
  s1: &&!Option<Owned<i32>> ≔ &r;
  s2: &&!Option<Owned<i32>> ≔ s1;
  p1: &!Option<Owned<i32>> ≔ &!(**s1);
  p2: &!Option<Owned<i32>> ≔ &!(**s2);
  ⌥ p1 {
    Option::Some(inner) ↦ { *p2 ← Option::None; *inner.get() },
    Option::None ↦ 0i32,
  }
}
```

### V4-03 (`const_cycles` bỏ sót `Drop` → SIGSEGV exit -11 trong `! ∅`)
```text
▢ Bomb { x: u32 }
⊐ Drop for Bomb { ƒ drop(&!self) ! ∅ { _u ≔ C; } }
□ C: u32 ≔ { b ≔ Bomb { x: 0u32 }; 0u32 };
ƒ main() → u32 ! ∅ { C }
```

### V4-04 (Hồi quy V3-14c → SIGSEGV exit -11 trên cả `dev`/`release`/`release-o2`)
```text
▢ Holder { t: (ƒ(Holder) → ! ! {div}, Secret<u64>) }
ƒ sink(h: Holder) → ! ! {div} { core::exit(0u32) }
ƒ main() → u32 ! {div} {
  h ≔ Holder { t: (sink, Secret::new(42u64)) };
  h.t.0(h)
}
```

### V4-05 & V4-06 (Vượt V3-15 `E0401` & Vượt FB-V3-32 `E0401`/`E0701`)
```text
// V4-05: vượt E0401 (green, LLVM trả 85)
▢ K { v: u64 }
ƒ take(a: K, b: u64) → u64 ! ∅ { a.v + b }
ƒ main() → u64 ! ∅ { k ≔ K { v: 42u64 }; take(k, k.v + 1u64) }

// V4-06: vượt E0401 & E0701 (green, LLVM bld=0, run=0)
ƒ main() → u32 ! ∅ {
  s ≔ Secret::new(1u32); _a ≔ s;
  ⎇ ¬true { _b ≔ s; ⟳ { } } ⇝ { };
  ⟳ false { _c ≔ s; ⟳ { } }
  0u32
}
```

### V4-08, V4-09, V4-11 (2 sập OOM compiler & lỗi biên `parse_f64`)
```text
// V4-08 (2 dòng → SIGABRT exit -6 dưới 1,5 GB):
ƒ f<T>(x: T) ! ∅ { f(Option::Some(x)) }
ƒ main() → u32 ! ∅ { 0u32 }

// V4-11 (`lib/std/src/std.gt:987` bão hoà `e < 65536`):
// "1" + "0"*65536 + "e-655360" (giá trị thật 0.0) ⇒ std::parse_f64_bits trả 0x3ff0000000000000 (1.0)
// "1" + "0"*66000 + "e-655360" (giá trị thật 0.0) ⇒ std::parse_f64_bits trả 0x7ff0000000000000 (+inf)
// "0." + "0"*65535 + "1e655360" (giá trị thật +inf) ⇒ std::parse_f64_bits trả 0x3ff0000000000000 (1.0)
```

---

## 5. Các giả thuyết đã kiểm chứng thực nghiệm và BÁC BỎ (giữ tỷ lệ báo giả bằng 0)

1. `std::dec_rounded_int` với `F64Dec` tuỳ ý: trường `F64Dec.d` là private (`E0203`), nên người dùng ngoài `std` chưa tự dựng được `F64Dec` vượt biên (chỉ ghi nhận lệch chặn `dp > 20` như lỗi phòng thủ nội bộ trong `V4-30`).
2. `gt-fmt` trên `t.0_0`: đã bị parser bác bỏ `E0101`, không gây ICE `gt-fmt`.
3. `E0601` (chia hằng cho 0) bên trong `⎇ ¬true` / `⟳ false`: **đã bị chặn đúng** (`red ['E0601']`) vì `bad_literals` chạy trước `prune_unreachable` (ngược lại `E0401` và `E0701` chạy sau nên vẫn bị vượt ở `V4-06`).
4. `cmpxchg ... monotonic seq_cst` trong `gt-glir/src/verify.rs`: đã xác nhận bằng `opt-20 -passes=verify` (`rc=0`) là hợp lệ theo LLVM 20 (C++17 P0418R2).
5. `irnorm::arrgep` với mảng lồng nhiều chỉ số (`i64 0, i64 %i, i32 1`) và `irnorm::spill` với `load/store volatile`: cả hai đều được `parse_ty` / phép cắt chuỗi hiện hành xử lý đúng, không báo sai.

---

## 6. Phần `CHƯA KIỂM`

- `cargo audit` (không cài sẵn `cargo-audit` trong VM, `AUDIT_EXIT=101`).
- 4 bộ oracle debug chạy vượt giới hạn 600s/lệnh: `gt-fmt` (`comments` — đã chạy >7m44s chưa xong do `tests/pass/` 279 KB), `gt-oblig` (`oracle`), `gt-term` (`term_oracle`), `gt-glirllvm` (`corpus_exe`/`corpus_exe_opt`/`ops_exe`/`golden_glir`), và các suite phụ còn lại của `gt-driver` ngoài 13 bộ cốt lõi đã chạy xanh.
- Chạy TSan (`tools/tsan_check.sh`, `tools/tsan_glir.sh`), fuzz 24h, Windows (MSVC/`NTSTATUS` thật/VS Code GUI), và ARM64/RISC-V trên `363d430`.
- Chạy cổng đầy đủ liền mạch `bash tools/gate_clean.sh` trên `363d430`.

---

*Báo cáo Đợt 4 (V4) — Họ model Gemini (`model-gemini-neon`), chỉ đọc, lập trên HEAD `363d430`, ngày 2026-12-06.*
