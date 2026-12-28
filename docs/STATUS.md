# STATUS — trạng thái hiện tại của Grit (ĐỌC TỆP NÀY ĐẦU TIÊN)

**HIỆN TẠI (2026-12-23)** — các mục ghi "CHỜ cổng sạch" bên dưới là ảnh chụp theo ngày ghi ở từng mục.
- `main` = `fe950bc5`; CI đầy đủ xanh, run 51657851107 (`linux-gate`, `linux-nollvm`, `windows-core`, `determinism`, `deny`, `tsan`). Trước đó `d4f9b136` (run 51638929056), `3710c191` (run 51603343130).
- Lô đang chờ CI trên `fix/borrowck-xr`: canh IR (GUARDX4), `gritc`/`rig` (DRVX, RIGX), kiểm mượn (OLDX: `n.next ← &n` từng được nhận sai, FB-OLDX-1), runtime (RTX-1), công cụ kiểm (TOOLX-1). Từng gói: `docs/HISTORY.md`, `docs/FIELD_BUGS.md`.
- Nhãn giữ `1.0.0-rc7`. TCB/READINESS không đổi. Cổng sạch liền mạch gần nhất ghi trong tệp này: `95216a75` (2026-12-28, Linux, VPS: 2 049 test đạt, 0 lỗi, 407 bộ, `GATE_TREE=eafff8bc…`). Cổng đầy đủ Windows trên mã hiện tại: CHƯA KIỂM.
- `--checks=cross` (R1), `--term=ranking` (R8) và đường GLIR vẫn TẮT theo mặc định.

**TRAITSEL (2026-12-22)** — FB-TRAITSEL-1/2/3, mã compiler cuối 502ac025. Tám bước gate Linux theo gói GREEN tại 49ec9e0e. Corpus, golden GLIR, oracle và 15 dự án đạt. Sau hồi quy E0313 đã chạy lại intrinsic_values 2/2. CHƯA KIỂM lại toàn bộ hai crate sau sửa bổ sung, gate đầy đủ và Windows. Xem HISTORY.

**TRAITLT (2026-12-22)** — c74c36ea chặn FB-TRAITLT-1/2 bằng E0311. 7ea9d746 qua tám bước gate Linux theo gói, corpus và oracle 45/45. CHƯA KIỂM gate đầy đủ và Windows. Xem HISTORY.

**TRAITPRE (2026-12-22)** — FB-TRAITPRE-1 sửa tại e417d53a. Corpus, 344 test gt-types/gt-oblig và golden GLIR đạt trên Linux. Cổng sạch CHƯA KIỂM. Chờ kiến trúc sư xem xét biến thể ↓ ở trait.

**MAINPRE (2026-12-21)** — FB-MAINPRE-1 sửa tại 45e04aea. Corpus và 213 test gt-oblig/gt-term đạt trên Linux, chờ cổng sạch.

**RIGAUTO (2026-12-20, Codex)** — `rig test --auto` giữ phản ví dụ khi không thể thử tiếp và báo CHƯA KẾT LUẬN nếu chưa chạy xong lần nào do hết nhiên liệu (`98fea436`, fix2 `0d992d73`). Linux rig 100 đạt, 3 bỏ qua, bắt 5/5 đột biến tay. Windows CHƯA KIỂM. CHỜ cổng sạch.

**Cổng sạch Linux (2026-12-20, kiến trúc sư, VPS)** — `tools/gate_clean.sh` trên main `35da7c39` XANH liền mạch 1 lượt: 1534 test đạt, 0 lỗi, 320 bộ, `GATE_TREE=8ee1593c…`. Phủ các mục ghi "CHỜ cổng sạch" bên dưới đã có trong commit đó (V4-26, V4-27, V4-33, V4-34, L17-E2a/E2b, L17-E3, APPSTD) và thư viện lô 1–3. Windows CHƯA KIỂM; `corpus_exe_opt` nằm trong cổng này.

**FB-V4-33 (2026-12-20, Codex)** — Đã sửa sáu lỗi rig add/new (`d81447ea`). Fix2 PR #48 (`8526935a`) hoàn nguyên cả khi ghi manifest lỗi. Linux 92 đạt, 3 bỏ qua có sẵn, 10/10 đột biến tay bị giết. Windows CHƯA KIỂM. CHỜ cổng sạch.

