# R3-a — Suy tiền điều kiện `⊳` cho hàm nội bộ (mẫu thử, chưa đụng trình biên dịch)

Trạng thái: **mẫu thử đo được**, không đổi hành vi `gritc`. Mọi con số dưới đây đo trên nhánh
`research/open-problems`; điều gì chưa đo ghi **CHƯA KIỂM**.

## 1. Câu hỏi

R9 (`R9_SURVEY_KEPT_CHECKS.md`) cho thấy phần lớn check còn giữ lúc chạy (N0601/N0602) nằm trong hàm
nhận tham số mà phần thân không tự biết giới hạn của chúng (ví dụ `b[i]` với `i`, `b` là tham số).
Câu hỏi của R3-a: **nếu tự thêm tiền điều kiện `⊳` cho các hàm đó, bao nhiêu check biến mất mà không
đổi ngữ nghĩa chương trình?**

Tiền điều kiện là cơ chế sẵn có: `⊳` được giả định ở đầu hàm và phải chứng minh tại điểm gọi; nếu
không chứng minh được thì hạ thành check lúc chạy ở điểm gọi (N0901), nếu sai chắc chắn thì E0901.

## 2. Phương pháp (công cụ `crates/gt-invcheck/examples/r3a_infer.rs`)

Công cụ **viết lại mã nguồn** rồi chạy lại `gt_driver::check` (`Checks::Proven`), nên kết quả là thứ
`gritc` thật sẽ làm với mã đã chú thích.

1. Chạy trình kiểm, lấy các nghĩa vụ ở trạng thái *Lowered* (check còn giữ) trong thân `BodyKind::Fn`.
2. Chỉ xét **hàm tự do** (không phải `main`, không phải phương thức/trait) **có ít nhất một lời gọi
   trực tiếp** từ thân khác. Hàm không ai gọi thì dời check lên điểm gọi là vô nghĩa.
3. Sinh ứng viên từ mục tiêu một ca (`Lin` của gt-kernel):
   - nếu mục tiêu chỉ nhắc tham số bất biến (hoặc `p.len()` của tham số lát cắt) thì lấy chính nó;
   - nếu không, **suy ngược (abduction)**: lấy `refutation_dnf` của nghĩa vụ, chiếu Fourier–Motzkin lên
     các biến tham số (trần 400 ràng buộc), lấy phủ định của vế in được đầu tiên; bỏ hằng quá lớn
     (|k| ≥ 2^40).
4. Mỗi vòng (tối đa 6), mỗi hàm: thử **hội của mọi mệnh đề** trước, rồi từng mệnh đề riêng.
5. Nhận khi: không có lỗi mới **và** tổng Assert giảm nghiêm ngặt. Chế độ `--strict` thêm: **N0901 không
   tăng**, tức mọi điểm gọi phải *chứng minh* được tiền điều kiện.

Hai chế độ có ngữ nghĩa khác nhau, và đây là điểm thiết kế quan trọng nhất:

| chế độ | điểm gọi không chứng minh được | chương trình đúng | chương trình lỗi |
|---|---|---|---|
| `--strict` | bị từ chối | giữ nguyên | giữ nguyên |
| lỏng | check lúc chạy ở điểm gọi (N0901) | **có thể bị dừng oan** | dừng sớm hơn |

`--strict` giữ nguyên ngữ nghĩa vì mệnh đề được chứng minh đúng ở *mọi* điểm gọi, nên không bao giờ
sinh lần dừng mới. Chế độ lỏng **không** an toàn, kể cả với chương trình đúng, vì hai lẽ:

- mệnh đề suy ngược là điều kiện *đủ*, không phải *cần*. Ví dụ đo được (§4 mục 1, chế độ lỏng có cờ đo `--unique-pre`): công cụ nhận
  `digest ⊳ b.len() <= 127usize` cho sha256, tức là sha256 sẽ dừng với mọi đầu vào dài hơn 127 byte;
