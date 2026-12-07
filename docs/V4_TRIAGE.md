# Phân loại báo cáo đọc chéo V4 (Gemini, 51 phát hiện) trên HEAD `fcf473f`

- Nguồn: `docs/TCB_CODE_AUDIT_GEMINI_V4.md` (lập trên `363d430`, 2026-12-06). Trang này kiểm từng mục trên HEAD `fcf473f` (nhánh `claude/cool-cray-hqha6n`), ngày 2026-12-07.
- Ràng buộc đã tuân thủ: không chạy `cargo`; không sửa mã hay test; mẫu tái hiện đặt ngoài repo tại `/tmp/claude-0/-home-user-Grit/c00c7d18-bec7-54bd-97bf-f3090442debd/scratchpad/v4/`.
- Binary dùng: `target/debug/gritc` (dựng 2026-12-04 23:26, commit không xác định, CŨ HƠN HEAD), `target/debug/rig` (cùng thời điểm). `target/release/gritc` (2026-12-03) bị kernel OOM-kill (exit 137) khi cổng đang chạy song song, nên không dùng làm bằng chứng. `opt-20`/`clang-20` có sẵn nhưng không cần dùng.
- Khác biệt mã từ `363d430` đến HEAD (`git diff --stat`): chỉ `crates/gt-mir/src/interp.rs` (+20/-1) và `crates/gt-glirgen/src/body.rs` (+80/-23). Mọi file khác được trích trong báo cáo V4 không đổi. Kết quả chạy bằng binary cũ; hai file đổi nêu trên CHƯA KIỂM với HEAD.
- Ghi chú về cách ghi: bảng này được viết một lần sau khi kiểm xong các nhóm (A, B, C, D) theo lô, không phải theo từng 5-10 mục như yêu cầu tăng dần.

## Tổng kết

| Nhóm | Số mục | ĐÚNG | SAI | PHÂN VÂN | CHƯA KIỂM |
|---|---|---|---|---|---|
| A (V4-01..07, soundness) | 7 | 7 | 0 | 0 | 0 |
| B (V4-08..18, cao) | 11 | 9 | 0 | 2 (V4-15, V4-16) | 0 |
| C (V4-19..37, trung bình/thấp) | 19 | 13 | 0 | 2 (V4-19, V4-22) | 4 (V4-23, V4-29, V4-35, V4-36) |
| D (V4-38..51, đọc chéo) | 14 | 13 | 0 | 0 | 1 (V4-49) |
| **Tổng** | **51** | **42** | **0** | **4** | **5** |

Ghi chú: "ĐÚNG" gồm cả mục chứng minh bằng chạy thật lẫn mục chứng minh bằng dòng mã trong HEAD (đánh dấu rõ trong cột Bằng chứng). Không có mục nào được kết luận SAI, nhưng V4-22 nghiêng SAI (xem danh sách PHÂN VÂN).

## Bảng chi tiết

Cột "Loại": S = soundness (chương trình sai được chấp nhận hoặc chạy UB); FN = false-negative của checker; OAN = báo oan fail-closed; TC = test/công cụ/oracle; VH = vận hành; DoS = hiệu năng/treo/sập. Mục TCB phòng thủ = lỗi trong bộ kiểm chứng trung gian (verifier/guard) không đạt được từ mã nguồn Grit hiện tại.

