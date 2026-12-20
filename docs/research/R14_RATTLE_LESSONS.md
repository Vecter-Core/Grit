# R14 — Grit học gì từ Rattle (Anthropic, 12/2026), lọc theo triết lý P1–P8

Lệnh anh Giang (2026-12-20): "đọc dự án ngôn ngữ Rattle … Grit có thể học bê cái gì … phải đúng triết lý của Grit".
Tài liệu này là **SUY LUẬN** (đọc tài liệu, so sánh thiết kế), trừ chỗ ghi ĐÃ KIỂM. Không có số đo nào về Rattle:
tôi không dựng Rattle (README: dựng từ nguồn mất nhiều giờ, cần Bazel).

**Nguồn đã đọc** (bản sparse của `github.com/anthropics/rattle`, nhánh mặc định, 2026-12-20): `README.md`, `AGENTS.md`,
`rattle/docs/GUIDE.md`, `rattle/docs/THREAT_MODEL.md`, `skills/rattle/SKILL.md`, `skills/rattle/references/errors.md`,
`skills/rattle/references/large.md`. Chưa đọc: `THREAT_MODEL_DETAILS.md`, `REFERENCE.md`, `BY_HAND.md`, mã nguồn.
Rattle dùng Apache-2.0; ở đây chỉ học ý tưởng, **không chép mã hay văn bản** (cùng quy tắc GRIT_PLAN §10 với Rust/Polonius).
Rattle ghi rõ: "research preview", không bảo trì, không nhận đóng góp, chưa kiểm toán an ninh.

## 1. Rattle là gì (tóm tắt từ nguồn)

- Ngôn ngữ giống Rust. Hàm có hợp đồng `requires`/`ensures` viết bằng AnTT (lý thuyết kiểu phụ thuộc, trợ lý chứng minh
  giống Agda). Hợp đồng không bao giờ chạy lúc chạy: người gọi phải chứng minh `requires`.
- Mọi phép có thể hỏng (`+ - * /`, `[i]`, `as`, phép dịch, số thực ra NaN) là một nghĩa vụ chứng minh; KHÔNG còn check lúc
  chạy. Lối thoát tường minh: `wrapping_add`, `MaybeNan`, `Simd`, và "Rust dialect" (an toàn nhưng có thể panic).
- Thuộc tính hàm: `#[total]` (không panic, dừng, không IO), `#[never_panics]`, `#[partial]`, `#[unconfined]`.
- Trình biên dịch tự sinh phần lớn chứng minh; phần còn lại là "goal mở", in kèm **các sự kiện được phép dùng** ở đó.
  Chứng minh tay nằm trong `proofs/`, đặc tả trong `specs/`; đặc tả không được phụ thuộc `proofs/`.
- Ngữ nghĩa định nghĩa trên MIR; backend O3 được chứng minh bảo toàn ngữ nghĩa xuống tới byte x86, trên một mô hình
  x86/Linux **được kiểm thử, không được chứng minh** khớp máy thật.
- TCB (THREAT_MODEL): kernel + elaborator + cache của AnTT ("chưa ai đọc kernel từng dòng"), front end (nguồn → MIR),
  định nghĩa ngữ nghĩa và hợp đồng thư viện chuẩn, mô hình máy, driver, tệp thực thi `rattle` (bootstrap), Bazel.
  **Không** tin borrow checker và bộ sinh chứng minh, vì AnTT kiểm đầu ra của chúng.
- Tự khai lỗ hổng: cache cũ của AnTT đã nhận mệnh đề sai; hợp đồng có thể nói ít hơn vẻ ngoài mà không cảnh báo;
  front end biên dịch sai một số chương trình; đợt kiểm toán bằng AI tìm ra hàng chục lỗi ở front end, FFI và hợp đồng.
- Có hai Agent Skill (`skills/rattle`, `skills/antt`) cho mô hình AI viết mã và chứng minh.

## 2. Đối chiếu nhanh

