# PLATFORM_TESTS — test chỉ-một-nền và test bị `#[ignore]` (GÓI 5 S2.a, 2026-11-19)

`tools/platform_tests.py` quét tĩnh mọi hàm `#[test]` có thuộc tính `cfg(windows|unix|target_os|not(...))` hoặc `#[ignore]` và so với bảng dưới (dòng bảng bắt đầu bằng ``| `đường_dẫn::hàm` |``); lệch ⇒ ĐỎ (`tools/test_platform_tests.py`, trong giai đoạn `expect` của cổng). `#[ignore]` PHẢI có lý do.

## Số liệu thật
* Windows `cargo test --workspace`: 1027 test đạt (HANDOFF/RUN_REPORTS); Linux CI: 1024. Chênh 3 = ba test `cfg(windows)` của workspace dưới đây (`llvm.rs` ×2, `fs_read_io_error.rs` ×1). Danh sách `--list` thật mỗi nền và diff: xem mục "Diff `--list`" cuối tệp.
* Test `#[ignore]` không chạy ở cổng; mỗi cái có lý do và cách chạy tay.

## Chỉ một nền (`cfg`)
| test | nền | lý do |
|---|---|---|
| `crates/gt-driver/tests/fs_read_io_error.rs::a_locked_file_aborts_io_error` | chỉ Windows | khoá độc quyền tệp bằng `share_mode(0)` (API Windows); Linux không có khoá bắt buộc tương đương |
| `crates/gt-driver/tests/llvm.rs::built_exe_does_not_depend_on_llvm_dll` | chỉ Windows | dùng `dumpbin.exe` của MSVC để kiểm exe không phụ thuộc `LLVM-C.dll` |
| `crates/gt-driver/tests/llvm.rs::check_runs_without_llvm_on_path` | chỉ Windows | khái niệm `LLVM-C.dll` trên PATH chỉ có ở Windows (Linux liên kết `libLLVM-20.so` lúc dựng) |
| `runtime/gt-rt/src/lib.rs::lone_surrogate_argument_is_lossily_replaced_with_valid_utf8` | chỉ Windows | đối số UTF-16 có surrogate lẻ (`OsStringExt` của Windows); gt-rt là workspace riêng, KHÔNG nằm trong 1027/1024 |
| `runtime/gt-rt/src/lib.rs::invalid_unix_argument_bytes_are_lossily_replaced_with_valid_utf8` | chỉ unix | đối số byte không hợp lệ UTF-8 (`OsStringExt` của unix); gt-rt là workspace riêng |
| `crates/gt-driver/tests/dos_limits.rs::a_wide_match_matrix_is_bounded_in_memory` | chỉ unix | chạy `gritc` ở tiến trình con có trần bộ nhớ/đồng hồ bằng `ulimit -v` (ma trận vét cạn rộng) qua `sh` (`ulimit` không có ở Windows); CHƯA KIỂM ở Windows |
| `crates/gt-driver/tests/dos_limits.rs::a_function_with_thousands_of_statements_is_checked_quickly_fb_quad_1` | chỉ unix | chạy `gritc` ở tiến trình con có trần bộ nhớ/đồng hồ bằng `ulimit -v` (FB-QUAD-1) |
| `crates/gt-driver/tests/dos_limits.rs::an_exploration_limit_below_the_top_level_is_not_reported_as_a_missing_value` | chỉ unix | chạy `gritc` ở tiến trình con có trần bộ nhớ/đồng hồ bằng `ulimit -v` (thông báo khi hết ngân sách) qua `sh` (`ulimit` không có ở Windows); CHƯA KIỂM ở Windows |
| `crates/gt-driver/tests/dos_limits.rs::a_catch_all_over_huge_types_is_accepted_quickly` | chỉ unix | chạy `gritc` ở tiến trình con có trần bộ nhớ/đồng hồ bằng `ulimit -v` (FB-WILD-1) |
| `crates/gt-driver/tests/dos_limits.rs::ctor_expansion_depth_cap_boundary_v4_39c` | chỉ unix | chạy `gritc` ở tiến trình con có trần bộ nhớ/đồng hồ bằng `ulimit -v` (V4-39c) qua `sh` (`ulimit` không có ở Windows); CHƯA KIỂM ở Windows |
| `crates/gt-driver/tests/dos_limits.rs::deep_ctor_expansion_is_bounded_v4_39c` | chỉ unix | chạy `gritc` ở tiến trình con có trần bộ nhớ/đồng hồ bằng `ulimit -v` (V4-39c) qua `sh` (`ulimit` không có ở Windows); CHƯA KIỂM ở Windows |
| `crates/gt-driver/tests/dos_limits.rs::deep_type_tree_layout_is_linear_not_exponential_fb_v4_39` | chỉ unix | chạy `gritc` ở tiến trình con có trần bộ nhớ/đồng hồ bằng đồng hồ tiến trình con (V4-39) qua `sh` (`ulimit` không có ở Windows); CHƯA KIỂM ở Windows |
| `crates/gt-driver/tests/dos_limits.rs::moderate_or_pattern_expansion_still_passes_fb_v4_09` | chỉ unix | chạy `gritc` ở tiến trình con có trần bộ nhớ/đồng hồ bằng `ulimit -v` (V4-09) qua `sh` (`ulimit` không có ở Windows); CHƯA KIỂM ở Windows |
| `crates/gt-driver/tests/dos_limits.rs::or_pattern_expansion_is_counted_before_it_is_allocated_fb_v4_09` | chỉ unix | chạy `gritc` ở tiến trình con có trần bộ nhớ/đồng hồ bằng `ulimit -v` (V4-09) qua `sh` (`ulimit` không có ở Windows); CHƯA KIỂM ở Windows |
| `crates/gt-driver/tests/dos_limits.rs::polymorphic_recursion_in_uncalled_generic_does_not_blow_up_fb_v4_08` | chỉ unix | chạy `gritc` ở tiến trình con có trần bộ nhớ/đồng hồ bằng `ulimit -v` (V4-08) qua `sh` (`ulimit` không có ở Windows); CHƯA KIỂM ở Windows |
| `crates/rig/tests/rig.rs::rigx_fmt_follows_source_link` | chỉ unix | tạo liên kết bằng std::os::unix::fs::symlink |
| `crates/rig/tests/rig.rs::rigx_clean_removes_dangling_link` | chỉ unix | tạo liên kết bằng std::os::unix::fs::symlink |
| `crates/rig/tests/rig.rs::rigz_test_in_a_linked_directory_is_not_silently_skipped` | chỉ unix | tạo liên kết bằng std::os::unix::fs::symlink |
| `crates/gt-driver/tests/lsp_hardening.rs::symlinked_source_files_are_read_like_gritc_check` | chỉ unix | tạo liên kết tượng trưng bằng `std::os::unix::fs::symlink` (Windows đòi quyền riêng để tạo) |
| `crates/gt-driver/tests/lsp_hardening.rs::lspz_two_files_of_one_module_are_not_reported_clean` | chỉ unix | dựng URI `file://` từ đường dẫn kiểu Unix |
| `crates/gt-driver/tests/lsp_hardening.rs::lspz_open_documents_that_are_not_sources_are_ignored` | chỉ unix | dựng URI `file://` từ đường dẫn kiểu Unix |
| `crates/gt-driver/tests/lsp_hardening.rs::lspz_definition_uses_the_real_file_of_the_module` | chỉ unix | dựng URI `file://` từ đường dẫn kiểu Unix |
| `crates/gt-driver/tests/v4_38_ssa_cap.rs::compound_type_weights_are_summed_not_maxed_v4_38` | chỉ unix | chạy `gritc` ở tiến trình con có trần bộ nhớ `ulimit -v 4194304` (V4-38) qua `sh` (`ulimit` không có ở Windows); CHƯA KIỂM ở Windows |
| `crates/gt-driver/tests/v4_38_ssa_cap.rs::huge_in_place_object_still_builds_v4_38` | chỉ unix | chạy `gritc` ở tiến trình con có trần bộ nhớ `ulimit -v 4194304` (V4-38) qua `sh` (`ulimit` không có ở Windows); CHƯA KIỂM ở Windows |
| `crates/gt-driver/tests/v4_38_ssa_cap.rs::in_place_one_mib_object_builds_and_runs_v4_38` | chỉ unix | chạy `gritc` ở tiến trình con có trần bộ nhớ `ulimit -v 4194304` (V4-38) qua `sh` (`ulimit` không có ở Windows); CHƯA KIỂM ở Windows |
| `crates/gt-driver/tests/v4_38_ssa_cap.rs::interpreter_repeat_is_bounded_v4_38` | chỉ unix | chạy `gritc` ở tiến trình con có trần bộ nhớ `ulimit -v 4194304` (V4-38) qua `sh` (`ulimit` không có ở Windows); CHƯA KIỂM ở Windows |
| `crates/gt-driver/tests/v4_38_ssa_cap.rs::oversize_object_is_exit_3_v4_38` | chỉ unix | chạy `gritc` ở tiến trình con có trần bộ nhớ `ulimit -v 4194304` (V4-38) qua `sh` (`ulimit` không có ở Windows); CHƯA KIỂM ở Windows |
| `crates/gt-driver/tests/v4_38_ssa_cap.rs::ssa_aggregate_exactly_at_cap_builds_and_runs_v4_38` | chỉ unix | chạy `gritc` ở tiến trình con có trần bộ nhớ `ulimit -v 4194304` (V4-38) qua `sh` (`ulimit` không có ở Windows); CHƯA KIỂM ở Windows |
| `crates/gt-driver/tests/v4_38_ssa_cap.rs::ssa_aggregate_just_over_cap_is_exit_3_in_every_profile_v4_38` | chỉ unix | chạy `gritc` ở tiến trình con có trần bộ nhớ `ulimit -v 4194304` (V4-38) qua `sh` (`ulimit` không có ở Windows); CHƯA KIỂM ở Windows |
| `crates/gt-driver/tests/v4_38_ssa_cap.rs::zero_sized_aggregate_counts_one_cell_per_element_v4_38` | chỉ unix | chạy `gritc` ở tiến trình con có trần bộ nhớ `ulimit -v 4194304` (V4-38) qua `sh` (`ulimit` không có ở Windows); CHƯA KIỂM ở Windows |
| `crates/gt-driver/tests/v4_38b_stack_probe.rs::machine_code_has_a_probe_loop_in_the_one_mib_frame_v4_38b` | chỉ unix | đọc mã máy bằng `llvm-objdump -d` của exe ELF x86-64 (V4-38b); Windows dùng `__chkstk` (đo riêng ở máy Giang, §23.3(a)4); thiếu `llvm-objdump` ⇒ CHƯA KIỂM |
| `crates/gt-driver/tests/v4_38b_stack_probe.rs::one_mib_frame_runs_and_three_hundred_mib_frame_is_stopped_v4_38b` | chỉ unix | chạy `gritc run` ở tiến trình con `sh` có `ulimit -s`/`ulimit -v 4194304` (V4-38b) (`ulimit` không có ở Windows); CHƯA KIỂM ở Windows |
| `crates/gt-driver/tests/v4_38b_stack_probe.rs::stack_clash_poc_never_corrupts_silently_v4_38b` | chỉ unix | PoC stack clash chạy exe ở tiến trình con `sh` có `ulimit -s`/`ulimit -v 4194304` (V4-38b); bố cục mmap/trang canh là của glibc/Linux; CHƯA KIỂM ở Windows (nơi `__chkstk` che) |
| `crates/rig/tests/rig.rs::add_quote_path` | chỉ unix | tên thư mục chứa dấu `"` (V4-33); Windows không cho `"` trong tên tệp |
| `crates/rig/tests/rig.rs::add_rollback_error` | chỉ unix | (FB-V4-33) dùng mkfifo và FIFO POSIX để đồng bộ lúc nạp phụ thuộc |
| `crates/rig/tests/rig.rs::add_invalid_utf8` | chỉ unix | (FB-V4-33) dùng OsStrExt của Unix để truyền byte 0xff trong đối số |
| `crates/rig/tests/rig.rs::new_invalid_utf8` | chỉ unix | (FB-V4-33) dùng OsStrExt của Unix để tạo tên thư mục GRIT_STD chứa byte 0xff |
| `crates/rig/tests/rig.rs::add_backslash_path` | chỉ unix | tên thư mục chứa `\` thật (V4-33); trên Windows `\` là dấu phân cách |
| `crates/rig/tests/rig.rs::add_control_path` | chỉ unix | tên thư mục chứa ký tự điều khiển (V4-33); Windows không cho tên như vậy |
| `crates/gt-driver/tests/release_traps.rs::abort_exit_code_does_not_depend_on_a_writable_stderr` | chỉ unix | cần `/dev/full` để ghi `stderr` luôn lỗi (FB-RTX-1); Windows không có thiết bị tương đương |
| `crates/gt-driver/tests/cli.rs::drvx_bad_arg` | chỉ unix | đối số dòng lệnh không phải UTF-8 (FB-DRVX-2); dựng bằng `OsStrExt` của unix |
| `crates/gt-driver/tests/cli.rs::rigx_fmt_preserves_mode` | chỉ unix | kiểm bit quyền bằng PermissionsExt (FB-RIGX-7) |
| `crates/rig/tests/rig.rs::rigx_lock_preserves_mode` | chỉ unix | kiểm bit quyền bằng PermissionsExt (FB-RIGX-7) |
| `crates/gt-driver/tests/cli.rs::drvx_fmt_link` | chỉ unix | `gritc fmt` trên liên kết tượng trưng (FB-DRVX-3); Windows cần quyền riêng để tạo liên kết |
| `crates/rig/tests/rig.rs::new_quote_path` | chỉ unix | `GRIT_STD` ở đường dẫn chứa dấu `"` (V4-33); Windows không cho `"` trong tên tệp |
| `crates/gt-driver/tests/cli.rs::drvx_timeout_api_forwards_non_utf8_bytes` | chỉ unix | chương trình con là script `sh` in byte không phải UTF-8 |
| `crates/gt-driver/tests/cli.rs::runx_2_linker_success_without_output_is_an_error` | chỉ unix | thay `cc` trên PATH bằng script; Windows tìm link.exe của MSVC, không qua PATH |

(Các `cfg` TRONG thân một test — `argv_e2e.rs`, `leak_check.rs`, `gt-rt` kiểm `NUL` — không tạo test riêng nền nào; cùng một tên test chạy ở cả hai nền với nhánh mã khác nhau.)

## Bị `#[ignore]` (lý do ghi ngay trong thuộc tính)
| test | lý do / cách chạy |
|---|---|
| `crates/gt-driver/tests/llvm_diff.rs::batch` | chạy theo lô bằng `GT_DIFF_START/COUNT/OUT` (oracle vi phân, tool `tools/oracle.py`) |
| `crates/gt-driver/tests/llvm_diff_abort.rs::batch` | theo lô bằng `GT_ABORT_KIND/START/COUNT/OUT` |
| `crates/gt-driver/tests/llvm_diff_bits.rs::batch` | theo lô bằng `GT_BITS_START/COUNT/OUT` |
| `crates/gt-driver/tests/llvm_diff_gtv.rs::batch` | theo lô bằng `GT_GTV_START/COUNT/OUT` |
| `crates/gt-driver/tests/llvm_diff_refpat.rs::batch` | theo lô bằng `GT_DIFF_START/COUNT/OUT` |
| `crates/rig/tests/dogfood_sortlines.rs::perf_report_against_rust_sort_by` | đo hiệu năng: `--ignored --nocapture` |
| `crates/rig/tests/dogfood_stats.rs::perf_report_against_rust` | đo hiệu năng: `--ignored --nocapture` |
| `crates/rig/tests/dogfood_wordfreq.rs::perf_report_against_rust` | đo hiệu năng: `--ignored --nocapture` |