**L17-E / V4-33 (2026-12-19, Codex)** — Đã sửa TOML của rig (`e546cec6`, fix2 `d2633dc4`: tiêu đề mục có dấu cách). Tại thời điểm đó, Linux `cargo test -p rig` 80 đạt, 3 bỏ qua có sẵn; đột biến tay 6/7 bị giết, 1 không chạm tới (phòng thủ chiều sâu). Từ `d81447ea`, CLI Unix kiểm được thoát `\` qua `add_backslash_path` (tay-FBV433-7). Kết quả mới ở FB-V4-33 phía trên. Windows CHƯA KIỂM. CHỜ cổng sạch.

**APPSTD (2026-12-19, Codex)** — Đã sửa đường dẫn std của ba app (`305f6fc5`). Trên Linux, 14 dự án khớp lock, 444/444 ca khớp. Windows CHƯA KIỂM. CHỜ cổng sạch.

> **2026-12-16 · L17-E / V4-27** — Đã sửa tại `992d7e5`. Test mục tiêu Linux đạt. CHỜ cổng sạch. Windows CHƯA KIỂM.

**L17-E / V4-26 (2026-12-16, Codex)** — Đã sửa kiểm tên gói trong cache của rig (`6b8c67e`). 68 test đạt, 3 bỏ qua có sẵn. CHỜ cổng sạch do kiến trúc sư chạy.

**L17-E / V4-34 (2026-12-16)** — Đã sửa băm check/lsp (`87edee6`), CHỜ cổng sạch. Giờ trên băm mới CHƯA KIỂM.

**2026-12-17 · L17-E2b** V4-50, V4-51 đã sửa trong oracle irnorm. Phần gep0 SAI. corpus_exe đo trên 7ca718be: T1 18340/18483, nhỏ 306/449 (ngưỡng 18329/295), xanh. CHỜ cổng sạch, corpus_exe_opt và winlist Windows. Xem HISTORY.

**2026-12-17 · L17-E2a** V4-45..48 đã sửa trong oracle irnorm. corpus_exe đo trên cc10e39f: T1 18340/18483, nhỏ 306/449, xanh. CHỜ cổng sạch, corpus_exe_opt và winlist Windows. Xem HISTORY.

**L17-E3 (2026-12-17, Codex, cục bộ)** — V4-17/18/20 đã sửa. Bộ Python đạt (149 test, bỏ qua 8), 6/6 đột biến tay bị bắt. TSan thật, cổng sạch và CI CHƯA KIỂM. Xem HISTORY mục L17-E.

> Lập 2026-11-21 (GÓI 12) bằng cách GỘP và nén: `HANDOFF`, `PROJECT_STATUS`, `READINESS`, `PENDING_GIANG`, `SEED_FINISH_LINE`, `KNOWN_LIMITATIONS_DIGEST`. Cập nhật tại commit 5c8ca73f.
> Số liệu bên dưới được CHÉP từ các tài liệu đó (ngày ghi kèm), **không đo lại** trừ chỗ ghi "ĐO 2026-11-21". Bản gốc còn nguyên trong git: `git show e8a8ae5:docs/<TÊN>.md`.
> Lịch sử từng gói: `docs/HISTORY.md`. Kế hoạch tiếp: `docs/ROADMAP.md` (gần) và `docs/PHASE2_PLAN.md` (Giai đoạn 2). Giới hạn kỹ thuật chi tiết: `docs/KNOWN_LIMITATIONS.md`.

## 1. Dự án trong 6 dòng
1. **Grit**: ngôn ngữ (`.gt`) an toàn theo thiết kế, viết cho AI viết code; ký hiệu toán/logic (mỗi ký hiệu có bí danh ASCII). Chủ dự án **Giang** (trả lời bằng TIẾNG VIỆT).
2. `gritc` (Rust, workspace gồm 21 crate `gt-*` + `rig`; `runtime/gt-rt` là workspace riêng): kiểu → MIR → mượn/sở hữu → nghĩa vụ số học → dừng/hiệu ứng/đa luồng → quét secret → PHÁN QUYẾT → LLVM → IR Guard.
3. **Fail-closed**: ĐỎ (`E…`) hoặc ICE (`E9901`) ⇒ không binary, không chạy; "không biết" = chưa chứng minh = không qua; VÀNG (`S…`) vẫn chạy và cảnh báo.
4. Bằng chứng an toàn = corpus có oracle + đột biến + đọc mã (cùng họ model). **KHÔNG phải chứng minh hình thức; chưa có kiểm toán độc lập** (`docs/SAFETY_CLAIMS.md`).
5. M0–M11 có mã; có `lib/std`, 6 công cụ dogfood (`examples/`), 4 capstone (`capstone/`), 3 app mẫu (`apps/`), LSP mức tối thiểu. **Giai đoạn 2 đã mở 2026-11-23 theo lệnh Giang (mục dưới).**
6. Vai trò: Giang = chủ dự án; Claude = kiến trúc sư; người thực thi = Claude Sonnet 5.5 (Giang CHỈ dùng Claude từ 2026-11-19).

## 2. Nhãn và cổng
Nhãn hiện hành: **`1.0.0-rc7`** (ứng viên, **CHƯA** phải `1.0.0-seed`). Nguồn sự thật: `version` của `crates/gt-driver/Cargo.toml` (`tools/version_docs.py` khoá các tài liệu khớp mã).

| Mục | Trạng thái (nguồn, ngày) |
|---|---|
| Cổng đầy đủ Windows rc7 | **GREEN** — `GATE_TREE=c0d7b267…`, 1054 test / 0 lỗi / 215 bộ (HISTORY GÓI 11, 2026-11-20) |
| Cổng đầy đủ Linux rc7 | **CHƯA chạy** (rc6 GREEN ở WSL2 trên `16c37f0`, `GATE_TREE` khớp Windows; 2026-11-20) |
| CI GitHub | Chạy được trên `Vecter-Core/Grit`. Run xanh đầy đủ gần nhất: 51571111320 trên `77d2cdb4` (2026-12-24) |
| Nhánh (2026-12-24) | `origin` = `Vecter-Core/Grit`, `main` = `fe950bc5`. Quy tắc `main`: chỉ fast-forward tới commit có CI xanh (`tools/main_check.sh`) |
| Máy này (đo 2026-11-21) | Linux, `cargo 1.98.1` (đúng bản ghim): dựng `gritc` **không-LLVM** được; thiếu LLVM 20 (có 17/18) ⇒ backend `llvm` và test chạy nhị phân thật **CHƯA dựng được ở đây** |
| Test không-LLVM (ĐO 2026-11-21) | trước dọn: 181 bộ/863 test đạt/0 lỗi (≈ 2.263 s; 5 bộ chiếm 89,7% thời gian); sau dọn: 931 ⇒ 821 test; 781 đạt, 37 lỗi (tất cả ở 7 bộ `rig`, cần LLVM), `comments.rs` 1.337 s ⇒ 695 s. Chi tiết, cách đo và việc còn dở: `docs/HISTORY.md` mục 7. Cổng đầy đủ và test LLVM **CHƯA chạy** |

**L17-CI+G15 (2026-12-15, Sonnet; nhánh `claude/cool-cray-hqha6n`; CHỜ cổng sạch + CI trên mã cuối):** sửa 4 job CI đỏ (deny/serde yanked, nollvm, clippy Windows, danh sách test Windows thật + `platform_tests_unix_only.list`; `deny`/`linux-nollvm`/`determinism` XANH ở run `49493421327`, `windows-core` các bước XANH, `linux-gate` đỏ nhanh ở bước diff danh sách đã sửa sau đó — CHƯA có run xanh trên mã cuối); G12(b) kiểm đích; Guard G15 (V4-14, §28.9 (a)) — G14/G15/G16/G12(b) đều CHỜ DUYỆT. Nhãn GIỮ `1.0.0-rc7`; KHÔNG đổi READINESS/trạng thái TCB. Chi tiết: HISTORY "L17-CI+G15".

**R1 (2026-12-16, Sonnet; đã ở `main`, CI đầy đủ xanh trên `43aa4f0a`):** `gritc check --checks=cross` (mặc định TẮT) chỉ xoá `Assert` khi M7 xoá VÀ gt-invcheck (ngoài TCB) xác nhận: 356/362 trên `tests/pass`, "thêm" 104 không xoá; xem HISTORY mục R1.

**R8 (2026-12-16, Sonnet; đã ở `main`, CI đầy đủ xanh trên `43aa4f0a`):** `gritc check --term=ranking` (mặc định TẮT, cấm với release) chỉ GỠ E0701 của vòng `⟳ cond` khi kernel chứng nhận hàm xếp hạng: `rankbench 3000 strip narrow` R8 nhận 1182, nhận-mà-cạn-nhiên-liệu 0, M8-nhận-R8-bác 0; phép dịch của gt-invcheck thành TCB cho quyết định đó (`TCB_INTRINSICS.md` mục R8, CHỜ DUYỆT); đột biến 49/80 giết, 31 sống sót ghi `docs/MUT_R8.jsonl`; xem HISTORY mục R8.

**Ghi chú duyệt (2026-12-15, cập nhật):** `crates/gt-codegen-llvm/src/lower.rs` và diff Guard G14, G15, G16, G8′, G12(b) ĐÃ DUYỆT lúc 16:04 UTC 2026-12-15 sau khi Opus đọc chéo, không thấy lỗi an toàn (nguồn: tin liên phiên được Giang cho phép; văn bản gốc không có trong commit; thay căn cứ cũ ở `abe0f94`). Mọi nhãn/READINESS/TCB khác KHÔNG đổi; Guard G11, G12 (không (b)) vẫn CHỜ DUYỆT; GL1–GL9 CHỜ DUYỆT; Windows/COFF đầy đủ CHƯA KIỂM.

**GÓI 12 phần 2 (2026-11-21):** mượn hai pha (ADR-C14), ép `&[T; N]` → `&[T]` (ADR-C15), vòng/đệ quy qua `/` và `%` chứng minh được dừng
(ADR-C16). Nhãn GIỮ `1.0.0-rc7` (chưa có cổng đầy đủ trên mã mới — không đổi nhãn khi chưa có bằng chứng). Kế hoạch từng M: `docs/ROADMAP.md` mục 0b.

**GÓI 12 phần 3 (2026-11-22):** thẩm định đánh giá quản lý bộ nhớ của Gemini; làm phần dùng được: `std::Slab` (ADR-C17, oracle 40×120 thao tác, 2 đột biến bị giết); đề xuất `GlobalAlloc` + hạ `Drop` (ADR-C18, CHƯA LÀM — cần hợp đồng TCB + LLVM). Nhãn GIỮ `1.0.0-rc7`.

**GÓI 12 phần 4 (2026-11-23):** ADR-C18 bước 1 — `Drop` người dùng CHẠY THẬT (thông dịch + exe LLVM): luật M4 (E0313), cờ drop/drop mở (elaboration giữa M5 và M6), dropck ở M6, đệ quy qua drop ⇒ E0703 ở M8. Oracle 60 chương trình × 2 backend; đột biến tự động 107 (70 giết / 25 tương đương / 12 không biên dịch). Container đám mây giờ có LLVM 20 (`tools/setup_cloud.sh --install-system`). Nhãn GIỮ `1.0.0-rc7` (chưa có cổng đầy đủ trong clone sạch).

**GÓI 12 phần 5 (2026-11-23):** `Owned<T>` (ADR-C18 bước 2, TCB B5 — bằng chứng có, CHƯA duyệt). Cổng clone sạch trên `102d968`: test 955/0 nhưng RED ở `failopen` (thiếu baseline, đã sửa ở `3b17f1f`); **cổng clone sạch trên `3b17f1f` XANH liền mạch (957/0, 202 bộ, Linux + LLVM 20)**. Nhãn GIỮ `1.0.0-rc7` (đổi nhãn là quyết định của Giang).

**GIAI ĐOẠN 2 ĐÃ MỞ (2026-11-23, lệnh Giang; ADR-P2-00).** Xong: **A1 xoá Secret** (ADR-P2-03, TCB B6 CHỜ DUYỆT); **A2/A3 bước 1** kernel chứng chỉ Farkas `gt-kernel` (ADR-P2-04; M7/M8 chỉ tin kernel; đột biến 72/76, 4 sống có lập luận). **A2 bước 2** M7 giữ sự kiện tuyến tính (ADR-P2-05; oracle 82/82, cổng sạch Linux XANH 970/0 trên 52cf4f5). Tiếp: B0 (khoanh phụ thuộc LLVM + đo) và ADR thiết kế SMT (A2). Hiệu năng (dòng D) để CUỐI theo lệnh.

**GLIR (ADR-P2-02/13; cập nhật 2026-12-04, GLIR + `gt-layout` VẪN là ỨNG VIÊN, không đổi TCB/READINESS/nhãn):** cổng liền mạch sạch XANH trên `312eaf6` (1298/0/275) — gồm S17 (`&str ==`), S18 (đệ quy qua `Ref`) ⇒ điều kiện C3 của duyệt §14 ĐÃ ĐÁP ỨNG. Số đo hiện tại (lệnh chạy trên cây làm việc sau §14.7 C1, cổng trên mã này CHƯA KIỂM): `glir_cover` 3875/4104 thân, 21972/22021 instance; `corpus_exe` so được 160/175 (ba đường ≡, 0 lệch), IR trùng bậc 1 18329/18471; `glir_apps` 10/10 hạ được, ca ≡ 40/40; golden 531 tệp. Giới hạn mở: chu trình qua `Vec`/`Owned` ngoài tập con (KNOWN_LIMITATIONS); hàm kiểu-hàm (`main::ap`/`apply`) cần ADR riêng; Windows/COFF CHƯA KIỂM. Chi tiết: `docs/GLIR_DIEU_KIEN_I.md`, `docs/HISTORY.md` #13d.

## 3. Luật làm việc (bản đầy đủ: `AGENTS.md`, `.claude/skills/grit-contract.md`)
- Chỉ báo số liệu THẬT từ lệnh đã chạy; ghi `CHƯA KIỂM` cho phần chưa kiểm. Không báo xong khi chưa có cổng liền mạch xanh trên đúng mã đó.
- Lỗi soundness/false negative = lỗi nghiêm trọng nhất: test ĐỎ trước, sửa sau trong commit riêng, ghi `docs/FIELD_BUGS.md`, mở rộng bộ sinh/oracle, kiểm bằng cách tắt bản sửa.
- Cổng đỏ ⇒ sửa rồi chạy LẠI TOÀN BỘ cổng. Không `#[ignore]`/`todo!()`/stub để qua. Không đổi TCB/READINESS khi chưa có cổng xanh.
- Xoá tệp đã theo dõi: ghi `docs/DELETIONS.md` CÙNG commit (`tools/commit_check.sh`). Không `reset --hard`, `clean`, force-push, push `main`.
- Một Cargo tại một thời điểm; `CARGO_BUILD_JOBS=2`, `--test-threads=2`; lô nặng ≤ 15 phút; `bash tools/preflight.sh` trước mỗi lô.
- Không thêm cú pháp/từ khoá/intrinsic nếu chưa có ADR + hợp đồng TCB. Phiên viết chương trình Grit chỉ sửa `apps/` và ghi `docs/USER_BUGS.md`.