- kể cả mệnh đề lấy thẳng từ check, dời nó lên đầu hàm sẽ chặn cả những lần chạy không đi qua nhánh
  có check đó.

Vì vậy chỉ `--strict` là ứng viên để bật tự động. Số của chế độ lỏng dưới đây chỉ để biết trần lợi ích.

## 3. Kết quả đo

### 3.1 `examples/*/src` (5 gói biên dịch được riêng: json, sha256, stats, wc, wordfreq)

| chế độ | Assert trước → sau | mệnh đề nhận | N0901 |
|---|---|---|---|
| `--strict` | 103 → **96** | 5 (đều ở json) | 0 → 0 |
| lỏng | 103 → **87** | 7 | 0 → 6 |

Mệnh đề được nhận:

- strict: `string ⊳ start <= 18446744073709551614usize`, `string ⊳ start <= b.len()`,
  `utf8_len ⊳ i < b.len()`, `arr ⊳ start <= 18446744073709551614usize ∧ budget >= 1u32` (50→48),
  `obj ⊳ …` cùng dạng (→46), đều ở json. Với `arr`/`obj`, mệnh đề `budget >= 1` trùng đúng chú thích
  sẵn có của tác giả ("budget … (≥ 1)"), và điểm gọi duy nhất trong `value` đã chặn `budget < 2u32`
  trước khi gọi với `budget - 1u32`, nên chứng minh được.
- lỏng: thêm `arr`, `obj` như trên, `match4 ⊳ i <= … ∧ (i <= b.len() ∧ b.len() - i >= 4usize)` (50→46),
  `utf8_len ⊳ … ∧ i < b.len()` (→42), `load_be ⊳ (o <= b.len() ∧ b.len() - o >= 4usize)` (sha256, 23→20),
  `hex_digit ⊳ n <= 168u32` (sha256).

`rpn` và `sortlines` bị bỏ qua: nạp riêng `src/` thì thiếu gói phụ thuộc (E0101) hoặc lỗi E0309 —
giới hạn của công cụ, không phải của phương pháp. **CHƯA KIỂM** hai gói này.

### 3.2 `tests/pass/*.gt` (537 đơn vị biên dịch được)

| chế độ | Assert trước → sau | mệnh đề nhận |
|---|---|---|
| `--strict` | 732 → 732 | 0 |
| lỏng | 732 → 730 | 2 (`make ⊳ v <= 9223372036854775807u64` ở hai bài `glir_recursive_ref_*`) |

Phân loại 732 check giữ: 327 nằm trong `main` hoặc hàm không tự do, 247 trong hàm không ai gọi,
90 mục tiêu nhiều ca, 37 nhắc biến không phải tham số, 15 có nguyên tử bool; còn 14 ứng viên, không
cái nào được nhận ở strict. Các lần thử thất bại đáng chú ý:

- `glir_static_init_abort::big ⊳ x <= 127u8` → E0901: điểm gọi *thật sự* tràn (bài kiểm này cố ý dừng
  lúc chạy). Từ chối là đúng: công cụ không được biến một chương trình dừng lúc chạy thành lỗi biên dịch.
- `array_to_slice_coercion::zero_first ⊳ xs.len() >= 1usize` → E0902: tham số `&!`.
- `m_179_…::g ⊳ a.len() >= 1usize`: 2 → 3, dời check lên khiến tổng tăng.

Một lần đo trước (chưa có bộ lọc "có lời gọi trực tiếp") báo 732 → 717. Con số đó là **ảo**: toàn bộ
từ hàm không ai gọi, nơi tiền điều kiện chỉ xoá check mà không đặt lại ở đâu. Bộ lọc đã loại nó.

Kết luận: `tests/pass` là bộ kiểm đơn vị, check nằm ở `main` hoặc hàm mồ côi, **không phải thước đo
phù hợp** cho R3-a. Thước đo đúng là mã kiểu ứng dụng (`examples/`, và các gói người dùng thật).

