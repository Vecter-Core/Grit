# Độ phủ của các bộ sinh ngẫu nhiên (đo 2026-12-27)

Cách đo: gài tạm một đoạn ghi cây cú pháp vào parser (không commit), chạy các bộ sinh, đếm số chương trình chứa mỗi cấu trúc
(80 nhóm, 17 547 chương trình). Đếm "có xuất hiện", không phải "đã chạy tới cuối".

Các ô trống tìm thấy là những cấu trúc chưa từng được CHẠY đối chiếu. Đã bổ sung:

| Bộ (`tools/diff_fuzz.py`) | Phủ thêm | So với | Đối chứng bắt lỗi cài |
|---|---|---|---|
| `flow` | `⊠`, `⊡`, `↓`, `□`, `Cell`, `Drop`, mẫu hoặc/khoảng/struct, toán tử bão hoà và kiểm tràn, `i128` | `all` ↔ `proven`, thông dịch ↔ LLVM | xoá cạnh `⊠` khỏi phân tích: bị bắt (20/3000) |
| `loops` | chứng minh dừng của vòng lặp | vòng được nhận phải dừng | chạy bởi phiên tính dừng |
| `secret` | xoá `Secret` | số lần xoá `dev` ↔ `release-o2` | chỉ có đơn vị cho bộ phân loại |
| `conc` | `spawn`, `Mutex`, `Atomic`, hai tệp module | exe nhiều luồng ↔ exe tuần tự | khoá Mutex thành rỗng trong runtime: bị bắt 13/1000 |

Giới hạn của `conc`: thông dịch không chạy được `■` cùng `spawn` hay I/O, nên tham chiếu dùng chung codegen LLVM với bản
được kiểm; lỗi codegen giống nhau ở cả hai bản sẽ không lộ. Đua dữ liệu chỉ lộ khi lịch luồng làm nó lộ.

## Sức mạnh của các bộ so (rà 2026-12-27)

Cách rà: một `gritc` giả bọc bản thật và cài một lỗi (bác hết, bác 95%, nhận hết, sập khi `check` hoặc `run`, sai giá trị ở LLVM,
ở `proven`, ở thông dịch), chạy từng công cụ và xem nó có đỏ không. Với test Rust: đặt hạn chạy exe còn 1 ns.

| Chỗ yếu tìm thấy | Công cụ | Đã sửa |
|---|---|---|
| thông dịch ↔ LLVM chỉ so mã thoát, mà `main` trả số luôn thoát 0 | `diff_fuzz` | so cả stdout đã chuẩn hoá |
| bác gần hết vẫn xanh (chỉ cần một chương trình chạy được) | `diff_fuzz` | đỏ khi dưới 1/12 chạy tới cuối |
| bác hết vẫn xanh | `borrow_rustc_diff` | đỏ khi dưới 1/5 được cả hai nhận |
| không có sàn số ca được nhận | `trait_vs_rustc`, `match_vs_rustc` | sàn 1/10 và 1/3 |
| không chạy `--checks=proven` | `trait_vs_rustc`, `run_vs_rustc` | chạy đủ 4 cách |
| không chạy LLVM | `trait_vs_rustc` | có |
| exe LLVM treo chỉ được đếm, không làm đỏ | test `llvm_diff`, `llvm_diff_abort` | tính là lệch |

Test giữ các sửa này: `python3 -m unittest tools.test_diff_fuzz tools.test_oracle_floors`.

Còn yếu, chưa sửa:
- `loops` và `recursion` chỉ kiểm vòng được nhận phải dừng (thông dịch, `--checks=all`), không so giá trị, `proven` hay LLVM.
- `diff_fuzz` không so stdout in ra trước khi abort.
- `borrow_rustc_diff`, `match_vs_rustc` chỉ so phán quyết nhận/bác; hai bên cùng bác vì lý do khác nhau không làm đỏ.

Kết quả "không lệch" cũ cần đọc lại:
- Mọi kết quả thông dịch ↔ LLVM của `diff_fuzz` trước commit so giá trị (kể cả PR 71, PR 72) chỉ chứng minh cùng mã thoát.
- Mọi kết quả của `trait_vs_rustc` trước đây chỉ là thông dịch ↔ rustc, `--checks=all`.
- Mọi kết quả của `run_vs_rustc` trước đây không phủ `--checks=proven`.
- Kết quả `proven` ↔ `all` của `diff_fuzz` không bị ảnh hưởng (stdout của thông dịch vẫn được so).

Chạy lại với phép so đã sửa (2026-12-27, mã của 537e30a0), không thấy bất đồng nào:

| Bộ | Cỡ | Được so |
|---|---|---|
| `llvm_diff` (lô) | 600 chương trình qua cổng, 3 685 lần chạy | 2 397 bằng nhau |
| `llvm_diff_abort` index, divrem, pre | 500 mỗi loại | 8 725 lần chạy |
| `llvm_diff_bits`, `llvm_diff_refpat` | 600 mỗi bộ | 2 108 (ba phía), 500 |
| `diff_fuzz` flow, trait, slice, edge, secret | 1 500 hạt mỗi bộ (LLVM mỗi hạt thứ 2) | 1 404, 896, 576, 931, 1 466 chạy tới cuối |
| `diff_fuzz` mutref | 500 hạt | 500 |
| `diff_fuzz` recursion, loops | 3 000 hạt mỗi bộ | 649, 477 được nhận, không cạn nhiên liệu |
| `arith_oracle` | 4 000 | 3 917 |
| `trait_vs_rustc` | 2 000 | 710 chạy đủ 4 cách, 1 290 cùng bác |
| `run_vs_rustc` num, agg, drop | 300 mỗi bộ, 4 cách | 297, 300, 300 |
| `match_vs_rustc` | 4 000 ca | phán quyết khớp (112 `u128` cần `_`, đã biết) |
| `borrow_rustc_diff` | 5 000 | không nhận sai; 3 ca gritc từ chối mà rustc nhận |

Lô `mutref` 1 500 và `llvm_diff` 1 500 quá hạn thời gian nên chạy lại ở cỡ trên. Lô lớn dùng `diff_fuzz` trước khi có bộ `conc`.

## `gritc fmt` (đợt dò 2026-12-27, chạy tay, không nằm trong CI)
Đầu vào: mọi `.gt` của repo cộng 834 chương trình từ `diff_fuzz`/`arith_oracle`, sau khi định dạng một lần thì chèn chú thích (`//`, `///`), đổi khoảng trắng, xuống dòng, CRLF. Kiểm trên khoảng 3.500 tệp: định dạng hai lần ra cùng kết quả, tập mã `check` không đổi, mỗi chú thích giữ đúng số token đứng trước (không tính `(` `)` `,` `;`), tệp bị từ chối không bị ghi. Không thấy lỗi. Đối chứng: cài lỗi dời chú thích dòng riêng sang token sau thì bị bắt. Chưa phủ: cách viết ASCII thay ký hiệu (chỉ thử thưa), so AST trực tiếp (đã có trong `gt-fmt/tests`).

## `borrow_overwrite_diff` (2026-12-30)
Đích: ghi đè một trường hay cả biến trong khi đang có khoản mượn. Đối chứng bằng hai lỗi cài vào `gt-borrowck`, 1 000 hạt từ 0: bản đúng nhận cùng rustc 646 chương trình, không nghi sót; lỗi thứ nhất bắt 4 ca, lỗi thứ hai 2 ca. Hai lỗi đó lọt qua 600 chương trình của `borrow_rustc_diff`. Chạy tay, không nằm trong CI.