Các máy in gỡ lỗi `dump_*`/`probe_*` (không khẳng định gì) đã xoá ở GÓI 12; năm `batch` là oracle chạy tay theo lô (xem `docs/HISTORY.md`).

## Cập nhật GÓI 6
Danh sách `--list` Windows nay 1059 mục (thêm 3 test `gt-term/tests/limit_hint.rs` và 9 test của GÓI 7 (`ghost_limit_soundness.rs`, `ghost_wide_oracle.rs`, `struct_pat_privacy.rs`, `spawn_recursion.rs`)); Linux = Windows trừ 3 test chỉ-Windows (CI bước `PLATFORM_DIFF_OK`). Bước diff bắt được ngay danh sách cũ khi thêm test (CI run `44365492150` đỏ ở bước này dù cổng GREEN): phải thêm tên test mới vào `docs/platform_tests_windows.list`.

## Cập nhật L17-CI+G15 (2026-12-15)
`docs/platform_tests_windows.list` = đầu ra `cargo test --workspace -- --list` THẬT của job `windows-core` (dispatch `only=winlist`, commit `4b4dad1`): 1 390 mục (danh sách cũ 1 323 là tập con; thiếu 61 + 6 test mới của đợt này). Linux (CI/local `--list`) = 1 434 = Windows − 3 test chỉ-Windows + 47 test chỉ-unix (`docs/platform_tests_unix_only.list`, MỚI). 47 = 17 test có `#[cfg(unix)]` ở mức hàm (bảng trên) + 30 test của bốn tệp có `#![cfg(all(feature = "llvm", unix))]` ở mức TỆP (`v4_38c_memmove.rs`, `v4_38d.rs`, `v4_38e_const_static.rs`, `v4_38f_f64_static.rs`) — `tools/platform_tests.py` CHỈ quét thuộc tính mức hàm nên KHÔNG thấy 30 test này (hạn chế của công cụ, CHƯA sửa; bảng ở trên không liệt kê chúng). CI so khớp TUYỆT ĐỐI hai chiều: Linux (bước chạy TRƯỚC cổng ~1,5 giờ) so `(windows − 3 chỉ-Windows) ∪ unix_only`; Windows (chỉ khi dispatch `only=winlist` hoặc `full=true`) so `--list` thật với `platform_tests_windows.list`. Thêm test mới ở một nền ⇒ cập nhật danh sách bằng đầu ra thật của nền đó (dispatch `winlist`), KHÔNG chép từ Linux.

## V4-33 fix2 (2026-12-19)
Năm test rig dùng chung đã bổ sung theo tên hàm vào danh sách Windows dự kiến. Windows thật CHƯA KIỂM. Không thêm ca chỉ Unix.

`add_disabled_header`, `add_existing_before_package`, `add_final_comment`, `add_spaced_commented_header`, `add_spaced_header`.
