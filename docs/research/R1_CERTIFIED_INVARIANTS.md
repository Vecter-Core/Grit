# R1 — Bất biến M7 được chứng nhận (đưa bộ phân tích ra khỏi TCB của việc xoá check)

Trạng thái: **mẫu thử nghiên cứu, đạt tiêu chí** (crate `crates/gt-invcheck`, chưa nằm trên đường biên dịch).

## 1. Vấn đề

M7 xoá một `Assert` khi chứng minh được nó. Kernel (`gt-kernel`) kiểm chứng chỉ Farkas cho `giả thiết ⇒ mục tiêu`, nhưng **giả thiết**
lấy từ điểm cố định của `crates/gt-oblig/src/analysis.rs` (khoảng + zone + sự kiện tuyến tính). Nếu bộ phân tích sai (mở rộng/thu hẹp sai,
quên một phép gán...), kernel vẫn chấp nhận và check bị xoá sai. Đó là lý do có 60–69 đột biến "nguy hiểm" và `--checks=proven` còn thử nghiệm.

## 2. Ý tưởng

Kiểm kết quả thay vì kiểm bộ phân tích (result checking; Besson–Jensen–Pichardie, *Proof-carrying code from certified abstract interpretation
and fixpoint compression*, TCS 2006; Necula PCC 1997; tinh thần translation validation của Tristan–Leroy). Bộ phân tích trở thành
**bộ sinh ứng viên không tin cậy**; một bộ kiểm nhỏ chỉ nhận những bất biến mà chính nó chứng minh là quy nạp bằng kernel.

Thuật toán:
1. **Ứng viên.** `DomainQuery::block_candidates(bb)` (thêm vào `analysis.rs`, KHÔNG tin) xuất trạng thái điểm cố định ở đầu khối thành mệnh đề
   tuyến tính: cận khoảng hữu hạn, cận zone `x − y ≤ c`, sự kiện tuyến tính.
2. **Điểm cắt.** `bb0` và mọi khối tới được có ≥ 2 cạnh vào tới được. Mỗi điểm cắt mở một **vùng**: cây khối một-tiền-bối bắt đầu từ nó.
   Mọi chu trình đi qua ít nhất một điểm cắt (khối đầu vòng lặp có ≥ 2 cạnh vào).
3. **Thực thi ký hiệu SSA** trên mỗi vùng: mỗi local nguyên/logic/lát (không bị mượn địa chỉ) có biến phiên bản; câu lệnh không hiểu ⇒ QUÊN
   (biến mới chỉ có cận kiểu). Phép toán có kiểm tràn chỉ được coi là chính xác sau khi đường đi đã qua `assert(!tràn)`.
4. **Houdini** (Flanagan–Leino, FME 2001): lặp, bỏ mọi ứng viên mà kernel không chứng minh được từ (giả thiết điểm cắt đầu vùng ∧ ràng buộc đường đi),
   tới điểm bất động. Cạnh vào hàm dùng trạng thái tuỳ ý + giả thiết cạnh vào (§4). Worklist theo RPO, bỏ ngay: thứ tự không đổi kết quả
   (tập quy nạp lớn nhất không bao giờ bị bỏ), và chỉ vùng có điểm cắt đầu vừa đổi cần duyệt lại ⇒ code không vòng lặp chỉ cần một lượt.
5. **Lượt cuối:** mỗi `Assert` được xác nhận nếu kernel chứng minh điều kiện của nó từ bất biến quy nạp cuối cùng ∧ ràng buộc đường đi.
6. Mọi kéo theo đều qua `gt_kernel::find_cert` (ngoài TCB) rồi `gt_kernel::check` (TCB). Có cắt tỉa giả thiết không liên quan (chỉ làm yếu).
   Hết ngân sách ⇒ bỏ MỌI ứng viên (fail-closed).

## 3. Lập luận đúng đắn (SUY LUẬN, chưa cơ giới hoá)

Gọi P là chương trình còn đủ mọi `Assert`. (i) Bất biến cuối cùng I đúng ở mọi lần tới điểm cắt trong mọi thực thi của P: quy nạp theo số
lần qua điểm cắt — cạnh vào do kiểm cạnh vào, mỗi vùng bảo toàn I vì mọi mệnh đề còn lại đã được kernel chứng minh trên mọi đường của vùng.
(ii) Vì vậy mọi `Assert` được xác nhận không bao giờ thất bại trong P. (iii) Xoá các `Assert` đó không đổi hành vi: xét thực thi đầu tiên mà P
và P' (đã xoá) khác nhau — trước đó chúng trùng, nên điểm khác nhau phải là một `Assert` bị xoá thất bại trong P, mâu thuẫn (ii).
Lưu ý: (i) dùng ràng buộc đường đi có "đã qua assert tràn", nên lập luận đúng cho P chứ không cho P'; (iii) chuyển sang P'.

