# CHANGELOG

Định dạng: mới nhất ở trên. Số phiên bản ở `gritc --version` / `Cargo.toml` (gt-driver, rig). Nền đã kiểm: Linux x86_64 (dòng Seed) và Windows x86_64 (cổng 2026-11-18, xem `docs/HISTORY.md`).

## Chưa phát hành — L17 (Gemini V4, nhánh `claude/cool-cray-hqha6n`)
- **Sửa (cảnh báo vàng M9, V4-19d):** giá trị `Secret` đã `declassify` ghi vào `■` tĩnh (`Mutex::with`, `Atomic::store`) rồi đọc lại và đưa tới hàm `io` NAY có cả `S202` (trước chỉ `S201`). Chỉ thêm cảnh báo vàng; không đổi cổng/chương trình đỏ-xanh. Giới hạn: không theo qua ranh giới hàm.
- **Sửa (hiệu năng build/check, V4-38f; hành vi mới người dùng thấy):** (1) `■ T: [f64; N] ≔ [lit, …]` với N > 1 024 và mọi phần tử là literal f64 hữu hạn (kể cả số âm, `-0.0`, subnormal) NAY biên dịch thành dữ liệu khởi tạo sẵn của global (ảnh bit `i64`; Guard G12 không đổi chữ): 65 536 phần tử = 2,5 / 2,4 / 3,1 s ở dev/release/release-o2 (trước: > 60 s ở release-o2). Literal tràn `1e999f64`, phần tử không hằng, tuple/struct chứa f64 giữ đường cũ. (2) `gritc check`/`build` không còn bậc 2 theo số phần tử của literal liệt kê TUPLE/STRUCT: `■ [(u32,u32); 16 384]` `check` 32,4 s → 1,4 s; MIR, IR LLVM và chẩn đoán toàn kho trùng byte. Giới hạn còn lại (back-end): tuple/struct `■` liệt kê đạt 20 s tới N = 32 768 ở dev/release, chỉ tới N = 4 096 được bảo đảm ở release-o2 (xem `docs/KNOWN_LIMITATIONS.md`). Chưa kiểm: Windows.
- **Nâng năng lực (V4-38d; hành vi mới người dùng thấy):** `gritc build` NAY NHẬN (không còn exit 3) aggregate > 1 024 ô KHÔNG chứa `Secret` ở: tham số theo giá trị, trả về theo giá trị, `□` lớn (kể cả qua con trỏ hàm, trait, generic) và phần tử lặp `[v; n]` có `v` lớn. Hạ bằng quy ước gián tiếp (tham số `ptr` trần, trả về qua `ptr` đầu + `void`; ô tạm + `llvm.memmove`; KHÔNG `sret`/`byval`/`noalias`), thêm Guard G13 (trước tối ưu, hàm không phải `llvm.*` không mang thuộc tính tham số/trả về). VẪN exit 3 (thông điệp tường minh): `spawn`/`Mutex::with` với đối số/trả về lớn, `□` lớn làm đối số intrinsic, kiểu chứa `Secret`. IR LLVM của 596 tệp (180 chương trình × 3 hồ sơ + 14 dự án) trùng byte với bản trước. Literal liệt kê KHÔNG-nguyên lớn (`■ [f64; N]`, tuple/struct) vẫn chậm > 20 s ở N ≥ 32 768 — chờ ADR §27.
- **Nâng năng lực (V4-38c; hành vi mới người dùng thấy):** `gritc build` NAY NHẬN aggregate > 1 024 ô khi chuyển chỗ→chỗ (gán/move/copy, hoán vị `p ← (p.1, p.0)`, toán hạng lớn của literal tuple/mảng/struct/`Some(..)`) và `■` static > 1 024 ô không chứa `Secret` (vd bảng tra cứu `■ T: [u8; 65536]`): hạ bằng `llvm.memmove` (Guard G11) và khởi tạo ghi thẳng vào global, không qua giá trị SSA. Đo (Linux x86-64): mọi mẫu ở 65 536 và 1 048 576 ô ≤ 0,5 s, ≤ 75 MiB. IR của mọi chương trình đã được nhận TRÙNG byte (554/554). VẪN exit 3 "theo giá trị" (V4-38d): tham số/trả về theo giá trị, `□` lớn, `[v; n]` có `v` lớn, static chứa `Secret`. Giới hạn mới đã biết (V4-38e): `■` literal LIỆT KÊ rất lớn biên dịch chậm (65 536 phần tử = 22,4/23,7/58,7 s, 1 730 MiB ở release-o2). Chưa kiểm: Windows.
- **Sửa (hiệu năng compiler, V4-38e bước 1; hành vi mới người dùng thấy):** `gritc check`/`build` không còn bậc 2 theo số toán hạng của literal mảng/tuple/struct hay lời gọi: `[e0, …, e65535]` 18,8 s → 0,6 s ở `check` (bản debug). MIR và IR LLVM của mọi chương trình trong kho trùng byte; không đổi ngữ nghĩa hay thứ tự đánh giá. Ở release-o2, `■` literal liệt kê 65 536 phần tử vẫn 38,2 s / 1 747 MiB (-O2 trên hàm khởi tạo; V4-38e bước 3 mở, `docs/KNOWN_LIMITATIONS.md`); dev 4,2 s, release 5,3 s.
- **Sửa (hiệu năng build, V4-38e bước 3; hành vi mới người dùng thấy):** `■` bảng tra cứu liệt kê toàn hằng nguyên/`bool`/`char` có > 1 024 phần tử (`■ T: [u8; 65536] ≔ [3u8, 10u8, …]`) NAY được biên dịch thành dữ liệu khởi tạo sẵn của global (không còn hàm khởi tạo 65 536 lệnh): `gritc build`/`run` ở 65 536 phần tử = 1,9 s (dev), 2,0 s (release), 2,1 s (release-o2), RSS 145 MiB (trước: tới 43 s và 1 698 MiB ở release-o2; ngưỡng 20 s/2 GiB không nới). Kết quả chạy không đổi (vi sai với mô hình độc lập trên 10 kiểu). Phần tử không phải hằng nguyên (f64, tuple, struct, lời gọi…) vẫn đi đường cũ. IR Guard thêm luật G12: bộ khởi tạo global khác 0 chỉ được là dữ liệu số nguyên thuần (không con trỏ/hàm/`undef`); đổi TCB, chờ Giang duyệt. Chi tiết: `docs/KNOWN_LIMITATIONS.md`, `docs/TCB_INTRINSICS.md` mục G.
- **Sửa soundness (hỏng bộ nhớ im lặng, V4-38b / FB-V4-38b; hành vi mới người dùng thấy):** stack clash — trên Linux x86-64 một hàm có khung > 4 KiB (vd `[0u8; 65536]` trong nhánh không đi, gọi từ độ sâu đệ quy gần đáy luồng 256 MiB) có thể nhảy QUA trang canh vào ánh xạ kề và ghi/đọc im lặng bộ nhớ khác (đã tái hiện: exit 0 với byte của đối tượng khác bị đổi). Nay MỌI hàm do `gritc` sinh có stack probe (`"probe-stack"="inline-asm"`), Guard luật G10 đòi lại trước/sau tối ưu: tràn stack vẫn là "chương trình bị hệ điều hành dừng" (`gritc run` exit 2) nhưng luôn sập ở trang canh. Mã sinh ra đổi (thêm vòng/chuỗi probe trong prologue hàm có khung > 4 KiB); IR của mọi chương trình trong kho trùng byte ngoài nhóm thuộc tính. Windows/COFF dùng `__chkstk` (CHƯA KIỂM). Chi tiết: `docs/FIELD_BUGS.md` FB-V4-38b, `docs/TCB_INTRINSICS.md` G10.
- **Sửa (DoS compiler, V4-38; hành vi mới người dùng thấy):** `gritc build` TỪ CHỐI (exit 3, không IR/exe, KHÔNG mã lỗi mới, `check` vẫn xanh) (1) chuyển một aggregate > 1 024 ô THEO GIÁ TRỊ (gán/move/copy, `■` static khởi tạo — mọi static > 1 024 ô, trường/biến thể, tham số/trả về, phần tử `[v; n]`) — dùng `&` hoặc `Vec`; (2) đối tượng kiểu cố định > 2^31−1 byte hoặc ô ("kiểu quá lớn"); thông dịch `[v; n]` > 2^21 nút ⇒ exit 71. Trước: LLVM OOM/SIGSEGV/hàng chục giây. Đối tượng tại chỗ lớn tới 2^31−1 byte vẫn dựng được; IR của mọi chương trình được nhận KHÔNG đổi (oracle SHA-256). V4-38b (stack probe, nghi stack clash) và V4-38c (memcpy để nâng trần) mở.
- **Sửa (công cụ, FB-V4-21):** `gritc fmt` giữ ngoặc quanh mẫu hoặc ở vế trái `≔` (edition 2) và TỪ CHỐI ghi (thoát 1) nếu `check(fmt(x))` có tập mã chẩn đoán khác `check(x)`. Hành vi mới người dùng thấy: một tệp mà định dạng làm đổi nghĩa không còn bị ghi đè.
- **Sửa (DoS compiler, V4-39c):** vét cạn `⌥` có trần độ sâu đệ quy 1000 ⇒ E0305 "vượt giới hạn khai triển" thay vì `check` abort stack overflow (kiểu cây lồng sâu + `Some(_)`). Chỉ đổi xanh → E0305; không chương trình nào trong kho đổi.
- **Sửa (DoS compiler):** đồ thị instance gt-term cắt ở độ sâu 64 (V4-08, E0703 thay vì hết bộ nhớ); `⌥` or-pattern đếm hàng khai triển trước khi cấp phát (V4-09, E0305); kiểu "cây" 2^n lá không còn mũ ở `needs_drop`/`layout_of`/`lower_ty` (V4-39).
- **Sửa (std, FB-V4-24 + V4-30):** `HashMap::place` (công khai) idempotent và an toàn khi `cap == 0`; `f64_put_exp` đúng với `i64::MIN`; `ci_rest_eq` với `p > len` trả `false`. Chữ ký std không đổi.
- **Sửa (DoS):** `bn_mul_pow2/pow10` với n ≥ 1280 trả 0 (V4-25); LSP giới hạn 64 dòng tiêu đề (V4-32).
- **Sửa (kết quả sai im lặng trong `std`, FB-V4-11):** `parse_f64`/`str::parse_f64` đúng toán với mantissa dài + số mũ ≥ 6 chữ số (bão hoà `e > n + 1000`); lệch có chủ ý so với `str::parse` của Rust chỉ ở vùng Rust cắt số mũ ở 65 536. Chữ ký std không đổi (FREEZE); `rig.lock` của gói dùng std đổi băm (chốt một lần ở V4-37).

