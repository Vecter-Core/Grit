# Bằng chứng điều kiện (i) của ADR-P2-02 (GLIR) — tổng hợp cho Giang (2026-12-02, Opus)

> **CẬP NHẬT 2026-12-02 (Opus, theo ủy quyền Giang):** đề xuất mục 4 đã được QUYẾT ĐỊNH — chấp nhận đọc lại CÓ SỬA thành (i′) năm vế (thêm mẫu số công khai theo lớp và đọc chéo luật `irnorm`); (i′) CHƯA ĐẠT TRỌN; không đổi TCB/READINESS. Xem `docs/PHASE2_ADR_DRAFTS.md` "Quyết định ủy quyền 2026-12-02" QĐ-5.
>
> **ĐỀ XUẤT, KHÔNG phải quyết định.** Tệp này KHÔNG đổi trạng thái TCB/READINESS/nhãn và KHÔNG thêm dòng vào `docs/TCB_INTRINSICS.md`.
> Mọi số dưới đây là số THẬT đã được ghi kèm lệnh/commit ở nguồn nêu cạnh; cột "Nguồn" phân biệt số **đo lại trong phiên này** với số **chép** từ tài liệu.

## 1. Điều kiện nguyên văn
ADR-P2-02 (DUYỆT hướng đi có điều kiện, `docs/DUYET_2026-11-23.md`): **(i)** hai đường hạ `MIR→LLVM` và `GLIR→LLVM` cho IR TRÙNG (sai khác chỉ ở tên giá trị) trên TOÀN corpus và cổng liền mạch xanh trước khi bỏ đường cũ; **(ii)** mỗi backend giữ Guard-post riêng; **(iii)** COFF/Windows qua TRƯỚC khi xét đổi mặc định dev; **(iv)** lý do backend x64 là ĐA DẠNG.
Bằng chứng yêu cầu trước khi đổi trạng thái TCB (hợp đồng đề xuất): golden GLIR toàn corpus; oracle vi sai interp ≡ LLVM-qua-GLIR ≡ LLVM-trực-tiếp (ngẫu nhiên); đột biến Guard + `gt-layout` + verifier GLIR ≥ 1/2 TỰ ĐỘNG; đọc chéo KHÁC HỌ model cho `gt-layout`.