## 4. Rào cản tìm được

1. **E0902 với tham số `&!` (đã đo, rút đề xuất).** Tiền điều kiện không chứng minh được trên hàm có
   tham số `&!` bị từ chối (E0902) thay vì hạ thành check lúc chạy (`compress`, `copy_tail`,
   `put_length`, `hexval`, `zero_first`). Để đo lợi ích của việc nới quy tắc này, nhánh có cờ đo
   `gt_oblig::analysis::set_unique_pre` (tắt mặc định, `r3a_infer --unique-pre`) coi các đối số đó là
   kiểm được lúc chạy. Kết quả trên examples:

   | | không cờ | `--unique-pre` |
   |---|---|---|
   | `--strict` | 103 → 96 | 103 → 96 |
   | lỏng | 103 → 87 | 103 → 77 |

   Nới E0902 **không giúp gì cho chế độ an toàn**: ở `--strict`, mệnh đề đã phải chứng minh được ở mọi
   điểm gọi, mà khi chứng minh được thì vốn không có E0902. Toàn bộ 10 check thêm chỉ đến từ chế độ lỏng,
   trong đó có mệnh đề sai ý `digest ⊳ b.len() <= 127usize`. **Kết luận: không đề xuất đổi E0902 cho
   R3-a.** Cờ đo giữ lại để tái lập, không dùng để sinh mã.
2. **Check nhắc biến cục bộ** (64/103 ở examples). Đa số là chỉ số vòng lặp. Suy ngược Fourier–Motzkin
   sinh 5 ứng viên ở examples nhưng chưa cái nào được nhận ở strict. Hướng tiếp: suy ngược có xét bất
   biến vòng lặp (dùng zone đã tính ở đầu vòng thay vì hyps tại điểm check).
3. **Mệnh đề in ra còn thừa.** Ví dụ `start <= 18446744073709551614usize` hay vế
   `b.len() - start <= 18446744073709551613usize`. Cần bước rút gọn: bỏ mệnh đề bị mệnh đề khác hoặc
   miền của kiểu suy ra. **CHƯA KIỂM** ảnh hưởng tới số check.
4. **Lỗi chèn của công cụ (đã sửa).** Bản đầu chèn `⊳` trước tập hiệu ứng `! {div}` thay vì trước thân
   hàm, sinh E0101 (`exit_nested_call::middle`); và đặt tên module sai cho tệp có tên bắt đầu bằng chữ
   số (`m_142_…`). Cả hai đã sửa; sau sửa, `middle ⊳ x <= 4294967291u32` chèn được nhưng không giảm
   check (2 → 2). Bản thứ ba còn bỏ sót hàm generic `ƒ f<'a>(` và hàm có biến thể `↓` (phải chèn `⊳`
   trước `↓`); sửa xong thì `arr`, `obj` được nhận (số ở §3.1 là sau khi sửa).

## 5. Đánh giá và đề xuất

- R3-a chế độ strict an toàn, lợi ích vừa phải: −7% check trên examples (103 → 96). Chế độ lỏng tới −16%
  (103 → 87) nhưng có thể làm chương trình đúng dừng oan, nên loại.
- **Cộng R9 §1** (sự kiện chia hằng, `--div`), ĐÃ KIỂM trên examples: strict 103 → 101 (R9) → **94**
  (thêm R3-a), cùng 5 mệnh đề như không có R9; hai cái cộng dồn, không cản nhau.
- Hướng đáng làm tiếp, theo thứ tự: (a) suy ngược theo bất biến vòng lặp, vì 64/103 check nhắc biến cục
  bộ và đó là phần lớn nhất chưa chạm tới; (b) rút gọn mệnh đề cho dễ đọc. Không theo hướng đổi E0902.