## 1.0.0-rc7 — GÓI 11: FB-C35 (đệ quy qua thân hợp đồng ⊳/⊲ được chấp nhận; gt-term gộp cạnh hợp đồng), ghim rustc 1.98.1, công cụ (2026-11-20)

## 1.0.0-rc6 — GÓI 8: FB-C34, ICE 33 hợp đồng, E1001 oan, công cụ audit/kit (2026-11-19)
- **Sửa soundness (FB-C34):** `gt-term`: callee không có thân, có tham số kiểu hàm, nhận đối số có thể mang hàm (vd `spawn(id(f), n)`) ⇒ cạnh gián tiếp tới mọi hàm bị thoát ⇒ E0703. Test đỏ trước, bộ sinh `spawn_family`.
- `gt-oblig`: ≥ 33 hợp đồng mỗi lời gọi ⇒ ICE E9901 (không panic); giới hạn độ sâu `has_raw_ptr` 32 → 256 (tuple lồng không còn E1001 oan).
- Công cụ/tài liệu: `make_attack_kit.sh`, `import_attack.py`, `adversarial_check.py`, `fixture_secret_check.py`, `reports_index.py`, `call_edge_probe.py`, `docs/CALL_EDGE_AUDIT.md`, ADR-C12/C13.

## 1.0.0-rc5 — GÓI 7: FB-C32 (vòng không dừng được chấp nhận khi hết 24 biến bóng), kho công khai, fuzz CI (2026-11-19)
- **Sửa soundness (FB-C32):** `gt-oblig` `judge_variant_edge`: vòng thiếu biến bóng riêng không còn được chứng minh bằng biến bóng cũ ⇒ E0702. Test đỏ trước (`ghost_limit_soundness`), oracle hàm rộng (`ghost_wide_oracle`), mẫu corpus `E0702_ghost_limit_stale_ghost`.
- Công cụ/tài liệu: `tools/secret_scan_history.py`, SECURITY.md, issue template, workflow `fuzz.yml` (chỉ dispatch), `tools/fuzz_ingest.py`, `docs/AI_PITFALLS.md`, `tools/limits_probe.py` + LIMITS_AUDIT cập nhật.