| Mặt | Rattle | Grit hiện nay |
|---|---|---|
| Ai chứng minh | người/AI viết chứng minh AnTT khi tactic không đủ | tự động hoàn toàn (M7 diễn giải trừu tượng, M8 biến thể); người viết không viết chứng minh |
| Check không chứng minh được | build ĐỎ | hạ thành check lúc chạy, abort có kiểm soát (mã 70); `N06xx` |
| Lỗi chắc chắn | (goal sai không chứng minh được) | đỏ lúc biên dịch: E0601/E0602/E0603/E0901 |
| Dừng | chỉ khi `#[total]` | mọi vòng lặp phải chứng minh dừng (D12), mặc định |
| Bộ kiểm tin cậy | kernel AnTT (lớn: kernel + elaborator + cache) | kernel Farkas nhỏ (`gt-kernel`), R1 kiểm lại việc M7 xoá check |
| Borrowck | không tin (AnTT kiểm) | tin; R2 chỉ thử vi sai bằng borrowck thứ hai |
| Backend | O3 tự viết, đã chứng minh | LLVM, nằm trong TCB (GRIT_PLAN §3.3 mục 3) |
| Hướng dẫn cho AI | Agent Skill có frontmatter, vòng làm việc, bảng "thấy → nguyên nhân → viết" | `docs/AI_GUIDE.md` (tự chứa, có giới hạn token, có test), `docs/AI_PITFALLS.md`; chưa có dạng Agent Skill |

## 3. Bài học NHẬN (khớp triết lý, không nới điều nào)

**B1. Bộ sinh không tin, bộ kiểm nhỏ thì tin (P2, P6).** Rattle không tin borrow checker và bộ sinh chứng minh vì đầu ra
của chúng đi qua AnTT. Đây đúng là hướng R1 (M7 không tin, `gt-invcheck` + kernel Farkas kiểm) và R8 (tìm hàm xếp hạng
không tin, kernel kiểm chứng chỉ). Bài học thêm: Rattle trả giá bằng một kernel lớn chưa ai đọc hết. Grit nên giữ kernel
NHỎ và đổi bộ phận lớn thành "sinh chứng chỉ + kiểm nhỏ", thay vì nhập một trợ lý chứng minh lớn. Ứng viên kế tiếp:
**R2-b**, borrowck xuất chứng chỉ (sự kiện loan/liveness kiểu Polonius) để một bộ kiểm nhỏ kiểm lại; khi đó borrowck rời TCB.

**B2. Phán quyết liệt kê đúng thứ nó dựa vào (P6).** Rattle in mọi tiên đề và ghi `NAME.verdict.axioms` sau mỗi lần
kiểm. Grit có `--json` với `verdict`, `checks`, `attestation` (băm gắn lần kiểm với IR, ADR-036). Đề xuất: phán quyết
xanh kèm danh sách những gì nó tin, đếm được: số check còn lại lúc chạy theo loại, các `#allow` kèm lý do, quy tắc vàng,
intrinsic trusted đã dùng (`docs/TCB_INTRINSICS.md`), chế độ `--checks`. Thêm trường vào JSON, không đổi phán quyết.

**B3. Một trang mô hình mối đe doạ (P6).** Rattle có `THREAT_MODEL.md` bốn phần: một bản build xanh bảo đảm gì; tin gì;
lỗ hổng đã biết; đã kiểm thử ra sao (kể cả câu "mỗi lần tìm đều thấy lỗi, nên hãy chờ thêm lỗi"). Grit có đủ nguyên
liệu nhưng rải rác: GRIT_PLAN §3.3, `KNOWN_LIMITATIONS.md`, `FIELD_BUGS.md`, `M7_DANGER_MUTANTS.md`, `SECURITY.md`
(13 dòng, chỉ là cách báo lỗi). Đề xuất: `docs/THREAT_MODEL.md` một trang theo bốn phần đó, chỉ trỏ tới nguồn, không
chép lại. Chỉ là tài liệu.

**B4. Goal mở in kèm sự kiện đã biết (P1: máy là độc giả).** Rattle in mỗi goal mở cùng các sự kiện được dùng ở đó, và
`?` in ra cái còn thiếu. Grit báo `N06xx` (check hạ xuống lúc chạy) nhưng AI không biết M7 đã biết gì ở chỗ đó, nên
không biết thêm điều kiện nào thì check biến mất. Đề xuất: `gritc check --json --explain-kept` in, cho mỗi check còn
giữ, khoảng/zone của các biến trong check tại điểm đó (dữ liệu đã có, `invbench --kept` đang in một phần). Không đổi
phán quyết; giúp AI viết `⊳` hoặc thêm điều kiện vòng lặp đúng chỗ.