## 4. Cơ sở tin cậy của bộ kiểm (phải giữ đúng nếu đưa vào TCB)

- Kernel Farkas (`gt_kernel::check`) — đã có trong TCB.
- `gt-invcheck` (~1000 dòng) — mã mới vào TCB thay cho ~3000 dòng `analysis.rs`.
- Giả định về MIR: con trỏ tới một local chỉ sinh bằng `Rvalue::Ref` lên chính local đó (không qua `Deref`); local không bị mượn chỉ đổi qua
  gán toàn bộ, `StorageLive/Dead`, `Wipe`, đích của `Call`. Độ dài `Subslice` = `to − from` sau assert phạm vi.
- `⊳` (tiền điều kiện) của hàm trong `assume_pre` là GIẢ THIẾT ở cạnh vào — cùng chính sách với M7. Độ đúng của nó dựa vào nghĩa vụ `Pre`
  ở nơi gọi, hiện vẫn do M7 + kernel xử lý (giả thiết từ `analysis.rs`). **Khoảng trống còn lại**: mở rộng bộ kiểm cho nghĩa vụ `Pre`
  ở nơi gọi (cùng cơ chế: mục tiêu là `⊳` của bên được gọi thay vì điều kiện `Assert`).
- `$prelude::[T0]::len` trả đúng độ dài lát.
- Ngữ nghĩa số học (bù hai, phạm vi kiểu) mã hoá trong `decode`/`in_range`.

## 5. Kết quả đo (ĐÃ KIỂM, VPS, bản build release)

Tái lập:
```
cargo build --release -p gt-invcheck --examples
target/release/examples/invbench tests/pass            # thêm --miss / --extra / --dump=<khoá thân>
GT_INVCHECK_PROGRAMS=3000 cargo test --release -p gt-invcheck --test oracle -- --test-threads=2 --nocapture
```

### 5.1 Trên `tests/pass` (543 tệp, 6922 thân)

| Phiên bản | check M7 xoá | bộ kiểm xác nhận | tỉ lệ | truy vấn kernel | bỏ cuộc |
|---|---|---|---|---|---|
| Lần đầu | 362 | 277 | 76,5% | 233.820 | 1 thân |
| + giả thiết `⊳` ở cạnh vào | 362 | 284 | 78,5% | 233.674 | 1 |
| + Houdini worklist RPO | 362 | 343 | 94,8% | 47.593 | 0 |
| + mô hình `len()` của prelude | 362 | **355** | **98,1%** | 47.554 | 0 |

Theo loại (bản cuối): cast_lossy 3/4, div_zero 5/5, index 82/83, other 0/1, overflow 234/238, overflow_neg 2/2, rem_zero 5/5, slice_range 24/24.

**Check bộ kiểm chứng minh mà M7 KHÔNG xoá: 104** (99 overflow, 5 index). Đã soát tay: chuỗi cộng dài mà M7 bỏ vì quá cỡ
(`V3_long_add_chain_250`, 95 check), check tràn lặp lại sau cùng check đã qua (`glir_recursive_ref_tree::make` bb8), code chết,
lát nạp từ trường (`ks ≔ n.kids`) và `xs.len() > 0 ⇒ xs[0]` trên lát `&!`. Không thấy dấu hiệu sai; oracle §5.2 là lưới chính.
Đây cũng là bằng chứng bộ kiểm có thể làm tăng độ chính xác của M7 (R9), không chỉ kiểm nó.

**7 check M7 xoá mà bộ kiểm chưa xác nhận** (bộ kiểm chỉ làm YẾU, nên đây là mất độ chính xác chứ không phải sai):
`265_linear_facts_keep_variant_provable::ends_with` (3: `s[off_ + i]` với `off_ = s.len() − p.len()` — cần quan hệ giữa hai độ dài),
`31_place_self_variant::lp` (other), `E0902_ok_field_fact_at_call_site::rewritten` (sự kiện trường — chưa mô hình trường),
`dead_inner_loop_cov::main` bb6, `f64_int_to_float_exact::main` (ép kiểu sang số thực), `v4_38c_copy_big::big_copies` bb16.