## 4. Điều kiện chuyển Giai đoạn (GRIT_PLAN §7) — 12 điều kiện (kiểm 2026-11-18, giữ nguyên tới nay)
Đạt: **#4** (mã lỗi có tài liệu + test), **#7** (Obligation IR đóng băng, ADR-039), **#11** (E0601/E0307), **#12** (capability). Đạt có điều kiện: **#1** (test xanh; còn false negative tiềm ẩn), **#3** (6 dogfood + benchmark, một máy), **#5** (tái lập ở `dev`; chưa `release`), **#9** (đột biến 361/591/554: chấp nhận bằng lập luận + 24.143 chương trình đo máy), **#10** (191 đột biến M7 nhóm nguy hiểm: 30 chỉ có lập luận; `--checks=all` mặc định). **Chưa**: **#2** ĐẠT (2026-12-14, Giang chạy trên Windows: lexer 24,08 h / parser 24,07 h TRÊN BĂM HIỆN TẠI `69883f4b8853`/`4e3add5928d9`, 288 phiên `ok`, 0 phiên lỗi; `python tools/fuzz_total.py --done-on-current-hash` exit 0; mã lexer/parser không đổi băm kể từ đó; fuzz `check` chưa nằm trong điều kiện 24 h), **#6** (Giang đọc KNOWN_LIMITATIONS), **#8** (schema JSON đã khoá; LSP mới có chẩn đoán/định dạng/hover/định nghĩa cấp item; bước 1 cứng hoá chống sập và bước 3 hover mọi biểu thức/định nghĩa theo `Res::Def`/phương thức/trường đã làm 2026-12-15, CHƯA cổng sạch — xem HISTORY "LSP bước 1", "LSP bước 3"; bước 2 (fuzz khung `lsp_frame`: 55.168 lượt/660 s ở băm `8df3b7dad284`, 0 sập, ≥ 10 phút Q-LSP6 — nhưng chưa có job CI, CHƯA KIỂM trên Windows) và bước 4 phần oracle chéo (LSP ≡ `check --json` trên 1277/1277 mẫu đơn tệp của `tests/{pass,fail,warn}`, bỏ qua 17 mẫu nhiều tệp; phát hiện và sửa FB-LSP4-01) đã làm 2026-12-15, CHƯA cổng sạch (`gate_clean` do điều phối chạy): còn `gate_clean` xanh liền mạch trên đúng mã rồi mới đề nghị đổi nhãn #8 — xem HISTORY "LSP bước 2 và 4"). **Nhãn #8 KHÔNG đổi (vẫn Chưa).** **Phase 1 CHƯA xong.**