| Mã | Mức báo cáo | Kết luận | Bằng chứng | Loại | Đề xuất |
|---|---|---|---|---|---|
| V4-01 | Nghiêm trọng | ĐÚNG | `gritc check` xanh; `gritc run v4_01a.gt` (LLVM) thoát 0 và in `42`: đọc slot `local` đã ra khỏi phạm vi (UAF stack). v4_01b: `check` xanh, `build` ok; chỉ chứng minh checker chấp nhận chữ ký vi phạm, chưa có thân khai thác. | S | Opus quyết (contract region ADR-023, `crates/gt-types/src/validate.rs:163-243`); Sonnet viết test đỏ trước |
| V4-02 | Nghiêm trọng | ĐÚNG | `check` xanh; `build` ok; binary `v4_02a.bin` thoát **139 (SIGSEGV)**. Mã: `check/mod.rs:1151-1176`, `check/call.rs:609-624` (không xét `&` dùng chung ở lớp ngoài). | S | Sonnet viết test đỏ trước; Opus duyệt sửa D5 |
| V4-03 | Nghiêm trọng | ĐÚNG | `check` xanh; `build` ok; binary `v4_03.bin` thoát **139**. `gt-term/src/lib.rs:250-260` không xét `Drop` trong `const_cycles`. | S | Sonnet test đỏ trước (`gt-term`) |
| V4-04 | Nghiêm trọng | ĐÚNG | `check` xanh; `build` ok; binary `v4_04.bin` thoát **139** (`h.t.0(h)`). Mã: `codegen-llvm/src/lower.rs:2536-2588`: `divergent_wipes` chạy trước khi đọc `Callee::Value(o)` (dòng `operand(fx, o)` sau wipe). Đây là hồi quy V3-14c. | S | Sonnet test đỏ trước; Opus duyệt thứ tự wipe |
| V4-05 | Nghiêm trọng | ĐÚNG (phần soundness) | `take(k, k.v + 1u64)` xanh (`N0601` chỉ là ghi chú); `gritc run` in `85`: dùng `k` sau khi move không bị bắt. Mã: `gt-mir/src/build/expr.rs:721-740` (`is_read_only` coi `Path`/`Tuple`/`StructLit` là đọc). Phần báo oan `(k.v, (k, 1))` CHƯA KIỂM. | S/FN | Sonnet test đỏ trước |
| V4-06 | Nghiêm trọng | ĐÚNG | Biến thể tối thiểu: `⎇ false { ⟳ {} }` đỏ E0701 (đúng); `⎇ ¬true { ⟳ {} }` xanh; `⟳ false { ⟳ {} }` xanh; `⎇ false { _b ≔ s }` đỏ E0401 (đúng); `⎇ ¬true { _b ≔ s }` và `⟳ false { _c ≔ s }` xanh. Lỗ hổng nằm ở `build/expr.rs:208-213` (`cond_branch` gấp `¬literal`) và `:2127-2129` (`LoopKind::While` gấp `false`): FB-V3-32 mới sửa `if_into`, chưa sửa hai đường này. | FN | Sonnet test đỏ trước (E0401/E0701 cho `⎇ ¬true`, `⟳ false`); cập nhật FB-V3-32 |
| V4-07 | Nghiêm trọng | ĐÚNG (mã; TCB phòng thủ) | `verify.rs:546-564` chỉ kiểm chiều thuận (`Opd::Func` ⇒ arg0 của spawn); không có kiểm chiều ngược (grep `SPAWN`: không có chỗ nào bắt `call @gritrt_spawn` với arg0 không phải `Func`). Chưa đạt từ nguồn Grit: `gritc build -o x.gtmir` tạo ELF (không có đầu vào GLIR văn bản), `gt-glirgen/src/body.rs:1797` luôn phát arg0 là `fn`. | S (TCB phòng thủ) | Opus quyết (ranh giới TCB GLIR); Sonnet test đỏ bằng GLIR văn bản |
| V4-08 | Cao | ĐÚNG | `ƒ f<T>(x: T) ! ∅ { f(Option::Some(x)) }` với `ulimit -v 1572864`: `gritc check` bị SIGABRT (exit 134). Không có giới hạn độ sâu khi đa hình. | DoS | Sonnet test đỏ trước (`MAX_INSTANCE_DEPTH`) |
| V4-09 | Cao | ĐÚNG (mã; chưa chạy mẫu 5 KB) | `types/src/exhaust.rs:210-222`: `expanded` được `collect()` đầy đủ trước khi so `expanded.len() > *budget`. | DoS | Sonnet sửa thứ tự: đếm trước, cấp phát sau; test đỏ bằng mẫu Or-pattern lớn |
| V4-10 | Cao | ĐÚNG | `⊔ E<T: Copy> { A(T), B }` với `E::A(Owned::new(&a, 1i32))` xanh (`check`). Thiếu kiểm ràng buộc generic của biến thể (`check/call.rs:114-137`). | FN | Sonnet test đỏ trước (E0309) |
| V4-11 | Cao | ĐÚNG | Chạy thật (`gritc run` dạng thư mục gồm `std.gt`, `std_ord.gt`, `std_ord_int.gt`, `main.gt`): `"1"+0*65536+"e-655360"` → bit `4607182418800017408` (1.0; đúng là 0.0); `"0."+0*65535+"1e655360"` → cùng bit 1.0 (đúng là +inf); `"1"+0*66000+"e-655360"` → `9218868437227405312` (+inf; đúng là 0.0). Đối chứng `"1e-300"` trả `118622047889322841`. | S (kết quả sai im lặng, std) | Sonnet test đỏ trước (bão hoà `e` trong `lib/std/src/std.gt:987`) |
| V4-12 | Cao | ĐÚNG (mã; TCB phòng thủ) | `gt-guard/src/lib.rs:625-633` chỉ kiểm tên `llvm.*` của global; không kiểm `section`. Có đạt từ Grit hay không: CHƯA KIỂM (cần codegen phát section). | S (TCB phòng thủ) | Sonnet test đỏ trước (Guard G3); Opus duyệt |
| V4-13 | Cao | ĐÚNG (mã; TCB phòng thủ) | `gt-guard/src/lib.rs:716-727`: `text_poison_flag` bị bỏ qua khi `is_gep`; initializer của global không được quét. Đạt từ Grit hay không: CHƯA KIỂM. | S (TCB phòng thủ) | Sonnet test đỏ trước; Opus duyệt |
| V4-14 | Cao | ĐÚNG (mã; TCB phòng thủ) | `gt-guard/src/lib.rs:442-463` `fn_attr_violations` chỉ đọc `f.attributes(AttributeLoc::Function)`, không đọc thuộc tính trên call-site. | S (TCB phòng thủ) | Sonnet test đỏ trước; Opus duyệt |
| V4-15 | Cao | PHÂN VÂN | Mã `gt-guard/src/lib.rs:199-221` đúng là duyệt `get_first_use`/`get_operand` không kiểm `Option`, nhưng việc panic trên `llvm.experimental.noalias.scope.decl` cần chạy `gt-guard` (cargo) để kiểm. Không chạy được ở đây. | ICE/VH | Xem câu hỏi P-15 |
| V4-16 | Cao | PHÂN VÂN | Mẫu gốc `v4_20`/`v4_21` không có trong báo cáo. Mẫu tương tự (static có khởi tạo tràn) bị E0601 ở `check`, không tới được LLVM/GLIR. Mẫu gộp `BAD;` + `unused()` cho `0` ở cả LLVM và interpreter. | S (lệch vi phân) | Xem câu hỏi P-16 |
| V4-17 | Cao | ĐÚNG | `case "$f" in crates/*/tests/*)` khớp `crates/gt-types/src/tests/evil.rs` (kiểm bằng bash thật: `MATCH`). `tools/main_check.sh:18`. | TC | Sonnet sửa glob (không cho `/` khớp `*`) + test |
| V4-18 | Cao | ĐÚNG | `tools/unsafe_inventory.py` (`count_file`): `fn g() { unsafe { x() } }` sau raw-string `cr#"..."#` đếm **0**; `#[cfg_attr(all(), unsafe(no_mangle))]` đếm **0**. `strip()` làm hỏng chuỗi (`cr#"" world""`). | TC | Sonnet sửa tool + test |
| V4-19 | Trung bình–Cao | PHÂN VÂN | Báo cáo chỉ nêu 4 mẫu `v4_07a..d` (kết quả `S201`, 0 `S202`) mà không đưa mã nguồn. Không tái hiện được. | S (nếu đúng) | Xem câu hỏi P-19 |
| V4-20 | Trung bình–Cao | ĐÚNG (mã) | `tools/tsan_check.sh:24`: `races()` chỉ đếm `WARNING: ThreadSanitizer:`; `ERROR:`/`FATAL:` không được tính. | TC (fail-open) | Sonnet sửa + test |
| V4-21 | Trung bình | ĐÚNG (phần `|`); PHÂN VÂN (phần `-(1?)`) | `(true | false) ≔ b;` (edition 2): bản gốc `check` xanh; `gritc fmt --edition=2` ghi lại `true | false ≔ b;` (exit 0), và bản đã định dạng đỏ E0101. Mẫu `-(1?)` bản gốc đỏ E0321, nên không phải mẫu Ed2 hợp lệ như báo cáo nói. | TC/VH (fmt làm hỏng mã) | Sonnet test vòng khứ-hồi `fmt` |
| V4-22 | Trung bình | PHÂN VÂN (nghiêng SAI) | `s.consume(s.f)` với `self` theo giá trị đỏ E0401. `&self` (xanh) và `consume(self, 3u32)` (xanh) cho thấy phân biệt theo receiver chuyển quyền. Theo ngữ nghĩa trái-sang-phải (§3a), receiver được move trước khi đọc `s.f`, nên E0401 có thể ĐÚNG. | OAN? | Xem câu hỏi P-22 |
| V4-23 | Trung bình | CHƯA KIỂM | Mẫu `v4_13` không có trong báo cáo; mẫu tự dựng sai cú pháp `⋈` (E0101). Chỉ đọc mã `build/expr.rs:2298-2327`. | FN | Xem câu hỏi P-23 |
| V4-24 | Trung bình | ĐÚNG | Chạy thật: không gọi `place` → `m.insert(2,20)`, `m.get(&2)` trả `20`. Có 7 lần `m.place(0usize)` → `get(&2)` trả `None` (`-1`). `std.gt:1138` `place` là công khai. | S (kết quả sai im lặng, std) | Sonnet: đặt `place` riêng tư hoặc sửa invariant; test đỏ |
| V4-25 | Trung bình | ĐÚNG | `std::bn_mul_pow2(&!a, n)` (`std.gt:511-523`): lặp O(n/31) không dừng sớm. Chạy: `n = 10^8` → ~1 s cho phần lặp (tổng 3,3 s kể cả biên dịch); `n = 10^10` → quá 40 s (timeout). | DoS | Sonnet: dừng sớm khi dịch ≥ 1280 bit |
| V4-26 | Trung bình | ĐÚNG (mã) | `crates/rig/src/project.rs:232-234`: nếu đã có trong `self.seen` thì trả `Ok` ngay, trước khi kiểm `expect_name`. Chưa tái hiện trên `rig`. | FN (rig) | Sonnet sửa + test |
| V4-27 | Trung bình | ĐÚNG (mã) | `crates/gt-driver/src/verdict.rs:118`: `Some(c) => ProgramExit(clamp(c,1,255))`: mã crash dương > 255 (ví dụ `0x40000015`) bị kẹp thành 255 thay vì `Internal`. Chưa tái hiện. | VH | Sonnet sửa + test |
| V4-28 | Trung bình | ĐÚNG (mã) | `crates/gt-glirllvm/src/lib.rs:328-334` chỉ kiểm `get_function(&sym)`; tên `glir.g.*`, `glir.s.*`, `gt.attestation` không bị từ chối. Chưa tái hiện. | VH/TCB | Sonnet sửa + test |
| V4-29 | Trung bình | CHƯA KIỂM | `crates/gt-glir/src/interp.rs:468-482` `abs_path` đọc đúng; panic `abs[1..]` và ghi giả thành công chưa chạy được (cần `IoFixture::default()` qua cargo). | TC | Xem câu hỏi P-29 |
| V4-30 | Thấp–TB | ĐÚNG | `◈ f64_put_exp(&![u8;32], 0, i64::MIN)` và `◈ ci_rest_eq(s, 5, s)` từ mã người dùng: `check` xanh, `run` `abort overflow` (exit 70). Đều là hàm `◈` gọi được từ ngoài. | Lỗi biên (abort, không im lặng) | Sonnet: kiểm đầu vào hoặc giảm phạm vi công khai |
| V4-31 | Thấp | ĐÚNG (OAN) | `f(q, q)` với `q: &![i32;2]` và tham số `&[i32]` đỏ E0402 (`v4_31f`). Hai mượn chia sẻ từ một tham chiếu unique là hợp lệ trong Rust, nên đây là báo oan. Trái lại `f(&!r, &!r)` đỏ là đúng (xung đột thật). | OAN | Sonnet test đỏ trước (`unsize_of`) |
| V4-32 | Thấp | ĐÚNG (mã) | `crates/gt-driver/src/lsp.rs:25-42`: giới hạn độ dài từng dòng tiêu đề nhưng không giới hạn số dòng (vòng `loop`). | DoS (LSP cục bộ) | Sonnet thêm giới hạn số dòng |
| V4-33 | Thấp | ĐÚNG một phần | `rig add` với `[dependencies] # comment` trả exit 11 "khai báo hai lần" và hoàn nguyên `rig.toml` (an toàn). Lỗi thoát dấu `"` chưa kiểm. | OAN/VH | Sonnet sửa phân tích TOML + test |
| V4-34 | Thấp | ĐÚNG | `tools/fuzz_total.py:15`: `SRC_DIRS["check"] = ["crates/gt-driver/src"]`. | TC | Sonnet mở rộng danh sách |
| V4-35 | Thấp | CHƯA KIỂM | Chỉ đọc `crates/gt-glir/src/interp.rs:1141, 1375-1424`. Không chạy. | TC | Sonnet kiểm sau |
| V4-36 | Thấp | CHƯA KIỂM | Chỉ đọc `crates/gt-glirllvm/src/lib.rs:1322-1371`. Không chạy. | OAN | Sonnet kiểm sau |
| V4-37 | Trung bình (VH) | ĐÚNG | `rig check` trong 4 thư mục `capstone/solutions/{calc,csvstat,grep_lite,kvstore}`: cả 4 thoát **10**: `rig.lock không khớp: gói std đã đổi nội dung`. | VH | Sonnet chạy `rig lock` có chủ đích và kiểm lại cổng |
| V4-38 | Cao | ĐÚNG (mã; ảnh hưởng release CHƯA KIỂM) | `gt-layout/src/lib.rs:13-15, 22-23, 146-153`: `round_up` và `struct_layout` dùng số học không kiểm tràn; `Ty::Array` dùng `checked_mul` nhưng `round_up` sau đó không. Chạy `huge_tup.gt`: `check` xanh; `build` (debug) thoát 2 sau 0,05 s với `lệch DataLayout ... (18446744065119617025 vs 2305843000623759361)`. Bản release không chạy được (OOM). Cross-check LLVM chỉ có ở debug (`codegen-llvm/src/lower.rs:675`). | OAN (debug) / S? (release) | Sonnet test đỏ trước; Opus xác định ảnh hưởng release |
| V4-39 | Trung bình | ĐÚNG | Đo ở debug: `tree_16` 0,45 s; `tree_18` 1,37 s; `tree_20` 6,2 s (tăng ~4 lần mỗi +2 bậc). Mã: `gt-layout/src/lib.rs:94-161`, không memo. | DoS | Sonnet: memo theo `(DefId, args)` |
| V4-40 | Cao | ĐÚNG (mã; chưa đạt từ nguồn) | `verify.rs:378-384, 779-790`: `want` gom thành `{entry}`, từ chối 2 cạnh vào. Từ nguồn Grit `⎇ c { } ⇝ { }` chạy xanh, không ICE (không có phi nên không tới được). | FN/OAN (TCB phòng thủ) | Sonnet test đỏ trước bằng GLIR; Opus xem |
| V4-41 | Cao | ĐÚNG (mã) | `verify.rs:645-651` (`!ty.is_int() && *ty != Ty::Ptr`) cho mọi `CmpPred` trên `Ptr`; `interp.rs:1613-1620` từ chối các vị từ thứ tự. | FN (TCB phòng thủ, bất nhất) | Sonnet test đỏ trước |
| V4-42 | Trung bình | ĐÚNG (mã) | `verify.rs:608` `Term::Abort(_) => {}` không kiểm mã; `verify.rs:133-135` `size_ok` không kiểm giới hạn chỉ số mảng; `verify.rs:195-235` không kiểm va chạm tên `global`/`fn`. | FN (TCB phòng thủ) | Sonnet test đỏ trước |
| V4-43 | Trung bình | ĐÚNG (mã) | `verify.rs:488-495`: khối không tới được bỏ qua kiểm dominance; `has_void`/`size_ok` (`123-135`) đệ quy không giới hạn độ sâu. | FN/DoS (TCB phòng thủ) | Sonnet test đỏ trước |
| V4-44 | Cao | ĐÚNG | Bản port Python đúng logic `rename` (`tests/support/mod.rs:770-829`): `define i64 @f(i64 %a, i64 %b) { sub %a,%b }` và `sub %b,%a` cho cùng văn bản chuẩn hoá `%v1 = sub i64 %v2, %v3`. | TC (oracle mù) | Sonnet test đỏ trước (oracle phải phân biệt) |
| V4-45 | Cao | ĐÚNG (mã) | `irnorm.rs:777` và `:1018` cắt `, align N` rồi thay bằng căn lề ABI; `irnorm.rs:711-712`: GEP trên `%alloca` được coi là an toàn mà không theo dõi `%g`. | TC (đồng nhất sai) | Sonnet sửa oracle + test |
| V4-46 | Cao | ĐÚNG (mã) | `irnorm.rs:961-989` (`spill`): thay `load <T>` bằng `extractvalue` mà không so kiểu `T` với `fs[idx]`. Kiểm `opt-20` không chạy. | TC (đồng nhất sai + IR lỗi kiểu) | Sonnet sửa oracle |
| V4-47 | Cao | ĐÚNG (mã) | `irnorm.rs:1158-1177` (`alloca_rooted`) không kiểm biên, căn lề, cỡ; `:879-900` (`dead_slot`) không kiểm cỡ store so với alloca. | TC (xoá UB) | Sonnet sửa oracle |
| V4-48 | Cao | ĐÚNG (mã) | `irnorm.rs:1266-1331` (`sinkgep`): `emit` đệ quy đẩy `%next = gep ..., %p` trước `%p = phi` (vì `%next` nằm trong `used_here`). IR sai dominance/PHI; test sẽ hỏng lớn tiếng. | TC | Sonnet sửa thứ tự emit + test |
| V4-49 | Trung bình | CHƯA KIỂM | Báo cáo mô tả `switch`/`constbr` (`irnorm.rs:416-513`); chưa đọc chi tiết. | TC | Sonnet kiểm sau |
| V4-50 | Trung bình | ĐÚNG (mã, một phần) | `irnorm.rs:624`: `rest.rsplit_once(", ")` làm `val` = `"i32 %v1, 0"` cho `insertvalue ... i32 %v1, 0, 1`, sai trường. `zst` và `gep0` chưa chạy; `gep0` là làm yếu ngữ nghĩa một chiều (poison→giá trị, vẫn là tinh chỉnh hợp lệ), nên chỉ là lỗi nếu oracle yêu cầu tương đương hai chiều. | TC | Sonnet sửa `insert_chains` |
| V4-51 | Thấp–TB | ĐÚNG (mã) | `irnorm.rs:339-357` (`layout`) và `:364-367` (`leaf_size`) dùng `s * n`, `off.div_ceil(a)*a + s` không kiểm tràn; `alloca_order` (`:1376-1401`) kéo alloca động lên trước định nghĩa `%n`. Trong test debug là panic lớn tiếng. | TC | Sonnet dùng `checked_*` |