## 1.0.0-rc4 — GÓI 5/6: kiểm chứng CI, độ phủ nhánh, giới hạn kích cỡ (nhánh `integration`, 2026-11-19)
Nhãn vẫn là **RC**, không phải `1.0.0-seed` (A2 chưa đạt; `docs/STATUS.md`).
- **Thay đổi mã sản phẩm duy nhất:** `gt-term` — thông báo E0702 của vòng lặp nêu nguyên nhân và gợi ý tách hàm khi hàm vượt giới hạn 24 biến/vòng lặp của bộ chứng minh (test ĐỎ trước `crates/gt-term/tests/limit_hint.rs`). KHÔNG đổi phán quyết nào.
- **Golden:** `tests/golden_ll/{checked_add,slice_sum,static_atomic}.ll` chỉ đổi BĂM CHỨNG THỰC (6 dòng) do chuỗi phiên bản nằm trong băm.
- Công cụ/tài liệu: `tools/{main_check.sh,coverage_branches.py,scale_probe.py,platform_tests.py,...}`, `apps/{csv2json,todo,difflite}`, `docs/{LIMITS_AUDIT,APPS_LOG,SEED_FINISH_LINE,PLATFORM_TESTS,DECISION_COVERAGE}.md`.

## 1.0.0-rc3 — hợp nhất hai dòng, Arena chia sẻ, kiểm chứng Windows (nhánh `integration`, 2026-11-18)
Nhãn vẫn là **RC**, không phải `1.0.0-seed` (A2 an toàn chưa đạt: `docs/STATUS.md` mục "Seed 1.0"). **Sửa nhãn:** các tài liệu cũ ghi `gritc --version` là `1.0.0-rc2`, nhưng `crates/gt-driver/Cargo.toml` thực tế ở `1.0.0-rc1` (bản đổi rc2 không vào mã); rc3 là lần đầu số phiên bản KHỚP với mã. Thẻ cục bộ `seed-1.0-rc2` đã đổi tên `seed-1.0-rc2-old` (chưa từng đẩy).
- **Thay đổi hành vi:** `spawn` thất bại ⇒ abort `spawn_failed` (mã 70) thay vì `abort: unknown` (hợp đồng H8); runtime `gt-rt` có feature `test-fault` CHỈ cho kiểm thử.
- **Công cụ/cổng:** điểm lưu của `tools/gate.sh` gắn BĂM CÂY (nội dung tệp mới), in `GATE_TREE`/`GATE_STAGE_TREE`; công cụ nặng (`run_guarded`, `mut_batch`, `mut.py run`, cổng đầy đủ) tự từ chối khi preflight FAIL; `tools/unsafe_inventory.py` + `docs/unsafe_baseline.json` trong cổng; `tools/stress_spawn.sh` (thủ công).
- **Golden:** `tests/golden_ll/{checked_add,slice_sum,static_atomic}.ll` chỉ đổi BĂM CHỨNG THỰC (6 dòng) do chuỗi phiên bản nằm trong băm.
- Chi tiết các giai đoạn: `docs/HISTORY.md` (P1.e–P4, GÓI 3).