**B5. Đánh dấu "không bao giờ abort" (P3, P4, P5).** Rattle có `#[never_panics]` và `#[total]`. Grit đã mạnh hơn ở dừng
(mọi vòng lặp phải chứng minh), nhưng `! ∅` không loại trừ abort: check không chứng minh được thì thành abort lúc chạy.
Đề xuất (đổi ngôn ngữ, CẦN anh Giang duyệt): một khai báo tuỳ chọn, ví dụ hiệu ứng `abort` được suy ra như `io`/`mem`,
hàm khai thiếu nó mà còn check lúc chạy thì ĐỎ (E0801). Tuỳ chọn nên không phá chương trình cũ; fail-closed vì
không chứng minh được thì đỏ chứ không âm thầm cho qua.
Đo (ĐÃ KIỂM, 2026-12-21, `tools/research/no_kept_checks.py`, `gritc check --checks=proven --json` trên 11 gói kiểm được không
cần `std`: 5 trong `examples/`, 6 trong `lib/`): 160/238 hàm (67 %) không còn check nào chưa chứng minh trong thân của chính nó. Số
gần đúng (tên hàm lấy bằng regex) và CHƯA tính hàm được gọi: một dấu "không abort" thật phải bắc cầu qua lời gọi, và cấp phát hết bộ
nhớ cũng abort. Các gói cần `std` (apps, rpn, sortlines, phần lớn `lib/`) chưa đo vì `rig` chưa truyền `--checks`/`--json`.

**B6. Hợp đồng nói ít hơn vẻ ngoài (P5).** Rattle cảnh báo: hợp đồng yếu vẫn chứng minh được; `requires` bất khả thì
chứng minh được mọi thứ; nên cố ý làm hỏng thân hàm và xem build có từ chối không. Ở Grit, `⊳` bất khả ít nguy hiểm hơn
(mỗi lời gọi chắc chắn sai thì E0901, không chứng minh được thì kiểm lúc chạy), nhưng một `⊲` hiển nhiên đúng (ví dụ
`result ≥ 0` trên số không dấu) được nhận im lặng. Đề xuất: cảnh báo (không đỏ) khi M7 chứng minh `⊲` mà không cần dùng
thân hàm, và khi `⊳` tự mâu thuẫn. Chỉ cảnh báo nên không ảnh hưởng tính sound.

**B7. Gói hướng dẫn thành Agent Skill (P1).** Skill của Rattle có: frontmatter `name`/`description` để công cụ tự nạp;
vòng làm việc có tiêu chí xong rõ ("xong khi build trả 0"); luật "không bao giờ qua bằng cách nới hợp đồng"; "chờ đợi
hai mươi lần chạy trở lên"; bảng "việc → chép từ ví dụ nào"; bảng lỗi "thấy → nguyên nhân → viết". `AI_GUIDE.md` của
Grit đã có phần lớn nội dung, nhưng chưa có dạng Skill, chưa có tiêu chí xong, chưa có bảng "chép từ đâu", chưa có bước
"cố ý gài lỗi để kiểm test". **Đã làm:** `.claude/skills/grit-write/SKILL.md` (ban đầu là bản nháp trong thư mục nghiên cứu; anh Giang đồng ý
chuyển vào chỗ chính thức ngày 2026-12-21). Nó chỉ trỏ tới `AI_GUIDE.md`/`AI_PITFALLS.md`/`STD_REFERENCE.md` (một nguồn
duy nhất, không chép lại) và thêm bốn phần còn thiếu.

**B8. Bản thường trước, bản nhanh sau; heuristic ra khỏi chứng minh (P4, P6).** `large.md` của Rattle: viết bản theo
sát đặc tả trước, bản nhanh dùng cùng hợp đồng; heuristic chỉ cần cận và dừng, kết quả của nó đi qua một hàm hẹp có
`requires` kiểm tính hợp lệ, hoặc kiểm lúc chạy rồi rơi về đường chậm. Grit đã làm vậy ở R1/R8 (bộ tìm không tin, kernel
kiểm). Đề xuất áp cho `lib/`: các hàm tối ưu (sắp xếp, băm) có bản tham chiếu đơn giản làm oracle trong test.