- Không đề xuất đưa công cụ vào `gritc` lúc này: nó là thước đo, không phải tính năng. Nếu sau này đưa
  vào, chỉ đưa chế độ strict, và vẫn cần anh Giang duyệt vì nó thêm `⊳` (đổi giao diện hàm).

## 6. Tái lập

```
cargo build --release -p gt-invcheck --example r3a_infer
target/release/examples/r3a_infer examples/*/src --strict --v
target/release/examples/r3a_infer examples/*/src --v
target/release/examples/r3a_infer $(ls -d tests/pass/*.gt) --strict
target/release/examples/r3a_infer examples/*/src --strict --div          # cộng R9 §1
target/release/examples/r3a_infer examples/*/src --unique-pre           # cờ đo E0902
```

`--out=DIR` ghi mã đã chú thích ra thư mục để đọc lại.

## 7. Lượt 2 (2026-12-17): vì sao 64 check "nhắc biến cục bộ" chưa được suy

### 7.1 Phân loại (ĐÃ KIỂM, `GT_R3A_WHY=1` in đích, biến bị khử và phép chiếu FM cho từng ca)

- Phần lớn là tràn số của bộ đếm hoặc `chỉ số + hằng`, nhân chữ số hex với giá trị trả về từ hàm khác
  (cần suy hậu điều kiện, không phải tiền điều kiện), và `fuel > 0`.
- Một nhóm là check chỉ số mà giả thiết của nghĩa vụ không chứa quan hệ nào với tham số: `hyps_for` chỉ
  lấy biến của đích và các sự kiện nối bắc cầu với chúng, nên ràng buộc zone giữa biến cục bộ và tham số
  bị bỏ, phép chiếu lên tham số ra rỗng.
- Một check là lỗi phân tích thật, không phải giới hạn của suy ngược: ghi chỉ số qua `&![T]` bị giữ oan
  (R9 §2, xem `R9_SURVEY_KEPT_CHECKS.md` §8).

### 7.2 Thí nghiệm `--params` (cờ nghiên cứu `gt_oblig::analysis::set_abduct_params`, mặc định tắt)

Khi bật, `hyps_for` thêm biến tham số `a` và độ dài `LEN_BASE + a` của mọi tham số có kiểu, nên giả
thiết mang cả bất đẳng thức zone nối biến của đích với tham số. Công cụ chỉ dùng lượt này để SINH ứng
viên; đo và nhận vẫn dùng phân tích mặc định, nên cờ không đổi tính đúng của phép đo.

| `examples/*/src --strict` | ứng viên suy được | không in được | kết quả |
|---|---|---|---|
| mặc định | 5 | 63 | 103 → 96 |
| `--dwl` | | | 102 → 95 |
| `--dwl --params` | 47 | 21 | 102 → 95 (7 mệnh đề tách) |
| `--dwl --div --params` | | | 100 → 93 |

Ứng viên quan hệ đúng đã xuất hiện, ví dụ `merge_runs`: `hi <= src.len()`, `dst.len() <= src.len()`.
Nhưng chúng bị loại vì E0902: hàm gọi (`pass`, `sort`) chưa chứng minh được tiền điều kiện mới đó.

### 7.3 Kết luận

Rào cản chính đã đổi: không còn là bất biến vòng lặp mà là **liên thủ tục**. Muốn nhận `merge_runs` phải
suy tiền điều kiện lan ngược lên chuỗi gọi (`sort` → `pass` → `merge_runs`), lặp tới điểm bất động trên
đồ thị gọi, và dừng ở hàm công khai (không được thêm `⊳` cho API) hoặc ở chỗ hàm gọi tự chứng minh được.
Đây là hướng R3-b đề xuất tiếp. Tái lập:

```
target/release/examples/r3a_infer examples/*/src --strict --dwl --params --v
GT_R3A_WHY=1 target/release/examples/r3a_infer examples/*/src --strict --dwl
```

