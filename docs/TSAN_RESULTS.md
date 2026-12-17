# TSAN_RESULTS — ThreadSanitizer trên IR của Grit (GÓI 4 S3, 2026-11-19)

**Quy tắc từ V4-20 (2026-12-17)** — Cả hai pipeline đếm WARNING, ERROR và FATAL của ThreadSanitizer. Chỉ loại thread leak khi tính `races`. Chấp nhận exit 0 hoặc 66 kèm báo cáo. Một lần thoát bất thường làm hỏng cả đối chứng. Mẫu giữ log khi có báo cáo hoặc thoát bất thường. Các số liệu lịch sử dưới đây có trước thay đổi này.

**ĐÂY LÀ BUILD PHÂN TÍCH, KHÔNG PHẢI binary đã qua Guard cuối.** Quy trình (`tools/tsan_check.sh`, job CI `tsan`, chỉ Linux): `gritc build --profile=dev` sinh IR (đã qua Guard-pre) qua `GRITC_DUMP_IR` ⇒ `tools/tsan_inject.py` chèn thuộc tính `sanitize_thread` vào MỌI hàm định nghĩa ⇒ `clang-20 -fsanitize=thread` (Ubuntu 24.04, 20.1.2) ⇒ liên kết với `gt-rt` dựng bằng Rust nightly `-Zsanitizer=thread -Zbuild-std=std,panic_abort`. Thời gian job ≈ 2–3 phút (tsan only: 8 phút khi dựng lạnh).

## (a) Đối chứng — chạy TRƯỚC (đường kiểm có nghĩa)
| đối chứng | kết quả (CI, 2026-11-18, run `44241971280`) |
|---|---|
| `tests/tsan/race_pthread.ll`: hai luồng pthread cùng ghi một ô toàn cục không đồng bộ (đua dữ liệu đã biết, mức IR vì Grit không cho viết đua) | **CAUGHT** — 3/3 lần chạy báo `data race` (cả ở các run trước: 3/3) |
| `tests/tsan/race_gritrt_spawn.ll`: hai worker do `gritrt_spawn` của gt-rt tạo cùng ghi một ô | **CAUGHT** — 2/3 lần chạy báo (ở run khác 2/3 và 3/3): xác suất bắt mỗi lần chạy ≈ 70–100 %, KHÔNG phải 100 % |
| `tests/tsan/norace_atomic_pthread.ll`: cùng cấu trúc nhưng ghi NGUYÊN TỬ | **không báo (đúng)** 3/3 |
⇒ đường kiểm HOẠT ĐỘNG: TSan thấy đua dữ liệu của luồng do `gritrt_spawn` tạo và không báo sai với ghi nguyên tử.

## (b) Mẫu Grit thật (mỗi mẫu 50 lần chạy, tổng 400 lần)
| mẫu | tham chiếu `__tsan_` sau khi clang chèn (xác nhận có theo dõi) | thoát khác 0 | báo `data race` |
|---|---:|---:|---:|
| `tests/samples/threads.gt` (4 luồng, Atomic + Mutex tĩnh) | 49 | 0 | 0 |
| `tests/samples/two_locks.gt` (2 luồng, khoá lồng) | 52 | 0 | 0 |
| `tests/pass/E0501_ok_spawn_cell_by_value.gt` | 26 | 0 | 0 |
| `tests/pass/E0501_ok_spawn_enum_array.gt` | 47 | 0 | 0 |
| `tests/pass/E0501_ok_spawn_int.gt` | 26 | 0 | 0 |
| `tests/pass/E0501_ok_spawn_struct.gt` | 26 | 0 | 0 |
| `tests/pass/E0501_ok_static_atomic.gt` | 35 | 0 | 0 |
| `tests/pass/E0501_ok_static_mutex.gt` | 39 | 0 | 0 |
(`E0502_ok_spawn_worker.gt` không có `main` ⇒ không chạy được.)

## Phân loại báo cáo
Tổng báo cáo `data race` ở mẫu thật: **0** ⇒ không có gì để phân loại (đua thật / giả do khoá tự cài / giới hạn công cụ). Khoá tự cài: trên Linux `gt-rt` dùng khoá quay + nhường bằng atomic nên TSan hiểu quan hệ happens-before; **không cần** biệt lệ (suppression) và KHÔNG dùng suppression nào. SRWLOCK trên Windows không kiểm được bằng cách này.

## Kết luận (nói đúng mức)
**TSan: không phát hiện đua dữ liệu trong 8 mẫu × 50 lần chạy (400 lần) ở build phân tích này.** Đây KHÔNG phải "không có đua dữ liệu". Giới hạn: chỉ các lịch thực sự xảy ra; dev profile (có kiểm Arena); 8 chương trình nhỏ, 1–4 luồng; không thử bộ nhớ yếu (x86 TSO); chỉ Linux; Windows (SRWLOCK) chưa kiểm. Đối chứng cho thấy xác suất bắt một đua cố ý ≈ 70–100 % mỗi lần chạy.

