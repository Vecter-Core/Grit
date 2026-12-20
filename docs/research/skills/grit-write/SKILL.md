---
name: grit-write
description: Write, fix and test Grit programs (.gt files, rig packages) until `rig check` is green. Use for writing a new Grit program, fixing an E-code from gritc, or making a kept runtime check go away.
---

<!-- BẢN NHÁP NGHIÊN CỨU (R14, docs/research/R14_RATTLE_LESSONS.md §B7). Chưa đặt vào .claude/skills/: chờ anh Giang duyệt.
     Nguồn duy nhất về cú pháp và mã lỗi là docs/AI_GUIDE.md; tệp này không chép lại nội dung đó. -->

# Viết chương trình Grit

Đọc `docs/AI_GUIDE.md` một lần, toàn bộ (tự chứa, dưới 12 000 token). Gặp E0702, E0902, E0301 hoặc E0403 mà logic có
vẻ đúng: đọc `docs/AI_PITFALLS.md`. Hàm thư viện: `docs/STD_REFERENCE.md`. Tệp này chỉ thêm những gì hướng dẫn đó để
bạn tự tìm ra.

## Vòng làm việc

1. `rig new tên_gói`, viết `src/main.gt`.
2. Sau MỖI lần sửa: `rig lock`, rồi `rig check`.
3. Đỏ: đọc MỘT lỗi `error[E…]` đầu tiên, sửa đúng chỗ đó, chạy lại. Lỗi sau thường là hệ quả của lỗi trước.
   `note[N06xx]` (check hạ thành lúc chạy) và `S…` (vàng) không phải lỗi.
4. Mỗi vòng lặp: viết biến thể `↓` ngay khi viết vòng lặp, không đợi E0701.
5. Xanh: `rig run` trên dữ liệu thật, rồi `rig test` nếu gói có test.
6. **Xong khi** `rig check` in phán quyết `green` VÀ chương trình cho đúng kết quả trên các đầu vào bạn đã thử, kể cả
   rỗng, một phần tử, và giá trị biên của kiểu số.

Đỏ nhiều lần là bình thường: chờ đợi mười tới hai mươi vòng sửa với chương trình vừa. Có giới hạn thời gian thì đọc
đồng hồ bằng `date`, đừng đoán.

## Không bao giờ qua bằng cách nới kiểm tra

Không `--checks=proven`, không `#allow` để lách, không đổi đề bài, không bỏ `⊳`/`⊲` chỉ để hết đỏ trừ khi E0902 bảo đúng
vậy. Nếu bạn tin `gritc` từ chối một chương trình đúng hoặc nhận một chương trình sai: DỪNG, ghi ví dụ nhỏ nhất vào
`docs/USER_BUGS.md`. Không sửa compiler, test hay spec.

## Kiểm rằng test của bạn bắt được lỗi

Một chương trình xanh vẫn có thể in sai, và một `⊲` yếu (ví dụ `result ≥ 0` trên số không dấu) vẫn được nhận. Sau khi
xanh: cố ý làm hỏng một chỗ trong thân hàm (đổi một hằng, đảo một so sánh), chạy lại `rig test` hoặc so kết quả, thấy
nó hỏng, rồi hoàn tác. Nếu không có gì hỏng, test hoặc hợp đồng của bạn chưa nói đủ.

## Chép từ đâu

| Việc | Bắt đầu từ |
|---|---|
| Đọc stdin, tách dòng, thoát có mã | `docs/AI_GUIDE.md` §11, `examples/wc` |
| Phân tích cờ đối số | `docs/AI_GUIDE.md` §12 |
| Sắp xếp, thống kê | `examples/sortlines`, `examples/stats` |
| Đếm từ, bảng băm | `examples/wordfreq` |
| Phân tích cú pháp, đệ quy | `examples/json`, `examples/rpn` |
| Băm, phép bit | `examples/sha256` |
| Ứng dụng nhiều module | `apps/csv2json`, `apps/difflite`, `apps/todo` |

## Check còn giữ lúc chạy

`N06xx` nghĩa là compiler không chứng minh được check và để lại kiểm lúc chạy (abort mã 70 nếu sai). Muốn nó biến mất:
đặt điều kiện chặn ngay trước chỗ dùng (`⎇ i < xs.len() { … }`), viết vòng lặp theo dạng chỉ số tăng tới `len()`, hoặc
thêm `⊳` cho hàm khi mọi điểm gọi chứng minh được. Không bắt buộc: check lúc chạy là an toàn.