## 1.0.0-rc2 — Seed 1.0 (nhánh `claude/gallant-darwin-m251cq`, 2026-10-23)
Nhãn là **RC**, không phải `1.0.0-seed`: danh sách điều kiện còn thiếu ở `docs/STATUS.md` (mục "Seed 1.0") và `docs/HISTORY.md` (S8).

### Thêm
- **Ngôn ngữ / thư viện:** đủ để viết bốn capstone (`wc`, `json`, `kvstore`, `sortlines`…) mà KHÔNG cần `?`/phân rã tuple/closure (vẫn chưa có): `Vec`/`Text`/`HashMap` mở rộng, `[T]::sort`, băm, `core::exit`, đọc `Cap<In>::read_all`, ghi `Cap<Fs>::write`, `&str ==` bằng byte (`gritrt_bytes_eq`), `[u8]::equals`, `find_byte_or_end`… (xem `docs/STD_REFERENCE.md`, sinh tự động).
- **Công cụ:** `gritc doctor`, `gritc lsp` (chẩn đoán UTF-16 + định dạng; `editors/vscode` khung), `rig new` tự thêm phụ thuộc std, `tools/setup_cloud.sh`, `tools/install.sh/.ps1`, CI Linux/Windows (`.github/workflows/ci.yml`; Windows chỉ viết, CHƯA chạy).
- **Tài liệu máy kiểm:** QUICKSTART, QUICKSTART_CLOUD, GRIT_BOOK, LANGUAGE_REFERENCE, AI_GUIDE (≤ 12 000 token proxy), STD_REFERENCE (sinh), SAFETY_CLAIMS; mọi khối ```` ```grit ```` được `tools/doc_test.py` biên dịch/chạy trong cổng.
- **Cổng:** giai đoạn `failopen` (quét mẫu im lặng-chấp-nhận, baseline), `tools/fuzz_loop.sh` + fuzz chuỗi kiểm đầy đủ (`crates/gt-driver/fuzz`), `docs/FUZZ_LOG.jsonl` tích luỹ.
- **Bằng chứng:** `docs/M7_DANGER_MUTANTS.md` (đột biến nhóm nguy hiểm của bộ giải M7), `docs/FAIL_OPEN_AUDIT.md` §8–9 (471 vị trí đã đọc; 5 nhóm TCB đọc đối kháng), `docs/archive/adversarial/`.

### Sửa (lỗ hổng thật, mỗi cái có test ĐỎ trước ở commit riêng; chi tiết `docs/FIELD_BUGS.md`)
- FB-C1…C9 (kiểm toán ngoài 2026-10-20/21), FB-C10 (`Copy` generic dưới `K: Copy`), FB-C12 (thông dịch ghi qua lát), FB-C13 (`==` trên `&str`/tuple), FB-C14 (`as` số thực suy diễn).
- **S7 (đọc mã đối kháng + quét fail-open):** FB-C15 (đệ quy qua `[f; N]`), FB-C16/C17 (`Copy` cho `W<T>` thiếu `T: Copy`; `Copy` cho Arena/Mutex/Atomic/Cell; `Cell::get` đòi `T: Copy`), FB-C18 (`main` có tham số miễn E0310; `Cap` bọc trong struct), FB-C19 (`==` trên biến suy diễn), **FB-C20 (kiểm biên lát dùng độ dài cũ ⇒ đọc/ghi ngoài mảng)**, **FB-C21 (thứ tự khởi tạo `■` qua hàm ⇒ gọi con trỏ NULL)**, FB-C22 (ordering Atomic bị `&!`), FB-C23 (`alloca` trong vòng lặp), FB-C24 (`imut` ADT lạ), FB-C25 (`⊳` trait qua generic), FB-C26 (nguyên tử `unrep`), FB-C27 (Guard: địa chỉ khai báo ngoài).

### Đổi (ghi rõ vì thu hẹp bề mặt, fail-closed)
- Thêm E0901 cho `⊳`/`⊲` của thành viên trait gọi qua tham số kiểu (ADR-C05); `⊳` trên hàm dùng làm giá trị ⇒ E0901 (ADR-C02); `Vec`/`Text` chia sẻ `&Arena` (ADR-C03); `==` chỉ cho số nguyên/bool/char/`&str` (FB-C13); `Cell::get` đòi `T: Copy` (FB-C17).
- Phiên bản gritc `1.0.0-rc1` → `1.0.0-rc2` (băm attestation đổi ⇒ golden IR bless lại).

### Không đổi / chưa có
- Windows chưa kiểm; Rig chưa có kho gói; chưa có closure/`?`/phân rã tuple/hover LSP (xem `docs/SEED_LIMITATIONS.md`).

## 1.0.0-rc1 — mốc S5 (2026-10-22, tag cục bộ `seed-1.0-rc1`; đẩy tag lên origin bị proxy chặn HTTP 403)
- Cổng xanh 53286a7, build tái lập (hai lần cùng SHA-256), capstone 8/8, `rig` + `setup_cloud.sh` + `gritc doctor`.

## trước đó
- Lịch sử chi tiết: `docs/HISTORY.md`, `git log`.