**B9. Kiểm toán đối kháng bằng AI, khác họ model (P2).** Rattle cho AI tấn công và kiểm toán gần hết thư mục compiler,
tìm ra hàng chục lỗi front end. Grit đã có `E_PROMPT_ATTACK.md`, đột biến, oracle; `DUYET_2026-11-23.md` tự nhận độc
lập yếu khi cùng họ model. Đề xuất: mỗi bộ phận trong TCB có một đợt kiểm toán đối kháng bởi model khác họ, kết quả
ghi như `FIELD_BUGS.md`. Không tự khởi động khi chưa có lệnh.

**B10. Cache cũ là lỗ hổng sound (P7).** Rattle đã nhận mệnh đề sai vì tệp kiểm cũ. Nếu Grit thêm biên dịch tăng dần,
khoá cache phải gồm mọi thứ ảnh hưởng phán quyết, kể cả các cờ phân tích (bài học trực tiếp từ R9: chính cờ `§6` đổi
phán quyết E0603). Test bắt buộc: đổi một cờ, phán quyết cũ không được dùng lại.

## 4. KHÔNG NHẬN (trái triết lý hoặc ngoài tầm), kèm lý do

- **Bản build không chứng minh** (`proved = False`, `rattle build --unproved`): trái P3. Grit không có và không nên có.
- **Bỏ hẳn check lúc chạy, mọi phép là nghĩa vụ phải chứng minh:** Rattle làm được vì AnTT kiểm mọi chứng minh. Ở Grit,
  bộ xoá check (M7) vẫn trong TCB cho tới khi R1 được đưa vào đường biên dịch, nên check lúc chạy chính là lớp fail-closed
  (P3, P5). Chỉ cân nhắc chế độ "mọi check phải chứng minh" theo từng hàm (B5), không đổi mặc định.
- **Trợ lý chứng minh kiểu phụ thuộc cho người viết:** Rattle phải tin kernel + elaborator + cache của AnTT. Với Grit đó
  là phình TCB (P6) và bắt AI viết chứng minh (Rattle tự nhận: "chờ hai mươi lần chạy trở lên"). Grit giữ hướng tự động
  + chứng chỉ nhỏ. Nếu sau này cần chứng minh tay, kernel phải nhỏ cỡ kernel Farkas.
- **Tiên đề tuỳ chọn, hợp đồng FFI là tiên đề:** Grit cấm FFI ở Phase 1 (D14). Khi mở FFI, học B2: in mọi tiên đề trong
  phán quyết.
- **Kiểu tuyến tính mặc định, `old`/`new` cho `&mut` trong hợp đồng:** đổi ngôn ngữ lớn, không gắn với tuyên bố an toàn
  hiện tại. `old`/`new` cho `&!` sẽ giải được E0902 nhưng chỉ kiểm tĩnh được, nên thuộc R3-b; ghi nhận, chưa đề xuất.
- **Backend O3 đã chứng minh, mô hình x86:** ngoài tầm. Grit tin LLVM (TCB mục 3); hướng dài hạn là R13 (tự host, DDC)
  và so vi sai thông dịch–LLVM đang có (`CODEGEN_DIFF_RESULTS.jsonl`), đúng cách Rattle kiểm backend bằng fuzz với
  bộ thông dịch MIR.

## 5. Thứ tự đề xuất

1. B7 (xong) và B3: chỉ tài liệu, không đổi hành vi.
2. B4 (`--explain-kept`) và B2 (phán quyết liệt kê thứ nó tin): thêm trường JSON, không đổi phán quyết.
3. B5 (`abort` tuỳ chọn): đo trước số hàm đủ điều kiện, rồi xin duyệt vì là đổi ngôn ngữ.
4. B1 → R2-b (borrowck xuất chứng chỉ): hướng nghiên cứu lớn, cùng loại với R1/R8.
5. B6, B9, B10: khi chạm tới phần liên quan.

Mỗi mục khi làm phải theo quy trình hiện có: test trước, đo thật, ghi ĐÃ KIỂM/SUY LUẬN, cổng đầy đủ xanh.