## Danh sách PHÂN VÂN và câu hỏi cho Sonnet

- **P-15 (V4-15):** Có panic thật không? Hãy chạy `gt-guard` (cargo, một lần, theo `CARGO_BUILD_JOBS=2`) trên IR có `@llvm.experimental.noalias.scope.decl(metadata !0)` và trên `@llvm.coro.id` trả `token`. Nếu panic, `gritc build` có thoát 101 thay vì `E1101` không? Đây là lỗi fail-closed hay là lỗi ICE?
- **P-16 (V4-16):** Đưa mã gốc `v4_20` (BAD; bị loại bỏ) và `v4_21` (`unused() { BAD }`). Mẫu tự dựng với khởi tạo tràn bị E0601 ở `check`. Cần mẫu hợp lệ qua `check` để đo lệch giữa LLVM và GLIR. Nếu lệch thật, đây là vi phạm soundness (khác backend).
- **P-19 (V4-19):** Đưa mã nguồn của `v4_07a..d` (4 đường vượt `S202`). Nếu `S201`/0 `S202` đúng, lỗ hổng secret là nghiêm trọng (S202 là bảo đảm bí mật). Cần xác nhận trên HEAD, không phải trên 363d430.
- **P-22 (V4-22):** Theo `docs/spec` §3a, khi receiver `self` theo giá trị được move trước khi đối số đọc `s.f`, có phải E0401 đúng không? Nếu đúng, V4-22 là SAI. Nếu contract muốn cho phép, cần bằng chứng từ spec.
- **P-23 (V4-23):** Đưa mẫu `v4_13` (vòng lồng trong `⋈ a..=b` ghi đè `pending_loop`). Cú pháp `⋈` của mẫu tự dựng sai (E0101), cần cú pháp đúng.
- **P-29 (V4-29):** Chạy `gt-glir` (cargo) để kiểm `abs_path` với `IoFixture::default()` (root rỗng): panic `abs[1..]` có xảy ra ở đường `gritrt_fs_open(".")` không? Xác định `IoFixture` có được dùng ngoài test không.