## 8. R3-b (2026-12-17): suy theo chuỗi gọi

`r3a_infer --chain=N`: khi một mệnh đề cho hàm `f` bị `--strict` bác vì điểm gọi trong `g` không chứng minh
được, công cụ chạy lại với `--unique-pre` (+ `--params`), suy ngược ứng viên `⊳` cho `g` từ chính nghĩa vụ
`Pre` đó, và lặp lên tối đa N tầng (ngân sách 24 lần chạy, tránh vòng). Mệnh đề nhận theo chuỗi có hậu tố
`[chuỗi]`.

Kết quả `--strict --dwl --params --chain=3` trên `examples`: **không nhận thêm mệnh đề nào** (json 50 → 43
như trước; sha256, stats, wc, wordfreq không đổi), 1 phút 41 giây. Nhiều ứng viên suy ra bị suy biến (vd
`b.len() <= 0usize`), và một số bị bên gọi bác đúng bằng E0901.

Đọc tay chuỗi msort (`main → sort → pass → merge_runs`) cho thấy rào cản không nằm ở suy ngược mà ở
phân tích cục bộ: hợp đồng lý tưởng chỉ chứng minh được ở `pass → merge_runs` sau ba bản sửa R9 §3, §3b,
§5 (xem `R9_SURVEY_KEPT_CHECKS.md` §9); `main → sort` cần bằng nhau độ dài hai `Vec` sau `push` song song,
M7 chưa theo dõi được. Đề xuất: giữ `--chain` làm công cụ đo; ưu tiên trước là R9 §5 rồi theo dõi độ dài `Vec`.

## 9. R3-b đo lại sau R9 §6–§8 (ĐÃ KIỂM, 2026-12-20)

§8 dự đoán chuỗi msort chỉ nhận được khi M7 theo dõi độ dài `Vec`. R9 §6 (`--vec`) và §6b (`--joiniv`) đã
có, nên đo lại cùng lệnh `--strict --dwl --params --chain=3` trên `examples`:

| cờ thêm | Assert (5 đơn vị) | mệnh đề nhận | wordfreq |
|---|---|---|---|
| không | 102 → 95 | 7 | không đổi |
| `--vec` | (wordfreq 20 → 20) | | không nhận |
| `--vec --joiniv` | (wordfreq 17 → 15) | | 3 |
| `--sum --sub --fold --vec --joiniv` | (wordfreq 17 → 13) | | 4 |
| `--sum --sub --fold --vec --joiniv --lincomp --retsum` | **84 → 73** | 11 | 4 |

Mệnh đề nhận thêm ở wordfreq (cả ba tầng của chuỗi, đúng hợp đồng lý tưởng đã đọc tay ở §8):
`msort::merge_runs ⊳ dst.len() <= src.len()`, `msort::pass ⊳ dst.len() <= src.len()` [chuỗi],
`msort::sort ⊳ a.len() <= b.len() ∧ b.len() <= a.len()` [chuỗi], và `msort::merge_runs ⊳ hi <= src.len()`
(cái cuối cần thêm §3/§3b/§5). json nhận đúng 7 mệnh đề như trước (38 → 31 với các cờ).

- Kết luận: rào cản của R3-b ở msort đúng là độ dài `Vec`; `--vec` một mình chưa đủ, cần cả siết zone ở
  join (`--joiniv`). Với mọi cờ nghiên cứu, R3-a/b strict bỏ thêm 11 check trên examples (−13%).
- Còn lại chủ yếu là sha256 (`compress`, `copy_tail`, `put_length`, `digest` có tham số `&!`, bị E0902 như §4
  mục 1) và `load_be`: cần R3-a chấp nhận được tiền điều kiện trên hàm có `&!` mà vẫn strict.
- Vẫn là công cụ đo (chèn `⊳` vào bản chép); đưa vào `gritc` cần anh Giang duyệt vì đổi giao diện hàm.
