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