## GÓI 5 S1 — độ nhạy đo bằng TỈ LỆ PHÁT HIỆN (CI run 44283688809, Linux, clang 20.1.2, mỗi đối chứng 30 lần chạy)
| đối chứng | loại | phát hiện |
|---|---|---|
| `race_pthread` (ghi toàn cục, 2 pthread) | dương | 30/30 |
| `race_gritrt_spawn` (2 worker do `gritrt_spawn`) | dương | 13/30 (≈ 0,43) — YẾU NHẤT |
| `race_narrow_ir` (cửa sổ HẸP: chỉ ghi ở vòng cuối của 200 000 vòng, qua `gritrt_spawn`) | dương | 17/30 |
| `grit_two_locks_nolock` (`two_locks.gt` → IR của gritc → `tsan_inject --drop-locks` → TSan) | dương, QUA PIPELINE GRIT | 16/30 |
| `grit_narrow_droplock_nolock` (`tests/tsan/narrow_droplock.gt`, một va chạm ở vòng cuối, bỏ khoá) | dương hẹp, QUA PIPELINE GRIT | 15/30 |
| `norace_atomic_pthread`, `grit_two_locks_lock`, `grit_narrow_droplock_lock` | ÂM (cùng chương trình, KHÔNG bỏ khoá) | 0/30 mỗi cái (đúng) |

* **Cơ chế bỏ khoá (S1.a) nằm ở công cụ kiểm thử**, không ở `gritc`/`gt-rt`: `tools/tsan_inject.py --drop-locks` xoá lệnh gọi `gritrt_mutex_lock/unlock` khỏi IR do gritc sinh (tương đương `Mutex::with` bỏ khoá). Làm vậy KHÔNG đổi mã sản phẩm (giữ rc3); `tools/test_tsan_inject.py` kiểm công cụ và kiểm `gt-rt`, `gt-driver`, `gt-codegen-llvm` không chứa cơ chế bỏ khoá. ĐIỂM KHÁC với đề (feature trong gt-rt): hỏi kiến trúc sư ở báo cáo cuối.
* **Kết luận độ nhạy:** TSan CÓ bắt race do Mutex bỏ khoá qua đúng đường dựng Grit (16/30 và 15/30 lần chạy; không phải 100 %), kể cả khi chỉ có MỘT va chạm hẹp. Tỉ lệ phát hiện yếu nhất ≈ 13/30.
* **Công thức:** nếu tỉ lệ phát hiện mỗi lần chạy là p thì xác suất bỏ sót qua n lần là (1−p)^n, CHỈ với race CÙNG DẠNG (hai luồng ghi/đọc một ô không đồng bộ). Với p = 13/30 và n = 50 lần/mẫu: (17/30)^50 ≈ 4,6·10⁻¹³; n = 400: ≈ 10⁻⁹⁹. Đây là xác suất "bỏ sót nếu mẫu có race dạng đó", KHÔNG phải xác suất mẫu không có race, và KHÔNG áp cho race tinh vi hơn (bộ nhớ yếu/thứ tự atomic, ATOMIC-01; phụ thuộc lịch luồng hiếm).
* **"400 lần không phát hiện"** (8 mẫu × 50, 0 báo cáo, CI cùng run) nay đi kèm: tỉ lệ phát hiện yếu nhất 13/30 trên race dạng đơn giản; vẫn chỉ nghĩa "không phát hiện trong các mẫu đã chạy".
* Còn giới hạn: chỉ Linux; build phân tích (không phải binary qua Guard cuối); gt-rt dựng TSan riêng; không kiểm bộ nhớ yếu; Windows (SRWLOCK) CHƯA KIỂM.

## Chạy lại 2026-12-01 (Opus B, Linux cục bộ, KHÔNG phải CI) — clang 20.1.2 (apt `clang-20 libclang-rt-20-dev`), `gt-rt` dựng TSan bằng `nightly 1.102.0 (2be539647 2026-11-29)` `-Zsanitizer=thread -Zbuild-std`, `gritc` debug dựng từ cây làm việc 2026-12-01 01:09 (đầu `ffaba4e` + thay đổi chưa commit của agent khác ở gt-oblig — KHÔNG phải một commit sạch), `bash tools/tsan_check.sh 50`
- Đối chứng dương (30 lần mỗi cái): `race_pthread` 30/30, `race_gritrt_spawn` 16/30, `race_narrow_ir` 30/30, `grit_two_locks_nolock` 19/30, `grit_narrow_droplock_nolock` 29/30. Đối chứng âm: `norace_atomic_pthread`, `grit_two_locks_lock`, `grit_narrow_droplock_lock` 0/30.
- Mẫu (50 lần mỗi mẫu): `threads`, `two_locks`, `E0501_ok_spawn_cell_by_value`, `E0501_ok_spawn_enum_array`, `E0501_ok_spawn_int`, `E0501_ok_spawn_struct`, `E0501_ok_static_atomic`, `E0501_ok_static_mutex` — `bad_exit=0`, `data_race_reports=0`; `TSAN_RESULT reports_total=0`.
- Lần đầu với clang-18: `two_locks`/`narrow_droplock` LINK_FAIL vì IR của gritc có `getelementptr inbounds nuw` (cú pháp LLVM ≥ 19) ⇒ BẮT BUỘC clang ≥ 19 (như CI dùng clang-20).
- Nghĩa: "không phát hiện trong các mẫu đã chạy", không phải "không có đua". Windows CHƯA KIỂM.