## Danh sách CHƯA KIỂM

- V4-23, V4-29, V4-35, V4-36, V4-49: chỉ đọc mã hoặc không có mẫu, chưa chạy.
- V4-05 (phần báo oan `(k.v, (k, 1))`), V4-07/V4-12/V4-13 (đạt được từ nguồn Grit hay không), V4-26, V4-27, V4-28, V4-09 (mẫu 5 KB) và V4-38 (ảnh hưởng bản release): đúng về mã, chưa tái hiện đầy đủ.
- Mọi kết quả chạy dùng `target/debug/gritc` cũ hơn HEAD; `gt-mir/src/interp.rs` và `gt-glirgen/src/body.rs` đã đổi sau `363d430` và CHƯA KIỂM trên HEAD.
- Không chạy cổng đầy đủ, không chạy `cargo`, không chạy lại `opt-20` trên IR của mục nào.

## 5 mục nghiêm trọng nhất (đã tái hiện)

1. **V4-02** (SOUNDNESS, UAF heap): `check` xanh, binary segfault (exit 139).
2. **V4-03** (SOUNDNESS, đệ quy `Drop`/const-cycle): `check` xanh, binary segfault (exit 139).
3. **V4-04** (SOUNDNESS, hồi quy V3-14c): `check` xanh, binary segfault (exit 139) khi gọi trường hàm qua `Secret`.
4. **V4-01a** (SOUNDNESS, UAF stack): `check` xanh, chạy in `42` từ biến ngoài phạm vi.
5. **V4-06** (FN, bỏ sót E0401/E0701): `⎇ ¬true` và `⟳ false` xanh trong khi `⎇ false` đỏ; bản sửa FB-V3-32 chưa phủ đủ.

Gần nhất: V4-05 (move bị bỏ qua, `85`), V4-11 (đọc số sai im lặng), V4-24 (HashMap mất khoá).