## 5. Điều kiện nhãn `1.0.0-seed` (sáu mục A1–A6; định nghĩa: mục 9 dưới)
| Mục | Trạng thái | Ghi chú |
|---|---|---|
| A1 dùng được | có điều kiện | dogfood + capstone chạy đúng; capstone K1/K2/K4 trên Windows và phiên sạch viết lại **CHƯA** |
| A2 an toàn | **CHƯA** | fuzz lexer/parser 24 h ĐÃ ĐẠT (2026-12-14); còn thiếu: không TSan/loom đầy đủ; đọc chéo khác họ chỉ ở `gt-rt` + `gt-guard` (≈ 2.650 dòng); ≈ 63.000 dòng checker chưa đọc chéo |
| A3 cổng xanh liền mạch | đạt | Windows rc7 xanh (mục 2); Linux rc7 **CHƯA** |
| A4 tái lập & di động | có điều kiện | exe Grit tái lập (dev, release, release-o2); tái lập của chính `gritc` chưa đo |
| A5 tài liệu kiểm được | đạt | `tools/doc_test.py` (207 khối) + `STD_REFERENCE` khoá từng byte |
| A6 đóng băng | có điều kiện | `docs/spec/FREEZE.md`; M13 chưa đủ |

## 6. TCB (thứ phải tin mà compiler không tự kiểm)
- Intrinsic/runtime: 42 dòng ở `docs/TCB_INTRINSICS.md`, mọi dòng `ỦY QUYỀN: KIẾN TRÚC SƯ DUYỆT HỢP ĐỒNG` — **chỉ nghĩa hợp đồng được chấp nhận, KHÔNG phải kiểm toán mã**. Nhóm CAO (H1–H10) đã qua đọc mã đối kháng cùng họ model; **chưa có người/model khác họ đọc độc lập toàn bộ** (`docs/TCB_CODE_AUDIT*.md`, `docs/CROSS_REVIEW_COVERAGE.md`).
- Thành phần TCB khác: M6/M7/M8 checker, M9 secrets, `gt-guard`, `gt-llvm/src/shim.rs` (FFI LLVM), LLVM 20, linker, OS.
- Chỉ đổi dòng TCB/READINESS khi có bằng chứng và cổng liền mạch xanh trên đúng mã đó.