### 5.2 Oracle độ đúng (`crates/gt-invcheck/tests/oracle.rs`)

Chương trình ngẫu nhiên của bộ sinh nghĩa vụ M7 (`obgen`), 24 đầu vào biên/ngẫu nhiên mỗi chương trình. Bộ kiểm chạy trên MIR thô (như
trong đường biên dịch); thông dịch chạy MIR **tham chiếu**: mọi `Assert` còn nguyên và mọi hợp đồng được chèn kiểm lúc chạy (M7 với bộ giải
"không chứng minh gì"). Khẳng định: không `Assert` nào THẤT BẠI lúc chạy được bộ kiểm xác nhận. Biến thể đầu độc: mỗi cận ứng viên có thêm
một bản bị siết 1..5, thêm đẳng thức bịa `x = 0..2` — mô phỏng M7 sai.

| Lần chạy | chương trình | lần chạy | check thất bại gặp phải | check được xác nhận | xác nhận sai |
|---|---|---|---|---|---|
| Bản đầu, ứng viên M7 | 300 | 7.200 | 4.752 | 4.807 | **0** |
| Bản đầu, đầu độc | 300 | 7.200 | 4.752 | 4.813 | **0** |
| Bản đầu, ứng viên M7 | 3.000 | 72.000 | 49.115 | 48.116 | **0** |
| Bản cuối, ứng viên M7 | 3.000 | 72.000 | 50.306 | 50.610 | **0** |
| Bản cuối, đầu độc | 3.000 | 72.000 | 50.306 | 50.707 | **0** |

**Phát hiện quan trọng của oracle (2026-12-16):** lần chạy đầu của bản cuối dùng MIR thô (không chèn kiểm hợp đồng) và báo xác nhận sai ở
chương trình #402: `entry` gọi `h1(a0)` với `a0 = 0` vi phạm `⊳ p0 > 0`, rồi check `p0 % p0` trong `h1` thất bại — check mà bộ kiểm đã
xác nhận nhờ giả thiết `⊳`. Đây là đúng giới hạn đã ghi ở §4: giả thiết `⊳` ở cạnh vào chỉ đúng khi MỌI nơi gọi kiểm `⊳`. Với MIR tham
chiếu có kiểm hợp đồng ở nơi gọi, lỗi biến mất. Hệ quả cho tích hợp: không được tách bộ kiểm khỏi việc kiểm `Pre` ở nơi gọi — hoặc giữ
kiểm `Pre` lúc chạy, hoặc bộ kiểm phải chứng nhận cả nghĩa vụ `Pre`.

Biến thể đầu độc xác nhận NHIỀU hơn (50.707 so với 50.610) mà vẫn 0 sai: một số mệnh đề "bịa" tình cờ đúng và quy nạp. Nghĩa là tập ứng
viên của M7 chưa mạnh nhất; thêm ứng viên rẻ (đẳng thức hằng nhỏ) là hướng tăng độ chính xác an toàn vì bộ kiểm tự lọc.

## 6. Đề xuất tích hợp (CẦN CHỦ DỰ ÁN DUYỆT)

Phương án đề xuất, theo bậc:
1. **Chế độ kiểm chéo (không đổi hành vi):** `--checks=proven` chỉ xoá check khi CẢ M7 và `gt-invcheck` đồng ý; check M7 xoá mà bộ kiểm
   không xác nhận được giữ lại (hoặc báo ghi chú). Hiện mất 7/362 check xoá trên `tests/pass`.
2. **Đóng khoảng trống `Pre`** (§4) rồi đưa `gt-invcheck` vào TCB thay `analysis.rs` cho quyết định xoá; chạy lại khảo sát đột biến M7:
   kỳ vọng (SUY LUẬN) mọi đột biến nguy hiểm thành vô hại vì chỉ còn làm yếu ứng viên.
3. Sau đó mới cân nhắc `--checks=proven` mặc định.

Chi phí thời gian chưa tách riêng khỏi thời gian biên dịch (invbench 25–26 giây cho 543 tệp gồm cả biên dịch). CHƯA KIỂM: chi phí riêng.

## 7. Nhật ký
- 2026-12-15: mẫu thử, đo lần đầu 277/362; oracle 300 + 3000 chương trình 0 xác nhận sai.
- 2026-12-16: giả thiết `⊳`, Houdini worklist RPO, mô hình `len()` ⇒ 355/362; oracle chạy MIR có kiểm hợp đồng; 3000 chương trình × 2 biến thể, 0 sai.