## Chạy lại 2026-12-02 (Sonnet 5.5, Linux cục bộ, KHÔNG phải CI) — CLONE SẠCH tại `1710c44` (không có thay đổi chưa commit), `gritc` debug dựng trong clone, `gt-rt` dựng TSan bằng `cargo +nightly build -Zbuild-std=std,panic_abort --target x86_64-unknown-linux-gnu --release` với `RUSTFLAGS=-Zsanitizer=thread`, clang 20.1.2, `bash tools/tsan_check.sh 50` (V3-29: thoát 1 khi có báo cáo) — exit 0, ~48 giây (máy chung với agent khác)
- Đối chứng dương (30 lần mỗi cái): `race_pthread` 30/30, `race_gritrt_spawn` 28/30, `race_narrow_ir` 30/30, `grit_two_locks_nolock` **4/30** (thấp hơn lần 12-01: 19/30; máy tải, vẫn ≥ 1 nên đạt ngưỡng của script), `grit_narrow_droplock_nolock` 30/30. Âm: `norace_atomic_pthread`, `grit_two_locks_lock`, `grit_narrow_droplock_lock` 0/30.
- Mẫu (50 lần mỗi mẫu, 8 mẫu = 400 lần): `bad_exit=0`, `data_race_reports=0` mỗi mẫu; `TSAN_RESULT reports_total=0 bad_exit_total=0`.
- Lần chạy đầu trong clone báo `KHÔNG KIỂM ĐƯỢC` (exit 4): thiếu `gt-rt` release thường (`runtime/gt-rt/target/release/libgt_rt.a`) cho bước dựng `gritc build` ⇒ dựng thêm bằng `cargo build --release --manifest-path runtime/gt-rt/Cargo.toml`, rồi chạy lại (kết quả trên). Fail-closed hoạt động đúng.
- Nghĩa: "không phát hiện trong các mẫu đã chạy", không phải "không có đua". Windows CHƯA KIỂM. Đối chứng `grit_two_locks_nolock` 4/30 cho thấy độ nhạy dao động theo tải máy.

## Đường GLIR→LLVM (`tools/tsan_glir.sh`, ADR-P2-13 S13, 2026-12-04; Linux cục bộ, CI CHƯA)
Quy trình: `GT_SPAWN_GEN_DUMP=<dir> cargo test -p gt-glirllvm --test spawn_gen` ghi `.ll` (MIR→GLIR→LLVM, hồ sơ dev, đã qua verifier GLIR + IR Guard + chốt (d)) của 120 chương trình `spawn_gen` (1–8 worker, `spawn` 1–2 lần/worker, đối số struct/tuple/số/`()`/struct có `Secret`, `■ Atomic` + `■ Mutex`) và đối chứng `ctl_mutex.g.ll`; `bash tools/tsan_glir.sh <dir> 10` chèn `sanitize_thread`, `clang-20 -fsanitize=thread`, liên kết `gt-rt` dựng TSan (như `tsan_check.sh`).
Đối chứng (30 lần/đối chứng): dương `race_pthread` 30/30, `race_gritrt_spawn` 13/30, `race_narrow_ir` 29/30, **`glir_mutex_nolock` (QUA PIPELINE GLIR: bỏ khoá khỏi IR của hai worker cộng không nguyên tử vào `■ Mutex`) 5/30** — bắt được nhưng NHẠY THẤP (≈ 17 % mỗi lần chạy); âm `norace_atomic_pthread` 0/30, `glir_mutex_lock` 0/30 (không báo sai).
Kết quả: **120 chương trình × 10 lần chạy = 1200 lần: 0 báo cáo TSan, 0 mã thoát lạ.** Đây KHÔNG phải "không có đua dữ liệu": chỉ lịch thực sự xảy ra, hồ sơ dev, x86 TSO, độ nhạy đối chứng GLIR chỉ ≈ 17 %/lần (lịch thật hiếm khi xen kẽ hai worker 400 lần-cộng như đối chứng; chương trình sinh ra ngắn hơn ⇒ khả năng bắt thấp hơn nữa). Đua trên vùng CHIA SẺ mà thông dịch háo hức không thấy được (ADR §11) chỉ được TSan phủ ở mức đó.