## 2. Số liệu hiện có
| Hạng mục | Số | Nguồn |
|---|---|---|
| IR trùng **bậc 0** (đổi tên + bỏ metadata/thuộc tính/`alloca` chết) | 46/18213 hàm | chép: ADR-P2-02 Q6b, đo trên clone `a1d10a1` |
| IR trùng **bậc 1** (16 luật giữ ngữ nghĩa, có lập luận, `crates/gt-glirllvm/tests/support/irnorm.rs`) | **18195/18213** hàm; không tính 2 chương trình > 1000 hàm: **161/179**; chương trình trùng MỌI hàm **52/70** | chép: Q6b; ngưỡng chỉ-được-tăng `T1_MIN = 18195`, `T1_SMALL_MIN = 161` khoá trong `crates/gt-glirllvm/tests/corpus_exe.rs` (đọc mã phiên này) |
| 18 hàm còn khác | 15 Vec tăng dung lượng (`llvm.memcpy`+`umul.with.overflow` vs vòng chép); 1 chốt chia 0 phòng thủ chỉ ở codegen; 1 so sánh hỗn độ rộng; 1 công thức `cast_lossy` — đều khác biệt THƯỢNG NGUỒN có thật | chép: Q6b |
| Hành vi 3 đường (exe trực tiếp ≡ exe qua GLIR ≡ thông dịch GLIR), corpus | **70/70** chương trình so được, 0 lệch, 0 vi phạm Guard/chốt (d) | chép: Q6b + FB-P2-06 (460 tệp) |
| Hành vi, bộ sinh `obgen` | 150 seed × 3 = 450 lượt, 99 so được, 30 abort, 0 lệch | chép: ADR-P2-02 "Đã làm (2026-11-30)" |
| Từng lệnh GLIR (`ops_exe`) | 178 exe / 32769 lời gọi ≡ thông dịch GLIR | chép: như trên |
| Guard-post riêng đường GLIR→LLVM | `gt_guard::check_module` ĐẦY ĐỦ + chốt (d)-tương đương `check_abort_cover` | chép: Q7 |
| FB-P2-06 (chốt (d) đếm `gritrt_abort` trong khối chết) | ĐÃ SỬA: test đỏ `6bfde13`, tắt bản sửa ⇒ đỏ; `corpus_exe` 70/70 sau sửa | chép: `docs/FIELD_BUGS.md` FB-P2-06 |
| Đột biến `gt-glirllvm` | tay 7/7 giết; tự động vòng 1: 20 giết / 6 sống / 1 không biên dịch; vòng 2: 18 / 10 / 1; vòng 3 (L1089): 7/7 | **đếm lại phiên này** từ `docs/MUT_GLIRLLVM{,_AUTO,_AUTO_R2,_AUTO_R3_L1089}.jsonl` |
| Đột biến verifier GLIR | tự động 114: 104 giết / 2 sống / 8 không biên dịch | **đếm lại** `docs/MUT_GLIR_C1.jsonl` |
| Đột biến hạ MIR→GLIR + thông dịch | tự động: TOS 167 (123/44), TOS_R2 68 (43/25), VEC 31 (23/8), VEC_R2 14 (8/6); tay F64/Atomic 11/11 | **đếm lại** các `docs/MUT_GLIR_*.jsonl` |
| Đột biến `spawn` qua GLIR (S14, 2026-12-04) | `docs/MUT_GLIR_SPAWN.jsonl` **327 dòng = 207 `tự động` (`tools/mut.py`) + 120 `tay`** (đếm bằng lệnh phiên 2026-12-04); 282 giết, 34 sống CÓ lập luận (20 tự động + 14 tay), 11 không biên dịch (10 tự động + 1 tay); phạm vi: mô hình D5′ + khoá của interp, verifier G0113/G0114/`spawn_is_runtime_decl`, glirgen `spawn_op`/bước đệm, glirllvm hạ `spawn`/`RUNTIME_DECLS`/từ chối tên hàm hỗ trợ; tay bắt buộc: G0113 tắt ở TỪNG vị trí (23 mutant, đều giết), xoá nhánh thiếu-đích G0114 (giết) | **đếm lại** từ `docs/MUT_GLIR_SPAWN.jsonl`; sống tương đương theo mã (thông báo/nhánh dư), ca phòng thủ glirgen CHƯA KIỂM bằng MIR dựng tay |
| **(i′) vế 4 — mẫu số công khai (ROADMAP 0d #8, 2026-12-03)**: `tests/pass` 487 tệp `.gt` (356 không có `main`); **131 chương trình có `main`** = **98 so được** (ba đường) + **32 `main` không hạ được qua GLIR** + 1 bộ đo không so được (kiểu kết quả `main`). 32 theo lớp nguyên nhân GỐC: `spawn` **7**, I/O capability (`Cap<Fs/Clock/Env/Out>`, `Host::fs`) **11**, `core::exit` **0** (`tests/pass` không có mẫu dùng `core::exit`; `apps/`, `examples/` NẰM NGOÀI mẫu số này), hàm người dùng không có chữ ký GLIR (`main::ap`/`main::apply`; nghi tham số kiểu hàm — CHƯA KIỂM) **7**, hàm prelude chưa mô hình (`Option::is_some`) **1**, hằng ngoài tập con **5**, khác (`BinaryOp` trên kiểu không nguyên) **1** | **CẬP NHẬT 2026-12-04 (S12/S13): lớp `spawn` 7 → 0; `corpus_exe` 135 so được (ba đường ≡), 10 chương trình `spawn` chạy 5 lần × 2 exe, 0 phụ thuộc lịch (`SCHED_DEPENDENT_MAX = 0`), `UNLOWERED_CLASSES` `spawn` ngưỡng 0** (đo 486 s). Số 98/32 ở trên là số đo CŨ 2026-12-03. **đo phiên này** (`cargo test -p gt-glirllvm --test corpus_exe -- --nocapture`, 432 s); ngưỡng CHỈ-ĐƯỢC-GIẢM từng lớp (`UNLOWERED_CLASSES`) + `HARNESS_SKIP_MAX = 1` khoá trong `corpus_exe`; thử tăng một lớp (spawn 7 → ngưỡng 6) ⇒ ĐỎ "lớp không-hạ-được `spawn` tăng: 7 > 6" |
| **(ii) release/release-o2 trên đường GLIR (2026-12-04, `corpus_exe_opt`)** | CẢ HAI đường dựng ở CÙNG hồ sơ (`RELEASE_PASSES` + Guard-post `gt_guard::check_post` + chốt (d); release-o2 thêm `TargetMachine` -O2); `Release`: 509 tệp, **135 so được, 0 lệch, 0 vi phạm Guard-post**, 10 chương trình spawn R = 5, phụ thuộc lịch 0 (836 s); `ReleaseO2`: **135 so được, 0 lệch, 0 vi phạm**, spawn 10, phụ thuộc lịch 0 (832 s). Trước đó `corpus_exe` chỉ so ở dev (-O0) | **đo phiên này** (`cargo test -p gt-glirllvm --test corpus_exe_opt -- --nocapture`, mỗi hồ sơ một lần chạy riêng); không so IR sau tối ưu; chưa kiểm động Arena ở release (như sản phẩm) |
| **Golden GLIR toàn corpus (2026-12-04, `golden_glir`)** | `tests/golden_glir/manifest.txt`: 509 tệp `tests/pass`, mỗi tệp khoá số byte, số hàm, số instance không hạ được và SHA-256 của `gt_glir::print`; **500 tệp có hàm GLIR, 21926 hàm, 38 instance không hạ được**; hạ hai lần cùng văn bản, mọi module qua verifier, in-đọc-in ổn định (0 vấn đề); tái sinh hai lần ⇒ manifest giống hệt byte (cùng tiến trình khác lượt) | **đo phiên này** (35 s); khoá bằng băm (diff đọc được ở số hàm/byte; xem GLIR đầy đủ: `gt_glir::print`); tái sinh có chủ ý `GT_GLIR_GOLDEN_UPDATE=1`; CHƯA KIỂM trên Windows (CRLF/đường dẫn). **SỐ HIỆN TẠI 2026-12-04 (đếm bằng `awk` trên `manifest.txt` sau §14.7 C1): 531 tệp, 524 tệp có hàm GLIR, 21985 hàm, 36 instance không hạ được** (số 509/500/21926/38 ở trên là số đo CŨ) |
| **Số đo HIỆN TẠI (2026-12-04, sau ADR-P2-13 S17–S19 + §14.7 C1; lệnh chạy trên cây làm việc, cổng đầy đủ trên mã này CHƯA KIỂM)** | `corpus_exe` (415 s): 175 chương trình có `main` = **160 so được** (ba đường ≡, 0 lệch) + 14 `main` không hạ được + 1 ngoài khả năng bộ đo; thông dịch MIR ≡ exe 126; IR trùng bậc 1 **18329/18471** hàm (không tính 2 chương trình > 1000 hàm: **295/437**), chương trình trùng mọi hàm 89/160; lớp: spawn 0, I/O 0, đồng hồ 2, `core::exit` 0, hàm không chữ ký GLIR 7, prelude 0, hằng 5, khác 0. `glir_cover`: **3875/4104 thân, 21972/22021 instance**. `glir_apps`: **10/10 hạ được, ca ≡ 40/40**. `tests/pass`: 531 tệp | **đo phiên này** (`corpus_exe`, `glir_cover`, `glir_apps`, `golden_glir`); số 98/32/135 ở các dòng trên là số CŨ |
| Cổng liền mạch (MỚI NHẤT) | **XANH trên `312eaf6`** (clone sạch, `TEST_PASSED=1298 FAILED=0 SUITES=275`, 2026-12-04; ADR-P2-13 §14.7 **C3 ĐÃ ĐÁP ỨNG**) — gồm S17 (`&str ==`), S18 (đệ quy qua `Ref`), S19 | chép: HISTORY (dòng cổng `312eaf6`); trên mã SAU (mẫu C1, ngưỡng nâng) cổng CHƯA chạy |
| Cổng liền mạch (cũ) | XANH trên `cfb0337` (1115/0, 250 bộ, 2026-12-02); mã `irnorm` (`a8a98e9`) và `gt-glirllvm/src` (`9408ed4`) là tổ tiên của `cfb0337` | chép: HISTORY; tổ tiên **kiểm phiên này** (`git merge-base --is-ancestor`). `corpus_exe` thuộc đơn vị `gt-glirllvm` của `gate.sh` (đọc mã, không đo riêng) |

**Số đo 2026-12-22 sau GLIRFN-2** (`corpus_exe` đủ corpus, 1.716 s, exit 0): 566 tệp; 200 chương trình có `main` = so được 197 + `main` không hạ được 2 (đồng hồ, không tất định) + ngoài khả năng so 1 (kiểu kết quả `main`). Thông dịch GLIR ≡ exe 197/197. Thông dịch MIR ≡ exe 162; 35 không có tham chiếu (23 I/O, 12 hằng/`root_net`). Lớp "hàm người dùng không có chữ ký GLIR" 7 → 0.

### 2.1 L16-3(a) — Hàm người dùng thiếu chữ ký GLIR

Cả bảy chương trình đều truyền thẳng tên hàm làm đối số. Không có trường hợp lưu trong struct hoặc Vec, chọn theo nhánh, trả về hay truyền cho Mutex::with trong lớp này.

Trong `crates/gt-glirgen/src/body.rs`, tra chữ ký thất bại trước khi đọc đối số (3842–3847). Nếu chỉ gỡ bước này, hằng tên hàm ở đối số còn vướng nhánh `Operand::Const(_)` (870). Trong thân hàm nhận đối số, gọi qua tham số còn vướng `Callee::Value` (3840). Các lý do tiếp theo dưới đây suy từ mã, **CHƯA ĐO** trên compiler thay đổi.

| Tệp trong `tests/pass` | Hình dạng ở `main` | Trở ngại tiếp theo (CHƯA ĐO) |
|---|---|---|
| `206_fn_value_with_cap_param.gt` | `apply(emit, &o)`, hàm nhận `&Cap<Out>` | Hằng `emit`, rồi `f(out)` |
| `208_bc_fn_value_ref_param.gt` | `ap(id, &x)`, hàm trả tham chiếu | Hằng `id`, rồi `f(x)` |
| `E0901_ok_fn_without_pre_as_value.gt` | `ap(dbl, 3)`, gọi trực tiếp `inc` riêng | Hằng `dbl`, rồi `f(x)` |
| `E0901_ok_pre_fn_wrapped_as_value.gt` | `ap(pos_or_zero, 0)`, truyền hàm bọc kiểm điều kiện | Hằng `pos_or_zero`, rồi `f(x)` |
| `fnty_effects_div.gt` | `apply(w, 1u32)`, hiệu ứng `div` | Hằng `w`, rồi `f(x)` |
| `fnty_effects_io.gt` | `apply(w, 1u32)`, hiệu ứng `io` | Hằng `w`, rồi `f(x)` |
| `fnty_effects_mem.gt` | `apply(w, 1u32)`, hiệu ứng `mem` | Hằng `w`, rồi `f(x)` |

### 2.2 L16-3(b) — Hằng ngoài tập con

Thông báo chung ở `body.rs:870` không phân loại hằng. Đối chiếu nguồn cho thấy các tên hàm (`Const::FnItem`) được gán vào biến cục bộ. Sau khi đọc được hằng, lời gọi qua biến vẫn gặp `body.rs:3840` (suy từ mã, **CHƯA ĐO**).

| Tệp trong `tests/pass` | Hằng gán vào biến | Cách dùng |
|---|---|---|
| `207_bc_fn_value_ref_basic.gt` | Hàm tự do `id` | `f(&x)` trả tham chiếu |
| `209_bc_fn_value_ref_arena_ok.gt` | Hàm tự do `id` | `f(ar.alloc(7))` |
| `assoc_fn_as_value.gt` | Phương thức `B::get` | `f(&b)` |
| `intrinsic_direct_call_and_wrapper.gt` | Hàm tự do `my_shl` bọc intrinsic | `f(1u32)` |
| `user_fn_values.gt` | Phương thức `B::get` rồi hàm tự do `inc` | `f(g(&b))`, tính một chương trình |

**Phép đo L16-3, Linux 2026-12-22.** Lượt không lọc dừng sau 870 giây (124). Chạy lại binary `corpus_exe --test-threads=2 --nocapture` với `GT_GLIRLLVM_ONLY=/pass/<tên tệp>` và `GT_GLIRLLVM_TRACE=1` cho từng tệp cũ, lọc riêng `glir_atomic_order_borrows` cho mẫu mới. Kiểm tên tệp, cộng dòng `GLIR_KHONG_HA_DUOC mẫu số` và từng dòng lớp. Tất cả lượt riêng exit 0. Không áp ngưỡng toàn bộ trong lượt lọc.

| Mốc | Tệp | Có main | So được | Thiếu chữ ký | Hằng | Đồng hồ | Ngoài bộ đo |
|---|---:|---:|---:|---:|---:|---:|---:|
| 9bba9a44 | 562 | 196 | 181 | 7 | 5 | 2 | 1 |
| Thêm mẫu 88ba4559 | 563 | 197 | 182 | 7 | 5 | 2 | 1 |

Đề nghị O khi xét ADR-P2-14 phân biệt truyền tên hàm trực tiếp (7) với gán vào biến cục bộ (5). Cả hai nhóm cuối cùng đều cần gọi qua giá trị hàm.

## 3. Đánh giá
- Điều kiện (i) **NGUYÊN VĂN ("chỉ khác tên") KHÔNG ĐẠT**: bậc 0 = 46/18213. Lý do không phải lỗi mà là hai đường hạ khác nhau ở thượng nguồn (Q6).
- Điều kiện (i) **ĐỌC LẠI** thành "hành vi trùng 3 đường + Guard đầy đủ trên đường mới + IR trùng sau chuẩn hoá bậc 1 có lập luận, phần còn khác được phân loại" — **có bằng chứng** (bảng trên) trên mã đã qua cổng xanh.
- Điều kiện (ii) **đạt cho LLVM dev** (Guard-post riêng có, chốt (d) đã sửa FB-P2-06); **release/release-o2 trên đường GLIR: ĐÃ đo (2026-12-04): Guard-post (`check_post`) sau tối ưu + hành vi ≡ exe trực tiếp trên 135 chương trình, 0 lệch** (dòng `corpus_exe_opt` ở §2; vẫn là đo, không chứng minh; cổng liền mạch trên mã này CHƯA chạy).
- (iii) COFF/Windows: **CHƯA** (không có lượt nào trên Windows cho `gt-glirllvm`). (iv): không áp (chưa có backend x64).

## 4. ĐỀ XUẤT cho Giang (không tự đổi)
1. **Đọc lại điều kiện (i)** như mục 3 và ghi vào `docs/DUYET_*.md` mới; nếu đồng ý: trạng thái ADR-P2-02 đổi "DUYỆT hướng có điều kiện" ⇒ "điều kiện (i) ĐẠT theo cách đọc lại (đo, không chứng minh)". Không bỏ đường `MIR→LLVM`.
2. **TCB:** GLIR + `gt-layout` VẪN là ỨNG VIÊN — KHÔNG đề xuất vào `TCB_INTRINSICS.md` lúc này (thiếu mục 5). **READINESS/nhãn:** không đổi.
3. Nếu KHÔNG đồng ý đọc lại: lối duy nhất tới "chỉ khác tên" là thêm `memcpy`/`extractvalue`/`switch`/intrinsic tràn vào GLIR hoặc sửa codegen sản phẩm cho giống GLIR — cả hai bị bác ở Q6/Q6b (mở rộng tập lệnh ứng viên TCB vì hình dạng / đổi đường sản phẩm chỉ để đo). Opus khuyên KHÔNG.

## 5. Điều kiện CÒN THIẾU trước khi xét đổi trạng thái TCB của GLIR
1. ~~Golden GLIR của TOÀN corpus~~ — ĐÃ có (2026-12-04, `golden_glir`, §2): khoá băm SHA-256 từng byte văn bản GLIR của 509 tệp; chưa phải golden văn bản đầy đủ (chỉ băm + số hàm/byte) và chưa kiểm Windows.
2. ~~Đường GLIR ở hồ sơ release/release-o2 (Guard-post sau tối ưu)~~ — ĐÃ đo (2026-12-04, `corpus_exe_opt`, §2); còn Opus duyệt, và chỉ trong test (gritc không gọi GLIR).
3. COFF/Windows cho `gt-glirllvm` (`corpus_exe`, `ops_exe`) — cần máy Windows (Giang/agent Windows).
4. (2026-12-03: vùng `static` ĐÃ có — `docs/MUT_GLIR_STATIC.jsonl` 150 đột biến, 150 tự động, 124 giết, 11 sống phân loại, 15 không biên dịch.) L16-1 (Linux, 2026-12-22). `ops_exe` đã bắt lại đột biến L498. Đếm bằng Python trên từng sổ với `d = {r["id"]: r for r in map(json.loads, open(path))}`, rồi `Counter((r["source"], r["status"]) for r in d.values())`. Cả ba sổ đều 100% tự động. Theo thứ tự **giết / sống / không biên dịch**: `MUT_GLIRLLVM_LOWER_R4.jsonl` **0/8/0**, `MUT_GT_LAYOUT.jsonl` **32/11/0**, `MUT_GLIR_F64_ATOMIC_AUTO.jsonl` **81/16/6**. Phân loại và phạm vi ở HISTORY mục L16. Chốt phòng thủ còn sống và 113 đột biến ngoài vùng Guard-post nêu ở lần rà trước vẫn CHƯA KIỂM đầy đủ.
5. Đọc chéo KHÁC HỌ model cho `gt-layout` và verifier GLIR — cần Giang (chọn model/người).
6. Độ phủ (mẫu số ĐÃ công bố ở §2, vế 4; "toàn corpus" chỉ được nói khi mọi lớp = 0; spawn ĐÃ về 0 ở S12): thân/instance chưa hạ (I/O còn lại, static — static đang làm theo Q8; i128 chia; f32) ⇒ "toàn corpus" hiện là 70 chương trình so được, không phải mọi tệp có `main`.
7. Obligation-ID trong GLIR (luật 3 Guard trên đường GLIR hiện chỉ kiểm "đúng bảng") — cần Opus (thiết kế).
8. Cổng liền mạch xanh trên đúng mã SAU các bước trên.
