# TYPMUT — rà lại FB-TOOLX-1 mục 4, 2026-12-23

## Dữ liệu lịch sử

Đọc 85 sổ `docs/MUT_*.jsonl` ở `ea9e8a38`, 4.157 dòng. Có 3.307 dòng ghi
`killed` (3.297 qua `status`, 10 qua `result`). Không sửa các sổ này.
Chỉ 14 dòng có trường `exit` riêng, trong đó 4 dòng có cả đầu ra oracle.
Đọc thêm mã thoát ghi trong `note` dưới dạng `exit N` hoặc `rc=N`.

| Bằng chứng của lệnh kiểm | Dòng | killed theo verdict | invalid theo verdict |
|---|---:|---:|---:|
| Mã thoát và đầu ra oracle (MUT_TRAITPRE, 1–4) | 4 | 4 | 0 |
| Mã thoát và diễn giải hoặc trích đoạn trong note | 23 | 21 | 2 |
| Chỉ mã thoát, có thể kèm tên test | 63 | CHƯA KIỂM | CHƯA KIỂM |
| Mã của chương trình con, thiếu mã lệnh kiểm | 4 | CHƯA KIỂM | CHƯA KIỂM |
| Thiếu mã thoát số | 3.213 | CHƯA KIỂM | CHƯA KIỂM |

Chạy `tools/mut.py::verdict` với mã thoát và văn bản lưu được. Dòng có
`evidence=note` chỉ là phép thử với ghi chú. Không thể khôi phục toàn bộ
stdout và stderr từ bản tóm tắt. Có 3.303 dòng thiếu bằng chứng đầy đủ.

### Dòng có thể ghi oan

| Sổ và dòng | Mã thoát | Kết quả với ghi chú | Dấu hiệu |
|---|---:|---|---|
| MUT_V4_L17D.jsonl 427 | 101 | invalid | `manifest_write_error:` |
| MUT_V4_L17D.jsonl 428 | 101 | invalid | `lock_write_error:` |

Cả hai dòng là đột biến tay. Chuỗi `error:` nằm ở cuối tên test, ghi chú
thiếu `panicked` và `test result: FAILED`. Vì vậy chưa thể kết luận hai
lần chạy bị lỗi biên dịch hay bị hệ điều hành giết. Không có dòng nào
đủ bằng chứng xác nhận ghi oan. Câu hỏi cho kiến trúc sư
là có nên giới hạn nhận diện `error:` vào đầu dòng chẩn đoán và lưu
mã thoát cùng đầu ra của từng lần chạy trong sổ sau này không?

## Kiểm lại trên mã hiện tại

Sắp tên sổ tăng dần, đọc từng dòng theo thứ tự. Trong năm crate ưu tiên,
giữ các dòng `killed` có đường dẫn còn tồn tại và cặp `old`, `new` khớp
duy nhất với một phép biến đổi của `mut.gen_file` sau khi bỏ khoảng trắng hai đầu.
Lấy lần xuất hiện đầu của mỗi phép biến đổi, được 283 ứng viên.
Dùng Python `random.Random(20261223).sample(list(pool), 40)` rồi sắp theo
đường dẫn để chạy một worker. Không có dòng gt-conc trong sổ cũ.
Đơn vị đếm là đột biến phân biệt theo `id`, lấy kết quả cuối.

| Crate | Chạy lại | Test đỏ | Treo | Sống | Không hợp lệ |
|---|---:|---:|---:|---:|---:|
| gt-borrowck | 11 | 11 | 0 | 0 | 0 |
| gt-oblig | 14 | 14 | 0 | 0 | 0 |
| gt-secrets | 2 | 0 | 2 | 0 | 0 |
| gt-term | 13 | 13 | 0 | 0 | 0 |
| Tổng | 40 | 38 | 2 | 0 | 0 |

`MUT_RECHECK.jsonl` ghi 27 phép phân loại lịch sử và 54 lượt thực thi
(40 lượt đầu, 10 lượt hai, 4 lượt ba). `ledger` và `row` trỏ về sổ gốc,
đánh số từ 1. Tất cả 40 đột biến chạy lại đều tự động. Mỗi bộ kiểm
đều qua trên mã gốc. Dùng `flock /tmp/cargo.lock cargo test --no-run`
và chạy trực tiếp với `--test-threads=2`. 38 kết quả cuối có mã 101
và `test result: FAILED`.

- gt-borrowck dùng lib, fn_value_regions, fail_open_ice và corpus.
- gt-oblig dùng lib, decisions, decisions2 và tùy tệp thêm danger_decisions,
  field_facts hoặc env_ref, zone_edge. Bốn đột biến lọt được bắt bởi
  linear_facts, một bởi slice_len_oracle của gt-driver.
- gt-secrets dòng 444 bỏ đường thoát vòng lặp, test crate hết 45 giây.
  Dòng 494 buộc cờ thay đổi luôn bật khi xử lý static, `gritc check --json`
  trên S202_secret_via_static_atomic.gt hết 20 giây. Hai lệnh trực tiếp
  thoát 124, tính treo theo quy ước mut.py. Không tính thời gian đợi khoá hay biên dịch.
- gt-term dùng lib, mutants_v3, mutants_goi11, instance_graph, conservative_fallback,
  contract_recursion, spawn_recursion, rồi termination, mutants_gd1,
  fail_closed_loops, r8_field_copy và r8_bool_flag. Bốn đột biến còn sống
  bị bắt khi mở rộng conservative_path_and_graph_limit. Lời gọi shl hoặc
  trait trong hàm generic chưa gọi không được làm báo nhầm chu trình
  ở hàm chuyển tiếp. Mẫu có đệ quy sau lời gọi trait vẫn phải báo E0703.

Kết quả hiện tại không chứng minh lý do thất bại của lần chạy cũ.
Các dòng thiếu bằng chứng ngoài mẫu vẫn CHƯA KIỂM.