## 7. CHỜ GIANG (agent không đánh dấu thay)
**KHẨN**: (1) chép bản sao ngoài máy (`tools/make_export.sh` ⇒ thư mục export, ≈ 15 MB) ra USB/kho khác — mọi commit sau `4a520f1` chỉ có cục bộ vì GitHub bị đình chỉ (`docs/HISTORY.md`, mục GitHub); (2) xử lý đình chỉ qua GitHub Support rồi `gh auth refresh`; (3) kiểm fixture bí mật: các chuỗi giả trong `tests/warn/S101_*` và `crates/gt-secrets/tests/secrets.rs` — nếu trùng khoá THẬT của bạn thì thu hồi (quét 542 commit 2026-11-19: không thấy bí mật thật); (4) email tác giả commit gõ sai tên miền: xem `git show e8a8ae5:docs/PENDING_GIANG.md` mục "Email tác giả commit" (không chép vào đây).
**Quyết định**: giấy phép (repo đã có `LICENSE` GPL-3.0-only; xác nhận — quyết định pháp lý của chủ sở hữu, KHÔNG thuộc ủy quyền 2026-11-23). Đã duyệt theo ủy quyền 2026-11-23 (`docs/DUYET_2026-11-23.md`): TCB B5/B6/K, ADR-P2-00/01/02(có điều kiện)/03, ADR-C13 (edition 2), ROADMAP; ADR-C12 đã quyết (b) ở §8.
**Việc chỉ người làm được**: đọc `KNOWN_LIMITATIONS.md` (#6); thử `editors/vscode` trong VS Code thật (`docs/QUICKSTART_VSCODE.md`); mở hai phiên capstone sạch (Haiku 5.5, Sonnet 5.5; `docs/CAPSTONE.md`); fuzz qua đêm `bash tools/fuzz_loop.sh 26 --parallel` (đóng WSL/trình duyệt để bộ nhớ ảo ≥ 4 GB); cài đặt GitHub (Secret scanning, Push protection, Private vulnerability reporting, Actions chỉ-đọc).
**Việc AI làm được khi có lệnh**: cổng Linux rc7; S3 (fuzz WSL + TSan); S4 (độ phủ nhóm D); fuzz typechecker trong `fuzz.yml` (target `check` ĐÃ thêm 2026-12-03, chưa chạy trên GitHub; xem HISTORY); phiên Opus đọc mã checker (R11c).

**L17-D4 (2026-12-16)** GL9 (FB-V4-28) đã sửa phòng thủ ở `9bbe6e6`. CHỜ cổng clone sạch và duyệt hợp đồng. Windows/COFF CHƯA KIỂM.

**L17-D3 (2026-12-15, Sonnet 5.5; ĐÃ DUYỆT 2026-12-15 16:04 UTC (G16, G14, G8′, G15, G12(b)); cổng clone sạch Linux XANH trên fad3f1a: 1420/0/294; G15/G12(b)/CI: cổng sạch Linux XANH trên d252201 1426/0/294 + CI run 49498097557 xanh gồm windows-core và linux-gate; fail_open 593/0 mới; Windows/COFF đầy đủ CHƯA KIỂM):** IR Guard G16 (V4-15, không panic), G14 (V4-12, cấm `section`), G8′ (V4-13a, GEP qua lưới chữ) đã làm; V4-13b có test khoá (G12 đã đóng); xem `docs/HISTORY.md` (L17-D3), `docs/FIELD_BUGS.md` FB-V4-12/13/15, `docs/V4_TRIAGE.md` hàng "L17-D3 D0". **G15 (V4-14) DỪNG theo §28.4/§28.6(1):** D0 đo `noreturn` ở điểm gọi `gritrt_abort` (5 518 lần) — Opus chọn (a) danh sách cho phép đóng (ADR §28.9, `875274b`); chưa làm. Windows/COFF CHƯA KIỂM.

**L17-D2 (2026-12-15, Sonnet 5.5; CHỜ DUYỆT, cổng clone sạch Linux XANH trên 50b5d33):** verifier GLIR GL1–GL5, GL7, GL8 đã làm (V4-07/40/41/42a,b/43; xem `docs/HISTORY.md`, `docs/FIELD_BUGS.md` FB-V4-07/40/41/42/43). **GL6 (V4-42c) BỎ theo ADR §28.8** (không phải lỗi; GLIR tách họ bằng cú pháp; va chạm LLVM thuộc GL9); hai test GL1/GL4 đổi đã được Opus duyệt hợp lệ. Cổng sạch Linux trên `50b5d33`: XANH (1413/0/294, fail_open 593/0 mới); Windows/COFF CHƯA KIỂM.

## 8. Quyết định đã ỦY QUYỀN cho kiến trúc sư (2026-11-18/20; Giang đảo được bằng một tin nhắn)
- #9 (361/591/554) chấp nhận có điều kiện; #10 (30 đột biến M7 chỉ có lập luận) chấp nhận có điều kiện, **`--checks=proven` giữ THỬ NGHIỆM** (bị từ chối cùng `release*`, không làm mặc định).
- Đọc chéo khác họ: "đạt có điều kiện" CHỈ cho intrinsic/runtime/Guard; không nâng thành "TCB đã kiểm toán". H7/H8 không có TSan/loom: chấp nhận rủi ro cho Seed; nói thẳng trong `SAFETY_CLAIMS`.
- ADR-C09 `HashMap` duyệt (a). M13: nhãn Seed trước; inlay hint chỉ khi Giang thử VS Code thật. `main` hợp nhất qua fast-forward sau CI xanh (đã làm GÓI 5).
- Giai đoạn 2 = bốn dòng A (bảo đảm) B (độc lập backend) C (dùng được cho AI) D (hiệu năng); mọi cú pháp mới gom MỘT đợt "edition"; an toàn trước hiệu năng; hai đường hạ ở L1; chưa đổi mặc định dev.
- ADR-C12 = phương án (b) (tài liệu, không sửa prelude); ADR-C13 (declassify) hoãn; N9 (nhãn đối số) hoãn tới ≥ 3 lỗi đảo đối số xác nhận trong ≥ 2 phiên capstone.
- Q75 stdout không đệm (giữ); Q79 `f32` cắt khỏi Phase 1; Q80 cấm `%` số thực; Q81 không mở `instcombine`; Q82 O2 duyệt có điều kiện; Q85 `?` hoãn.

## 9. Môi trường và lệnh (chi tiết: `docs/ENVIRONMENT.md`)
```sh
bash tools/preflight.sh <thư_mục>                     # trước MỖI lô nặng
bash tools/gate_clean.sh <commit> <thư_mục_ngoài_kho> # cổng đầy đủ, trong CLONE sạch (≈ 40 phút–2 giờ)
cargo build --release --manifest-path runtime/gt-rt/Cargo.toml   # trước test LLVM
cargo test -p <crate> --test <tệp> -- --test-threads=2
python3 tools/check_expectations.py                   # corpus khớp bảng mã lỗi
```
- Windows: Git Bash `C:\Program Files\Git\bin\bash.exe`; LLVM 20.1.8 (`GRIT_LLVM_DIR`); Linux: `llvm-20-dev`/`libLLVM-20.so`, `cc` (`tools/setup_cloud.sh`). Toolchain ghim `rustc 1.98.1` (`rust-toolchain.toml`).
- Chèn lỗi để thử cổng: `GRITC_FAULT=panic:<pass>|skip:<pass>|types:select-impl|ir:*|post:*|mir:pat-*`.
- Đột biến: `tools/mut.py` (≥ một nửa tự động cho M6/M7/M8/Guard; ghi nguồn `tự động`/`tay`).
- Sau khi clone: `bash tools/install_hooks.sh` (hook pre-commit kiểm `DELETIONS`).
- Điều kiện định nghĩa nhãn Seed (A1–A6) còn trong git: `git show e8a8ae5:docs/archive/SEED_PLAN.md`.

## 10. Bản đồ tài liệu (sau GÓI 12)
| Cần gì | Đọc |
|---|---|
| Luật, kế hoạch gốc | `AGENTS.md`, `GRIT_PLAN.md`, `.claude/skills/grit-contract.md`, `Giang quyết.md` |
| Trạng thái / lịch sử / kế hoạch | `docs/STATUS.md` (tệp này), `docs/HISTORY.md`, `docs/ROADMAP.md`, `docs/NEXT_PRODUCT_BATCH.md` (việc MÃ đang chờ), `docs/PHASE2_PLAN.md`, `docs/PHASE2_ADR_DRAFTS.md` |
| Quyết định | `docs/DECISIONS.md` (ADR), `docs/OPEN_QUESTIONS.md`, `docs/GIANG_DECISIONS_2026-11-18.md` (ủy quyền), `docs/GIANG_DOC6_READING.md` (hướng dẫn đọc #6) |
| Kịch bản phiên còn chờ | `docs/E_PROMPT_OPUS.md` (R11c), `docs/E_PROMPT_ATTACK.md` + `tools/make_attack_kit.sh`, `docs/CAPSTONE_PROMPTS.md`, `docs/CLOUD_GATE_PROMPT.md` |
| Lỗi và giới hạn | `docs/FIELD_BUGS.md`, `docs/USER_BUGS.md`, `docs/KNOWN_LIMITATIONS.md`, `docs/SEED_LIMITATIONS.md`, `docs/SAFETY_CLAIMS.md` |
| TCB | `docs/TCB_INTRINSICS.md`, `docs/TCB_REVIEW_GUIDE.md`, `docs/TCB_CODE_AUDIT*.md` |
| Đặc tả, mã lỗi | `docs/spec/`, `docs/errors/` |
| Viết Grit | `docs/START_CODING.md`, `docs/AI_GUIDE.md`, `docs/AI_PITFALLS.md`, `docs/LANGUAGE_REFERENCE.md`, `docs/STD_REFERENCE.md` (SINH), `docs/GRIT_BOOK.md` |
| Số liệu đo (công cụ ghi) | `docs/*.jsonl`, `docs/fail_open_*`, `docs/platform_tests_windows.list` |
