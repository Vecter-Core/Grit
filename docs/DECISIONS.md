# DECISIONS (ADR ngắn: bối cảnh – quyết định – hệ quả)

## ADR-001 — Cấu trúc workspace & toolchain (M0)
- **Bối cảnh:** plan §6.1 yêu cầu workspace nhiều crate; M0 cấm viết compiler.
- **Quyết định:** `Cargo.toml` workspace gốc, `resolver = "3"`, edition 2024, `unsafe_code = forbid` và clippy `all = deny` ở mức workspace; `members = []` cho tới khi từng crate được tạo ở milestone của nó. Toolchain hiện tại: rustc/cargo 1.98.1.
- **Hệ quả:** không có crate "rỗng giả vờ chạy". Ngoại lệ FFI LLVM (M10) cần ADR riêng.

## ADR-002 — Bảng ký hiệu & đo token (M0) — trạng thái: CHƯA đóng băng chính thức
- **Bối cảnh:** plan §2.3/§6.2 yêu cầu đo token trước khi chốt. Môi trường không có tokenizer của Claude; dùng `tiktoken` (cl100k, o200k) làm **proxy** (`tools/measure_tokens.py`, 18 chương trình `tests/pass`). Giang chấp nhận proxy làm tham khảo (Q2).
- **Số đo (proxy, KHÔNG phải Claude):** mỗi ký hiệu canonical tốn 2–4 token. Trên toàn bộ mẫu ASCII alias tốn **nhiều hơn** canonical: +4,0% (cl100k), +6,1% (o200k). Nhưng 8/37 (cl100k) và 14/37 (o200k) ký hiệu riêng lẻ đắt hơn alias (chủ yếu ký hiệu hiếm `⎇ ⌥ ↦ ⏎ ⊏ ⊐ ⊠ ⊡ ⊔ ⊢ ⊳ ⊲`: 4 token so với 3).
- **Quyết định (Giang, Q2):** bỏ `⊤ ⊥`; hằng boolean là từ khoá ASCII `true`/`false` (không có dạng canonical riêng).
- **Quyết định (Giang, Q3):** quy trình duyệt ký hiệu M0★ từng ký hiệu một; bảng `docs/spec/symbols.md` **chưa đóng băng** cho tới khi Giang duyệt xong từng dòng M0★.
- **Quyết định (Giang, Q5):** `μ` là ký hiệu dành riêng — luôn là token `MUT`, không bao giờ gộp vào định danh (`μs` → `MUT`,`IDENT(s)`); không định danh nào chứa `μ`. Test: `tests/lexer/mu_split.*`, `docs/spec/semantics.md` §12.
- **Hệ quả:** nếu số đo Claude khác, chỉ đổi bảng ánh xạ lexer (alias↔canonical); AST không đổi vì thiết kế 1–1. Tên biến chứa `μ` (kể cả giữa chữ) không dùng được.

## ADR-003 — Khởi động lại repo từ M0 (M0)
- **Bối cảnh:** repo từng có seed cũ (P8k, cú pháp `▶ Δ ↻`, codegen ELF trực tiếp) mâu thuẫn plan.
- **Quyết định (Giang, Q1):** xoá sạch, không giữ tag/lịch sử. Lịch sử git đã được reset: hiện chỉ có commit `4c9b489 init: clean workspace for Grit`. Dự án bắt đầu hoàn toàn mới từ M0.
- **Hệ quả:** `break/continue` `⊠ ⊡` giờ chỉ là đề xuất M0★ độc lập, không còn "kế thừa" từ đâu.

## ADR-004 — Mã lỗi E0305 và E0310 (M0)
- **Quyết định (Giang, Q4):** `match` không đầy đủ = **E0305**; thiếu capability = **E0310**, đúng như `docs/spec/error_codes.md`.

## ADR-005 — Công việc hoãn sang AI khác (M0)
- **Quyết định (Giang, Q6):** hoãn `.github/workflows/TASK.md` (CI), `deny.toml.TASK.md`, `docs/errors/TASK.md`, `crates/TASK.md` (và các TASK.md thư mục rỗng). `tests/TASK.md` **không** hoãn: đã làm thật (`tools/check_expectations.py`, `tests/README.md`) và xoá.
- **Hệ quả:** M0 chỉ coi là xong khi Giang xác nhận; các việc hoãn được liệt kê trung thực ở `HISTORY.md`.

## ADR-006 — Duyệt 13 ký hiệu M0★ và bổ sung ký hiệu (M0, Giang 2026-10-05)
- **Quyết định:** duyệt cả 13 ký hiệu M0★. `*` (deref/nhân), `self`, `as` giữ ASCII; `self` là từ khoá cứng (E0101 khi dùng làm tên). Bổ sung: `≡`/`\type` (type alias), `□`/`\const`, `■`/`\static` (bất biến ở Phase 1 — đề xuất của agent, chờ xác nhận), `\extern` dành riêng (token `EXTERN`, E0101 nếu dùng). Lifetime dùng `'a` (ASCII-only), thay `@r` của bản nháp trước; lexer phân biệt `'a'` (char) và `'a` (lifetime) theo semantics §15.
- **Không dùng mã lỗi mới:** vi phạm từ khoá cứng/ký hiệu dành riêng gộp vào E0101.
- **Còn mở:** Q7 (where), Q8 (dấu kết thúc), Q9 (toán tử bit). Bảng ký hiệu chưa đóng băng.

## ADR-007 — Q7, Q8, Q9 và comment (M0, Giang 2026-10-05)
- **Q7:** ràng buộc trait inline `<T: A + B>`; dành riêng `\where` (token `KEYWORD_WHERE`, Phase 2); `for` từ khoá cứng ASCII; không dùng `|`.
- **Q8:** `;` tường minh kiểu Rust; hàm trả khác `()` mà khối kết thúc bằng `;` không có `⏎` → E0307; `block_stmt` không cần `;`.
- **Q9:** toán tử bit là hàm `band/bor/bxor/bnot/shl/shr` trong `lib/core` (M12), không có ký hiệu riêng.
- **Comment:** `//` bỏ qua (`LINE_COMMENT`); `///` giữ lại (`DOC_COMMENT`, gắn node kế tiếp, dùng ở Rig 8.F); `/* */` cấm ở Phase 1 (E0101).
- **Bổ sung vòng cuối (giữ mở, chờ duyệt):** Q10 for-in, Q11 while, Q12 never/kiểu hàm, Q13 con trỏ thô, Q14 điểm agent tự chọn. Từ khoá cứng nay gồm `self Self as for true false`.
- **Hệ quả:** lexer cần luật nhìn trước cho `'a'`/`'a`, sau `.` chỉ đọc chữ số, `/*` luôn là comment khối. Trên Windows tên file không phân biệt hoa/thường nên `tools/check_expectations.py` kiểm va chạm tên.

## ADR-008 — Q10–Q14 (M0, Giang 2026-10-05)
- **Q10:** for-in là `⟳ x in xs { }`; `in` là từ khoá cứng ASCII (khác `∈`/`\in`). Termination trên range/slice hữu hạn được suy tự động.
- **Q11:** `⟳ cond { }` là while dùng chung `⟳`; không cond = vô hạn (bắt buộc `div`); termination suy từ cond, `↓` tuỳ chọn và được xác minh nếu có.
- **Q12:** `#noreturn` chỉ cho intrinsic trusted trong `lib/core`; kiểu hàm tĩnh `ƒ(A) → R ! E`; kiểu never `!` thêm vào `prim`.
- **Q13:** con trỏ thô `*□ T` / `*μ T` (ASCII `*\const T` / `*\mut T`); dùng ngoài `⚠` → E1001 (không thêm E1002).
- **Q14:** duyệt mọi điểm agent tự chọn, ngoại trừ: range mở `a..`, `..b`, `..` có ở Phase 1 (slice index + pattern); đứng độc lập chưa có ngữ nghĩa (chờ iterator Phase 2).
- **Cách hiểu của agent (Giang xem lại nếu khác ý):**
  1. "Termination của while suy từ cond, không bắt buộc ↓" được hiểu là *bộ kiểm suy ra biến thể từ dạng mẫu (cond so sánh biến với cận + bước hằng)*; không suy ra được và không có `↓` → vẫn E0701.
     Lý do: D12/P3 (fail-closed). Hệ quả: test `E0701_loop_no_variant` được viết lại (vòng cũ `⟳ i < 10 { i ← i +% 1 }` nay suy ra được nên hợp lệ).
  2. `#noreturn` (khẳng định, chỉ intrinsic) và `→ !` (kiểu) cùng tồn tại: hàm Grit thường có thể trả `!` nếu compiler chứng minh mọi đường phân kỳ.
  3. Yêu cầu "semantics §7 / §Q12 / §Q13" được đặt ở §21 / §22 / §23 (vì §7 là Secret).
  4. Range mở độc lập bị từ chối bằng E0301 (mã chọn vì "sai kiểu / chưa có ngữ nghĩa"); không thêm mã mới.
- **Hệ quả cho lexer:** `!` phát BANG cho cả hiệu ứng lẫn kiểu never (parser phân biệt theo vị trí); `in` chỉ khớp nguyên từ (`index` vẫn là IDENT).

## ADR-009 — Phụ thuộc ngoài, fuzz harness và cách hiểu D15 của lexer (M1)
- **Phụ thuộc ngoài (TCB mở rộng, plan §3.3):** `unicode-ident` (XID_Start/XID_Continue, UAX #31), `unicode-normalization` (kiểm NFC; kéo theo `tinyvec`), `unicode-script` (script từng ký tự cho E1203).
  Cả ba đều là thư viện Unicode phổ biến, giấy phép MIT/Apache-2.0 (tinyvec: Zlib/Apache-2.0/MIT), chỉ dùng trong `gt-lexer`; `cargo audit` sạch (1290 advisory, 6 crate). Tự viết lại bảng Unicode là rủi ro lớn hơn dùng lại.
- **Cách hiểu D15 (Giang xem lại nếu khác ý):** (1) bidi (U+202A–202E, U+2066–2069, cộng LRM/RLM/ALM U+200E/200F/061C) cấm ở **mọi nơi** → E1201; (2) vô hình/zero-width/điều khiển/khoảng trắng lạ → E1202 ở **mọi nơi, kể cả trong chuỗi và comment** — plan nói "ngoài chuỗi/comment có chú giải" nhưng chưa định nghĩa "chú giải", nên chọn phương án chặt (fail-closed; muốn ký tự đó trong chuỗi thì dùng `\u{…}`);
  (3) BOM đầu file là E1202; (4) trộn bảng chữ (không kể Common/Inherited) trong một định danh/lifetime → E1203; (5) `µ` (U+00B5, MICRO SIGN) bị chặn E1203 vì trông giống `μ` dành riêng; (6) nguồn không NFC → E1204.
- **CRLF:** `\r\n` là xuống dòng; `\r` lẻ là E1202 (repo checkout trên Windows có thể là CRLF; thêm `.gitattributes` ép LF cho corpus).
- **Fuzz harness (`crates/gt-lexer/fuzz`):** crate riêng ngoài workspace, cần nightly + `cargo-fuzz`; macro `fuzz_target!` sinh mã `unsafe` nên crate này **không** `forbid(unsafe_code)` — ngoại lệ có chủ đích, không phát hành. Trên Windows cần thêm thư mục chứa `clang_rt.asan_dynamic-x86_64.dll` (MSVC) vào PATH.
- **Tên token** vẫn là tên tạm của tests/lexer/*.tokens; M1 đã dùng đúng các tên đó (xem `crates/gt-lexer/src/token.rs`), chờ Giang chốt.

## ADR-010 — Tên token chính thức (M1, Giang 2026-10-05)
- **Quyết định:** từ khoá dùng tiền tố `KW_` (`KW_FN KW_MUT KW_IF KW_ELSE KW_MATCH KW_BREAK KW_CONT KW_RET KW_STRUCT KW_ENUM KW_TRAIT KW_IMPL KW_MOD KW_USE KW_PUB KW_TYPE KW_CONST KW_STATIC KW_UNSAFE KW_EXTERN KW_WHERE KW_SELF_KW KW_SELF_TY KW_AS KW_FOR KW_IN KW_TRUE KW_FALSE`);
  ký hiệu: `ARROW FAT_ARROW WALRUS ASSIGN LOOP_SYM DEC PRE POST INV PROOF_SYM EMPTY_SET IMPLIES IN_SET FORALL EXISTS LEQ GEQ NEQ LAND LOR LNOT BORROW BORROW_MUT`;
  dấu câu: `SEMI COLON COMMA DOT DOTDOT DOTDOTEQ LBRACE RBRACE LPAREN RPAREN LBRACKET RBRACKET COLONCOLON HASH STAR SLASH PERCENT PLUS MINUS LT GT EQ_EQ`;
  đặc biệt: `LIFETIME DOC_COMMENT INT_LIT FLOAT_LIT STR_LIT CHAR_LIT IDENT EOF UNKNOWN`. Áp dụng ngay cho `gt-lexer`, `tests/lexer/*.tokens`, semantics, symbols, grammar.
- **Cách hiểu của agent (Giang xem lại nếu khác ý):**
  1. Danh sách có cả `KW_LOOP`/`KW_PROOF` lẫn `LOOP_SYM`/`PROOF_SYM` cho cùng `⟳`/`⊢`. Alias ASCII và canonical phải ra CÙNG một token (round-trip) nên chỉ dùng **một** tên cho mỗi khái niệm: giữ `LOOP_SYM`, `PROOF_SYM` (là cái có ghi ký hiệu); `KW_LOOP`, `KW_PROOF` **không được phát** (test `token_names.rs` ghi rõ).
  2. `KW_IN` xuất hiện hai lần trong danh sách — coi là một tên.
  3. Tên ngoài danh sách nhưng lexer cần, đặt theo cùng quy ước: `BANG` (`!`), `UNDERSCORE` (`_`), `PLUS_WRAP MINUS_WRAP STAR_WRAP PLUS_SAT MINUS_SAT STAR_SAT PLUS_CHK MINUS_CHK STAR_CHK` (toán tử số học `+% … *?`).
  4. `UNKNOWN` được phát cho mọi đoạn nguồn không hợp lệ ở tầng lexer (xem semantics §24); trước đây các trường hợp này chỉ có lỗi, không có token.
  5. Tên biến thể Rust (`TokenKind::KwMut`, `LoopSym`, `Walrus`…) đổi theo cho khớp.
- **Hệ quả:** ADR-002…ADR-009 còn nhắc tên tạm cũ (`MUT`, `KEYWORD_IN`…) — giữ nguyên làm lịch sử; tên đúng nằm ở đây và ở `token.rs`.
- **Xác nhận (Giang):** giữ `LOOP_SYM` và `PROOF_SYM`, bỏ `KW_LOOP`/`KW_PROOF` trùng. Nguyên tắc chung: **canonical Unicode và alias ASCII của cùng một ký hiệu luôn ra đúng một token duy nhất; không có token riêng cho từng dạng bề mặt.**

## ADR-011 — gt-diag: thiết kế diagnostics và schema JSON v1 (M2) — ĐÃ DUYỆT (Giang, 2026-10-05)
- **Quyết định:** `Diagnostic { code, level, message, file, span, span_label, labels, notes, suggestions }`; `Level` = `Error`(ĐỎ)/`Warn`(VÀNG)/`Note`(GHI CHÚ) **suy ra từ tiền tố mã** (D16) nên không thể mâu thuẫn; `Suggestion { message, applicability, edits }` với edit áp dụng nguyên tử; bộ gom `Diagnostics` sắp xếp tất định, bỏ trùng, giới hạn số lượng (ICE không bao giờ bị cắt), phán quyết exit 0/1/2 (D17) và `--deny-yellow`. JSON viết tay (khoá cố định, tất định), kiểm bằng `serde_json` chỉ ở **dev-dependency**; schema ở `docs/spec/diag_schema.json`.
- **Lệch khỏi đặc tả ban đầu của Giang (lý do kỹ thuật):**
  1. `suggestions: Vec<Edit>` → `Vec<Suggestion>` (mỗi gợi ý = message + nhiều edit nguyên tử + `applicability`). Một bản sửa thường cần nhiều edit đi cùng nhau, và AI/LSP cần biết gợi ý nào được phép tự áp dụng (fail-closed: `maybe-incorrect` không bao giờ tự áp dụng).
  2. Thêm `labels` (nhãn phụ) và `notes`. Borrow checker (E04xx) cần "đã move ở đây / dùng ở đây" — nếu thiếu, thêm sau là đổi schema.
  3. `level` không phải trường độc lập mà suy ra từ code (vẫn có trong JSON cho bên tiêu thụ).
  4. "Màu" chỉ là tuỳ chọn `RenderOptions.color` (mặc định tắt) vì output tất định (D9); bật màu chỉ thêm mã ANSI, bỏ ANSI ra thì y hệt bản thuần (có test).
- **Về "schema ổn định ngay từ đầu":** chưa có AST/parser nên chưa thể đảm bảo tuyệt đối. Quy tắc tương thích ghi trong schema: cùng `schema_version` chỉ được THÊM trường (bên tiêu thụ bỏ qua trường lạ); đổi tên/xoá/đổi kiểu = tăng version. Các điểm còn có thể đổi trước khi đóng băng: nhãn/edit nhiều tệp (M3), cách biểu diễn vị trí cho LSP (hiện: offset byte + dòng/cột theo Unicode scalar; LSP đổi sang UTF-16 từ nguồn).
- **Không làm (YAGNI):** tiêu đề/giải thích mã lỗi trong registry (để `gritc explain` ở M-sau), chuyển `LexError` → `Diagnostic` (thuộc `gt-parser`, nơi lexer và diag gặp nhau).
- **QUY TẮC TƯƠNG THÍCH SCHEMA (đã duyệt, nguyên văn):** cùng `schema_version` chỉ được **thêm** trường; đổi tên/xoá/đổi kiểu một trường thì **tăng version**. Bên tiêu thụ (LSP M13, giao thức AI 8.E) phải bỏ qua trường lạ. Giang xác nhận "ổn định tuyệt đối" là hứa quá; quy tắc trên thay thế.
- **Đã duyệt cả bốn điểm lệch:** `Suggestion` có `applicability`, `labels`/`notes`, `level` suy từ tiền tố mã, màu tắt mặc định.
- **Adapter `LexError → Diagnostic`:** đặt ở `gt-parser`. Khi có consumer thứ hai cần lỗi lexer mà không qua parser thì chuyển adapter ra chỗ dùng chung, kèm ADR.
- **Thứ tự tất định (D19):** sắp theo (tệp, offset bắt đầu, offset kết thúc, mã, thông điệp) — chặt hơn yêu cầu (tệp, offset bắt đầu, mã) để các lỗi cùng vị trí/mã cũng có thứ tự cố định; có test hoán vị mọi thứ tự đầu vào.

## ADR-012 — Comment `//` là trivia, không bị lexer bỏ (M1 sửa, M2)
- **Bối cảnh:** plan nói lexer "bỏ qua" `//` và không đưa vào AST. Nhưng gt-fmt (thư viện, M2) in lại từ AST sẽ **xoá mọi comment của người dùng**. Kiểm tra gt-lexer M1: `//` bị bỏ hẳn (`self.pos = line_end`, không phát gì) — đúng như Giang lo.
- **Quyết định:** lexer giữ comment trong **bảng riêng** `LexOutput.trivia: Vec<Trivia { kind: LineComment, text (nguyên văn gồm `//`, không CR/LF), span, own_line }>`, theo thứ tự nguồn. Doc comment `///` vẫn là token `DOC_COMMENT` (gắn vào node AST).
- **Lệch nhẹ so với đề nghị ("phát LINE_COMMENT trong luồng token"):** dùng bảng riêng thay vì token nội tuyến. Lý do: (1) parser không phải lọc comment ở mọi vị trí (một comment chen giữa biểu thức sẽ làm mọi production phải biết bỏ qua); (2) `tests/lexer/*.tokens` và mọi test token không đổi; (3) thông tin vẫn đầy đủ vì có span, gt-fmt ghép lại theo vị trí. Nếu sau này cần token nội tuyến (vd LSP semantic tokens) thì dựng từ hai nguồn là được.
- **`own_line`:** lexer tính sẵn "đứng một mình trên dòng" (chỉ có khoảng trắng phía trước) vs "cuối dòng", vì đó là thông tin gt-fmt cần và lexer có sẵn rẻ.
- **Quy tắc gắn comment của gt-fmt (chi tiết ở KNOWN_LIMITATIONS):** comment `own_line` gắn vào item/câu lệnh KẾ TIẾP; comment cuối dòng gắn vào câu lệnh/item đứng TRƯỚC trên cùng dòng. **Nguyên tắc chặn cứng: nếu gt-fmt không gắn được một comment thì nó TỪ CHỐI định dạng (báo lỗi), không bao giờ xoá comment.**
- **Test:** `crates/gt-lexer/tests/trivia.rs` (viết trước, đỏ, rồi xanh): nguyên văn, `own_line`, `////`, CRLF, cuối tệp không xuống dòng, `//` trong chuỗi không phải comment, `///` không phải trivia, thứ tự/không chồng token, và **mọi dòng có `//` trong corpus cho đúng một mục (trivia hoặc DOC_COMMENT)**. Fuzz target và test độ bền kiểm cả trivia.

## ADR-013 — gt-ast: cây Box + NodeId dày đặc (M2)
- **Bối cảnh:** AST chỉ định nghĩa kiểu, mỗi node cần `Span` và `NodeId` ổn định để các pass sau (types, borrowck, effects) gắn bảng kết quả theo `NodeId`.
- **Phương án:** (A) cây `Box` + `NodeId` là trường thường; (B) arena `Vec<Node>` với `NodeId` là chỉ số.
  - (A): khớp mẫu và viết parser đệ quy/Pratt tự nhiên; `Debug`/`Eq`/`Clone` derive cấu trúc, so sánh hai AST (round-trip alias↔canonical) là `==`; không có handle treo/arena sai. Nhược: con trỏ rải rác, không có liên kết cha sẵn (pass nào cần thì dựng bảng cha theo NodeId).
  - (B): bộ nhớ liền, bảng cha/phụ rẻ. Nhược: mọi truy cập đi qua arena (`ast.expr(id)`), khớp mẫu dài dòng, rủi ro dùng NodeId của arena khác; lợi ích không đáng vì M5 hạ xuống HIR/MIR (CFG, place) — đó mới là nơi cần cấu trúc phẳng.
- **Chọn (A).** `NodeId(u32)` cấp **tuần tự từ 0, không lỗ** bởi `NodeIdGen` của parser, theo thứ tự dựng node tất định (D9): cùng nguồn → cùng cây → cùng NodeId. Bảng kết quả của pass sau dùng `Vec<T>` chỉ mục `NodeId::index()`. `NodeIdGen::next` trả `Option` (hết u32 → `None`, không panic, không tràn lặng lẽ).
- **Giới hạn đã biết:** NodeId duy nhất **trong một tệp** và ổn định cho cùng nguồn, **không** ổn định qua chỉnh sửa (LSP tăng dần M13 phải parse lại và ánh xạ lại; cần `(FileId, NodeId)` từ M3 khi nhiều tệp).
- **AST không biết dạng bề mặt:** `gt-ast` chỉ phụ thuộc `gt-span` (không có `gt-lexer`), không có kiểu token/alias; test khoá điều này (đọc `Cargo.toml` và mã nguồn). Số literal giữ văn bản nguyên văn (suffix nằm trong đó).
- **Quy ước "node":** struct có `id` + `span` (Item, Type, Expr, Stmt, Pattern, Block, Param, Generics, …). Doc comment và attribute là node con của `Item`/`FieldDef`/`Variant`/thành viên trait-impl. Enum nhỏ không phải node (`Visibility`, `BinaryOp`, `PrimType`…).
- **Không có `Paren`:** dấu ngoặc nhóm không vào AST (độc lập bề mặt; gt-fmt dựng lại ngoặc theo độ ưu tiên). Tuple 1 phần tử `(a,)` phân biệt bằng `ExprKind::Tuple` có đúng một phần tử.

## ADR-014 — gt-parser: quyết định thiết kế và các điều chỉnh khi viết parser thật (M2)
- **Literal âm (Giang yêu cầu ghi ADR):** `gt_ast::Lit` có trường `negative: bool` (đã bỏ `PatLit`; pattern dùng `Lit` trực tiếp). Parser gấp `-` vào literal **chỉ khi** `-` đứng ngay trước token literal số **và** literal không được theo sau bởi `.`, `(`, `[` (postfix chặt hơn unary: `-2.abs()` = `-(2.abs())`). `-(128i8)` KHÔNG gấp (ngoặc không vào AST nhưng parser quyết định ở mức token) nên M7 báo tràn đúng; `-128i8` gấp nên hợp lệ. `Lit.span` phủ cả dấu `-`. Biểu diễn bằng cờ chứ không bằng tiền tố `-` trong văn bản để pass sau không phải phân tích chuỗi.
- **Độ sâu 256 và stack (phát hiện khi test):** mỗi mức lồng đi qua ~9 frame đệ quy; ở bản debug 256 mức vẫn **tràn stack 2 MB** của luồng test (`STATUS_STACK_OVERFLOW`). Đếm độ sâu một mình không bảo đảm gì nếu stack không đủ. Quyết định: `parse()` chạy trong **luồng riêng có stack cố định 64 MiB** (`PARSER_STACK_BYTES`; địa chỉ ảo, cấp dần), vì đo theo địa chỉ stack sẽ làm kết quả phụ thuộc chế độ build (vi phạm D9). Mọi **pass đệ quy trên AST (types, borrowck, …) cũng phải chạy với stack tương đương** — ghi trong KNOWN_LIMITATIONS.
- **Panic nội bộ → ICE:** `parse()` bắt panic của luồng parser và trả `E9901` (exit 2, không chạy) thay vì sập tiến trình. Hệ quả cho kiểm thử: test độ bền và fuzz target **phải khẳng định không có `E9901`**, nếu không panic bị che.
- **Độ sâu tính cả chuỗi phẳng (Q15e):** độ sâu cây = độ lồng đệ quy + độ dài chuỗi toán tử/postfix/cast; vượt 256 → ĐỎ `E0102` và **dừng toàn bộ phân tích** (mọi token sau đó coi như hết tệp) để không phát lỗi rác.
- **Khôi phục lỗi:** không có node lỗi trong AST; câu lệnh/item/nhánh match hỏng bị bỏ và parser đồng bộ lại ở `;` (tiêu thụ) hoặc trước `}` (câu lệnh), `,`/`}` (nhánh match), đóng `}` của item hoặc từ khoá mở item kế tiếp (item). Mỗi vòng có chốt "pos phải tăng, nếu không ép tiêu thụ một token"; test ngẫu nhiên 30 000 chuỗi token kiểm công việc ≤ 300 × (độ dài + 1). Lỗi ở token `UNKNOWN` được báo im lặng (lexer đã báo) để không có hai chẩn đoán cho cùng một chỗ.
- **Mã lỗi:** thêm `E0102` (lồng quá sâu, ĐỎ, không phải ICE) vào `error_codes.md` + `gt-diag`, kèm `tests/fail/E0102_too_deep.gt`. `E0307` KHÔNG thuộc parser (Q15f).
- **Phần tôi tự thêm để parse được corpus/mẫu, chờ Giang duyệt (OPEN_QUESTIONS):** Q15a (`expr_ns` cho hợp đồng/`↓`/`⋈`/`⊢`), Q15b (`self` làm biểu thức), Q15c (`∈`, `⇒`), Q15h (`↓` trong chữ ký hàm cho đệ quy — `ContractKind::Variant`), Q15i (đích gán rộng hơn grammar).

## ADR-015 — `gt-stack` và `gt_ast::MAX_DEPTH`: luật an toàn stack (M2)
- **Quyết định (Giang yêu cầu viết thành luật, không chỉ trường hợp):**
  1. **`MAX_DEPTH` = 256 nằm đúng một chỗ:** `gt_ast::MAX_DEPTH` (vì đó là bất biến của cây AST). Test `max_depth_constant_lives_in_one_place` quét mọi `crates/*/src` và fail nếu có định nghĩa thứ hai.
  2. **Helper chạy-trong-luồng-stack-lớn ở đúng một chỗ:** crate riêng `gt-stack` (không phụ thuộc gì) với `run_with_big_stack` và `BIG_STACK_BYTES` = 64 MiB; panic → `StackError::Panic`, không tạo được luồng → `StackError::Spawn`; người dùng helper map cả hai thành ICE `E9901`. Chọn crate riêng (không để trong `gt-ast`/`gt-diag`) vì mọi pass sau (types, borrowck, effects…) đều cần mà không nên kéo phụ thuộc không liên quan; chi phí là một crate nhỏ.
  3. **Mọi pass đệ quy trên AST dùng helper này.** Parser đã dùng; M4+ phải dùng (ghi KNOWN_LIMITATIONS).
- **Test là luật, không phải ví dụ:** `depth_law` kiểm 35 loại lồng (biểu thức, khối, kiểu, pattern, mod, chuỗi phẳng, trộn lẫn); với mỗi loại tìm độ sâu cực đại parse được **ở bản debug** — kết quả: mọi loại chạm đúng độ sâu 256 (bộ đếm `max_depth` = 256), không ICE, không tràn stack — và cực đại + 1 cho đúng một chẩn đoán `E0102`. **Độ nhạy đã kiểm:** hạ `BIG_STACK_BYTES` xuống 2 MiB thì test sập (`STATUS_STACK_OVERFLOW`); khôi phục 64 MiB. Một khúc xạ đáng biết: số mức lồng tối đa theo từng loại khác nhau vì chi phí độ sâu mỗi mức khác nhau (khối `{}`/`⎇`/`⟳`/`⚠` tốn 2 mỗi mức nên tối đa 127 mức; biểu thức/kiểu/pattern 253–255).
- **E0102** nay luôn kèm ghi chú gợi ý "tách biểu thức con ra biến phụ bằng `≔`".
- **Giới hạn:** 64 MiB là địa chỉ ảo; trên hệ thống giới hạn bộ nhớ ảo chặt, tạo luồng có thể thất bại → ICE `E9901` (fail-closed, không chạy).

## ADR-016 — gt-fmt: quy tắc in, ngoặc, comment (M2) — **E1301 chờ Giang duyệt**
- **Phạm vi:** thư viện `gt_fmt::format(file, source) -> Result<String, FmtError>`; không binary (xem crates/TASK.md, `gritc fmt` là M9). Chạy trong luồng `gt-stack` (ADR-015); panic → ICE `E9901`.
- **In từ AST, một dạng chuẩn duy nhất** (canonical Unicode). Alias ASCII và canonical cho **cùng đầu ra** (test). Fail-closed: nguồn có chẩn đoán của parser → từ chối với đúng chẩn đoán đó.
- **Ngoặc do printer tự thêm/bỏ**, không nhớ ngoặc nguồn (AST không có `Paren`, ADR-013): bọc khi độ ưu tiên < `min` của vị trí (bảng ưu tiên/kết hợp của parser), hoặc khi là struct literal ở vị trí `expr_ns` (điều kiện `⎇ ⟳`, `⌥`, `↓ ⋈ ⊢`, hợp đồng); `ns` được đặt lại trong ngoặc/`[]`/đối số. Ba ca đặc biệt để đọc lại đúng AST: `-` trước literal in `-(lit)`; chỉ số tuple sau literal `(2).0`; vế trái của `<` kết thúc bằng `as T` (`(x as T) < y`). Tuple một phần tử luôn có dấu phẩy `(a,)`.
- **Bố cục:** thụt 2 khoảng trắng; contract mỗi cái một dòng thụt, thân `{` xuống dòng riêng; khối chỉ có tail ngắn (≤ `INLINE_MAX`=60 ký tự, một dòng) in `{ e }`; `μx` (không cách) cho tham số/let mut; **một dòng trống giữa hai item liền kề (Giang duyệt)**, không dòng trống thừa.
- **Comment — cơ chế token (v2, Q16b, Giang duyệt 2026-10-06; thay quy tắc theo từng vị trí của v1):**
  1. Printer in văn bản CƠ SỞ không có comment. Nguồn và văn bản cơ sở được lex lại và **căn token** (hai luồng chỉ được khác nhau ở `(` `)` `,` `;` do printer thêm/bỏ; khác khác = ICE `E9901`).
  2. Mỗi comment gắn vào token gần nhất: **dòng riêng → token kế tiếp; cuối dòng → token liền trước.** Token nguồn đã bị bỏ thì dịch sang token cơ sở khớp gần nhất theo cùng hướng; dấu `,` `;` do printer thêm ngay sau token neo thì comment đứng sau chúng; `(` do printer thêm ngay trước token neo thì comment đứng trước chúng.
  3. Phát: comment dòng riêng trên dòng riêng ngay trước token (trước `}` `)` `]` thì thụt sâu hơn token đóng 2 khoảng); comment cuối dòng cách token 2 khoảng trắng và **ép xuống dòng** sau nó (dòng tiếp theo thụt = thụt dòng hiện tại + 2; token đóng thì bằng thụt dòng hiện tại). Duy nhất một quyết định bố cục có biết comment: khối/danh sách CHỨA comment không bao giờ in gọn một dòng.
  4. Xác minh: lex đầu ra phải cho đúng luồng token cơ sở, không lỗi lexer, và đúng dãy comment nguồn; không thì **E1301 (phương án cuối)**. Không có luật ngầm nào khác. Ca nào còn không đặt được phải được ghi lại (hiện: không có ca hợp lệ nào — bài đo chèn comment sau từng token của corpus cho 0 từ chối; ca `t.` + xuống dòng + `0.1` biến chính nguồn thành lỗi cú pháp nên không phải đầu vào của fmt).
  5. Bất biến kiểm bằng test thường trực: mọi ca chèn → số/nội dung/thứ tự comment giữ nguyên, `fmt(fmt(x)) == fmt(x)`, `AST(fmt(x)) == AST(x)`.
- **Thay đổi cách trình bày chuẩn (trước → sau):**
  - Comment sau `{`: `ƒ g() ! ∅ { // c` → `ƒ g() ! ∅ {  // c` (hai khoảng trắng, như mọi comment cuối dòng).
  - Sau dòng contract (trước: E1301): `ƒ f(x: i32) ! ∅` / `  ⊳ x > 0 // pre` → `  ⊳ x > 0  // pre`.
  - Giữa các contract / sau tham số (trước: E1301): `ƒ f(` `⏎  a: i32, // a` `⏎  b: i32,` `⏎) ! ∅ { }` → `ƒ f(a: i32,  // a` / `  b: i32) ! ∅ { }` (danh sách một dòng bị ngắt tại comment, không thành mỗi phần tử một dòng).
  - Giữa biểu thức (trước: E1301): `1 + // c` `⏎ 2` → `  1 +  // c` / `    2`; nhiều lần liên tiếp tạo bậc thang +2.
  - Comment cuối dòng đứng TRƯỚC dấu phẩy nguồn (`x: i32 // c` `⏎ ,`) giữ nguyên vị trí đó: `x: i32  // c` / `    ,`.
  - Comment dòng riêng trước `⇝` / giữa doc comment và item: nay được giữ (`  ⎇ c { 1 }` / `    // else` / `    ⇝ { 2 }`).
- **`E1301`: Giang duyệt (Q16a); nhóm `E13xx: định dạng (gt-fmt)` thêm vào D16.** Nay chỉ là phương án cuối (xác minh thất bại), kiểm bằng unit test, không có mẫu `.gt` (hai mẫu cũ chuyển thành mẫu `pass` 32/33).

## ADR-017 — M3 giải tên: FileId, test nhiều tệp, prelude, quy tắc phân giải — **Giang duyệt 2026-10-06 (Q17, Q18, Q19)**

### (a) Định danh node xuyên tệp
- **Bối cảnh:** `NodeId` chỉ duy nhất trong một tệp (ADR-013). Nhiều tệp cần khoá toàn cục cho mọi bảng kết quả (giải tên, kiểu, mượn…).
- **Phương án:** (A) `NodeId = (FileId, u32)`; (B) bộ đếm toàn cục; (C) giữ `NodeId` u32 và dùng cặp `(FileId, NodeId)` ở các pass sau.
  - (B) loại: id phụ thuộc THỨ TỰ parse các tệp → đổi theo thứ tự tệp (phá tính chất bắt buộc "kết quả không phụ thuộc thứ tự"), chặn parse song song, LSP tăng dần không thể giữ id.
  - (C) loại: mỗi bảng phải nhớ khoá bằng cặp; quên `file` là lỗi lặng lẽ (hai node khác tệp trùng khoá).
  - (A) chọn: một kiểu khoá duy nhất cho mọi pass; không thể quên tệp. Chi phí: +4 byte/node, đổi `NodeId`/`NodeIdGen` và API parse.
- **Quyết định:** `FileId(u32)` ở `gt-span`; `NodeId { file: FileId, index: u32 }` ở `gt-ast`, `NodeIdGen::new(file)`; `index` vẫn dày từ 0 trong từng tệp. **`FileId` = hạng của tên tệp trong danh sách đã SẮP XẾP** (`SourceMap`), nên không phụ thuộc thứ tự đưa tệp vào. `gt_parser::parse(name, src)` giữ nguyên (FileId 0, tiện cho test một tệp); thêm `parse_file(file_id, name, src)`.
- **Schema JSON:** `label` và `edit` ĐÃ có trường bắt buộc `file` từ v1 → không cần đổi, **không tăng `schema_version`** (đúng quy tắc chỉ-thêm-trường). Phần còn thiếu là kiểm chứng: test JSON cho nhãn/edit ở tệp khác (line/col tính theo tệp của nhãn) và renderer người-đọc vẽ nhãn ở tệp khác thành khối riêng (trước đây chỉ liệt kê dạng văn bản).

### (b) Test nhiều tệp
- **Quyết định:** một ca = **một thư mục** `tests/{pass,fail,warn}/<ca>/` chứa ≥2 tệp `*.gt` và một tệp tên `expect` có đúng một dòng: `expect: pass` | `expect: fail Exxxx` | `expect: warn Sxxx` (dòng `note:` tuỳ chọn). Tên thư mục theo quy ước tên tệp đơn (`Exxxx_mô_tả`, `NN_mô_tả`). Tệp `.gt` trong thư mục KHÔNG có dòng `// expect:` (kỳ vọng thuộc về cả ca). **Tên tệp (không đuôi) là tên module** (phải là ident hợp lệ, duy nhất). Ghi vào `tests/README.md`; `tools/check_expectations.py` kiểm: có `expect`, đúng định dạng, thư mục đúng loại, mã có trong bảng, thư mục được liệt kê ở cột "Test mẫu" như tệp đơn, Unicode sạch cho mọi `.gt`.

### (c) Prelude
- **Quyết định:** resolver nhận prelude là **đầu vào tường minh** (`Prelude`), KHÔNG có tên nào viết cứng trong resolver. `Prelude` dựng từ mã nguồn Grit (`Prelude::from_source`): các item cấp cao của nó thấy được ở mọi module bằng tên trần (bất kể `◈`); **biến thể của mọi `enum` cấp cao trong prelude cũng thấy được bằng tên trần** (`Some`, `None`, `Ok`, `Err`); module con của prelude (vd `core`) truy cập qua `core::abort` và các thành viên cần `◈`. Test dùng fixture prelude trong mã test; M12 thay bằng `lib/core` thật (cùng đường vào, không đổi resolver).

### (d) Quy tắc phân giải (đề xuất)
1. **Chương trình = tập tệp.** Cây module: gốc ẩn danh (không chứa item) → mỗi tệp là một module tên = tên tệp bỏ đuôi → `▦` lồng bên trong. Không đổi grammar (không có `mod x;`). Thứ tự tệp và thứ tự khai báo item không có ý nghĩa.
2. **Một không gian tên cho mỗi module** (không tách kiểu/giá trị): item, `▦` con, tên nhập (`⇲`) và **biến thể của mọi enum trong module** (Q19: corpus M0 dùng biến thể trần `Circle(r)`, nhất quán với `Some`/`None` của prelude) cùng một bảng; biến thể mang khả kiến của enum chứa nó; trùng tên → **E0202** (MỘT chẩn đoán cho mỗi (module, tên), nêu số lần và gắn nhãn mọi vị trí; thông điệp không nói "thứ hai" để độc lập thứ tự). Cũng E0202: biến thể/trường trùng trong một enum/struct, tham số hàm trùng, tham số generics trùng, thành viên trùng trong một khối `⊏`/`⊐`.
3. **Phân giải đường dẫn** (biểu thức, kiểu, pattern): đoạn đầu tìm theo thứ tự: biến cục bộ (chỉ đường dẫn một đoạn) → tham số generics → bảng tên của module hiện tại → **tên module-tệp (mọi tệp thấy tên mọi tệp khác, vd `b::g()` không cần `⇲`)** → prelude. **Không kế thừa tên từ module cha** (module `▦` lồng không thấy tên của module chứa nó; dùng đường dẫn đầy đủ từ tên tệp, vd `⇲ a::n::g;`). Các đoạn sau: thành viên của module hoặc biến thể của enum. `Kiểu::tên` với `tên` không phải biến thể là mục kết hợp (impl/trait) — M4 kiểm; M3 ghi `Res::Assoc` (không báo lỗi, không bịa). Không tìm thấy → **E0201** (một lỗi cho mỗi vị trí dùng; không lan truyền).
4. **`⇲ đường_dẫn;`** phân giải **từ gốc** (đoạn đầu = tên module-tệp hoặc tên trong prelude; đường dẫn tuyệt đối gồm cả tên tệp). Dạng nhóm `⇲ a::b::{c, d};` = nhập `a::b::c` và `a::b::d`. Tên nhập = đoạn cuối (không đổi tên). Nhập được item, module, biến thể. Nhập là private trừ khi `◈ ⇲`.
5. **Khả kiến `◈`:** item `◈` thấy ở mọi nơi; item private thấy ở module định nghĩa và MỌI module con của nó. Vượt khả kiến → **E0203**. (Truy cập trường private là M4 vì cần kiểu.)
6. **E0204 — vòng phụ thuộc module:** cạnh S→T khi S chứa tham chiếu đã phân giải tới item của module T ≠ S mà T không phải hậu duệ của S (tham chiếu tới chính mình/hậu duệ không tạo cạnh). Mỗi thành phần liên thông mạnh có >1 module bị báo MỘT lần (liệt kê module theo thứ tự tên, nhãn tại các vị trí tham chiếu tạo vòng).
7. **Biến cục bộ và D7 — E0205:** tên mới (tham số, `≔`, biến `⟳ x in`, binding trong pattern) không được trùng (i) tên cục bộ/tham số đang trong phạm vi trong cùng hàm, (ii) tên generics đang trong phạm vi, (iii) tên thấy được ở cấp module (item, biến thể, nhập, tên module-tệp, prelude; riêng pattern chỉ có ident phân giải tới biến thể thì là pattern biến thể, không phải binding). Khối anh em được dùng lại tên. Dùng tên trước khi khai báo trong cùng khối → E0201. (E0205 chuyển từ M4 sang M3 trong `error_codes.md`.)
8. **Pattern chỉ có ident `x`:** nếu `x` phân giải (module/prelude) tới một **biến thể enum** → pattern biến thể (kiểm số tham số là M4); ngược lại là binding mới (và chịu luật mục 7). Rủi ro đã biết: gõ nhầm tên biến thể (`Nonee`) lặng lẽ thành binding — match-vét-cạn (M5) sẽ bắt phần lớn.
9a. **`result` trong `⊲`:** đặc tả hiện KHÔNG nói hậu điều kiện gọi giá trị trả về là gì (OPEN_QUESTIONS Q18). Đề xuất agent đã cài: `result` là biến cục bộ ngầm CHỈ trong biểu thức `⊲` (chịu luật E0205 nếu trùng tên tham số). Chưa duyệt.
9. **`Self`** chỉ hợp lệ trong thân/chữ ký của `⊏`/`⊐` (ngoài đó → E0201, thông điệp riêng); **`self`** (giá trị) chỉ trong hàm có tham số `self`.
10. **Không phân giải ở M3:** trường, phương thức, mục kết hợp, tên hiệu ứng, attribute, lifetime `'a` (M4/M4.5/M6/M8).
- **Kết quả:** `ResolveOutput { resolutions, report }`. Mỗi vị trí dùng → `Res::{Def, Local, Variant, Assoc, Err}`; DefId đặt theo đường dẫn đủ tên (không theo thứ tự khai báo). Dạng chuẩn `canonical()` (khoá = đường dẫn item bao + số thứ tự trong item) dùng để so sánh bất biến thứ tự.
- **Tính chất bắt buộc (plan) — phạm vi chính xác:** xáo thứ tự TỆP → kết quả và danh sách lỗi (sắp D19) **giống từng byte** (vị trí trong tệp không đổi). Xáo thứ tự ITEM trong tệp → `canonical()` giống hệt và tập lỗi (mã, thông điệp, vị trí logic = đường dẫn item bao) giống hệt; **vị trí byte và do đó thứ tự D19 theo offset KHÔNG thể giống** (D19 sắp theo offset, mà offset đổi khi xáo). Đó là hệ quả của D19, không phải lỗi; ADR ghi để không hứa điều không thể.

### ADR-017 phụ lục (2026-10-08, M3-fix): phạm vi tên của mã prelude
- Mã trong prelude (chữ ký, thân, hợp đồng) chỉ thấy `[module prelude, prelude]`; KHÔNG thấy gốc người dùng. Lý do: nếu thấy thì tên tệp/module của người dùng bị luật D7 (cấm shadowing) so với tham số của hàm lib → E0205 oan, và tên trong lib có thể phân giải nhầm sang item cùng tên của người dùng. Hướng ngược lại giữ nguyên: mã người dùng thấy prelude và D7 áp dụng đầy đủ. Cài ở `gt-resolve/src/walk.rs::scope_containers`; test `gt-resolve/tests/prelude_isolation.rs`.

## ADR-018 — M4 hệ thống kiểu: đơn hình hoá, biểu diễn impl, kiểu `!` — **Giang duyệt 2026-10-06 (điểm 1, 2, 3; Q20, Q21, Q22; `#lang`)**
Viết TRƯỚC khi có dòng code M4 nào. Mỗi điểm: bối cảnh → phương án → **đề xuất** → hệ quả (kể cả chi phí) → cái cần Giang chốt.

### 1. Đơn hình hoá (monomorphization): eager hay lazy?
- **Bối cảnh.** Generics kiểu `ƒ id<T>(x: T)`, ràng buộc trait inline `T: A + B`, chỉ dispatch tĩnh (không `dyn`). Codegen M10 (LLVM) chỉ sinh mã cho kiểu cụ thể. Dù chọn cách nào, thân hàm generic LUÔN được kiểm kiểu ĐÚNG MỘT LẦN với tham số kiểu là kiểu mờ chỉ biết qua ràng buộc (lỗi báo ở nơi định nghĩa, không phải ở nơi dùng — khác template C++). Câu hỏi chỉ là: lúc nào và ở đâu sinh các bản đã thay thế `T := kiểu cụ thể`.
- **Phương án EAGER:** cuối M4, với mỗi (hàm generic × bộ tham số kiểu) cụ thể sinh một BẢN SAO thân hàm đã thay kiểu, rồi mọi pass sau (M5 MIR, M6 mượn, M7, M8) và M10 chỉ thấy mã đơn hình. Ưu: M10 không biết gì về generics. Nhược: số bản = số instance; MIR/dataflow/borrowck/hiệu ứng chạy lại trên từng bản (chi phí nhân lên), hoặc phải chạy trên bản gốc VÀ bản sao (thừa); lỗi trên bản sao lặp lại cho mỗi instance.
- **Phương án LAZY (đề xuất):** sau kiểm kiểu chạy một **bộ thu thập instance** theo hàng đợi từ các gốc (`main`/mục `◈` xuất ra), mỗi instance là `(FnRef, Vec<Ty>)`; kết quả là bảng instance đã SẮP XẾP tất định, KHÔNG sao chép thân hàm. M5–M8 chạy MỘT lần trên thân generic (borrow/hiệu ứng không phụ thuộc kiểu cụ thể, chỉ phụ thuộc ràng buộc như `T: Copy`). Phép thay thế `T := …` chỉ xảy ra ở M10 khi hạ từng instance (với Phase 1 — không có kiểu liên kết, không GAT, không specialization — phép thay thế là ánh xạ tham số→kiểu, nhỏ).
- **Hệ quả của đề xuất.** (i) Thời gian biên dịch tỉ lệ với MÃ, không với số instance; generic không ai dùng không tốn gì ngoài kiểm kiểu một lần. (ii) M10 phải cài thay thế kiểu (việc nhỏ, dồn về một chỗ). (iii) Cần giới hạn đệ quy đa hình (`ƒ f<T>() { f<Vec<T>>() }` sinh vô hạn instance): bộ thu thập có ngưỡng độ sâu cố định (ĐỀ XUẤT 64) → lỗi ĐỎ (mã mới, xem Q20), không treo. (iv) bảng instance là đầu vào của M10 và của kiểm "mọi instance của hàm có hiệu ứng/biên thoả" nếu M7/M8 cần. (v) Thứ tự instance tất định (sắp theo `(đường dẫn item, chuỗi kiểu)`) để biên dịch tái lập (D9).
- **Cần Giang chốt:** LAZY (đề xuất) hay EAGER; ngưỡng đệ quy đa hình (64?).

### 2. Dispatch trait và biểu diễn `⊐ Trait for Type` trong bảng kiểu
- **Bối cảnh.** Phase 1 chỉ dispatch tĩnh. M6 (mượn) cần: một kiểu có `Copy` không, chữ ký phương thức (self theo giá trị/`&`/`&!`). M10 cần: gọi `x.m()` cụ thể trỏ tới hàm nào với tham số kiểu nào. Grammar chỉ cho trait chứa CHỮ KÝ HÀM (không kiểu liên kết, không hằng liên kết) và `⊐` chứa hàm.
- **Đề xuất — bảng impl (`ImplTable`):** mỗi `⊐` là một `ImplDef { id, generics, trait_ref: Option<TraitRef{trait: DefId, args}>, self_ty: Ty, members: tên → FnRef }`; `⊐` thường (không trait) cùng bảng với `trait_ref = None` (inherent). `FnRef` = `NodeId` của hàm/thành viên (khoá toàn cục nhờ ADR-017a), vì thành viên impl/trait không có `DefId` ở resolver. Sắp xếp theo khoá chính tắc (văn bản `trait + kiểu`) cho tất định.
- **Phân giải gọi.** `x.m(..)`: thử theo thứ tự nhận theo giá trị → `&` → `&!`; ứng viên inherent trước, rồi trait CÓ TRONG PHẠM VI (tên trait phải thấy được qua resolver, không phép màu). Kết quả ghi lại trên node lời gọi: `Method::Impl{impl, member, substs}` khi biết impl, hoặc `Method::TraitMethod{trait, member, self_ty}` khi gọi qua ràng buộc generic (`T: Tr`) — chọn impl cụ thể được hoãn tới bộ thu thập instance (điểm 1). Thoả ràng buộc `T: Tr` tại điểm gọi = tìm impl khớp đầu đề bằng unify (tham số impl là biến suy luận) rồi kiểm các ràng buộc inline của impl.
- **Luật kết dính (coherence):** với mỗi `(trait, kiểu)` tối đa MỘT impl khớp; hai đầu đề unify được ⇒ lỗi chồng lấn. Thành viên impl phải khớp đúng bộ và chữ ký với trait (thiếu/thừa/khác chữ ký ⇒ lỗi). Trait đánh dấu lang (`Copy`) KHÔNG cho người dùng impl cho kiểu có cờ cấm (xem Q21).
- **`Copy` cho M6:** `is_copy(ty)`: nguyên thuỷ số/bool/char, `&T`, tuple/mảng toàn phần tử `Copy`, `!`; struct/enum chỉ khi có `⊐ Copy for T` hợp lệ (mọi trường `Copy`) ; `&!T`, `Secret<_>`, `Cap<_>` không bao giờ. Đây là TRUY VẤN của gt-types mà M6 gọi, không phải bảng riêng.
- **Hệ quả.** Không có dyn/vtable nên không cần biểu diễn "đối tượng trait". Hạn chế đã biết (ghi KNOWN_LIMITATIONS): không kiểu liên kết, không trait generic nhiều tham số ngoài mức đơn giản, không specialization, không impl chồng lấn.
- **Cần Giang chốt:** có chấp nhận tập mã lỗi mới cho impl/ràng buộc (Q20); luật "trait phải thấy được trong phạm vi mới gọi được phương thức"; `Copy` chỉ do `⊐ Copy for T` hoặc builtin.

### 3. Kiểu `!` (never): lan truyền
- **Hiện trạng đã duyệt (Q12, `semantics.md` §22):** `!` là kiểu đáy, gán được cho mọi kiểu; `⏎`, `⊠`, `⊡` và vòng vô hạn không thoát có kiểu `!`; nhánh `!` hợp nhất với kiểu các nhánh còn lại. Vậy câu hỏi "unify với mọi kiểu hay phải khai báo" ĐÃ có đáp án: giống Rust, không cần khai báo. Phần còn thiếu là CHI TIẾT lan truyền, đề xuất:
  1. **Là ép kiểu (coercion) tại các điểm ép, KHÔNG phải quan hệ con tổng quát:** vế phải của `≔`/`←`, đối số, giá trị trả về/`⏎`, trường literal, nhánh `⎇`/`⌥`, đuôi khối. Ở các điểm này `!` ép được sang kiểu mong đợi. Ngoài điểm ép (vd toán hạng của `+`, so sánh) `!` KHÔNG tự thành `i32` — lỗi E0301.
  2. **Hợp nhất nhánh:** kiểu của `⎇`/`⌥` = kiểu chung của các nhánh KHÔNG phải `!`; nếu mọi nhánh là `!` thì cả biểu thức là `!`.
  3. **Khối:** khối có tail → kiểu của tail. Khối KHÔNG tail mà có câu lệnh biểu thức kiểu `!` (`⏎ x;`, `abort(..);`) → kiểu khối là `!` (mã sau đó là mã chết — M5 báo GHI CHÚ, không phải lỗi). Khối không tail, không phân kỳ → `()`.
  4. **`≔` với vế phải `!`:** biến nhận kiểu `!` (mã sau là mã chết); không có luật riêng.
  5. **Hàm `→ !`:** M4 chỉ yêu cầu thân có kiểu `!` (theo luật 2–3); việc "mọi đường đều phân kỳ" (kể cả vòng lặp) do M5 chứng minh (E0307) — M4 không tin lời khai.
  6. **Vị trí kiểu:** `!` hợp lệ làm kiểu trả về và (do ép kiểu) làm kiểu nhánh; `Option<!>`, `[!; N]`, tham số kiểu `!`, trường kiểu `!`: ĐỀ XUẤT từ chối ở M4 (kiểu không có giá trị làm trường/phần tử là vô nghĩa và làm phức tạp layout M10) — mã lỗi mới (Q20).
- **Hệ quả.** Chi tiết 1 giữ hệ suy luận đơn giản (một chỗ ép kiểu, không có subtyping tràn lan); chi tiết 6 là hạn chế chủ ý, ghi KNOWN_LIMITATIONS.
- **Cần Giang chốt:** 1–6 như đề xuất; riêng 6 (cấm `!` làm tham số/trường) có chấp nhận không.

### 4. Phản biện kỹ thuật với chính lệnh M4 (cần Giang đọc trước khi duyệt ADR)
- **Mã lỗi trong lệnh mâu thuẫn bảng đã duyệt.** Lệnh gọi "E0305 (thiếu/thừa trường)" và "E0306 (match đầy đủ)", nhưng `error_codes.md` (đã duyệt) ghi E0305 = `⌥` không đầy đủ (D6) và E0306 = biến chưa khởi tạo (M5); mẫu `E0305_nonexhaustive` đã có. Không đổi mã khi chưa có ADR+duyệt. **Đề xuất:** giữ E0305 cho match không đầy đủ (chuyển milestone M5→M4 theo lệnh), E0306 giữ nguyên (M5); dùng mã MỚI chưa dùng cho trường struct (Q20).
- **"M4.5 gộp vào M4" không khớp plan.** M4.5 của plan là vùng nhớ (`Arena`/region) và kiểm capability (E0310, ≥20+20 ca), KHÔNG phải kiểm trường struct/enum (thuộc M4 ngay từ plan). Đề xuất: M4 làm đúng 6 mục lệnh (trong đó phần capability chỉ là BIẾT kiểu `Secret<T>`/`Cap<T>`); M4.5 giữ nguyên phạm vi cũ (region + E0310). Cần Giang xác nhận (Q21).
- **`Secret<T>`/`Cap<T>` "không Copy, không Default" ngay từ M4:** làm được phần KIỂU (`is_copy` = false; cấm `⊐ Copy for` chúng; cấm tạo bằng struct literal ngoài `lib/core` vì chúng phải không giả mạo được — D29). Phần dùng-sau-move (affine thật sự) là M6, không phải M4: M4 chỉ đảm bảo kiểu bị đánh dấu không-Copy. Cách đánh dấu "không giả mạo/lang item" cần một thuộc tính CHỈ lib/core được dùng (như `#noreturn`, §22) — thuộc tính mới ⇒ cần duyệt (Q21). Không có "Default" trong Phase 1 (chưa có trait Default): cấm đồng nghĩa với không cung cấp.
- **Cắt đột biến ở M4 là rủi ro có chủ đích:** nhưng M4 chứa chính các luật an toàn D1 (không ép kiểu ngầm), D4 (`==` float), D5 (bất biến), và phép ép `!`. Ở M3, đột biến tìm ra 4 lỗi thật (1 lỗi fail-open mà 50 test đã viết vẫn để lọt). Tôi sẽ làm theo lệnh (không đột biến M4) và bù bằng: TDD, test thuộc tính (mọi biểu thức ngẫu nhiên có kiểu hoặc lỗi, tất định), test "mọi vị trí con của AST được duyệt", corpus ≥3+≥3 mỗi mã. **Nếu Giang muốn một lưới rẻ hơn:** đột biến CHỈ cho 4 kiểm tra an toàn nói trên (khoảng 40 đột biến, ~1 giờ) — tôi đề xuất nhưng không tự làm.
- **Corpus M4 cần prelude phong phú hơn M3.** Mẫu `pass` (vd `16_cap_fs.gt`: `fs.read(path)` rồi `f.len()`) cần `Cap<Fs>` có phương thức `read` trả kiểu có `len() → usize`. Fixture prelude của test phải khai báo các kiểu/impl đó (ghi vào fixture, không hard-code trong gt-types; lib/core thật ở M12).

### 5. Chốt bổ sung (Giang, 2026-10-06)
- **Duyệt nguyên văn đề xuất:** (1) đơn hình hoá LAZY, ngưỡng đệ quy đa hình 64; (2) `ImplTable` + luật kết dính + `is_copy`; (3) `!` như đề xuất 1–6 (kể cả cấm `!` làm tham số kiểu/trường/phần tử).
- **Match trên kiểu không liệt kê hết được (số nguyên, `char`, `str`, số thực):** BẮT BUỘC có nhánh `_` hoặc nhánh gán tên (pattern chỉ có ident, vd `n ↦ …`) — Phase 1 chưa có phủ theo khoảng (range pattern) để chứng minh vét cạn; thiếu → E0305. Literal và range trong pattern vẫn được dùng nhưng KHÔNG đóng góp vào vét cạn. `bool`: phải có cả `true` và `false` (hoặc `_`/tên). Enum: phủ mọi biến thể (kể cả qua `_`/tên). Tuple/struct pattern: vét cạn theo từng thành phần (thuật toán ma trận pattern chuẩn). Mỗi nhánh sau một nhánh bắt-mọi-thứ (`_`/tên) là mã chết — ghi chú N (M5), không phải lỗi M4.
- **`#lang`:** thuộc tính chỉ hợp lệ trong `lib/core` hoặc fixture prelude (đầu vào tường minh của resolver/type checker). Dùng ở tệp chương trình thường → lỗi mã **E1002** (họ E10xx; E1001 đã dành cho nghĩa vụ `⚠`/con trỏ thô/`#noreturn`). Có tài liệu `docs/errors/E1002.md`, ≥3 test fail và ≥3 test pass.
- **Bảng mã lỗi mới (đã kiểm không đụng mã có sẵn trong `error_codes.md`):** E0304 trường struct/biến thể/pattern (thiếu, thừa, không tồn tại, trùng); E0309 ràng buộc trait không thoả / không có phương thức / mơ hồ; E0311 `⊐` không hợp lệ (thiếu/thừa/khác chữ ký thành viên, chồng lấn); E0312 đệ quy đa hình vượt ngưỡng instance (64); E0313 kiểu lang dùng sai (tạo `Secret`/`Cap` bằng literal, `⊐ Copy for` chúng); E0314 `!` ở vị trí không hợp lệ; E1002 `#lang` ngoài lib/core. E0305 (match không đầy đủ) chuyển milestone M5→M4; E0306/E0307 giữ M5. Sai số đối số/tham số của lời gọi gộp vào E0301 (không thêm mã).
- **Phạm vi M4 (thứ tự làm):** (a) nguyên thuỷ + literal; (b) struct/enum/tuple + trường (E0304); (c) kiểu hàm, suy luận bidirectional cục bộ, generic theo điểm 1–2; (d) `Secret<T>`/`Cap<T>` mức kiểu (`is_copy = false`, cấm `⊐ Copy for`, cấm tạo bằng literal ngoài lib/core; "dùng sau move" là M6); (e) match đầy đủ (E0305); (f) fixture prelude phong phú; (g) docs lỗi cho mọi E03xx; (h) đột biến có mục tiêu. Sau đó M4.5 (Arena/region, E0310, ≥20 ca fail + ≥20 ca pass), rồi M5.
- **Chính sách đột biến (sửa lệnh 2026-10-06 trước đó):** vẫn KHÔNG đột biến toàn bộ gt-types/gt-hir/gt-mir/gt-dataflow; NGOẠI LỆ có mục tiêu cho 4 kiểm tra an toàn trong gt-types — D1 (không ép kiểu ngầm), D4 (cấm `==` trên số thực), D5 (bất biến mặc định), phép ép kiểu `!` — khoảng 40 đột biến ở CUỐI M4; mọi đột biến sống sót phải có test mới (hoặc được chứng minh tương đương). Giữ nguyên: M6, M7, M8 có đột biến đầy đủ.

### 6. Triển khai M4 — các chỗ khác với lệnh/§5 (tôi nói thẳng; Giang xác nhận ở Q23)
- **Match vét cạn trên số nguyên/`char`: dùng KHOẢNG, không chỉ `_`/tên.** Lệnh §5 ghi "Phase 1 chưa có range pattern" — SAI về mặt sự kiện: range pattern đã được duyệt ở Q14 và nằm trong corpus đã duyệt (`tests/pass/29_range_open_patterns.gt`: `..0 ↦ …, 0..=9 ↦ …, 10.. ↦ …` trên `i32`, không có `_`). Áp đúng lệnh (literal/range KHÔNG đóng góp vào vét cạn) thì mẫu 29 — đã duyệt — bị E0305, tức mâu thuẫn corpus. Cách làm: chia khoảng (interval splitting) cho số nguyên và `char`; `str`, số thực, kiểu mờ vẫn BẮT BUỘC `_`/tên; literal đơn lẻ là khoảng một điểm. Hệ quả: `..0, 0..=9, 10..` phủ đủ `i32`; hở một giá trị (thiếu `0`) vẫn là E0305. Test: `match_exhaustive.rs` (`integers_need_a_catch_all_unless_ranges_cover_the_whole_type`, `the_approved_range_pattern_sample_is_exhaustive`). **Nếu Giang vẫn muốn luật chặt hơn, phải sửa/loại mẫu 29 và Q14.**
- **Literal ngoài phạm vi kiểu KHÔNG phải E0301.** `semantics.md` §1 và ADR-012 (mục literal âm) quy định đây là lỗi biên chắc chắn **E0601 (M7)**; mẫu `E0601_literal_out_of_range` đã có. Bản đầu của gt-types báo E0301 (sai so với spec); đã gỡ. Hệ quả: tới khi M7 xong, `x: u8 ≔ 300` QUA M4 (không phải lỗ hổng của M4 mà là việc M7 chặn); ghi KNOWN_LIMITATIONS. Literal vượt cả `u128` thì không kiểu nào chứa được nên vẫn là E0301 tại M4.
- **Ranh giới E0307 (M5):** thân hàm trả kiểu khác `()` mà khối không có tail (hoặc tail là `⎇` không `⇝`) KHÔNG bị M4 báo E0301; M4 im lặng và M5 báo E0307. Mẫu `E0307_missing_return`/`E0307_trailing_semicolon` đòi đúng như vậy.
- **Hai mẫu của milestone sau không đúng kiểu và đã sửa:** `E0402_double_unique`, `E0403_unique_vs_shared` gán `a ← 2` vào biến kiểu `&!i32` (đích gán phải là `*a`; gán vào tham chiếu là sai kiểu theo D5/Q15i). Đổi thành `*a ← 2`; mã mong đợi (E0402/E0403 của M6) giữ nguyên.
- **Hạn chế đã biết của bản M4 (ghi KNOWN_LIMITATIONS):** không bắt buộc "trait phải thấy được trong phạm vi" (mọi impl đều thấy — luật này còn để ngỏ ở §2); generics của trait chưa dùng được; thân hàm trong prelude không được kiểm (tin chữ ký); `∈` yêu cầu miền là range có ngoặc (`x ∈ (0..10)`); không có pattern `..=b` (chỉ `a..=b`, `a..`, `..b`).
- **Gợi ý sửa dạng edit (tiêu chí M4):** E0302 (`as T`), E0304 (thêm trường thiếu), E0308 (thêm `μ` vào khai báo nếu nguyên nhân là khai báo; KHÔNG gợi ý khi nguyên nhân là tham chiếu `&T` hay binding trong pattern), E0305 (thêm nhánh `_ ↦ …` sau nhánh cuối). Test áp gợi ý rồi kiểm lại chương trình sạch: `suggestions.rs`.

## ADR-019 — M4.5: capability (E0310), region ở chữ ký (E0315), `Arena` (2026-10-06)
- **Bối cảnh.** M4.5 của plan: kiểu capability + region/Arena trong hệ kiểu, kiểm tĩnh D28, bản nháp ngữ nghĩa region cho M6. Giang giao làm ngay (không chờ duyệt); các lựa chọn dưới đây là của tôi, nêu để Giang xác nhận ở Q24.
- **Capability (E0310) — luật nguồn gốc, không phải phân tích dòng chảy.** Dữ liệu chảy theo kiểu: muốn gọi thao tác cần capability phải có giá trị `Cap<K>`, và giá trị đó chỉ vào hàm qua tham số (chữ ký, D28) hoặc từ một NGUỒN GỐC. Nguồn gốc = hàm/phương thức/hàm kết hợp có kiểu trả về chứa `Cap<…>` mà không có tham số (kể cả `self`) chứa `Cap<…>` — định nghĩa theo kiểu ĐÃ GIẢI sau suy luận nên bắt cả `ƒ conjure<T>() → T`. Chỉ `main` cấp cao của một tệp (đường dẫn đúng hai đoạn `tệp::main`, không phải thành viên impl/trait, không lồng `▦`) được gọi hoặc nhắc tới nguồn gốc (D29); nơi khác, kể cả `□`/`■` (không có capability toàn cục), là E0310. *Đánh đổi:* đơn giản, tất định, không cần dataflow ở M4; không bắt "dùng capability sai loại" (đó là E0309: `Cap<Net>` không có phương thức của `Cap<Fs>`). *Không làm:* kiểm khai báo nguồn gốc trong chương trình người dùng (vô hại vì không có thân nào tạo được giá trị `Cap`, E0313), kiểm hiệu ứng `{io}` của thao tác (M5).
- **Danh sách loại capability do lib/core quyết, compiler không biết:** chỉ biết `Cap<_>` là lang item (`#lang(cap)`). `Fs/Net/Env/Clock/Alloc` là kiểu thường của prelude. Tên `Cap<Secret>` của plan va với `Secret<T>` (struct generic): marker cho "đọc Secret" do lib/core M12 đặt tên.
- **Region (E0315) — kiểm CHỮ KÝ, bảng riêng, không đưa vào `Ty`.** Đưa region vào `Ty::Ref` làm mọi kiểu so sánh theo region và buộc unify xử lý region trước khi M6 tồn tại; M6 vẫn phải suy region trên MIR. Thay vào đó: `RegionSig` theo hàm (`regions.md` §3.5) + kiểm khai báo/elision tĩnh. Mã mới **E0315** (một mã cho: lifetime chưa khai báo, khai báo trùng/che, trường thiếu lifetime, elision mơ hồ) — chọn mã mới thay vì E0201/E0202 để không lẫn với resolver. *Điểm cần Giang chốt (Q24):* (a) luật elision chặt đúng `semantics.md` (không có "`&self` thắng" như Rust) — dễ nới sau, khó siết; (b) không vị trí tham chiếu vào ⇒ `'static` thay vì lỗi (cần vì mẫu `warn/S101_key_in_source` đã duyệt: `ƒ key() → &str`); (c) mã E0315.
- **`Arena` là lang item (`#lang(arena)`, `Lang::Arena`).** Để M6 phân biệt E0405 (thoát Arena) với E0404 (thoát local) chỉ bằng kiểu của vật bị mượn, không dựa vào tên. Là mở rộng danh sách `#lang` đã duyệt ở Q21 (option, copy, range, secret, cap); vẫn chỉ hợp lệ trong prelude (E1002 ngoài đó, có test). *Cần Giang chấp nhận (Q24).*
- **Hạn chế ngữ pháp phát hiện (không tự sửa — đổi grammar cần duyệt):** không có đối số lifetime trong đường dẫn kiểu (`Holder<'a>`), không có `'a: 'b`. M6 làm được corpus yêu cầu (use-after-move, dangling, aliasing, trả tham chiếu local, thoát Arena) với chữ ký hiện có; struct giữ tham chiếu bị ràng buộc region ẩn. Nếu corpus M6 cần ràng buộc rõ, cần quyết định grammar (Q24).
- **Quyết định (Giang, 2026-10-06, Q24):** duyệt E0315, `#lang(arena)` (thêm vào danh sách lang item trong TCB, GRIT_PLAN §3.3), elision chặt hơn Rust (không có luật `&self` thắng), và "không tham chiếu vào ⇒ trả về `'static`" — với điều kiện M6 kiểm thân hàm thật sự chỉ trả dữ liệu `'static` (trả tham chiếu tới biến cục bộ vẫn bị chặn). Đối số lifetime trong kiểu (`Holder<'a>`) thêm ngay (ADR-021); `'a: 'b` hoãn. Q24f (entry = `main` cấp cao) chưa được trả lời.
- **Hệ quả cho mẫu cũ:** `E0310_missing_cap` (có sẵn từ M1) đúng; `tests/pass/42_cap_pass_through` (viết ở M4) dùng `main` nên vẫn qua. Test cũ `lang_types` đổi `ƒ f() { root_fs() }` thành `ƒ main()`.

## ADR-021 — Đối số lifetime trong kiểu: `Holder<'a>` (Giang duyệt 2026-10-06, Q24e)
- **Bối cảnh.** M6 cần nói "struct này mượn với region nào" ở chữ ký (`ƒ get<'a>(h: Holder<'a>) → &'a i32`). Trước đây ngữ pháp chỉ có lifetime sau `&`.
- **Quyết định.** `type_args = "<" (region {"," region} ["," type {"," type}] | type {"," type}) ">"` — đối số lifetime đứng TRƯỚC đối số kiểu; lifetime sau một đối số kiểu là lỗi cú pháp E0101. AST: `TypeKind::Path { path, lifetimes, args }`. gt-fmt in `Holder<'a, T>` (lifetime trước). Resolver không có không gian tên lifetime (bỏ qua); gt-types kiểm (E0315): lifetime đã khai báo; số đối số lifetime đúng bằng số tham số lifetime của struct/enum/alias (kiểu tham số/nguyên thuỷ nhận đối số lifetime cũng là E0315); bỏ trống ở trường/alias là E0315; bỏ trống ở chữ ký hàm thì mỗi tham số lifetime là một vị trí ẩn, tính vào luật elision (ADR-019) và vào `RegionSig`.
- **Hoãn:** ràng buộc `'a: 'b` — một số chữ ký hợp lệ chưa viết được; chỉ thêm khi chương trình thật đòi (KNOWN_LIMITATIONS).
- **Test:** parser (đúng/sai thứ tự), gt-fmt `parse(fmt(x)) == parse(x)` và idempotent trên các dạng mới, gt-types (khai báo, số lượng, elision, `RegionSig`), mẫu corpus.

## ADR-020 — M5: MIR, khung dataflow, kiểm đầy đủ (Giang DUYỆT có sửa đổi 2026-10-06 — xem mục 9)
**Phạm vi (đúng lệnh):** MIR + khung dataflow + kiểm đầy đủ (E0306/E0307, `→ !`). KHÔNG borrow check (M6), KHÔNG interval/Obligation (M7). Không đột biến gt-mir/gt-dataflow (chính sách); bù ở mục 7.

### 0. Tóm tắt và những chỗ lệnh cần nói thẳng
1. **E0306 không có nguồn kích hoạt trong ngữ pháp hiện tại.** `≔` luôn có vế khởi tạo (`parse_let`: `tên [: kiểu] ≔ biểu_thức ;`), không có khai báo trơn `x: T;`, và tham số/biến vòng lặp/binding pattern luôn được gán. Vậy KHÔNG chương trình nguồn nào đạt E0306 → không thể có ≥3 mẫu `fail` (plan §0.5). "Dùng sau khi move" là E0401 (M6), không phải E0306. Hệ quả nếu cứ làm theo lệnh: mã chết, không test được. → Q25 (3 phương án, mục 4d).
2. **"Drop elaboration" không phải việc của MIR cho M6, và Phase 1 chưa có khái niệm `Drop`.** M6 cần MIR *chưa* elaborate (có `Drop` tường minh ở cuối phạm vi, làm "dùng" cho liveness) — rustc cũng chạy borrowck trước elaboration. Elaboration (cờ drop) chỉ cần cho codegen (M10). Và spec/plan không định nghĩa trait `Drop` (không có trong danh sách `#lang` đã duyệt; `Box/Vec` của lib/core M12 cần nó). → Q26. M5 làm: `needs_drop(ty)`, `Drop` tường minh, phân tích MaybeInit/MaybeUninit; KHÔNG làm cờ drop (để M10).
3. **"Mỗi borrow có region" phải hiểu là *biến* region (suy luận ở M6), không phải region cố định.** Và `Ty` của gt-types không chứa region (ADR-019, chủ ý). Vậy MIR phải mang bảng riêng "vị trí region của từng local" (mục 2). Nếu không, M6 phải sửa MIR — đúng điều lệnh muốn tránh.
4. **Không tạo crate `gt-hir`** (plan §3.1/crates/TASK.md liệt kê nó). "HIR có kiểu" = AST + các bảng của `TypesOutput` (kiểu theo NodeId, phân giải phương thức, kiểu biến cục bộ). Một crate HIR sao chép AST + gắn kiểu là ~2× mã cho một lớp mà hạ-xuống-MIR đọc một lần rồi bỏ. → Q27 (lệch plan, cần duyệt).
5. **Bù cho "không đột biến" bằng bộ kiểm cấu trúc + kiểm tra ngữ nghĩa (mục 7)**: validator MIR chạy trên mọi ca, và một bộ thông dịch MIR cỡ nhỏ để so kết quả với giá trị mong đợi của chương trình sinh ngẫu nhiên. Nếu chỉ golden test như lệnh, lỗi hạ-xuống *nhất quán* (vd sai thứ tự đánh giá) vẫn qua, vì golden khoá chính cái sai đó.

### 1. Giao diện với gt-types (điều kiện tiên quyết, việc đầu tiên của M5)
`TypesOutput` hiện chỉ có bảng kết quả; hạ-xuống-MIR còn cần truy vấn: trường/biến thể theo chỉ số, chữ ký hàm, bảng impl, lang item, `is_copy(ty, phạm_vi_ràng_buộc)`. **Đề xuất:** gt-types xuất `TypeDb` (ảnh chụp chỉ-đọc của `Env`: ADT, trait, chữ ký, impl, lang) + `is_copy`/`needs_drop` có nhận ràng buộc của hàm đang xét. Là thay đổi giao diện của gt-types (thêm, không đổi hành vi M4); có test.

### 2. (a)+(b) Biểu diễn MIR
- **Một thân (`Body`)** cho mỗi hàm/thành viên/`□`/`■`; thân generic hạ **đúng một lần** (đa hình, chứa `Ty::Param`), mọi quyết định phụ thuộc kiểu dùng ràng buộc của hàm: `Copy`/`Move` theo `T: Copy` trong phạm vi; lời gọi trên `T: Trait` là `Callee::TraitMethod` (không giải sớm); layout/instance là việc của M10 qua bảng instance (ADR-018). *Đánh đổi:* codegen phải thế kiểu; đổi lại `use-after-move` của `ƒ f<T>(x: T) { (x, x) }` được kiểm một lần và đúng cho mọi `T` (không phụ thuộc instance).
- **Cấu trúc** (chỉ mục là newtype, mảng `Vec` — KHÔNG `HashMap` để tất định):
  `Body { name, node, arg_count, locals: Vec<LocalDecl>, blocks: Vec<BlockData>, borrows: Vec<BorrowData>, scopes: Vec<SourceScope>, region_count }`.
  `LocalDecl { ty: Ty, regions: Vec<RegionVid>, kind: Return|Arg|User{name, id}|Temp, mutable, span }` — `regions` là một biến cho MỖI vị trí tham chiếu của `ty` theo thứ tự duyệt trước (cùng quy ước `RegionSig` của ADR-019); `'static` là hằng riêng.
  `BlockData { statements, terminator }` (không có khối cleanup: panic = abort tức thì, plan §3.1).
  `Statement { kind, source: SourceInfo{span, node, scope} }`; `StatementKind = Assign(Place, Rvalue) | StorageLive(Local) | StorageDead(Local) | FakeRead(Cause, Place) | Nop`.
  `Place { local, projection: Vec<Elem> }`, `Elem = Deref | Field(idx, Ty) | Index(Local) | Downcast(variant)`.
  `Operand = Copy(Place) | Move(Place) | Const(Const)`.
  `Rvalue = Use | Repeat | Ref(BorrowId, Place) | Len(Place) | Cast(kind, Operand, Ty) | BinaryOp(BinOp, Operand, Operand) | UnaryOp | Discriminant(Place) | Aggregate(Tuple | Array(Ty) | Adt(def, variant, args), Vec<Operand>)`; `BinOp` giữ RIÊNG phép cộng thường / bao quanh (`+%`) / bão hoà (`+^`) / kiểm tra (`+?`) để M7 gắn Obligation đúng phép.
  `Terminator = Goto | SwitchInt{discr, targets, otherwise} | Return | Unreachable | Drop{place, target} | Call{callee, args, arg_spans, dest, target: Option<BB>}` (`target = None` khi callee trả `!`). `Callee = Fn(node, args) | TraitMethod{trait, member, self_ty, args} | Value(Operand)`.
  `BorrowData { place, kind: Shared|Unique, region: RegionVid, source }` — mỗi `Rvalue::Ref` mang `BorrowId` duy nhất.
- **Hạ xuống:** `∧ ∨ ⇒` thành nhánh CFG (giữ đánh giá ngắn mạch); `⎇`/`⌥` thành `SwitchInt` tuần tự theo nhánh (vét cạn đã được M4 chứng minh nên nhánh cuối không rơi tới `Unreachable` trừ khi kiểm sai → ICE); `⟳` cả ba dạng; `⟳ x ∈ a..b` và `∈ slice` thành vòng chỉ số tường minh (`i` tăng bằng `+%`, so sánh `i < b` TRƯỚC khi tăng nên không tràn ở `b = MAX`; `a..=b` dùng cờ); `⏎/⊠/⊡` thoát phạm vi: phát `StorageDead`/`Drop` theo thứ tự ngược cho mọi biến của phạm vi bị thoát; `⚠ ⊢ …` hạ thân bình thường, `SourceScope.unsafe_ctx = true` (M7 dùng cho E1001).
- **Phạm vi biến tạm và `StorageLive/Dead`:** biến người dùng sống từ khai báo tới hết khối; biến tạm hết ở cuối câu lệnh, NGOẠI LỆ "kéo dài" khi vế khởi tạo của `≔` là `&e`/`&!e` với `e` là rvalue: tạm sống tới hết khối (như Rust). Không có ngoại lệ này `r ≔ &mk();` sẽ luôn bị M6 báo dangling. → Q28.
- **Autoref phương thức (`v.push(v.len())`):** ba cách — (A) mượn hai pha như Rust (phức tạp, M6 phải biết "đặt chỗ"), (B) **autoref muộn**: đánh giá đối số trước, tạo khoản mượn ngay trước `Call` (đơn giản, an toàn bộ nhớ; chương trình mà đối số làm thay đổi người nhận được chấp nhận với nghĩa "đối số đánh giá trước", Rust từ chối), (C) cấm. **Đề xuất B** (người nhận là *chỗ* nên đánh giá nó không có tác dụng phụ). → Q28.
- **Hợp đồng `⊳ ⊲ ↓` và lượng từ:** M5 KHÔNG hạ chúng thành CFG; `Body.contracts` chỉ ghi `NodeId` biểu thức + ánh xạ tên tham số → `Local`. Hạ thật (kể cả `∀ ∃` có biên thành vòng) làm ở M7 (VC) / M10 (kiểm lúc chạy). *Đánh đổi:* M6 không thấy "đọc" trong hợp đồng — vô hại cho aliasing vì hợp đồng chỉ đọc giá trị tham số không giữ khoản mượn. → Q29.
- **`□`/`■`:** thân không tham số (`kind = Const/Static`), cùng cấu trúc, để M7 (hằng) và M10 dùng.

**Danh sách M6 cần (và nếu thiếu sẽ buộc sửa MIR):** (1) `BorrowId` + `BorrowData` cho mọi `Ref`; (2) `LocalDecl.regions` cho mọi local/tạm và `RegionSig` (ADR-019) cho callee; (3) `StorageLive/Dead` đủ trên mọi đường thoát (kể cả `⏎/⊠/⊡`); (4) `Drop` tường minh, `Arena` luôn `needs_drop` (để khoản mượn Arena xung đột với drop → E0405); (5) `FakeRead` cho scrutinee của `⌥` và vế khởi tạo `≔` (để khoản mượn đang sống bị coi là đã dùng); (6) `Deref` tường minh cho mọi autoderef (reborrow `&*p` là `Ref` của `Place{p, Deref}`); (7) `Move` vs `Copy` đã quyết bằng `is_copy` có ràng buộc; (8) `SourceInfo` mỗi lệnh/terminator + `arg_spans` mỗi `Call` (nhãn "giá trị bị move ở đây" cần vị trí từng đối số); (9) `Assign` mọi vế trái qua `Deref/Field/Index` (cho E0406); (10) move path theo trường (mục 3); (11) quyết định autoref muộn (trên) — nếu đổi sang hai pha thì MIR phải thêm `Rvalue::Ref` hai pha.

### 3. (c) Khung dataflow (`gt-dataflow`)
- `trait Lattice: Clone + Eq { fn join(&mut self, other: &Self) -> bool }` (trả `true` nếu đổi). Miền cài sẵn: `BitSet<I>` (union) và `Dual<BitSet<I>>` (giao, cho phân tích "chắc chắn").
- `trait Analysis { type Domain: Lattice; const DIRECTION: Forward|Backward; fn bottom(&self, &Body) -> Domain; fn initial(&self, &Body) -> Domain; fn statement_effect(...); fn terminator_effect(...); fn call_return_effect(...) }` — `call_return_effect` riêng vì `dest` của `Call` chỉ được gán trên cạnh quay về.
- **Bộ giải:** hàng đợi ưu tiên theo thứ tự duyệt sau-đảo (RPO; ngược lại cho backward), lặp đến điểm cố định; thứ tự cố định nên kết quả tất định; trần số vòng lặp (khối × chiều cao dàn) vượt thì ICE chứ không treo. `Results { entry_state[block] }` + `ResultsCursor` để đọc trạng thái tại một `Location` bằng cách phát lại.
- **Cài sẵn:** `MaybeInit`, `MaybeUninit` (trên *move path*: cây theo `Field/Downcast`, không qua `Deref/Index`; di chuyển một phần được MIR biểu diễn nhưng chính sách dùng sau di chuyển một phần là của M6), `Liveness` (backward, theo `Local`; `StorageDead` và gán toàn phần là "def").
- Tính chất kiểm bằng test thuộc tính (PRNG tự viết như `order_independence`, KHÔNG thêm `proptest`/`insta` — ADR-009): đơn điệu (join không làm giảm), kết quả không phụ thuộc thứ tự khởi tạo hàng đợi, độc lập thứ tự đánh số khối.

### 4. (d) Kiểm đầy đủ ở M5
- **a. E0307 (thiếu đường trả về):** khi thân không có `tail` (hoặc đuôi là `⎇` thiếu `⇝`) và kiểu trả về ≠ `()`, lối "rơi khỏi cuối hàm" được hạ thành `Unreachable` có đánh dấu `FallOff`; nếu khối đó **tới được từ entry** → E0307 tại cuối thân hàm. `⏎` ở mọi nhánh làm khối cuối không tới được → không lỗi. Mẫu `E0307_missing_return`, `E0307_trailing_semicolon` đã có.
- **b. Hàm `→ !` (ADR-018 điểm 3):** chứng minh *không có terminator `Return` nào tới được* (cả `⏎` tường minh lẫn rơi cuối). Lời gọi hàm `→ !` là `Call{target: None}`; vòng `⟳ { }` không có `⊠` không có cạnh ra. Có `Return` tới được → E0307 (cùng mã, thông điệp riêng). Chỉ gấp hằng nghĩa đen `true`/`false` ở điều kiện `⟳ cond`/`⎇` (không const-prop, không interval — đó là M7): `⟳ true { }` coi như vô hạn; `⟳ cond { }` với `cond` bất kỳ khác thì có cạnh ra, và `→ !` kèm vòng đó bị từ chối (đóng — fail-closed).
- **c. Match đầy đủ:** ĐÃ làm ở M4 (E0305), không lặp lại (plan §M5 liệt kê trước khi quyết định đó).
- **d. E0306 — cần quyết (Q25):** (A) **giữ ngữ pháp, nghỉ hưu E0306** ở Phase 1 (ghi "dành riêng, không có nguồn kích hoạt"), dataflow `MaybeUninit` vẫn dựng vì M6 cần cho E0401; test E0306 bằng CFG dựng tay ở mức thư viện — *không* thoả quy tắc "mỗi mã ≥3 mẫu fail" nên cần ngoại lệ được ghi. (B) **thêm khai báo trơn** `μx: T;` (gán sau): E0306 thành mã thật, có ≥3 fail/≥3 pass; phải sửa ngữ pháp + gt-ast + parser + fmt + resolver + types (đổi ngôn ngữ — cần duyệt). (C) bỏ mã E0306 khỏi bảng. **Đề xuất A:** không mở rộng ngữ pháp chỉ để có một mã; lợi ích khai báo trơn thấp khi `⎇` là biểu thức.

### 5. (e) MIR dạng text ổn định
Dạng một-dòng-một-lệnh, đánh số cục bộ/khối theo THỨ TỰ TẠO của bộ hạ-xuống (tất định), in khối theo chỉ số, không in địa chỉ/băm/vị trí tuyệt đối:
```
fn main::f(_1: i32, _2: &'#0 [i32]) -> i32 {
    let _0: i32;                 // kết quả
    let _3: i32;                 // user `x`
    bb0: {
        StorageLive(_3);
        _3 = Add(copy _1, const 1_i32);
        _4 = Len((*_2));
        switchInt(move _5) -> [0: bb2, otherwise: bb1];
    }
}
```
`'#n` là biến region; `copy/move/const` tường minh; tên người dùng chỉ ở chú thích. Golden dùng cơ chế snapshot sẵn có của repo (`GRIT_UPDATE_SNAPSHOTS=1`, đọc `git diff`), không thêm `insta` (ADR-009 — plan nhắc `insta` nhưng repo đã chọn tự viết). Mọi thay đổi định dạng là thay đổi có chủ đích của snapshot.

### 6. (f) Cắt phạm vi và thứ tự làm (TDD)
Không làm: borrow check, region inference, interval/Obligation, hạ hợp đồng, cờ drop (elaboration), tối ưu MIR, codegen. Thứ tự: (1) `TypeDb` + `is_copy/needs_drop` ở gt-types; (2) crate `gt-mir`: kiểu + printer + validator + test; (3) hạ xuống theo nhóm cấu trúc (biểu thức → khối/biến → rẽ nhánh/vòng → match → gọi/phương thức → thoát phạm vi/drop) mỗi nhóm có golden; (4) `gt-dataflow` + test đặc tả trên CFG dựng tay (kết quả cố định, plan M5); (5) E0307/`→ !`; (6) corpus: mọi mẫu `pass` hạ được và qua validator; mọi `fail` E0307 đúng mã; docs/errors cho E0307 (≥3+≥3). Fail-closed: MIR chỉ dựng khi M4 sạch; lỗi hạ-xuống bất thường là ICE (E9901), không bao giờ bỏ qua hàm.

### 7. Bù cho việc không đột biến (đề xuất)
1. **Validator MIR** (hàm thuần, chạy sau mỗi lần hạ trong test và ở chế độ debug): mọi khối kết thúc bằng terminator; mọi `Local/BB/BorrowId` hợp lệ; `StorageLive/Dead` cân trên mọi đường (mỗi đường entry→Return); mỗi biến dùng đã `StorageLive`; kiểu `Assign` khớp; `Ref` ↔ `BorrowData` một-một; vị trí nguồn có mặt. Chạy trên TOÀN BỘ corpus pass + ca golden.
2. **Test ngữ nghĩa:** thông dịch MIR cỡ nhỏ (số nguyên, bool, tuple, struct/enum, `⎇ ⌥ ⟳`, gọi hàm) + bộ sinh chương trình ngẫu nhiên tất định tự tính kết quả mong đợi bằng Rust; hạ → thông dịch → so sánh (đúng ý "bảo toàn ngữ nghĩa khi hạ MIR" của plan §9). Bắt lỗi nhất quán mà golden không bắt.
3. Golden CFG + test thuộc tính dataflow (mục 3).
Ước lượng: thông dịch ~1 ngày, validator ~0,5 ngày — rẻ hơn rất nhiều so với một lỗi MIR lọt xuống M6.

### 8. Cần Giang chốt
Q25 (E0306: A/B/C — đề xuất A), Q26 (có trait `Drop`? đề xuất `#lang(drop)`, `⊐ Drop for T` chỉ trong lib/core; `Arena` luôn `needs_drop`; không cờ drop ở M5), Q27 (không crate `gt-hir`), Q28 (autoref muộn + kéo dài tạm của `≔ &e`), Q29 (hợp đồng chưa hạ ở M5), và `TypeDb` ở gt-types (mục 1).

### 9. Quyết định của Giang (2026-10-06) và bổ sung bắt buộc trước khi code — mục này THẮNG các mục 0–8 nếu khác
- **Q25 → A.** KHÔNG thêm khai báo trơn (D3 cấm biến chưa khởi tạo). **E0306 đã nghỉ, không tái sử dụng số**; rút khỏi `error_codes.md` và `gt-diag`. Khởi tạo chắc chắn là **bất biến của MIR**: vi phạm là bug compiler → ICE (E9901), không phải lỗi người dùng; test bằng CFG dựng tay. Mở lại nếu Phase 2 thêm khởi tạo trì hoãn.
  *Chỗ cần nói rõ (của tôi):* bất biến này phải bỏ qua **move**. Sau `y ≔ x` (move) thì `x` "chưa khởi tạo" theo MaybeUninit, và dùng lại `x` là lỗi NGƯỜI DÙNG E0401 (M6), không phải ICE. Vậy kiểm bất biến ở M5 = "mọi lần đọc một local đều có một lần GÁN (không tính move) trên mọi đường kể từ `StorageLive`"; phân tích MaybeUninit có tính move được dựng sẵn cho M6 nhưng KHÔNG sinh lỗi ở M5. Nếu gộp hai cái, mọi use-after-move sẽ thành ICE ở M5.
- **Q26.** `#lang(drop)` (thêm vào danh sách lang item của TCB). MIR giữ `Drop` tường minh, KHÔNG elaborate (elaboration chỉ cho codegen M10). Phase 1 không có `⊐ Drop for T` do người dùng viết: ngoài lib/core là **E0313** (kiểu lang dùng sai — cùng họ với `⊐ Copy for Cap`; mở rộng nghĩa của E0313, ghi vào bảng mã). `needs_drop(ty)`: ADT có impl `Drop` (lib/core), `Arena` (luôn), tuple/mảng/ADT chứa thành phần needs_drop; tham số kiểu `T` → **coi là needs_drop** (MIR đa hình phát `Drop(T)`, instance không cần drop thì codegen bỏ). `Copy` và `&T`/`&!T`/nguyên thuỷ không bao giờ needs_drop.
- **Region:** duyệt "biến region do M6 suy luận" + bảng vị trí region theo từng local (mục 2).
- **Q27.** Không tạo `gt-hir` — **hoãn, không phải bỏ**. Bước hạ MIR là nơi DUY NHẤT đọc AST + bảng của `TypesOutput`; mọi pass sau (M6–M10) chỉ đọc MIR (+ `TypeDb`). GRIT_PLAN §6.1 và crates/TASK.md đã cập nhật.
- **Validator + thông dịch MIR (duyệt có điều kiện):** (a) là **công cụ test, không nằm trong TCB**: thông dịch và bộ sinh chương trình chỉ ở `crates/gt-mir/tests/support/` (không biên dịch vào thư viện); validator là hàm thư viện chỉ có thể TỪ CHỐI (ICE), không thể làm một chương trình sai được chấp nhận, và cũng không được tin. (b) **Đối chứng độc lập:** bộ sinh chương trình ngẫu nhiên TỰ TÍNH kết quả kỳ vọng bằng Rust trong lúc sinh (không dùng chính bước hạ MIR làm chuẩn). (c) Phạm vi: số nguyên, bool, rẽ nhánh, vòng lặp, gọi hàm, struct/tuple/enum. (d) Thông dịch hiểu `Assert`: điều kiện sai ⇒ **abort** (kết quả "abort(loại)"), bộ sinh cũng tính được khi nào chương trình abort (tràn, chia 0, chỉ số) để so.
- **Q28 (duyệt).** Autoref muộn. **Kéo dài tạm — luật cú pháp:** trong câu lệnh `tên [: T] ≔ E ;`, nếu E (bỏ ngoặc) có dạng `&V` hoặc `&!V` và V **không phải biểu thức chỗ** (biến, `self`, `.trường`, `[chỉ_số]`, `*e`), thì biến tạm giữ giá trị V sống tới **cuối khối chứa câu lệnh** (StorageDead ở cuối khối, theo thứ tự ngược khai báo cùng các biến khác). Mọi trường hợp khác (kể cả `&V` lồng trong tuple/struct literal/đối số) tạm chết ở cuối câu lệnh. Chặt hơn Rust (Rust kéo dài cả trong `(&V, …)`, `S { f: &V }`); nới sau được, siết thì khó.
- **Q29 (duyệt).** Hợp đồng/lượng từ hoãn sang M7. Không dùng `insta`/`proptest` (duyệt).
- **Bổ sung 1 — không unwind, không cleanup (D3, panic = abort).** MIR không có cạnh unwind và không có khối cleanup; `Call` chỉ có MỘT đích (`target`), không có đích "khi panic". *Chỗ tôi sửa trong lệnh:* điểm phân kỳ là lời gọi tới hàm `→ !` — biểu diễn bằng `Call { target: None }` (không có khối sau), KHÔNG cần khối `Unreachable` theo sau. `Unreachable` chỉ dùng cho chỗ **không tới được do cấu tạo** (nhánh rơi của `⌥` đã được M4 chứng minh vét cạn; lối rơi cuối hàm `→ !`/hàm có E0307 đã báo). Và M10 **phải hạ `Unreachable` thành abort (trap), KHÔNG phải `unreachable` của LLVM** (UB): nếu chứng minh của compiler sai thì chương trình dừng, không chạy tiếp vào hành vi không xác định — đúng tinh thần fail-closed. Thông dịch MIR: tới `Unreachable` = lỗi test (bug compiler).
- **Bổ sung 2 — `Assert` có từ M5.** `Terminator::Assert { cond: Operand, expected: bool, kind: AssertKind, target }`; sai ⇒ abort. `AssertKind = Overflow(BinOp, a, b) | OverflowNeg(a) | DivisionByZero(a) | RemainderByZero(a) | IndexOutOfBounds { len, index } | CastLossy { from: Ty, to: Ty }` (mỗi loại mang toán hạng để M7 dựng Obligation). Bước hạ MIR phát `Assert` cho MỌI chỗ có nghĩa vụ theo semantics §2/D1/D2: `+ - *` nguyên thường (`CheckedBinaryOp` cho `(giá trị, tràn)` rồi `Assert(!tràn)`), `/ %` (chia 0, và `MIN / -1` với kiểu có dấu), `-x` có dấu, chỉ số mảng/slice (`Len` + so sánh), `as` có thể mất thông tin (thu hẹp, đổi dấu, thực→nguyên). `+% +^ +?` và số thực không có `Assert`. M7 quyết giữ (runtime check + N0601) hay xoá (đã chứng minh); MIR không đổi.
- **Bổ sung 3 — thứ tự đánh giá: trái sang phải** (ghi vào semantics §3a): toán hạng trái rồi phải (`∧ ∨ ⇒` ngắn mạch); lời gọi: callee rồi đối số theo thứ tự; phương thức: các toán hạng của chỗ người nhận (vd chỉ số) rồi đối số, rồi mới tạo khoản mượn autoref (Q28); tuple/mảng/struct literal: theo thứ tự VIẾT trong nguồn (không theo thứ tự khai báo trường); `chỗ ← giá_trị`: các biểu thức con của CHỖ (chỉ số, deref) trước, rồi giá trị, rồi ghi — **khác Rust** (Rust đánh giá vế phải trước với `=`); hệ quả: `a[i] ← f()` với `f` đổi `i` ghi vào vị trí theo `i` CŨ; `a[i] ← …` kiểm chỉ số (`Assert`) trước khi đánh giá vế phải.
- **Golden bắt buộc:** `⊠`/`⊡`/`⏎` xuyên nhiều phạm vi lồng nhau — `StorageDead`/`Drop` theo thứ tự NGƯỢC khai báo, không thiếu, không thừa, trên MỌI đường thoát (validator kiểm cân bằng trên mọi đường; golden khoá thứ tự).

## ADR-022 — Các quyết định phát sinh khi cài M5 (Giang DUYỆT 2026-10-06, Q34; kèm Q24f và `TypeDb`)
1. **Lỗi ngữ nghĩa có sẵn từ M4: `a..=b` làm GIÁ TRỊ mất "gồm b".** `m ≔ 1..=2` (mẫu pass 23 đã duyệt) có kiểu `Range<i32>` giống hệt `1..2`, nên `⟳ i in m` sẽ lặp thiếu phần tử cuối. Test cũ của M4 còn KHOÁ đúng cái sai đó (`1u8..=9` → `Range<u8>`). Sửa: lang item mới **`#lang(range_inclusive)`** (`RangeInclusive<T> { start, end }`); `a..=b` có kiểu này, lặp/`∈` hiểu cả hai. *Cần duyệt:* thêm vào danh sách lang item của TCB (GRIT_PLAN §3.3) — tôi đã cài vì không có cách hạ MIR đúng nếu thiếu; nếu bác thì phải cấm `a..=b` làm giá trị (đổi luật ngôn ngữ, mẫu 23 sai).
2. **Giao diện gt-types → MIR (ADR-020 §1):** `TypesOutput` thêm `db: TypeDb` (bảng ADT/trait/chữ ký/impl/lang + `is_copy_resolved`, `needs_drop`, `sig_by_node`), `sites` (mỗi chỗ dùng hàm: đích, đối số kiểu đã giải, `self`, số lần autoderef), `bodies`, `def_by_node`, `file_names`, `scope_of`. Không đổi hành vi M4 (test cũ giữ nguyên, trừ mục 1).
3. **Khoá hàm impl ổn định:** `module::Kiểu::hàm` và `module::<Kiểu as Trait>::hàm` thay cho `impl#<NodeId>::hàm` (cũ phụ thuộc NodeId: golden vỡ khi prelude đổi).
4. **Biến tạm của biểu thức ĐUÔI một khối chết ở cuối khối** (không phải cuối câu lệnh bao ngoài như Rust): `x ≔ { &mk() };` sẽ bị M6 coi là dangling. Chặt hơn Rust; nới sau được.
5. **Người nhận theo giá trị bị move SAU đối số** (cùng nguyên tắc autoref muộn, Q28): `x.consume(x.len())` hợp lệ (Rust từ chối). Hệ quả ngữ nghĩa nhất quán với "đối số đánh giá trước khi người nhận bị tiêu thụ".
6. **MIR M6 nhận chỉ gồm khối TỚI ĐƯỢC** (bước hạ bỏ mã chết sau `⏎ ⊠ ⊡`/lời gọi `→ !` và đánh số lại khối + khoản mượn). `Drop` phát vô điều kiện cho mọi biến cần drop ở cuối phạm vi, kể cả khi giá trị đã bị move (`_0 = move _1; drop(_1)`): elaboration (M10) bỏ đi; M6 dùng MaybeUninit để biết drop đó là no-op.
7. **Bất biến "đã gán trước khi đọc" bỏ qua move và `Drop`** (đã nói ở ADR-020 §9): drop một chỗ có thể chưa khởi tạo là hợp lệ; dùng sau move là E0401 của M6.
8. **Chưa hạ ở M5 → ICE E9901 (không bao giờ lặng lẽ bỏ hàm):** lượng từ ngoài hợp đồng (M7), hàm tạo biến thể có trường dùng như giá trị (`f ≔ Some;`), phương thức trait dùng như giá trị, `⟳ c in 'a'..='z'` (range ký tự). Không mẫu nào của corpus dùng các dạng này (test kiểm).
9. **`→ !` "thật sự phân kỳ":** kiểm ở MIR (không `Return` nào tới được) — nhưng M4 đã buộc thân có kiểu `!` nên KHÔNG có chương trình nguồn hợp lệ nào kích hoạt nhánh này; nó là lưới an toàn, test bằng CFG dựng tay.

## ADR-023 — M6: borrow checker (Giang DUYỆT 2026-10-06 — xem mục 10, 11 bổ sung)
**Phạm vi:** crate `gt-borrowck` đọc MIR của M5 (`gt-mir`) + `gt-dataflow` + `RegionSig`/`TypeDb` của gt-types; không đọc AST. Mã lỗi E0401–E0406 (+ đề xuất ở §8). Đột biến ĐẦY ĐỦ (chính sách: M6 có đột biến toàn crate).

### 0. Những chỗ cần nói thẳng trước khi duyệt
1. **MIR của M5 còn thiếu MỘT thứ M6 cần: reborrow ngầm khi truyền `&!T`.** Hiện `f(r)` với `r: &!T` sinh `move _r` — sau lời gọi `r` dùng lại sẽ là E0401, khác hẳn Rust (Rust tự chèn `&mut *r`). Đề xuất: bước hạ MIR chèn `Ref(Unique, (*r))` ở mọi điểm ép kiểu (đối số, `≔` có chú thích kiểu, `⏎`) khi giá trị là một CHỖ kiểu `&!T`; tương tự cho `&T` không cần (Copy). Đây là sửa MIR, làm ĐẦU TIÊN của M6, có golden/validator. (Đúng điều lệnh M5 muốn tránh — tôi nêu vì phát hiện khi thiết kế M6, không phải khi thiết kế MIR.)
2. **Không thể cấm move một phần ở Phase 1** dù mới nghe có vẻ đơn giản hơn: bước hạ `⌥` gán biến của pattern bằng cách move TRƯỜNG của scrutinee (`p ≔ move (_1 as Some).0`). Cấm move một phần ⇒ `⌥ o { Some(p) ↦ dùng(p), None ↦ … }` với `p` không Copy bị từ chối. Xem §3.
3. **"Quy tắc phiên bản của Arena"** — tôi hiểu là: mọi thao tác làm Arena sang "phiên bản" mới (reset/clear, move, drop) VÔ HIỆU mọi tham chiếu đã cấp từ phiên bản cũ. Nếu ý Giang khác (vd đếm thế hệ lúc chạy), cần nói lại; §5 viết theo cách hiểu tĩnh này.
4. **Bảng mã E04xx hiện có không đủ phủ hai lỗi phổ biến:** "giá trị bị mượn không sống đủ lâu" khi KHÔNG phải trả về (Rust E0597: `r` ở phạm vi ngoài mượn `x` ở phạm vi trong) và "move ra khỏi tham chiếu/chỉ số" (Rust E0507). Đề xuất ở §8 (Q31).

### 1. Thuật toán: NLL theo liveness + ràng buộc region, tập khoản vay
- **Biến region:** mọi vị trí region trong `LocalDecl.regions` + region của mỗi `BorrowData` (M5 đã cấp). **Region phổ quát** (của chữ ký: `Named`, `Anon(n)` của đầu vào, `'static`) chứa MỌI điểm của thân + điểm kết thúc của riêng nó (`end('a)`).
- **Giá trị region** = tập điểm CFG (`Location`) + tập `end(..)`. Giải bằng lan truyền tới điểm cố định (khung gt-dataflow cho liveness; lan truyền ràng buộc bằng worklist tất định).
- **Ràng buộc** (NLL Rust 2018, không phụ thuộc vị trí cho `outlives`):
  - *Liveness:* nếu local `x` sống tại điểm P (gt-dataflow `Liveness`, có tính drop-use) thì mọi biến region trong kiểu của `x` chứa P.
  - *Gán:* `dst = rvalue` sinh `'src_i : 'dst_i` theo từng vị trí region tương ứng (hiệp biến cho `&`; với `&!T` bất biến theo `T` ⇒ ràng buộc hai chiều cho region bên trong `T`).
  - *Mượn:* `dst = &'b place` sinh `'b : 'dst_0`; nếu `place` đi qua `*p` với `p: &'p T` thì `'p : 'b` (reborrow không sống lâu hơn tham chiếu gốc).
  - *Lời gọi:* khởi tạo `RegionSig` của callee với biến mới cho từng tên/vị trí ẩn (`Static` → `'static`); `'arg : 'param` cho mỗi vị trí của mỗi đối số; `'ret : 'dst` cho đích.
  - *Trả về:* `'_0 : 'out_i` với region đầu ra phổ quát ⇒ mọi khoản vay chảy vào `_0` phải chứa `end('out)`.
- **Khoản vay (loan):** mỗi `BorrowData` = (chỗ, Shared|Unique, region). Khoản vay **còn hiệu lực** tại P nếu P ∈ giá trị region của nó và chưa bị *kill* (gán đè toàn bộ local gốc của chỗ, hoặc `StorageDead` của local đó). Tập khoản vay hiệu lực tính bằng gt-dataflow (tiến, hợp: gen ở `Ref`, kill như trên, lọc theo giá trị region).
- **Kiểm truy cập:** ở mỗi điểm, mỗi truy cập vào chỗ X (đọc nông/sâu, ghi, move, `Drop`, `StorageDead`) đối chiếu các khoản vay hiệu lực *chồng lấn* X (tiền tố/hậu tố theo phép chiếu; `Index` coi như chồng lấn mọi phần tử):
  - tạo `&!` khi có khoản vay khác chồng lấn còn hiệu lực ⇒ **E0402** (khoản kia `&!`) / **E0403** (khoản kia `&`); tạo `&` khi có `&!` chồng lấn ⇒ **E0403**;
  - ghi / move ra khi có khoản vay chồng lấn ⇒ **E0406**;
  - `StorageDead`/`Drop` của local khi có khoản vay hiệu lực mà region chứa điểm sau đó (khoản vay sống quá biến) ⇒ **E0404** (nếu region phổ quát/chảy vào `_0`: trả tham chiếu tới local) hoặc **E0405** nếu local có kiểu `Arena` (`Lang::Arena`); trường hợp không trả về nhưng sống quá ⇒ mã đề xuất ở §8.
  - đọc một move path có thể chưa khởi tạo (gt-dataflow `MaybeUninit`) ⇒ **E0401**; `Drop` của chỗ có thể chưa khởi tạo KHÔNG lỗi (no-op sau elaboration).
- **Đánh đổi:** NLL 2018 có dương tính giả đã biết ("problem case #3": trả tham chiếu có điều kiện qua nhiều nhánh) mà Polonius sửa được. Polonius chính xác hơn nhưng phức tạp gấp nhiều lần và chưa ổn định ở chính Rust. **Đề xuất NLL 2018**, ghi KNOWN_LIMITATIONS các dương tính giả; mọi dương tính giả là chặt hơn (an toàn), không phải lỗ hổng.

### 2. Reborrow
- Tường minh `&*p`, `&!*p`: một khoản vay mới trên `(*p)` với `'p : 'b`. Mượn duy nhất qua `p: &T` (`&!*p`) là E0308 của M4 (đã có).
- Ngầm (đề xuất §0.1): đối số, `≔` có chú thích kiểu `&!T`, `⏎`. Autoref của phương thức đã tường minh trong MIR (autoref muộn, Q28) và tự là reborrow khi người nhận đi qua `*`.
- Khoản vay qua reborrow chặn truy cập vào `p` (gốc) như khoản vay trực tiếp, cho tới khi reborrow hết hiệu lực (NLL: lần dùng cuối).

### 3. Move một phần (struct/tuple)
- **Đề xuất: CHO PHÉP** move ra khỏi trường của một local (struct/tuple, và trường của biến thể sau `Downcast` — chính là gán biến trong `⌥`), theo move path của gt-dataflow (đã có). Dùng lại trường đã move hoặc cả local ⇒ E0401; dùng trường KHÁC chưa move ⇒ hợp lệ (như Rust).
- **Cấm** (như Rust): move ra khỏi chỗ đi qua `*` (tham chiếu, con trỏ thô) hoặc `[i]`/lát; move một phần khỏi giá trị có `⊐ Drop` (lib/core) vì drop của nó cần cả giá trị. Mã: đề xuất §8 (E0407).
- **Vì sao không cấm hẳn:** xem §0.2 — match trên dữ liệu không Copy sẽ không viết được.

### 4. Mượn qua lời gọi hàm theo `RegionSig`
- Ở mỗi `Call`, `RegionSig` của callee (M4.5, kể cả `Holder<'a>` của ADR-021) được khởi tạo bằng biến region MỚI: cùng tên ⇒ cùng biến (vd `ƒ pick<'a>(x: &'a T, y: &'a T) → &'a T` buộc kết quả sống không lâu hơn GIAO của hai đầu vào); `Anon(n)` ⇒ mỗi vị trí một biến; `Static` ⇒ `'static` (M6 kiểm thân hàm loại này thật sự chỉ trả dữ liệu `'static` — Q24d).
- Callee qua trait (`Callee::TraitMethod`) dùng `RegionSig` của thành viên TRAIT (đã kiểm khớp với impl ở M4 về kiểu; về region: thành viên impl phải có cùng `RegionSig` sau đổi tên — kiểm ở M6, lỗi là E0311 mở rộng hoặc mã mới, xem Q31).
- Khoản vay của đối số chưa kết thúc khi hàm trả về nếu region của nó chảy vào đầu ra (vd `first(&v)` trả `&T` ⇒ `v` còn bị mượn tới lần dùng cuối của kết quả).

### 5. Arena và "phiên bản" (theo cách hiểu ở §0.3)
- `a.alloc(x)` = khoản vay **chung** trên `a` (chữ ký `alloc(&'r self, …) → &'r T`); mọi tham chiếu cấp ra mang region của khoản vay đó.
- Thao tác tạo "phiên bản mới" của Arena cần `&!a` hoặc move/drop `a`: `reset(&!self)`/`clear(&!self)` (lib/core M12), gán đè `a`, move `a`, `Drop`/`StorageDead` của `a`. Mỗi thao tác này xung đột với mọi khoản vay chung còn hiệu lực trên `a` ⇒ tham chiếu từ phiên bản cũ còn được dùng sau đó là lỗi: **E0405** (khi xung đột với drop/StorageDead/move — tham chiếu thoát khỏi Arena) và **E0403** (khi xung đột với `&!a` của reset/clear — chọn E0403 để không thêm mã; hoặc dùng E0405 cho mọi trường hợp có `Lang::Arena`, Q32).
- Arena là tham số `a: &'r Arena`: trả `&'r T` hợp lệ (region phổ quát `'r`); Arena cục bộ: trả tham chiếu vào nó ⇒ E0405.

### 6. Nới hay chặt hơn Rust (và hệ quả)
| Điểm | So với Rust | Hệ quả |
|---|---|---|
| Autoref muộn (Q28) thay mượn hai pha | **Nới hơn** | `v.push(v.len())`, `x.consume(x.len())` hợp lệ; nghĩa xác định: đối số trước. Không có chương trình mất an toàn bộ nhớ. |
| Phép gán: chỗ trước, giá trị sau (semantics §3a) | Khác | `a[i] ← f()` ghi theo `i` cũ; borrowck xét theo đúng thứ tự MIR. |
| Elision chặt, không `'a: 'b` (ADR-019/021) | **Chặt hơn** | Một số chữ ký hợp lệ chưa viết được (KNOWN_LIMITATIONS). |
| Tạm của đuôi khối chết ở cuối khối (ADR-022 §4) | **Chặt hơn** | `x ≔ { &mk() };` lỗi (Rust chấp nhận). |
| NLL 2018, không Polonius | Bằng Rust 2018 (chặt hơn Polonius) | Dương tính giả "problem case #3". |
| Reborrow ngầm chỉ ở đối số/`≔ : &!T`/`⏎` | Hẹp hơn Rust một chút | Một số chỗ cần viết `&!*r` tường minh. |
| Move một phần | Bằng Rust | — |
| Arena: mọi thao tác "phiên bản" xung đột tham chiếu cũ | Tương đương lifetime của Rust với `&mut self` | Không có kiểm lúc chạy. |

### 7. Corpus (tiêu chí hoàn thành plan M6): ≥150 ca XẤU chặn đúng mã, ≥150 ca ĐÚNG không chặn nhầm
Mỗi nhóm có cả biến thể trong nhánh `⎇`, trong `⌥`, trong vòng lặp (qua cạnh lùi), qua lời gọi, qua phương thức, và qua nhiều phạm vi lồng nhau. Số tối thiểu:
| Nhóm | Xấu (mã) | Đúng tương ứng |
|---|---|---|
| Dùng sau move (cả local, một phần, trong vòng lặp, sau lời gọi, sau `⌥` move trường) | 30 (E0401) | 30 (move rồi gán lại; dùng trường khác; Copy) |
| Hai `&!` chồng nhau (trực tiếp, qua trường/chỉ số, qua reborrow, qua phương thức `&!self`) | 20 (E0402) | 20 (NLL: lần dùng cuối trước khi mượn lại) |
| `&!` chồng `&` | 20 (E0403) | 20 |
| Trả tham chiếu tới local/tạm/tham số theo giá trị | 15 (E0404) | 15 (trả tham chiếu từ tham số; `'static`) |
| Tham chiếu thoát Arena (trả về, sống quá phạm vi, sau reset/move/drop Arena) | 20 (E0405) | 20 (Arena là tham số; dùng trong phạm vi) |
| Gán/move khi đang bị mượn | 20 (E0406) | 20 |
| Sống không đủ lâu (không trả về), move ra khỏi tham chiếu | 15 (mã §8) | 15 |
| Mượn qua lời gọi theo `RegionSig` (`pick<'a>`, `Holder<'a>`, elision) | 15 (các mã trên) | 15 |
| **Tổng** | **≥155** | **≥155** |
Mọi dương tính giả/âm tính giả phát hiện về sau thêm vào corpus (plan). Thêm: test thuộc tính "thêm một lần dùng sau cùng vào chương trình đúng không làm mất lỗi cũ" và đột biến đầy đủ crate gt-borrowck.

### 8. Mã lỗi cần chốt (Q31)
- **Mở rộng nghĩa E0404:** "tham chiếu sống lâu hơn giá trị bị mượn" (gồm trả về tham chiếu tới local, và biến ở phạm vi ngoài giữ tham chiếu tới biến phạm vi trong). Hoặc thêm **E0408** riêng cho trường hợp không trả về. Đề xuất: **mở rộng E0404** (ít mã, cùng bản chất).
- **Mã mới E0407:** move ra khỏi chỗ đi qua `*`/`[i]`/lát, hoặc move một phần khỏi giá trị có `⊐ Drop`.
- Không cần mã mới cho Arena (E0405) hay reborrow.

### 9. Thứ tự làm (TDD) và kiểm chứng
(1) reborrow ngầm trong bước hạ MIR + golden (§0.1); (2) crate gt-borrowck: biến region, ràng buộc, giải; (3) khoản vay hiệu lực (dataflow); (4) kiểm truy cập → E0402/E0403/E0406; (5) E0401 từ MaybeUninit; (6) E0404/E0405 từ StorageDead/Drop; (7) lời gọi theo `RegionSig`; (8) corpus ≥155+≥155, docs/errors cho mọi mã E04xx (≥3+≥3); (9) đột biến toàn crate gt-borrowck, mọi đột biến sống sót có test mới. Thông báo lỗi chỉ ra: chỗ mượn, chỗ dùng xung đột, và lần dùng sau khiến khoản vay còn sống (NLL), với vị trí từ `SourceInfo`/`arg_spans` của MIR.

### 10. Duyệt của Giang (2026-10-06) và bổ sung — mục này THẮNG các mục 0–9 nếu khác
Giang duyệt theo bản tóm tắt; tôi đã đối chiếu từng điểm với mục 0–9: **không có điểm nào mâu thuẫn**. Hai chỗ làm rõ:
- **"Kiểu có Drop (hiện chỉ Arena)"** (ràng buộc E0407): ở §3 tôi viết "giá trị có `⊐ Drop`" — nay đúng là **kiểu có `⊐ Drop for` HOẶC là `Arena`** (`Lang::Arena`, cần drop dựng sẵn). Move một TRƯỜNG ra khỏi giá trị thuộc loại đó là **E0407**. Với kiểu KHÔNG có Drop, move một phần được phép; **cờ drop theo từng trường là việc của codegen M10** (elaboration, ADR-020 §9/ADR-022 §6): MIR của M5/M6 giữ `Drop` vô điều kiện cho cả local, M6 dùng MaybeUninit để biết phần nào đã move.
- **Q32 (mã khi xung đột với Arena):** tôi chọn **E0405 cho MỌI thao tác làm Arena sang "phiên bản" mới** — move, `Drop`/`StorageDead`, gán đè, và tạo `&!a` (reset/clear) — khi còn khoản vay tới tham chiếu cấp từ phiên bản cũ. Một quy tắc, một mã, đúng D27; E0402/E0403 không dùng cho Arena. (Giang duyệt "Arena theo nghĩa tĩnh" nhưng chưa chọn mã; nếu muốn E0403 cho `reset` thì nói.)

Quyết định đã duyệt: **NLL 2018** ("sound nhưng không complete, P5; Polonius xét ở Phase 2" — KNOWN_LIMITATIONS); **move một phần** + ràng buộc trên; **Arena tĩnh**; **reborrow ngầm sửa MIR ĐẦU M6, commit riêng "M6-mir: implicit reborrow"**; **mã lỗi: mở rộng E0404, thêm E0407** (đã đối chiếu `error_codes.md`: E0407/E0408 chưa dùng); bảng nới/chặt §6 (bắt buộc đầy đủ — thêm các dòng ở §11).

Làm thêm (Giang):
- **(a) Đột biến toàn crate gt-borrowck**, mọi đột biến sống sót có test mới.
- **(b) Oracle động** (công cụ test, NGOÀI TCB, độc lập với borrowck — không dùng lại mã phân tích của nó): thông dịch MIR có theo dõi khoản vay/move/Arena; bộ sinh chương trình ngẫu nhiên. Chương trình borrowck CHẤP NHẬN mà thông dịch phát hiện vi phạm = false negative thật: vào corpus vĩnh viễn + sửa borrowck. Chiều ngược lại (chương trình bị từ chối mà chạy sạch trên mọi nhánh) chỉ ĐO và báo cáo.
- **(c) Soundness hunting:** chương trình tấn công (alias qua reborrow/generic/match/vòng lặp, move một phần rồi dùng, mượn rồi reset Arena); mỗi cái thành test vĩnh viễn.
- **(d) Thống kê false positive** trên corpus đúng và trên các mẫu `pass` cũ, ghi HISTORY.md.

### 11. Chi tiết thiết kế bổ sung khi cài (cần ghi để review)
- **Phạm vi oracle động (nói thẳng giới hạn):** nó chỉ thấy vi phạm trên các ĐƯỜNG ĐÃ CHẠY (bộ sinh dùng tham số `c: bool` và chạy cả hai giá trị để phủ cả hai nhánh; vòng lặp có cận cố định) nên "oracle sạch" là bằng chứng KIỂM THỬ, không phải chứng minh. Vi phạm được định nghĩa bằng PHÂN TÍCH VẾT sau khi chạy (một khoản vay bị truy cập xung đột rồi còn được DÙNG về sau), không bằng liveness tĩnh.
- **Region trong ADT (THAY bởi §15):** không có ánh xạ trường → tham số lifetime (Ty không chứa region). Đọc/ghi trường của ADT dùng "bó" (mọi region của ADT outlive/được outlive bởi giá trị trường — chặt hơn, sound); gán nguyên giá trị ADT so khớp theo từng vị trí; biến thiên của ADT: hiệp biến nếu ADT không chứa `&!`/con trỏ thô/kiểu hàm (kể cả lồng), ngược lại bất biến. Hệ quả: một số chương trình hợp lệ có ADT giữ `&!` bị từ chối (KNOWN_LIMITATIONS).
- **Bound ngầm (implied bounds) KHÔNG dùng (THAY bởi §16):** `ƒ f<'a,'b>(x: &'a &'b T)` không ngầm có `'b: 'a`. Chặt hơn Rust.
- **Không "static promotion":** `&1`, `&CONST` trong thân hàm không tự thành `'static`; `ƒ f() → &i32 { &1 }` là E0404. (Chốt điểm mở của `regions.md` §5.) Literal chuỗi là `&'static str`.
- **Lỗi vi phạm region phổ quát** (vd `ƒ f<'a,'b>(x: &'a T, y: &'b T) → &'a T { y }`) báo **E0404** (tham chiếu không sống đủ lâu theo chữ ký).
- **Phép gán `chỗ ← v` qua `*p` không xung đột với khoản vay `p` đang giữ** (truy cập đi QUA chính khoản vay đó); thứ tự đánh giá theo MIR.
- **Bảng nới/chặt bổ sung (§6):** ADT bó/bất biến — chặt hơn; không implied bounds — chặt hơn; không static promotion — chặt hơn; `Drop` của ADT có tham chiếu giữ region sống tới điểm drop (không `may_dangle`) — chặt hơn; Arena gộp một mã E0405 — khác Rust (không có Arena); move một phần khỏi Arena/kiểu có Drop bị cấm — bằng Rust (E0509).


### 12. Trường khai `'static` và giá trị hàm (BCKSTATIC2, kiến trúc sư 2026-12-22, Giang có thể đảo)

Giữ bó §11 cho các slot thường, không ánh xạ trường sang tham số lifetime. `'static` không phải tham số. Mỗi slot khai `'static` trong trường struct hoặc biến thể enum, kể cả lồng trong đối số kiểu, tuple hay mảng, dùng riêng `static_r` khi đọc, ghi, mượn chung, mượn độc quyền và khớp mẫu. Khi dựng, slot toán hạng phải sống ít nhất bằng vùng đích tương ứng, hai chiều ở vị trí bất biến. Slot thường mà bó rỗng là ICE.

Khi chuyển hàm có tên thành giá trị, tham số nghịch biến và kết quả hiệp biến. Vì `Ty::Fn` không mang lifetime, từ chối E0404 nếu cần `'static` hoặc đồng nhất các vùng độc lập. Giữ đường bảo thủ ADR-042 cho lời gọi gián tiếp, buộc kết quả với mọi đầu vào. Chỉ ràng buộc ở điểm gọi là không đủ để bảo đảm chữ ký lúc chuyển thành giá trị.
**Bổ sung (BCKSTATIC3, kiến trúc sư 2026-12-22, Giang có thể đảo):** khi lấy hàm có tên làm giá trị, vùng kết quả `'static` được chấp nhận ở vị trí hiệp biến (`RegionSig.output_inv = false`; thiếu cờ thì coi là bất biến), vì nó mạnh hơn điều kiểu hàm hứa. Vị trí bất biến và mọi đầu vào `'static` vẫn bị từ chối.

### 13. Tổng quát vùng khi chọn impl trait (2026-12-22, kiến trúc sư, Giang có thể đảo)

Chọn impl qua ràng buộc trait dùng `Ty` đã xoá vùng. Vì vậy mỗi vị trí lifetime của kiểu đầu đề impl trait phải ghi một tham số lifetime riêng của impl, kể cả trong đối số kiểu lồng, tham chiếu và kiểu hàm. M4 báo E0311 nếu thiếu, lặp hoặc dùng `'static`. Áp dụng cả Drop và trait lang. Impl riêng giữ nguyên.

Ở đầu vào phương thức, ngoài các vùng do thay `Self`, chỉ nhận lifetime ẩn hoặc của chính phương thức. Impl được ghi `'static` tại một vị trí khi và chỉ khi trait cũng ghi `'static` tại đúng vị trí đó (bổ sung 2026-12-22, kiến trúc sư, trả lời Q89): bên gọi qua trait đã phải chứng minh `'static` theo chữ ký trait. Không đồng nhất các vùng trait để độc lập. Vẫn kiểm quan hệ kết quả với khoản mượn Self và phương sai như trước. Xem FB-TRAITLT-1 và FB-TRAITLT-2.

### 14. Giá trị hàm qua tham số kiểu (FNGEN, 2026-12-22, kiến trúc sư, Giang có thể đảo)

`Ty::Fn` không mang vùng, và trong thân generic tham số kiểu có 0 vị trí vùng, nên quan hệ mà giá trị hàm tạo ra (kết quả mượn từ tham số, ghi tham số này vào tham số kia) chỉ áp được tại nơi thế tham số kiểu: chữ ký lời gọi (kể cả tham số kiểu của impl) và khi dựng ADT có trường hàm. "Vị trí nhận" là kết quả của kiểu hàm, chỗ dưới `&!`/con trỏ thô, chỗ bất biến. Với một `Ty::Fn` khai báo có tham số kiểu được thế bằng kiểu mang vùng:

1. Không vị trí nhận nào chứa vùng: không ràng buộc (vd `ƒ(&T, &T) → bool`).
2. Có vị trí nhận: mọi vùng của các tham số kiểu trong kiểu hàm đó được đồng nhất hai chiều.
3. Có vị trí nhận và kiểu hàm có tham chiếu/lifetime của riêng nó ở đầu vào hoặc ở vị trí nhận, hoặc lồng kiểu hàm khác: từ chối E0404.

Bổ sung cùng ngày (đọc chéo bằng họ mô hình khác):
- Hàm generic nhận kiểu hàm nhắc tham số kiểu mà lấy làm GIÁ TRỊ (`g ≔ call_it`, `m ≔ mk`) bị E0404 khi tham số kiểu mang tham chiếu: kiểu của giá trị không còn ghi ràng buộc phải áp lúc gọi. Gọi trực tiếp vẫn được.
- Nới: tham chiếu riêng của kiểu hàm ở đầu vào chỉ bị từ chối khi kết quả mang vùng, hoặc khi có chỗ nhận CÙNG kiểu (đã xoá vùng) trong tham số kiểu. Lý do đúng: §12 đòi mọi vùng khai ở đầu vào của giá trị hàm độc lập, nên giá trị hàm chỉ buộc được hai vùng với nhau qua tham số kiểu của chính nó, và khi đó hai chỗ có cùng kiểu.

Bổ sung 2026-12-23 (FB-FNTRAIT-1, FB-IMPLREP-1; kiến trúc sư, Giang có thể đảo):
- Luật trên áp cả cho kiểu hàm trong chữ ký TRAIT, tại mỗi hàm của impl với `Self` là kiểu đầu đề. Vì nơi gọi qua tham số kiểu không biết impl đồng nhất vùng nào, kiểu hàm mà `Self` mang từ hai vùng trở lên ở đó bị E0404.
- Impl trait có tham số kiểu lặp trong đầu đề (`⊐<T> Sw for (T, T)`) vẫn được khai. Khi một ràng buộc `U: Sw` được đáp ứng bằng impl như vậy, kể cả sau ràng buộc của impl khác, mọi vùng trong kiểu thế cho `U` được đồng nhất tại nơi gọi. Bảo thủ: đồng nhất cả những vùng không nằm ở chỗ lặp.

### 15. Vùng của từng trường (AGGCOV, 2026-12-25, kiến trúc sư, Giang có thể đảo)

Thay "bó" của §11 và câu "không ánh xạ trường sang tham số lifetime" của §12. Bảng vùng của khai báo trường có từ §12, nên đọc, ghi, mượn hay khớp mẫu một trường chỉ dính đúng các vị trí vùng của ADT mà trường đó nhắc tới. `field_slots` duyệt khai báo bằng cùng hàm `walk` mà lời gọi dùng, nên thứ tự vị trí có một nơi định nghĩa. Trường nhắc vùng không phải của ADT, hoặc lệch số vị trí, là ICE.

Phương sai không đổi: `adt_invariant` vẫn tính cho cả ADT. Riêng phép DỰNG ADT thì mỗi trường là một phép gán bình thường theo phương sai của kiểu trường: giá trị vừa dựng chưa có bí danh, nên trường `key: &'a str` nhận khoản vay dài hơn dù ADT bất biến.

### 16. Lời hứa ngầm của kiểu (2026-12-25, kiến trúc sư, Giang có thể đảo)

Thay "implied bounds KHÔNG dùng" của §11. Kiểu `&'b T` chỉ có nghĩa khi mọi vùng trong `T` sống ít nhất bằng `'b`. `wf_index` gom các cặp đó từ một kiểu, kể cả trong tuple, mảng, đối số kiểu và trường của ADT (`▢ L<'s, 'a> { p: &'s C<'a> }` hứa `'a` lâu hơn `'s`). Con trỏ thô, kiểu hàm và trường đòi `'static` không hứa gì.

1. **Thân hàm** được dùng cặp của kiểu tham số và của kiểu trả về, đóng bắc cầu. Cặp của kiểu trả về mà đòi `'static` thì không: gọi qua giá trị hàm (§12) hay qua trait có impl trả `'static` thì nơi gọi không thấy nó.
2. **Nơi gọi** (hàm và phương thức trait) phải thoả cặp của mọi kiểu tham số và kiểu trả về đã thế; kiểu của mọi biến cục bộ cũng vậy, như rustc. Mọi phía dùng chung `wf_index`.
3. Gọi gián tiếp qua giá trị hàm đồng nhất mọi vùng vào và ra (§12, §14) nên thoả mọi cặp không có `'static`; đầu vào `'static` đã bị §12 từ chối.
4. ADT đệ quy: gặp lại cùng ADT trên đường duyệt thì dừng. Kiểu quá 4.096 nút: thân không được dùng lời hứa nào, nơi gọi phải đồng nhất mọi vùng.

Lỗ đã biết của Rust (rust-lang/rust#25860, nghịch biến của kiểu hàm làm mất lời hứa) không áp được ở đây vì điểm 3.

### 17. Mượn lại ngầm và gỡ khoản vay khi gán đè (2026-12-25, kiến trúc sư, Giang có thể đảo)

**Mượn lại ngầm** (mở rộng §0.1): một chỗ kiểu `&!T` được mượn lại `&!*chỗ` thay vì move ở mọi điểm mà rustc cũng ép kiểu: đối số, `⏎ e;` và đuôi hàm, vế phải của `←`, `x: &!T ≔ …`, trường khai kiểu `&!T` khi dựng struct hay biến thể; kể cả ở đuôi của nhánh `⎇`/`⌥`/khối. Trường khai kiểu tham số `T`, tuple, mảng và `x ≔ r;` không chú thích vẫn move (E0401/E0407 như cũ).

**Gỡ khoản vay:** gán đè một chỗ (không chỉ biến trần) làm mọi khoản vay đi qua một `*` nằm SAU chỗ đó hết hiệu lực, vì con trỏ cũ không còn ở đó: `self.rest ← &self.rest[1..]; self.step();`. Chỉ khi mọi nấc của chỗ đích chắc chắn trùng (trường, biến thể, `*`); có chỉ số hay lát thì không gỡ. Khoản vay của chính dữ liệu bị ghi (`r ≔ &!**s; **s ← 1;`) vẫn là E0406.

**Khoản vay chung sau `&`:** khoản `&` đi qua `*` của một `&T` không xung đột với truy cập nào vào biến dẫn tới nó (`tail ≔ &v.bytes[1..]; eat(v);`): không ai ghi được dữ liệu sau `&` (E0308), và vùng của `&T` đó đã giữ chủ thật bị mượn. Con trỏ thô cắt chuỗi như ở E0308. Giống `ignore_borrow` của rustc.

**`x ← vế phải`:** khi vế phải đọc qua `*` của một biến khác và `x` đã từng bị mượn, MIR chép vế phải ra biến tạm rồi mới ghi `x`, nên `r ≔ &x; x ← *r +% 1;` hợp lệ. Không nới bộ kiểm mượn: chương trình bằng đúng `t ≔ *r +% 1; x ← t;`, dạng mà M7 đã xử lý.

### 18. Phương sai theo TỪNG tham số (2026-12-25, Giang duyệt "mục 15.4" của PHASE2_ADR_DRAFTS)

Trước: một ADT chứa bất kỳ `&!`, con trỏ thô, kiểu hàm hay `Cell`/`Mutex`/`Atomic` thì MỌI tham số của nó bất biến, nên `L<'a> { Cons(Secret<u64>, Cell<u64>, &'a L<'a>) }` trên ngăn xếp bị E0404 oan. Nay `relate` hỏi `adt_variance`: từng tham số (lifetime rồi kiểu) bất biến khi nó đứng dưới `&!`, là đối số của kiểu lang `interior_mutable`, đứng ở vị trí bất biến của ADT khác, hoặc không trường nào nhắc tới; ADT có con trỏ thô hay kiểu hàm ⇒ cả ADT bất biến (`Vec` không đổi). Điểm bất động nhỏ nhất trên mọi ADT chạm tới được.

KHÔNG đổi: drop vẫn dùng mọi vùng trong kiểu (không có `may_dangle`); `sink_types`/`fn_use` (FB-C36, vị trí có thể NHẬN tham chiếu khi gọi hàm không rõ) vẫn dùng `adt_invariant` thô theo cấp ADT; `gt-types` `imut` (Send/Sync).

## ADR-024 — M6: oracle động, độ phủ bộ sinh, tấn công hai phía (theo lệnh của Giang 2026-10-06; ADR-023 §10b)
**Phạm vi:** công cụ TEST ngoài TCB, trong `crates/gt-borrowck/tests/` (`support/oracle.rs`, `support/progen.rs`, `oracle.rs`). Độc lập với mã phân tích của borrowck: không dùng `gt-borrowck`, `gt-dataflow`, liveness/tập khoản vay tĩnh; chỉ đọc cấu trúc MIR của `gt-mir`.

### 1. Định nghĩa vi phạm (phân tích vết, không phải liveness tĩnh)
Thông dịch MIR trên mô hình bộ nhớ có theo dõi. Mỗi `Rvalue::Ref` tạo một **khoản vay** (chỗ cụ thể, `&`/`&!`, cha = khoản vay của tham chiếu mà chỗ đi qua). Mọi **truy cập** (đọc, ghi, move, `StorageDead`/`Drop`/hết khung, tạo `&`/`&!`) vô hiệu mọi khoản vay chồng lấn mà truy cập không đi qua chính nó hay tổ tiên của nó (hậu duệ KHÔNG được miễn). Quy tắc xung đột: khoản vay `&!` xung đột với mọi truy cập; khoản vay `&` chỉ với ghi/move/chết/`&!` mới. **Vi phạm = giải tham chiếu mang một khoản vay (hoặc hậu duệ của nó) đã bị vô hiệu** (dùng tham chiếu đồng thời dùng mọi tổ tiên của nó). Thêm: đọc/mượn/ghi-trường giá trị đã move hoặc chưa gán; truy cập chỗ đã chết; move ra khỏi chỗ đi qua `*`/`[i]`; tham chiếu bị vô hiệu nằm trong GIÁ TRỊ TRẢ VỀ của một hàm (người gọi sẽ dùng nó). Arena: `alloc` trả ô mới với khoản vay là CON của khoản vay chung trên Arena; `reset`/move/drop/gán đè Arena vô hiệu khoản vay chung ⇒ E0405 (Q32).
Mỗi lần chạy tạo khoản vay MỚI theo từng lần thực thi `Ref` (vòng lặp không lẫn các lần lặp).

### 2. Bộ sinh và độ phủ (điều kiện: loại cấu trúc dưới ngưỡng thì CHƯA được tính là đã kiểm)
Chương trình = 1–3 "kịch bản" nối tiếp, mỗi kịch bản trong nhánh `⎇`/vòng lặp (≥2 lần lặp) hay trần; thứ tự hành động trong kịch bản NGẪU NHIÊN (nên nhiều chương trình vi phạm — cố ý). Hàm `entry(c, d, e: bool)` chạy cả 8 tổ hợp; mỗi tầng `⎇` lồng dùng điều kiện riêng (dùng chung một điều kiện làm nhánh `else` của `⎇ c` chứa `⎇ c` không bao giờ chạy — lỗi của bộ sinh đã gặp và sửa). Chín loại cấu trúc đo: `move`, `reborrow`, `borrow_in_loop`, `borrow_via_match`, `partial_move`, `arena_reset`, `call_regionsig`, `nested_struct`, `ref_flow` (tham chiếu chảy qua tuple/mảng/`Option`/`Hs`/`Hm` giữ `&!`/`&&`/hàm generic; thêm sau khi đột biến cho thấy ràng buộc region qua kiểu chưa được phủ) — mỗi chương trình mang tập thẻ do bộ sinh gắn khi dựng. Bộ sinh còn có hành động "gán/truyền tham chiếu sang biến khác" (thêm sau khi săn soundness tìm ra lỗ hổng mà 20 000 chương trình trước đó không phủ).
**Ngưỡng (kiểm bằng test, chỉ ở bản đầy đủ 20 000 chương trình):** mỗi loại phải có **≥ 300 chương trình mà borrowck CHẤP NHẬN và oracle chạy SẠCH** (nơi âm tính giả sẽ lộ ra) **VÀ ≥ 300 chương trình oracle thấy vi phạm** (độ nhạy của oracle trên loại đó). *Lý do:* "quy tắc ba" — với n mẫu độc lập, một lỗi có tỉ lệ ≥ p bị bỏ sót với xác suất (1−p)ⁿ; n = 300 và p = 1% cho < 5%. Con số 300 là lựa chọn của tôi, không phải suy ra từ lỗi đã biết. Chương trình sinh ra phải qua M4/M5 (nếu không là lỗi bộ sinh, test đỏ). Biến `GT_ORACLE_PROGRAMS=n` chạy bản nhanh (đột biến mã nguồn dùng); bản nhanh KHÔNG kiểm ngưỡng.

### 3. Tấn công hai phía
Lấy chương trình HỢP LỆ ở cả hai phía (borrowck chấp nhận ∧ oracle sạch ở 8 tổ hợp), áp MỘT phép đột biến ngữ nghĩa, kiểm cả hai phía: (a) chèn dùng sau move ngay sau một lần move cả biến (`E0401`); (b) chèn khoản vay thứ hai/truy cập xung đột giữa lúc tạo tham chiếu và lần dùng sau trong CÙNG khối (`E0402`/`E0403`/`E0406`, tuỳ loại khoản vay); (c) chèn `reset`/move/gán đè Arena giữa `alloc` và lần dùng sau (`E0405`). Vị trí chèn luôn nằm giữa hai lệnh cùng khối nên tới được khi khối chạy. **Mong đợi:** borrowck báo mã mong đợi VÀ oracle thấy vi phạm; mỗi loại tấn công cần ≥ 300 ca hai phía cùng bắt ở bản đầy đủ. Bất đồng = lỗi ở một trong hai phía (hoặc ở điều kiện tới-được của phép chèn) và làm test đỏ.

### 4. Hiệu chuẩn oracle trên corpus
Chạy `f` của mọi mẫu `bc` có tham số toàn `bool` (≤2): mẫu ĐÚNG phải 0 vi phạm; mẫu XẤU oracle phải thấy ≥ 80%. Phần oracle không thấy được liệt kê (đều có lý do: nhánh không chạy, chỉ số cụ thể, tham chiếu không được dùng, quy tắc tĩnh Drop).

### 5. Chỗ "tỉ lệ dương tính giả" cần đọc cẩn thận (nói thẳng, vì lệnh dùng nó như một con số)
"borrowck từ chối ∧ oracle sạch" **không** đồng nghĩa dương tính giả của borrowck: oracle chỉ thấy các đường đã chạy và dùng chỉ số/thân hàm cụ thể, còn borrowck là phân tích tĩnh, mô-đun hoá theo `RegionSig`, và NLL 2018 chủ ý chặt hơn (ADR-023 §1, §6, §11). Vì vậy báo cáo con số cùng PHÂN LOẠI theo nguyên nhân không-đầy-đủ đã biết: `RegionSig` (kết quả của `pick(&x,&y)` buộc với cả hai đối số dù thân chỉ trả `x`), chỉ số mảng (borrowck coi mọi chỉ số chồng lấn), vòng lặp có cận (mất khi lần lặp ≥ 2), và "KHÁC (cần xem tay)" — nhóm cuối phải bằng 0 hoặc từng ca được giải thích; mọi ca "KHÁC" là ứng viên lỗi và được đọc tay.
Ngược lại, "oracle sạch" chỉ là bằng chứng KIỂM THỬ cho chiều âm tính giả (không phải chứng minh): oracle thấy vi phạm ở n chương trình mà borrowck từ chối cho thấy độ nhạy, còn số âm tính giả = số chương trình borrowck chấp nhận mà oracle thấy vi phạm, và PHẢI bằng 0.

### 6. Giới hạn đã biết của oracle
Chỉ thấy vi phạm trên đường đã chạy; chương trình bộ sinh không có tham số tham chiếu ở `entry`, không số thực, không lời gọi qua trait; quy tắc tĩnh "move một trường khỏi kiểu có `⊐ Drop`" (E0407) không được mô hình hoá (thân hàm của prelude không chạy được — trusted intrinsic, ngoại trừ Arena được cài sẵn); chỉ số mảng chính xác theo giá trị cụ thể.

### 7. Bổ sung sau đột biến và săn soundness (ghi để review)
- **Lỗ hổng #1 (E0401):** ghi qua con trỏ/mảng đã move không bị báo (`check_uses` chỉ kiểm đọc). Sửa + `soundness.rs` + 3 mẫu corpus + hành động bộ sinh; tắt bản sửa thì oracle tự bắt 14/5 000.
- **Lỗ hổng #2 (E0404/E0403):** DỰNG một ADT bất biến (`Sl<'a> { s: &!'a &'a i32 }`) từ `&!p` chỉ ràng buộc hiệp biến ⇒ thu hẹp được region trong của `p` ⇒ ghi một tham chiếu ngắn qua ADT làm `p` treo, borrowck chấp nhận. Sửa: `Aggregate(Adt)` của ADT bất biến ràng buộc hai chiều với bó region của ADT. **Chi phí độ chính xác (sound, chặt hơn):** khoản vay `&!p` bị kéo dài bằng vòng đời của vùng tham chiếu bên trong (`use_i(*p)` sau khi dựng `Sl` là E0403 — Rust cũng từ chối `&'a mut &'a i32`). Do đột biến `adt_invariant` sống sót tìm ra; oracle không bắt được lúc đó vì bộ sinh chưa có ADT như vậy (bài học: oracle chỉ phủ cấu trúc bộ sinh sinh ra).
- **Bộ đếm phòng thủ (và fail-closed, M6-close):** mỗi chốt chặn phòng thủ trong `call_sig`/`walk`/`relate`/`setup_universals` khi bị chạm nay ghi ICE (`Gen::defend` ⇒ `check_body` trả E9901, nguyên tắc P3) — KHÔNG còn âm thầm rơi về đường bảo thủ hay bỏ qua quan hệ. `gt_borrowck::defensive_counters()` đếm số lần chạm; mọi test (corpus xấu/đúng, 20 000 chương trình ngẫu nhiên) khẳng định bằng (0, 0). **Bằng chứng kiểm thử, không phải chứng minh** rằng các chốt không với tới được bằng chương trình qua M4.
- **Luật bộ sinh (grit-contract §3.3, M6-close):** lỗ hổng #2 giờ có kịch bản riêng `adt_invariant` (loại thứ 10 của bảng độ phủ, ngưỡng ≥ 300 mỗi cột); tắt bản sửa ⇒ bộ sinh tự phát hiện 151 âm tính giả/5 000 chương trình. Dựng ADT dùng `ty_invariant` của kiểu ĐÃ THẾ (vd `Id1<Sl<'a>>` bất biến dù `Id1` hiệp biến).


## ADR-025 — M7: Obligation IR và bộ giải P1 (DỰ THẢO viết TRƯỚC khi code, 2026-10-07; CHỜ GIANG DUYỆT — chưa có dòng mã M7 nào)
**Phạm vi:** crate mới `gt-bounds` (đề xuất tên) đọc MIR của M5 (`Assert`, `Body.contracts`, literal) + dataflow; sinh **Obligation**, chạy bộ giải P1, xoá check chứng minh được, giữ check còn lại kèm ghi chú N06xx/N09xx hoặc báo ĐỎ E06xx/E09xx. Đây là **giao diện ổn định** sang Phase 2 (điều kiện 7 của cổng chuyển giai đoạn, GRIT_PLAN §7). Mọi đoạn "Đề xuất" bên dưới là ý kiến của tôi, KHÔNG phải quyết định.

### 0. Những chỗ nói thẳng trước khi duyệt (plan sai/thiếu/mâu thuẫn)
1. **Ví dụ `sum` ở GRIT_PLAN §4.3 (`xs[i]` được chứng minh từ `i < xs.len()`) KHÔNG làm được bằng miền khoảng thuần**, đúng như lệnh nhận xét: `xs.len()` không phải hằng, nên từ `i ∈ [0, MAX−1]` và `len ∈ [0, MAX]` không suy ra `i < len`. Cần **quan hệ giữa hai biến**. Đề xuất §3: miền khoảng + **zone** (ràng buộc hiệu `x − y ≤ c`). Với zone, ví dụ làm được đúng như plan viết (xoá check `xs[i]`; `i + 1` cũng xoá được vì `i < len ≤ MAX`; `s + xs[i]` còn check N0601). Hệ quả: plan §6.2 M7 ghi "miền khoảng" cần sửa thành "miền khoảng + zone (ràng buộc hiệu)"; ví dụ §4.3 giữ nguyên. (Cần Giang duyệt vì plan là nguồn sự thật.)
2. **"shift" và "unwrap trên None" của plan M7 chưa có cú pháp/lõi để sinh Obligation:** `docs/spec/symbols.md` (Q9) bỏ toán tử bit/dịch bit, chỉ có hàm `shl shr band …` trong `lib/core` (M12); `unwrap` cũng là hàm của `lib/core`. Hai nghĩa vụ này vì vậy là **tiền điều kiện `⊳` của hàm thư viện** (`⊳ n < bits`, `⊳ self là Some`) và đi qua cơ chế hợp đồng (§7). M7 cài cơ chế và test bằng hàm người dùng có `⊳ n < 32`; nối vào `shl/shr/unwrap` thật xảy ra ở M12. Plan M7 không sai nhưng dễ bị hiểu là M7 tự sinh chúng.
3. **Mâu thuẫn nhỏ semantics §8 vs D25:** §8 nói `⊲` "kiểm lúc chạy ở `dev`"; D25/fail-closed đòi nghĩa vụ chưa chứng minh mà kiểm được phải GIỮ ở mọi hồ sơ (nếu release bỏ thì lời hứa chưa chứng minh được tin cậy). Đề xuất: giữ ở mọi hồ sơ; hồ sơ chỉ đổi sanitizer. Cần xác nhận (Q36).
4. **Chưa có định nghĩa chính thức** của làm tròn `/` `%` trên số nguyên có dấu (thông dịch M5 dùng chia cắt về 0, dấu của `%` theo số bị chia). Đề xuất ghi vào semantics §2: cắt về 0, `%` cùng dấu số bị chia, `MIN / -1` và `MIN % -1` là tràn (Obligation `x ≠ MIN ∨ y ≠ −1`). Cần xác nhận (Q37).
5. **Không dùng tiên đề thêm về độ dài:** chỉ `len ≤ usize::MAX` (hiển nhiên theo kiểu). Không giả định `len ≤ isize::MAX` dù Rust có: đó là tiên đề về runtime phải nằm trong TCB; chưa cần cho `sum` (xem 1).
6. **Cổng cứng mục 7 điểm 9:** E0601 (literal ngoài phạm vi kiểu) là việc của M7 và chặn M9/`gritc build`; xem §6.

### 1. Cấu trúc Obligation (a)
```
Obligation {
  id:       ObId,          // ổn định: (khoá thân hàm, thứ tự sinh trong thân theo RPO + chỉ số trong câu lệnh); không phụ thuộc băm
  kind:     ObKind,        // Overflow{op,ty} | NegMin{ty} | DivZero | RemZero | DivOverflow{ty} (MIN/−1)
                           // | Index{len_atom} | SliceRange | CastLossy{from,to} | LiteralRange{ty}
                           // | Pre{callee} | Post | Invariant | QuantBounded | Custom(lib) ; mở rộng được, `#[non_exhaustive]`
  span, node, body,        // vị trí nguồn + NodeId + khoá thân (chẩn đoán, `--json`)
  at:       Location,      // điểm MIR (khối, chỉ số) — để Phase 2 đối chiếu đúng chỗ
  goal:     Prop,          // công thức cần chứng minh (xem dưới)
  hyps:     Vec<Prop>,     // GIẢ THIẾT tại điểm đó (điều kiện nhánh/vòng lặp, ⊳ của hàm này, bất biến suy ra), cùng ngôn ngữ Prop
  runtime:  Checkability,  // Checkable{via: AssertKind} | NotCheckable{why} (D25)
  status:   Status,        // Open | Discharged{by: Prover, cert: Cert} | DefinitelyFalse{witness} | Lowered{note: NCode}
}
Term = Int(ty, I256) | Var(VarId) | Len(Term)  // `len` của slice/mảng bất biến là nguyên tử thuần
     | Add|Sub|Mul|Div|Rem|Neg(Term..) | Cast(ty, Term) | Ite(Prop, Term, Term)
Prop = Le|Lt|Eq|Ne(Term, Term) | And|Or|Not|Implies | ForallB(var, lo, hi, Prop) | ExistsB(..)  // lượng từ CÓ BIÊN
```
`Var` là biến SSA-hoá theo điểm MIR (không phải `Local` thô) để `hyps` và `goal` cùng nghĩa; công thức KHÔNG chứa đối tượng của miền trừu tượng nên **bất kỳ bộ giải nào cũng đọc được** (SMT-LIB hoá trực tiếp: `Term` → bit-vector/integer, `Prop` → boolean). Đề xuất: số nguyên toán học (không modular) trong `Prop`; phép quấn vòng `+% -% *%` biểu diễn bằng `Cast`/`Rem` tường minh, không có ký hiệu riêng.
**Ranh giới Phase 1 / Phase 2:** Phase 1 sở hữu (i) sinh Obligation từ MIR, (ii) trích `hyps` từ dataflow, (iii) `trait Prover { fn prove(&mut self, ob: &Obligation, budget: Budget) -> Verdict }` với `Verdict = Proved(Cert) | Refuted(Witness) | Unknown`, (iv) bộ giải P1 là MỘT cài đặt của `Prover`, (v) chính sách hạ/xoá/báo. Phase 2 chỉ thay/chồng `Prover` (SMT, kernel chứng minh) và thêm giả thiết (bất biến vòng lặp `⋈`, hợp đồng), KHÔNG đổi `Obligation`/`Verdict`/chính sách. `Cert` ở Phase 1 là bản ghi nhỏ ("khoảng của x là [a,b] tại điểm P", "zone: x−y ≤ c") để một bộ kiểm độc lập kiểm lại; ở Phase 2 là chứng cứ SMT/kernel. `budget` đo bằng BƯỚC (D20), không phải giây.
**Đánh đổi:** công thức trung lập (+) chặn phụ thuộc vào miền, dễ nối SMT; (−) lặp lại một phần thông tin mà miền đã có, và phải dịch miền → `hyps` (làm một lần, kiểm bằng test "hyps ⊢ goal" ngược lại với bộ giải). Phương án thay thế "chuyển trực tiếp trạng thái miền sang Phase 2" gắn chặt giao diện vào zone — bị loại.

### 2. Mức mạnh của bộ giải P1 (b) — sẽ và KHÔNG chứng minh
**Đề xuất:** mỗi biến nguyên có (i) khoảng `[lo, hi]` bằng `I256` (§5), (ii) tập **zone** `x − y ≤ c` giữa biến nguyên và nguyên tử `len(·)`, đóng bao Floyd–Warshall (zone/DBM, Miné 2001), (iii) sự kiện nhánh/vòng lặp được cộng vào cả hai; (iv) `⊳` của hàm hiện tại là giả thiết.
**Sẽ chứng minh:** các Obligation `x < len`, `x + c < len`, `x ≤ y + c` khi suy ra được từ điều kiện nhánh/vòng lặp bằng bắc cầu và cộng hằng (ví dụ `sum`; hai biến chỉ số `i < j < len`; `n == len ∧ n > 0 ⇒ n−1 < len`); tràn của `i + 1` khi `i < len ≤ MAX`; phép toán trên hằng và khoảng nhỏ; `x − y` không âm khi `y ≤ x`; chỉ số của vòng đếm tới hằng `0..N` với mảng `[T; N]`.
**KHÔNG chứng minh (⇒ check còn lại + N06xx):** phụ thuộc dữ liệu (`s + xs[i]`); phi tuyến (`i*j < n`, `i*i`); quan hệ qua bộ nhớ/tham chiếu thay đổi được (`*p` đổi giữa hai điểm: nguyên tử coi là không biết); chỉ số tính từ nhiều biến ngoài zone (`xs[2*i + 1]`); đa thức/modulo (`i % 2`) ngoài khoảng; mọi thứ phụ thuộc bất biến vòng lặp phải ĐOÁN (cần SMT/`⋈`, 8.A). Với mỗi loại nghĩa vụ ADR liệt kê ví dụ "xoá được/không xoá được" và chúng trở thành test hai chiều (§9).
**Đánh đổi:** chỉ khoảng: rẻ, nhưng không làm được ví dụ chủ đạo của plan. Khoảng + sự kiện nhánh khớp cú pháp (so `goal` với điều kiện): làm được `sum` nhưng dễ vỡ (`i < len` viết `len > i`, hay qua biến phụ). Zone: bắc cầu chuẩn, độ phức tạp `O(n³)` mỗi đóng bao (n = số biến trong hàm; chặn bằng ngân sách bước, quá ngân sách ⇒ bỏ hết ràng buộc quan hệ, sound). Octagon/đa diện: mạnh hơn, đắt hơn, để Phase 2. **Đề xuất: zone.**

### 3. Phân tích vòng lặp: dừng và sound (c)
**Đề xuất:** lặp điểm cố định theo RPO; **widening** tại đầu vòng lặp (đích của cạnh lùi): khoảng nhảy tới ngưỡng tiếp theo trong tập {0, ±1, hằng xuất hiện trong hàm, MIN/MAX của kiểu} rồi ±∞∩kiểu; zone dùng widening chuẩn (bỏ ràng buộc không ổn định); sau đó **hai lượt narrowing** dùng lại điều kiện nhánh. **Dừng:** dàn có chiều cao hữu hạn sau widening (mọi cận lấy từ tập ngưỡng hữu hạn + kiểu; ràng buộc zone dùng hằng từ tập hữu hạn), cộng thêm **ngân sách bước** (D20) — hết ngân sách ⇒ trạng thái của hàm = ⊤ cho mọi Obligation chưa chứng minh (sound, nhiều check hơn).
**Sound:** (1) widening ⊒ join nên kết quả là hậu-điểm-cố-định; (2) narrowing chỉ áp dụng khi kết quả vẫn ⊒ lfp: mỗi bước `S' = F(S) ⊓ S`, giữ `F(S') ⊑ S'`; (3) **bộ kiểm hậu-điểm-cố-định độc lập** (cùng tinh thần validator của M5): sau khi chốt, kiểm lại `F(S_b) ⊑ S_b` tại MỌI khối bằng một hàm viết riêng, không dùng đường widening; kiểm hỏng ⇒ coi cả hàm là ⊤ và báo ICE E99xx (không âm thầm tin kết quả). Chứng minh bằng test: §9.
**Đánh đổi:** chỉ widening (nhanh, rẻ, mất chính xác ở vòng đếm); thêm narrowing + ngưỡng (đủ cho `0..n`, đếm lên/xuống); unrolling/phân tích đệ quy (để Phase 2). Đề xuất như trên; số lượt narrowing = 2 là ngưỡng thực nghiệm sẽ đo.

### 4. Ngữ nghĩa chính xác của số học trên miền (d)
**Kiểu:** `i8 i16 i32 i64 i128 isize`, `u8 u16 u32 u64 u128 usize`; `isize/usize` = 64 bit (x86-64, spec §1). Cận khoảng là **`I256`** (số nguyên có dấu 256 bit, cài trong crate, KHÔNG phụ thuộc ngoài): đủ chứa chính xác tích hai giá trị 128 bit để không phải tràn khi tính cận (đề xuất; thay thế `i128` + "+∞" cho `u128` gây mất chính xác ở `u128::MAX` và dễ sai ở biên — loại).
- `+ - *` (kiểm tràn, D2): kết quả toán học `[a,b]`; Obligation `a ≥ MIN ∧ b ≤ MAX` (đúng cho MỌI giá trị trong khoảng). **Sau** phép (nếu check giữ hoặc đã chứng minh), trạng thái tiếp tục với `[a,b] ∩ [MIN,MAX]` (đường tràn đã abort). `*` dùng 4 tích góc (có dấu) hoặc 2 góc (không dấu).
- `/ %`: Obligation `y ≠ 0`; có dấu thêm `¬(x = MIN ∧ y = −1)`. Cắt về 0; `x / y` trên khoảng: tách khoảng của y theo dấu, bỏ 0; `%` có `|kết quả| < |y|` và dấu theo `x`.
- `-x` có dấu: Obligation `x ≠ MIN`; kết quả `[−hi, −lo]`.
- `+% -% *%` (quấn vòng, không Obligation): nếu cả khoảng kết quả toán học nằm trong MỘT chu kỳ `2^bits` ⇒ dịch về đúng khoảng modulo; ngược lại ⇒ toàn kiểu `[MIN, MAX]`.
- `+^ -^ *^` (bão hoà): kẹp cận vào `[MIN,MAX]` chính xác (hàm đơn điệu theo từng cận).
- `+? -? *?` (trả `Option<T>`): miền cặp `{may_none, may_some, khoảng của Some}`: `may_none ⇔ khoảng toán học vượt kiểu`, `may_some ⇔ giao khác rỗng`; khoảng của `Some` = giao với kiểu.
- Dịch bit/AND/OR/XOR: hàm `lib/core` + `⊳ n < bits` (xem §0.2); kết quả khoảng bảo thủ (`shl`: nhân `2^n` nếu không tràn bit, nếu không toàn kiểu; `band` với hằng không âm: `[0, hằng]`).
- Ép kiểu `as` giữa nguyên: Obligation `giá trị ∈ [MIN',MAX']` của kiểu đích (D1); kết quả giao với khoảng đích. `bool→nguyên`: `[0,1]`. `char→nguyên`: `[0, 0x10FFFF] ∖ surrogate`, bảo thủ khoảng liền.
- So sánh nguyên `< <= > >= == ≠`: dùng làm sự kiện nhánh trên cả hai khoảng và zone (cả hai nhánh, nhánh sai dùng phủ định). **Số thực** (`f32/f64`): KHÔNG theo dõi (miền ⊤ cho giá trị); so sánh số thực (`<`, … và hàm `total_cmp`) cho `bool` không biết ⇒ không sinh sự kiện nhánh (sound; NaN làm mọi so sánh trừ `≠` sai); `==` đã bị cấm (D4).
- Phép chia/số học không sinh Obligation cho số thực (semantics §2); ép số thực→nguyên là một Obligation mất thông tin (bão hoà/NaN) — **chưa định nghĩa trong semantics**, đề xuất cấm `as` thực→nguyên ở Phase 1 (dùng hàm `lib/core` có `⊳`), cần Giang xác nhận (Q38).

### 5. Hạ xuống runtime check (e)
- **Có sẵn từ M5:** mỗi nghĩa vụ số nguyên đã là một terminator `Assert{kind}` (Overflow, OverflowNeg, DivisionByZero, RemainderByZero, IndexOutOfBounds, SliceRange, CastLossy). M7 KHÔNG tạo check mới: nó **xoá** `Assert` chứng minh được (thay bằng `Goto`, ghi `Discharged` + chứng cứ) hoặc **giữ** và ghi `Lowered`.
- **Chính sách một nghĩa vụ:** `Discharged` (xoá) | `DefinitelyFalse` ⇒ ĐỎ | `Open` & `Checkable` ⇒ giữ `Assert` + GHI CHÚ N06xx/N09xx (D24) | `Open` & `NotCheckable` ⇒ ĐỎ E0902 (D25). Trong M7 chỉ có hai nguồn "không kiểm được": lượng từ không biên (§7) và mệnh đề tham chiếu bộ nhớ không thuần.
- **"Chắc chắn sai" (E060x) nghĩa là:** nghĩa vụ sai trên MỌI thực thi tới điểm đó **và điểm đó tới được** (trạng thái ≠ ⊥). Mã chết (⊥) không báo gì. Phân loại: E0601 tràn chắc chắn (cả `+ - *`, `-MIN`, ngoài kiểu), E0602 chia/% 0, E0603 chỉ số/lát ngoài biên, E0604 ép kiểu mất thông tin, E0901 tiền điều kiện chắc chắn sai. (Đề xuất giữ đúng bảng hiện có của `error_codes.md`.)
- **E0601 cho literal ngoài phạm vi kiểu (`x: u8 ≔ 300`) — cổng cứng mục 7.9:** khác các nghĩa vụ trên, nó là nghĩa vụ HẰNG của chính literal (`LiteralRange{ty}`), kiểm trước dataflow, **không phụ thuộc đường tới được** (dù trong mã chết vẫn ĐỎ — vì chương trình đã sai kiểu). Điểm gắn: sau M4 suy luận kiểu cho literal; M7 duyệt mọi literal đã có kiểu cuối (đã có `Const::Int{bits,ty}` trong MIR nhưng M5 cắt bit theo kiểu và làm MẤT thông tin ngoài phạm vi — **M7 phải đọc literal từ AST/`TypesOutput`, không từ `Const` của MIR**; đây là một sửa nhỏ ở M5 cần xác nhận, Q39).
- **Mã GHI CHÚ đề xuất (cần duyệt vì sửa bảng mã):** N0601 tràn số (gồm `-MIN`), N0602 chỉ số/lát, N0603 chia/% 0 (và `MIN/−1`), N0604 ép kiểu, N0901 `⊳` hạ runtime (đã có ở semantics §8), N0902 `⊲`, N0903 lượng từ có biên chạy lúc chạy, N0904 bất biến `⋈`. (Bảng hiện chỉ có N0601, N0602.)
- Hồ sơ: check giữ ở MỌI hồ sơ (§0.3). Chi phí hiển thị bằng N-mã theo D24.

### 6. Hợp đồng `⊳` `⊲` ở Phase 1 (f)
- **`⊳` trong thân hàm đó:** giả thiết (`hyps`) cho mọi Obligation trong thân. **`⊳` của callee tại điểm gọi:** Obligation `Pre{callee}` với `goal = ⊳[đối số]`: giải bằng P1 → xoá; không giải được và biểu thức thuần/kiểm được → hạ runtime tại điểm gọi + N0901; chắc chắn sai → E0901. **`⊲`:** kiểm runtime ở MỌI điểm thoát hàm (`⏎`, cuối thân) trừ khi P1 chứng minh trên mọi đường thoát (khi đó xoá + chứng cứ); tại điểm gọi, `⊲` của callee là giả thiết cho đoạn sau (sound vì `⊲` của callee hoặc đã chứng minh hoặc được kiểm lúc chạy — vi phạm thì abort trước khi tới đoạn sau).
- **Lượng từ có biên** `∀ i ∈ a..b : P`, `∃`: thực thi như vòng lặp thuần có chặn trên (`b − a` bước) khi hạ runtime, hoặc P1 giải trường hợp tầm thường (miền rỗng, `P` đúng với mọi `i` trong khoảng kiểm bằng khoảng). **Không biên** mà chưa giải ⇒ ĐỎ E0902 (D25).
- **`⋈` bất biến vòng lặp:** Phase 1 chỉ kiểm lúc chạy (semantics §3, không dùng để chứng minh); Obligation `Invariant` mang cờ `Checkable`.
- **Yêu cầu hạ tầng MIR:** `Body.contracts` hiện chỉ ghi NodeId (M5, Q29): M7 cần hạ `⊳ ⊲ ⋈` thành các biểu thức MIR thuần ("thân hợp đồng") gọi được ở điểm gọi/thoát; bước đầu tiên của M7 là mở rộng bước hạ MIR (có golden). Hợp đồng chứa hàm có hiệu ứng ⇒ ĐỎ (hợp đồng phải thuần, `! ∅`).
- **Đánh đổi:** hạ `⊲` thành runtime ở thoát hàm làm chậm hàm nóng nếu không chứng minh được (hiển thị N0902); phương án "chỉ kiểm ở dev" nhẹ hơn nhưng mâu thuẫn fail-closed — đề xuất giữ kiểm.

### 7. Biến thể `↓` (E0701) thuộc M7 hay M8 (g)
**Xác nhận M8** (đúng như plan): phân tích dừng cần đọc khoảng/zone của biến lặp để kiểm "giảm nghiêm ngặt" và dạng mẫu `i ← i + c`. **Ranh giới:** M7 chỉ (i) **ghi nhận** biểu thức `↓` và `⋈` của mỗi vòng lặp/hàm và công bố một API `DomainQuery` (khoảng/zone của một biểu thức tại một điểm MIR) để M8 dùng; (ii) KHÔNG sinh E07xx; (iii) không dùng `↓` làm giả thiết cho Obligation số học (nó không nói gì về giá trị). Không đề xuất đổi plan. Rủi ro: M8 phải dựa vào độ chính xác M7; mitigation: test `DomainQuery` cho các mẫu `0..n`, đếm lên/xuống.

### 8. Chiến lược test soundness (h) — đề xuất
1. **Soundness của hàm chuyển trên miền (đơn vị, ngẫu nhiên + biên):** mọi phép toán × mọi kiểu × khoảng ngẫu nhiên/cận biên: lấy các giá trị cụ thể trong khoảng nguồn, tính bằng **bộ đánh giá tham chiếu độc lập** (số học chính xác riêng của test: cặp `i128` + dấu, `u128` với `checked_*`/mở rộng; KHÔNG dùng `I256` của bộ giải), kiểm kết quả cụ thể ∈ khoảng kết quả và Obligation sai ⇒ có giá trị cụ thể vi phạm. Với zone: tập ràng buộc ngẫu nhiên + gán thoả ⇒ đóng bao/join/widening/narrowing vẫn thoả. Có test CHIỀU NGƯỢC (precision): các khoảng hẹp phải chứng minh được.
2. **Mức chương trình (oracle độc lập, như M6):** thông dịch MIR của M5 làm oracle; bộ sinh chương trình (mở rộng bộ sinh M5: mảng/lát, vòng lặp có cận, so sánh, hợp đồng) cho chương trình có `Assert`; với MỌI `Assert` mà bộ giải XOÁ, chạy thân GỐC (còn đủ `Assert`) trên đầu vào ngẫu nhiên + biên (MIN, MAX, ±1, 0, độ dài 0/1/…): `Assert` đó KHÔNG BAO GIỜ được thất bại (đây là âm tính giả). Ca ngược: Assert chắc chắn sai (E060x) phải thất bại ở mọi đầu vào tới được; Assert giữ lại không có ràng buộc.
3. **Độ phủ bắt buộc** (cùng luật M6, ghi vào ADR khi duyệt): bảng loại phép toán (`+ - * / % -x +% +^ +? as`) × loại nghĩa vụ × độ rộng kiểu (8/16/32/64/128, có/không dấu) × kết cục (xoá / giữ / chắc chắn sai); ngưỡng đề xuất ≥ 300 chương trình ở mỗi ô **mà bộ giải XOÁ** (nơi âm tính giả lộ ra) và ≥ 300 ở ô "giữ"; ô dưới ngưỡng thì CHƯA được tính là đã kiểm. Quy tắc mới (grit-contract §3.3): mỗi lỗ hổng tìm bằng cách khác với bộ sinh phải mở rộng bộ sinh rồi tắt bản sửa để xem tự phát hiện.
4. **Đột biến bộ giải:** ĐẦY ĐỦ cho M7 (chính sách đã cho phép, `tools/mut.py`), mọi đột biến sống sót có test hoặc lập luận tương đương cụ thể; bộ đếm phòng thủ fail-closed (ICE) như M6.
5. **Bộ kiểm hậu-điểm-cố-định** (§3) và chứng cứ (`Cert`) có bộ kiểm riêng: test đột biến ép bộ giải trả chứng cứ sai phải bị bộ kiểm bắt.
6. **Fuzz:** `Prover` với khoảng/zone/công thức ngẫu nhiên: không panic, không treo (ngân sách), kết quả tất định.

### 9. Đo "số check còn lại" (i)
Trên mỗi chương trình mẫu (`tests/pass`, golden riêng cho M7): bảng theo hàm và theo loại — `tổng nghĩa vụ`, `xoá được`, `giữ lại (N-mã)`, `ĐỎ`; số `Assert` trong MIR trước (M5) và sau (M7). Nguồn: `Obligation.status` + so sánh số terminator `Assert`. Khoá bằng golden `tests/golden/obligations/*.txt` (đọc tay một lần như M5) và test cả hai chiều: `sum` ⇒ `xs[i]` và `i + 1` xoá, `s + xs[i]` còn N0601; một họ chương trình nhỏ (đếm tới hằng, hai chỉ số, chia cho biến đã `≠ 0`, ép kiểu có khoảng hẹp, hợp đồng) với số kỳ vọng cố định. Chỉ số kết quả báo trong PROGRESS: tỉ lệ nghĩa vụ xoá được trên corpus mẫu và số check còn lại trên 3 chương trình thật của M12.

### 10. Thứ tự làm (nếu duyệt)
(1) `I256` + test tham chiếu; (2) miền khoảng + hàm chuyển + test soundness; (3) zone + đóng bao + widening/narrowing; (4) Obligation IR + `Prover` + hyps; (5) sinh Obligation từ `Assert` của MIR, xoá/giữ, N-mã, E060x (kể cả LiteralRange); (6) hạ hợp đồng xuống MIR + `Pre/Post`; (7) oracle động + bộ sinh + độ phủ; (8) đột biến đầy đủ; (9) golden "số check còn lại". Dừng chờ duyệt sau (3), (6), (9).

### 11. Câu hỏi cần Giang quyết (đề xuất kèm lý do ở trên)
- **Q35** Miền P1 = khoảng + **zone** (không chỉ khoảng); sửa plan §6.2 M7 (đề xuất: ĐỒNG Ý, vì ví dụ §4.3 đòi hỏi).
- **Q36** `⊲`/mọi check chưa chứng minh được giữ ở MỌI hồ sơ (đề xuất: giữ; sửa semantics §8 "kiểm ở dev").
- **Q37** Định nghĩa `/ %` có dấu (cắt về 0; `MIN/−1` là tràn) viết vào semantics §2.
- **Q38** Cấm `as` số thực→nguyên ở Phase 1 (hay Obligation riêng).
- **Q39** E0601 literal đọc từ AST/`TypesOutput`, không từ `Const` của MIR (cần một sửa nhỏ ở M5 để không cắt bit mất thông tin, hoặc hạ literal ngoài phạm vi thành ICE ở M5).
- **Q40** Thêm mã GHI CHÚ N0603, N0604, N0902–N0904 (bảng mã) và xác nhận E0601–E0604, E0901, E0902 giữ nghĩa như `error_codes.md`.
- **Q41** `I256` tự cài trong crate (đề xuất) hay phụ thuộc crate ngoài (cần `cargo audit/deny`).
- **Q42** Ngưỡng độ phủ ≥ 300/ô và 2 lượt narrowing (số tôi chọn, không suy ra từ lỗi đã biết).

### 12. Duyệt của Giang (2026-10-07) và bổ sung — mục này THẮNG các mục 0–11 nếu khác
Giang chỉ có bản tóm tắt ADR-025; tôi đối chiếu từng điểm với ADR: **không có điểm nào mâu thuẫn**; ba chỗ là mở rộng hoặc tinh chỉnh (ghi rõ để review):
- **Tên crate:** `gt-oblig` (lệnh của Giang), thay `gt-bounds` (tên "đề xuất" trong §intro). Giao diện bộ giải là một trait (`Prover`, §1) — khớp.
- **Bộ giải thứ hai (BẮT BUỘC ở Phase 1, mục 10 của plan "mock SMT"):** ADR §8 mới chỉ nêu "bộ đánh giá tham chiếu độc lập" trong test; nay nâng thành CÀI ĐẶT THỨ HAI của `Prover` ngay trong `gt-oblig`: bộ giải **liệt kê vét cạn** trên độ rộng bit nhỏ, dùng làm oracle và chứng minh giao diện cắm được. Miền được tham số hoá theo độ rộng bit; vét cạn ở 2..7 bit (mọi cặp toán hạng, mọi miền con, qua bảng cực trị 2-D nên mỗi cặp hộp kiểm O(1)); 8 bit phân tầng (mọi hộp có một đầu mút ở tập {MIN, MIN+1, −1, 0, 1, MAX−1, MAX} + ngẫu nhiên có hạt giống) vì vét cạn mọi cặp hộp 8 bit tốn ~10⁹ ô/phép; tin công thức cho 16..128. **Lệch nhỏ so với lệnh ("2..8 vét cạn"):** 8 bit KHÔNG vét cạn hoàn toàn mọi cặp hộp; nói thẳng để review. Hai bộ giải bất đồng ⇒ bug ở một trong hai; bộ giải chính không được "chứng minh" nghĩa vụ mà vét cạn tìm ra phản ví dụ.
- **Zone (§2) — ba điều kiện của Giang:** (a) **quấn vòng/bão hoà:** `+% -% *%`, `+^ -^ *^` giữ quan hệ zone của đích CHỈ khi phép toán được chứng minh không tràn (khi đó bằng phép toán toán học); ngược lại quan hệ của đích bị huỷ (chỉ còn khoảng). (b) **ghi qua bí danh:** quan hệ liên quan một chỗ bị ghi — trực tiếp, qua `&!`, hoặc qua lời gọi nhận `&!` — bị huỷ; cài đặt bảo thủ: **mọi local có khoản mượn `&!` ở bất kỳ đâu trong thân (bảng `Body.borrows` của M5, `BorrowKind::Unique`) KHÔNG được theo dõi** (luôn ⊤, không có biến zone); nguồn thông tin alias = bảng khoản mượn của MIR (M5) cộng bảo đảm của M6 rằng chỉ có một `&!` sống và `&` không ghi được; không dùng region của M6. Trường/đích qua `*p` không theo dõi. (c) **Cận chi phí:** hằng có tên `ZONE_MAX_VARS = 24` biến mỗi hàm cho zone; vượt thì giữ 24 biến đầu theo thứ tự chỉ số `Local` tăng dần (tất định) và phát **GHI CHÚ N0605** liệt kê biến bị bỏ — KHÔNG bỏ qua trong im lặng. Hết ngân sách bước (D20) ⇒ bỏ MỌI quan hệ zone của hàm (còn khoảng) + N0605. Kết quả tất định (D9, D20).
- **Số học của chính bộ phân tích:** `I256` có kiểm tràn cho mọi phép: tràn ⇒ cận nhảy lên đỉnh (top), không bao giờ quấn vòng. **Biểu diễn cận u128:** `I256` (cận lấy chính xác `u128::MAX`); hằng zone dùng `i128` với "không ràng buộc" khi vượt ±2¹²⁶ (không quấn vòng).
- **Obligation IR (§1):** thêm yêu cầu **tuần tự hoá** (JSON, khoá cố định và thứ tự xác định), `ObId` tất định, giới hạn tài nguyên theo BƯỚC (D20); báo cáo "số check còn lại" xuất JSON từ đầu (schema có version).
- **shift/unwrap (§0.2):** theo lệnh, prelude fixture khai báo `shl`, `shr`, `unwrap` kèm `⊳` ngay ở M7 và test pass/fail dùng chúng (sửa lại phần "test bằng hàm người dùng" của ADR). `unwrap` dùng vị từ thuần `is_some` như NGUYÊN TỬ không diễn giải (giả thiết nhánh `is_some(o)` khớp mục tiêu `Pre(unwrap)` khi `o` không đổi).
- **Câu hỏi:** Q35 (zone), Q36 (mọi hồ sơ), Q37–Q42 theo ADR đã duyệt; Q40: thêm N0605 cho cận zone.

### 13. Ghi nhận triển khai M7 (2026-10-08) — số thật, độ lệch so với §0–§12, ngưỡng đã đặt
**Trạng thái: M7 "ĐẠT CÓ ĐIỀU KIỆN"** (như M6): còn 69 đột biến theo hướng nguy hiểm chưa giải quyết (KNOWN_LIMITATIONS, mục gt-oblig), xem điều kiện cứng mới ở GRIT_PLAN §7 điểm 11.

**Cái đã làm đúng như ADR:** IR nghĩa vụ tuần tự hoá JSON (schema 1, id tất định, cờ `runtime`), trait `Prover` với hai cài đặt (`ZoneProver` = khoảng + zone; `ExhaustiveProver` = vét cạn độc lập), miền tham số theo độ rộng, widening có ngưỡng + hai lượt narrowing + kiểm hậu-điểm-cố-định, `ZONE_MAX_VARS = 24` (N0605), trần bước (D20), chính sách xoá/giữ/ĐỎ/E0902, E0601 độc lập đường tới (M5 ghi `Body.bad_literals`), hợp đồng `⊳ ⊲` (thân hợp đồng MIR + trích mệnh đề), bất biến `⋈` (Assert ở đầu vòng), lượng từ có biên (vòng lặp thuần), `shl/shr/unwrap` trong prelude fixture, báo cáo JSON "check còn lại".

**Độ lệch / quyết định phát sinh (để Giang biết):**
1. **Hợp đồng ở MIR:** thêm `BodyKind::{Pre, Post}`, `AssertKind::{Precondition, Postcondition, Invariant}`, `Body.uncheckable`, `Body.bad_literals`. `⊳` chỉ là giả thiết của thân hàm khi hàm CHỈ bị gọi trực tiếp (không thoát qua `FnItem`, không thuộc `⊐ Trait for`); `⊲` được dùng làm giả thiết sau lời gọi trực tiếp; `⊲` nhắc tham số bị gán lại/mượn `&!` ⇒ E0902 (và KHÔNG được chứng minh bằng giá trị hiện tại).
2. **Vị từ thuần** (một đối số, trả `bool`, hiệu ứng `∅`, không `&!`) được mô hình như nguyên tử không diễn giải khoá theo local (cần cho `unwrap ⊳ self.is_some()`); ràng buộc bổ sung vào điều kiện cứng mutability bên trong.
3. **E0316 (mới, M4):** lượng từ ngoài hợp đồng là lỗi ĐỎ (lệnh Giang 2026-10-08); ICE ở M5 chỉ là chốt phòng thủ.
4. **`E0901`** dùng cho cả `⊳`, `⊲` và `⋈` chắc chắn sai. **Mã mới trong bảng:** N0603, N0604, N0605, N0902–N0904, E0316.
5. **Định nghĩa biến tạm (`defs`)** chỉ cho biến tạm, giá trị trả về và biến người dùng BẤT BIẾN; bị xoá ngay khi một local nó nhắc tới bị gán lại (bỏ cơ chế nhãn phiên bản — nhãn MERGED làm mất định nghĩa qua vòng lặp).
6. **Vét cạn:** 2..7 bit đầy đủ mọi cặp hộp, 8 bit phân tầng; 8 bit đầy đủ (`GT_FULL8=1`) CHƯA chạy (chạy một lần sau cổng cuối, không chặn commit — lệnh Giang). Thực đo: cộng/trừ/nhân **493 564 176** cặp hộp, chia/dư **329 042 784** cặp hộp, mỗi cặp kiểm mọi giá trị cụ thể; ngoài ra 154 016 nghĩa vụ ngẫu nhiên so bộ chính với bộ vét cạn (0 chứng minh sai, 0 'chắc chắn sai' sai).
7. **Điều kiện ghép `∧ ∨`** chưa tinh chỉnh khoảng (M5 hạ thành luồng điều khiển rồi hợp): câu hỏi mở, KHÔNG làm trong M7.

**Lỗ hổng soundness tìm thấy khi làm M7 (cả hai đều đã sửa và có test):**
- **#3** chuỗi bí danh của tham số lát đi qua tham số có gán ngầm lúc vào ⇒ `ys ≔ xs; xs ← zs; ⎇ i < ys.len() { xs[i] }` xoá nhầm check chỉ số. Tìm bằng `tests/decisions.rs` (KHÔNG phải bộ sinh); theo luật §3.3 bộ sinh đã được mở rộng (tham số lát `μxs, zs`, bí danh, gán lại, gọi mọi hàm phụ ở đầu `entry`) và kiểm "tắt bản sửa": oracle bắt được ở chương trình #141.
- **#4** `⊲` nhắc tham số bị gán lại được chứng minh bằng giá trị HIỆN TẠI (sai nghĩa "giá trị lúc vào"); sửa: goal là nguyên tử không giải được ⇒ E0902. Oracle không thể quan sát (chương trình bị E0902 từ chối) nên chỉ `decisions2.rs` giết được; ghi nhận ở đây theo luật §3.3.

**Ngưỡng độ phủ của oracle mức chương trình (đặt trong `tests/oracle.rs`, 1 500 chương trình × 24 đầu vào):** mỗi ô (loại.phép × {xoá, giữ}) ≥ 100 nghĩa vụ và ≥ 100 lần chạm, với loại.phép ∈ {overflow.Add/Sub/Mul/Div/Rem, neg_min, div_zero, rem_zero, index, cast_lossy, invariant}; `slice_range` ≥ 40; mỗi ô 'đỏ' ≥ 8 nghĩa vụ và ≥ 8 lần chạm; `pre`/`post` ≥ 100 (xoá|giữ) và ≥ 8 (đỏ); mỗi loại abort (precondition, postcondition, invariant, overflow, div_by_zero, rem_by_zero, index_out_of_bounds, cast_lossy, overflow_neg) ≥ 100; ≥ 30 000 lần so sánh. Điểm yếu đã biết: ~97% lần chạy abort sớm (độ sâu thực thi mỏng).

**Quy trình đột biến (lệnh Giang 2026-10-08):** 1 worker, opt-level 0 cho `gt-oblig` khi chạy bộ test nhỏ (`GRIT_MUT_NO_OPT=1`), `GRIT_MUT_LINES` để chạy lại theo dòng, kết quả ghi nối sau từng mẫu.

**Bổ sung §13 (2026-10-08) — ngưỡng "chạy tới cuối hàm":** oracle đo thêm, theo từng loại nghĩa vụ, SỐ CHECK BỊ XOÁ mà ít nhất một lần chạy kết thúc bình thường sau khi chạy qua nó (đoạn code sau check đã chạy tới cuối hàm). **Ngưỡng ≥ 100 mỗi loại**; lý do: một check bị xoá nhầm chỉ lộ ra khi đoạn code sau nó chạy (nếu lần chạy abort sớm ở chỗ khác thì xoá nhầm không quan sát được) và 100 là cỡ đủ để loại bỏ trường hợp một-hai chương trình may mắn, vẫn đạt được với bộ sinh hiện có. Loại nào dưới ngưỡng thì CHƯA được tính là đã kiểm (test đỏ). `FULL_PROGRAMS` nâng 1 500 → 2 000. Tỉ lệ lần chạy kết thúc bình thường: 8,4% → 29,9% sau khi thêm chế độ "nghiêm" của bộ sinh (số liệu PROGRESS).

## ADR-026 — M8: hiệu ứng, điều kiện dừng, đa luồng (DỰ THẢO viết TRƯỚC khi code, 2026-10-08; CHỜ GIANG DUYỆT — chưa có dòng mã M8 nào)

### 0. Điều kiện xuất phát (nói thẳng)
- **M7 chỉ "đạt có điều kiện"** (69 đột biến nguy hiểm của `analysis.rs`/`driver.rs` chưa giải quyết). M8 phụ thuộc vào độ chính xác VÀ độ đúng của `analysis.rs` (kiểm giảm nghiêm ngặt dùng khoảng/zone). Rủi ro: một chứng minh "giảm" sai ⇒ E07xx bị bỏ sót ⇒ vòng lặp không dừng lọt qua. Giảm thiểu: M8 KHÔNG dùng "xoá check" mà dùng truy vấn miền chỉ-đọc, và mọi kết luận "giảm" cũng phải qua bộ giải kép (vét cạn ở độ rộng nhỏ) như nghĩa vụ M7.
- **Món nợ của M7 với M8:** ADR-025 §7 hứa M7 công bố `DomainQuery` (khoảng/zone của một biểu thức tại một điểm MIR). **M7 CHƯA làm** (không có trong lệnh (i)–(x)). Đề xuất: bước 1 của M8 là thêm API này (đọc `states[bb]` đã có trong `analyze_body`; ~100 dòng) kèm test cho `0..n`, đếm lên/xuống.
- **Khoá cứng (GRIT_PLAN §7 điểm 9–10):** phần `Mutex`/atomics của M8 KHÔNG bắt đầu cho tới khi bốn đột biến 238/361/591/554 của `gt-borrowck/src/regions.rs` được mở lại (giết bằng chương trình tấn công `interior_mut`, hoặc lập luận tương đương mới) VÀ vị từ trên các kiểu có mutability bên trong bị loại khỏi `pure_preds` của M7. Mọi thứ khác của M8 (hiệu ứng, dừng, `spawn` thuần) KHÔNG bị chặn.

### 1. Phạm vi và thứ tự đề xuất
(a) `DomainQuery` + test; (b) **hiệu ứng** (E0801, E0802): suy luận trên MIR theo đồ thị gọi, so với khai báo `! {…}`; SCC cho đệ quy tương hỗ; (c) **dừng** (E0701–E0703): `↓` trên kiểu well-founded (số nguyên không âm/có cận dưới), kiểm "giảm nghiêm ngặt qua mỗi vòng" bằng `DomainQuery` + dạng mẫu `i ← i ± c` hướng về cận; `div` cho phân kỳ chủ ý; đệ quy tương hỗ theo SCC (mọi cạnh trong SCC phải giảm một biến thể chung); (d) **`spawn(hàm, đối_số)`** (chưa có closure): điều kiện kiểu `Send`-like tự suy, chia sẻ chỉ qua kiểu đồng bộ — phần không cần mutability bên trong; (e) **BỊ KHOÁ:** `Mutex<T, L>` + thứ tự khoá tăng nghiêm ngặt xuyên hàm (E0502, E0501) và atomics có ordering bắt buộc.

### 2. Thiết kế chính
- **Hiệu ứng:** tập hiệu ứng của thân = hợp hiệu ứng của mọi `Call`/`Callee` (+ hiệu ứng nguyên thuỷ của capability/`div`); hàm `∅` gọi hàm có hiệu ứng ⇒ E0802; suy ra ⊄ khai báo ⇒ E0801. `Callee::Value`/`TraitMethod` dùng hiệu ứng trong KIỂU hàm/trait (đã có ở M4) — không suy ngược. Đệ quy: điểm cố định trên SCC (tập hữu hạn ⇒ dừng, tất định D9/D20).
- **Dừng:** mỗi cạnh lùi của CFG phải mang biến thể `v` (từ `↓`) với `v` giảm nghiêm ngặt và bị chặn dưới trên MỌI đường quanh vòng: Obligation `Variant{decrease}` giải bằng bộ giải M7 (cùng `Prover`, cùng bộ vét cạn kiểm chứng). Không có `↓` ⇒ E0701; `↓` không giảm/không chặn ⇒ E0702; đệ quy thiếu `↓` ⇒ E0703. `⟳` vô hạn có `⊠` vẫn cần `↓` hoặc `div` (D12).
- **Đa luồng (phần mở được):** `spawn` nhận hàm tự do và đối số có thể gửi; một kiểu là `Send`-like nếu mọi trường là `Send`-like và không chứa tham chiếu `&!`/con trỏ thô/`Rc`-like; chia sẻ tham chiếu `&T` sang luồng khác chỉ khi `T` đồng bộ (`Sync`-like). Vi phạm ⇒ E0501.
- **Khoá (khi mở khoá cứng):** hạng khoá `L` (số nguyên cấp thời gian biên dịch) gắn vào `Mutex<T, L>`; hiệu ứng `lock(L)` truyền xuyên hàm; thứ tự khoá phải tăng nghiêm ngặt trên mọi đường ⇒ chặn deadlock theo thứ tự (E0502).

### 3. Chiến lược test (rút kinh nghiệm M6–M7)
1. **Corpus** (plan M8): data race / deadlock / vòng lặp không biến thể đều bị chặn đúng mã; ≥3 fail + ≥3 pass mỗi mã; chương trình đa luồng đúng chạy qua (trong phạm vi thông dịch).
2. **Oracle động:** bộ sinh vòng lặp/đệ quy ngẫu nhiên có/không `↓` hợp lệ; thông dịch MIR với nhiên liệu — chương trình được M8 chấp nhận KHÔNG ĐƯỢC hết nhiên liệu trên đầu vào thử (âm tính giả = lọt vòng lặp vô hạn); chương trình bị bác ĐỎ không cần chạy. Hiệu ứng: oracle so tập hiệu ứng thực thi (vết lời gọi) với tập suy ra (suy ra phải ⊇ thực thi).
3. **Luật bộ sinh (grit-contract §3.3):** mọi lỗ hổng tìm bằng cách khác ⇒ mở rộng bộ sinh + kiểm "tắt bản sửa". Bộ sinh M7 chỉ phủ ~3% lần chạy không abort — M8 phải cải thiện độ sâu thực thi.
4. **Đột biến:** đầy đủ cho M8 (chính sách), 1 worker, lô nhỏ, quy tắc môi trường 2026-10-08; hàm quyết định "giảm nghiêm ngặt" và "suy hiệu ứng" được nhóm theo hàm, có golden riêng.
5. **Khoá cứng test:** `interior_mut` kịch bản trong bộ sinh borrowck + M7 trước khi `Mutex`/atomics vào fixture.

### 4. Rủi ro / đánh đổi
- Độ chính xác của "giảm nghiêm ngặt" bị chặn bởi M7 (chưa tinh chỉnh `∧ ∨`, hằng khởi tạo không tạo quan hệ zone): nhiều vòng lặp hợp lệ sẽ bị E0702 nhầm — fail-closed nhưng gây khó chịu; bù bằng dạng mẫu `i ← i ± c`. Đề xuất (chờ Giang): sửa M5 hạ điều kiện `⎇ a ∧ b` thành nhánh lồng (ảnh hưởng golden M5, M6) — hỏi trước khi làm.
- Hiệu ứng suy ngược qua `Callee::Value` quá bảo thủ ⇒ phải khai báo; chấp nhận.
- Khoá thứ tự: toàn bộ chứng minh phụ thuộc "tóm tắt hiệu ứng `lock`" đúng ⇒ nhóm đột biến riêng, và vì bị khoá cứng nên là phần cuối.

### 5. Câu hỏi cho Giang (đề xuất kèm lý do ở trên)
- **Q43** Thêm `DomainQuery` như bước 1 của M8 (món nợ của ADR-025 §7). Đề xuất: có.
- **Q44** Thứ tự (a)→(b)→(c)→(d), (e) chặn bởi khoá cứng. Đề xuất: có; dừng chờ duyệt sau (a)+(b), (c), (d).
- **Q45** Biến thể `↓` bắt buộc kiểu số nguyên không âm hay cho tuple lexicographic? Đề xuất Phase 1: chỉ một số nguyên (D12), tuple để Phase 2.
- **Q46** Hạ `⎇ a ∧ b` thành nhánh lồng ở M5 để M7/M8 chính xác hơn (đụng golden M5/M6). Đề xuất: làm như một bước riêng, có golden, TRƯỚC (c).
- **Q47** Mã lỗi: dùng E0501 cho vi phạm `Send/Sync`-like của `spawn`, E0502 cho thứ tự khoá (đúng bảng hiện có); thêm ghi chú N08xx cho hiệu ứng suy ra rộng hơn khai báo? Đề xuất: chưa thêm.

### 6. Quyết định khi cài M8 nửa 1 (2026-10-08) — ĐỀ XUẤT, chờ Giang duyệt
- **Q48 (đề xuất)** Nghĩa của E0802: bảng cũ ghi "hàm `∅` gọi hàm có hiệu ứng", nhưng mẫu đã duyệt `E0801_effect_undeclared` chính là trường hợp đó. Cài đặt: E0801 = suy ra ⊄ khai báo (kể cả hàm `∅`); E0802 = thành viên impl khai hiệu ứng ngoài tập thành viên trait cho phép. Hiệu ứng trong KIỂU hàm khớp chính xác nên đưa hàm khác hiệu ứng vào chỗ kiểu hàm đã bị M4 bác bằng E0301 (không có nhánh E0802 cho trường hợp này; đã thử bỏ mã chết không kiểm thử được).
- **Q49 (SỬA 2026-10-09, theo đối chiếu với GRIT_PLAN §6.1 và crates/TASK.md)** Bản đầu đặt `effects`/`termination` trong gt-oblig — LỆCH kế hoạch. Đã tách đúng bố cục: **`gt-effects`** (hiệu ứng, `lock(L)`, thứ tự khoá E0502), **`gt-conc`** (memory ordering E0503; `Send`/`Sync` tự động ở lại `gt-types` vì là nghĩa vụ trait), **`gt-term`** (điều kiện dừng, dùng bộ giải của `gt-oblig`). `gt-edge` (M7) vẫn gộp trong `gt-oblig` (lệch kế hoạch, chưa tách). Vòng vô hạn thiếu `div` do E0701 (gt-term) sở hữu, gt-effects không suy `div` từ vòng lặp.
- **Q50 (đề xuất)** Vòng for-in (`a..b`, `&xs`) hữu hạn và tự giảm: `↓` ghi thêm ở đó bị BỎ QUA (không kiểm). Vòng không có cạnh lùi (thân luôn thoát) lặp tối đa một lần nên không cần biến thể và không bị kiểm. Cả hai đều chỉ nới lỏng chỗ vốn đã chắc chắn dừng.
- Chọn cài đặt (không cần duyệt): biến của biến thể vòng được xếp TRƯỚC trong ngân sách 24 biến zone (hàm nhiều tham số không mất biến cần chứng minh; chỉ ảnh hưởng thân có vòng cần biến thể). Đệ quy qua giá trị hàm hoặc phương thức trait luôn bị E0703 dù có `↓` (không kiểm được giảm), khai `div` nếu cố ý.

### 7. M8 nửa 2 — chỉ thị của Giang (2026-10-08) và `spawn` thuần
- **Chỉ thị đã duyệt:** (1) `Mutex`/`Atomic*` là kiểu DỰNG SẴN qua `#lang` (lib/core, prelude); KHÔNG cho ép `&!` sang con trỏ thô trong `⚠` (trái D21, D22 và mở lại đường ép kiểu mà M4 đã đóng bằng E0301). (2) Làm `spawn` thuần TRƯỚC, commit, rồi mới sang Mutex. (3) Điều kiện kèm theo: (a) `Mutex`/`Atomic*` vào danh sách lang item trong TCB (GRIT_PLAN mục 3.3), mỗi cái có hợp đồng ghi rõ bất biến, quyền truy cập, memory ordering tường minh; (b) giữ điều kiện cứng mở lại 238/361/591/554 với kịch bản `interior_mut` (tắt bản sửa để kiểm) TRƯỚC khi chúng vào fixture/lib, hoặc có lập luận tương đương mới tính cả mutability bên trong, và loại vị từ trên các kiểu này khỏi `pure_preds`; (c) thông dịch MIR cài các lang item này chỉ là công cụ test, NGOÀI TCB — **M10 phải cài bằng atomics LLVM thật; ngữ nghĩa của thông dịch không được coi là bằng chứng cho ngữ nghĩa codegen.**
- **`spawn` thuần (đã cài):** `Send` là lang trait TỰ ĐỘNG (suy theo cấu trúc, `gt-types/src/send.rs`), cấm `⊐ Send for` (E0313); `ƒ spawn<Arg: Send>(f: ƒ(Arg) ! ∅, arg: Arg) ! ∅` trong prelude; ràng buộc `Send` thất bại báo **E0501** (thay cho E0309). Thông dịch chạy `f(arg)` tuần tự tại chỗ (công cụ test, ngoài TCB; M10 phải dùng luồng thật).
- **Q51 (đề xuất, chờ duyệt) — Phase 1 bảo thủ:** MỌI tham chiếu (`&T`, `&!T`), con trỏ thô và `Arena` đều KHÔNG `Send`. Lý do: chưa có `'static`/luồng có phạm vi nên `&T` vào ngăn xếp người gọi sẽ treo khi luồng sống lâu hơn; ADR-026 viết "`&T` sang luồng khác nếu `T` đồng bộ" cần thêm ràng buộc thời gian sống mà ngôn ngữ chưa biểu diễn được. Hệ quả: chia sẻ dữ liệu chỉ qua Mutex/atomics ở nửa sau.
- **Q52 (đề xuất, chờ duyệt) — hiệu ứng của worker:** `f` trong `spawn` phải có kiểu `ƒ(Arg) ! ∅` (hiệu ứng trong kiểu hàm khớp chính xác, M4 bác khác bằng E0301). Worker có `io`/`lock(L)` chưa truyền được; cần đa hình hiệu ứng hoặc quy tắc riêng cho `spawn` khi làm Mutex (lock(L) phải đi xuyên luồng để kiểm thứ tự khoá).

## ADR-027 — M8 nửa 2: Mutex, Atomic*, Sync, thứ tự khoá (2026-10-08; theo chỉ thị Giang cùng ngày; các quyết định cài đặt nội bộ do tôi chọn theo D11/D21/D22 + fail-closed)

### 0. Điều kiện cứng mutability bên trong: ĐÃ ĐÓNG TRƯỚC khi Mutex/Atomic* vào fixture/lib
- Thêm lang item `cell` (`Cell<T>`, ghi được qua `&self`) làm kiểu thử: gt-borrowck coi MỌI vị trí region bên trong ADT lang `cell` là BẤT BIẾN, kể cả khi chỉ có `&` tới nó (`regions.rs::adt_invariant`). Nhóm "mutability bên trong" (Cell, Mutex, Atomic) dùng chung quy tắc.
- **238 (`ty_invariant`: `&T` hiệp biến) — ĐÃ GIẾT** bằng `gt-borrowck/tests/interior_mut.rs` (chương trình tấn công: trực tiếp qua `&Cell`, ADT giữ `&Cell`, hàm generic, tuple, `Option`, mảng, `&&Cell`, ghi đè muộn; đối chứng hợp lệ) và bằng KỊCH BẢN `interior_mut` của bộ sinh (oracle động hiểu `Cell::new/set/get`; 20 000 chương trình: 0 âm tính giả, 1 711 chương trình thuộc kịch bản, 1 051 oracle thấy vi phạm). **Kiểm "tắt bản sửa":** vô hiệu quy tắc `Cell` bất biến ⇒ test tấn công đỏ và oracle bắt **53 âm tính giả** trong 3 000 chương trình.
- **361, 591, 554 — HƯỚNG của từng đột biến (đọc trên mã, `gt-borrowck/src/regions.rs`):**

| # | Vị trí hiện tại | Bản gốc | Bản đột biến | Hướng |
|---|---|---|---|---|
| 361 | `Rvalue::Repeat` (dòng 372; cùng kiểu: nhánh `Aggregate(Array)` dòng 414) | `relate(el, &s, &dslots, false)` | `…, true` | **CHẶT hơn**: với `inv = true`, `relate` thêm ràng buộc ngược `dst ⊒ src` cho mọi vị trí region và coi phần bên trong là bất biến. Không bỏ ràng buộc nào. |
| 591 | kết quả lời gọi (dòng 602) | `relate(&ret_inst, &rl, dslots, false)` | `…, true` | **CHẶT hơn**: cùng cơ chế (thêm chiều ngược cho vị trí region của kết quả). Không bỏ ràng buộc nào. |
| 554 | kiểu khai báo của `&self` (dòng 565) | `SelfKind::Ref ⇒ Ty::Ref(false, Self)` | `Ty::Ref(true, Self)` | **CHẶT hơn**: `relate` xử lý `Ref(m, inner)` bằng `relate(inner, …, inv ‖ m)`, nên pointee bị coi bất biến; `walk` chỉ khớp vị trí region theo cấu trúc (cùng số vị trí với `Ref(false)`) nên không đổi gì khác. Không bỏ ràng buộc nào. |

  Cả ba đều CHỈ THÊM ràng buộc outlives, không bỏ/đổi ràng buộc nào nên **không có đột biến nào LỎNG hơn bản gốc** ⇒ không cần chứng minh "ràng buộc dư thừa về soundness". Lập luận đơn điệu: tập ràng buộc tăng ⇒ region (nhỏ nhất thoả mãn) chỉ lớn lên ⇒ khoản vay sống thêm ⇒ số xung đột/lỗi "không sống đủ lâu" chỉ tăng; mọi phán quyết của borrowck đơn điệu theo tập ràng buộc nên chúng chỉ có thể TỪ CHỐI THÊM, không bao giờ chấp nhận thêm; lập luận không dùng giả thiết gì về tính khả biến nên đúng cả với kiểu có mutability bên trong (ở đó bất biến được cài bằng chính các ràng buộc hai chiều này). Bằng chứng đo (6 000 chương trình mỗi lần, bộ sinh có `interior_mut` với Cell/Mutex/Atomic): bản gốc và cả ba bản đột biến đều ra **0 âm tính giả và 127 dương tính giả** — oracle động KHÔNG phân biệt được chúng (tức là không quan sát được khác biệt trên chương trình sinh ra), nên hướng dựa vào đọc mã chứ không dựa vào đo. Ngược lại, đột biến theo hướng LỎNG (bỏ chiều ngược của vị trí bất biến) bị bắt: tắt quy tắc `Cell` bất biến ⇒ 24 âm tính giả/3 000 chương trình. Rủi ro còn lại của ba đột biến là dương tính giả (chặn nhầm), không phải an toàn. **Chờ Giang chấp nhận lập luận.**
- **Kịch bản `interior_mut` với Mutex/Atomic THẬT (đã có):** ba biến thể — `Cell` (20%: trực tiếp, ADT giữ `&Cell`, hàm generic, tuple, `Option`, `putc`), `Mutex<&i32, L>` (40%: gán khoá chứa tham chiếu tới thứ chết ngắn hơn rồi đọc qua `with`), `Atomic<u32>` (40%: mượn `&Atomic` tới thứ chết rồi `fetch_add`). Oracle động hiểu `Cell/Mutex/Atomic::new/get/set/load/store/swap/fetch_add/fetch_sub/with` (`with` tạo khoản vay `&!` con của khoản vay trên khoá). Độ phủ (20 000 chương trình, tổng / chấp nhận+sạch / oracle thấy vi phạm): `interior_mut` 3 700 / 1 194 / 2 415; `interior_mut_mutex` 1 561 / 510 / 1 033; `interior_mut_atomic` 1 523 / 474 / 1 031; ngưỡng ≥ 300 mỗi loại đạt; **0 âm tính giả**.
- **Kiểm "tắt bản sửa" (3 000 chương trình):** tắt quy tắc bất biến của CẢ NHÓM (Cell+Mutex+Atomic) ⇒ **24 âm tính giả** (oracle bắt); chỉ tắt Mutex/Atomic, giữ Cell ⇒ **0** âm tính giả. **Nói thẳng:** với Mutex/Atomic kiểm này KHÔNG chứng minh được quy tắc bất biến là cần thiết, vì hiện không có đường nhét tham chiếu sống ngắn vào chúng — đối số của `with` phải `Send` (cấm mọi tham chiếu) và `Atomic` chỉ chứa số — nên chương trình tấn công bị chặn bởi quy tắc `Send` và quy tắc outlives thường, không bởi quy tắc bất biến. Quy tắc bất biến cho Mutex/Atomic là PHÒNG THỦ CHIỀU SÂU, chỉ thể hiện qua Cell. Khi 8.D cho phép tham chiếu trong `Arg` hoặc luồng có phạm vi, PHẢI thêm tấn công riêng cho Mutex vào bộ sinh và chạy lại kiểm tắt bản sửa. Ghi vào KNOWN_LIMITATIONS; **M8 là "ĐẠT CÓ ĐIỀU KIỆN"** vì lý do này (cộng các đột biến M7 chưa giải quyết).
- **Loại vị từ khỏi `pure_preds` (M7):** vị từ có tham số/`self` thuộc kiểu có thể chứa ô (lang `cell`, rồi Mutex/Atomic*) bị loại; tham số kiểu CÓ ràng buộc trait cũng bị loại (impl của trait có thể đọc ô), tham số kiểu không ràng buộc thì không (tính tham số: thân không quan sát được nội dung). `TypeDb::may_have_interior_mut`, test `gt-oblig/tests/pure_preds_interior_mut.rs`.

### 1. Danh sách lang item mới (vào TCB, GRIT_PLAN mục 3.3 — mỗi cái kèm hợp đồng)
Tất cả khai báo CHỈ trong lib/core/prelude (E1002 nếu ở nơi khác); thân của chúng là intrinsic trusted không được kiểm (D22); hợp đồng dưới đây là thứ ta buộc phải tin và là thứ test kiểm:
1. **`cell` — `Cell<T>`** (kiểu thử cho điều kiện cứng). Bất biến: giá trị chỉ đổi qua `set`. Quyền truy cập: `get`/`set` qua `&self`; KHÔNG `Sync`, `Send` iff `T: Send`. Region: mọi vị trí bên trong bất biến.
2. **`mutex` — `Mutex<T, L>`**, `L` là kiểu đánh dấu cấp khoá (§3). Bất biến: tại mọi thời điểm có ≤ 1 luồng chạy bên trong `with`. Quyền truy cập: chỉ qua `Mutex::with(&self, f, arg)` (API có phạm vi, KHÔNG có guard/`unlock` rời) — khoá giữ đúng trong lời gọi `f`. `Send`/`Sync` iff `T: Send`. Mọi vị trí region bên trong bất biến.
3. **`atomic` — `Atomic<T>`** với `T: AtomicInt` (trait lang do prelude impl cho `bool, i32, u32, i64, u64, usize`). Bất biến: mọi thao tác nguyên tử, thứ tự theo memory ordering ĐƯỢC TRUYỀN. Quyền truy cập: qua `&self`. `Send`/`Sync` luôn. Mọi thao tác nhận `AtomicOrdering` BẮT BUỘC (không tham số mặc định).
4. **`ordering` — `enum AtomicOrdering { Relaxed, Acquire, Release, AcqRel, SeqCst }`** (kiểu thường, không phải từ khoá).
5. **`sync` — trait tự động `Sync`**, tương tự `Send` (§2).
6. **`effect_poly`** — đánh dấu hàm lang có tham số kiểu hàm với hiệu ứng đa hình (§3).
7. **Thuộc tính `#level("n")`** trên kiểu đánh dấu khoá — gán cấp (§3).
Mỗi lang item có test hợp đồng riêng (corpus + thuộc tính). Thông dịch MIR cài chúng (tuần tự, tất định) chỉ là CÔNG CỤ TEST, NGOÀI TCB: **M10 phải cài bằng atomics và khoá LLVM/hệ điều hành thật; ngữ nghĩa của thông dịch KHÔNG được coi là bằng chứng cho ngữ nghĩa codegen** (thông dịch không thể hiện đua dữ liệu hay hành vi memory ordering).

### 2. (a)+(b) Chia sẻ giữa luồng và Sync-like tự suy
- **Đường chia sẻ duy nhất ở Phase 1: `■` (static) có kiểu `Sync`** (D11 đã cho phép "biến toàn cục khả biến qua kiểu đồng bộ"). Static sống mãi nên không treo; luồng truy cập bằng TÊN, không truyền tham chiếu (Q51 giữ: tham chiếu không `Send`). `■ X: T ≔ …` đòi `T: Sync` (E0501, thông báo "không Sync"). Kiểu sở hữu chung (`Arc`-like) để 8.D.
- **`Sync` suy theo cấu trúc** (như `Send`): nguyên thuỷ/hàm `Sync`; `&T`, `&!T`: `Sync` iff `T: Sync`; con trỏ thô, `Arena`, `Cell<T>`: KHÔNG; `Mutex<T,L>`: iff `T: Send`; `Atomic<T>`: có; ADT/tuple/mảng: mọi thành phần `Sync`; tham số kiểu cần ràng buộc `Sync`. `Send` cập nhật: `Mutex<T,L>` iff `T: Send`, `Atomic` có, `Cell<T>` iff `T: Send`.

### 3. (c) Cấp khoá, thứ tự tăng nghiêm ngặt, tóm tắt hiệu ứng `lock(...)`
- **Cấp khoá = kiểu đánh dấu mang thuộc tính cấp**: `#level("10") ▢ CfgLock { }` rồi `Mutex<Config, CfgLock>`. Cú pháp thuộc tính hiện có nhận ident hoặc chuỗi nên số viết dạng chuỗi. KHÔNG thêm cú pháp mới của ngôn ngữ (không const generic).
- **Hiệu ứng `lock(L)`** (cú pháp hiệu ứng đã có) ghi tên kiểu đánh dấu. `Mutex::with` có hiệu ứng `lock(L)` (L lấy từ đối số kiểu thứ hai của lời gọi) hợp với hiệu ứng của hàm `f` truyền vào. Tóm tắt hiệu ứng truyền xuyên hàm qua cơ chế E0801 sẵn có (khai báo ⊇ suy ra).
- **Quy tắc thứ tự — kiểm tại mỗi lời gọi `Mutex::with(m, f, a)`**: mọi `lock(L')` trong hiệu ứng của `f` (đã là bao đóng bắc cầu nhờ E0801) phải có cấp(L') > cấp(L) TUYỆT ĐỐI; vi phạm (kể cả L' = L: tự khoá lại) ⇒ **E0502**. Vì khoá giữ đúng trong lời gọi `f`, mọi khoá có thể lấy khi đang giữ L đều nằm trong tóm tắt của `f`; nên kiểm không cần luồng dữ liệu về "tập khoá đang giữ" và đầy đủ (không sót đường lồng). Thứ tự toàn cục tăng nghiêm ngặt ⇒ không chu trình chờ ⇒ không deadlock.
- **Hiệu ứng đa hình theo hàm truyền vào (giải Q52)**: hàm lang `spawn` và `Mutex::with` nhận tham số kiểu hàm mà hiệu ứng KHÔNG cố định: M4 chấp nhận mọi tập hiệu ứng ở tham số hàm của hàm được đánh dấu `#lang(effect_poly)`, và hiệu ứng của lời gọi = hiệu ứng khai báo ∪ hiệu ứng kiểu của đối số hàm. Với `spawn`: hiệu ứng của worker truyền vào người gọi TRỪ `lock(*)` (worker không chạy lồng trong khoá người gọi đang giữ nên không tạo cạnh thứ tự; worker tự bị kiểm thứ tự trong chính nó). Tập hiệu ứng worker được phép: **`lock(L)`, `mem`, `io`, `st`, `div`**; `io` được phép (hiệu ứng thuộc `Cap<…>` đã bị chặn bởi D28/D29 nên worker không tự phát capability; người gọi phải khai `io`); `ffi` bị cấm Phase 1 (D14). Cập nhật E0501/Q52 cho khớp.
- **Kết quả `with` không chứa tham chiếu** (`R: Send`, `Arg: Send` — Send cấm mọi tham chiếu): ngăn `&!T` trong khoá rò ra ngoài lời gọi.

### 4. (d) Atomics bắt buộc memory ordering tường minh
- Mọi thao tác (`load/store/swap/fetch_add/fetch_sub/compare_exchange`) có tham số `AtomicOrdering` KHÔNG mặc định ⇒ thiếu đối số là lỗi arity thường (E0301). Đối số ordering phải viết THẲNG là biến thể (`AtomicOrdering::Acquire`); biểu thức khác ⇒ **E0503**. Tổ hợp không hợp lệ ⇒ **E0503**: `load` với `Release`/`AcqRel`; `store` với `Acquire`/`AcqRel`; `compare_exchange` với thứ tự thất bại `Release`/`AcqRel` hoặc mạnh hơn thứ tự thành công. (E0503 là mã mới: bảng mã lỗi + docs/errors ≥3 fail + ≥3 pass.)

### 5. Rủi ro / đánh đổi
- API khoá có phạm vi (`with`) không biểu diễn được giữ-khoá-qua-nhiều-hàm bằng guard; đổi lại kiểm thứ tự đầy đủ mà không cần phân tích sống của guard (an toàn hơn). Ghi vào KNOWN_LIMITATIONS.
- Không có oracle động cho đua dữ liệu/deadlock (thông dịch tuần tự): độ tin cậy dựa corpus + test cấu trúc + đột biến; M10 cần kiểm thử luồng thật (ThreadSanitizer/loom-like) trước khi tuyên bố đa luồng.

## ADR-028 — M9: `gritc`, Cổng phán quyết, secret scanner — DỰ THẢO viết TRƯỚC khi code (2026-10-08; CHỜ GIANG DUYỆT — chưa có dòng mã M9 nào)

### 0. Điều kiện xuất phát (nói thẳng)
- M8 xong về mã (nửa 1: dừng, hiệu ứng, DomainQuery; nửa 2: `spawn`, `Send`/`Sync`, `Mutex`/`Atomic`, thứ tự khoá, ordering). Cổng đầy đủ xanh (634 test). **Chưa có codegen (M10)**: ở M9 `gritc build` KHÔNG sinh binary thật và `gritc run` KHÔNG chạy mã máy; phần "chạy" của M9 dùng thông dịch MIR tuần tự (§1). Mọi tuyên bố "ĐỎ ⇒ không chạy" ở M9 kiểm bằng thông dịch; M10 phải lặp lại kiểm bằng binary thật.
- **Hai điều kiện cứng đang áp dụng cho M9:** (a) GRIT_PLAN §7 điểm 10: không còn đột biến "xoá thêm check" chưa giải quyết ở `gt-oblig/src/analysis.rs` (69 đột biến nguy hiểm: `analysis.rs` 62 + `driver.rs` 7, xem KNOWN_LIMITATIONS "gt-oblig") và có chế độ **giữ mọi check** làm MẶC ĐỊNH; (b) điểm 11: `gritc` không được sinh binary nếu E0601 (M7) hoặc E0307 (M5) chưa triển khai và qua test. E0601 và E0307 ĐÃ triển khai và có corpus; M9 biến chúng thành cổng chặn kiểm được ở mức CLI (§5).

### 1. Lệnh `gritc` và cấu trúc crate
- **Crate:** `gt-driver` (thư viện: chạy chuỗi pass, bộ tổng hợp phán quyết, bằng chứng/attestation, báo cáo JSON), `gt-secrets` (thư viện: S1xx/S2xx), `gritc` (binary mỏng: đọc đối số, gọi `gt-driver`, ánh xạ exit code). Toàn bộ logic kiểm tra nằm ở thư viện đã có; `gritc` KHÔNG tự suy phán quyết (một nguồn sự thật duy nhất, D17).
- `gritc check <tệp|thư mục> [--json] [--deny-yellow] [--checks=all|proven]`: chạy lexer → parser → resolve → types → MIR → borrowck → oblig (nghĩa vụ) → dừng → hiệu ứng/đa luồng → secret scanner; in chẩn đoán (người đọc được hoặc JSON schema v1 có version); KHÔNG ghi tệp nào ngoài báo cáo yêu cầu.
- `gritc build <tệp> [-o ra] [--checks=…]` (M9): `check` + ghi **gói trung gian** `*.gtmir` (MIR đã hạ + danh sách check giữ/xoá + attestation băm). Ghi nguyên tử (tệp tạm rồi đổi tên) và CHỈ khi phán quyết ≤ VÀNG cho phép. M10 thay gói bằng binary LLVM.
- `gritc run <tệp> [--checks=…]` (M9): `check` rồi chạy gói bằng **thông dịch MIR tuần tự** (công cụ tham chiếu, NGOÀI TCB: không phải bằng chứng cho codegen). In rõ "chạy bằng thông dịch tham chiếu". M10 chạy binary thật.
- `gritc explain <mã>`: in `docs/errors/<mã>.md` (nhúng lúc biên dịch bằng `include_str!`; mã lạ ⇒ exit 3). `gritc fmt [--check]`: dùng `gt-fmt` (chuẩn hoá về dạng canonical; `--check` exit 1 nếu khác).
- Không có đối số ẩn, không có cấu hình ngầm; cùng đầu vào + cùng phiên bản ⇒ cùng đầu ra (D9/D20).

### 2. Chế độ giữ mọi check — MẶC ĐỊNH (trả lời điều kiện cứng điểm 10)
- `--checks=all` (**mặc định**): mọi `Assert` do M5 sinh ra ĐƯỢC GIỮ, kể cả check đã chứng minh. Bộ giải nghĩa vụ vẫn chạy và vẫn báo ĐỎ (E0601…) và GHI CHÚ N06xx; chỉ khác là KHÔNG xoá. `--checks=proven`: xoá check đã chứng minh (đường M7 hiện có) — chỉ dùng cho đo hiệu năng và thử nghiệm, phải gõ tường minh.
- **Điều kiện đổi mặc định sang `proven`:** (1) mọi đột biến "xoá thêm check" của `analysis.rs`/`driver.rs` đã bị giết hoặc có lập luận tương đương được Giang chấp nhận; (2) báo cáo đột biến mới trên `analysis.rs` đạt cùng ngưỡng như `regions.rs`; (3) Giang duyệt bằng văn bản. Đến lúc đó cờ mặc định là hằng số duy nhất trong `gt-driver`, có test khoá giá trị.
- Test bắt buộc: chương trình mẫu chạy qua `gritc run` ở `all` có số `Assert` thực thi ≥ ở `proven` và KHÔNG có khác biệt quan sát được ngoài các abort thêm vào chỗ chương trình sai; mutation: đột biến cờ mặc định phải bị bắt.

### 3. Từ chối chạy khi ĐỎ hoặc ICE; exit code
- **Một cổng duy nhất:** `gt-driver::verdict(pass_results) -> Verdict { Green, Yellow, Red, Ice }`. `build` và `run` nhận ĐÚNG đối tượng `Verdict` do `check` trả về trong cùng tiến trình (không gọi lại, không tái hiện logic). Chỉ `Green`/`Yellow` (và `Yellow` khi KHÔNG `--deny-yellow`) mở cổng; `Red`/`Ice` ⇒ không ghi tệp đầu ra, không chạy.
- **ICE:** mọi pass chạy qua `gt_stack::run_with_big_stack`; panic hay lỗi tạo luồng ⇒ `E9901` ⇒ `Ice`. Bộ tổng hợp tự phòng thủ: pass nào thiếu kết quả (chưa chạy, trả lỗi không rõ) ⇒ `Ice`, không bao giờ coi "không có chẩn đoán" là sạch nếu pass không báo đã hoàn tất (danh sách pass bắt buộc ở §5).
- **Exit code (D17 giữ nguyên):** `0` = qua (có thể kèm VÀNG), `1` = có ĐỎ (hoặc có VÀNG khi `--deny-yellow`), `2` = ICE, **`3` = lỗi dùng/IO** (đối số sai, không đọc được tệp, mã `explain` lạ). Sau khi cổng mở, `gritc run` trả: `0` nếu chương trình kết thúc bình thường; `70` nếu chương trình **abort** (D3: tràn, chỉ số, chia 0… — mọi `Assert` thất bại). Mã thoát tuỳ ý của chương trình người dùng đi qua JSON (`run.exit_status`), KHÔNG qua exit code của `gritc`, để 1/2/3/70 không bao giờ mơ hồ. Mọi exit code ở M9 có test ở mức tiến trình.
- Test bắt buộc ("ĐỎ ⇒ không output, không chạy"): với mẫu ĐỎ mọi lệnh `build`/`run` trả 1, KHÔNG tạo tệp `-o`, KHÔNG gọi thông dịch (đếm bằng móc đo lường test); với mẫu ICE (chèn panic bằng hook test-only) trả 2 như vậy; với mẫu VÀNG: chạy và in cảnh báo, `--deny-yellow` ⇒ 1 và không chạy.

### 4. VÀNG, `#allow` có lý do, `--deny-yellow`
- VÀNG = mã `S…` (secret scanner, S1xx/S2xx theo mục 5 của kế hoạch). `N…` là GHI CHÚ, không phải VÀNG; ĐỎ `E…` không có cách tắt.
- `#allow(S1xx, "lý do")` đặt TRƯỚC item; phạm vi = item đó. **Lý do bắt buộc, không rỗng** (thiếu/rỗng ⇒ ĐỎ, mã mới **E1301**-họ: sẽ chọn số khi cài, đưa vào bảng mã + docs + ≥3 fail/≥3 pass); `#allow` mã ĐỎ hoặc mã không tồn tại ⇒ ĐỎ; `#allow` không dùng tới ⇒ GHI CHÚ (không im lặng nuốt). Mọi `#allow` đã áp dụng xuất hiện trong JSON `allowed:[{code, reason, span}]` làm dấu vết kiểm toán.
- `--deny-yellow`: mọi VÀNG còn lại sau `#allow` ⇒ exit 1 và không chạy. Mặc định: VÀNG ⇒ chạy + in cảnh báo.

### 5. Cổng chặn cứng E0601 và E0307 (điểm 11)
- `gt-driver` giữ **danh sách pass bắt buộc** (`REQUIRED_PASSES`): tên các pass phải báo "đã hoàn tất" trong attestation, trong đó có `m5.return_paths` (E0307) và `m7.const_bounds` (E0601). Thiếu một pass bắt buộc (cấu hình sai/biên dịch thiếu) ⇒ `Ice`, KHÔNG sinh gói, KHÔNG chạy.
- Test CLI: các mẫu `tests/fail/E0601_*` và `E0307_*` qua `gritc build`/`run` PHẢI ra exit 1 và không có tệp đầu ra (chạy mọi mẫu của hai mã). Test "gỡ pass": dựng `gt-driver` với danh sách pass thiếu `m7.const_bounds` ⇒ `gritc build` exit 2.
- Attestation (gói `*.gtmir`): băm nguồn + phiên bản gritc + danh sách pass đã chạy + kết quả + chế độ `--checks`; M10 IR Guard đối chiếu.

### 6. Báo cáo JSON "check còn lại" (remaining checks)
- Thêm vào JSON `gritc check --json` (schema v1, **chỉ thêm trường** theo quy tắc tương thích; tăng `schema_version` chỉ khi đổi/xoá): `checks: { mode: "all"|"proven", kept: [...], deleted: [...], would_delete: [...] }`. Mỗi phần tử: `{ id, fn, kind (overflow.Add, index, div_zero…), span, status: "kept_not_proven" | "kept_mode_all" | "deleted_proven" , solver: "interval+zone"|"exhaustive"|null }`.
- Ở `--checks=all`: `deleted` rỗng; `would_delete` liệt kê những check mà `proven` sẽ xoá — đây là nguồn dữ liệu để người/AI đánh giá độ tin cậy trước khi bật `proven`. `kept` gồm cả check giữ vì chưa chứng minh được (`kept_not_proven`) và vì chế độ (`kept_mode_all`).
- Thứ tự xác định (theo hàm, vị trí). Test golden trên vài chương trình mẫu; kiểm: tổng `kept + deleted` = số `Assert` của MIR.

### 7. Secret scanner (S1xx/S2xx)
- Theo mục 5 của kế hoạch: mẫu khoá API/token/khoá riêng/URL kèm thông tin xác thực trong literal chuỗi và comment; mỗi mẫu một mã `S…`, mức VÀNG, có test pass/fail (≥3 mỗi loại) và tài liệu giới hạn (không phải bộ quét đầy đủ; có dương tính giả/âm tính giả). Chạy trên nguồn đã qua lexer (biết chuỗi/comment), không trên MIR.

### 8. Rủi ro / đánh đổi
- Thông dịch MIR là "bộ chạy tham chiếu" mang đi trong sản phẩm: sai ngữ nghĩa của nó KHÔNG phá bảo đảm an toàn của binary M10 nhưng có thể gây hiểu nhầm; nhãn rõ trong đầu ra và tài liệu, không dùng làm bằng chứng codegen.
- `--checks=all` mặc định làm chương trình chậm hơn; chấp nhận cho tới khi điều kiện §2 đạt.
- Phạm vi M9 không gồm: codegen, LSP, `rig`, `prove`/`recheck`.

### 9. Câu hỏi cho Giang
- **Q53** Duyệt chia crate `gt-driver`/`gt-secrets`/`gritc` và việc `build` ở M9 sinh gói `*.gtmir` (chưa phải binary)?
- **Q54** Duyệt mặc định `--checks=all` và ba điều kiện đổi mặc định ở §2?
- **Q55** Duyệt exit code thêm `3` (lỗi dùng/IO) và `70` (chương trình abort) cho `run`, mã thoát tuỳ ý của chương trình qua JSON?
- **Q56** Duyệt `#allow` bắt buộc lý do không rỗng, lỗi thiếu lý do là ĐỎ (mã mới họ E13xx), và `#allow` không dùng tới là GHI CHÚ?
- **Q57** Duyệt `REQUIRED_PASSES` làm cổng chặn cứng E0601/E0307 ở mức CLI (§5)?
- **Q58** Duyệt trường JSON `checks.{kept,deleted,would_delete}` (§6) là thêm trường vào schema v1?

### 10. Phụ lục — duyệt và sửa của Giang (2026-10-09), cài đặt thực tế
- **Q53–Q58 duyệt**, kèm: (a) `--checks=all` mặc định cho tới khi điều kiện đột biến "xoá thêm check" giải quyết; nghĩa vụ không chứng minh được và không kiểm được lúc chạy vẫn ĐỎ ở mọi chế độ (D25) — test `keep_all.rs`: mọi mẫu ĐỎ M7 giữ nguyên mã ở cả hai chế độ. (b) Mã thoát phân vùng, ghi vào D17 (GRIT_PLAN) và `gt-driver/src/verdict.rs`; test cả hai phía. (c) Backend `interpreter` ghi ở MỌI đầu ra (JSON `backend`, dòng tóm tắt, tiêu đề gói). (d) Bộ quét secret đủ S1xx (literal/entropy) và S2xx (luồng `Secret<T>`), `#allow` có lý do, `--deny-yellow`, ICE bắt panic thành mã riêng và không bao giờ chạy. (e) E0601/E0307 qua driver thật. (f) JSON "check còn lại", `gritc fmt` nối `gt-fmt`, `gritc explain` đọc `docs/errors/`.
- **Lệch đã sửa theo GRIT_PLAN §6.1:** `gt-driver` là crate có CẢ thư viện lẫn binary `gritc` (kế hoạch ghi `gt-driver/` = binary `gritc`; bản ADR đầu tách "gritc" riêng — bỏ). Thêm `gt-secrets`. Thông dịch MIR chuyển từ công cụ test thành `gt_mir::interp` (bộ chạy tham chiếu, NGOÀI TCB) để `run` và test dùng chung một nguồn.
- **Mã mới:** `S102` (entropy), `S202` (Secret → sink io), `E1401` (`#allow` sai), `N1401` (`#allow` thừa). `#allow` chỉ nhận mã VÀNG đã biết {S101, S102, S201, S202}; lý do không rỗng.
- **Sơ hở M7 phát hiện khi chạy corpus qua driver thật:** mã `E1001` (`⚠` thiếu bằng chứng; con trỏ thô ngoài `⚠`) có trong bảng mã lỗi và có mẫu `fail` nhưng CHƯA được cài ở bất kỳ pass nào — gritc đã chấp nhận các mẫu đó (XANH). Đã cài `gt-oblig/src/unsafe_check.rs` (D21: Phase 1 chưa giải được nghĩa vụ `⊢` nào ⇒ mọi `⚠` ở mã người dùng là ĐỎ; kiểu con trỏ thô ngoài `⚠` là ĐỎ; lib/core miễn theo D22).
- **Canary (`selftest`)**: trước mỗi phán quyết XANH/VÀNG, gritc kiểm lại bằng hai chương trình mẫu rằng E0601 và E0307 VẪN bị bắt (kết quả nhớ trong tiến trình); hỏng ⇒ ICE. Đây là lớp phòng thủ thứ hai cho điều kiện cứng điểm 11 ngoài danh sách pass bắt buộc.
- **Chèn lỗi để kiểm cổng:** biến môi trường `GRITC_FAULT=panic:<pass>|skip:<pass>` (chỉ làm gritc TỪ CHỐI thêm: panic ⇒ ICE, bỏ pass ⇒ thiếu pass bắt buộc ⇒ ICE; không có chiều ngược). Ghi rõ vì nó nằm trong binary phát hành.

## ADR-029 — M10: codegen LLVM, IR Guard, gt-rt — DỰ THẢO viết TRƯỚC khi code (2026-10-09; CHỜ GIANG DUYỆT — chưa có dòng mã M10 nào)

### 0. Điều kiện xuất phát (nói thẳng)
- M9 xong về mã (gritc check/build/run/explain/fmt, cổng phán quyết, bộ quét secret). **M8 và M9 chỉ "đạt có điều kiện"**: ADR-027 §0 (quy tắc bất biến cho Mutex/Atomic chưa chứng minh được là cần bằng oracle) và 69 đột biến "xoá thêm check" của `gt-oblig` (KNOWN_LIMITATIONS). Hệ quả cho M10: **mặc định `--checks=all` giữ nguyên** — codegen mặc định sinh MỌI `Assert` của MIR; chỉ `--checks=proven` mới bỏ check đã chứng minh, và phải gõ tường minh.
- Hai điều kiện cứng còn áp dụng: GRIT_PLAN §7 điểm 10 (mặc định giữ mọi check) và 11 (E0601/E0307 qua driver thật — đã có test qua `gritc`). Ghi nhớ: khi có binary thật, "ĐỎ/ICE ⇒ không có tệp đầu ra" phải được kiểm lại bằng test mức tiến trình cho `gritc build -o prog.exe` (hiện chỉ kiểm cho gói `.gtmir`).

### 1. Môi trường thật (đo ngày 2026-10-09 — KHÔNG giả định)
| Hạng mục | Kết quả đo |
|---|---|
| Ổ C: | 275,6 GB tổng, **10,1 GB trống** (lệnh nói "vừa thêm 15 GB" nhưng số đo KHÔNG thấy: trống vẫn ~10–11 GB) |
| Ổ D: | 200,4 GB tổng, **151 GB trống** (repo, `target/`, công cụ ở đây) |
| RAM | **15,6 GB vật lý** (lúc đo trống 3,4 GB); bộ nhớ ảo (commit limit) tổng 36,1 GB, trống 8,3 GB |
| Paging file | `C:\pagefile.sys` do hệ thống tự quản lý, cấp 20,9 GB, đỉnh dùng 7,6 GB. **Paging file nằm trên C:** (chỉ còn 10 GB trống: nếu C: đầy thì paging file không giãn được ⇒ WinError 1455 dù RAM còn) |
| CPU | i5-12450H, 12 luồng logic |

- **WinError 1455 là thiếu bộ nhớ ảo (commit limit = RAM + paging file), không phải thiếu ổ đĩa** (ghi nhận theo Giang). Tệp hướng dẫn môi trường (`docs/ENVIRONMENT.md`, §7) phải ghi: kiểm "Advanced system settings → Performance → Virtual memory", giữ paging file ≥ 24 GB (hoặc tự quản lý + giữ C: ≥ 15 GB trống), đóng chương trình nặng khi liên kết, và `CARGO_BUILD_JOBS` thấp (≤ 2) khi biên dịch/liên kết LLVM.
- **Khuyến nghị:** chuyển paging file sang D: (151 GB trống) hoặc giải phóng C:. Đây là việc của người dùng (cài đặt hệ thống); tôi không tự đổi.

### 2. LLVM: bản dựng sẵn, phiên bản, binding, cách ghim
- **Chọn LLVM 20.1.8** (bản chính thức `clang+llvm-20.1.8-x86_64-pc-windows-msvc.tar.xz`, 940 MB tải về). Lý do: (a) `llvm-sys 201.1.0` ↔ LLVM 20.1; `inkwell 0.10.0` (2026-08-06) hỗ trợ tính năng `llvm20-1`; (b) có bản chính thức Windows MSVC khớp toolchain `x86_64-pc-windows-msvc` đang dùng; (c) 21/22 mới hơn nhưng ít bằng chứng dùng; 18/19 cũ hơn mà không có lợi. KHÔNG build LLVM từ nguồn (10–20 GB+, quá nặng cho máy này).
- **Kiểm THẬT bản dựng sẵn** (đã làm, không giả định):
  1. Liệt kê nội dung bản 20.1.8 (truyền luồng, 5 010 mục): có `bin/llvm-config.exe`, **137 `LLVM*.lib`** (static, 0,27 GB), `lib/LLVM-C.lib` + `bin/LLVM-C.dll` (70 MB); tổng giải nén **4,19 GB** nhưng 3,09 GB là ~123 công cụ `.exe` không cần. Chỉ trích `llvm-config.exe`, `LLVM-C.dll`, `lib/*.lib`, `include/llvm*` ⇒ **662 MB** trên D: (đã trích tại `D:\Tools\llvm-20.1.8`).
  2. `llvm-config.exe --version` ⇒ `20.1.8`; `--host-target` ⇒ `x86_64-pc-windows-msvc`; `--link-static --libs` liệt kê đúng thư viện.
  3. **Hai đường mặc định của `llvm-sys` GÃY với bản này:** (i) liên kết TĨNH: `llvm-config --system-libs` đòi `libxml2s.lib`, bản chính thức **KHÔNG kèm** (không có libxml2/zstd/zlib trong `lib/`) ⇒ lỗi liên kết; (ii) liên kết ĐỘNG qua `llvm-config --link-shared`: báo `LLVM-20.dll is missing` (bản chính thức chỉ có `LLVM-C.dll`, không có `LLVM-20.dll`).
  4. **Đường dùng được (đã chạy thật):** liên kết thẳng `LLVM-C.lib` ↔ `LLVM-C.dll` (C API). Chương trình thử (ngoài repo, `rustc` trực tiếp): tải DLL 20.1.8, tạo module + hàm, `LLVMVerifyModule` ok, in IR, khởi tạo target X86, `LLVMGetTargetFromTriple` ok, `LLVMCreateTargetMachine`, **xuất được file object COFF** — toàn bộ đường codegen cần cho M10.
- **Phương án dự phòng đã xét** (nếu `no-llvm-linking` có vấn đề khi cắm vào `inkwell`/`llvm-sys`): (A) tĩnh + tạo `libxml2s.lib` rỗng bằng `lib.exe` (≈ 0 MB, độ phức tạp thấp; mã LLVM dùng libxml2 chỉ cho trộn manifest Windows, ta không dùng) — nhưng liên kết tĩnh toàn bộ LLVM ngốn RAM/commit (rủi ro 1455) và tạo `gritc.exe` lớn; (B) tải bản của cộng đồng có đủ `libxml2s.lib`/`LLVM-20.dll` (~1–2 GB, phụ thuộc bên thứ ba ⇒ phải ghim băm); (C) `llvm-sys` với `LLVM_SYS_201_PREFIX` + bản tự dựng tối thiểu (X86 + core) từ nguồn (≈ 8–12 GB đĩa, nhiều giờ, nặng RAM) — loại. **Đề xuất: phương án chính (liên kết động `LLVM-C`), dự phòng A.**
- **Binding:** `inkwell 0.10.0` với `features = ["llvm20-1-no-llvm-linking"]` (an toàn hơn gọi `llvm-sys` thô: kiểu có vòng đời), cộng `build.rs` của `gt-codegen-llvm` phát `cargo:rustc-link-search=native=$GRIT_LLVM_DIR/lib` và `cargo:rustc-link-lib=dylib=LLVM-C`. **Bước 0 của M10 là một spike** (≤ 1 giờ): chương trình `inkwell` tối thiểu in IR và xuất object; nếu `llvm-sys` với `no-llvm-linking` vẫn đòi `llvm-config`/biến môi trường thì chuyển sang dự phòng A hoặc `llvm-sys` thô — kết quả ghi vào ADR trước khi viết mã codegen. Cần ADR phụ thuộc ngoài (kế hoạch: "ADR nếu có phụ thuộc ngoài"): `inkwell`, `llvm-sys` (và chuỗi phụ thuộc bắc cầu của chúng) ghim phiên bản chính xác trong `Cargo.lock` + kiểm `cargo audit`; `gt-codegen-llvm` là crate DUY NHẤT dùng `unsafe`/FFI (các crate khác giữ `#![forbid(unsafe_code)]`; ngoại lệ có khai báo trong `Cargo.toml` của riêng nó).
- **Ghim & vị trí:** thư mục cố định **`D:\Tools\llvm-20.1.8`**; biến môi trường `GRIT_LLVM_DIR=D:\Tools\llvm-20.1.8` (build script đọc; thiếu ⇒ lỗi rõ, không đoán) và `PATH` chứa `%GRIT_LLVM_DIR%\bin` lúc chạy (cần `LLVM-C.dll`). Băm SHA-256 của tệp tải về (`clang+llvm-20.1.8-…tar.xz`) và của `LLVM-C.dll` ghi vào `docs/ENVIRONMENT.md`; script `tools/setup_llvm.ps1` tải, kiểm băm, trích đúng tập tệp cần và chạy `llvm-config --version` — CHƯA viết (chờ duyệt).

### 3. Hạ MIR → LLVM IR
- **Mỗi `Assert` ⇒ kiểm lúc chạy rồi abort (D3):** `br i1 cond, label %ok, label %fail`; `%fail`: `call void @gritrt_abort(i32 <loại>)` (`noreturn`) rồi `unreachable` (CHỖ DUY NHẤT hợp lệ). Mặc định `--checks=all` ⇒ sinh đủ mọi `Assert` của MIR sau M7 chế độ `all`.
- **`Unreachable` của MIR ⇒ abort**, KHÔNG BAO GIỜ thành `unreachable` của LLVM làm điều kiện tối ưu (chứng minh của compiler sai ⇒ chương trình dừng, không chạy tiếp vào hành vi không xác định). **IR Guard từ chối IR chứa `unreachable` không do codegen cố ý sinh có chủ đích**: chỉ chấp nhận đúng mẫu "ngay sau `call @gritrt_abort` đã được đánh dấu `noreturn`" (tên khối `%trap.*`), mọi `unreachable` khác ⇒ E1101.
- Số học: tràn đã có `Assert` riêng ở MIR ⇒ phép toán LLVM dùng wrap (`add`/`sub`/`mul` không `nsw`/`nuw`) để tránh poison làm hỏng ngữ nghĩa D3; chia/`%` đã có `Assert` mẫu số ≠ 0 và `MIN / -1`; truy cập chỉ số đã có `Assert` biên ⇒ `getelementptr` không `inbounds` cho tới khi chứng minh được (an toàn trước, tối ưu sau).
- Tham chiếu ⇒ con trỏ; `noalias`/`readonly` chỉ gắn khi borrowck đã chứng minh (hạ dần, mỗi thuộc tính có Obligation-ID); Phase đầu KHÔNG gắn `noalias` (giảm rủi ro UB do lỗi borrowck), gắn sau khi có test đối chiếu `-O0` ≡ `-O2`.
- Quy ước ABI nội bộ: hàm Grit ⇒ hàm LLVM với `fastcc`/mặc định; `main` ⇒ `@gritrt_start` gọi `main` của người dùng; mã thoát xem §5.

### 4. Đa luồng, Mutex, Atomic (khớp ADR-027)
- **`Atomic<T>`** ⇒ `atomicrmw`/`load atomic`/`store atomic`/`cmpxchg` LLVM thật với ordering lấy từ đối số E0503 đã kiểm (`Relaxed`↦`monotonic`, `Acquire`↦`acquire`, `Release`↦`release`, `AcqRel`↦`acq_rel`, `SeqCst`↦`seq_cst`). Thông dịch tuần tự của M9 KHÔNG phải bằng chứng cho ngữ nghĩa này.
- **`Mutex::with(&self, f, a)`** ⇒ gọi `@gritrt_mutex_lock(ptr)` (SRWLOCK/`pthread_mutex_t` thật qua gt-rt), gọi `f`, rồi `@gritrt_mutex_unlock(ptr)`; abort giữa chừng không cần mở khoá (chương trình chết).
- **`spawn(f, a)`** ⇒ tạo luồng hệ điều hành thật qua gt-rt (`CreateThread`/`pthread_create`), truyền `a` bằng hộp sở hữu (đối số `Send`, E0501); luồng chạy `f(a)`; Phase đầu KHÔNG có `join` (đúng ngữ nghĩa M8); chương trình kết thúc khi `main` trả về (luồng còn lại bị dừng bởi runtime — ghi rõ trong tài liệu).
- Hiệu ứng `lock(L)` và thứ tự khoá là kiểm tĩnh ở M8; codegen không thêm kiểm động thứ tự khoá ở Phase 1.
- **Kiểm thử luồng thật là điều kiện của M10** (thông dịch không tạo ra đua dữ liệu): chạy các chương trình mẫu đa luồng (bộ đếm `Atomic`, `Mutex` tĩnh, nhiều worker) nhiều lần, có chế độ TSan khi toolchain hỗ trợ (hồ sơ `dev`), và mục KNOWN_LIMITATIONS riêng nếu TSan không dùng được trên Windows MSVC.

### 5. gt-rt tối thiểu và mã thoát khi abort
- `runtime/gt-rt` (staticlib Rust, `panic = abort`, `#![no_std]` nếu khả thi, nếu không `std` tối thiểu): `gritrt_start`, `gritrt_abort(kind)`, mutex, tạo luồng, ghi `stderr` một dòng "abort: <loại>" rồi dừng tiến trình NGAY (không unwinding, không cleanup, D3).
- **Mã thoát của CHƯƠNG TRÌNH khi abort = 70** (cùng bảng phân vùng D17 đã duyệt ở M9: vùng chương trình tách khỏi 0–3 của gritc); kèm loại abort trên stderr. Chương trình thoát bình thường ⇒ 0. Test: chương trình tràn số ⇒ 70, KHÁC mã 1 của `gritc` ĐỎ; test cả hai phía như M9.
- `gritc run` M10: biên dịch ra thư mục tạm, liên kết, CHẠY binary, chuyển mã thoát (0/70/…) theo bảng M9; `"backend":"llvm"` trong JSON; `backend:"interpreter"` vẫn dùng được bằng `--backend=interpreter` (đối chứng).

### 6. IR Guard tối thiểu (`gt-guard`)
Chạy SAU codegen, TRƯỚC khi ghi/chạy binary; mọi thất bại ⇒ E1101 (ĐỎ), không sinh output, không chạy:
1. **LLVM verifier** (`LLVMVerifyModule`) phải sạch.
2. **Đối chiếu attestation**: băm MIR sau M7 + chế độ `--checks` + danh sách pass trong IR metadata (`!gt.attest`) phải khớp bản ghi của lần `check` vừa rồi (cùng giá trị attestation M9).
3. **Thao tác nhạy cảm có Obligation-ID đã giải**: mọi `atomicrmw`/`cmpxchg`/atomic `load`/`store`, mọi `call @gritrt_spawn`/mutex, mọi truy cập qua con trỏ thô (không có ở mã người dùng vì E1001) phải mang metadata `!gt.obl` trỏ tới nghĩa vụ đã giải (E0503 cho ordering, E0501 cho spawn, E0502 cho khoá).
4. **`unreachable` chỉ đúng mẫu abort** (§3).
5. Quét metadata đa luồng/ordering nhất quán (ordering trong IR = ordering E0503 đã kiểm).
Mutation riêng cho `gt-guard` (hàm quyết định chấp nhận/từ chối), lô nhỏ, 1 worker.

### 7. Hồ sơ, mục tiêu, benchmark, quy trình thử
- **Hồ sơ `dev` trước** (`-O0`, mọi `Assert` giữ, ASan/UBSan nếu có; TSan nếu có); **`release` sau** (`-O2`) chỉ khi `dev` ≡ `release` trên bộ chương trình đối chiếu. `release` vẫn mặc định `--checks=all`.
- **Hoàn thành M10 khi (đề xuất):** (a) 3 chương trình mẫu THẬT chạy được từ nguồn Grit tới binary và cho kết quả đúng: tính toán số (vòng lặp + đệ quy có `↓`), xử lý mảng/lát có biên được kiểm, đa luồng (`Atomic` + `Mutex` tĩnh + `spawn`); (b) mọi abort dừng NGAY với mã 70 và loại abort; (c) golden test trên LLVM IR của vài chương trình nhỏ; (d) IR Guard có test "IR bị sửa tay bị từ chối"; (e) đối chiếu hành vi `interpreter` ≡ `llvm` trên corpus pass có `main` (trừ phần đa luồng); (f) benchmark nền (GRIT_PLAN 8.G) đo thời gian biên dịch/chạy mỗi mẫu ở `--checks=all` và `--checks=proven`.
- **Môi trường chạy:** một lệnh cargo tại một thời điểm, `CARGO_BUILD_JOBS=2`, `--test-threads=2`; đột biến 1 worker lô nhỏ; không chạy hai bản dựng LLVM đồng thời (RAM).

### 8. Kế hoạch dùng thử thật (sau M10, M11 bắt đầu viết tool nhỏ bằng Grit)
- Sau M10 và khi M11 (Rig v0) bắt đầu, viết công cụ nhỏ THẬT bằng Grit (đề xuất: bộ đếm từ/dòng, trình định dạng bảng, kiểm tra tổng SHA của tệp — mỗi cái < 300 dòng) và dùng `gritc` hàng ngày.
- **Ghi nhận bug phát hiện khi dùng thật:** mỗi phát hiện là MỘT mục trong `docs/FIELD_BUGS.md` (id tăng dần): chương trình tối giản tái hiện + lệnh + kết quả thật + kết quả kỳ vọng + **phân loại theo định nghĩa bug nghiêm trọng của kế hoạch** (1 = false negative của kiểm tra an toàn — mức cao nhất; 2 = ICE/crash; 3 = output không tái lập; 4 = false positive). Quy tắc: (a) bug loại 1 ⇒ DỪNG mọi việc khác, viết test tái hiện (đỏ) TRƯỚC khi sửa, rồi mở rộng bộ sinh/oracle theo grit-contract §3.3 và kiểm "tắt bản sửa"; (b) loại 2–3 ⇒ test hồi quy bắt buộc; (c) loại 4 ⇒ ghi vào KNOWN_LIMITATIONS nếu không sửa; (d) mỗi bug sửa xong thêm mẫu vào `tests/{fail,pass}` có `expect`. Tuần/đợt dùng thử báo số liệu: số bug theo loại, thời gian sửa, bug lặp lại.

### 9. Rủi ro / đánh đổi
- Bản LLVM dựng sẵn thiếu thư viện hệ thống ⇒ dùng đường `LLVM-C.dll` (đã kiểm), phụ thuộc DLL 70 MB ở runtime của `gritc`; phải kèm trong gói phân phối và ghi băm.
- `gt-codegen-llvm` đưa `unsafe`/FFI vào cơ sở tin cậy (TCB 3.3: LLVM + binding); giảm thiểu bằng IR Guard + test đối chiếu `interpreter ≡ llvm`.
- C: chật (10 GB, chứa paging file) là rủi ro vận hành lớn nhất cho việc liên kết nặng; xem §1.
- Thời gian biên dịch `inkwell`/`llvm-sys` lần đầu và RAM khi liên kết: giữ `CARGO_BUILD_JOBS` thấp; spike §2 đo thực tế.

### 10. Câu hỏi cho Giang
- **Q59** Duyệt LLVM 20.1.8 bản dựng sẵn, đặt ở `D:\Tools\llvm-20.1.8`, liên kết động `LLVM-C` (đường duy nhất đã chạy thật), dự phòng A (`libxml2s.lib` rỗng)?
- **Q60** Duyệt `inkwell 0.10.0` (feature `llvm20-1-no-llvm-linking`) + spike bước 0, và việc `gt-codegen-llvm` là crate duy nhất có `unsafe`?
- **Q61** Duyệt hạ `Assert` ⇒ abort với `unreachable` chỉ sau `call @gritrt_abort noreturn`, IR Guard từ chối mọi `unreachable` khác (E1101)?
- **Q62** Duyệt `spawn` ⇒ luồng hệ điều hành thật không `join`, `Mutex::with` ⇒ SRWLOCK/pthread qua gt-rt, `Atomic` ⇒ atomics LLVM với ordering E0503?
- **Q63** Duyệt mã thoát abort của chương trình = 70 (đã có ở D17 M9) và `--backend=interpreter|llvm`?
- **Q64** Chuyển paging file sang D: hoặc giải phóng C: (việc của anh): có thực hiện trước khi bắt đầu M10 không?
- **Q65** Duyệt quy trình `docs/FIELD_BUGS.md` và nguyên tắc "bug loại 1 ⇒ dừng mọi việc"?

### ADR-029 phụ lục — Giang duyệt (2026-10-12) và quyết định cuối Q59–Q65
- **Duyệt:** LLVM **20.1.8** bản dựng sẵn tại `D:\Tools\llvm-20.1.8`, `inkwell 0.10.0`, liên kết động `LLVM-C.lib`/`LLVM-C.dll`. **Băm (đã tự tính, không chỉ tin số GitHub công bố):** gói `clang+llvm-20.1.8-x86_64-pc-windows-msvc.tar.xz` (939 541 912 byte) SHA-256 = `f229769f11d6a6edc8ada599c0cda964b7dee6ab1a08c6cf9dd7f513e85b107f` (tự băm luồng tải về: KHỚP số GitHub); các tệp đã trích: `bin\LLVM-C.dll` = `b84e81d2ffa8fb030b58f1d9ad75ef3ab37f63cd094993c302d9efb34242eaf1`, `bin\llvm-config.exe` = `1a3dd9f3e6769ccd5d7a27135ef85e58f0cb4be3db6765a1c6086b77fb326884`, `lib\LLVM-C.lib` = `bd7e55563f21a9d2e4c0a5cdb48354d6d99e348fd93edef72eb1a647ae311be9`.
- **Điều kiện đã ghi:** (1) `gritc` CẦN `LLVM-C.dll` trên `PATH` lúc chạy khi dùng backend LLVM; (2) binary do `gritc` sinh cho chương trình người dùng KHÔNG phụ thuộc `LLVM-C.dll` lúc chạy — bắt buộc có TEST ở M10 kiểm bằng `dumpbin /dependents` trên exe sinh ra (không được chứa `LLVM-C.dll`, và không chứa DLL nào ngoài thư viện hệ thống/CRT); lý do thiết kế: LLVM chỉ dùng ĐỂ SINH object; exe là kết quả liên kết object + `gt-rt` (staticlib) bằng bộ liên kết hệ thống; (3) `libxml2s.lib` rỗng CHỈ là workaround dự phòng — nếu dùng phải ghi rõ "workaround" ở ADR và tệp môi trường.
- **Vấn đề kỹ thuật nêu thẳng (quyết định nội bộ, fail-closed):** liên kết import tĩnh `LLVM-C.lib` làm `gritc.exe` KHÔNG KHỞI ĐỘNG được khi thiếu `LLVM-C.dll` trên PATH — kể cả `gritc check/fmt/explain` vốn không cần LLVM. **Quyết định:** (a) `gt-codegen-llvm` nằm sau cargo feature `llvm` của `gt-driver` (mặc định BẬT trong dev để cổng đầy đủ chạy M10; `--no-default-features` dựng được `gritc` không LLVM, chỉ backend `interpreter`); (b) nạp DLL TRỄ (`/DELAYLOAD:LLVM-C.dll` + `delayimp.lib`) để chỉ nạp khi backend LLVM thật sự được dùng; thiếu DLL khi cần ⇒ thông báo rõ + mã thoát 3 (lỗi môi trường), KHÔNG sinh output, KHÔNG chạy. Test: chạy `gritc check` với PATH KHÔNG chứa LLVM ⇒ vẫn chạy được.
- **Q59** duyệt như trên. **Q60** duyệt; bước 0 là spike, kết quả ghi vào ADR trước khi viết codegen; `gt-codegen-llvm` là crate duy nhất có `unsafe`. **Q61** duyệt (đúng ràng buộc Giang giao: `Assert` ⇒ kiểm + abort; `Unreachable` ⇒ abort; `unreachable` LLVM CHỈ ngay sau `call @gritrt_abort` noreturn; IR Guard từ chối mọi `unreachable` khác ⇒ E1101). **Q62** duyệt (Mutex/Atomic ⇒ atomics/khoá thật; `spawn` ⇒ luồng HĐH thật qua `gt-rt` tối thiểu; thông dịch MIR KHÔNG phải bằng chứng cho codegen). **Q63** mã thoát abort của chương trình = 70; `--backend=llvm|interpreter`: **mặc định `llvm` khi build có feature `llvm`, ngược lại `interpreter`**, luôn ghi rõ trong đầu ra (JSON `backend`, tiêu đề). **Q64** Giang TỰ chuyển paging file sang D: và restart; không dừng chờ; ghi ở `docs/ENVIRONMENT.md`. **Q65** nhận quy trình `docs/FIELD_BUGS.md` như đề xuất (an toàn nhất: mọi bug thật đều có hồ sơ + test hồi quy).
- Đột biến 361/591/554 KHÔNG chặn M10; nếu lập luận chưa đủ thì giữ ở KNOWN_LIMITATIONS như false negative tiềm ẩn, M8 "đạt có điều kiện" (đã ghi).

### ADR-029 — kết quả spike bước 0 (2026-10-12, đo thật)
- **Đạt:** `inkwell =0.10.0` (`default-features=false`, features `llvm20-1-no-llvm-linking` + `target-x86`) + `build.rs` phát `rustc-link-search=native=$GRIT_LLVM_DIR/lib`, `rustc-link-lib=dylib=LLVM-C`, `rustc-link-lib=dylib=delayimp`, `rustc-link-arg=/DELAYLOAD:LLVM-C.dll`. Chương trình thử tạo module, verify, in IR (`ret i32 42`), khởi tạo X86, xuất `spike.obj` (330 B) — exit 0. Không cần `llvm-config`, không cần `libxml2s.lib` (workaround KHÔNG dùng).
- **Nạp trễ đã kiểm:** chạy chế độ `noop` với PATH KHÔNG có LLVM ⇒ exit 0 (không đòi `LLVM-C.dll`); chế độ đầy đủ với PATH có `D:\Tools\llvm-20.1.8\bin` ⇒ exit 0.
- **Phát hiện (bẫy):** `no-llvm-linking` của `llvm-sys` bỏ luôn shim C ⇒ liên kết hỏng với 10 ký hiệu chưa giải `LLVM_Initialize{All,Native}*` (hàm inline của `llvm-c/Target.h`). **Cách xử lý:** `gt-codegen-llvm` tự định nghĩa 10 hàm `#[unsafe(no_mangle)] extern "C"` bằng Rust, gọi `LLVMInitializeX86*` do DLL xuất (chỉ X86 — đúng phạm vi Phase 1; target khác ⇒ chưa hỗ trợ, không đoán). Mã spike nằm ở scratchpad; bản chính thức vào `crates/gt-codegen-llvm/src/shim.rs`.
- **Hệ quả:** chỉ hỗ trợ `x86_64-pc-windows-msvc` ở M10; thêm target khác phải thêm vào shim có chủ đích.

### ADR-029 — duyệt M10 và hồ sơ `release` (2026-10-13)
- Giang duyệt M10 "đạt có điều kiện": chưa đột biến `gt-guard`/`gt-codegen-llvm`, chỉ có hồ sơ `dev`.
- **Hồ sơ `release` (-O2) chưa làm.** Lý do kỹ thuật: IR Guard kiểm IR TRƯỚC tối ưu; sau khi LLVM chạy pass tối ưu, IR đã khác bản Guard đã chấp nhận (LLVM có thể sinh `nsw`/`nuw`, `unreachable` từ suy luận về hành vi không xác định, loại bỏ/di chuyển atomics trong giới hạn mô hình bộ nhớ). Do đó bộ tối ưu LLVM nằm trong TCB của hồ sơ `release`. Cần ADR riêng, tối thiểu phải quyết: chạy Guard sau tối ưu hay không (và luật nào còn hợp lệ), tập pass được phép, bằng chứng `dev ≡ release` trên bộ đối chiếu, và việc mọi `Assert` còn nguyên (D3).

## ADR-030 — M11: Rig v0 (2026-10-13; quyết định nội bộ theo luật "chọn phương án an toàn nhất fail-closed")
1. **Mô hình gói:** `rig.toml` + `src/*.gt`. MỖI tệp `.gt` là MỘT module PHẲNG (không thư mục con ở `src/`; gặp ⇒ lỗi 11). Chương trình = hợp mọi tệp của gói gốc và mọi gói phụ thuộc, đưa nguyên vào MỘT lần `gt_driver::check` (cùng cổng phán quyết với gritc; `rig` không có đường kiểm riêng). Phải có đúng một `main` ở cấp tệp (không ⇒ mã 11).
2. **`rig.toml`:** parser TOML con tự viết, KHÔNG phụ thuộc ngoài (TCB nhỏ), fail-closed: chỉ mục `[package]` (`name`, `version` dạng MAJOR.MINOR.PATCH) và `[dependencies]` (`tên = { path = "…" }`); mọi thứ khác (khoá/mục lạ, khoá trùng, số/mảng/boolean/mục lồng, phụ thuộc kiểu registry hay `version`) bị TỪ CHỐI với số dòng. Tên gói: chữ thường/số/`_`, bắt đầu bằng chữ cái.
3. **Ràng buộc tên tệp (duyệt cho v0, Giang 2026-10-13):** tệp của gói PHỤ THUỘC phải là `<gói>.gt` hoặc `<gói>_….gt` ⇒ module của các gói khác nhau không thể trùng; gói gốc không bị ràng buộc nhưng không được trùng module nào (trùng ⇒ lỗi 11 nêu cả hai gói, không im lặng chọn một). Hệ quả: tên module của gói luôn nhận ra được gói chủ. Đây là quy ước v0 vì gritc chưa có không gian tên theo gói.
4. **Mã thoát (D17):** mã của gritc CHUYỂN NGUYÊN khi lỗi đến từ gritc (0 | 1 ĐỎ | 2 ICE | 3 lỗi của gritc | 70 abort | 100+s). Lỗi của chính rig dùng vùng RIÊNG, không giao với gritc: **10** `rig.lock` thiếu (kèm `--locked`) hoặc lệch; **11** dự án/manifest sai (rig.toml, vòng, trùng tên/module, thiếu `main`, `add` thất bại); **12** dùng sai lệnh; **13** IO/môi trường của rig. `rig test` có test hỏng ⇒ 1.
5. **`rig.lock`:** với mỗi gói (sắp theo tên): name, version, source (`root`|`path`), deps, `hash = "sha256:…"` = SHA-256 của "rig-hash-v1" + `rig.toml` + từng `src/<tệp>` (tên, độ dài, nội dung, đã chuẩn hoá LF). Kiểm = so SAU KHI dựng lại toàn văn lock: lệch ⇒ từ chối (mã 10), nêu GÓI nào đổi. Không có lock và không `--locked` ⇒ tạo mới (báo); có `--locked` mà thiếu ⇒ 10. Lock lệch LUÔN từ chối (kể cả khi `rig fmt` đổi nguồn: phải `rig lock` có chủ đích).
6. **Đồ thị:** phụ thuộc vòng ⇒ 11 (nêu chuỗi); hai thư mục khác nhau cùng tên gói ⇒ 11; tên khai ≠ tên thật ⇒ 11; cùng một thư mục đi qua nhiều đường (diamond) ⇒ nạp MỘT lần.
7. **Tái lập:** liên kết với `/Brepro` (bỏ dấu thời gian PE); không sinh PDB nên không rò đường dẫn; codegen dùng cấu trúc có thứ tự (BTreeMap). Đo thật (test `builds_are_reproducible_byte_for_byte`; KIỂM ĐỘ NHẠY: bỏ `/Brepro` thì test ĐỎ ở ca "thư mục khác sau >1 s", dù dựng lại ngay và sau clean vẫn trùng vì cùng giây): cùng SHA-256 khi dựng hai lần liền, sau `rig clean`, và khi chép dự án sang thư mục khác sau >1 s.
8. **`rig test`:** mỗi `tests/*.gt` là một chương trình có `main` (gói gốc trừ `src/main.gt` + phụ thuộc + tệp test), qua cổng gritc, dựng, chạy; qua ⇔ thoát 0; abort ⇒ "FAILED (abort: loại)". Chưa có thuộc tính `#test` (cần cú pháp mới ⇒ ghi OPEN_QUESTIONS nếu muốn).

## ADR-031 — Ranh giới `unsafe` của runtime `gt-rt` (2026-10-13)
- **Nguyên tắc dự án:** `#![forbid(unsafe_code)]` ở mọi crate trừ RANH GIỚI FFI. Ranh giới được phép: (1) `gt-llvm/src/shim.rs` (10 hàm `LLVM_Initialize*`, ADR-029 spike), (2) `gt-codegen-llvm::gep` (một `unsafe` có chú thích SAFETY: chỉ số đã `Assert`), (3) `runtime/gt-rt`. `gt-rt` là crate biên dịch ra staticlib liên kết vào CHƯƠNG TRÌNH NGƯỜI DÙNG nên bản chất là FFI: mã Grit đã sinh gọi nó qua ABI C với con trỏ thô; `#![allow(unsafe_code)]` ở cấp crate là cố ý.
- **Danh sách `unsafe` của gt-rt và điều kiện an toàn:** (a) `#[unsafe(no_mangle)]` trên mọi hàm xuất (bắt buộc cho liên kết; không tạo hành vi không xác định); (b) `extern "system"` tới `AcquireSRWLockExclusive/ReleaseSRWLockExclusive`: con trỏ khoá là ô 8 byte KHỞI TẠO 0 trong `Mutex` do codegen sinh, căn lề 8, sống suốt lời gọi (bất biến của codegen + M8 đảm bảo cặp lock/unlock bao quanh `with`); (c) `unsafe impl Send for Arg`: chỉ chuyển hộp `{f,a}` sang luồng mới; an toàn nhờ kiểm tĩnh `a: Send` (E0501); (d) `slice::from_raw_parts` trong `gritrt_fs_read` và `gritrt_write_str`: `(ptr,len)` đến từ MỘT lát `&str` hợp lệ của Grit (borrowck bảo đảm sống và `len` đúng); (e) `std::alloc::alloc` trong `gritrt_alloc`: layout hợp lệ (kích thước do codegen tính từ `TargetData`, căn lề 16), kiểm null ⇒ abort.
- **Mọi lối vào có dữ liệu ngoài** (đối số dòng lệnh, nội dung tệp, đường dẫn) KHÔNG dùng `unsafe`: chỉ qua `std` an toàn; lỗi ⇒ `gritrt_abort`. Không có `unsafe` nào phụ thuộc nội dung tệp/đối số của người dùng.
- **Cập nhật 2026-10-13 (ADR-032 bước ii, `Vec` trên Arena):** KHÔNG thêm `unsafe` mới vào gt-rt ngoài hai thay đổi an toàn: (i) `gritrt_arena_alloc` abort `arena_exhausted` (17) thay vì `unknown` khi hết bộ nhớ/vượt giới hạn, (ii) giới hạn tuỳ chọn `GRITRT_ARENA_LIMIT` (đọc bằng `std::env`, chỉ làm cấp phát thất bại sớm hơn). `Vec` KHÔNG có hàm runtime riêng: tăng trưởng dùng `gritrt_arena_alloc` có sẵn + `llvm.memcpy` do codegen sinh; mọi `ptr`/`len`/`cap` được thao tác trong CODEGEN (không trong gt-rt). Ranh giới `unsafe` của dự án gồm thêm: các intrinsic `Vec` hạ ở `gt-codegen-llvm` (chỉ phát lệnh LLVM, `gep` đã có SAFETY, và `memcpy` có kích thước `len·size` đã kiểm tràn), mỗi cái có hàng trong `docs/TCB_INTRINSICS.md` §B3. Người dùng vẫn không viết `unsafe`.
- **Cập nhật 2026-10-14:** `gritrt_write_str` và `gritrt_ewrite_str` trả về ngay khi `n = 0` TRƯỚC khi dựng `&[u8]` (lát rỗng của `Vec` chưa cấp phát mang con trỏ null; `from_raw_parts(null, 0)` là hành vi không xác định). Hợp đồng `unsafe`: `p` trỏ tới `n` byte đọc được, `p` có thể null khi `n = 0`.
- **Hệ quả/cam kết:** thêm `unsafe` mới vào gt-rt phải cập nhật ADR này và `docs/TCB_INTRINSICS.md` cùng commit. Chưa có kiểm tra tự động cho việc đếm `unsafe` (việc tốt để làm: test đếm `unsafe` trong gt-rt so với danh sách này) — ghi KNOWN_LIMITATIONS.

## ADR-032 — Nền cho công cụ thứ tư `sortlines`: đơn hình hoá, gọi qua trait, `Vec`, `String`, `f64` (DỰ THẢO viết TRƯỚC khi có mã — CHỜ GIANG DUYỆT; 2026-10-13)
Mục tiêu: `sortlines <tệp>` đọc tệp, tách dòng theo `\n`, sắp xếp theo thứ tự BYTE, in ra. Mọi quyết định dưới đây là đề xuất fail-closed. Không cần cú pháp hay từ khoá mới ở bất kỳ mục nào.

### 0. Phản biện kỹ thuật với lệnh (nói thẳng)
- **`String` không bị `sortlines` ép buộc.** Mỗi dòng là một lát `&[u8]` trỏ vào bộ đệm tệp (như `examples/wc`); cần `Vec<&[u8]>`, một hàm so sánh byte và một thuật toán sắp xếp. `String` (sở hữu, tăng trưởng, bất biến UTF-8) chỉ cần khi chỉnh sửa chuỗi. Đề xuất: `Vec` + gọi qua trait + sắp xếp trước, `String` bước riêng (§4), `f64` cuối (§5). Hệ quả: công cụ thứ tư đến sớm hơn, rủi ro nhỏ hơn; `String` vẫn được thiết kế ở đây để khỏi làm lại.
- **Gọi qua trait không bắt buộc ở bản đầu:** `sort_lines(&![&[u8]])` cụ thể không cần trait. `Ord` + `sort<T: Ord>` làm sau khi trait tĩnh hạ được (§2), vì đó là bài kiểm thật cho đơn hình hoá.
- **Không có điểm nào quá nặng cho máy:** kiểm thử dùng exe nhỏ; tệp 32 MiB đã chạy tốt (wc/json/sha256).

### 1. Đơn hình hoá (generic): trạng thái đo thật 2026-10-13 + thiết kế (ADR-018, lazy, ngưỡng 64)
| ca | kết quả |
|---|---|
| hàm generic không ràng buộc `ƒ id<T>(x: T) → T` | HẠ ĐƯỢC (mỗi bộ đối số kiểu một hàm LLVM) |
| ADT generic (`Option<T>`, `Pair<A,B>`, `Result<T,E>`) và impl generic | HẠ ĐƯỢC (`swap(Pair{a:1u8,b:7u32}).a` ⇒ 7) |
| phương thức trait trên kiểu CỤ THỂ `x.m()`, `x: &S` | HẠ ĐƯỢC (M4 phân giải thành `Method::Impl`; ra 5) |
| gọi qua ràng buộc `ƒ g<T: Tr>(x: &T) { x.m() }` | **KHÔNG hạ được:** `Callee::TraitMethod` ⇒ `Unsupported("gọi qua trait")`, gritc thoát 3, không exe |
| đệ quy đa hình sinh `(T,u8)`, `((T,u8),u8)`, … | gritc ĐỎ `E0312` ở M4 (ngưỡng 64), không tới codegen |
| `dyn`, closure | CẮT khỏi Phase 1 |

Thiết kế:
1. Giữ bộ thu thập instance lazy của codegen (hàng đợi từ `main` và static, không sao chép thân MIR). **Khoá instance = `(NodeId, đối số kiểu đã chuẩn hoá)`**; thứ tự xử lý tất định = sắp theo khoá (hiện là ngăn xếp theo thứ tự khám phá: tất định nhưng phụ thuộc cách duyệt).
2. **Tên symbol ổn định** `đường-dẫn⟨đối số kiểu in chuẩn⟩` (vd `main::id⟨u8⟩`), bỏ số thứ tự `#n` hiện nay (đổi một hàm không liên quan làm đổi tên mọi hàm sau nó, làm hỏng golden/attestation vô ích).
3. **Phòng thủ:** codegen từ chối instance có đối số lồng > 64 và tổng instance > 100 000 (cùng MAX_INSTANCES gt-types) bằng lỗi nội bộ; E0312 ở M4 đã chặn trước.
4. **IR Guard + attestation phủ instance:** driver tính tập instance từ `TypesOutput.instances` (độc lập với codegen) và đưa cho Guard; IR phải định nghĩa ĐÚNG tập đó (thừa/thiếu ⇒ E1101); metadata `!gt.instances` (danh sách tên đã sắp) nằm trong hash attestation.

### 2. Gọi qua trait tĩnh (`Callee::TraitMethod`)
- Khi định nghĩa instance `f<T>` với `T := S`, mọi `TraitMethod{trait, member, self_ty, generics}` được thế `self_ty` rồi PHÂN GIẢI NGAY bằng `select_impl(trait, self_ty) → (impl, đối số impl)` (khớp một chiều, ≤ 1 impl khớp theo luật kết dính M4), cho ra `Inst` thường. **Không có impl khớp ⇒ ICE, không đoán** (M4 đã bảo đảm ràng buộc thoả).
- **Một nguồn sự thật:** mở `TypeDb::select_impl` công khai trong gt-types (dùng lại hàm đang kiểm ràng buộc); codegen và thông dịch không tự cài khớp kiểu (tránh bản chép lệch, như bài học prelude 3 bản).
- Không `dyn` ⇒ không vtable.
- Hoàn thành khi: ca `g<T: Tr>` chạy; thông dịch cũng hạ `TraitMethod` bằng cùng `select_impl`; thông dịch ≡ exe trên chương trình trait ngẫu nhiên.

### 3. `Vec<T>` dưới D26/D27: đề xuất Arena-backed
| tiêu chí | **A. Arena-backed (đề xuất)** | B. `GlobalAlloc` + `Drop` |
|---|---|---|
| D26 (cấp phát truy vết tới Arena truyền tường minh) | tự nhiên: `Vec::new(&Arena)`, `push(&!self, &Arena, x)` | phải truyền capability cấp phát khắp nơi |
| D27 (con trỏ vào Arena không thoát Arena) | `Vec<'a,T>` mang vùng của arena; `reset(&!Arena)` xung đột với mượn còn sống ⇒ E0405 đã có | không áp dụng |
| huỷ | không cần `Drop`; giải phóng cả khối khi `reset`/hết tiến trình | cần drop elaboration thật (MIR có `Drop` nhưng codegen hiện bỏ qua): dự án lớn + TCB (free, double free) |
| bộ nhớ | nhân đôi dung lượng cấp khối mới, khối cũ nằm tới `reset`: tổng ≤ ~2× dung lượng cuối, không rò vô hạn trong một arena | tái dùng được |
| unsafe | gom trong intrinsic (§3.1) | nhiều hơn |

- **Kiểu phần tử:** `Vec<T>` chỉ cho `T` không cần drop (arena không chạy destructor). Kiểm ở M4, mã lỗi mới do bảng quyết định.
- **3.1 Intrinsic (TCB, `docs/TCB_INTRINSICS.md`, mỗi cái có hợp đồng + nghĩa vụ biên, cột người duyệt = `CHỜ GIANG`; `unsafe` chỉ trong lib/core/gt-rt, người dùng không viết `unsafe`):** `Vec::new(&Arena)`; `push(&!self, &Arena, T)` (có thể cấp khối mới; hết bộ nhớ/tràn ⇒ abort); `len(&self)`; `as_slice(&self) → &[T]`, `as_mut_slice(&!self) → &![T]` (lát đúng `len`, không phơi bày vùng chưa khởi tạo). Truy cập phần tử qua lát nên mang Assert biên sẵn có của M5/M7. Bố cục `{ptr, len, cap}`; sao chép khi tăng trưởng bằng `llvm.memcpy` (Guard cho phép `llvm.*`).
- **Bất biến:** `len ≤ cap`; `ptr` trỏ vào arena còn sống; `[0,len)` đã khởi tạo; chỉ intrinsic đổi `len/cap/ptr`.
- Hoàn thành khi: test E0405 (≥3 fail + ≥3 pass), thông dịch ≡ exe trên chương trình Vec ngẫu nhiên, tăng trưởng 10⁶ phần tử, đột biến gt-guard cho luật mới.

### 4. `String` (bước riêng, sau `Vec`)
`String<'a> { bytes: Vec<'a,u8> }` + bất biến UTF-8. Đường tạo hợp lệ duy nhất: `from_str(&Arena, &str)`, `push_str(&!self, &Arena, &str)`, `from_utf8(&Arena, &[u8]) → Result<String, Utf8Error>` (kiểm RFC 3629, viết bằng Grit, tái dùng `utf8_len` của examples/json). Không có `from_utf8_unchecked`; người dùng không tạo được trường `bytes` (cấm literal struct ngoài lib/core như `Secret`/`Cap`). `as_str` là nhìn không sao chép. So sánh theo byte (với UTF-8, thứ tự byte = thứ tự code point). `str → [u8]` chỉ qua `as_bytes` (một chiều).

### 5. `f64` (sau cùng)
- **Tối thiểu:** kiểu `f64`, literal, `+ - * /` IEEE-754 thuần (không fast-math; Guard đã cấm cờ), `< <= > >=` (NaN ⇒ false); `==`/`!=` CẤM (D4).
- **Ép sang nguyên:** giữ cấm `as` số thực→nguyên; thay bằng intrinsic `f64::to_i64(x) → Option<i64>`: `None` nếu NaN, ±∞ hoặc ngoài miền `i64`; phần thập phân bị cắt về 0 (ghi rõ). `i64 as f64` mất chính xác khi |x| > 2⁵³ ⇒ đề xuất nghĩa vụ `CastLossy` (abort `cast_lossy`).
- **M7 với số thực — mặc định fail-closed:** miền khoảng/zone không có mô hình số thực; giá trị `f64` là bí ẩn với M7; chia số thực cho 0 không là nghĩa vụ (IEEE cho ∞/NaN); mọi chuyển đổi qua intrinsic trả `Option`. Không thêm lý thuyết số thực (SMT là Phase 2).
- Chưa có in thập phân đúng (Grisu/Ryu là việc lớn): ngoài phạm vi, cần ADR riêng.

### 6. Sắp xếp, `Ord`, dừng (M8 ↓)
- **Bản 1 (không trait):** sắp xếp trộn BOTTOM-UP lặp (độ rộng 1,2,4,…): vòng ngoài `width` nhân đôi, `n - width` giảm; vòng trộn dùng NHIÊN LIỆU (mẫu đã có, `core::fuel_left`, N0905) vì bước tiến phụ thuộc kết quả so sánh. Trộn đệ quy không dùng được vì `n/2` ngoài miền khoảng/zone của M8. Bộ đệm phụ nằm trong Arena. So sánh `&[u8]` theo byte viết bằng Grit (không intrinsic).
- **Bản 2 (trait):** `⊏ Ord { ƒ cmp(&self, o: &Self) → i32 }`, `⊐ Ord for …`, `sort<T: Ord>`; chạy được sau §2. `Ordering` đã bị `atomic Ordering` của prelude chiếm tên ⇒ dùng `i32` (−1/0/1) hoặc enum tên khác (chốt khi duyệt).

### 7. Thứ tự làm và kế hoạch kiểm (mỗi bước: commit + HANDOFF; cổng đầy đủ MỘT lần khi xong)
1. **§1+§2** đơn hình hoá cứng + `select_impl` + `TraitMethod`: bộ sinh chương trình generic/trait ngẫu nhiên (generic bậc ≤ 3, trait 1–3 phương thức, 2–4 impl), thông dịch ≡ exe ≡ bộ đánh giá Rust, ≥ 100 chương trình; kiểm ĐỘ NHẠY: thay `select_impl` bằng "chọn impl đầu" ⇒ lô phải ĐỎ.
2. **§3 `Vec`**: so với Rust `Vec` (đẩy/đọc/lát) ngẫu nhiên; tăng trưởng 10⁶; đột biến Guard.
3. **`sortlines` bản 1** so với Python `sorted` trên byte: rỗng, thiếu `\n` cuối, CRLF (giữ `\r`), dòng trùng, dòng rỗng, byte không UTF-8, 1 MiB, 32 MiB (≥ 10⁶ dòng), 200 tệp ngẫu nhiên; thời gian báo thật.
4. `Ord` + `sort<T: Ord>`.
5. `String` so với Python `bytes.decode` (từ chối UTF-8 sai đúng như nhau).
6. `f64`: vector IEEE (biên, NaN, ±0, subnormal) so với Rust `f64`.

### 8. Câu hỏi chờ Giang trả lời khi duyệt
Q66 thứ tự "`Vec` + sắp xếp + trait trước, `String` sau, `f64` cuối" thay vì ép `String` vào `sortlines`? Q67 `Vec` Arena-backed (không Drop) thay vì GlobalAlloc+Drop? Q68 cấm `Vec<T>` với `T` cần drop ở M4 (mã lỗi mới)? Q69 tên symbol `khoá⟨đối số⟩` và `!gt.instances` trong attestation? Q70 giữ cấm `as` số thực→nguyên, dùng `to_i64 → Option`? Q71 `Ord::cmp → i32` hay enum mới?

### ADR-032 — PHỤ LỤC A (Giang duyệt 2026-10-13: Q66, Q70, Q67/Q68 có điều kiện, Q69, Q71) — viết TRƯỚC khi code
**Đối chiếu với bản tóm tắt: ba chỗ mâu thuẫn/sai trong chính ADR-032 gốc, sửa tại đây.**
1. **§3 gốc viết `push(&!self, &Arena, T)` (Arena dùng chung `&`) ⇒ ngầm đòi mutability bên trong. SAI so với điều kiện 3a; bỏ.** Quyết định thay thế (không mutability bên trong): `Vec<'a,T>` GIỮ `&'a !Arena` (mượn duy nhất) làm trường; `push(&!self, x)` tái mượn `self.arena` duy nhất. Hệ quả: (i) MỘT Arena chỉ phục vụ MỘT `Vec` tại một thời điểm (cho tới khi `Vec` chết); (ii) `reset` không thể gọi khi `Vec` còn sống (E0502/E0405 sẵn có) — D27 được bảo đảm bởi mượn, không bởi quy ước; (iii) không phải chạy điều kiện cứng 238/361/591/554 cho `Vec` (không thêm ô nào; `Arena::alloc(&self)` hiện có KHÔNG được `Vec` dùng). `sortlines` bị ảnh hưởng nhẹ: cần HAI `Vec` (danh sách dòng + bộ đệm trộn) ⇒ HAI Arena, lấy bằng hai lần `Cap<Alloc>::arena()`; hoán đổi vai trò hai Vec sau mỗi lượt trộn bằng chỉ số (không di chuyển Vec). Nếu trường tham chiếu `&!` trong ADT không biểu diễn được ở M4/M6, DỪNG ở bước (ii) và báo — KHÔNG lùi về `&Arena`.
2. **§1 gốc nói "cùng MAX_INSTANCES của gt-types": hằng đó CÓ tồn tại nhưng là hằng riêng (100 000) bị gộp vào cùng mã E0312 với ngưỡng độ sâu 64 và thông báo "đệ quy đa hình" — sai nghĩa** (đã sửa khi cài bước (i): bỏ hằng cũ). Thay bằng `MAX_PROGRAM_INSTANCES` (gt-types, tất định, đếm instance duy nhất sau đơn hình hoá; **đã chốt 10 000**; chương trình sát dưới cận 9 841 instance vẫn qua kiểm trong ~0,4 s) vượt ⇒ ĐỎ mã mới **E0317** (docs/errors/E0317.md, 3 fail + 3 pass, ca không đệ quy lồng tham số kiểu để nổ số instance). Codegen không tự giữ cận thứ hai: bảng instance của M4 là nguồn duy nhất và IR Guard chặn hàm ngoài bảng.
3. **Q71 — ĐÃ CHỐT (Giang, 2026-10-13): đúng tên `Ordering { Less, Equal, Greater }` cho kết quả so sánh; enum bộ nhớ nguyên tử đổi thành `AtomicOrdering`** (commit riêng "rename: AtomicOrdering": prelude một nguồn, lang item `atomic_ordering`, fixture, test, golden, tài liệu). `Cmp` KHÔNG tồn tại. `⊏ Ord { ƒ cmp(&self, o: &Self) → Ordering }`; lý do enum thay vì `i32`: `i32` cho phép giá trị không hợp lệ và buộc thêm nghĩa vụ.

**Điều kiện 3 (Vec):**
- **3b — cấm `Vec<T>` với `T` cần drop là lỗi biên dịch:** mã **E0318** (E03xx, chưa dùng), kiểm ở M4 khi đơn hình hoá/ràng buộc `T: NoDrop` (trait đánh dấu tự động trong gt-types: `T` cần drop ⇔ có `impl Drop` hoặc chứa thành viên cần drop); docs/errors/E0318.md, ≥3 fail (T = kiểu có `Drop`, tuple/mảng chứa nó, ADT chứa nó) + ≥3 pass. Không kiểm lúc chạy.
- **3c — an toàn kích thước/biên:** `get`/`index` đi qua lát ⇒ Assert biên sẵn có (M5/M7: chứng minh được hoặc kiểm lúc chạy rồi abort). `push`: tính `new_cap * size_of::<T>()` và `len + 1` có kiểm tràn (nghĩa vụ overflow giải bằng M7 nếu được, ngược lại kiểm lúc chạy ⇒ abort `overflow`); **Arena hết ⇒ abort loại riêng mới `arena_exhausted` (kind 17)**, ghi vào ABORT_KINDS, `abort_kind`, TCB. `push` cần `&!self` nên mọi tham chiếu phần tử đang sống bị vô hiệu: M6 chặn tĩnh (E0502/E0405); thêm mẫu ≥3 fail (đọc `&v[0]` còn sống qua `push`; `as_slice` còn sống qua `push`; hai `push` xen kẽ qua hai tham chiếu) + ≥3 pass (dùng xong tham chiếu trước `push`).
- **3d — M7 và độ dài `Vec`:** KHÔNG có mô hình `len` của `Vec` trong miền khoảng/zone. `v.len()` là giá trị bí ẩn (mỗi lần gọi là một biến tự do); quan hệ `i < v.len()` KHÔNG được theo dõi. Đường chứng minh: `s ≔ v.as_slice();` rồi lý luận lát hiện có (`i < s.len()`, vòng `⟳ i < s.len()` là mẫu M7 đã chứng minh được ở wc/sha256). **SẼ KHÔNG chứng minh được:** `v.len()` sau `push` (không có hậu điều kiện `len = len_cũ + 1`), quan hệ độ dài giữa hai `Vec` (bộ đệm trộn cùng độ dài với danh sách dòng ⇒ chỉ số vào bộ đệm giữ kiểm biên lúc chạy), `len ≤ cap`, `cap` tăng; mọi chỉ số vào `Vec` không đi qua lát vừa lấy giữ kiểm lúc chạy. Hệ quả cho `sortlines`: một số check index giữ lại; báo số thật.
- **3e — unsafe/TCB:** `unsafe` CHỈ trong intrinsic của lib/core + gt-rt; mỗi intrinsic (`Vec::new`, `push`, `len`, `as_slice`, `as_mut_slice`, tăng trưởng) có hàng hợp đồng trong `docs/TCB_INTRINSICS.md` (hiệu ứng, điều kiện abort, bất biến `len ≤ cap`, `[0,len)` đã khởi tạo, con trỏ thuộc Arena còn sống), cột người duyệt `CHỜ GIANG`; ADR-031 được cập nhật ranh giới khi cài (bước ii).

**Q69 — tên symbol TOÀN ASCII:** `<đường-dẫn đã làm sạch>.<đối số kiểu đã làm sạch>.<h16>` với ký tự ngoài `[A-Za-z0-9_.]` thay bằng `_`, `h16` = 16 chữ số hex của FNV-1a 64-bit (tự cài, KHÔNG dùng `DefaultHasher` vì không bảo đảm ổn định giữa bản Rust) trên khoá instance chuẩn (đường dẫn đầy đủ + đối số kiểu in chuẩn, Unicode giữ nguyên trong khoá). 64 bit (không phải 32) vì với ≤ 10 000 instance xác suất trùng ≈ 3×10⁻¹²; codegen vẫn giữ bảng `symbol → khoá` và va chạm ⇒ ICE. Bảng ánh xạ ngược `symbol → dạng đọc được (Unicode)` nằm trong metadata `!gt.instances` (chuỗi đã escape, nằm trong băm attestation). Test: instance của kiểu có tên Unicode ra symbol ASCII hợp lệ và qua Guard; hai instance khác nhau không trùng symbol; build hai lần ⇒ cùng băm exe (có `/Brepro`).

**Bổ sung đơn hình hoá (5a/5b):** cận `MAX_PROGRAM_INSTANCES` như mục 2 trên (ngoài ngưỡng đệ quy 64). `select_impl` không tìm được impl khi kiểm ràng buộc đã đảm bảo tồn tại ⇒ **ICE E9901** (không phải lỗi người dùng); chốt phòng thủ + test bằng cách chèn lỗi (hook kiểm thử làm `select_impl` trả rỗng) ⇒ phải ra E9901.

**Đối chiếu thứ tự lệnh:** mục 0d ("cổng đầy đủ MỘT lần" làm trước) và mục 6 ("MỘT lần sau (v)") đọc là HAI lần chạy cổng: một lần ngay bây giờ (phủ bước 1–3 của lệnh trước + sha256), một lần sau (v). Nếu Giang muốn đúng một lần thì nói; tôi làm theo hai lần vì sau (v) mã đổi rất nhiều.

### ADR-032 — PHỤ LỤC B (bước (ii): `Vec` trên Arena — cài đặt, 2026-10-13)
- **Kiểm tra đầu tiên (điều kiện 4a của Giang) — ĐẠT:** trường `&!'a Arena` trong ADT biểu diễn được và M6 xử lý đúng với `Vec<'a, T>` của prelude: hai Vec cùng Arena ⇒ E0402; `reset`/`alloc` Arena khi Vec còn dùng về sau ⇒ E0402/E0403; lát/phần tử còn sống qua `push` ⇒ E0403; sau khi Vec hết sống Arena dùng lại được; hai Vec cần hai Arena. 4 mẫu fail + 3 pass (`tests/fail/E0402_vec_*`, `E0403_vec_*`, `tests/pass/vec_*`). KHÔNG dùng `&Arena`, KHÔNG mutability bên trong ⇒ điều kiện cứng 238/361/591/554 không áp dụng cho `Vec` (không thêm ô nào).
- **Hệ quả cho `sortlines`:** cần HAI Arena (danh sách dòng và bộ đệm trộn) lấy bằng hai lần `Arena::new()`/`Cap<Alloc>::arena()`; hoán đổi vai trò hai Vec bằng chỉ số. Phần tử là `&[u8]` trỏ vào bộ đệm tệp (không nằm trong Arena) nên không cần Arena riêng cho phần tử.
- **API cài đặt:** `Vec::new`, `push`, `len`, `as_slice`, `as_mut_slice` (không có `get`/`index` riêng: truy cập qua lát, tận dụng `Assert` biên và lý luận lát của M7). Chi tiết hợp đồng ở `docs/TCB_INTRINSICS.md` §B3; ranh giới `unsafe` ở ADR-031.
- **E0318 (cấm `Vec<T>` khi `T` cần drop):** lỗi biên dịch ở M4, kiểm tại MỌI lời gọi thành viên của Vec sau khi suy kiểu xong (`needs_drop`: `Arena`, ADT có `Drop`, tuple/mảng/ADT chứa thành phần cần drop; tham số kiểu `T` coi là CẦN drop trừ khi có ràng buộc `Copy` trong phạm vi — fail-closed). Một chẩn đoán mỗi hàm. 4 fail + 4 pass. Lý do kiểm ở lời gọi chứ không ở mọi chỗ nhắc kiểu: kiểu `Vec<'a, X>` chưa bao giờ được tạo/dùng thì không gây hại, và vị trí lời gọi cho chẩn đoán chính xác.
- **`arena_exhausted` (kind 17):** abort riêng của runtime khi hết bộ nhớ (hoặc vượt `GRITRT_ARENA_LIMIT`, dùng để kiểm thử); áp dụng cho cả `Vec::push` lẫn `Arena::alloc`. Báo cáo "check còn lại" liệt kê mỗi lời gọi như vậy (loại `arena_exhausted`, trạng thái `intrinsic_runtime`) ở cả `all` lẫn `proven`: KHÔNG chứng minh được (phụ thuộc bộ nhớ thật), KHÔNG chèn `Assert`. Thông dịch KHÔNG mô phỏng hết Arena/tràn kích thước (không có bố cục): các abort này chỉ kiểm trên exe; còn lại hai backend khớp.
- **M7 suy luận độ dài (điều kiện 4e):** KHÔNG có mô hình `len` của `Vec` trong miền khoảng/zone. `v.len()` là giá trị bí ẩn (mỗi lần gọi là một biến tự do); quan hệ `i < v.len()` không được theo dõi. Đường chứng minh duy nhất: đưa lát vào lý luận lát hiện có. **Đã đo:** truyền `v.as_slice()` cho hàm nhận `&[T]` rồi lặp `⟳ j < s.len() ↓ s.len() - j` với `s[j]` ⇒ index và overflow ĐƯỢC chứng minh (`sl2.gt`: kept chỉ còn `arena_exhausted`); nhưng giữ lát trong BIẾN CỤC BỘ `s ≔ v.as_slice()` rồi lặp ngay trong cùng hàm ⇒ `s[j]` KHÔNG được chứng minh (kept_not_proven) — nguyên nhân chưa điều tra (nghi: M7 không nối `s.len()` của lát cục bộ lấy từ lời gọi với `Len(*s)` của chỉ số); ba `s[0] s[1] s[2]` hằng cũng không chứng minh được vì độ dài lát không biết. **Mẫu khuyến nghị cho `sortlines`: hàm phụ nhận `&[T]`/`&![T]`.** **SẼ KHÔNG chứng minh được:** `v.len()` sau `push` (không có hậu điều kiện `len' = len + 1`); `v.len() ≥ k` sau k lần `push`; quan hệ độ dài giữa hai Vec (bộ đệm trộn cùng độ dài với danh sách dòng ⇒ check index vào bộ đệm giữ lại lúc chạy); `len ≤ cap`; mọi chỉ số vào Vec không đi qua lát vừa lấy; tràn `2·cap`/`cap·size` trong `push`.
- **Chưa kiểm:** đường tràn `2·cap` và `ncap·size` (không dựng được chương trình đủ lớn vì mảng tối đa 2³² phần tử và Arena hữu hạn) — mã có chốt nhưng chưa có test chạm tới; thời gian `push` (gấp đôi, khối cũ không thu hồi) chưa đo ngoài 10⁶ phần tử.

## ADR-033 — E0703 khi gọi trait trong thân impl generic: điều tra nguyên nhân gốc, KHÔNG sửa trong lượt này (2026-10-14)
- **Nguyên nhân gốc (đọc `gt-term/src/lib.rs`, dựng đồ thị gọi):** mỗi `Callee::TraitMethod` thêm cạnh tới MỌI thành viên của MỌI impl của trait đó (không có thông tin kiểu ở M8). Trong `⊐ <T: A> A for W<T> { ƒ a(&self) { self.i.a() } }` cạnh `W<T>::a → {S::a, W<T>::a, …}` chứa chính nó ⇒ coi là đệ quy tự thân cần `↓`. Đây là xấp xỉ quá mức, KHÔNG phải lỗi logic: thân hàm không đệ quy theo ngữ nghĩa (`T` là kiểu CON của `W<T>`), nhưng M8 không biết.
- **Vì sao KHÔNG thể đơn giản bỏ cạnh "impl gọi impl của tham số kiểu của nó":** phản ví dụ thật — `⊐ A for X { ƒ a(&self) { W { i: X { }, k: 0 }.a() } }` cộng `⊐ <T: A> A for W<T> { … self.i.a() }`: `W<X>::a → X::a → W<X>::a` là vòng VÔ HẠN thật (lập luận từ ngữ nghĩa, chưa chạy thử vì M8 từ chối chương trình). Nếu bỏ cạnh `W::a → X::a` vì "T là kiểu con của W<T>" thì vòng không còn trong đồ thị và M8 chấp nhận chương trình không dừng ⇒ mất tính sound. Sửa đúng cần một ĐỘ ĐO trên KIỂU (kích thước kiểu `Self` giảm nghiêm ngặt dọc MỌI cạnh của vòng, như `↓` cho giá trị) chứ không phải bỏ cạnh theo từng cạnh.
- **Hướng thiết kế (chưa làm, cần duyệt):** (1) ở M4 ghi, cho mỗi `TraitMethod`, `self_ty` đã thế; (2) ở M8 mở rộng đồ thị theo instance (`gt-types` đã có bảng instance và `select_impl`): nút = instance, cạnh `TraitMethod` chỉ tới impl DUY NHẤT chọn được cho kiểu cụ thể; vòng trên đồ thị instance hữu hạn (E0312/E0317 cận) được kiểm bằng độ đo kích thước kiểu hoặc `↓`; (3) với hàm generic chưa instance hoá giữ hành vi hiện tại. Rủi ro: M8 hiện chạy trên MIR generic, đổi sang instance là thay đổi kiến trúc và phải chạy lại oracle M8.
- **Hệ quả/né tạm — ĐÍNH CHÍNH (2026-10-14, đã thử):** lời khuyên ban đầu ở đây (chuyển phần gọi sang hàm generic tự do `ƒ fwd<T: A>(x: &T) { x.a() }`) là SAI: đã chạy `gritc check` — vẫn E0703 vì `fwd → {mọi impl của A} → W<T>::a → fwd` là vòng trong đồ thị. KHÔNG có cách né trong ngôn ngữ ngoài khai báo hiệu ứng `div` (chấp nhận mất bảo đảm dừng cho hàm đó) hoặc viết impl riêng cho từng kiểu cụ thể (không generic). Hệ quả: mẫu bọc-và-chuyển-tiếp qua trait trong impl generic KHÔNG dùng được ở Phase 1 ⇒ nâng ưu tiên của mục này trong HANDOFF. Fixture `tests/fail/E0703_trait_cycle_through_generic_impl.gt` (vòng THẬT X→W<X>→X, M8 phải tiếp tục từ chối: chặn bản sửa ngây thơ bỏ cạnh) và `E0703_forwarder_through_generic_impl.gt` (bản từ chối oan, ghi nhận).

### ADR-032 — PHỤ LỤC C (bước (iii): `Ord`/`Ordering` và sắp xếp trộn, 2026-10-14)
- **Prelude:** `⊔ Ordering { Less, Equal, Greater }` và `⊏ Ord { ƒ cmp(&self, o: &Self) → Ordering ! ∅; }`. Prelude KHÔNG cài `Ord` cho kiểu nào (thân prelude không có MIR; cài sẵn cho số nguyên sẽ là intrinsic TCB không cần thiết): người dùng viết `⊐ Ord for X`. So sánh `&[u8]` là hàm Grit `msort::cmp_bytes` (không intrinsic).
- **`examples/sortlines/src/msort.gt` (Grit thuần):** `sort<T: Ord + Copy>(a: &![T], b: &![T])` — trộn bottom-up, ỔN ĐỊNH (lấy bên trái khi bằng), hai lát cùng độ dài từ hai `Vec` trên hai Arena, kết quả ở `a`. Không có `⊳` (đối số tham chiếu không sao chép được ⇒ E0902 nếu không chứng minh được): sai độ dài/chỉ số bị bắt bằng kiểm biên lúc chạy.
- **Dừng (M8) — đo thật:** vòng trộn `⟳ k < hi ↓ hi - k` (bước 1) ĐƯỢC chứng minh. Bước tiến không chặn dưới KHÔNG chứng minh được (đo: `lo ← lo + w + w` với `w ≥ 1`, `width ← width + width` ⇒ E0702; bước hằng `lo ← lo + 2` thì được) ⇒ dùng mẫu NHIÊN LIỆU (`fuel` u64 + `core::fuel_left`): vòng lượt `lo` ≤ n vòng (fuel = n + 1), vòng độ rộng ≤ 64 vòng. `cmp_bytes` thoát sớm bằng `i ← m` (vẫn giảm nghiêm ngặt, chứng minh được).
- **Số check còn lại** (chương trình mẫu 1 phần tử, `gritc check --json`): `--checks=all` 33; `--checks=proven` **20** (`merge_runs` index 6, `pass` overflow 6, `sort` index 2 + overflow 1, `main` index 1, `arena_exhausted` 2, `fuel` 2). Chủ yếu là chỉ số `src[j]`/`dst[k]` mà quan hệ độ dài hai lát không biết (đúng như ADR-032 phụ lục B đã dự báo).
- **Chưa kiểm:** ổn định/đúng với phần tử cỡ lớn hơn `K {u64,u64}`; thời gian sắp xếp cỡ 10⁶ phần tử (đo ở sortlines).

## ADR-034 — So sánh codegen ≡ thông dịch cho generic, trait và Vec: nguồn kỳ vọng ĐỘC LẬP (2026-10-14, viết TRƯỚC khi code)
**Điểm mù cấu trúc (Giang, bước (iv)):** thông dịch và codegen cùng gọi `TypeDb::select_impl`/`resolve_trait_method` (một nguồn, ADR-032 §2). Nếu hàm đó chọn SAI impl thì cả hai backend sai GIỐNG NHAU và phép so sánh hai backend vẫn khớp ⇒ so hai backend KHÔNG đủ cho generic/trait.
**Quyết định (đúng đề xuất của Giang, 2a):**
1. **Giá trị kỳ vọng tính từ cấu trúc chương trình sinh ra** (bộ sinh biết impl nào được chọn vì chính nó dựng điểm gọi với kiểu cụ thể): mô hình Rust nhỏ `Val { kiểu, trường }` + bảng impl của bộ sinh + bộ đánh giá hàm generic theo từ điển do bộ sinh giữ; KHÔNG gọi `select_impl`, `gt-types`, `gt-mir` hay bất kỳ phần nào của gritc. Giá trị kỳ vọng được so với CẢ HAI backend (3 nguồn: mô hình, thông dịch, exe).
2. **Ca nhắm vào `select_impl` (2b):** nhiều impl cho nhiều kiểu cụ thể (3 kiểu struct), impl generic bọc kiểu generic (`⊐ <T> Tr1 for W<T>` và `⊐ <T: Tr1> Tr2 for W<T>`), ràng buộc nhiều trait (`T: Tr1 + Tr2`), CÙNG TÊN phương thức `m` ở hai trait (gọi tường minh `Tr1::m(x)`/`Tr2::m(x)`), gọi qua nhiều tầng generic (hàm gọi hàm với cùng ràng buộc), hàm generic không ràng buộc (`id`, `swap` của cặp). **Kiểm độ nhạy bắt buộc:** đổi `select_impl` thành "chọn impl đầu của trait" ⇒ lô PHẢI đỏ (đã làm một lần bằng tay ở bước (i); lần này làm bằng bộ sinh và ghi số liệu). Luật bộ sinh: mỗi lỗ hổng tìm bằng cách khác thì bộ sinh phải mở rộng để tự tìm được.
3. **`Vec` (2c):** so hai backend có ý nghĩa (thông dịch cài bằng Rust, codegen bằng IR); VẪN thêm kỳ vọng độc lập từ bộ sinh: mô hình là `Vec` của Rust chạy cùng chuỗi thao tác (đẩy, ghi qua `as_mut_slice`, đọc, độ dài) trên các kiểu phần tử u8/u16/u32/u64/i32/i64/bool, struct `{u8,u64,u16}` (căn lề), tuple.
4. **Loại chương trình và ngưỡng (2d): MỖI loại ≥ 30 chương trình đã so sánh được (không tính chương trình bị bỏ); loại nào dưới ngưỡng thì CHƯA tính là đã kiểm:** `generic_unbounded` (không ràng buộc), `bound_call` (gọi qua ràng buộc `x.m()`), `impl_generic` (impl generic, kể cả bọc kiểu generic), `multi_trait` (hai trait, cùng tên phương thức, nhiều tầng), `vec_ops` (đẩy/đọc/ghi/độ dài), `vec_index_oob` (chỉ số ngoài biên qua lát ⇒ abort `index_out_of_bounds`, ba nguồn khớp), `vec_arena_exhausted` (exe-only với `GRITRT_ARENA_LIMIT`; kỳ vọng theo vùng không mơ hồ: yêu cầu cấp phát một lần > giới hạn ⇒ abort, tổng nhỏ hơn nhiều ⇒ chạy bình thường).
5. **Lô nhỏ 25 chương trình (2e):** mỗi lô ghi một dòng JSON vào `docs/CODEGEN_DIFF_RESULTS.jsonl` (suite `generic-trait-vec`, theo loại: số chương trình, bị bỏ (ĐỎ/thoát 3) kèm lý do, so sánh khớp, bất đồng). Chương trình bị cổng ĐỎ hoặc chưa hạ được (thoát 3) bị bỏ và báo TỈ LỆ bỏ theo loại; ICE (E9901) luôn tính là bất đồng. Bất đồng nào là bug: thêm vào corpus vĩnh viễn (`tests/regress/generic_trait_vec/`), test hồi quy trước, sửa ở commit riêng, ghi FIELD_BUGS.
6. **Giới hạn nêu trước:** bộ sinh KHÔNG sinh gọi trait trong thân impl của chính trait đó trên tham số kiểu (bị M8 từ chối E0703, ADR-033); mô hình kỳ vọng và bộ sinh viết cùng một người ⇒ lỗi hiểu nhầm ngữ nghĩa chung có thể lọt; giảm bằng số tính tay ở các test cố định `llvm_generics.rs` (2258, 61).

### ADR-034 — CẬP NHẬT (2026-10-14, lệnh 1): kiểu phần tử của `sortlines`
- Hai loại thêm vào bộ sinh (`GT_GTV_SET=elem`, suite `generic-trait-vec-elem`): **`vec_line_sort`** — `Vec<Line<'a>>` với `▢ Line<'a> { b: &'a [u8] }` (16 byte) cài `⊐ Copy` và `⊐ Ord` (so sánh byte bằng `msort::cmp_bytes`), push, sắp xếp bằng `msort::sort`, đọc lại qua lát; kỳ vọng = `Vec<Vec<u8>>::sort` của Rust (thứ tự từ điển theo byte); bảng chữ cái có NUL, 0x7f, 0x80, 0xff, độ dài 0..6 (nhiều dòng trùng và rỗng). **`vec_big_sort`** — struct 24 byte (`{u64,u8,u64}`, `{u8,u64,u8,u32}`) và 32 byte (`{u8,u64,u16,u64}`, `{u32,u64,u8,u8,u64}`) căn lề hỗn hợp; push, ghi qua `as_mut_slice`, sắp xếp theo một trường khoá (nhiều trùng) bằng `sort`, hash theo mọi trường ⇒ ổn định quan sát được; kỳ vọng = `sort_by_key` ổn định của Rust. Ngưỡng ≥ 30 mỗi loại như (iv).
- Kích thước: bố cục LLVM tự nhiên (căn lề tới phần tử lớn nhất): 24 và 32 byte như tên; không có kiểm tra tự động `size_of` (Grit chưa có `size_of`).

### ADR-034 — PHỤ LỤC (bước (v), `sortlines`, 2026-10-14): cỡ Arena và `Vec::reserve`
- **Vì sao thêm `Vec::reserve(n)` (intrinsic TCB, `docs/TCB_INTRINSICS.md` §B3):** Arena của gt-rt không có "cỡ" cố định (cấp chunk khi cần). Để có một CÔNG THỨC cỡ kiểm chứng được thay vì gấp đôi mơ hồ, `sortlines` biết trước số dòng (đếm `\n`) và `reserve(số_dòng)` đúng một lần cho mỗi Vec ⇒ không tăng trưởng gấp đôi, không lãng phí khối cũ. `reserve` dùng chung đường cấp phát/`memcpy` và kiểm tràn của `push`.
- **Công thức:** số dòng `nl ≤ độ_dài_tệp + 1` (chính xác = số `\n` + 1 nếu byte cuối khác `\n` và tệp không rỗng); hai Vec 16 byte/phần tử trên HAI Arena; mỗi Arena cần ĐÚNG một khối `max(1 MiB, nl·16 + 8)` byte (chunk mặc định 1 MiB khi nhỏ hơn; `+ 8` = căn lề). Tổng bộ nhớ Arena = hai khối (+ tệp đọc vào bộ nhớ). **Kiểm chặt (test `arena_formula_is_exact_and_exhaustion_is_controlled`, `reserve_arena_demand_is_exactly_one_block`):** `GRITRT_ARENA_LIMIT` đúng bằng khối ⇒ chạy đúng; ít hơn 1 byte ⇒ abort có loại `arena_exhausted` (mã 70, không hỏng). `arena_exhausted` KHÔNG xảy ra trên đầu vào hợp lệ (không đặt giới hạn: chỉ khi hệ điều hành từ chối cấp).
- **Kiểm tràn kích thước:** `bytes = nl·16` tính bằng phép `*` của Grit (abort `overflow` khi tràn, không quấn vòng) và từ chối bằng thông báo + mã 2 nếu > 64 GiB trước khi cấp phát; `reserve` tự kiểm `n·size_of T` thêm một lần (abort `overflow`). Đường tràn thật chưa chạm được trong test (số dòng ≥ 2⁶⁰ không dựng được).
- **Trường hợp xấu nhất:** tệp toàn dòng rỗng: `nl = độ_dài_tệp` ⇒ ≈ 2·16·độ_dài_tệp byte. Đo thật 4 MiB toàn dòng rỗng: đỉnh working set 136 MiB (≈ 2·4M·16 = 134 MiB). 32 MiB toàn dòng rỗng ≈ 1,07 GiB + 32 MiB: KHÔNG chạy (nguy cơ hết bộ nhớ ảo), ghi KNOWN_LIMITATIONS.

## ADR-035 — Phần còn lại của ADR-032: `String` và `f64` (ĐÃ DUYỆT CÓ ĐIỀU KIỆN 2026-10-14 — điều kiện ở mục 6, thay thế mục 2 khi mâu thuẫn; mã làm sau khi mục 6 được ghi)
Cập nhật ADR-032 §4–5 theo điều đã học ở bước (ii)–(v). Không cần cú pháp hay từ khoá mới.
### A. `String` — một vấn đề thiết kế phải quyết trước
- **Vấn đề (mới, từ `Vec` giữ `&!Arena` độc quyền):** `String<'a> = Vec<'a, u8>` + bất biến UTF-8 kế thừa ràng buộc "một Arena ⇔ một Vec sống". Chương trình có N chuỗi cùng sống cần N Arena (mỗi `Arena::new()` là một tay cầm; `sortlines` chỉ cần hai nên không lộ ra). Với dữ liệu thật (bảng băm, danh sách tên) điều này không dùng được.
- **Phương án đề xuất (fail-closed, không mutability bên trong):** KHÔNG có kiểu `String` sở hữu từng chuỗi. Thay bằng **`Text<'a>`** = MỘT bộ đệm `Vec<'a, u8>` duy nhất (bất biến UTF-8 theo từng đoạn đã thêm) + các khung nhìn `&str` trỏ vào bộ đệm. API: `Text::new(&!Arena)`, `push_str(&!self, &str)`, `push_char(&!self, char)` (mã hoá UTF-8), `len`, `as_str(&self) → &str` (cả bộ đệm), `slice(&self, from, to) → &str` với kiểm biên ở ranh giới ký tự (abort `slice_range`, kiểm lúc chạy: byte đầu không phải byte nối `10xxxxxx`), `from_utf8(&!Arena, &[u8]) → Result<Text, Utf8Error>` (kiểm RFC 3629 bằng Grit, tái dùng `utf8_len` của examples/json). Chuỗi nhiều = nhiều `&str` (khung nhìn) trong cùng một Text; chỉnh sửa = dựng Text mới. So sánh/băm theo byte. Mọi chuỗi cùng sống = MỘT Arena. Không `from_utf8_unchecked`; không literal Text ngoài lib/core (E0313); `T` không cần drop sẵn (kế thừa E0318).
- **Phương án thay thế (chờ quyết):** `String` sở hữu từng chuỗi cần cơ chế Arena chia sẻ (`&Arena` + mutability bên trong ⇒ điều kiện cứng 238/361/591/554) hoặc `GlobalAlloc` + `Drop` thật (drop elaboration chưa có ở codegen). Đều lớn hơn nhiều; KHÔNG đề xuất ở Phase 1.
- **Kế hoạch kiểm:** so với Python `bytes.decode('utf-8')` trên vector hợp lệ/không hợp lệ (overlong, surrogate, > U+10FFFF, cắt giữa ký tự), ghép chuỗi ngẫu nhiên, `push_char` mọi khoảng điểm mã (1–4 byte) so với Rust `char::encode_utf8`; bộ sinh ba nguồn như ADR-034 (≥ 30 chương trình mỗi loại); đột biến Guard nếu thêm luật.
### B. `f64`
- **Hiện trạng đo:** `Ty::Float` đã có trong M4 nhưng codegen từ chối (`lower_ty`: "số thực"), thông dịch chưa có giá trị thực. Cần: LLVM `double`, literal, `+ - * /` (`fadd fsub fmul fdiv` KHÔNG fast-math; Guard đã cấm cờ), so sánh `< <= > >=` (NaN ⇒ false; `fcmp` có thứ tự), `==`/`!=` CẤM (D4, giữ), thông dịch bằng `f64` của Rust (`V::Float`).
- **Chuyển sang nguyên (Q70 đã duyệt):** giữ cấm `as` số thực→nguyên; `f64::to_i64(x) → Option<i64>` (intrinsic): `None` nếu NaN, ±∞ hoặc ngoài miền `i64`; phần thập phân cắt về 0. `i64/u64 as f64` mất chính xác khi |x| > 2⁵³: nghĩa vụ `CastLossy` mở rộng (abort `cast_lossy`) — cần quyết có làm không hay chỉ cho `i32/u32` (mọi giá trị biểu diễn đúng).
- **M7:** giá trị `f64` là BÍ ẨN (không có miền số thực); chia số thực không là nghĩa vụ (IEEE cho ±∞/NaN). Mọi so sánh/ép đi qua trả `bool`/`Option`. Không thêm lý thuyết số thực (SMT là Phase 2).
- **In ra:** KHÔNG có `write_f64` ở bước đầu (in thập phân đúng/ngắn nhất — Ryu/Grisu — là việc lớn, cần ADR riêng); có thể in qua `to_i64` hoặc in bit (`to_bits → u64`) để kiểm.
- **Kế hoạch kiểm:** vector IEEE (±0, subnormal, NaN, ±∞, biên làm tròn, cộng/nhân/chia) so với `f64` của Rust ở ba nguồn (mô hình bộ sinh, thông dịch, exe); so sánh bit-exact qua `to_bits`; NaN kiểm bằng `x < x`/`x >= x` đều false.
### C. Câu hỏi chờ Giang
- Q72: duyệt `Text<'a>` (một bộ đệm + khung nhìn `&str`, một Arena) thay cho `String` sở hữu từng chuỗi? Hay muốn mở hướng Arena chia sẻ/`Drop` (lớn, chạm điều kiện cứng)?
- Q73: `CastLossy` cho `i64/u64 as f64`, hay chỉ cho phép `i32/u32 as f64` và `to_i64`? 
- Q74: `f64` có `write_f64` ở Phase 1 không (ADR riêng), hay chỉ in qua `to_bits`?
- Q75: đệm stdout trong gt-rt (khoảng trống 35× khi ghi ra tệp, DOGFOOD T8) — có làm không (thay đổi TCB nhỏ: `BufWriter` + flush ở thoát/abort)?

### ADR-033 — PHỤ LỤC (2026-10-14, Giang duyệt hướng; cài đặt TRƯỚC String): đồ thị gọi theo INSTANCE cho M8
- **Thiết kế:** nút = instance `(NodeId hàm, đối số kiểu cụ thể)`, dựng bằng BFS từ mọi hàm không generic và từ bảng `TypesOutput.instances` (độc lập với `CallRec` của mono: tự duyệt MIR). Cạnh: `Callee::Fn{node, generics}` ⇒ `(node, generics đã thế)`; `Callee::TraitMethod` ⇒ thế `self_ty` và `generics` theo instance đang xét rồi `TypeDb::resolve_trait_method` ⇒ đúng MỘT instance đích (đánh dấu cạnh "gián tiếp": biến thể giảm không kiểm được qua phương thức trait, như trước); `Callee::Value` ⇒ cạnh gián tiếp tới mọi instance đã phát hiện của hàm bị thoát (`Const::FnItem`). Đồ thị hữu hạn nhờ E0312 (độ sâu kiểu) và E0317 (tổng instance ≤ 10 000); chốt phòng thủ thêm: vượt 20 000 nút ⇒ lùi về đồ thị theo nút bảo thủ cũ (fail-closed).
- **Quy tắc:** đồ thị instance KHÔNG có chu trình ⇒ không đệ quy, không đòi `↓`. Có chu trình ⇒ MỌI hàm (nút) có một instance trong SCC đó cần `↓` (hoặc `div`) như hiện nay; cạnh gián tiếp nằm trong SCC ⇒ E0703 "không kiểm được biến thể". Số hiệu SCC theo nút (`info.scc`) = hợp các nút cùng nằm trong một SCC đệ quy của instance (để `judge_recursive_call` của M7 giữ nguyên).
- **Không cần độ đo kích thước kiểu:** đồ thị hữu hạn nên "không chu trình ⇒ dừng theo lời gọi" là đủ; ví dụ `X::a → W<X>::a → X::a` là chu trình THẬT trong đồ thị instance nên vẫn bị từ chối (fixture giữ nguyên). `W<S>::a → S::a` (S không gọi lại) là chuỗi hữu hạn ⇒ hợp lệ.
- **Điểm mù chung (nêu rõ):** kiểm dừng nay PHỤ THUỘC `select_impl`/`resolve_trait_method` (cùng hàm thông dịch và codegen dùng). Nếu `select_impl` chọn SAI impl thì analyzer dựng sai đồ thị (có thể bỏ sót chu trình ⇒ FAIL-OPEN: chấp nhận chương trình không dừng) và cả ba cùng sai giống nhau. Giảm thiểu: (1) kiểm thử độc lập khỏi `select_impl` bằng mô hình impl của bộ sinh `llvm_diff_gtv` (đồ thị kỳ vọng tính từ bảng impl riêng của bộ sinh); (2) thử đổi `select_impl` thành "chọn impl đầu" và bỏ mọi cạnh trait ⇒ bộ sinh PHẢI báo bất đồng; (3) không tìm được impl cho instance cụ thể ⇒ lùi về đồ thị bảo thủ (không bao giờ bỏ cạnh vì thiếu thông tin).

### ADR-035 — PHỤ LỤC (bước (i), `Text<'a>`, 2026-10-14; Giang duyệt Q72)
- **Duyệt:** `Text<'a>` cho Phase 1: bộ đệm UTF-8 trên MỘT Arena, DỰNG rồi ĐÓNG BĂNG; khung nhìn `&str` chỉ lấy sau đóng băng; dựng thêm làm vô hiệu khung nhìn (M6 chặn tĩnh). Arena chia sẻ và `Drop` thật: Phase 2 (KNOWN_LIMITATIONS: "không sửa chuỗi khi đang giữ khung nhìn").
- **Cài đặt "đóng băng" bằng mượn, không bằng kiểu thứ hai:** khung nhìn lấy qua `&self` (mượn chung), dựng thêm qua `&!self` (mượn duy nhất); NLL của M6 cho "đóng băng" = khoảng sống của khung nhìn. Lý do chọn (fail-closed, ít TCB hơn): một kiểu, không có trạng thái `Frozen` để quên; 4 mẫu fail M6 (E0403 ×3, E0402 ×1) + 3 pass.
- **Đường tạo hợp lệ DUY NHẤT cho bất biến UTF-8:** xem `docs/TCB_INTRINSICS.md` §B4 — `new` (rỗng), `push_str`, `push_char`, `push_utf8`/`from_utf8` (kiểm bằng `std::str::from_utf8` ở runtime; không hợp lệ ⇒ `false`/`None`). Không có `from_utf8_unchecked`; literal và `Copy` bị E0313. Hệ quả: `&str` do người dùng giữ chỉ đến từ literal, `Text::as_str`, `str::slice` ⇒ luôn hợp lệ.
- **Cắt `str` tại biên ký tự là nghĩa vụ kiểm lúc chạy** (`str::slice`, abort `slice_range`); xuất hiện trong báo cáo "check còn lại" (loại `str_slice`, trạng thái `intrinsic_runtime`) cùng các lời gọi có thể hết Arena (`arena_exhausted`).
- **SẼ KHÔNG chứng minh được (M7 coi là bí ẩn):** độ dài `Text`/`&str` (`len` là biến tự do mỗi lần gọi; không có hậu điều kiện `len' = len + n`); chỉ số `from`/`to` của `slice` có ở biên ký tự hay không (luôn kiểm lúc chạy, kể cả với hằng); tổng độ dài sau nhiều `push` (tràn `len + n` chỉ kiểm lúc chạy); quan hệ giữa `as_bytes().len()` và `len()`; không có `str::as_bytes` (khoảng trống, ghi DOGFOOD khi gặp).
- **Giới hạn của thông dịch:** `&str` của thông dịch là giá trị `V::Str` (không có vị trí riêng): `*s` giữ chỗ chứa `s`; không mô phỏng hết Arena. Ba nguồn so sánh (mô hình bộ sinh, thông dịch, exe) khớp ở 100 chương trình (xem PROGRESS).

### ADR-035 — PHỤ LỤC (bước (iii), `f64`, 2026-10-14; Giang duyệt Q73–Q75)
- **Duyệt/thi hành:** Q73: `as f64` từ ≤ 32 bit chính xác (không nghĩa vụ); `i64/u64/isize/usize as f64` dùng `CastLossy` (cùng cơ chế D1: M7 chứng minh |x| ≤ 2^53 — đã bổ sung mô hình `CastFits` int→f64 — hoặc kiểm lúc chạy, abort `cast_lossy`), không cấm hẳn. Q74: hoãn `write_f64` (tool in bằng số nguyên làm tròn). Q75: không đệm stdout. Giữ D4 (cấm `==`), cấm `as` số thực → nguyên, chỉ `to_i64 → Option`, M7 coi f64 là bí ẩn.
- **Mã lỗi mới E0319** (docs/errors/E0319.md, 4 fail + 3 pass): `as` từ số thực sang số nguyên/char/bool; `f32` (literal, `as f32`); `%` trên số thực (cần `fmod` ngoài bảng runtime đóng của IR Guard — fail-closed thay vì mở bảng).
- **Cài đặt:** M4 (E0319), thông dịch (`V::Float`, `Const::Float`, phép tính, ép kiểu, `f64_op`), codegen (`double`, `const_float` từ `parse::<f64>` của Rust — không dùng hàm `unsafe` của inkwell, `fadd…`, `fcmp` có thứ tự, `sitofp/uitofp`, `llvm.sqrt.f64`, bitcast, `to_i64` Option), M7 (CastFits). Hợp đồng TCB §B5.
- **NaN và so sánh bit:** dấu/payload NaN không đặc tả (CPU và Rust có thể cho payload khác nhau); mọi kỳ vọng so bit đều chuẩn hoá NaN → 0x7FF8000000000000 (hàm `cb` trong chương trình sinh và `canon` ở bộ sinh).
- **Chưa làm / ngoài phạm vi:** `f32`, `%`, `write_f64`, `abs/floor/ceil/min/max`, hằng số `inf`/`nan` dạng literal (dùng `core::f64_from_bits`), chuyển đổi f64 → u64/usize trực tiếp (qua `to_i64`).

## ADR-036 — Hồ sơ `release` (-O2): bộ tối ưu LLVM trong TCB, IR Guard phải chạy SAU tối ưu (ĐÃ DUYỆT CÓ ĐIỀU KIỆN 2026-10-14 — điều kiện ở mục 6, thay thế mục 2 khi mâu thuẫn; mã làm sau khi mục 6 được ghi)
Cập nhật ADR-029 (hồ sơ `release` chưa làm). Không cần cú pháp hay từ khoá mới.
### 1. Vấn đề
Hồ sơ `dev` (-O0) hạ MIR sau M7 thành IR có hình dạng cố định và IR Guard kiểm đúng hình dạng đó (5 luật + bảng `RUNTIME` + luật instance). `release` chạy bộ tối ưu LLVM (`default<O2>`) NẰM TRONG TCB: nó viết lại IR sau khi Guard đã chấp nhận. Những biến đổi đã biết có thể làm mất bảo đảm của Guard hiện tại: (a) sinh cờ `nsw/nuw/exact/inbounds` từ suy luận (poison thay vì wrap/abort nếu suy luận sai — Guard hiện CẤM các cờ này); (b) sinh `unreachable` từ suy luận về hành vi không xác định hoặc từ rẽ nhánh sau lời gọi `noreturn` (Guard hiện chỉ cho `unreachable` ngay sau `call @gritrt_abort` trong khối `trap.*`); (c) xoá/gộp/di chuyển khối `trap.*` và lời gọi `gritrt_abort` nếu pass coi điều kiện luôn đúng — hợp lệ chỉ khi suy luận đúng; (d) hợp nhất/loại bỏ atomics theo mô hình bộ nhớ; (e) số thực: không `fast-math` thì LLVM giữ ngữ nghĩa IEEE, nhưng kết hợp `fmul+fadd` (FMA) đổi kết quả bit — chỉ xảy ra nếu CPU đích có FMA và hợp nhất được bật (hiện `generic`, không FMA); (f) tên symbol/metadata `!gt.instances`, `!gt.attest` có thể bị xoá/đổi tên (LTO, `globaldce`, `mergefunc`).
### 2. Đề xuất (fail-closed)
1. **Hai giai đoạn Guard:** `Guard-pre` (như hiện nay, trên IR chưa tối ưu: chặn lỗi của codegen) và `Guard-post` MỚI trên IR SAU tối ưu với bộ luật NHỎ, KHÔNG phụ thuộc hình dạng khối: (i) bảng `RUNTIME` đóng (không hàm ngoài/`gritrt_*` lạ; không lời gọi gián tiếp mới); (ii) mọi thao tác nhạy cảm còn nguyên lớp nghĩa vụ (`!gt.obl`) hoặc đã bị xoá toàn bộ cùng khối (không thể xác minh được — xem 3); (iii) không có cờ fast-math (`nnan ninf nsz arcp contract afn reassoc fast`); (iv) metadata `!gt.attest` và băm attestation trong hằng `gt.attestation` còn đúng; (v) hàm định nghĩa ⊆ bảng instance (hàm mới do inline/clone được phép KHI mang tên dẫn xuất từ một instance hợp lệ — cần quy ước tên; nếu không thì tắt inline/IPO ở Phase đầu).
2. **Tập pass ban đầu = DANH SÁCH TRẮNG nhỏ**, không `default<O2>`: `mem2reg, sroa, early-cse, instcombine, simplifycfg, gvn` (không `loop-*`, `inline` cưỡng bức, `globalopt`, `ipsccp`, `mergefunc`, `globaldce`, `argpromotion`). Mở rộng từng pass khi có bằng chứng. Lý do: giảm bề mặt TCB; -O0 → danh sách này đã cho phần lớn lợi ích (alloca → thanh ghi).
3. **Mọi `Assert` còn nguyên (D3) KHÔNG kiểm được bằng cấu trúc sau tối ưu** (LLVM hợp lệ khi xoá kiểm thừa). Vì vậy bằng chứng phải là HÀNH VI: **`dev ≡ release`** trên TOÀN BỘ bộ so sánh ba nguồn hiện có (bit, abort-targeted, generic/trait/Vec, elem, term, text, f64, sort, dogfood 6 công cụ): chạy mỗi chương trình ở cả hai hồ sơ, đòi cùng giá trị, cùng loại abort, cùng mã thoát; kèm bộ **chương trình bẫy abort** (tràn, chỉ số, chia 0, cast_lossy, precondition, arena_exhausted, fuel) mà `release` PHẢI vẫn abort đúng loại.
4. **Độ nhạy bắt buộc:** chèn lỗi vào IR trước tối ưu (như `GRITC_FAULT`) và vào bước tối ưu (ví dụ thêm cờ `nsw` hoặc bỏ một `trap`) ⇒ `Guard-post` hoặc so sánh `dev ≡ release` PHẢI đỏ; đột biến các hàm quyết định của `Guard-post` (như đã làm với `Guard-pre`).
5. **Cấu hình mục tiêu cố định:** CPU `generic` (không FMA), `AllowFPOpFusion = Standard` (không hợp nhất tuỳ tiện), không `-ffast-math`, không `polly`, không LTO ở Phase đầu. Phiên bản LLVM cố định 20.1.8 (golden IR chỉ ở `dev`; `release` không có golden vì IR phụ thuộc pass).
### 3. Không làm / rủi ro nêu trước
- Không thể CHỨNG MINH bộ tối ưu giữ mọi `Assert` — chỉ có bằng chứng thực nghiệm (`dev ≡ release` + độ nhạy + đột biến). Hồ sơ `release` do đó mang nhãn "đạt có điều kiện" như M10.
- Tốc độ: chưa đo lợi ích; dự kiến ≥ 3–10× so với -O0 cho vòng nóng (sortlines, wordfreq) nhưng CHƯA có số.
- Tái lập (`/Brepro`) và tính tất định thứ tự pass phải được kiểm lại (hai lần build ⇒ cùng băm exe).
### 4. Thứ tự làm đề xuất (sau duyệt)
(1) `Options.opt = Dev | Release` + chạy danh sách trắng pass bằng `Module::run_passes`; (2) `Guard-post` + test chấp nhận/từ chối trên IR dựng tay; (3) chạy lại toàn bộ bộ so sánh ở hai hồ sơ (ghi `docs/CODEGEN_DIFF_RESULTS.jsonl`, suite `dev-vs-release`); (4) bẫy abort + độ nhạy + đột biến; (5) đo tốc độ trên 6 công cụ dogfood; (6) cổng đầy đủ.
### 5. Câu hỏi chờ Giang
Q76: duyệt hướng "danh sách trắng pass + Guard-post nhỏ + bằng chứng `dev ≡ release`" thay vì `default<O2>`? Q77: ngưỡng chấp nhận (đề xuất: 0 bất đồng trên ≥ 1500 chương trình đối chiếu + 100% bẫy abort đúng loại + độ nhạy đỏ)? Q78: Phase đầu có cho phép inline (cần quy ước tên instance cho `Guard-post` (v)) hay tắt hẳn?

### 6. ĐIỀU KIỆN GIANG (2026-10-14) — ghi TRƯỚC khi viết mã; thay thế mục 2/5 khi mâu thuẫn
**Q76 (duyệt có điều kiện).** (a) Danh sách trắng CỤ THỂ, mỗi pass kèm lý do, KHÔNG `default<O2>`. Danh sách khởi đầu (mọi pass phải qua quy tắc đếm abort của Guard-post trên toàn bộ kho đối chiếu; pass làm giảm số abort thì BỊ LOẠI, trừ khi có chứng minh ghi lại):
| pass | lý do chọn | rủi ro đã biết |
|---|---|---|
| `mem2reg` | alloca → thanh ghi: phần lớn lợi ích của -O2 trên IR -O0 | không đổi luồng điều khiển |
| `sroa` | tách aggregate alloca (tuple/struct/mảng nhỏ) | không đổi luồng điều khiển |
| `early-cse` | loại biểu thức thừa cục bộ | có thể gộp hai phép giống nhau; không xoá `trap` |
| `instcombine` | gọn hoá số học | có thể suy `nsw/nuw/exact`, `unreachable` ⇒ Guard-post kiểm |
Ứng viên chỉ thêm khi qua quy tắc đếm: `simplifycfg` (cấu hình tắt sink/hoist/tail-merge nếu cần: nó gộp các khối `trap.*` giống nhau ⇒ giảm số `gritrt_abort`), `gvn`. KHÔNG có: `inline`, `loop-*`, `globalopt`, `ipsccp`, `mergefunc`, `globaldce`, `argpromotion`.
Guard-post chạy SAU tối ưu với bộ luật nhỏ, và PHẢI kiểm: (1) không có `unreachable` MỚI trong IR đã tối ưu — làm rõ: luật M10 hiện có áp nguyên (`unreachable` chỉ được đứng ngay sau lời gọi `noreturn` `gritrt_abort`/`gritrt_exit`); (2) MỌI lời gọi `gritrt_abort` ở IR dev còn đối ứng ở release: số lời gọi theo (hàm, loại abort) KHÔNG giảm — giảm = dấu hiệu tối ưu xoá một kiểm tra (trừ khi có chứng minh ghi lại); (3) attestation phủ cả IR sau tối ưu: băm CẢ IR trước và IR sau tối ưu (hai băm trong `gt.attestation`), kiểm lại băm; (4) bảng `RUNTIME` đóng, không lời gọi gián tiếp mới, không cờ `nsw/nuw/exact/inbounds` mới, hàm định nghĩa ⊆ instance. Test: với MỖI luật của Guard-post có một `GRITC_FAULT` riêng; chèn lỗi ⇒ bị từ chối bằng E1101.
(b) **Cấu hình cố định:** CPU generic, KHÔNG FMA, KHÔNG fast-math, KHÔNG contract, KHÔNG reassociation. KIỂM TRONG IR (không chỉ tin cấu hình): không cờ fast-math trên phép toán thực; không `llvm.fmuladd`/`llvm.fma`; thuộc tính hàm không bật `unsafe-fp-math`/`no-nans-fp-math`/`no-infs-fp-math`/`no-signed-zeros-fp-math`/`approx-func-fp-math` hay contract; Guard-post từ chối IR vi phạm.
**Q77 (duyệt).** Ngưỡng: 0 bất đồng dev≡release trên ≥ 1500 chương trình (mọi bộ so sánh hiện có cộng chương trình sinh mới); 100% ca bẫy abort cho đúng loại (đủ MỌI loại abort); độ nhạy ĐỎ khi cố ý phá từng luật. Thêm ca bẫy số thực: `a*b+c` mà FMA khác không-FMA, gập hằng, đổi thứ tự cộng, NaN, ±0, số dưới chuẩn; kỳ vọng IEEE do Rust tính, so với exe release.
**Q78 (duyệt).** KHÔNG inline ở phiên bản đầu. Ghi là mở rộng sau, khi Guard-post ổn định (inline đổi hình dạng IR mà Guard kiểm theo từng hàm).
**Chi phí (ước tính, SẼ ĐO ở bước (iii)).** Mỗi chương trình đối chiếu hiện ≈ 1–1,5 s (lô `tiny_f64_batch`: 18 chương trình, 21 s gồm biên dịch + chạy LLVM + thông dịch). Chạy cả hai hồ sơ ≈ gấp đôi biên dịch: ≥ 1500 chương trình ≈ 45–75 phút; GT_FULL8 (8 lô lớn) lâu hơn nhiều giờ ⇒ chạy THEO LÔ NHỎ (mỗi lô ≤ 100–150 chương trình), ghi kết quả ra tệp sau mỗi lô, không lệnh dài; một worker.
**Báo cáo "số check còn lại":** hồ sơ release KHÔNG đổi (mặc định `--checks=all` giữ nguyên): chỉ đổi mức tối ưu LLVM, không bỏ check của Grit. Có test khẳng định (báo cáo cùng nội dung ở dev và release).
**Đo hiệu năng:** dev vs release trên fib, wc, json, sha256, sortlines, stats; nhiều lần chạy, báo phương sai; là PHÉP ĐO (docs/BENCHMARK.md), không phải cổng.
**Thứ tự làm (mỗi bước một commit nhỏ, kiểm nhẹ trước commit):** (i) hồ sơ release + danh sách pass + cấu hình float cố định; (ii) Guard-post (luật, attestation hai IR) + đột biến hàm quyết định (lô nhỏ, 1 worker; đột biến làm Guard-post CHẤP NHẬN nhiều IR hơn phải có test bắt); (iii) so sánh dev≡release theo Q77 gồm bẫy abort và số thực; (iv) benchmark. Cổng đầy đủ MỘT lần sau (iii).

#### ADR-036 — ghi nhận bước (i) (2026-10-14)
`gritc build|run --profile=dev|release` (mặc định dev). `release` = `Module::run_passes("mem2reg,sroa,early-cse,instcombine<no-verify-fixpoint>")` SAU Guard-pre, rồi `Module::verify`; backend LLVM giữ `OptimizationLevel::None`, CPU `generic`, không đặc trưng ⇒ không FMA, không DAG-combine tối ưu (giữ bề mặt TCB nhỏ; chỉ tối ưu ở mức IR). `instcombine<no-verify-fixpoint>`: LLVM 20 mặc định ABORT tiến trình (LLVM ERROR) khi instcombine chưa hội tụ sau 1 lượt trên một hàm thử nghiệm — đây là kiểm tra nội bộ của LLVM, không phải lỗi ngữ nghĩa; kết quả vẫn qua `verify` và (bước ii) Guard-post. Trên mẫu cộng vòng: alloca 15 → 4, số `gritrt_abort` 2 → 2, cờ `nsw/nuw/inbounds` 4 → 0. CHƯA có Guard-post: cho tới bước (ii) hồ sơ release chưa được coi là an toàn để dùng.

#### ADR-036 §7 — bước (ii): Guard-post và danh sách pass THỰC SỰ (2026-10-14)
- **Guard-post = `gt_guard::check_post`** = TOÀN BỘ luật Guard-pre (verifier, attestation `!gt.attest`, instance, nghĩa vụ, bảng RUNTIME, `unreachable` chỉ đúng mẫu abort ⇒ không `unreachable` MỚI, không cờ `nsw/nuw/exact/nneg/disjoint/samesign`, fast-math `nnan ninf nsz arcp contract afn reassoc fast`, không `llvm.assume`) CỘNG: (R1) số `gritrt_abort` theo (hàm, LOẠI abort) không giảm so với IR trước tối ưu (đếm theo từng loại: abort loại khác không bù được); (R2) không `llvm.fma*`/`llvm.fmuladd*`; (R3) không thuộc tính hàm `unsafe-fp-math`, `no-nans-fp-math`, `no-infs-fp-math`, `no-signed-zeros-fp-math`, `approx-func-fp-math`, `less-precise-fpmad`. Dùng lại luật cũ thay vì "bộ nhỏ" vì danh sách pass đã đủ hẹp để IR sau tối ưu vẫn giữ hình dạng; nếu sau này một pass mới cần nới luật, phải ghi ở đây.
- **Băm hai IR:** `gritc build --profile=release` in `băm IR trước tối ưu <sha256> và sau tối ưu <sha256>` (SHA-256 của IR văn bản; trước = đúng IR mà Guard-pre đã chấp nhận, sau = IR mà Guard-post đã chấp nhận, kể cả sau lỗi chèn). `!gt.attest` vẫn được kiểm trong IR sau tối ưu. Giới hạn: hai băm chưa nằm trong chính exe/bản ghi JSON (chỉ stderr); ghi nhận để làm sau nếu cần.
- **BẰNG CHỨNG THỰC NGHIỆM loại `instcombine`:** thử `mem2reg,sroa,early-cse,instcombine` trên 6 công cụ dogfood ⇒ Guard-post TỪ CHỐI CẢ 6 (E1101): instcombine thêm `nuw`/`nneg` (ví dụ `sub nuw`, `zext nneg`, `shl nuw`) và xoá khối `trap.*` của kiểm tra mà nó gập được (ví dụ chương trình toàn hằng số: abort loại 5, 6 biến mất). Đó chính là hành vi mà Guard-post sinh ra để chặn ⇒ danh sách trắng cuối cùng là **`mem2reg,sroa,early-cse`** (6/6 công cụ qua Guard-post; 7 chương trình đại diện dev≡release). Thêm `instcombine`/`simplifycfg`/`gvn` sau này CHỈ khi có cơ chế "bằng chứng ghi lại" (xem Q81).
- **Q81 (chờ Giang):** instcombine/gvn giúp tốc độ (gập hằng, loại thừa) nhưng xoá kiểm tra mà LLVM tự chứng minh thừa; chứng minh đó mạnh hơn M7 (số thực, known-bits) nên M7 không "ghi lại" được. Có chấp nhận một đường "ghi lại chứng minh" nào không (ví dụ: chỉ chấp nhận giảm abort ở hàm mà điều kiện nhánh trong IR trước tối ưu chỉ phụ thuộc hằng số — kiểm bằng một bộ đánh giá hằng riêng nhỏ)? Mặc định HIỆN TẠI: không (fail-closed), tốc độ release nhận phần lợi của mem2reg/sroa/early-cse. Con số lợi thật sẽ có ở bước (iv).

#### ADR-036 §8 — quyết định của Giang 2026-10-14 (Q79–Q82) và hồ sơ `release-o2`
- **Q81:** KHÔNG mở `instcombine`/`gvn`/`simplifycfg`; danh sách trắng **`mem2reg,sroa,early-cse`** giữ nguyên.
- **Q82:** release CHƯA bật backend O2 làm mặc định. Cấu hình ứng viên là `--profile=release-o2` (= danh sách trắng + `TargetMachine` ở `OptimizationLevel::Default`; CPU `generic`, không FMA). `--profile=release` (backend O0) giữ nguyên. Cả hai ghi **THỬ NGHIỆM** trong `gritc --help` và tài liệu; mặc định vẫn là `dev`. Điều kiện để gọi release là "hỗ trợ": (1) ≥ 1500 chương trình dev≡release ở ĐÚNG cấu hình O2 (chạy theo lô nhỏ, ghi `docs/RELEASE_DIFF_RESULTS.jsonl` sau mỗi lô); (2) ca bẫy abort đúng loại + ca float (FMA, gộp hằng, NaN, ±0, dưới chuẩn) ở O2; (3) độ nhạy đỏ ở O2; (4) test tái lập (SHA-256 exe qua hai lần build, thư mục khác, sau clean) — ĐÃ có cho dev, release, release-o2 (`release_policy.rs`).
- **Chế độ xoá check (`--checks=proven`):** THỬ NGHIỆM; ghi chú N0606 mỗi lần chạy; không mặc định; **bị từ chối (mã 3) khi đi cùng `--profile=release*`**; test ở `release_policy.rs` (4 test).
- **Q79/Q80:** `f32` DÀNH RIÊNG Phase 2 (spec ghi); `%` trên số thực vẫn cấm.

## ADR-037 — Sửa điều kiện #2 của GRIT_PLAN §7 (fuzz) — NỚI điều kiện có chủ đích (2026-10-14; theo lệnh Giang)
### Điều kiện gốc
"Fuzz lexer/parser/typechecker mỗi cái ≥24 giờ tích luỹ, không panic/treo."
### Sửa đổi
**(a) Lexer và parser — GIỮ ngưỡng ≥ 24 giờ TÍCH LUỸ mỗi loại, không cần liên tục, giữ corpus.** Cơ chế: `tools/fuzz_session.sh <lex|parse> [giây=600]` chạy MỘT phiên 10 phút (qua `fuzz_lexer.sh`/`fuzz_parser.sh`, corpus giữ giữa các phiên), chỉ khi máy rảnh (không thấy cargo/rustc/link/gritc/test đang chạy; ngược lại ghi `skipped_busy` và thoát), rồi GHI NỐI một dòng JSON vào `docs/FUZZ_LOG.jsonl` (`ts, target, status, seconds, runs, exit`). `python tools/fuzz_total.py` in tổng tích luỹ. Phiên `fail` không tính giờ và phải được điều tra. Số liệu cũ (M1/M3) nhập tay với `status:"historical"` (gắn nhãn riêng, ngày không rõ). Tính đến 2026-10-14: **lexer 1,00 giờ, parser 2,00 giờ** (toàn bộ là số liệu cũ); còn thiếu ≈ 23 giờ (≈ 138 phiên) và ≈ 22 giờ (≈ 132 phiên).
**Ghi chú triển khai V4-34 (2026-12-16).** Phiên fuzz lấy danh sách từ `python3 tools/fuzz_total.py --src-dirs <target>` để băm `git ls-files -s`. Với check và lsp, danh sách gồm src của gt-driver, toàn bộ phụ thuộc path thường không optional đệ quy và tệp fuzz_targets tương ứng (`check.rs` hoặc `lsp_frame.rs`). Giờ cũ vẫn trong nhật ký nhưng không tính trên băm mới của hai target này. Cả hai nằm ngoài điều kiện #2. Danh sách lex và parse giữ nguyên.
**Chi phí thật (nói thẳng):** ≈ 45 giờ máy ĐỘC QUYỀN (không chạy cargo khác song song, ASan Windows dễ hết commit khi build song song) — không hoàn thành được trong một phiên làm việc; đây là việc nền dồn dần qua nhiều ngày khi máy rảnh. Cổng §7 #2 chỉ đạt khi `fuzz_total.py` báo ≥ 24 giờ cho CẢ HAI loại và không có phiên `fail` chưa điều tra.
**(b) Type checker — KHÔNG fuzz byte** (parser chặn gần hết byte ngẫu nhiên trước khi chúng tới type checker, nên fuzz byte chỉ lặp lại fuzz parser). Thay bằng **bộ sinh có cấu trúc + oracle độc lập + đột biến**, đã có sẵn:
- Chương trình đi qua type checker (M4) trong các bộ sinh/oracle, ĐẾM THẬT (từ tài liệu và tệp kết quả): **corpus 842 tệp `.gt`** (fail 417, warn 13, pass 386, lexer 8; trong đó 105 mẫu fail của 18 mã E0301–E0319 cho riêng type checker); **M6 oracle 20 000 chương trình ngẫu nhiên × 8 tổ hợp nhánh** (mọi chương trình qua M4/M5); **M7 oracle 2 000 chương trình** (mỗi lần chạy kiểm `borrowck` không ICE); **M5 so với bộ đánh giá AST độc lập 400 chương trình**; **M3 độ bền 1 500 chương trình (kể cả bị phá cú pháp) × 2**; **so sánh codegen 3 nguồn: 1 506 chương trình ghi ở `CODEGEN_DIFF_RESULTS.jsonl` + 1 820 ở release (`RELEASE_DIFF_RESULTS.jsonl`)** — mọi chương trình phải qua M4.
- **Độ phủ theo loại** (ví dụ M6: move 2 296/4 350, reborrow 1 640/3 126, borrow_in_loop 1 631/2 552, … ngưỡng ≥ 300 mỗi cột; codegen: generic_unbounded, bound_call, impl_generic, multi_trait, vec_*, text_*, elem_*, term_graph, f64_*, bit-ops, abort index/divrem/pre).
- **Đột biến:** M6 (regions.rs…), M7 (`gt-oblig`: 1 148 đột biến), M8 (`gt-term`, `effects`), M10-guard; **type checker M4/M5 chỉ có ngoại lệ đột biến có mục tiêu** (phạm vi đột biến từ M4 đã được Giang quy định) — đây là điểm yếu còn lại, không che giấu.
- **Đây là NỚI điều kiện:** fuzz byte tìm panic/treo trên đầu vào "bẩn" tuỳ ý; bộ sinh có cấu trúc chỉ phủ chương trình đã qua parser và không tìm panic ở góc cú pháp-kiểu lạ. Phần "không panic/treo của type checker trên đầu vào đã qua parser" được che bởi: các bộ sinh trên (không ICE `E9901` — các oracle đều cấm E9901), corpus và fuzz parser (gồm khẳng định không ICE). Lý do nới: fuzz byte vào type checker gần như không tới được logic kiểu (rẻ nhưng vô ích); đo bằng bộ sinh có cấu trúc cho bằng chứng mạnh hơn trên từng nhánh.
### Cập nhật
`GRIT_PLAN.md` §7 #2 đã sửa theo ADR này. Trạng thái READINESS #2 vẫn **chưa** cho tới khi lexer và parser đủ 24 giờ.

## ADR-038 — Thư viện và ngôn ngữ cho các khoảng trống CHẶN: Arena, map, Option/Result, I/O, API (DỰ THẢO viết TRƯỚC khi code, 2026-10-14. **TRẠNG THÁI 2026-11-18:** Giang duyệt theo từng bước — Q83–Q86, Q85 hoãn (`STATUS.md` mục "Đã QUYẾT"); Arena chia sẻ đã cài (ADR-C03), `HashMap`/`std` đã cài. Tiêu đề gốc "CHỜ GIANG DUYỆT — CHƯA CÓ DÒNG MÃ NÀO" giữ làm lịch sử.)
Nguồn: lệnh Giang 2026-10-14 mục 6; khoảng trống thật đo ở `docs/STATUS.md` mục b. Không cần cú pháp hay từ khoá mới NGOẠI TRỪ toán tử lan truyền lỗi (mục c), chỉ đề xuất.

### Sự thật nền (đọc từ mã, ảnh hưởng mọi lựa chọn)
1. **`lib/core/prelude.gt` chỉ chứa CHỮ KÝ + intrinsic** (thân rỗng `{ }` = trusted, hạ ở codegen/thông dịch). Prelude KHÔNG được biên dịch như mã Grit thường. Vì vậy "thư viện viết bằng Grit thường (không vào TCB)" cần một cơ chế mà HIỆN CHƯA có cho thư viện chuẩn: lựa chọn khả thi là **gói Rig `std`** (phụ thuộc đường dẫn; Rig đã dựng và tái lập dự án 3 gói, `rig.rs` test) mà công cụ khai báo trong `rig.toml`. **Rủi ro chưa kiểm:** generic/trait/instance chéo gói (chỉ test hàm đơn giản chéo gói); phải kiểm trước khi dựa vào (điều kiện của bước 1).
2. **Trường của `Vec`/`Text` là private**; literal ngoài `lib/core` bị `E0313`. Mã Grit thường (gói `std`, công cụ) chỉ dùng API công khai ⇒ mọi thao tác cần đụng `ptr/len/cap` (`pop`, `insert`, `remove`, `swap_remove`, `clear`, `truncate`, `extend_from_slice`) phải là INTRINSIC (vào TCB).
3. **`Vec<'a,T>` giữ `&!'a Arena` ĐỘC QUYỀN** ⇒ mỗi Vec/Text một Arena; `Arena` là `{x: i32}` (tay cầm vào bảng runtime); `Arena::alloc(&self)` ĐÃ ghi qua `&self` (đây là mutability bên trong "ngầm" ở runtime nhưng M6 không coi là kiểu mutability-bên-trong vì Arena không có vị trí region nào bên trong).
4. `T` cần drop bị `E0318` ở `Vec`; không có drop glue ở codegen cho mã người dùng (Drop chỉ có ở mức kiểm M6/E0407, chưa hạ).
5. Tool thật phải tự viết `msort` (sortlines/wordfreq), `push_u64` (stats/wordfreq), phân tích đối số, v.v.

### a. Gốc "mỗi Vec cần một Arena riêng" — bốn hướng
| hướng | soundness | độ phức tạp M6 | ảnh hưởng TCB | mức chịu được cho tool ~500 dòng |
|---|---|---|---|---|
| **(i) Giữ `&!Arena` độc quyền; thiết kế thư viện quanh nó** (một Arena cho một thành phần; kiểu chứa nhiều Vec = nhiều tham số vùng `'a,'b,…`, mỗi Vec một Arena) | không đổi (đã đo) | không đổi | không đổi | **KÉM:** `Vec<Vec<T>>` KHÔNG biểu diễn được (Vec trong Vec cần Arena của chính nó và `E0318` vì Vec cần drop); map cần ≥ 2 Arena (mục khoá + bảng băm) và KHÔNG thể mở rộng bảng băm tại chỗ nếu cần bảng cũ và mới cùng lúc (Vec mới cần Arena mới ⇒ khác kiểu vùng). Đồ thị kề, bảng nhóm, cây trie: phải mã hoá bằng chỉ số trong MỘT Vec phẳng. Chịu được cho tool 100–200 dòng; ~500 dòng bắt đầu gượng. |
| **(ii) Arena CHIA SẺ: `Vec<'a,T>` giữ `&'a Arena` (không `&!`)**; `Arena::reset` vẫn cần `&!self` | **đề xuất: đúng theo lập luận** (xem dưới); cần kiểm lại bằng oracle | thấp: đổi kiểu trường + chữ ký `Vec::new/Text::new/from_utf8`; luật mượn/E0405 áp nguyên; `reset` vẫn bị chặn khi còn Vec sống vì Vec mượn `&` chia sẻ | thêm 0 intrinsic mới; sửa chữ ký 6–8 intrinsic hiện có (không đổi hạ thành); bảng TCB B2/B3/B4 cập nhật | **TỐT:** nhiều Vec/Text/map chung một Arena; một công cụ thường cần 1–2 Arena. Vẫn không có `Vec<Vec<T>>` (E0318) nhưng chỉ số + Vec phẳng dùng được, và map/sắp xếp có chỗ cấp bộ nhớ tạm từ `self.arena`. |
| **(iii) Kiểu sở hữu chứa Arena của chính nó** (`Owned<T>` giữ tay cầm Arena riêng, không mượn) | cần Drop thật để giải phóng, hoặc rò rỉ có chủ đích tới hết tiến trình | cao nếu kèm tham chiếu vào chính nó (tự tham chiếu — không biểu diễn được); thấp nếu chỉ giữ tay cầm số | thêm intrinsic (tạo/giải phóng tay cầm) | Trung bình; thực chất là (iv) nếu muốn giải phóng. |
| **(iv) Drop thật** (drop glue ở M5/codegen; `Vec<T>` không tham số vùng, sở hữu bộ nhớ, giải phóng khi hết phạm vi) | cần mô hình drop/move đầy đủ (drop-check, E0407 đã có một phần); lỗ hổng cổ điển: drop sai thứ tự, double-free | **CAO:** M5 sinh drop (đường thoát + unwinding không có), M6 drop-check, M7 không đổi | thêm drop glue + `gritrt_free`; TCB lớn hơn đáng kể | Tốt nhất về tiện dụng (Vec<Vec<T>> hợp lệ) nhưng là M-mới (nhiều tuần), không nên làm trước khi (ii) đã chạy thật. |
**Đề xuất: (ii), làm trước; (iv) để sau nếu công cụ thật đòi hỏi.** Lý do: (ii) là thay đổi nhỏ nhất mở khoá nhiều Vec/map chung bộ nhớ, không cần drop, không thêm intrinsic.
**Lập luận soundness của (ii) (đọc mã, chưa chứng minh hình thức):** (1) bộ nhớ của hai Vec cùng Arena không bao giờ chồng nhau (mỗi `gritrt_arena_alloc` trả vùng mới, chưa hề cấp; chunk không dời) nên giữ `&[T]` của Vec A khi Vec B `push` là hợp lệ; Vec A `push` (cần `&!` Vec A) vẫn bị chặn khi có `&[T]` của A. (2) `Arena::reset(&!self)` chỉ gọi được khi không còn khoản mượn chia sẻ nào của Arena; mọi Vec/Text/`&T` cấp từ Arena giữ khoản mượn chia sẻ ⇒ reset bị E0401/E0404 như hiện nay. (3) `Arena` không có vị trí region bên trong ⇒ không cần bất biến thêm; `&'a Arena` hiệp biến co lại vùng vô hại. (4) `Arena` không `Send`/`Sync` (con trỏ/tham chiếu không `Send`). **Điều kiện cứng #9 (238/361/591/554):** (ii) KHÔNG đăng ký `Arena` là kiểu mutability-bên-trong, nên cơ học `regions.rs` không đổi; tuy nhiên bản chất "cấp phát qua `&self`" là mutability ngầm ⇒ **vẫn bắt buộc**: thêm kịch bản `arena_shared` vào bộ sinh M6 (hai Vec cùng Arena giữ tham chiếu vùng khác nhau; `reset` khi Vec còn sống; lát qua `push`; Vec trong ADT) + chương trình tấn công viết tay; chạy 20 000 chương trình, 0 âm tính giả; **tắt bản sửa** (đưa `Vec` về `&!` hoặc bỏ chặn `reset`) ⇒ phải bắt được. Và Giang phải chấp nhận `docs/MUTANT_ARGUMENTS.md` (361/591/554) như một điều kiện độc lập.
**Nói thẳng về điều cần Giang quyết:** (ii) thay đổi "một Arena cho một Vec" (Q đã duyệt ở ADR-032) — thay hợp đồng đó, kể cả bảng `TCB_INTRINSICS` B3/B4.

### b. `HashMap` / `BTreeMap` trên (ii)
- **Trait:** `⊏ Eq { ƒ eq(&self, o: &Self) → bool ! ∅; }` và `⊏ Hash { ƒ hash(&self) → u64 ! ∅; }` (băm CÓ HẠT GIỐNG CỐ ĐỊNH: hằng số trong mã, không lấy từ thời gian/ngẫu nhiên ⇒ tất định, D9 "dựng/chạy tái lập"; FNV-1a 64 bit trên byte, hoặc hỗn hợp nhân-xoay cố định cho số nguyên). Impl cho `u8..u64, usize, i8..i64, bool, char` và `&str` (băm theo byte; cần `str::as_bytes` — intrinsic mới, xem e). Không có `derive`; người dùng viết impl cho kiểu của mình.
- **Cấu trúc (viết bằng Grit trong gói `std`, KHÔNG vào TCB):** `HashMap<'a, K, V> { entries: Vec<'a, Entry<K,V>>, buckets: Vec<'a, usize>, … }` — băm chuỗi (chaining theo chỉ số): `entries` chỉ phụ thêm (`push`), `buckets[h % len]` là chỉ số đầu chuỗi, mỗi entry có `next: usize`. Mở rộng bảng: tạo `Vec` bucket MỚI cùng Arena (chia sẻ nhờ (ii)), chèn lại từ `entries`; bảng cũ bị bỏ (rò tới `reset`; ≤ 2× bộ nhớ bucket). Hệ số tải bằng số nguyên (`entries.len() * 4 > buckets.len() * 3`). `K`, `V` không cần drop (`E0318`).
- **Thứ tự duyệt TẤT ĐỊNH = thứ tự chèn** (duyệt `entries`). `BTreeMap` (thứ tự khoá): giai đoạn đầu cài bằng `Vec` đã sắp + tìm nhị phân (chèn O(n)); B-cây thật để sau.
- **Tràn:** `entries.len()` và dung lượng tăng gấp đôi dùng phép có kiểm tràn (abort `overflow` như mọi phép cộng); băm dùng `+% *% ^` (`bxor`) quấn vòng có chủ đích.
- **Cái M7 SẼ KHÔNG chứng minh được:** `buckets[h % buckets.len()]` (chỉ số vào Vec: quan hệ `r < len` với `len` của Vec không phải lát cục bộ ⇒ N0602 giữ check lúc chạy); `entries[i]` với `i` đọc từ bộ nhớ (chuỗi `next`) ⇒ check lúc chạy; **dừng của vòng đi theo chuỗi** (độ dài chuỗi không chứng minh được ⇒ dùng "nhiên liệu" `fuel = entries.len() + 1` giảm mỗi bước, mẫu đã dùng ở `json`); bất biến "mọi `next` hợp lệ" chỉ có thể là phát biểu `⋈` kiểm lúc chạy. Hệ quả: tốc độ trả phí check runtime, KHÔNG phải an toàn.
- **Dùng cho `wordfreq`:** thay "gộp các từ vào Vec, `msort`, đếm" bằng một `HashMap<&str, u64>`; đầu ra giữ nguyên bằng cách sắp ở cuối bằng `msort` các mục (cần vì thứ tự chèn ≠ thứ tự in). Điều kiện hoàn thành: đầu ra GIỐNG TỪNG BYTE bản hiện tại trên cả 6 test `dogfood_wordfreq`; đo tốc độ và bộ nhớ so với bản cũ và Rust (mục tiêu ≤ ×2 Rust thay cho ×4–4,8 hiện nay — mục tiêu, CHƯA đo).

### c. Option/Result dễ dùng
- **FB-6 (unwrap bị E0902 trên `Option` không Copy):** gốc: hợp đồng `⊳ self.is_some()` của `unwrap(self)` không kiểm được lúc chạy khi đối số không `Copy` (đánh giá tiền điều kiện sẽ tiêu thụ nó). **Đề xuất:** viết `unwrap`/`expect`/`unwrap_or`/`map`/`and_then`/`ok_or`/`is_none`/`unwrap_or_else` BẰNG GRIT trong gói `std` dưới dạng `⌥` thuần: `unwrap` ⇒ `None ↦ core::abort("unwrap on None")` (loại abort `abort`, tên đúng, không cần tiền điều kiện) — **không thêm TCB** và hết E0902. **Hệ quả thật (hiệu ứng):** vì gọi `core::abort` (hiệu ứng `div`), các hàm này có hiệu ứng `{div}` và người gọi phải khai `! {div}` hoặc rộng hơn — khác `Option::unwrap` hiện tại (`! ∅`, nhưng không dùng được); `unwrap_or`/`map`/`and_then`/`ok_or`/`is_none` KHÔNG abort nên vẫn `! ∅`. Sửa gốc (cho phép đánh giá tiền điều kiện của đối số tiêu thụ bằng mượn) là việc M5/M7 riêng, KHÔNG cần cho bước này. Giữ `Option::unwrap` trong prelude thì hai bản trùng tên: bản gói `std` đặt tên khác hoặc prelude bỏ bản cũ khi gói `std` sẵn sàng (quyết định lúc làm; không đổi hành vi người dùng đang có).
- **Toán tử lan truyền lỗi `e?` — ĐỀ XUẤT, CHƯA CÀI, cần Giang duyệt vì thêm CÚ PHÁP/TOKEN MỚI:** ký tự `?` hiện không thuộc ngôn ngữ (E0101). Đề xuất ngữ nghĩa tối thiểu, KHÔNG có chuyển đổi lỗi tự động (tránh máy móc trait `From`): trong hàm trả `Option<U>`: `e?` với `e: Option<T>` ⇒ `⌥ e { Some(x) ↦ x, None ↦ ↩ None }`; trong hàm trả `Result<U, E>`: `e?` với `e: Result<T, E>` (CÙNG `E`) ⇒ `⌥ e { Ok(x) ↦ x, Err(er) ↦ ↩ Err(er) }`; khác họ hoặc khác `E` ⇒ lỗi mới (đề xuất `E0320`). Ảnh hưởng: lexer (token `?`), parser (hậu tố, ưu tiên cao nhất cùng `.`/`()`), M4 (kiểm họ/khớp kiểu hàm trả), M5 (hạ ra `match` + `return` hiện có), M6/M7/M8 không đổi (thấy MIR bình thường); `docs/spec`, `symbols.md` (bảng ký hiệu CHƯA đóng băng — ADR-002), mã lỗi mới + ≥3 fail/≥3 pass. Chi phí nhỏ, nhưng quyết định ký hiệu thuộc Giang.

### d. Intrinsic I/O mới — hợp đồng TCB dự kiến và nghĩa vụ abort
| intrinsic | hiệu ứng | capability | hạ thành (hàm runtime mới, vào bảng đóng `RUNTIME` của IR Guard, lớp E0310) | abort | bất biến |
|---|---|---|---|---|---|
| `root_in() → Cap<In>` (nguồn, chỉ ở `main`; E0310) | `∅` | — | giá trị zero | không | không có quyền thực; quyền = sở hữu + hiệu ứng `io` |
| `Cap<In>::read(&self, buf: &![u8]) → usize` | `io` | `&Cap<In>` | `gritrt_in_read(ptr, len) → i64` (đọc tối đa `len` byte từ stdin vào `buf`; trả số byte, 0 = hết, <0 = lỗi) | lỗi hệ điều hành ⇒ abort `io_error` (kèm dòng chi tiết stderr); KHÔNG abort vì EOF | ghi ≤ `len` byte, đúng vào `buf`, không đọc `buf`; trả `n ≤ len`; `buf` không bị giữ lại |
| `Cap<Fs>::write(&self, p: &str, data: &[u8]) → Result<(), IoError>` | `io` | `&Cap<Fs>` | `gritrt_fs_write(pptr, plen, dptr, dlen) → i32` (tạo/cắt cụt tệp rồi ghi toàn bộ; mã âm = `IoError` như `open`) | KHÔNG abort vì lỗi I/O; chỉ abort nếu đường dẫn không UTF-8 (cùng quy tắc `open`) | ghi đúng `dlen` byte hoặc lỗi; không đọc ngoài `data` |
| `str::as_bytes(&self) → &[u8]` | `∅` | — | cùng con trỏ béo `{ptr,len}` (không runtime) | không | khung nhìn đúng `len` |
- **Không cần intrinsic:** đối số dạng lặp/cờ (viết bằng Grit trên `arg(i)`/`arg_count` trong gói `std`); in số có dấu/hex/đệm/`f64` cố định chữ số (viết bằng Grit đẩy vào `Text` rồi `write_bytes`; như `stats::push_u64`). **In `f64` ngắn nhất (kiểu Ryu)** KHÔNG làm ở Phase 1 (thuật toán lớn); chỉ in số thập phân cố định `digits` bằng số học nguyên (chính xác với |x| ≤ 2^53).
- Mỗi dòng bảng PHẢI vào `docs/TCB_INTRINSICS.md` với cột người duyệt = `CHỜ GIANG`, kèm mẫu `fail` E0310 (gọi từ hàm thường) và `pass` (nhận qua tham số) — điều kiện cứng #12.

### e. API `Vec` / `Text` / `str` / số — phân loại
| API | loại | lý do |
|---|---|---|
| `Vec::get(&self,i)→Option<&T>`, `first/last`, `is_empty` | **Grit thường** (qua `as_slice`) | chỉ dùng API công khai |
| `Vec::pop(&!self)→Option<T>` | **intrinsic** | đọc phần tử ra khỏi bộ nhớ thô, giảm `len` |
| `Vec::clear/truncate(&!self, n)` | **intrinsic** (đặt `len`) | trường private |
| `Vec::extend_from_slice(&!self, s: &[T])` (T: Copy) | **intrinsic** (memcpy có kiểm tràn như `push`) | |
| `Vec::insert/remove/swap_remove` | **intrinsic** (dịch chuyển bộ nhớ) | |
| `Vec::sort`, `sort_by`, `binary_search`, `reverse`, `contains` | **Grit thường** (`msort` có sẵn ở `examples/`, tạm trong `self.arena` ⇐ cần (ii) hoặc truyền `&Arena`) | không đụng trường |
| `Text::find/rfind/starts_with/ends_with/trim/split_once/parse_u64/parse_i64` | **Grit thường** trên `as_bytes` | dùng `str::as_bytes` |
| `str::as_bytes`, `str::eq` đã có | **intrinsic** (as_bytes mới) | |
| số: `abs/min/max/pow/clamp/signum`, `checked_*` | **Grit thường**, sinh theo kiểu số bằng script `tools/gen_num.py` (một nguồn, bản sinh được commit) | thuần, kiểm tràn như phép toán thường |
| `Option/Result` combinator | **Grit thường** (mục c) | |
**Tổng số intrinsic mới đề xuất:** `Vec::{pop,clear,truncate,extend_from_slice,insert,remove,swap_remove}` (7) + `str::as_bytes` (1) + `root_in`, `Cap<In>::read`, `Cap<Fs>::write` (3) = **11 dòng TCB mới** (cộng sửa chữ ký B2/B3/B4 nếu chọn (ii)). Mọi thứ còn lại là Grit thường.

### f. Thứ tự làm đề xuất và điều kiện hoàn thành từng bước (mỗi bước: một commit nhỏ, cập nhật HANDOFF, cổng đầy đủ xanh khi chạm chung)
1. **Gói `std` (Rig) + Option/Result bằng Grit** — điều kiện: kiểm TRƯỚC generic/trait/instance chéo gói chạy đúng (một công cụ mẫu dùng `std::option::unwrap_or`, build tái lập); FB-6 hết; test so với kỳ vọng độc lập; 0 intrinsic mới.
2. **`str::as_bytes` + Text/số/định dạng bằng Grit** — điều kiện: so sánh với Rust trên ≥ 1000 đầu vào ngẫu nhiên mỗi hàm (find/trim/parse/pow…), biên (rỗng, UTF-8 nhiều byte, tràn); đột biến lô nhỏ cho hàm quyết định (parse); 1 intrinsic TCB.
3. **Intrinsic Vec (7) + `Cap<In>`, `Cap<Fs>::write`** — điều kiện: mỗi intrinsic có mẫu `fail`/`pass`, so sánh ba nguồn (mô hình, thông dịch, LLVM) ở dev VÀ release-o2 nếu đã hỗ trợ; abort đúng loại; bảng TCB + IR Guard `RUNTIME` cập nhật; đột biến Guard-pre/post cho hàm mới.
4. **Arena chia sẻ (ii)** — điều kiện: kịch bản `arena_shared` + 20 000 chương trình 0 âm tính giả; tắt bản sửa ⇒ bắt được; 6 công cụ dogfood dựng lại cho ĐẦU RA GIỐNG BYTE; `docs/MUTANT_ARGUMENTS.md` đã được Giang duyệt. (Đặt SAU 1–3 vì chỉ thay chữ ký, nhưng TRƯỚC 5 vì map cần nó.)
5. **`HashMap` (+ `Hash`/`Eq`)** — điều kiện: `wordfreq` đầu ra giống byte; so sánh với Rust HashMap trên ≥ 1500 chương trình/đầu vào ngẫu nhiên; đo tốc độ/bộ nhớ ghi vào DOGFOOD.md; không rò vô hạn (đỉnh bộ nhớ đo).
6. **`BTreeMap` (Vec đã sắp)** — điều kiện tương tự (5).
7. **Toán tử `?`** CHỈ SAU khi Giang duyệt ký hiệu: điều kiện: mã lỗi mới ≥ 3 fail + ≥ 3 pass; spec; bộ sinh có `?`; M5 không đổi MIR ngoài `match`+`return`.
8. **(Để sau, chỉ nếu công cụ thật đòi) Drop thật (iv).**
Mỗi bước 3–6 đụng TCB ⇒ ghi cột "người duyệt" = `CHỜ GIANG`; không bước nào tự đổi cột đó.

### Câu hỏi chờ Giang
Q83: chọn hướng (ii) Arena chia sẻ (đề xuất) hay (i)/(iv)? Q84: chấp nhận gói Rig `std` làm nơi chứa thư viện viết bằng Grit (ngoài prelude)? Q85: ký hiệu và ngữ nghĩa của `?` như mục c (thêm token mới). Q86: thứ tự mục f.

## ADR-039 — ĐÓNG BĂNG giao diện Obligation IR (`gt-oblig::ir`) cho Phase 2 (2026-10-14; theo lệnh Giang mục 3; điều kiện #7 GRIT_PLAN §7)
Cập nhật ADR-025 §1. Đây là ADR chốt dạng ỔN ĐỊNH của IR nghĩa vụ — "khớp nối" sang Phase 2 (SMT 8.A, kernel kiểm chứng 8.B, unsafe có bằng chứng 8.C). **Trạng thái trung thực: thiết kế đã thử TRÊN GIẤY với ba nghĩa vụ của Phase 2 và đã mở rộng IR theo cách CHỈ THÊM; CHƯA được kiểm với bộ giải thuộc loại khác (SMT).** Hiện có hai bộ giải cùng cắm vào một trait (khoảng + zone `ZoneProver`, vét cạn `ExhaustiveProver`) — chứng cứ trait cắm được cho hai bộ giải CÙNG miền số nguyên bậc nhất, KHÔNG phải chứng minh cho SMT (đệ quy lượng từ, mảng, bộ nhớ).

### 1. Cấu trúc dữ liệu đóng băng (tên và nghĩa; mọi thay đổi theo §3)
- `Term` (biểu thức số nguyên TOÁN HỌC, không quấn vòng): `Int(I256)`, `Var(VarId)`, `Add/Sub/Mul(Term,Term)`, `Neg(Term)`, và (THÊM, §4) `Uf(tên, [Term])` — ứng dụng hàm KHÔNG diễn giải (ví dụ `size_of`, `ptr_add`, `len`).
- `Prop`: `True`, `False`, `Le/Lt/Eq/Ne(Term,Term)`, `And([Prop])`, `Or([Prop])`, `Not(Prop)`, `Atom(VarId)` (nguyên tử logic không diễn giải, tên ở `Obligation::atoms`), và (THÊM, §4) `Forall(Binder, Prop)`, `Exists(Binder, Prop)` (lượng từ CÓ BIÊN trên một biến nguyên), `Pred(tên, [Term])` (vị từ không diễn giải).
- `Binder { var: VarId, lo: Term, hi: Term, hi_inclusive: bool }`: biến `var` chạy trên `lo ≤ var < hi` (hoặc `≤ hi` khi `hi_inclusive`); `var` là biến mới, không trùng `VarDecl` nào trong `Obligation`.
- `Obligation { id, kind, body, block, stmt, span, vars: [VarDecl{id,name,ty}], atoms: [(VarId,tên)], goal: Prop, hyps: [Prop], runtime: Checkability }`; `Var(v)` luôn là GIÁ TRỊ của `v` tại ĐIỂM nghĩa vụ (goal và hyps cùng điểm). `ObKind` là `#[non_exhaustive]` (đã vậy), nay `Term`/`Prop` cũng `#[non_exhaustive]`.
- Trả lời bộ giải: `Verdict::{Proved(Cert), Refuted{witness, everywhere}, Unknown}`; `Cert(String)` (chứng chỉ mờ — kernel 8.B cần định dạng có cấu trúc; xem §5).
- **Trait bộ giải:** `trait Prover { fn name(&self)->&'static str; fn prove(&mut self, ob:&Obligation, budget:&mut Budget)->Verdict; }`. Hợp đồng: (1) **fail-closed**: nút/cấu trúc lạ (kể cả biến thể mới của `Term`/`Prop` mà bộ giải không hiểu) ⇒ `Unknown`, KHÔNG BAO GIỜ `Proved`; (2) `Proved` ⇒ goal đúng với MỌI gán thoả hyps (đúng kể cả hyps mâu thuẫn); (3) `Refuted` ⇒ có gán thoả hyps mà goal sai (`everywhere`: sai với MỌI gán thoả hyps); (4) không đọc đồng hồ/ngẫu nhiên.
- **Giới hạn tài nguyên theo BƯỚC (D20):** `Budget { steps: u64 }`, `spend(n)` trừ bước; hết ⇒ bộ giải trả `Unknown`. Không có giới hạn theo giây. Quy tắc: mọi bộ giải mới phải tiêu `Budget` cho mọi vòng lặp không biên (đếm bước ⇒ kết quả tất định).
- **Tất định (D20/D9):** `Obligation::id = "<khoá thân>#<thứ tự trong thân theo RPO>"` (không phụ thuộc băm/`HashMap`); thứ tự nghĩa vụ = thứ tự duyệt thân; cấu trúc dữ liệu dùng `BTreeMap`/`Vec` (không `HashMap` lặp); cùng nguồn ⇒ cùng byte JSON (test `json_is_stable_and_escaped`, thêm test tái lập hai lần ở `ir_freeze.rs`).

### 2. Tuần tự hoá (JSON) và quy tắc tương thích
- Báo cáo mức đầu (`remaining_checks_json`) có `"schema":1` (`SCHEMA_VERSION`), `Obligation::to_json` là một đối tượng mỗi nghĩa vụ.
- **QUY TẮC TƯƠNG THÍCH (giống schema chẩn đoán, ADR đã duyệt): cùng `schema` chỉ được THÊM khoá; đổi tên/xoá/đổi kiểu một khoá ⇒ tăng `schema`.** Bên tiêu thụ PHẢI bỏ qua khoá lạ. Khoá mới luôn được nối vào CUỐI đối tượng (nhờ vậy văn bản cũ trừ dấu `}` cuối là TIỀN TỐ của văn bản mới — có test).
- Hiện trạng và điểm yếu đã tìm thấy khi viết ADR: `goal` và `hyps` được tuần tự hoá thành CHUỖI văn bản (`to_text`), không có cấu trúc ⇒ bên tiêu thụ phải phân tích lại văn bản (dễ sai, không đóng băng được). **Sửa theo cách chỉ-thêm:** thêm khoá `"goal_ast"` và `"hyps_ast"` (cây có cấu trúc, tất định: `{"op":"le","l":…,"r":…}`, `{"op":"forall","var":…,"lo":…,"hi":…,"hi_incl":…,"body":…}`, `{"op":"pred","name":…,"args":[…]}`, …) nối vào cuối; giữ `"goal"`/`"hyps"` (văn bản) cho người đọc. Từ nay `*_ast` là dạng ĐÓNG BĂNG; văn bản chỉ để hiển thị (không hứa ổn định).
- `ObKind` mới: thêm tên mới vào `name()`; bên tiêu thụ coi tên lạ là "loại chưa biết" (không lỗi).

### 3. Quy tắc thay đổi sau đóng băng
Được phép (không tăng `schema`): thêm biến thể `ObKind`, thêm biến thể `Term`/`Prop` (`#[non_exhaustive]`; bộ giải cũ ⇒ `Unknown`), thêm khoá JSON vào cuối, thêm trường vào `Obligation`/`Verdict` với giá trị mặc định (struct dựng bằng `Obligation { … }` chỉ trong crate `gt-oblig`; nơi khác qua hàm dựng — xem việc đề xuất cuối). Phải tăng `schema`: đổi nghĩa `Var`, đổi cách `id`, đổi kiểu/xoá khoá, đổi ngữ nghĩa `Verdict`.

### 4. BÀI TẬP TRÊN GIẤY: ba nghĩa vụ điển hình của Phase 2 có biểu diễn được không?
Quy ước: `ℤ` toán học, `v1…` là `Var`.
**(a) Bất biến vòng lặp có lượng từ với/tồn tại trên khoảng chỉ số.** Ví dụ `⋈ ∀ j ∈ 0..i : a[j] ≤ a[j+1]` (đã sắp phần đầu) và `∃ j ∈ 0..n : a[j] == x` (đã tìm thấy).
- *IR TRƯỚC khi sửa:* KHÔNG biểu diễn được: không có lượng từ, không có `a[j]` (không có mảng/hàm). Hiện M7 không biểu diễn được biểu thức hợp đồng có lượng từ nên thay bằng nguyên tử mờ (`unrep_atom` ⇒ `Atom`), nghĩa vụ giữ lại kiểm lúc chạy.
- *Mở rộng chỉ-thêm:* `Prop::Forall(Binder{var:j, lo:Int 0, hi:Var i, hi_inclusive:false}, Le(Uf("select",[Var a, Var j]), Uf("select",[Var a, Add(Var j,Int 1)])))`, `Prop::Exists(Binder{var:j, lo:0, hi:Var n, false}, Eq(Uf("select",[Var a, Var j]), Var x))`. Với `a` là `Var` đại diện giá trị mảng/lát và `select` là hàm không diễn giải (SMT sẽ gán lý thuyết mảng cho `select`/`store`). Mỗi lần vào đầu vòng nghĩa vụ "bất biến khởi tạo" và "bảo toàn" dùng cùng cấu trúc.
- *Chỗ Phase 2 cần thêm:* lý thuyết MẢNG (`select/store`) thay cho `Uf` mờ; chiến lược khởi tạo lượng từ (E-matching hoặc khai triển có biên theo `hi - lo ≤ K` — vì khoảng chỉ số có biên tường minh, khai triển đầy đủ khi `K` nhỏ là đúng); kernel cần luật cho `Forall`/`Exists` có biên.
**(b) Điều kiện hợp lệ con trỏ/khoảng bộ nhớ cho `Vec::push`.** Hợp đồng: sau khi `len < cap`, ghi tại `ptr + len*size_of(T)` hợp lệ; khi `len == cap`, khối mới `bytes = ncap*size_of(T)` không tràn, cấp từ Arena hợp lệ, và `memcpy len*size` không vượt cả hai khối.
- *IR TRƯỚC:* KHÔNG biểu diễn được (không con trỏ, không "hợp lệ").
- *Mở rộng chỉ-thêm:* vị từ không diễn giải `Pred("valid_write",[ptr, off, nbytes])`, `Pred("valid_range",[ptr, nbytes])`, `Pred("aligned",[ptr, align])`, `Pred("disjoint",[p1,n1,p2,n2])` và hàm không diễn giải `Uf("size_of_T",[])`, `Uf("ptr_add",[p, off])`. Nghĩa vụ: `hyps = [ Le(Var len, Var cap), Pred("valid_range",[Var ptr, Mul(Var cap, size)]), Lt(Var len, Var cap) ]`, `goal = Pred("valid_write",[Var ptr, Mul(Var len, size), size])`. Nhánh tăng: `hyps = [Eq(Var len, Var cap), Eq(Var ncap, max(4, 2*cap)) (mã hoá bằng Or/Le), …]`, `goal = And([Le(Mul(Var ncap,size), Int MAX) , Pred("disjoint",[ptr,len*size,newp,ncap*size]) , …])`.
- *Chỗ Phase 2 cần thêm:* mô hình bộ nhớ/quyền kiểu separation logic (ADR 8.C) — `Pred` hiện chỉ là tên mờ; cần lý thuyết con trỏ/vùng nhớ và quy tắc khung (frame); `I256` đủ cho `usize·size`, nhưng lý thuyết bit-vector cần cho bao quanh.
**(c) Quan hệ hai độ dài `i < xs.len()` kèm giả thiết.** Ví dụ: `i < ys.len()` và giả thiết `xs.len() == ys.len()`, `0 ≤ i`, `i < xs.len()`.
- *IR hiện tại BIỂU DIỄN ĐƯỢC KHÔNG CẦN SỬA:* `vars = [i, lx, ly]` (độ dài là biến nguyên có kiểu `usize`), `goal = Lt(Var i, Var ly)`, `hyps = [Le(Int 0, Var i), Lt(Var i, Var lx), Eq(Var lx, Var ly)]`. Đây chính là dạng M7 đang dùng cho `Index`/`SliceRange`; bộ giải khoảng+zone chứng minh được (đẳng thức hai biến là quan hệ zone).
- *Chỗ Phase 2 cần thêm:* không gì (đây là lý thuyết số nguyên tuyến tính; SMT chỉ làm tổng quát hơn: nhiều hơn hai biến, không bị giới hạn ≤ 4 biến/zone).
**Kết luận bài tập:** (c) đã đủ; (a) và (b) cần mở rộng — đã làm theo cách CHỈ THÊM: `Term::Uf`, `Prop::{Forall, Exists, Pred}`, `Binder`, khoá JSON `goal_ast`/`hyps_ast`. Hai bộ giải hiện có KHÔNG hiểu các nút mới ⇒ trả `Unknown` (fail-closed) — có test (một nghĩa vụ chứa `Forall`/`Pred` mà `ZoneProver` hay `ExhaustiveProver` trả `Proved` là LỖI NGHIÊM TRỌNG). M7 (`analysis.rs`) vẫn chưa SINH các nút mới (Phase 2 mới sinh); chỉ giao diện sẵn sàng.

### 5. Phase 2 sẽ cần thêm gì (không làm bây giờ, ghi để khỏi quên)
(1) `Cert` có cấu trúc (chứng chỉ Farkas/LRAT/DRAT thay chuỗi mờ) cho kernel 8.B; (2) lý thuyết mảng, bit-vector (quấn vòng/ép kiểu hiện được mã hoá bằng khoảng trong goal), con trỏ/vùng nhớ; (3) unsat core / lõi giả thiết để báo cáo; (4) giao thức nhiều bộ giải đối chứng chéo (Z3 + cvc5 phải đồng ý — 8.A) ở tầng ngoài `Prover`; (5) hàm dựng `Obligation::new(...)` để thêm trường mà không vỡ nơi khác (hiện 4 nơi dựng bằng literal: `analysis.rs`, `prover.rs` test, `tests/provers.rs`, `tests/interval_prover_edge.rs`).

### 6. Việc cài đặt đi kèm (cùng commit với đóng băng)
Mở rộng `ir.rs` + cập nhật mọi `match` (mới ⇒ `Unknown`/không biểu diễn được), `to_json` thêm `goal_ast`/`hyps_ast`, test `crates/gt-oblig/tests/ir_freeze.rs`: (i) ba nghĩa vụ bài tập dựng bằng IR và tuần tự hoá; (ii) tái lập hai lần; (iii) văn bản cũ là tiền tố của văn bản mới; (iv) hai bộ giải trả `Unknown` cho nút mới (và `Proved` đúng cho ca (c)); (v) bộ giải tiêu `Budget` tất định.

#### ADR-036 §9 — bằng chứng cho `release-o2` (Q82) — 2026-10-15
Điều kiện Giang (mục 1 lệnh 2026-10-14) đã chạy ở ĐÚNG cấu hình `--profile=release-o2` (danh sách trắng `mem2reg,sroa,early-cse` + Guard-post + `TargetMachine` O2, CPU generic, không FMA):
- **1794 chương trình khác nhau, 0 bất đồng hành vi** (14 lô, rc=0 cả 14 lần đầu; 3988 s ≈ 66 phút): gtv mặc định 500, term 100, elem 150, text 150, f64 150, bit-ops 414, abort-targeted index/divrem/pre 60 mỗi loại (2440 lượt), bits-3way 150; seed mới (≥ 130000), kết quả ở `docs/RELEASE_O2_DIFF_RESULTS.jsonl`. Bộ mặc định của gt-driver ở O2: 108 test đạt, 0 đỏ.
- **Bẫy abort + float ở O2** (`release_traps`: 14 loại abort, 24 bộ ba FMA/đổi thứ tự, hằng gập, NaN/±0/∞/dưới chuẩn): 4/4 đạt; `release_guard` (7 lỗi chèn `post:*`, báo cáo check còn lại giống dev, hai băm IR): 4/4 đạt.
- **Độ nhạy đỏ ở O2:** `GRITC_FAULT=post:{drop-abort,fma,fast-math,nsw}` làm `tiny_fixed_batch` đỏ; thêm `instcombine` vào danh sách pass làm nó đỏ; không lỗi chèn ⇒ xanh (kiểm chứng).
- **Tái lập (`release_policy::builds_are_reproducible_for_every_profile`):** SHA-256 exe giống nhau qua hai lần build cùng chỗ, thư mục khác, và sau khi xoá sạch thư mục dựng, cho dev/release/release-o2 × (chương trình đơn, dự án nhiều tệp `examples/sortlines`).
- **Hiệu năng (BENCHMARK.md mục C, 9 lần xen kẽ, đầu ra giống nhau):** release-o2 so với dev (trung vị): fib ×1,31; wc ×2,22; json ×1,40; sha256 ×3,33; sortlines ×2,41; stats ×2,31.
**Quyết định ghi nhận (theo điều kiện của Giang "đạt thì gọi release là hỗ trợ"):** `release` và `release-o2` được ghi trong help và tài liệu là **hỗ trợ — có bằng chứng THỰC NGHIỆM dev≡release, KHÔNG phải chứng minh**; **mặc định vẫn là `dev`**; `--checks=proven` bị từ chối cùng chúng. **Chưa kiểm:** GT_FULL8 ở release/release-o2; chương trình ngoài bộ sinh và 6 công cụ; hệ điều hành ngoài Windows; backend O2 đưa tối ưu MÁY vào TCB (ngoài tầm nhìn Guard-post — chỉ còn bằng chứng hành vi). Muốn đổi `release` thành O2 mặc định hay gỡ `release` (O0 backend) là quyết định riêng của Giang.

#### ADR-039 — ghi nhận cài đặt (2026-10-15)
Đã cài: `Term::Uf`, `Prop::{Forall, Exists, Pred}`, `Binder`, `#[non_exhaustive]` cho `Term`/`Prop`, khoá JSON `goal_ast`/`hyps_ast` (nối vào CUỐI); mọi `match` của `gt-oblig` xử lý nút mới theo hướng fail-closed (không biểu diễn được / `Maybe` / khoảng tuỳ ý / bỏ qua giả thiết). Test `crates/gt-oblig/tests/ir_freeze.rs` (7 test): ba bài tập giấy, tiền tố JSON cũ, nút mới không bao giờ `Proved`, nút lạ không bị coi như hằng khi miền nhỏ, ngân sách.
**LỖI THẬT tìm thấy khi viết test (đã sửa):** `ExhaustiveProver` coi kết quả "không đánh giá được" (`None`) của mục tiêu là VI PHẠM ⇒ trả `Refuted { everywhere: true }` (và coi giả thiết `None` là sai ⇒ có thể `Proved` vì "giả thiết không thoả") — sai về soundness, nhưng chỉ lộ với nút mà Phase 1 không sinh (nút lạ hoặc tràn `I256`). Nay: có điểm không đánh giá được ⇒ `Unknown`. Đột biến tay 6 mẫu (đánh giá nút lạ như hằng/đúng/chết) đều bị bắt (3 mẫu đầu sống sót cho tới khi thêm test miền nhỏ — bài học: miền 64 bit làm vét cạn luôn `Unknown` và che lỗi).
**Chưa kiểm:** các nhánh `return None` mới trong `analysis.rs` (`subst_term`, `subst_prop_k`, `canon_*`) không với tới được từ chương trình Phase 1 (không có nút mới) nên không có test đột biến; bộ giải thuộc loại khác (SMT) vẫn là thiết kế trên giấy.

## ADR-040 — Q87: khớp mẫu qua tham chiếu (default binding modes, quy tắc HẸP) (2026-10-15; Giang ỦY QUYỀN, KIẾN TRÚC SƯ DUYỆT; ADR viết TRƯỚC code)
Nguồn: lệnh Giang 2026-10-15 (Q87); lý do: `⊐ <T: Ord> Ord for Option<T>` không viết được (F.2: E0301 trên `&Option<T>`, hoặc E0407 khi lấy ra khỏi mượn). KHÔNG thêm cú pháp, từ khoá, hay dạng pattern mới.

### Quy tắc
Chỉ áp dụng ở `⌥` (nơi duy nhất `Checker::pat` được gọi; `≔`/tham số/`⟳` không có pattern phá cấu trúc).
1. Pattern **phá cấu trúc** = biến thể (`P`, `P(..)`), struct (`P { .. }`), tuple (`(..)`). Khi pattern phá cấu trúc được khớp với giá trị kiểu `&U` (chung) hoặc `&!U` (duy nhất) và đang ở chế độ THƯỜNG: pattern khớp với `U` qua `*giá_trị`, và CHẾ ĐỘ chuyển sang `ref(m)` (`m` = chung/duy nhất theo kiểu tham chiếu).
2. Ở chế độ `ref(m)` mọi biến được bind (tên đơn, trường viết tắt `P { x }`, `P { x: y }`) có kiểu `&V` (m chung) hoặc `&!V` (m duy nhất), `V` = kiểu của trường tại vị trí đó, là THAM CHIẾU TỚI chính vị trí đó (không sao chép/không move).
3. Chế độ chỉ có MỘT tầng: ở chế độ `ref(m)`, một pattern phá cấu trúc gặp trường có kiểu tham chiếu ⇒ **E0301** (thông báo: tham chiếu lồng phải khớp bằng cách bind tên rồi `⌥` lại). Không đẩy qua nhiều tầng, không đoán. Tên đơn ở trường kiểu tham chiếu bind `&&V`/`&!&V` (nhất quán quy tắc 2).
4. Pattern **hằng** (literal, khoảng) trên `&U`: KHÔNG đổi — vẫn E0301 (kiểu pattern `U` không khớp `&U`); không tương tác ngầm. Pattern `_`, `..` và tên đơn ở chế độ THƯỜNG không đổi (tên đơn bind chính tham chiếu).
5. Không có `ref`/`ref mut`, không có pattern tham chiếu tường minh (không có ở ngữ pháp).
6. Một `⌥` có thể trộn các nhánh: mỗi nhánh có chế độ riêng ở gốc (quyết định theo kiểu của giá trị, không theo nhánh khác).

### Tương tác
- **gt-types**: `pat()` ghi `pat_modes: NodeId của pattern phá cấu trúc gốc → m` (bool duy nhất) vào `TypesOutput`; khai báo biến dùng kiểu `&V`/`&!V`. XPat trả về là của `U` (không đổi cấu trúc) ⇒ **vét cạn E0305 không đổi** (một giá trị `&U` vét cạn đúng khi các nhánh vét cạn `U`).
- **M5 (hạ MIR)**: `test_pat` nhận chỗ `*scrut` (`Place::project(Deref)`) tại nút có chế độ; mỗi bind ở chế độ ref phát `local ← Rvalue::Ref(borrow mới, m, place_con)` (qua `new_borrow`, region mới như `&x` thường); bind vẫn chỉ phát SAU khi cả pattern khớp. Place là `(*scrut) as V . f`: dạng Deref→Downcast→Field đã có sẵn ở phương thức autoref/`self.f`.
- **M6**: không đổi luật. Khoản vay phát sinh đúng như `&(*r).f`/`&!(*r).f` viết tay: region mới ràng `'bind ⊆ 'r` qua Deref (luật reborrow hiện có), biến bind giữ khoản vay sống tới lần dùng cuối (NLL); ghi đè giá trị gốc khi biến bind còn dùng ⇒ E0402/E0403 như thường; bind `&!` rồi dùng giá trị gốc ⇒ E0403; move một phần qua tham chiếu vẫn E0407 (không bind theo giá trị ở chế độ ref nên chỉ có lối tham chiếu). Hai biến bind `&!` của hai TRƯỜNG khác nhau không xung đột (place rời nhau).
- **Soundness**: lowering ra đúng các câu lệnh M6 đã kiểm cho chương trình viết tay `&(*r).f` ⇒ M6 là thẩm phán; thay đổi của checker chỉ làm CHẤP NHẬN thêm chương trình mà tương đương chương trình viết tay đã được M6 chấp nhận (một dạng đường nhanh cú pháp), không thêm lối bỏ qua luật. Rủi ro thật: hạ MIR sai (chỗ bind trỏ nhầm trường, sai loại khoản vay, thiếu khoản vay) ⇒ chương trình sai được chấp nhận ⇒ phải bắt bằng oracle động M6 (kịch bản bind rồi ghi đè gốc; bind `&!` rồi dùng gốc; bind rồi reset Arena) + đột biến hạ MIR.
- **Grammar/gt-fmt**: không đổi (không cú pháp mới). **IR/codegen**: không đổi về thiết kế; Guard/gt-llvm thấy `Ref` + Deref/Downcast/Field quen thuộc; cần test đối chiếu thông dịch ≡ LLVM (bộ sinh lô so sánh mở rộng).
- **Chưa làm (cố ý)**: `ref`/`ref mut`; khớp hằng qua tham chiếu; đẩy nhiều tầng; pattern tham chiếu tường minh.

### Phụ lục ADR-040 (2026-10-15, lúc cài đặt; theo lệnh Giang bước 2)
- **Không có bảng `pat_modes`**: gt-types và hạ MIR cùng suy chế độ từ KIỂU của chỗ khớp (pattern phá cấu trúc + kiểu `&U`/`&!U` + chưa ở chế độ tham chiếu) — một quy tắc, hai chỗ cài (`Checker::pat`/`destructures`, `matching.rs::test_pat`). Hệ quả: TypesOutput không đổi; rủi ro hai chỗ lệch nhau được chặn bởi đối chiếu độc lập `ref_pattern_real.rs` (khoản vay của MIR sinh từ mẫu ≡ MIR vá tay / `&(*r).f` viết tay).
- **(a) Guard**: ngôn ngữ KHÔNG có guard ở nhánh `⌥` (`Arm { pattern, body }`), nên không có chỗ nào ngoài thân nhánh để biến bind sống; mọi biến bind sống trong thân nhánh như biến thường (NLL quyết đời sống).
- **(b) Tuple**: `(a, b)` trên `&(A, B)` ⇒ khớp qua tham chiếu, `a: &A`, `b: &B`. `(a, b)` trên `(&A, &B)` (tuple theo giá trị của các tham chiếu) ⇒ khớp tuple theo giá trị, `a: &A` (CHÍNH tham chiếu, không `&&A`). Test: `q87_tuple_ref_vs_tuple_of_refs`.
- **(c) `_` và tên trần trên `&U`**: không đổi (`_` bỏ qua; tên trần bind chính tham chiếu). Test: `q87_bare_name_and_wildcard`.
- **Vét cạn**: `match_expr` đổi kiểu scrutinee thành `U` khi có nhánh phá cấu trúc trên `&U`/`&!U` (nhánh `_`/tên trần phủ mọi giá trị nên không phụ thuộc). Lỗi E0305 hiển thị kiểu `U` (không `&U`).
- **Phát hiện khi cài**: bind `&!` rồi ĐỌC trường khác của gốc là hợp lệ khi bind đã chết (NLL), đúng; còn đọc CÙNG vùng khi bind còn dùng ⇒ E0403; ghi ⇒ E0406; reborrow `&!*p` ⇒ E0402; reset Arena ⇒ E0405; thoát hàm ⇒ E0404; move ⇒ E0407 (8 mẫu fail trong corpus).

## ADR-041 — `⌥` trên `u128`: miền không mô hình hoá; literal không bao giờ bị kẹp (2026-10-17; FB-14, lệnh Giang)
- **Vấn đề (lỗi thật, đạt tới được từ Grit):** `Pat::Range(i128, i128)` không biểu diễn được giá trị `u128` > `i128::MAX`. Literal lớn bị KẸP về `i128::MAX` (hoặc cận bị coi là "không giới hạn" khi không đọc được), miền `u128` bị cắt ở `i128::MAX` ⇒ `⌥` chỉ phủ `0..=2·10^38` được coi là vét cạn, chạy ra `abort: unreachable`.
- **Quyết định:** (1) mọi cận/literal không biểu diễn CHÍNH XÁC trong `i128` ⇒ pattern thành `Opaque` (không phủ gì); không bao giờ kẹp, không bao giờ coi cận không đọc được là mở; `v - 1` tràn ⇒ `Opaque`. Literal ngoài phạm vi kiểu vẫn là lỗi (E0301 cho > `u128::MAX`, E0601 ở M7 cho ngoài phạm vi kiểu đích). (2) `u128` KHÔNG có miền hữu hạn trong `all_ctors` (như `str`/số thực): chỉ nhánh `_`/tên mới vét cạn ⇒ E0305 kèm gợi ý. (3) `i128` giữ miền chính xác (biên `-2^127` biểu diễn được, `signed_value`).
- **Đánh đổi:** `⌥` `u128` bằng các khoảng kín phủ trọn miền (vd `0..=5, 6..`) NAY bị E0305; thêm `_`. Chọn số học chính xác 128 bit (thiên vị lật bit) KHÔNG làm vì không rẻ và `u128` hiếm khi khớp theo khoảng.
- **Bằng chứng:** `crates/gt-types/tests/match_int128.rs` (test đỏ commit trước, xanh sau), corpus `fail/E0305_u128_range_not_exhaustive`, `pass/u128_i128_match_exact`.

## ADR-042 — Gọi qua GIÁ TRỊ HÀM trong M6: bảo thủ vì kiểu hàm không mang region (2026-10-18; R2a, lệnh Giang)
- **Câu hỏi:** `Ty::Fn` không mang region (ADR-019/020) ⇒ khi gọi `f(&a, &b)` qua biến/tham số kiểu hàm, M6 liên hệ vùng của đối số và kết quả thế nào?
- **Hiện trạng (đã ĐO, không phải suy ra):** `regions.rs::call` với `Callee::Value` không có `RegionSig` ⇒ `mapped = false` ⇒ đường BẢO THỦ: mọi region của đối số (và của chính giá trị hàm) outlive lẫn nhau và outlive mọi region của đích. Kết quả có thể mượn từ MỌI đối số; `&!` đối số không thể chồng nhau.
- **Thực nghiệm:** 12 chương trình tay (`crates/gt-borrowck/tests/fn_value_regions.rs`): dangling qua `idr`/`pick`, `apply(idr, &y)`, `two(&!x,&!x)`, `mix(&x,&!x)`, reset Arena khi kết quả còn sống — M6 từ chối ĐÚNG MÃ cả qua giá trị hàm (E0404, E0402, E0403, E0405). Đối chứng: ca đúng đơn giản vẫn qua. Oracle động, kịch bản mới `fn_value_call` (`progen::calls_via_value`): 3980 chương trình, 1989 chấp nhận+sạch, 1904 oracle thấy vi phạm, 0 âm tính giả; dương tính giả 87 trong kịch bản (31 do `pick2` qua giá trị, còn lại cùng các nguyên nhân KHÔNG-ĐẦY-ĐỦ đã biết của `calls`). Làm LỎNG đường bảo thủ (`Callee::Value ⇒ mapped`) thì bộ sinh TỰ bắt 160 âm tính giả — kiểm bằng cách tắt bản sửa.
- **Quyết định:** giữ đường bảo thủ (sound, không complete). Không từ chối kiểu hàm có tham chiếu. Ca đúng cần `RegionSig` chính xác (`pick2` qua giá trị) bị từ chối oan (E0404) — chấp nhận, ghi KNOWN_LIMITATIONS.
- **Hệ quả:** thêm region vào `Ty::Fn` (để M6 chính xác qua giá trị) là việc Phase 2.
## ADR-C01 — M6 qua giá trị hàm: đường BẢO THỦ, không đổi ngữ nghĩa mượn (2026-10-21; Seed 1.0 S1.i, nhánh gallant-darwin)
**Bối cảnh.** `Ty::Fn` không mang region (RegionSig chỉ có ở khai báo hàm). Lời gọi qua giá trị (`f ≔ id; r ≔ f(&x)`) không biết chữ ký vùng của callee. **Quyết định.** Giữ đường sẵn có của `gt-borrowck/src/regions.rs::call` cho `Callee::Value`: mọi region của đối số (và của chính giá trị hàm) outlive lẫn nhau và outlive mọi region của đích, tức kết quả coi như mượn từ MỌI đối số. Không từ chối kiểu hàm có tham chiếu (giữ khả năng biểu đạt) và không đổi quy tắc mượn. **Hệ quả.** Có thể từ chối chương trình mà M6 chính xác hơn sẽ chấp nhận (dương tính giả có chủ đích; oracle phân loại riêng là "gọi qua GIÁ TRỊ hàm"); KHÔNG có âm tính giả. Khoá bằng kịch bản `fn_value_ref` của `progen` (tắt tính bảo thủ ⇒ oracle tự bắt), 4 mẫu fail + 3 mẫu pass. Mã lỗi: dùng lại E0404/E0405/E0402/E0403.
## ADR-C02 — hàm có `⊳` dùng làm giá trị ⇒ E0901 (2026-10-21; Seed 1.0 S1.ii, FB-C6)
**Bối cảnh.** `⊳` chỉ được chứng minh/kiểm tại lời gọi TRỰC TIẾP (`Callee::Fn`); qua giá trị hàm không có điểm gọi ⇒ `⊳` bị bỏ qua (intrinsic: UB native). **Quyết định.** `gt-oblig` từ chối (E0901, mã sẵn có) mọi chỗ một hàm có `⊳` xuất hiện như GIÁ TRỊ (`Const::FnItem` ngoài vị trí callee trực tiếp). Cách né: bọc trong hàm không có `⊳` tự kiểm điều kiện rồi gọi hàm gốc trực tiếp. **Hệ quả.** Giảm khả năng biểu đạt (không truyền được hàm có `⊳` làm đối số); không có âm tính giả; không đổi mã lỗi, không đổi `--checks`. Thay thế cho phương án "kiểm `⊳` lúc chạy trong thân callee" (đòi đổi hạ MIR/codegen/TCB).

## ADR-C03 — R6: `Vec`/`Text` giữ `&'a Arena` CHIA SẺ (ADR-038 hướng (ii); 2026-10-21; Seed 1.0 S2, nhánh gallant-darwin)
**Bối cảnh.** `Vec<'a,T>` giữ `&!'a Arena` độc quyền ⇒ mỗi Vec/Text một Arena; không dựng được bảng băm hay nhiều Vec chung bộ nhớ (chặn K3 `kvstore`, ADR-038 §a). **Quyết định.** Đổi trường `arena` và chữ ký `Vec::new`, `Text::new`, `Text::from_utf8` từ `&!'a Arena` sang `&'a Arena`. Hạ thành (codegen, thông dịch, gt-rt) KHÔNG đổi (cùng biểu diễn con trỏ); `Arena::alloc(&self)` vốn đã là `&self`; `Arena::reset(&!self)` vẫn bị M6 chặn khi còn Vec/Text sống (khoản vay chung vẫn sống). Không đổi luật mượn. **Kiểm chứng.** (1) Oracle động của `gt-borrowck` được mở rộng: mô hình `Vec` trên Arena + kịch bản `arena_vec` (785 chương trình / 20 000: 352 chấp nhận+sạch, 426 oracle thấy vi phạm; mọi cột độ phủ ≥ ngưỡng). (2) Lỗ hổng M6 TÌM THẤY khi làm (FB-C9, đã tồn tại TRƯỚC R6): `s ≔ v.as_slice(); ar.reset(); s[0]` được chấp nhận vì `&'b Vec<'a,T>` không buộc `'a: 'b` (ràng buộc WF) — sửa trong `gt-borrowck/src/regions.rs` (region bên trong kiểu được mượn outlive khoản vay); oracle TỰ bắt khi tắt bản sửa (`#1241 ArenaEscape`). (3) Corpus: 3 mẫu fail E0405 + 4 mẫu pass mới; 3 mẫu fail cũ (hai Vec/Text cùng Arena, `alloc` khi Vec sống) chuyển thành pass có chủ đích. **Hệ quả.** `Vec<Vec<T>>` vẫn không có (E0318: Vec cần drop). TCB: đổi chữ ký 3 intrinsic (không thêm intrinsic mới); dòng TCB không đổi trạng thái.

## ADR-C04 — Seed 1.0: danh sách ĐÓNG BĂNG và Obligation IR schema 1 (2026-10-23; Seed 1.0 S8, nhánh gallant-darwin)
**Bối cảnh.** GRIT_PLAN §7 #7 đòi một ADR tuyên bố giao diện Obligation IR ổn định; #8 đòi schema JSON chẩn đoán đóng băng và LSP. **Quyết định.** (1) `docs/spec/FREEZE.md` là danh sách DUY NHẤT những gì Seed 1.0 đóng băng (cú pháp/ký hiệu, ngữ nghĩa lõi, mã chẩn đoán, JSON chẩn đoán schema 1, mã thoát, giao diện `gritc lsp`, chữ ký thư viện chuẩn, danh sách intrinsic TCB, `rig.toml`/`rig.lock`, dựng tái lập) và những gì KHÔNG (API crate `gt-*`, chi tiết pass, hiệu năng, hồ sơ `release*`, Windows). (2) **Obligation IR schema 1** (`gt-oblig/src/ir.rs`, `SCHEMA_VERSION = 1`, id nghĩa vụ tất định, tuần tự hoá JSON) được coi là ổn định cho Phase 2: chỉ THÊM trường; đổi nghĩa/xoá/đổi tên ⇒ tăng `SCHEMA_VERSION` + ADR mới + cập nhật `crates/gt-oblig/tests/ir_freeze.rs` (test khoá hình dạng). (3) Một mục đóng băng chỉ đổi bằng ADR mới + tăng phiên bản + `CHANGELOG.md` + cập nhật test khoá. **Không đóng băng** thứ không có test khoá. **Giới hạn nói thẳng:** đóng băng là cam kết GIAO DIỆN, không phải tuyên bố đúng đắn; Windows chưa kiểm ⇒ không có cam kết trên Windows.

## ADR-C05 — các quyết định fail-closed của S7 (2026-10-23; FB-C19…C27)
**Quyết định** (mỗi cái có test ĐỎ trước, mục `FB-C…` ở `docs/FIELD_BUGS.md`): (a) `⊳`/`⊲` của thành viên trait/impl được gọi qua tham số kiểu (`Callee::TraitMethod`) ⇒ E0901 (không có điểm gọi cụ thể để chứng minh/kiểm; cách né: gọi trên kiểu cụ thể hoặc để thân tự kiểm) — FB-C25, mã sẵn có, không thêm mã mới. (b) thứ tự khởi tạo `■` theo bao đóng BẮC CẦU của đồ thị gọi/giá trị hàm; vòng phụ thuộc ⇒ `Unsupported` (mã 3, không chạy) — FB-C21. (c) ordering của `Atomic` là local bị `&!` ⇒ E0503 (không truy ngược được về biến thể viết thẳng) — FB-C22. (d) kiểm biên của lát/chỉ số được PHÁT LẠI theo trạng thái lúc dùng khi biểu thức đứng giữa có thể đổi gốc (`recheck_place`) — FB-C20. (e) `==`/`≠` trên biến suy diễn chưa giải được kiểm lại sau khi giải kiểu (D4/E0303 và tập kiểu so bằng được) — FB-C19. (f) IR Guard: địa chỉ của MỌI khai báo ngoài (trừ `llvm.*`) chỉ làm đích gọi trực tiếp — FB-C27. **Đánh đổi:** (a) từ chối một số chương trình hợp lệ (trait có `⊳` dùng qua generic); (b) từ chối vòng phụ thuộc giả (hàm chỉ NHẮC tới `g`).

## ADR-C06 — giữ thiết kế HashMap theo bằng chứng capstone K3 (2026-11-12)
**Trạng thái: quyết định đánh giá G2.5; không đổi ngữ nghĩa hay mã.** K3 `kvstore` là đầu vào quyết định: giải pháp `capstone/solutions/kvstore/src/main.gt` có 234 dòng và dùng đúng **một Arena do caller tạo**; HashMap cùng các Vec tạm dùng Arena đó. Không chạm ngưỡng dừng >3 caller arenas; K3 viết được gọn bằng API hiện có.

**Quyết định:** giữ `std::HashMap` viết bằng Grit trong `lib/std/src/std.gt`; cấu trúc thực tế là địa chỉ mở dò tuyến tính với `slots` và `ents`, không phải phương án chaining trong bản nháp ADR-038. Hash cố định, ổn định; entry append-only giữa các lần rebuild, remove đánh dấu dead, rebuild loại entry dead và tái lập chỉ số; duyệt `entry_at` theo thứ tự chèn. Không chuyển HashMap vào TCB, không thêm intrinsic, không thêm `BTreeMap` cho Phase 1.

**Bằng chứng và giới hạn:** `CAPSTONE_LOG.md` ghi K3 khớp bản Rust trên 20/20 ca và ca lớn 99.000 lệnh; capstone tổng thể báo 8/8 (dev/release-o2), nền Linux, chưa Windows. `STD2_TEST_RESULTS.jsonl` ghi 35 seed (32 random + 3 edge) ở mỗi profile dev/release/release-o2 cho các hàng HashMap; G2.1 codegen có thêm 43 seed (40 random + 3 edge) ở dev/release-o2 cho std. Đây **không** phải ≥1.500 đầu vào HashMap riêng như ngưỡng nghiên cứu ADR-038 cũ, và không thay thế kiểm memory-safety/TCB; giữ giới hạn này công khai. Mốc hiệu năng wordfreq lịch sử khoảng ×4–4,8 Rust chưa được chứng minh cải thiện bởi ADR này.

## ADR-C07 — Quyết định "Arena chia sẻ HOÃN" bị THAY THẾ bởi ADR-C03 (2026-11-17; ghi theo lệnh kiến trúc sư P0.d)
**Bối cảnh.** Ghi chép Windows cũ (OPEN_QUESTIONS/ADR-038: "Arena chia sẻ hoãn", `Vec` giữ `&!Arena` độc quyền) bị dòng Linux thay bằng ADR-C03: `Vec<'a,T>`/`Text<'a>` giữ `&'a Arena` chia sẻ (đã hợp nhất ở `c3ba7de`; kiểm bằng `lib/core/prelude.gt`). **Quyết định.** ADR-C03 là bản hiện hành; mọi tài liệu còn nói "hoãn"/"độc quyền" là lỗi thời (đã sửa GLOSSARY/READINESS). **Việc còn lại** không phải thiết kế mà là BẰNG CHỨNG soundness của một dạng mutability bên trong (điều kiện cứng #9): đối chiếu từng điều kiện R6 và bổ sung theo test-trước (RUNLIST P1.c); dòng TCB H1–H6 ở trạng thái CÓ ĐIỀU KIỆN tới khi đủ.

## ADR-C08 — Phụ lục ADR-C03/C07: soundness của Arena chia sẻ (2026-11-17; G2.1.c; điều kiện cứng #9)
Trả lời từng câu của điều kiện R6, KÈM bằng chứng chạy được (bảng đầy đủ ở `docs/HISTORY.md` mục G2.1.c). **Nói thẳng: đây là đọc mã + đo, KHÔNG phải chứng minh hình thức.**
1. **`push` cấp phát qua `&'a Arena`.** `Vec::push(&!self, x)` khi `len == cap` gọi `gritrt_arena_alloc(h, bytes, align)` với `h` là TAY CẦM SỐ lấy từ `&'a Arena` chung; `alloc` luôn trả khối MỚI (bump) rồi `memcpy`, khối cũ KHÔNG bị giải phóng cho tới `reset`. Nên hai Vec (hay Vec và `Arena::alloc`) cùng Arena KHÔNG chồng lấn: hồ sơ `dev` kiểm động `arena_overlap` (không tắt được, R4); `shared_arena_diff` 5 loại × 32 chương trình × {dev, release-o2}: 320/320 khớp mô hình Rust.
2. **`reset` cần `&!` nên mọi Vec/lát sống chặn `reset`.** Vec giữ khoản vay CHUNG `&'a Arena` trong trường; `Arena::reset(&!self)` xung đột với khoản vay chung còn dùng về sau ⇒ E0405. Lát `v.as_slice()` là khoản vay CON của `v` và (từ FB-C9) region bên trong kiểu `Vec<'a,T>` outlive khoản vay ⇒ `reset` khi lát còn sống bị E0405. Bằng chứng: 7 mẫu fail E0405 + 1 E0404 + 1 E0403 + 2 mẫu pass mới (`tests/fail/*_sa_*`, `tests/pass/sa_*`) cộng các mẫu có sẵn `E0405_vec_*`/`E0405_text_*`, oracle động 0 âm tính giả.
3. **`T: 'a` (dữ liệu trong Vec không sống ngắn hơn Vec).** KHÔNG có cú pháp ràng buộc `T: 'a` tường minh; được thi hành gián tiếp: `push(&!self, x: T)` làm region của `x` chảy vào kiểu của `v` (bất biến dưới `&!`) và mọi region trong kiểu của local sống tới lần dùng cuối của local. Chứng minh bằng thí nghiệm: `E0404_sa_vec_holds_ref_to_dead_local` (đẩy `&x` của local chết sớm vào Vec sống lâu hơn ⇒ E0404). Giới hạn: lập luận dựa trên NLL của M6, không có bộ kiểm WF riêng cho struct generic.
4. **`Arena` KHÔNG nằm trong `Lang::interior_mutable`; vì sao đúng.** `interior_mutable` (Cell, Mutex, Atomic) đánh dấu kiểu mà `&T` cho GHI vào dữ liệu CÓ region (nên `&'x Cell<&'y U>` phải bất biến theo `'y`). `Arena` không có tham số kiểu/region và không để lộ nội dung đọc/ghi được qua `&Arena`: `alloc(&self, v)` chỉ trả tham chiếu tới vùng MỚI, rời mọi vùng khác; mọi ghi vào nội dung Vec đi qua `&!Vec`. Vì vậy không có đường "ghi qua `&Arena` vào tham chiếu mà người khác đang thấy". Phần dữ liệu `v: T` mang region đi VÀO arena được bảo vệ bởi ràng buộc WF của FB-C9 (`&'r &'l X` đòi `'l: 'r`) — đối chứng dương: đột biến `MNoWf` bị bộ sinh TỰ bắt (xem MUTANT_ARGUMENTS cập nhật G2.1.c).
5. **Điều kiện mở lại:** thêm luật ĐỎ mới của M6 ⇒ cập nhật A.1 + `probe_diff`; thêm kiểu có `Drop` chứa Arena; đổi chữ ký `Vec/Text/Arena` ⇒ lặp bảng điều kiện R6.

## ADR-C09 — Ngưỡng bằng chứng của `std::HashMap` (2026-11-17; lệnh kiến trúc sư P1.d; điều chỉnh có chủ đích so với ADR-038 mục 5)
**Bối cảnh.** ADR-038 mục 5 (bản dự thảo Windows) viết điều kiện `HashMap`: "so sánh với Rust HashMap trên ≥ 1500 chương trình/đầu vào ngẫu nhiên". Kiến trúc sư quyết (2026-11-17): con số 1500 là ngưỡng TOÀN CỤC dev ≡ release-o2 của ADR-036/Q77, KHÔNG phải ngưỡng riêng của HashMap. **ĐÂY LÀ ĐIỀU CHỈNH CÓ CHỦ ĐÍCH: ADR-038 viết khác.** **Quyết định.** Ngưỡng của HashMap: mỗi hàm API (`new`, `insert` kể cả ghi đè, `get`, `contains_key`, `remove`, `len`, `entry_count`/`entry_at`) xuất hiện trong ≥ 30 chương trình ba nguồn (mô hình Rust ≡ exe LLVM; thông dịch MIR không mô phỏng Arena nên không có cột thông dịch, cùng quy ước `std2_lib`) + ca va chạm băm cố ý + K3 20/20. **Bằng chứng (đo 2026-11-17):** `std2_lib` (35 chương trình/hàm × {dev, release, release-o2}, 0 lỗi; `docs/STD2_TEST_RESULTS.jsonl`); `hashmap_collide` MỚI: mọi khoá cùng một giá trị băm (`Hash::hash` hằng), 32 chương trình × mỗi hàm × {dev, release, release-o2}, 0 bất đồng (`docs/HASHMAP_COLLIDE_RESULTS.jsonl`); K3 `kvstore` 20/20 ở dev và release-o2 trên Windows (`tools/capstone_check.sh`, lời giải CÓ SẴN, không author lại). **Chưa kiểm:** không đạt và KHÔNG tuyên bố ≥1500 chương trình riêng cho HashMap; chưa benchmark cải thiện `wordfreq` so với bản sort (G2.5); `HashMap` thứ tự duyệt phụ thuộc chèn/bảng, không tất định theo khoá.

## ADR-C11 — Bản ghi trỏ cho Q83–Q86 của ADR-038 (2026-11-19; GÓI 4 S1.e; KHÔNG có nội dung quyết định mới)
**Mục đích.** `STATUS.md` chỉ có một dòng "ADR-038 duyệt theo từng bước (Q83–Q86, Q85 hoãn)". ADR này chỉ TRỎ tới nơi quyết định thực sự được ghi; không bịa nội dung. Câu hỏi gốc: ADR-038 mục "Câu hỏi chờ Giang".
- **Q83 — hướng Arena chia sẻ ((ii) so với (i)/(iv)):** quyết định thực hiện hướng (ii): `Vec`/`Text` giữ `&'a Arena` chia sẻ. Bản ghi: **ADR-C03** (R6), **ADR-C07** (thay quyết định "hoãn"), **ADR-C08** (phụ lục soundness, điều kiện cứng #9), cùng `docs/SHARED_ARENA_DIFF_RESULTS.jsonl`. Người duyệt: dòng "Đã QUYẾT" ở HANDOFF (không có chữ ký riêng cho Q83 ngoài đó).
- **Q84 — gói Rig `std` làm nơi chứa thư viện viết bằng Grit (ngoài prelude):** đã thực hiện (`lib/std`, `docs/STD_REFERENCE.md` sinh bằng `tools/gen_docs.py`); bản ghi thực hiện ở `docs/HISTORY.md` mục "Gói `std` (lib/std) — bước (i) Q84/Q86". **Không có ADR riêng cho chính quyết định Q84** (không có bản ghi chi tiết).
- **Q85 — ký hiệu và ngữ nghĩa `?`:** HOÃN. Bản ghi duy nhất: nhật ký capstone (`docs/CAPSTONE_LOG.md` mục 9: "`?` và phân rã tuple … KHÔNG cần … không làm trong Seed 1.0 (quyết định, không ADR)") và `STATUS.md` mục b (không có toán tử `?`). **Không có ADR chi tiết.**
- **Q86 — thứ tự thực hiện (mục f của ADR-038):** thực hiện theo từng bước ghi ở `docs/HISTORY.md` ("Bước (i)…(v) lệnh ADR-032" và mục `std`) và `docs/HISTORY.md`. **Không có ADR riêng.**
- **Liên quan HashMap (điều kiện ADR-038 mục 5):** ADR-C06 (giữ thiết kế theo capstone K3) và **ADR-C09** (ngưỡng bằng chứng `HashMap`, điều chỉnh có chủ đích so với ADR-038).

## ADR-C12 — `spawn` và hiệu ứng `detach`: đo bán kính, CHƯA ÁP DỤNG (2026-11-19; GÓI 8 S2.a)
**Quyết định của kiến trúc sư (GÓI 8):** hàm gọi `spawn` (trực tiếp, qua generic, qua hàm khác) PHẢI khai `detach`; hiệu ứng lan truyền; `main` cũng phải khai. **Trạng thái: CHƯA ÁP DỤNG** — phép đo S2.a cho thấy điều kiện chuyển phương án ngược.
**Đo (đã chạy `git grep`):** `spawn(` xuất hiện ở 46 tệp ngoài tài liệu (24 trong `tests/`, 14 trong `crates/` — chuỗi chương trình nhúng trong test Rust, 4 trong `audit/`, 2 trong `tools/`, 1 trong `runtime/`, 1 `GRIT_PLAN.md`) và 16 tài liệu (khối ```grit được `doc_test` chạy). Tổng ≈ 62 tệp; số tệp thật cần đổi CHƯA đo bằng cách chạy từng chương trình.
**Chặn chính (không phải số tệp):** mã người dùng KHÔNG thể khai `{detach}`: `gritc check` cho `E1002 hiệu ứng poly/detach chỉ dùng được trong lib/core hoặc prelude` (thí nghiệm `ƒ w(n: u64) ! {detach} { … }`). Siết theo quyết định đòi hỏi phép đổi ngữ nghĩa thứ hai (cho phép `detach` trong mã người dùng, thay đổi E1002 và `docs/spec`). Đây là ca "không đổi được mà không đổi ngữ nghĩa khác" của S2.a ⇒ DỪNG, KHÔNG sửa `gt-effects`.
**Hành vi hiện tại (đo):** hàm `! ∅` gọi `spawn` vẫn XANH; prelude khai `spawn<A: Send>(f: ƒ(A) ! {detach}, a: A) ! {detach}` (`lib/core/prelude.gt:15`); `docs/TCB_INTRINSICS.md:39` ghi `detach (chỉ prelude)`; semantics M8: hiệu ứng = worker trừ `lock`. Ba nguồn vẫn mâu thuẫn.
**Việc kế (cần quyết định của Giang):** (a) cho phép `{detach}` trong mã người dùng (đổi E1002 + spec) rồi siết như đã quyết; hoặc (b) phương án ngược: sửa prelude và `TCB_INTRINSICS` cho khớp hành vi hiện tại (hiệu ứng `spawn` = hiệu ứng worker), vì sửa prelude là đổi hợp đồng TCB nên cần duyệt riêng. KHÔNG làm trong GÓI 8.

**QUYẾT ĐỊNH (kiến trúc sư, GÓI 10, 2026-11-20; Giang đã nhắn "tiếp tục" = ủy quyền, THU HỒI ĐƯỢC): phương án (b) CHO TÀI LIỆU.** Đồng bộ TÀI LIỆU theo hành vi hiện tại; KHÔNG sửa prelude (mã sản phẩm, đóng băng). Hiệu ứng hiệu dụng của `spawn` = hiệu ứng của worker (trừ `lock(*)`); chú thích `{detach}` trong chữ ký prelude hiện KHÔNG được thi hành; hàm khai `! ∅` vẫn có thể tạo luồng (`! ∅` KHÔNG có nghĩa "không có luồng"). Đã sửa: `TCB_INTRINSICS.md` (dòng `spawn`), `docs/spec/semantics.md` §18, `SAFETY_CLAIMS.md` §3, `AI_GUIDE.md` (mục 10.11), `AI_PITFALLS.md`, `KNOWN_LIMITATIONS.md`. Test KHOÁ hành vi: `tests/fail/E0801_spawn_worker_mem_in_empty.gt`, `tests/pass/E0801_ok_spawn_effect_is_worker_effect.gt` (đã chạy tay bằng `gritc 1.0.0-rc6 check`: đúng phán quyết; chạy qua bộ corpus của cargo **CHƯA KIỂM**, preflight đỏ). Chú thích prelude không khớp hành vi ⇒ `docs/NEXT_PRODUCT_BATCH.md`; đường siết (cho phép khai `{detach}` ở mã người dùng, E1002 hiện chặn) cần ADR riêng, làm TRƯỚC kênh có kiểu.

## ADR-C13 — `declassify` không có `Cap<Secret>`: DUYỆT CHO EDITION 2 (2026-11-23; trước đó HOÃN; GÓI 8 S3)
**Vấn đề (audit 01 F3):** `declassify` trên `Secret` trong hàm `! ∅` không có `Cap<Secret>` trong chữ ký chỉ cho cảnh báo S201, trong khi D28 nói dùng năng lực cần `Cap` trong chữ ký.
**Đề xuất:** TÁCH hai việc: (1) rò rỉ bí mật (S1xx/S2xx) GIỮ VÀNG theo luật gốc của Giang, KHÔNG đổi mức của bất kỳ S1xx/S2xx nào; (2) dùng năng lực mà không có `Cap` là lỗi KIỂU ⇒ ĐỎ (E0310 hoặc mã phù hợp).
**Bán kính (đo thô bằng `git grep`, chưa chạy từng chương trình):** từ `declassify` xuất hiện ở 27 tệp (13 tài liệu, 6 `tests/`, 3 `crates/`, 3 `audit/`, 1 `lib/`, 1 `GRIT_PLAN.md`). Số chương trình thật bị đổi phán quyết CHƯA đo. **Trạng thái: KHÔNG XONG** (không viết test-trước, không sửa mã); ghi `docs/KNOWN_LIMITATIONS.md`/`PENDING_GIANG` ở phiên sau.
**QUYẾT ĐỊNH (kiến trúc sư, GÓI 10, 2026-11-20): HOÃN.** Lý do: (1) đổi hành vi theo hướng TỪ CHỐI chương trình từng được chấp nhận (thay đổi phá vỡ); (2) mã lỗi đã đóng băng; (3) bán kính mới ước bằng `grep` (27 tệp), chưa đo bằng chạy thật. Đưa vào `docs/NEXT_PRODUCT_BATCH.md` và nhóm A của `docs/PHASE2_PLAN.md` (cạnh xoá Secret có bảo đảm). Giữ nguyên câu trong `SAFETY_CLAIMS.md`: `declassify` không có `Cap<Secret>` hiện chỉ cho cảnh báo vàng S201.

## ADR-C14 — Mượn hai pha cho autoref và reborrow ngầm của đối số (2026-11-21; GÓI 12; lệnh Giang "hoàn thiện Giai đoạn 1, đọc Rust để làm theo triết lý Grit")
**Bối cảnh:** đo 15 idiom mà Rust NLL chấp nhận: gt-borrowck chấp nhận 14; lỗ duy nhất là mượn hai pha — `s.adv(s.pos)` (phương thức `&!self`) và `step(st, st.pos + 1)` (`st: &!St`) bị E0403; nhật ký capstone/apps ghi E0403 ×2 vì đúng lý do này (AI_PITFALLS #5). rustc cho phép hai pha với autoref và với reborrow ngầm của đối số (`AllowTwoPhase::Yes`).
**Nguyên nhân:** không phải borrowck mà là bước hạ MIR LỆCH đặc tả §3a ("autoref tạo SAU đối số"): đối số dạng chỗ chép (`s.pos`) được đọc ở lệnh `Call`, khi `&!s` đã sống; reborrow ngầm `&!*st` được tạo ngay ở đối số thứ nhất, trước khi đọc `st.pos`.
**Quyết định:** (1) với `&self`/`&!self`, mọi đối số dạng chỗ-Copy được chụp vào tạm TRƯỚC autoref (đúng §3a, giá trị y hệt); (2) ở điểm ép kiểu, reborrow ngầm của một BIẾN CỤC BỘ TRẦN `r: &!T` được tạo SAU các đối số đứng sau nếu chúng đều chỉ-đọc (`is_read_only`): con trỏ thu được y hệt vì đối số sau không ghi được `r`; mọi khoản mượn vẫn cùng sống ở lời gọi nên xung đột thật vẫn bị M6 bắt.
**Khác Rust (chặt hơn ở chỗ này, lỏng hơn ở chỗ kia, đều sound):** Rust từ chối `s.adv(bump(&!s))` vì Rust tạo autoref TRƯỚC đối số; Grit đã quy định autoref SAU đối số từ 2026-10-06 (§3a) nên chương trình đó hợp lệ và an toàn trong Grit. `step(st, other(st))` (đối số sau mượn `&!` lại) vẫn E0402 như Rust.
**Bằng chứng:** `tests/pass/two_phase_borrow_args.gt` (ĐỎ 3×E0403 trước, XANH sau, chạy được bằng thông dịch); `tests/fail/E0403_method_arg_keeps_shared_ref.gt`, `tests/fail/E0402_call_arg_reborrows_unique_again.gt` giữ ĐỎ; oracle động borrowck 6/6 (20 000 chương trình), `kills` 25/25, `soundness` 10/10; snapshot chẩn đoán E04xx chỉ THÊM 2 dòng. **CHƯA:** bộ sinh của oracle chưa sinh dạng gọi phương thức có đối số đọc người nhận (luật bộ sinh: việc kế).

## ADR-C15 — Ép unsize `&[T; N]` → `&[T]` (2026-11-21; GÓI 12; cùng lệnh)
**Bối cảnh:** truyền mảng vào hàm nhận lát (`sum(&a)` với `sum(xs: &[u32])`) bị E0301 "cần `&[u32]`, gặp `&[u32; 2]`"; người viết phải gõ `&a[0usize..N]` (SEED_LIMITATIONS). Rust ép ngầm (unsize coercion).
**Quyết định:** ở điểm ép kiểu của MỘT NÚT BIỂU THỨC (đối số, phần tử, trường struct, giá trị gán, `⏎`, `≔` có chú thích): `&[T; N]` → `&[T]`, `&![T; N]` → `&![T]` hoặc `&[T]`; KHÔNG BAO GIỜ thêm quyền ghi (`&[T; N]` ↛ `&![T]`); kiểu phần tử phải hợp nhất. Không ép ở đuôi khối thân hàm (nút khối, không phải biểu thức): ở đó vẫn E0301, viết `⏎ a;`. M4 ghi bảng `TypesOutput::unsize`; M5 hạ thành ĐÚNG dạng của `&(*e)[0..]` (Len, `assert_range`, mượn `Subslice`), nên M6/M7 và backend LLVM xử lý như lát con người dùng viết — không có đường hạ mới ở codegen.
**Không đổi D1:** đây không phải ép kiểu SỐ; mọi ép số vẫn bị cấm.
**Bằng chứng:** `tests/pass/array_to_slice_coercion.gt` (5 ngữ cảnh, chạy bằng thông dịch ra 19 đúng tay tính); `tests/fail/E0301_shared_array_to_unique_slice.gt`, `E0301_array_to_slice_elem_mismatch.gt`, `E0406_unsized_slice_alive_while_array_written.gt` (lát từ ép vẫn là khoản mượn của mảng). **CHƯA KIỂM:** chạy nhị phân LLVM (máy GÓI 12 không có LLVM 20; dạng MIR trùng với `&a[0..]` đã có test LLVM).

## ADR-C16 — Quan hệ của phép chia/dư trong bộ chứng minh M7/M8 (2026-11-21; GÓI 12; cùng lệnh)
**Bối cảnh:** E0702 là lỗi gặp nhiều nhất khi viết Grit (×11 trong nhật ký capstone/apps). Đo: đếm chữ số (`x ← x / 10`), chia đôi (`x ← x / 2`) và Euclid (`gcd(b, a % b)`) đều ĐỎ, phải viết "nhiên liệu". Bộ phân tích chỉ giữ KHOẢNG của `/`, `%`, không giữ quan hệ với toán hạng.
**Quyết định (không đổi Obligation IR đã đóng băng — ADR-039; không tạo kiểm mới, chỉ thu hẹp):** sau `t := a / b` hoặc `t := a % b` (giá trị toán học, chia cắt về 0; đường chia 0/tràn đã abort), giả định các bất đẳng thức ĐÚNG: với `a ≥ 0`, `b ≥ 1` (theo khoảng tại điểm đó): `a / b ≤ a`, `a % b ≤ a`, `a % b < b`; thêm `a ≥ 1`, `b ≥ 2`: `a / b < a`. Khi đích chính là toán hạng (`x ← x / k` hạ thẳng vào `x`): phép zone mới `shift_upper` (`x_mới ≤ x_cũ + c`: dịch cận trên, bỏ cận dưới; giữ bao đóng). Biến tạm giữ kết quả `/`/`%` nhận chỗ zone CHỈ khi còn ngân sách sau mọi biến có tên (không đẩy biến người dùng ra). `a < 0` có thể ⇒ không giả định gì (`-3 / 2 = -1 > -3`).
**Bằng chứng:** `tests/pass/loop_and_recursion_by_division.gt` (ĐỎ 3 lỗi trước, XANH sau; chạy ra 21 đúng tay tính); 5 mẫu `tests/fail/E0702_*` (chia 1, kẹt ở 0, số âm, đệ quy không giảm, âm rồi trừ) giữ ĐỎ; oracle `zone::shift_upper_is_sound_on_all_small_valuations` (mọi nghiệm nhỏ, > 10 000 trường hợp, kiểm cả bao đóng); bộ sinh `loopgen` thêm bước `/` và `%`; oracle dừng `term_oracle` (1 500 chương trình chạy thật): 305 chấp nhận đều dừng, 0 âm tính giả, 37 chương trình có chia được chấp nhận (ngưỡng ≥ 20 mới); toàn bộ gt-oblig 21 bộ đạt, golden số check còn lại KHÔNG đổi. **Đột biến (tay, 2):** bỏ `a ≥ 1` ở nhánh chặt ⇒ bị `E0702_loop_halving_stuck_at_zero` giết; bỏ `a ≥ 0` ⇒ SỐNG qua corpus cũ ⇒ thêm `E0702_loop_halving_negative_then_decrement` (vòng thật sự vô hạn −3 → −2 → −2), kiểm: XANH dưới đột biến, ĐỎ với mã đúng. **Đột biến tự động (`tools/mut.py`, 27):** lượt đầu 17 giết / 9 sống / 1 không biên dịch; 8 con sống ở nhánh đích ≠ toán hạng (một con UNSOUND thật: `%` khẳng định `a % b < a`) ⇒ thêm `tests/pass/loop_division_through_temporary.gt`, `tests/fail/E0702_loop_rem_through_temporary_no_decrease.gt`, `E0702_loop_halving_through_temporary_stuck_at_zero.gt` ⇒ cả 8 bị giết; còn `zone.rs` `if self.empty` → `false` sống: TƯƠNG ĐƯƠNG (khi rỗng `get` trả hằng và mọi phép kiểm cờ trước). Tự động 27/29 ≥ một nửa.

## ADR-C17 — `std::Slab`: kho đối tượng sống lâu có tay cầm thế hệ (2026-11-22; GÓI 12 phần 3; lệnh Giang "đánh giá của Gemini về quản lý bộ nhớ: chỗ nào dùng được thì làm")
**Bối cảnh (đo trong mã):** Arena là bump allocator (`gritrt_arena_alloc`, khối 1 MiB), chỉ giải phóng cả khối khi Arena chết; borrowck đã cấm dùng sau khi Arena chết. Chương trình sống lâu thêm/xoá đối tượng liên tục (phiên, thực thể, nút đồ thị) không có chỗ tái dùng bộ nhớ của từng phần tử: `Vec` chỉ lớn lên; `std::HashMap::remove` có sẵn và tái dùng dung lượng nhưng khoá phải băm được và không cho tay cầm ổn định. GRIT_PLAN §4.0(a) xếp pool/slab vào Phase 2 "khi cần"; đây là chỗ cần.
**Quyết định:** thêm `std::Slab<'a, T: Copy>` thuần Grit (KHÔNG intrinsic mới, KHÔNG đổi TCB, KHÔNG cú pháp mới), theo mẫu `MemoryPool` của Zig và `slotmap` của Rust: `insert → SlabKey {idx, gen}`, `get/contains/set/remove`; ô bị xoá tăng thế hệ (`+%`) và vào danh sách trống LIFO, `insert` lấy ô trống TRƯỚC khi cấp ô mới ⇒ `capacity()` = số sống tối đa từng có. Khoá cũ sau khi ô được tái dùng ⇒ `None`/`false` (không đọc nhầm đối tượng khác). Đồ thị/cây sống lâu dùng `SlabKey` làm "con trỏ" ⇒ không cần RC/Perceus, không đụng borrowck.
**Giới hạn (cố ý):** `T: Copy` (cùng lý do `Vec` không-Copy là E0318: `Drop` người dùng chưa được hạ — ADR-C18); ô nằm trong Arena nên Arena chỉ trả bộ nhớ khi chết; thế hệ `u64` quấn sau 2^64 lần xoá cùng một ô (thực tế không đạt).
**Bằng chứng:** oracle `crates/gt-driver/tests/std_slab.rs` (40 chương trình × 120 thao tác ngẫu nhiên, gồm đọc/xoá bằng khoá cũ; đi qua `check` M4–M9 rồi thông dịch MIR; so với mô hình Rust độc lập; khẳng định `capacity == đỉnh sống`): ĐỎ trước (E0201 `Slab` chưa định nghĩa), XANH sau. **Đột biến (tay, 2):** bỏ tăng thế hệ ở `remove` ⇒ oracle ĐỎ; bỏ tái dùng ô trống ở `insert` ⇒ oracle ĐỎ. `docs/STD_REFERENCE.md` sinh lại, `docs_lock` đạt; băm gói `std` trong 8 `rig.lock` cập nhật (băm gói không phụ thuộc đường dẫn; tính bằng `rig lock` trên bản sao). **CHƯA KIỂM:** exe LLVM (máy không có LLVM 20); cổng đầy đủ.

## ADR-C18 — `GlobalAlloc` + hạ `Drop` người dùng (2026-11-22; GÓI 12 phần 3; Giang DUYỆT 2026-11-22 "duyệt, làm đi"; bước 1 ĐÃ LÀM — xem cuối mục)
**Lỗ hổng đo được:** GRIT_PLAN §4.0(a) (dòng 124–140) và D26 đòi `GlobalAlloc` ngay Phase 1; prelude KHÔNG có (`git grep GlobalAlloc lib/` rỗng). `Drop` người dùng có lang item (`#lang(drop)`) nhưng bị bỏ qua lúc chạy ⇒ `Vec<T>`/`HashMap` với `T` cần drop bị E0318.
**Phản biện đề xuất "RAII/Drop là đủ" (Gemini):** trong Grit hiện tại `Drop` một mình KHÔNG giải phóng gì: mọi bộ nhớ của người dùng nằm trong Arena (bump, không có `free` từng ô). `Drop` chỉ có ích khi đi cùng một allocator trả được từng khối (`GlobalAlloc`) hoặc tài nguyên ngoài bộ nhớ (tệp, khoá).
**Thứ tự đề xuất (mỗi bước một gói, test-trước):** (1) drop elaboration ở M5 (cờ drop, drop ở mọi lối ra kể cả `?`/abort-không-unwind), corpus E2E + oracle "mỗi giá trị drop đúng một lần"; (2) intrinsic `gritrt_heap_alloc/free` với HỢP ĐỒNG TCB trước (`docs/TCB_INTRINSICS.md`), bảng IR Guard, kiểu sở hữu `Owned<T>` có `Drop` gọi `free`, đi qua `Cap<Alloc>`; (3) container tổng quát theo allocator. Phase 2 (8.I thời gian thực) mới tính pool cố định kích thước ở runtime.
**Không làm ở đây vì:** mỗi bước đổi TCB hoặc ngữ nghĩa ⇒ cần quyết định Giang + hợp đồng TCB (AGENTS.md); bước (2) chỉ kiểm được bằng LLVM (máy GÓI 12 không có). **Không chọn:** GC (GRIT_PLAN cấm), RC/Perceus (thêm đếm tham chiếu vào TCB, mâu thuẫn mô hình Arena + borrowck; Slab đã giải quyết ca đồ thị sống lâu).

**BƯỚC 1 — ĐÃ LÀM (2026-11-22, GÓI 12 phần 4): `Drop` người dùng chạy thật, ở cả thông dịch và exe LLVM.**
- **M4 (`gt-types/validate.rs`):** bỏ lệnh cấm `⊐ Drop for` ngoài lib/core; thay bằng luật hẹp (E0313): kiểu là struct/enum CÙNG tệp, không
  tham số KIỂU (vùng được) ⇒ instance của `drop` luôn là instance gốc có sẵn trong bảng instance (IR Guard không cần đổi); không `Copy`;
  `drop` `! ∅`, không hợp đồng. Impl hợp lệ ghi vào `TypeDb::user_drops` — CHỈ các mục ở đây được glue gọi (`Buf`/`Guard` của prelude thì không).
- **Glue (`TypeDb::drop_glue`, MỘT nguồn sự thật):** cây `Glue` cho kiểu cụ thể: `drop` của chính kiểu rồi trường theo thứ tự khai báo /
  biến thể đang có / phần tử mảng. Kiểu lang đục chứa Drop người dùng ⇒ `Err` (E0318 ở M5; lỗi nội bộ nếu chỉ lộ ra ở instance).
- **M5 — elaboration (`gt-dataflow/src/elaborate.rs`, chạy NGAY sau hạ MIR, TRƯỚC M6):** dùng đúng move path/MaybeInit/MaybeUninit của M6:
  bỏ drop của chỗ chắc chắn đã move, cờ drop (local `bool` cập nhật tại MỌI điểm phân tích đổi bit) cho chỗ tuỳ đường, drop MỞ theo trường
  khi move một phần (enum: đọc thẻ rồi rẽ). Thân hợp đồng không drop tham số (bản sao bit) và không được move chúng (E0407). `Body::drops_elaborated`
  bắt buộc: backend gặp glue có `drop` trên thân chưa elaboration ⇒ lỗi nội bộ.
- **M6:** đọc `Discriminant` là đọc NÔNG (thẻ không đổi khi move/mượn một trường); `⌥` của người dùng vẫn có `FakeRead` sâu. Drop vốn đã là
  một lần dùng trong liveness ⇒ dropck như Rust (mẫu `E0403_drop_uses_its_borrow_at_scope_end`); elaboration bỏ drop của giá trị đã move nên
  `drop_borrow_released_after_move` XANH (trước đó ĐỎ giả).
- **M8 (`gt-term`):** cạnh GIÁN TIẾP từ mỗi `Drop` tới các `drop` trong glue (đồ thị instance: theo kiểu đã thế; đồ thị bảo thủ: tới mọi `drop`
  người dùng) ⇒ đệ quy qua drop ⇒ E0703 (trước khi sửa: XANH — chương trình không dừng được chấp nhận; hai mẫu `E0703_recursion_through_drop*`).
- **Backend:** thông dịch (`Interp::drop_place`) và LLVM (`drop_glue_at`: gọi `drop` với con trỏ chỗ, GEP trường, `switch` theo thẻ, vòng IR cho mảng).
- **Bằng chứng:** `crates/gt-driver/tests/user_drop.rs` (ĐỎ trước: E0313; XANH sau) — 15 ca, mỗi ca chạy bằng thông dịch VÀ exe LLVM, so dãy
  drop mã hoá thứ tự; 15 mẫu corpus mới (E0313 ×5, E0318, E0403, E0407 ×2, E0703 ×2, pass ×4). Oracle ngẫu nhiên (`user_drop.rs`): 60
  chương trình sinh ngẫu nhiên × 2 backend so với mô hình phạm vi độc lập. Đột biến TỰ ĐỘNG `elaborate.rs`: 107 chạy được, cuối 70 giết /
  25 sống đều tương đương có lập luận / 12 không biên dịch (`docs/MUT_DROP_ELAB_GOI12.md`). Hồi quy bắt trước commit: tuple lồng 100 tầng
  bị E0318 giả (giới hạn độ sâu glue) ⇒ glue rỗng khi không có `drop` người dùng nào + giới hạn 1024.
- **Còn lại (bước 2–3):** `GlobalAlloc` (intrinsic + hợp đồng TCB) và `Owned<T>`; container chứa phần tử có Drop; Drop cho kiểu generic theo kiểu.

**BƯỚC 2 — THIẾT KẾ (2026-11-23, GÓI 12 phần 5; lệnh Giang "tiếp đi"): `Owned<T>` + `gritrt_heap_alloc/free`.** Hợp đồng TCB viết TRƯỚC: `docs/TCB_INTRINSICS.md` mục B5.
- **Kiểu:** `#lang(owned) ▢ Owned<T> { ptr: *μ T }` — giống `Box` của Rust: `new(&Cap<Alloc>, v) ! {mem}` (D26: mọi cấp phát truy được tới capability),
  `get(&self) → &T`, `get_mut(&!self) → &!T`, `into_inner(self) → T`; drop = glue của `T` rồi trả khối. Literal/`⊐ Copy` ngoài lib/core ⇒ E0313.
- **Không đệ quy qua `Owned` (E0301):** đệ quy qua `Owned` cần hàm glue NGOÀI DÒNG (đệ quy lúc chạy) — symbol mới mà IR Guard không có trong bảng
  instance ⇒ phải đổi Guard (TCB). Bước này giữ glue hữu hạn, trải tại chỗ. Cấu trúc liên kết dùng `std::Slab` (tay cầm).
- **Vì sao không phải `GlobalAlloc` dạng trait/allocator tham số:** Grit chưa có trait object/generic allocator ở intrinsic; `Owned` đi qua `Cap<Alloc>`
  đã đủ thoả D26 và giữ TCB ở hai hàm runtime. Container dùng heap (bước 3) xây trên cùng hai hàm này.
- **Đã làm (2026-11-23):** prelude `#lang(owned)`; M4: literal/`Copy` ⇒ E0313, đệ quy qua Owned ⇒ E0301, thêm luật `Arena::alloc` của kiểu cụ thể có
  Drop/`Owned` ⇒ E0318 (Arena không chạy destructor — lỗ ngữ nghĩa phát hiện khi làm bước này, có từ bước 1); glue `Glue::Free`; thông dịch (khối =
  ô trong kho khung 0, trả = đánh dấu chết ⇒ dùng-sau-trả/trả-hai-lần là `Bug`) và LLVM (`gritrt_heap_alloc/free`, lớp IR Guard E0401); runtime có sổ
  khối sống ở dev + `GRITRT_HEAP_REPORT`. Bằng chứng: `docs/TCB_INTRINSICS.md` cuối mục B5.

## ADR-P2-00 — MỞ Giai đoạn 2 theo lệnh Giang (2026-11-23)
**Lệnh (văn bản, Giang):** "bây giờ hãy bắt tay vào phát triển giai đoạn 2 đi, ko đợi nữa … hoàn thiện xong giai đoạn 2 rồi mới tối ưu hiệu năng".
**Điều kiện vào của `PHASE2_PLAN.md` §1 lúc mở:** (1) nhãn `1.0.0-seed` — CHƯA (nhãn `1.0.0-rc7`); (2) các mục §7 GRIT_PLAN — CHƯA kiểm hết (fuzz 24 giờ…);
(3) cổng đầy đủ xanh — Linux XANH liền mạch trên `3b17f1f` (957/0), Windows chưa chạy lại; (4) lệnh bằng văn bản của Giang — CÓ. Giang chủ động bỏ qua (1)–(2).
**Thứ tự áp dụng (theo lệnh: hoàn thiện trước, hiệu năng sau):** dòng A (bảo đảm) → B (độc lập backend) → C (dùng cho AI) → D (hiệu năng) cuối cùng;
trong A: A1 (xoá Secret) trước vì là lỗ hổng thật. `PHASE2_PLAN.md` chuyển từ ĐỀ XUẤT thành KẾ HOẠCH ĐANG THỰC HIỆN; từng mục vẫn cần ADR riêng + test-trước +
cổng; mục đổi TCB vẫn ghi "CHỜ DUYỆT" tới khi Giang (hoặc kiến trúc sư) duyệt. Giai đoạn 2 là dự án nhiều năm (GRIT_PLAN mục 9): KHÔNG hứa mốc.

## ADR-P2-03 — Xoá Secret có bảo đảm (2026-11-23; thay bản nháp ở `PHASE2_ADR_DRAFTS.md`)
**Đo trước:** (i) KHÔNG có chỗ nào xoá nội dung `Secret` (FACTCHECK mục 3); (ii) MỚI: chương trình người dùng KHÔNG tạo được giá trị `Secret` nào (literal bị cấm
ngoài lib/core, prelude không có hàm tạo, không I/O nào trả `Secret`) ⇒ lỗ (i) hiện chỉ là lý thuyết, và kiểu `Secret` gần như không dùng được.
**Quyết định:**
1. **Nguồn:** `Secret::new(v: T) → Secret<T> ! ∅` (prelude, intrinsic đồng nhất). Bọc dữ liệu vào Secret không làm lộ gì; chiều mở (`declassify`) giữ S201.
2. **Xoá khi chết:** `Secret` có drop glue `Wipe` (glue của `T` rồi xoá TOÀN BỘ byte của `Secret<T>`) — dùng elaboration drop của ADR-C18 nên phủ mọi lối ra
   phạm vi, gán đè, trả về. `Secret` vì vậy "cần drop": `Vec<Secret>`/`Arena::alloc(Secret)` ⇒ E0318 (Arena/Vec không bao giờ xoá).
3. **Xoá chỗ nguồn sau MOVE:** move để lại bản sao bit ở chỗ nguồn (kể cả `declassify(self)`) ⇒ câu lệnh MIR mới `Wipe(chỗ)` ngay sau mỗi move của chỗ CÓ THỂ chứa
   Secret (theo kiểu sau khi thế; tham số kiểu ⇒ có thể); move qua đối số lời gọi ⇒ xoá trên cạnh trở về. `_0` chứa Secret được xoá sau khi nạp giá trị trả về.
4. **Thao tác:** hàm runtime `gritrt_secret_wipe(ptr, len)` ghi 0 bằng `write_volatile` + rào compiler; nằm trong thư viện tĩnh riêng nên tối ưu LLVM (O2) không
   loại được lời gọi. Bảng RUNTIME của IR Guard, lớp `D13`.
5. **Bằng chứng:** runtime đếm lời gọi/byte đã xoá (`GRITRT_SECRET_REPORT=1`), thông dịch đếm độc lập theo cùng ngữ nghĩa ⇒ đối chiếu ở dev/release/release-o2;
   đột biến "bỏ xoá" phải bị bắt.
**Giới hạn công khai:** KHÔNG bảo vệ thanh ghi/bản sao do LLVM tạo (truyền theo giá trị, tràn thanh ghi), swap, core dump, bản đã `declassify`, đường abort (tiến
trình dừng ngay, không chạy drop — D3). Luật Guard "mọi alloca Secret có xoá trên mọi đường" CHƯA làm (bước sau).

## ADR-P2-04 — A2/A3 bước 1: chứng chỉ Farkas + kernel kiểm bằng chứng (2026-11-23; Giai đoạn 2)
**Theo GRIT_PLAN 8.B lộ trình (1):** "số học tuyến tính qua chứng chỉ Farkas (kiểm bằng phép nhân-cộng đơn giản)". Bước này KHÔNG thêm Z3/cvc5 (không đưa bộ
giải ngoài vào TCB); 8.A đầy đủ (bit-vector, mảng, LRAT) là các bước sau.
- **Crate mới `gt-kernel`** (`forbid(unsafe_code)`). Phần TCB: `linear.rs` (dịch `Obligation` → DNF các ràng buộc `Σ aᵢxᵢ + c ≤ 0` trên số nguyên, kèm cận
  kiểu của từng biến) và `check.rs` (với MỖI ca của DNF, tổ hợp tuyến tính với hệ số nguyên ≥ 0 phải triệt tiêu mọi biến và cho hằng > 0 ⇒ `0 ≥ dương`,
  mâu thuẫn). Số học i128 KIỂM TRÀN; tràn ⇒ từ chối. Phần NGOÀI TCB: `search.rs` (Fourier–Motzkin có theo dõi hệ số, tìm chứng chỉ) và `CertifiedProver`.
- **Ngữ nghĩa dịch (sound):** `a<b` trên số nguyên ⇒ `a−b+1 ≤ 0`; `≠` ⇒ hai ca; phủ định đẩy vào trong (NNF). Mọi thứ kernel không hiểu (tích hai số
  không hằng, `Uf`, `Pred`, `Atom`, lượng từ, hằng ngoài i128) ⇒ tích phi tuyến thành NGUYÊN TỬ mờ, còn lại thay bằng `True` — chỉ làm công thức
  `giả thiết ∧ ¬mục tiêu` YẾU đi, nên chứng minh nó mâu thuẫn vẫn đúng cho bản gốc. DNF quá 64 ca ⇒ không chứng minh (Unknown).
- **Tích hợp (M7, M8):** `CertifiedProver(ZoneProver)`: kết quả zone giữ nguyên (đường cũ, vẫn trong TCB như Phase 1); khi zone "Unknown" ⇒ tìm Farkas, và
  CHỈ trả `Proved` khi kernel chấp nhận chứng chỉ (chứng chỉ mã hoá trong `Cert`, `farkas:v1:…`). Có chế độ đo độ phủ: tỉ lệ chứng minh của zone cũng có
  chứng chỉ kernel (mục tiêu 8.B "≥X% Obligation được kernel xác nhận" — X do ĐO).
- **Bằng chứng cần:** test ĐỘC HẠI (chứng chỉ sai/âm/thiếu ca/tràn/của nghĩa vụ khác ⇒ kernel từ chối); oracle với bộ giải vét cạn (mọi `Proved` của Farkas
  không có phản ví dụ); mẫu corpus mà Phase 1 từ chối nay chấp nhận nhờ Farkas + đối chứng vẫn từ chối; oracle dừng M8 (`term_oracle`) vẫn 0 âm tính giả.
**Kết quả (2026-11-23):**
- Kernel ~250 dòng TCB (`linear.rs` + `check.rs`); luật thêm: ca chứa cả `a` và `¬a` (nguyên tử logic) là vô nghiệm — cần cho `⟳ x … ⋈ x`.
- Oracle soundness: 3000 nghĩa vụ ngẫu nhiên (biến 3–4 bit, có/không dấu, `≤ < = ≠`, `∧ ∨ ¬`, nguyên tử): kernel chấp nhận 855, bộ giải vét cạn độc lập xác
  nhận ĐỦ 855 (0 sai). Test độc hại: 9 loại chứng chỉ giả bị từ chối (hệ số âm/lệch, thiếu ràng buộc, chỉ số ngoài, thừa/thiếu ca, ca rỗng, tràn, mâu thuẫn nguyên
  tử bịa, chứng chỉ của nghĩa vụ khác) + 7 chuỗi mã hoá sai.
- **Độ phủ 8.B trên corpus (445 chương trình `tests/pass`): zone chứng minh 105 nghĩa vụ, kernel xác nhận 105 (100%).** ⇒ BẬT chế độ **CHỈ TIN KERNEL** ở
  `gritc` (M7 và M8): mọi "đã chứng minh" phải có chứng chỉ Farkas được kernel chấp nhận; bộ chứng minh zone chỉ còn là bộ TÌM (ra khỏi TCB cho quyết định
  chứng minh). Bộ PHÂN TÍCH M7 (sinh giả thiết) vẫn trong TCB.
- Farkas tự tìm được chứng minh mới trên corpus: 0 — vì M7 chỉ xuất giả thiết khoảng + hiệu (zone); sự kiện tuyến tính tổng quát (`i + j < n`, `2·i < n`, theo
  nhánh) bị mất trước khi tới bộ chứng minh. **Bước 2 của A2:** M7 giữ thêm sự kiện tuyến tính của điều kiện rẽ nhánh/vòng (miền đa diện rút gọn).

## ADR-P2-05 — A2 bước 2: M7 giữ sự kiện tuyến tính (2026-11-23; Giai đoạn 2)
**Vấn đề (đo ở ADR-P2-04):** Farkas không thêm chứng minh nào vì M7 chỉ xuất khoảng + zone; điều kiện như `x ≤ 100 − y` (tức `x + y ≤ 100`) bị mất.
- **Thiết kế:** trạng thái M7 (`AState`) có thêm `facts`: các mệnh đề ĐÚNG tại điểm chương trình, lấy từ điều kiện rẽ nhánh (cả phía phủ định), `Assert`
  (sau assert điều kiện đúng), `⊳` đầu thân và `⊳`/`⊲` của lời gọi. Không đổi cú pháp/ngữ nghĩa ngôn ngữ; chỉ tăng độ chính xác của M7.
- **Điều kiện giữ:** số học thuần (KHÔNG nguyên tử: nguyên tử mờ theo khối đổi nghĩa qua vòng lặp), chỉ nhắc local nguyên < `LEN_BASE` hoặc độ dài slice
  `LEN_BASE + l`, local không bị mượn `&!`; ≥ 2 biến hoặc dạng `≠` (một biến khác đã chính xác trong khoảng); tối đa `MAX_FACTS = 16` (vượt ⇒ bỏ sự kiện mới).
- **Soundness:** (1) bị XOÁ trong `purge` — cùng chỗ với `defs` — khi một local nó nhắc bị gán lại / `StorageLive|Dead` / làm đích lời gọi; (2) điểm hợp VÀ mở
  rộng ở đầu vòng = GIAO (đúng trên mọi đường tới; dãy giảm đơn điệu nên điểm bất động vẫn hữu hạn); (3) loại local bị mượn `&!` (phòng thủ chiều sâu:
  M7 vốn không dựng term cho chúng). Sự kiện chỉ thành GIẢ THIẾT; "đã chứng minh" vẫn phải qua kernel (ADR-P2-04).
- **Dùng:** `hyps_for` thêm các sự kiện liên quan (đóng bắc cầu theo biến chung với mục tiêu) và khai báo kiểu của biến mới.
- **Kèm:** `CertifiedProver` khi bộ trong trả "sai mọi nơi" thì thử chứng chỉ trước: giả thiết đầy đủ mâu thuẫn (mã không tới được) ⇒ mục tiêu đúng rỗng.
  Trước đây trường hợp này báo E0901 sai cho chương trình ĐÚNG (oracle tìm ra, seed #84).
**Kết quả (2026-11-23):** `crates/gt-driver/tests/linear_facts.rs`: oracle 240 chương trình (nhánh lồng, điều kiện tuyến tính hệ số 1–3, gán lại biến giữa
chừng, `⊳` lấy từ điều kiện đường đi / nhánh đã đóng / ngẫu nhiên), mỗi `⊳` M7 coi là chứng minh được kiểm VÉT CẠN `u8 × u8` bằng mô hình độc lập: 0 sai.
Trên 160 seed đầu: trước 15 `⊳` chứng minh tĩnh (7/72 ca lấy từ đường đi) + 1 E0901 sai; sau 95 (72/72), 0 E0901 sai. Tắt từng cơ chế: bỏ xoá khi gán lại ⇒
cả oracle và ca tay ĐỎ; bỏ giao ở điểm hợp ⇒ cả hai ĐỎ (oracle chỉ sau khi bộ sinh thêm ca "`⊳` từ nhánh đã đóng"); bỏ loại `&!` ⇒ vẫn xanh (phòng thủ chiều sâu, như trên).
**Hồi quy bắt được và sửa (cùng ngày):** `hashmap_collide` ĐỎ — biến thể `↓` của `std` `ends_with` bị E0702 sai: hai sự kiện (độ dài hai slice, kiểm
tràn của phép trừ) làm Fourier–Motzkin vượt `MAX_ROWS` dù chứng chỉ tồn tại (thêm giả thiết đúng có thể làm bộ TÌM thất bại). Sửa: (1) M7 chứng minh HAI
BƯỚC — nghĩa vụ không sự kiện trước (đúng nghĩa vụ Phase 1 ⇒ không bao giờ kém trước), chưa được mới thử có sự kiện; nghĩa vụ ghi lại là nghĩa vụ đã dùng;
(2) `search.rs` (ngoài TCB) bỏ hàng bị trội (cùng phần biến, giữ hằng chặt nhất) và hàng hằng đúng; tràn i128 ở một cặp chỉ bỏ cặp đó. Oracle kernel:
863/3000 được chấp nhận (trước 855), 0 sai. Mẫu hồi quy `tests/pass/265_linear_facts_keep_variant_provable.gt`.

## ADR-P2-06 — C1: `rig test --auto`, sinh test từ hợp đồng (2026-11-23; Giai đoạn 2)

**Mục tiêu:** cho người (và AI) viết Grit một cách rẻ để tìm lỗi của hàm công khai mà không tự viết test. **Không đổi cú pháp/ngữ nghĩa; NGOÀI TCB** — công cụ chỉ TÌM
phản ví dụ, không bao giờ cấp phép hay đổi phán quyết `gritc`; công cụ sai chỉ làm thiếu phản ví dụ hoặc báo thừa một ứng viên.
- **Phạm vi:** hàm tự do `◈ ƒ` của gói gốc (trừ `main.gt`), thuần (`! ∅`), không generic, MỌI tham số là số nguyên hoặc `bool`. Hàm khác được LIỆT KÊ "BỎ QUA" kèm
  lý do (f32/f64, `char`, `&str`, slice, generic, có hiệu ứng), không bao giờ lặng lẽ bỏ. Hàm riêng tư không phải API nên không nằm trong phạm vi.
- **Cách làm:** ứng viên đối số HẰNG ở biên (0, 1, 2, 7, 100, max−1, max; có dấu: −1, −2, −7, −100, min, min+1), tối đa 24 tổ hợp mỗi hàm (lấy mẫu tất định theo tên hàm). Mỗi
  ứng viên là một chương trình `main` đi qua CHÍNH `gritc`: E0901 (`⊳` luôn sai tại điểm gọi) ⇒ ứng viên ngoài miền của hàm ⇒ BỎ (không phải lỗi); lỗi khác ⇒ BỎ QUA hàm nếu chưa có phản ví dụ, nếu đã có thì giữ phản ví dụ và báo dừng sớm;
  xanh ⇒ chạy trên thông dịch tham chiếu. Dùng `gritc` làm bộ lọc nên KHÔNG cần bộ tính hợp đồng riêng (không có hai bản ngữ nghĩa của biểu thức hợp đồng).
- **Phản ví dụ:** mọi abort (`postcondition`, `overflow`, `precondition` của hàm được gọi, `index`…). Hết nhiên liệu ghi là "chậm", KHÔNG phải lỗi (mọi vòng `⟳` có biến
  thể `↓` được M8 chứng minh dừng nên chạy lâu ≠ không dừng) — phát hiện sau khi thử `std::pow_u64` với số mũ 2³².
- **Bước 2 (cùng ngày): `f64` và `char`.** Literal biên: f64 `0.0, 1.0, -1.0, 0.5, ±1e300, 1e-300`; char `'a','Z','0',' ','\0','é'`. `f32` vẫn bỏ qua (Phase 1 chưa có: E0319). **Điểm yếu lộ ra khi
  thử:** M7 không suy luận số thực nên `⊳ x >= 0.0` KHÔNG bị loại bằng E0901 — ứng viên âm sẽ abort `precondition` ngay ở cửa vào và bị đổ lỗi oan cho hàm. Cách xử lý (đánh đổi có ý thức):
  với hàm có `⊳` mà `gritc` không quyết định được (tham số float/char, hoặc `⊳` có lời gọi), abort `precondition` được ghi là "mơ hồ" (không phải phản ví dụ). Cái mất: một vi phạm `⊳` của hàm
  được gọi sẽ bị bỏ lọt ở đúng loại hàm này. Hàm KHÔNG có `⊳` riêng thì abort `precondition` chắc chắn đến từ hàm được gọi nên vẫn được báo.
- **Giới hạn công khai:** đối số chỉ là hằng biên (không phải fuzz); kiểu chưa hỗ trợ bị bỏ qua; mỗi ứng viên chạy lại `gritc check` nên chậm với dự án lớn (CHƯA đo); hợp đồng
  chỉ được thử ở các điểm biên, không chứng minh gì — chứng minh vẫn là việc của M7/kernel.

**Sửa 2026-12-20** — Nếu không thể thử tiếp sau khi đã tìm thấy phản ví dụ, giữ toàn bộ phản ví dụ, báo lý do dừng sớm và thoát 1. Nếu chưa có phản ví dụ thì vẫn bỏ qua hàm. Khi không lần nào chạy xong và có ứng viên hết nhiên liệu, báo CHƯA KẾT LUẬN và tính vào nhóm bỏ qua. Riêng việc hết nhiên liệu không làm lệnh thoát 1. Nếu có lần chạy xong và không có phản ví dụ, vẫn báo ok.

**Kết quả:** `crates/rig/tests/auto.rs` (6 test E2E qua tiến trình `rig`): hàm đúng qua và ứng viên vi phạm `⊳` bị loại chứ không bị đổ lỗi; `⊲` sai báo `postcondition` kèm lời gọi phản
ví dụ; tràn số không hợp đồng báo `lib1::dec(0u8) → abort overflow`; vi phạm `⊳` của hàm được gọi báo `precondition`; hàm không lái được được liệt kê; hàm chạy lâu không bị báo lỗi. Ba đột biến
tay (bỏ lọc E0901 / nuốt abort / bỏ ứng viên âm) đều bị test bắt. Chạy thử trên `lib/std`: 2 phát hiện thật — `std::next_cap(usize::MAX)` và `next_cap(usize::MAX−1)` abort `overflow`
(an toàn: abort có kiểm, không UB; chỉ gọi nội bộ với `(live+1)*4` nên không tới được) — và 11 hàm bị BỎ QUA vì kiểu tham số chưa hỗ trợ.

## ADR-P2-07 — Duyệt theo ủy quyền của Giang (2026-11-23)
Giang ủy quyền: "đọc và duyệt những chính sách cần duyệt, chỉ cần không phản triết lý của Grit; còn lại bạn quyết". Kết quả đầy đủ, căn cứ từng mục và giới hạn
(người duyệt cũng là tác giả B5/B6/kernel, cùng họ model ⇒ độc lập yếu): `docs/DUYET_2026-11-23.md`. Tóm tắt: TCB B5 (`Owned`, lang item `owned`), B6 (xoá Secret),
K (kernel) DUYỆT hợp đồng; ADR-P2-00/01/03 DUYỆT; ADR-P2-02 DUYỆT hướng đi có điều kiện (i)–(iv); ADR-C13 đổi HOÃN ⇒ DUYỆT cho edition 2; ROADMAP DUYỆT.
Không thuộc ủy quyền: đẩy `main`, giấy phép, nhãn phiên bản (Giang: không gán tới khi viết Grit hoàn chỉnh như Rust), việc chỉ người làm được.
Khi duyệt kernel phát hiện ranh giới TCB thật rộng hơn hai tệp đã gọi tên (gồm nhánh quyết định của `CertifiedProver` + cấu hình driver) và đột biến tắt
`require_kernel` sống ⇒ thêm 2 test bảo vệ TRƯỚC khi ký.

## ADR-P2-08 — C3 bước 1: khoá `edition` trong `rig.toml` (2026-11-23; cài đặt ADR-P2-01 đã duyệt)
**Làm:** `[package]` nhận khoá `edition`. Vắng ⇒ edition 1. Giá trị là SỐ NGUYÊN DƯƠNG TRẦN (`edition = 1`): bộ đọc TOML của `rig` thêm `Value::Int` (chỉ chữ số thập phân, không dấu, không số 0
đầu trừ `0`, vừa u64); mọi dạng khác (`"1"`, `1.0`, `-1`, `01`, `1x`, rỗng) bị từ chối ngay ở bộ đọc. Số nguyên chưa hỗ trợ (hiện chỉ `1`) ⇒ mã 11 "edition N chưa được hỗ trợ (hỗ trợ: 1)".
Áp cho MỌI gói trong đồ thị (gốc và phụ thuộc). Khoá lạ khác của `[package]` vẫn bị từ chối. **KHÔNG đổi:** cú pháp, ngữ nghĩa, phán quyết `gritc` của edition 1; `rig new` vẫn không ghi `edition`.
`FREEZE.md` đã sửa cùng commit (hàng Rig).
**Lý do chọn số nguyên trần:** đúng TOML chuẩn mà người và AI sẽ viết theo phản xạ; từ chối chuỗi để một giá trị có hai cách viết không thành hai nghĩa (P7).
**Chưa làm (ghi để khỏi tưởng đã xong):** `gritc` chưa BIẾT edition (chưa có cú pháp edition 2 nên chưa cần); gói phụ thuộc khác edition chưa có luật trộn (hiện chỉ một giá trị hợp lệ); `gritc fix` (golden) — điều kiện của ADR-P2-01 TRƯỚC cú pháp mới đầu tiên; giờ fuzz lexer/parser chưa bị đặt lại vì chưa đụng lexer/parser.
**Bằng chứng:** `crates/rig/tests/edition.rs` (4 test E2E, đỏ trước vì `edition = 1` từng bị từ chối là khoá lạ): vắng ≡ `edition = 1`; 9 dạng sai bị mã 11 và KHÔNG ghi `rig.lock`; gói phụ thuộc `edition = 2` bị từ chối; khoá lạ vẫn bị từ chối;
test đơn vị TOML (+4 dạng sai, +1 ca số nguyên); đột biến tay 2/2 bị bắt (hỗ trợ cả edition 2; nuốt chuỗi/bảng như vắng).

## ADR-P2-09 — Edition 2, lô 1: toán tử lan truyền lỗi `e?` (2026-11-23; duyệt theo ủy quyền của Giang; cài đặt ADR-038 mục c, Q85)
**Quyết định (kiến trúc sư, theo ủy quyền "bạn quyết"):** DUYỆT `e?` — Q85 từng HOÃN chỉ vì chưa duyệt ký hiệu/token mới; nay đã có `edition` (ADR-P2-01/08) làm cơ chế để thêm cú pháp mà không đổi nghĩa chương trình cũ.
**Căn cứ triết lý:** P1 (máy là độc giả: một ký tự thay cho `⌥ e { Ok(x) ↦ x, Err(e) ↦ ⏎ Err(e) }` — AI viết dài dòng dễ sai ở chính chỗ này); P2/P3 (không chuyển đổi lỗi ngầm, không `From`: khác họ hoặc khác kiểu lỗi ⇒ lỗi KIỂU ĐỎ, không đoán);
P5 (sound, không complete: từ chối `e?` trong hàm không trả `Option`/`Result` cùng họ); P6 (KHÔNG thêm TCB: hạ thành `match` + `return` đã có); P7 (hạ tất định); P8 (không nhân nhượng).
**Cú pháp:** `postfix ::= … | postfix "?"` — hậu tố, ưu tiên cao nhất, ngang `.` / `()` / `[]`. Token `?` MỚI đứng riêng; `+?` `-?` `*?` (cộng/trừ/nhân trả Option) GIỮ NGUYÊN theo khớp-dài-nhất của lexer; `x +? y` vẫn là phép cộng kiểm tra.
**Gắn edition:** ở edition 1, `?` đứng riêng giữ nguyên chẩn đoán cũ `E0101`; chỉ edition 2 mới là toán tử. `gt_parser::parse_*` nhận edition; `gritc --edition N`; `rig` truyền `edition` của gói gốc. **Quy tắc hỗn hợp:** cú pháp edition 2 là TẬP CHA của edition 1 (chỉ thêm, không đổi nghĩa) nên gói phụ thuộc edition ≤ gốc được biên dịch cùng edition của gốc; gói phụ thuộc edition > gốc bị TỪ CHỐI (mã 11).
**Ngữ nghĩa (không chuyển đổi lỗi):** trong thân hàm có kiểu trả về `R`:
- `e: Option<T>` và `R = Option<U>` ⇒ `⌥ e { Some(x) ↦ x, None ↦ ⏎ None }`, kiểu của `e?` là `T`.
- `e: Result<T, E>` và `R = Result<U, E>` (CÙNG `E`, so khớp kiểu đúng) ⇒ `⌥ e { Ok(x) ↦ x, Err(er) ↦ ⏎ Err(er) }`, kiểu là `T`.
- `e` không phải `Option`/`Result` ⇒ **E0321** (toán hạng của `?` không phải Option/Result). `e` và `R` khác họ (Option vs Result), `R` không phải Option/Result, hoặc khác `E` ⇒ **E0320** (`?` không khớp kiểu trả về của hàm).
- Hiệu ứng: `?` không thêm hiệu ứng; `⏎` sớm đi qua đường thoát đã có (drop elaboration, `⊲` được kiểm ở mọi điểm thoát như `⏎` viết tay, vòng lặp `⟳` giữ biến thể, `⟦ ⟧` không đổi).
- `?` chỉ trong thân `ƒ` (Phase 1 chưa có closure). `?` ở `■`/`□` hằng/static ⇒ E0320 (không có hàm bao).
**Hạ thành (M5):** `match` + `return` MIR dựng bằng chính hàm hạ `⌥`/`⏎` có sẵn — KHÔNG thêm loại câu lệnh/terminator MIR, KHÔNG đổi M6/M7/M8/Guard/runtime/LLVM.
**Điều kiện (ADR-038 mục 7, giữ nguyên):** (1) mã lỗi mới E0320, E0321 vào `docs/spec/error_codes.md` + `docs/errors/` với ≥ 3 mẫu fail + ≥ 3 mẫu pass trong `tests/` (corpus chạy ở edition tương ứng); (2) spec (`grammar.ebnf`, `symbols.md`, `semantics.md`) cập nhật CÙNG commit đổi parser; (3) bộ sinh ngẫu nhiên có `?` với oracle độc lập (mô hình tính giá trị/đường thoát; thông dịch ≡ exe LLVM dev/release/release-o2); (4) `gt-fmt` round-trip (`fmt(fmt(x)) == fmt(x)`, giữ comment); (5) M6 oracle động có chương trình dùng `?` với `Owned`/`Drop` (thoát sớm không rò, không double-drop); (6) đột biến tự động cho phần kiểm kiểu và hạ `?` (≥ nửa tự động); (7) giờ fuzz lexer/parser bị ĐẶT LẠI (đổi token/parser) — ghi vào `FREEZE.md` và KHÔNG gọi lexer/parser là "đóng băng đủ giờ" cho tới khi tích luỹ lại.
**KHÔNG làm trong lô này:** chuyển đổi lỗi/`From`; `?` trên `Option` trong hàm trả `Result` (cần `ok_or` tường minh); closure; `try` block; thay `⏎` sớm bằng nhãn.
**CHƯA KIỂM lúc viết:** chỗ đặt kiểm kiểu trong `gt-types` (suy luận kiểu của `e` khi `e` là biểu thức cần ngữ cảnh, vd `None?`); tương tác với suy luận của `⏎` (kiểu `!`); chạy được trong thân `⟳`/`⟦` hay không.

## ADR-P2-10 — Edition 2, lô 2: `let` phân rã `pattern ≔ expr;` (2026-11-23; duyệt theo ủy quyền; mục "phân rã ở let" của `KNOWN_LIMITATIONS.md`)
**Quyết định (kiến trúc sư, theo ủy quyền):** DUYỆT. Khoảng trống lớn nhất còn lại so với Rust sau `?`: không có cách gỡ tuple/struct trả về từ hàm trừ viết `⌥` một nhánh (dài, dễ sai). Căn cứ triết lý: P1 (ngắn gọn cho máy), P2/P3/P5 (pattern PHẢI không thể bị từ chối — sound, không đoán), P6 (KHÔNG thêm TCB: hạ bằng chính bộ khớp của `⌥`), P7, P8.
**Cú pháp (CHỈ edition ≥ 2):** `stmt ::= … | pattern [ ":" type ] "≔" expr ";"` với `pattern` là pattern tuple `(a, _, c)`, struct `P { x, y: z, .. }`, hoặc enum MỘT biến thể; lồng nhau tuỳ ý. Biến của pattern BẤT BIẾN (như `≔`); muốn sửa, khai báo lại `μ`. Parser phân biệt với biểu thức bằng nhìn trước: câu lệnh bắt đầu bằng `(` hoặc định danh mà gặp `≔` ở độ sâu ngoặc 0 trước `;`/`←`/`}` ⇒ `let` phân rã.
Ở edition 1 giữ NGUYÊN chẩn đoán cũ.
**Ngữ nghĩa:** tương đương `⌥ expr { pattern ↦ { phần còn lại của khối } }` nhưng biến sống tới hết khối (không lồng). Vế phải là CHỖ (biến, trường) ⇒ move/copy TỪNG phần khỏi chỗ đó (partial move như `⌥`, M6 đã lo); vế phải là giá trị ⇒ qua một tạm. Pattern trên `&U`/`&!U` theo ADR-040 (chế độ khớp qua tham chiếu): biến là tham chiếu vào phần tử.
**Kiểu:** M4 dùng đúng `pat` + `MatchCheck` của `⌥` với MỘT nhánh: không vét cạn (pattern có thể bị từ chối: `Some(x) ≔ o;`, literal, range) ⇒ **E0305** có sẵn (không thêm mã lỗi mới). Chú thích kiểu tuỳ chọn như `≔` thường.
**Hạ (M5):** `Discriminant`/`SwitchInt`/`Field`/`Downcast` + gán biến qua `test_pat` của `⌥`; nhánh "không khớp" là `Unreachable` (M4 đã chứng minh vét cạn) — như nhánh cuối của `⌥`. KHÔNG đổi M6–M8/Guard/runtime/LLVM.
**Điều kiện:** spec (grammar/symbols/semantics) cùng commit; mẫu `tests/ed2/{pass,fail}` (≥ 3 pass, ≥ 3 fail với E0305); fmt round-trip; oracle ngẫu nhiên (mô hình độc lập) trên thông dịch + LLVM 3 hồ sơ, gồm partial move và drop của phần còn lại; đột biến tự động parser nhìn-trước/M4/M5 (≥ nửa tự động); giờ fuzz lexer/parser tính lại (ghi `FREEZE.md`).
**KHÔNG làm:** `μ` trong pattern; or-pattern; guard; `let … else`; refutable `let`; pattern bắt đầu bằng `&` hoặc `_` đứng riêng ở đầu câu lệnh (dùng `⌥`).
**CHƯA KIỂM lúc viết:** tương tác với `Drop` của phần còn lại của tạm sau partial move; thứ tự drop của biến bind.

## ADR-P2-11 — Edition 2, lô 3: or-pattern `p | q` (2026-11-24; duyệt theo ủy quyền; mục "or-pattern" của `KNOWN_LIMITATIONS.md`)
**Quyết định (kiến trúc sư, theo ủy quyền):** DUYỆT, phạm vi v1 HẸP có chủ ý. Căn cứ: P1 (bỏ lặp lại thân nhánh `1 ↦ x, 2 ↦ x, 3 ↦ x`), P5 (sound), P6 (không TCB), P8.
**Cú pháp (CHỈ edition ≥ 2):** token `|` đứng riêng (`Pipe`, như `?` ở ADR-P2-09: edition 1 giữ E0101); `pattern ::= alt { "|" alt }` ở MỌI vị trí pattern (nhánh `⌥`, trong `Some(…)`, trong tuple, trong `let` phân rã). Chưa đặt `|` làm toán tử biểu thức/closure.
**Ngữ nghĩa v1 — alternatives KHÔNG ĐƯỢC BIND BIẾN:** mỗi alternative chỉ kiểm khớp (literal, khoảng, biến thể, `_`, tuple/struct con của chúng); chứa binding (`x`, `P { x }`, `Some(v)` với `v` là biến) ⇒ **E0322**. Lý do: bind trong or-pattern đòi mọi alternative bind CÙNG tập biến cùng kiểu và M5 gán biến từ chỗ nguồn khác nhau ở từng đường vào — chỗ tinh tế liên quan move/borrow (M6); để lô sau khi có oracle riêng.
**Kiểu:** mọi alternative kiểm với CÙNG kiểu của vị trí. **Vét cạn (M4):** hàng có `Or` ở đầu cột được KHAI TRIỂN thành mỗi alternative một hàng trước khi xét ctor (Maranget) — alternative lồng sâu được khai triển khi lên đầu cột; không đổi thuật toán lõi. **Hạ (M5):** thử lần lượt từng alternative, alternative i hỏng ⇒ thử i+1, alternative cuối hỏng ⇒ `fail` của pattern bao ngoài; bất kỳ alternative khớp ⇒ đi tiếp tại khối chung. Không đổi MIR (chỉ `Discriminant`/`SwitchInt`/so sánh có sẵn).
**Điều kiện:** mã lỗi mới E0322 vào `error_codes.md` + `docs/errors/E0322.md` (≥ 3 fail, ≥ 3 pass); spec cùng commit; mẫu `tests/ed2`; fmt round-trip; oracle ngẫu nhiên (mô hình độc lập tính nhánh nào được chọn; thông dịch + LLVM 3 hồ sơ); đột biến tự động (≥ nửa); đặc biệt kiểm vét cạn có `Or` bằng oracle vét cạn trên miền nhỏ (so với bản khai triển tay); `FREEZE.md` ghi giờ fuzz lexer/parser tính lại.
**KHÔNG làm (lô sau):** bind trong or-pattern; guard `if`; `|` ở đầu nhánh (`| a | b`); `|` trong `let` không phân rã.

## ADR-P2-15 — Edition 2, lô 4: guard của nhánh `⌥` `pattern ⎇ điều_kiện ↦ thân` (2026-12-24; Giang giao làm tiếp ngôn ngữ; mục "guard" của `KNOWN_LIMITATIONS.md`)
**Bối cảnh:** không có guard thì điều kiện phụ phải lồng `⎇` trong thân nhánh và lặp lại phần "còn lại" ở nhiều chỗ.
**Cú pháp (CHỈ edition ≥ 2, KHÔNG thêm ký hiệu):** `arm ::= pattern [ "⎇" expr_ns ] "↦" body`. Dùng lại `⎇` (ASCII `\if`). `expr_ns` như mọi biểu thức đứng trước một mốc khối (Q15a). Ở edition 1 giữ nguyên chẩn đoán cũ.
**Ngữ nghĩa:** các nhánh xét từ trên xuống. Nhánh có guard: khớp pattern, gán biến, tính guard (`bool`, ngược lại E0301); `false` ⇒ xét nhánh kế.
**Vét cạn (M4):** nhánh có guard KHÔNG được tính là phủ. Chỉ các nhánh không guard phải phủ hết (E0305).
**Guard không sửa, không move giá trị đang khớp:** M5 giữ một mượn CHUNG trên chỗ đang khớp suốt lúc tính guard (mượn tạm + `FakeRead` sau guard). Vì vậy M6 hiện có từ chối gán, `&!` và move trên chỗ đó; KHÔNG thêm luật mới vào M6. Khi chỗ đi qua tham chiếu hay lát (`*r`, `s[i]`), mỗi tiền tố trước `Deref`/`Index` cũng bị mượn chung: NLL cho gán lại `r` khi chỉ `*r` đang bị mượn, khi đó các nhánh sau đọc giá trị khác hoặc đọc ngoài biên đã kiểm.
**Biến của nhánh có guard (v1, hẹp có chủ ý):** chỉ được bind (a) giá trị kiểu `Copy`, hoặc (b) tham chiếu CHUNG (khớp qua `&U`, ADR-040). Bind giá trị không `Copy` (guard sai thì giá trị đã bị move mà nhánh sau còn cần) và bind `&!` (guard sửa được qua nó) ⇒ **E0323**.
**Hạ (M5):** chỉ dùng câu lệnh và terminator MIR sẵn có (`Ref`, `FakeRead`, `SwitchInt`, `Goto`). Không đổi M6, M7, M8, Guard, runtime, GLIR, LLVM. Hiệu ứng và dừng của guard được kiểm như mọi biểu thức trong thân hàm.
**Điều kiện:** mã E0323 vào `error_codes.md` và `docs/errors/` (≥ 3 fail, ≥ 3 pass); spec cùng commit; mẫu `tests/ed2`; fmt round-trip; mẫu chạy được để đối chiếu thông dịch ≡ exe.
**KHÔNG làm:** `μ` trong pattern; bind trong or-pattern; guard trên `let` phân rã; move giá trị không `Copy` vào thân nhánh có guard.

## ADR-P2-16 — Edition 2, lô 5: bind biến trong or-pattern của nhánh `⌥` (2026-12-24; Giang giao làm tiếp ngôn ngữ; nới ADR-P2-11)
**Bối cảnh:** `E::X(v) | E::Y(v) ↦ …` hiện phải viết thành hai nhánh lặp lại thân.
**Cú pháp:** không đổi (CHỈ edition ≥ 2).
**Tên và kiểu:** mọi alternative phải bind CÙNG tập tên (khác tập ⇒ E0322); mỗi tên có CÙNG kiểu, kể cả chế độ tham chiếu (khác ⇒ E0301). Một tên là MỘT biến cục bộ dùng chung cho mọi alternative.
**Ngữ nghĩa:** các alternative thử từ trái sang phải; alternative đầu tiên khớp gán biến rồi vào thân. Có guard (ADR-P2-15): guard sai thì thử alternative kế rồi mới sang nhánh kế, nên guard có thể chạy nhiều lần cho một nhánh (như Rust). Or-pattern không bind giữ nguyên: guard chạy một lần.
**Phạm vi:** chỉ nhánh `⌥`. `let` phân rã với or-pattern có bind vẫn E0322. Số tổ hợp alternative của một nhánh tối đa 64 (quá ⇒ E0322).
**Hạ (M5):** thân nhánh chỉ hạ MỘT lần; mỗi tổ hợp có khối kiểm khớp và gán biến riêng rồi nhảy vào thân chung. Không thêm statement/terminator MIR; M6, M7, M8, GLIR, LLVM không đổi.
**Điều kiện:** spec cùng commit; mẫu `tests/ed2` pass/fail; mẫu chạy đối chiếu thông dịch ≡ exe, gồm cả giá trị có `Drop`.
**KHÔNG làm:** `μ` trong pattern (lô sau).

## ADR-P2-17 — Edition 2, lô 6: `μ` trong pattern (2026-12-24; Giang giao làm tiếp ngôn ngữ; mục "`μ` trong pattern" của `KNOWN_LIMITATIONS.md`)
**Bối cảnh:** muốn sửa biến lấy ra từ pattern phải gán lại sang một biến `μ` khác.
**Cú pháp (CHỈ edition ≥ 2, KHÔNG thêm ký hiệu):** `μ tên` ở mọi chỗ pattern bind được một tên, gồm viết tắt trường `P { μ x }`. Edition 1 giữ E0101.
**Ngữ nghĩa:** biến bind là biến khả biến, như `μx ≔ …`. Sửa nó KHÔNG sửa giá trị đang khớp (biến là bản sao hoặc giá trị đã move ra). Khớp qua `&U` (ADR-040): biến có kiểu `&V`/`&!V` và `μ` cho phép trỏ nó sang chỗ khác. `μ` trước tên biến thể không trường là lỗi (E0301). Or-pattern: mọi alternative phải cùng có hoặc cùng không `μ` cho một tên (E0322).
**Hạ (M5):** chỉ đặt cờ khả biến của biến cục bộ; không đổi MIR, M6, M7, M8, LLVM.
**KHÔNG làm:** `ref`, `μ` trước pattern phá cấu trúc.

## ADR-P2-18 — Edition 2, lô 7: hằng làm pattern (2026-12-24; Giang duyệt "Làm cả hai")

**Bối cảnh:** `⌥ x { MAX ↦ … }` với `□ MAX` hiện bị E0205 (tên biến che tên module). Người viết phải chép lại giá trị hoặc dùng guard, và khi hằng đổi thì pattern không đổi theo.

**Cú pháp (CHỈ edition ≥ 2, KHÔNG thêm ký hiệu):** tên trần phân giải tới một `□`, hoặc đường dẫn `m::MAX`, ở mọi chỗ pattern đứng được. Edition 1 giữ E0205. `■` (static) và hàm vẫn như cũ. Viết tắt trường `P { MAX }` vẫn là bind biến (E0205). Không chương trình nào đang được nhận đổi nghĩa, vì trước đây mọi ca này đều bị từ chối.

**Ngữ nghĩa:** pattern hằng ĐÚNG BẰNG pattern literal mang giá trị của hằng. Vì vậy giá trị tham gia kiểm vét cạn (E0305) và thứ tự nhánh (nhánh khớp đầu tiên thắng). Grit hiện KHÔNG có chẩn đoán nhánh thừa, kể cả với literal (`1 ↦ …, 1 ↦ …` vẫn xanh); thêm chẩn đoán đó là quyết định riêng. Kiểu hằng phải trùng kiểu vị trí (E0301). Không bind biến; `μ` trước hằng là lỗi (E0301).

**Hằng dùng được (E0324 cho phần còn lại):** kiểu số nguyên, `bool`, `char`; giá trị là literal, hằng khác, `-` một ngôi, hoặc `+ - *` giữa hai giá trị như vậy, không tràn kiểu đã khai (tính tĩnh ở M4, sâu tối đa 32, tối đa 4096 bước tính cho một mẫu). Số thực (D4), chuỗi, hằng cấu trúc/enum: chưa.

**Hạ (M5):** như pattern literal (`Eq` với hằng số). Không đổi M6, M7, M8, LLVM.

**KHÔNG làm:** hằng làm cận khoảng (`MIN..=MAX`), hằng kết hợp của `⊐`.

## ADR-M8-01 — Đệ quy tương hỗ: cạnh giữ nguyên độ đo được phép nếu mọi chu trình có một cạnh giảm (2026-12-24; lệnh Giang "phát triển tiếp Grit")

**Bối cảnh.** ADR-026 §1(c) đòi MỌI lời gọi trong một SCC đệ quy làm biến thể giảm nghiêm ngặt. Chương trình đúng như bộ phân tích đệ quy xuống (`expr → term → factor` giữ nguyên vị trí, chỉ `factor → expr` tiêu đầu vào) bị E0702 oan (`KNOWN_LIMITATIONS`, dogfood JSON (b); `DOGFOOD` #12).

**Quyết định.** D12 không đổi: mọi hàm trong SCC vẫn cần `↓` (hoặc `div`). Đổi nghĩa vụ ở lời gọi trong SCC. Gọi `m_f` là biến thể của `f` tính tại giá trị lúc vào:
1. Lời gọi `f → g` là **giảm** nếu chứng minh được `m_g(đối số) < m_f` và `0 ≤ m_g(đối số)` (như cũ).
2. Nếu không, nó là **giữ** nếu chứng minh được `m_g(đối số) ≤ m_f` và `0 ≤ m_g(đối số)`.
3. Không giảm cũng không giữ ⇒ E0702 (như cũ).
4. Đồ thị gồm các hàm và riêng các cạnh giữ phải KHÔNG có chu trình. Cạnh giữ nào nằm trên một chu trình cạnh giữ (kể cả tự gọi) ⇒ E0702 tại lời gọi đó.

**Vì sao đúng.** Giả sử có chuỗi lời gọi vô hạn trong SCC. Độ đo là số nguyên, không âm sau lời gọi đầu, không tăng qua mọi cạnh, nên chỉ giảm được hữu hạn lần. Từ một lúc nào đó chuỗi chỉ đi trên cạnh giữ; đồ thị hữu hạn nên phải lặp đỉnh, tức có chu trình cạnh giữ, trái với (4).

**Phạm vi.** Đồ thị ở mức hàm, không theo instance generic (bảo thủ). Đệ quy qua giá trị hàm, phương thức trait, `Drop`, `spawn` và thân hợp đồng không đổi (E0703). Không có trọng số hay thứ tự ngầm giữa các hàm: một cạnh tăng vẫn bị từ chối dù cả vòng giảm. Không chứng minh cận ngăn xếp (như trước).

**Hệ quả.** Chỉ chương trình trước đây bị E0702 ở lời gọi đệ quy mới được phân tích thêm một lượt; chương trình đã được chấp nhận không đổi phán quyết. Cài đặt: `ProgInfo::variant_weak` (gt-oblig) đổi mục tiêu `<` thành `≤`; `gt-term` dựng đồ thị cạnh giữ.

**Kiểm chứng ADR-M8-01 (2026-12-24).** `tests/mutual_recursion.rs`; `tests/mutual_oracle.rs` (1500 nhóm 2–4 hàm: phán quyết khớp mô hình trên cả 1500, 475 được nhận đều chạy xong trong thông dịch MIR, 339 trong đó có cạnh giữ); corpus `E0702_ok_mutual_recursion_parser`, `E0702_mutual_all_kept`. Đột biến phần mới (`tools/mut.py`, `docs/MUT_M8_01.jsonl`, 100% tự động): 27, bị giết 23, sống 4, đều tương đương theo đọc mã: (a) `open.is_empty()` → `false` chỉ chạy thừa lượt hai; (b) không tắt `variant_weak` sau lượt hai: `info` không được đọc cho phán quyết `<` nào nữa; (c) `&&` → `||` ở lọc đích: cạnh sang SCC khác không thể khép chu trình; (d) `any` → `all` trên đích: mỗi nút lời gọi có đúng một đích.

## ADR-M8-02 — ĐỀ XUẤT (CHƯA DUYỆT, CHƯA VIẾT MÃ): giới hạn 24 biến theo dõi mỗi hàm (2026-12-24)

**Vấn đề.** `ZONE_MAX_VARS` = `GHOST_MAX_VARS` = 24. Hàm có nhiều vòng đúng hoặc nhiều biến bị E0702 oan (fail-closed, có lời nhắc tách hàm). `ROADMAP` Q-A5 đã DỪNG việc cấp chỗ zone theo điểm chương trình vì rủi ro soundness.

**Số đo** (`gritc` release, container đám mây Linux; chương trình `main` gồm `n` vòng `⟳ i_k < 3 ↓ 3 - i_k` nối tiếp; đổi HAI hằng trong bản sao; một lần đo mỗi ô, gồm cả chi phí khởi động):

| giới hạn | 12 vòng | 24 vòng | 48 vòng | 96 vòng |
|---|---|---|---|---|
| 24 (hiện tại) | 0,5 s xanh | 5,2 s xanh | 22 s đỏ | 69 s đỏ |
| 48 | 0,3 s xanh | 5,7 s xanh | > 120 s | > 120 s |
| 96 | 0,4 s xanh | 7,0 s xanh | > 120 s | CHƯA ĐO |

Nhận xét: (1) nâng giới hạn không làm ca 48 vòng qua được trong 120 s; (2) ngay ở giới hạn hiện tại, thời gian tăng rất nhanh theo số vòng. Chưa đo phần nào tốn (điểm cố định zone, bóng, hay bộ chứng minh): CHƯA BIẾT.

**Các cách.**
- **A. Giữ nguyên** (lời nhắc tách hàm). Rủi ro: không. Giá: từ chối oan.
- **B. Nâng hằng toàn cục.** Đổi ít mã, nhưng mọi chương trình đi đường chưa từng chạy, và số đo cho thấy không dùng được quá khoảng 24 vòng.
- **C. Lượt hai với giới hạn cao, chỉ cho thân có biến thể trượt** (như ADR-M8-01). Chương trình đang được nhận không đổi. Cùng vấn đề thời gian như B ở chính các ca cần nó.
- **D. Cấp lại chỗ zone theo độ sống** (hai vòng không chồng nhau dùng chung chỗ). Giải đúng gốc nhưng là thiết kế lại miền trừu tượng của M7: đúng điều Q-A5 đã DỪNG.
- **E. Phân tích từng vòng ngoài cùng với tập biến riêng** (chiếu thân hàm theo vòng, vẫn đi qua cả CFG nhưng chỉ theo dõi biến vòng đó đọc/ghi và biến của `↓`). Giữ nguyên miền zone, chỉ đổi cách CHỌN biến; chọn thiếu biến chỉ làm mất sự kiện (từ chối), không sinh sự kiện sai, với điều kiện phép gán vào biến không theo dõi vẫn xoá mọi sự kiện liên quan (PHẢI kiểm trước khi làm). Giá: mỗi vòng một lượt phân tích.

**Khuyến nghị.** Chọn A ngay bây giờ. Việc đáng làm trước là ĐO xem thời gian đi đâu (5 s cho 24 vòng tầm thường là chậm ở mức người dùng thấy được). Sau đó xét E; không chọn B hay C khi chưa có số đo mới; không làm D nếu không có lệnh riêng.

**Đo thêm (2026-12-25, mã trong kho).** `gritc check` từng tệp trong 1851 tệp `.gt`, bản dụng cụ in số biến của mỗi thân hàm (20464 cặp tệp/hàm): chỉ 6 hàm chạm giới hạn zone 24, cả 6 nằm trong `tests/` và được viết ra để kiểm giới hạn; 1 hàm vượt 24 biến bóng (`E0702_ghost_limit_stale_ghost`). Không tệp nào ngoài `tests/` chạm giới hạn. CHƯA KIỂM: kiểm cả gói bằng `rig` (nhiều mô-đun, edition 2). Kết luận: chưa có lý do nâng giới hạn.

## ADR-C19 — Phương thức của lát gọi được trên mảng (2026-12-24; lệnh coordinator: sửa từ chối oan không cần cú pháp mới)
**Bối cảnh (khảo sát ~120 chương trình):** nhóm bị từ chối oan lớn nhất là `a.len()`, `a.sort()`… với `a: [T; N]` (E0309): 5 ca; Rust nhận. Người viết phải gõ `(&!a[0usize..N]).sort()`.
**Quyết định:** chuỗi autoderef của người nhận phương thức thêm `[T]` SAU `[T; N]` (mọi phương thức của chính kiểu mảng vẫn thắng). Chọn được phương thức của lát ⇒ M5 mượn mảng (`&`/`&!` theo `self`) rồi ép unsize như ADR-C15, mượn hai pha như cũ; M6/M7 không đổi. `&!self` cần chỗ `μ` (E0308). `Tx::term` (M8): `a.len()` của mảng là hằng `N`, nên `⟳ i < a.len()` tự suy được biến thể.
**Chỉ nới:** chương trình trước đây đỏ E0309 nay được kiểm như dạng viết tay; không chương trình đang xanh nào đổi nghĩa (trước đó không có phương thức nào để chọn). Cả hai edition.
**Kèm theo:** `⌥` trên đối tượng đã lỗi không còn chồng E0305 `{lỗi}` lên trước lỗi gốc (chỉ khi đã có lỗi).
**Bằng chứng:** `tests/pass/slice_methods_on_arrays.gt`; `tests/fail/{E0308_sort_on_immutable_array,E0403_array_method_while_element_borrowed,E0404_array_method_returns_reference_to_local,E0701_array_len_loop_stands_still,E0309_match_on_missing_method_reports_only_the_method}.gt`. Đối chiếu một lần (không commit): 1 500 chương trình ngẫu nhiên so dạng `a.m()` với `(&[!]a[0..N]).m()`: cùng mã lỗi, cùng kết quả. Đột biến tay: mượn BẢN SAO của mảng ⇒ mẫu E0403 được nhận và 63/100 chương trình lệch.

## ADR-C20 — Đánh chỉ số trên `Vec` (2026-12-24; lệnh coordinator: sửa từ chối oan không cần cú pháp mới)
**Bối cảnh:** `v[i]` với `v: Vec<T>` bị E0301; phải viết `v.as_slice()[i]`, `v.get(i)` hoặc lấy `as_mut_slice()` ra biến để ghi.
**Quyết định:** `v[i]` ≡ `(*v.as_slice())[i]` (cả `v[a..b]`). Khi chỗ đó bị ghi, mượn `&!` hay làm người nhận `&!self` thì ≡ `(*v.as_mut_slice())[i]`, và đòi chính `v` ghi được. M4 ghi lời gọi ở nút chỉ số, M5 mượn `v` theo đúng kiểu người nhận; kiểm biên, mượn: y hệt dạng viết tay, không luật mới ở M6/M7.
**Thứ tự khi ghi** (`v` là đường `biến.trường…`): chỉ số (tính một lần), kiểm biên, giá trị, rồi mượn `&!` lại, kiểm biên lại và ghi. Vì vậy `v[i] ← v[j] +% 1` hợp lệ; giá trị làm `Vec` ngắn đi thì abort `index_out_of_bounds`; giá trị gán lại con trỏ mà `v` đi qua là E0403. Chỉ số, giá trị và guard không được gán lại con trỏ mà `v` đi qua (E0403/E0406), như mảng: M5 nhớ ô lát → chỗ của `v` và kiểm cả `v`. Gốc khác (có chỉ số, lời gọi: `a[k].v[i]`, `v[i][j]`) đi đường thường: mượn `&!` trước khi tính giá trị, nên giá trị không đọc được `v` (E0403, tính ra biến trước).
**Bằng chứng:** `tests/pass/{vec_index_reads,vec_index_writes}.gt`; `tests/fail/{E0308_write_through_vec_index,E0308_unique_borrow_of_vec_element,E0403_push_while_vec_element_borrowed,E0403_write_vec_while_element_borrowed,E0403_vec_write_value_rebinds_root}.gt`. Đối chiếu một lần (không commit) với dạng viết tay `as_slice`/`as_mut_slice`: xem thân commit. Đột biến tay: mượn BẢN SAO của `Vec` ⇒ mẫu E0403 được nhận.

## ADR-M8-03 — Bước tiến bằng biến hoặc kết quả hàm: `v ← v + r` giữ quan hệ zone (2026-12-24; lệnh Giang "phát triển tiếp Grit")

**Bối cảnh.** `i ← i + s` hay `i ← i + f(..)` bị E0702 dù `⊳ s >= 1` hoặc `⊲ result >= 1` (`KNOWN_LIMITATIONS`, dogfood JSON (b)). Gán có vế phải chứa chính `v` và một biến khác làm zone quên mọi quan hệ của `v`, gồm quan hệ với biến bóng.

**Quyết định** (mở rộng R9 §3, cùng công tắc `set_sum_rel`). Vế phải tuyến tính `v + r` (`v` hệ số đúng +1; `r` là hằng và `±x` khác `v`): dịch quan hệ zone của `v` trong khoảng của `r`, đọc ở trạng thái TRƯỚC phép gán. Phía không hữu hạn hoặc ngoài `i128` thì bỏ cận phía đó.

**Vì sao đúng.** Hạng tuyến tính chỉ tới đây khi giá trị là số học toán học (đường tràn đã abort; `+%`/`+|` không vừa kiểu chỉ cho khoảng). Khi đó `v_mới − v_cũ = r ∈ khoảng(r)`, đúng phép `Zone::shift_range` đã dùng cho `v ← k·v + c`.

**Phạm vi.** Không thêm nguồn sự kiện nào: bước dương phải tới từ khoảng sẵn có (hằng, `⊳`, nhánh, `⊲` của hàm gọi). Vì là luật của M7 nên nghĩa vụ số học cũng có thể được chứng minh thêm; phán quyết trên corpus hiện có không đổi.

**Kiểm chứng.** `gt-term/tests/variable_step.rs` (đỏ trước khi sửa: 3 ca nhận); `variable_step_oracle.rs` (3000 chương trình mặc định, chạy thêm 40.000: mọi chương trình được nhận đều dừng trong thông dịch MIR với mọi tham số trong `⊳`, gồm `⊡`, `⊠`, cận bị sửa trong vòng, hậu điều kiện yếu, `+%`); corpus 1.701 tệp và gói trùng từng byte chẩn đoán. Đột biến phần mới (`tools/mut.py`, 100% tự động): xem `docs/MUT_M8_03.jsonl`; đột biến sống duy nhất trong phần mới (`*s > 0` → `>=`) tương đương vì hệ số là ±1.

## ADR-M8-04 — Nghĩa vụ biến thể được thử lại trên từng đường vào cạnh lùi (2026-12-24)

**Bối cảnh.** Vòng `⎇ c { i ← i + 1 } ⇝ { j ← j − 1 }` với `↓ j − i` bị E0702 dù mỗi nhánh đều giảm: hợp zone ở điểm nối làm mất quan hệ giữa `j − i` và biến bóng (hợp khoảng từng cặp, không giữ được "một trong hai vế giảm"). Khảo sát 65 chương trình: trộn mảng, hai con trỏ, zigzag đều trượt vì vậy.

**Quyết định.** Chỉ cho nghĩa vụ biến thể KHÔNG chứng minh được trên trạng thái đã hợp: tính lại trạng thái vào khối theo từng đường đi ngược (tối đa 4 khối, 16 đường; dừng ở đầu vòng lặp), giải lại nghĩa vụ trên mỗi đường. Mọi đường đều chứng minh được thì thay nghĩa vụ cũ bằng các nghĩa vụ theo đường; một đường trượt thì giữ nguyên lỗi.

**Vì sao đúng.** Hợp các trạng thái theo đường vẫn phủ mọi trạng thái thật ở khối (mỗi lần thực thi đi qua đúng một đường), và trạng thái ở điểm cắt là bất biến đã hội tụ. Biến thể giảm và bị chặn dưới trên mọi đường thì giảm và bị chặn dưới ở mọi vòng. Mỗi nghĩa vụ theo đường vẫn qua bộ chứng minh như cũ (zone tìm, kernel quyết định).

**Phạm vi.** Không tách nghĩa vụ số học hay chỉ số mảng, không đổi bất biến của vòng lặp. Chỉ có thể đổi đỏ thành xanh.

**Kiểm chứng.** `gt-term/tests/branch_variant.rs` (2 ca đỏ khi tắt tách đường; ca âm: một nhánh đứng yên, đi ngược, đổi cùng chiều); `branch_variant_oracle.rs` (rẽ nhánh lồng nhau, `⊡`/`⊠`; 3000 chương trình: nhận 1354, bác 1646, mọi chương trình được nhận đều dừng với mọi tham số). Đột biến (`tools/mut.py`, 100% tự động, `docs/MUT_M8_04.jsonl`): 42, bắt 24, không biên dịch 2, sống 16. Ba đột biến ở điều kiện `proved` (`&&`→`||`, `all`→`any`, `true`) không đổi phán quyết vì nghĩa vụ theo đường bị trượt vẫn nằm lại và làm vòng bị bác; `>`→`>=` chỉ khác khi không đường nào tới cạnh lùi (cạnh chết). Còn lại chỉ đổi giới hạn tách, độ chính xác hoặc chi phí: trạng thái thu được vẫn phủ mọi trạng thái thật.

## ADR-C21 — Thứ tự khởi tạo giữa các `■` không phụ thuộc nhau (2026-12-24; Giang giao kiến trúc sư phân tích và chọn)

**Bối cảnh.** §16 chỉ nói phụ thuộc khởi tạo trước. Phần còn lại LLVM theo chỗ nhắc đầu tiên khi hạ mã, GLIR theo tên. Khác biệt quan sát được: hai khởi tạo cùng abort báo hai lý do khác nhau; hai khởi tạo cùng sửa một `Atomic` nhận giá trị khác nhau.

**Quyết định.** Mỗi lần khởi tạo static khai báo sớm nhất trong số các static đã đủ phụ thuộc. Trong tệp theo văn bản, giữa các tệp theo tên module. Một hàm dùng chung `gt_mir::static_order::static_init_order`; mỗi backend và thông dịch vẫn tự tính quan hệ phụ thuộc.

**Vì sao.** Đổi tên không đổi hành vi (theo tên thì có). Thêm hay bớt một chỗ nhắc trong `main` không đảo thứ tự (theo chỗ nhắc thì có). Người đọc thấy thứ tự từ trên xuống; Go dùng cùng luật. Luật chỉ dựa vào quan hệ "cần", nên cạnh trực tiếp và bao đóng bắc cầu cho cùng kết quả, khác với duyệt sâu.

**Đánh đổi.** Chuyển chỗ một dòng khai báo có thể đổi lý do abort. Đổi tên tệp cũng vậy.

## ADR-M8-05 — Chặn phân tích vòng lặp không hội tụ (2026-12-24; lệnh coordinator: ca kiểm 13 giây)

**Bối cảnh.** Một vòng rẽ nhánh lồng nhau dài vài dòng mất ~13 giây: `fixpoint` chạy hết `MAX_BLOCK_STEPS` = 400 000 rồi bỏ mọi quan hệ (`N0605`). Cận `j − n ≤ c` mất ở cạnh lùi được đóng bao (`close`) dựng lại qua biến thứ ba ở phép hợp của cạnh vào, lớn thêm vài đơn vị mỗi vòng; `tightened_zone` (R9 §6b) cũng dựng lại cận từ khoảng.

**Quyết định.** Quá `STALL_STEPS` = 20 000 bước thì đầu vòng lặp dùng widening chặt (không làm chặt zone trước) trên MỌI cạnh vào: ô quan hệ đã mất không có lại, nên chuỗi trạng thái ở đầu vòng hữu hạn.

**Vì sao đúng.** Widening chỉ làm trạng thái yếu đi; trạng thái cuối vẫn qua `check_post_fixpoint` độc lập như cũ.

**Bổ sung 2026-12-25 (FB-WIDEN-1).** Nay mỗi đích chỉ được làm chặt zone trong 8 lượt đầu (`TIGHT_VISITS`), ở cả phép hợp lẫn widening, nên chuỗi thường đã hữu hạn trước ngưỡng này. `STALL_STEPS` giữ làm lưới cuối vì nó còn mở rộng ở cạnh KHÔNG lùi vào đầu vòng.

**Phạm vi.** Hàm hội tụ trong 20 000 bước không đổi gì (ca lớn nhất trong corpus: 4 799 bước; chẩn đoán 1 776 tệp và gói trùng từng byte). Hàm không hội tụ: trước đây hết ngân sách và mất MỌI quan hệ, nay hội tụ và giữ phần còn lại, nên chẩn đoán có thể đổi theo hướng chứng minh được nhiều hơn (mất `N0605`). Hàm hội tụ thật giữa 20 000 và 400 000 bước (không có trong corpus) có thể kém chính xác hơn.

**Kiểm chứng.** `gt-oblig/tests/analysis.rs::nested_branch_loop_converges_within_the_step_budget` (đỏ khi tắt); ca ~13 s còn dưới 1 s; `branch_variant_oracle` 3000 chương trình.

## ADR-M8-06 — Chia đôi giữ `lo ≤ mid < hi` (2026-12-24; lệnh coordinator: nhóm tìm nhị phân)

**Bối cảnh.** `bsearch`, `bsearch_incl`, `rec_bsearch` bị E0702 dù đúng.

**Quyết định** (ba chỗ, đều ở M7):
1. Số bị chia của `/`, `%` đọc khoảng cả qua quan hệ zone (`eval_term_zone`): `lo < hi` ⇒ `hi − lo ≥ 1`.
2. Sự kiện thương/dư (`q < hi − lo`) được giữ trong `facts`, không chỉ đưa vào zone (zone không giữ được ba biến): `mid := lo + q` thế ra `mid < hi` (R9 §3b).
3. `a ≠ b` khi đã biết `a ≤ b` ⇒ `a < b` (và đối xứng).

**Vì sao đúng.** (1) zone là biên ngoài đúng. (2) sự kiện nói về giá trị hiện tại, bị `purge` khi biến nó nhắc bị gán. (3) số nguyên: `a ≠ b ∧ a ≤ b ⇔ a < b`.

**Phạm vi.** Chỉ thêm sự thật; chẩn đoán trên 1 776 tệp và gói trùng từng byte.

**Kiểm chứng.** `gt-term/tests/midpoint.rs` (3 ca đỏ trước khi sửa; ca âm: `lo ← mid`, `hi ← mid + 1`, chia làm tròn lên, `≠` không kèm `≤`); `midpoint_oracle.rs` (chạy thêm 30 000 chương trình: nhận 5 166, mọi chương trình được nhận đều dừng). Đột biến (`tools/mut.py`, `docs/MUT_M8_06.jsonl`): 20, bắt 14, không biên dịch 4, sống 2 lúc đo; một (`else if true`, không đúng đắn) đã được thêm ca giết, một (`dead = true` → `false`) tương đương vì `a < b` ngay sau đó làm trạng thái chết.


## ADR-M8-07 — Độ dài lát con (2026-12-24; lệnh coordinator: `rec_slice`, `rec_slice_half`)

**Bối cảnh.** `f(&s[1..])`, `f(&s[..m])` bị E0702 dù đúng: tạm chứa lát con không mang quan hệ nào với `s.len()`.

**Quyết định** (M7, `assign_local`): khi đích là tham chiếu lát có nguyên tử độ dài riêng, gán độ dài từ vế phải thay vì chỉ quên: `&x[a..b]` dài `b − a` (`b` vắng = `x.len()`); tái mượn, sao chép, ép mảng thành lát giữ độ dài. Tái mượn hay chép THẲNG một tham số lát thì không gán: đó là chỗ của cờ nghiên cứu R9 §2 (`set_deref_write_len`, mặc định tắt), giữ nguyên hành vi (`r9_deref_write_len.rs` đỏ khi bỏ điều kiện này). Không đọc được thì quên như cũ. Nguyên tử dùng chung với bản tái mượn khác (chỉ khi `VEC_LEN`) vẫn chỉ quên.

**Vì sao đúng.** `Assert` biên đứng trước lát con nên khi câu lệnh chạy, `0 ≤ a ≤ b ≤ x.len()`. Độ dài mới tính trên trạng thái trước phép gán (kể cả `t ← &t[1..]`). Local bị mượn `&!` không có nguyên tử.

**Phạm vi.** Chạm cả M7: trên 1 776 tệp và gói, 8 tệp bớt ghi chú giữ kiểm (N0602, N0604, N0901), không tệp nào thêm chẩn đoán hay đổi phán quyết. Đây là đầu ra ĐỔI, khác ADR-M8-06.

**Kiểm chứng.** `gt-term/tests/subslice.rs` (3 ca đỏ trước khi sửa; ca âm: `&s[0..]`, `&s[..len]`, `&*s`, `&s[k..]`, chia đôi khi độ dài có thể là 1, gán lại bằng lát gốc). So `--checks=all` với `--checks=proven` trên chương trình ngẫu nhiên có lát con, gán lại và đọc chỉ số: 6 000 chương trình sinh ra, không lệch.
Đột biến (`tools/mut.py`, `docs/MUT_M8_07.jsonl`, 100% tự động): 11, bắt 7, sống 4 lúc đo. Ba cái nằm trên dòng `retain_atoms` cũ (không phải mã mới). Cái còn lại (`!q.projection.is_empty()` → `false`, không đúng đắn: lấy độ dài lát ngoài cho phần tử) đã được thêm ca giết (`t ≔ v[0]`).

## ADR-M8-08 — Cận vòng lặp là một thương (2026-12-25; lệnh coordinator: mục tiếp theo trong khảo sát từ chối oan)

**Bối cảnh.** `⟳ i < n / 2 { … i ← i + 1 }` (vòng đảo mảng) bị E0701, ghi `↓ n - i` thì E0702. Tạm chứa `n / 2` chết (`StorageDead`) trước khi rẽ nhánh, nên định nghĩa của điều kiện `i < t` bị xoá cùng nó.

**Quyết định.**
1. (M7) `StorageDead` của tạm là đích của `/`, `%` mà còn được một định nghĩa khác nhắc tới thì không quên. `StorageLive`/phép gán kế tiếp vẫn quên như cũ.
2. (M8) Vòng không có `↓`: điều kiện mà vế phải là `x / c` thêm ứng viên `x − a`. Chỉ là ứng viên, M7 vẫn phải chứng minh giảm và không âm.

**Vì sao đúng.** (1) sự kiện về giá trị cuối của tạm vẫn đúng cho tới khi nó được gán lại. (2) ứng viên không mang thẩm quyền chứng minh.

**Thu hẹp (đo được).** Giữ tạm cho MỌI định nghĩa nhắc nó làm yếu phép chứng minh khác (hai ca `danger_decisions`, `lib/datetime` thêm ghi chú): chỉ giữ khi định nghĩa là phép so thứ tự. Sau đó chẩn đoán trên 1 835 tệp trùng từng byte.

**Kiểm chứng.** `gt-term/tests/division_bound.rs` (đỏ trước khi sửa; ca âm: không tiến, lùi, cận đuổi theo bộ đếm). Đột biến (`tools/mut.py`, `docs/MUT_M8_08.jsonl`, 100% tự động): 12, bị giết 9, không hợp lệ 2, còn sống 1 (`any` → `all` trên các định nghĩa đang sống: chỉ khác khi có thêm định nghĩa khác lúc tạm chết; chưa dựng được ca như vậy, CHƯA KIỂM; đổi thành `all` chỉ làm mất phép giữ, không thêm sự kiện).

## ADR-M8-09 — Phép gán đọc quan hệ zone của hiệu (2026-12-25; lệnh coordinator: mục tiếp theo trong khảo sát từ chối oan)

**Bối cảnh.** `⎇ b > a { b ← b - a }` làm mất `b ≥ 1`: `ZoneEnv::assign` lấy khoảng của vế phải từ khoảng RIÊNG của `a`, `b` (`b.lo − a.hi`) dù zone đang biết `a − b ≤ −1`. Thuật toán trừ Euclid vì vậy bị E0702.

**Quyết định.** `assign` dùng `eval_term_zone` (khoảng riêng giao với cận zone của chính biểu thức) thay cho `eval_term`.

**Vì sao đúng.** Hai cận đều là biên ngoài đúng của cùng một giá trị toán học nên giao cũng đúng; giao rỗng (trạng thái chết) trả khoảng thuần. Phép bọc/bão hoà không đi qua đường này (M7 đưa khoảng, không đưa biểu thức).

**Kiểm chứng.** `gt-term/tests/difference_bound.rs` (đỏ trước khi sửa; ca âm: `a ≥ b` rồi `a − b` có thể bằng 0, bước `d` có thể bằng 0). Chẩn đoán JSON trên 1 835 tệp `.gt` trùng từng byte. Đột biến: thay đổi là đúng một tên hàm, đổi ngược lại thì hai ca dương đỏ; không chạy `tools/mut.py`.

**Còn lại.** Bản `⟳ a ≠ b` với `⇝ { b ← b - a }` vẫn bị E0702: zone không giữ `≠` nên ở nhánh sau chỉ biết `a ≤ b`. Cách viết được: `⇝ { ⎇ b > a { … } }` hoặc ghi `a > 0 ∧ b > 0` trong điều kiện vòng.

## ADR-P2-19 — Edition 2, lô 7: phương thức mặc định trong trait (2026-12-24; win chọn "Làm cả hai" trên thẻ quyết định)

**Bối cảnh.** `⊏ T { ƒ m(self: &Self) → u64 ! ∅ { … } }` bị E0101; mỗi `⊐` phải viết lại cùng một thân.

**Cú pháp (CHỈ edition ≥ 2, không thêm ký hiệu).** Thành viên trait là `chữ_ký ;` (như cũ) hoặc `chữ_ký { thân }`. Edition 1 giữ lỗi cũ.

**Ngữ nghĩa.** `⊐ T for X` không viết `m` thì `x.m()` chạy thân mặc định với `Self = X`; impl viết `m` thì bản của impl thắng, kể cả khi chính bản mặc định khác gọi `self.m()`. Thiếu hàm KHÔNG có thân vẫn E0311.

**Cách hạ (khác đề xuất "chép vào mỗi impl").** Thân mặc định là MỘT hàm generic theo `Self` với ràng buộc `Self: T`; `resolve_trait_method` trả (nút thành viên trait, `[X] ++ đối số của phương thức`) khi impl được chọn không có `m`. Lý do bỏ cách chép: (1) thân chép vào impl sẽ phân giải tên theo module của impl, không phải của trait; (2) thân không impl nào dùng sẽ không được kiểm; (3) mỗi bản chép cần một bộ `NodeId` riêng vì bảng kiểu khoá theo nút. Với cách này thân được kiểm đúng một lần (kiểu, mượn, hiệu ứng) như hàm generic, và đơn hình hoá sinh bản cho từng kiểu.

**Kiểm dừng.** Mỗi impl cụ thể không viết `m` được gieo một instance của thân mặc định (kiểm như viết tay, kể cả khi chưa ai gọi). Các tầng xấp xỉ "mọi impl" (đồ thị bảo thủ, `spawn` trong hợp đồng, hàm thuần của hợp đồng) dùng chung `TypeDb::trait_method_nodes`, gồm cả thân mặc định. Đồ thị instance đi qua `resolve_trait_method` nên cạnh tới bản mặc định và từ bản mặc định tới bản ghi đè được thấy. Đồ thị nút bảo thủ (khi không dựng được đồ thị instance) phải thêm thân mặc định vào tập đích của lời gọi trait. Đệ quy đi qua bản mặc định bị đối xử như đệ quy qua impl viết tay: phải bị bác trừ khi khai `div`.

**Bổ sung (2026-12-25, sau PR 59).** (1) Trait chưa có impl nào: `self.m()` trong thân mặc định là cạnh của đồ thị instance, nên đệ quy ở đó bị E0703 như trong hàm generic chưa gọi. Trait đã có impl mà mọi impl đều ghi đè thì thân mặc định là mã chết, không thêm cạnh (thêm sẽ bác oan cặp `a`/`b` mà mỗi impl viết một nửa). (2) Instance gieo từ thân mặc định không tính vào cận số nút của đồ thị instance (chặn trên riêng: 10 lần cận), để chương trình nhiều impl không bị lùi về đồ thị bảo thủ rồi bác oan đệ quy theo cấu trúc kiểu; quá cả chặn đó thì vẫn lùi (fail-closed). Đột biến (`tools/mut.py`, `docs/MUT_P2_19_SEEDS.jsonl`, 100% tự động): 11, bị giết 10, còn sống 1 (số đếm gieo trừ thay vì cộng); đã thêm ca thử, áp lại đột biến đó bằng tay: bị giết.

**Giới hạn bản đầu (fail-closed).** Thành viên trait có thân không được mang hợp đồng `⊳ ⊲ ⋈` (E0311): hàm gọi qua trait không có điểm gọi để kiểm `⊳`. Trait trong lib/core và prelude không dùng.

**KHÔNG làm:** gọi tường minh bản mặc định từ bản ghi đè, supertrait, generics của trait.

**Đột biến (tools/mut.py, mọi ca tự động; `docs/MUT_P2_19.jsonl`).** 44 đột biến trên các dòng mới: 29 bị giết, 14 còn sống, 1 không hợp lệ. Còn sống: `traits.rs:165` (`unsize` bị ghi đè ngay sau đó); `traits.rs:202` (impl của trait không tồn tại đã bị bác trước); `gt-term/lib.rs:706,708,709,715` (không gieo instance cụ thể thì vòng "mẫu generic" bên dưới vẫn đưa thân vào đồ thị; lập luận, chưa chứng minh tương đương); tám ca ở `gt-term/lib.rs:727` (điều kiện có từ trước, chỉ thêm `seeded`) mới chạy với bộ `trait_default`, CHƯA KIỂM với bộ gt-term.

## ADR-C23 — `⟳ x in mảng` lặp theo giá trị (2026-12-25; lệnh coordinator: sửa từ chối oan không cần cú pháp mới)
**Bối cảnh:** `⟳ x in a` với `a: [T; N]` bị E0301; phải viết `⟳ r in &a` rồi `x ≔ *r`.
**Quyết định:** khi `T: Copy`, `⟳ x in e` với `e: [T; N]` chép `e` vào một tạm TRƯỚC vòng lặp, rồi mỗi vòng chép `tạm[i]` vào `x: T`. Thân vòng ghi vào `e` không đổi dãy đang lặp (như Rust). `T` không `Copy`: E0309, lặp qua `&e` (lặp theo giá trị có move cần luật drop cho mảng dùng dở, chưa làm). Cả hai edition.
**Chỉ nới:** chương trình trước đây đỏ E0301 nay được nhận; không chương trình đang xanh nào đổi nghĩa. Không thêm nguyên thủy MIR: dùng `Len`/`Index` như vòng trên lát, backend không đổi.
**Bằng chứng:** `tests/pass/for_array_by_value.gt`; `tests/fail/{E0309_for_value_over_array_of_non_copy,E0403_for_value_over_array_while_uniquely_borrowed}.gt`.

## ADR-M8-10 — Ép kiểu nới rộng trong `↓` và điều kiện vòng (2026-12-25; mục tiếp theo trong khảo sát từ chối oan)

**Bối cảnh.** `⟳ w < n as u64 ↓ n as u64 - w` bị E0702: bộ đọc biểu thức của M8 không nhận `as`.

**Quyết định.** `e as T` được đọc là `e` khi cả hai là số nguyên và ép NỚI RỘNG (cùng dấu và không hẹp đi, hoặc không dấu sang có dấu rộng hơn). Mọi ép khác vẫn không đọc được.

**Vì sao đúng.** Ép nới rộng giữ nguyên giá trị toán học, mà biến thể được chứng minh trên giá trị toán học.

**Kiểm chứng.** `gt-term/tests/cast_variant.rs` (đỏ trước khi sửa; ca âm: thu hẹp, đổi dấu cùng số bit, vòng không tiến). Chẩn đoán JSON trên 1 835 tệp `.gt` trùng từng byte. Đột biến (`tools/mut.py`, `docs/MUT_M8_10.jsonl`, 100% tự động): 11, bị giết 10, còn sống 1 (`>=` → `>`, tức từ chối ép sang chính kiểu đó); đã thêm ca thử và chạy lại đột biến đó: bị giết.

## ADR-M8-11 — Biến `μ` lấy từ `len()` giữ tên của chính nó (2026-12-25; tìm nhị phân, do luồng pattern báo)

**Bối cảnh.** `μhi ≔ a.len(); ⟳ lo < hi { mid ≔ …; một nhánh bất kỳ; … hi ← mid }` bị E0701/E0702, còn `n ≔ a.len(); μhi ≔ n` thì xanh.

**Nguyên nhân.** M7 gắn cho đích của lời gọi `len()` định nghĩa "bằng nguyên tử độ dài" kể cả khi đích là biến `μ`. Lượt đầu, `lo < hi` được ghi thành `lo < len(a)`; sau `hi ← mid` là `lo < hi`; điểm hợp lấy giao nên mất cả hai.

**Quyết định.** Chỉ đích gán đúng một lần (tạm, giá trị trả về, biến bất biến) mang định nghĩa đó, như mọi phép gán khác. Quan hệ `hi = len(a)` vẫn nằm trong zone. Biến NGOÀI zone, hoặc nguyên tử độ dài ngoài zone (hàm gần hay quá 24 biến), thì biến vẫn mang định nghĩa như cũ, nếu không thì mất quan hệ và phép kiểm biên đã chứng minh quay lại (đo được ở 22 biến).

**Kiểm chứng.** `gt-term/tests/length_bound.rs` (đỏ trước khi sửa; ca âm: `lo ← mid` đứng yên, `hi` bị đặt lại). Chẩn đoán JSON trên 1 851 tệp `.gt` trùng từng byte.
 Đột biến (`tools/mut.py`, `docs/MUT_M8_11.jsonl`, 100% tự động): 4, bị giết 2, còn sống 2 (`true` và `&&`→`||`: cả hai là "biến bất biến cũng không mang định nghĩa"; chưa dựng được chương trình thấy khác biệt, CHƯA KIỂM; chiều này chỉ làm mất chính xác, không thêm sự kiện).

**Sửa sau (M8-08, M8-10, 2026-12-25; do bot xét PR 60 gợi ý tệp).** Ứng viên mới chiếm thêm biến bóng (ngân sách 24 của cả hàm): hàm 9 vòng `i < k ∧ i < n / 2` (hoặc `… < m as u64`) đang qua trên main thành E0701. Nay ứng viên có được nhờ thương hoặc ép kiểu chỉ dùng khi điều kiện không cho ứng viên nào khác, nên vòng trước đây có ứng viên giữ nguyên chi phí. Đánh đổi: vòng mà chỉ ứng viên mới chứng được nhưng có vế khác cho ứng viên cũ thì vẫn E0701 (như trên main), viết `↓` là qua.

## ADR-M8-12 — Độ dài của lát nằm trong trường (2026-12-25; ủy quyền "làm theo bạn thấy tốt nhất")

(Số M8-08 đến M8-10 thuộc PR 60, M8-11 thuộc PR 62. Commit đầu của việc này còn ghi số cũ M8-11.)

**Bối cảnh.** `⟳ x.i < x.d.len() ↓ x.d.len() - x.i` bị E0702, và `self.i`, `self.d` không dùng được trong `↓`. Gần như mọi bộ phân tích viết bằng struct đều cần cả hai.

**Quyết định.** Mỗi trường kiểu `&[T]`/`&str` có thêm một biến: độ dài của lát nó trỏ tới (`f + FIELD_LEN` trong họ biến trường có sẵn). Biến này theo đúng luật của biến trường nguyên: local bị mượn `&!` thì không có biến; ghi cả local, ghi qua phép chiếu khác, lời gọi hay hết sống thì quên; ghi đúng trường đó thì gán độ dài mới nếu biết (`&x.d[1..]`), không thì quên. Biến tạm giữ tham chiếu lát mang luôn độ dài đó (`Def::Len`) để `x.d.len()` đọc lại được sau khi tạm mượn đã chết. Trường mảng dùng hằng của kiểu.
Tối đa `FIELD_EXTRA_MAX` = 8 biến loại này, gồm cả trường nguyên của cùng chỗ, được vào zone ngoài ngân sách. Nhờ vậy `x.i < x.d.len()` bỏ được kiểm tra của `x.d[x.i]`.

**Ghi sâu hơn một trường.** Trước đây `x.d[i] ← e` quên mọi trường của `x`. Nay `x.d[i]`, `x.d.g` chỉ quên trường `d`; khi `d` là tham chiếu thì lần ghi rơi vào chỗ nó trỏ tới nên không trường nào của `x` đổi. Con trỏ thô, `Deref` thứ hai, biến thể enum vẫn quên tất cả.

**Vì sao đúng.** Độ dài của lát là một phần của con trỏ béo nằm trong trường, nên nó chỉ đổi khi chính trường bị ghi. Đó là điều kiện mà biến trường nguyên đang dựa vào.

**Không làm.** Trường `Vec` (theo dõi độ dài `Vec` đang ở sau cờ R9, mặc định tắt); trường lồng `x.a.d`; `↓` ở chữ ký hàm.

## ADR-M8-13 — Hậu điều kiện được thử lại trên từng đường vào `Return` (2026-12-25; ủy quyền "làm theo bạn thấy tốt nhất")

**Bối cảnh.** `⎇ c { a } ⇝ { b }` với `⊲ result == a ∨ result == b` đúng trên từng đường nhưng không trên trạng thái đã hợp, nên bị giữ kiểm lúc chạy (N0902). `clamp` và hàm tìm chỉ số (`⊲ result <= s.len()`, trả sớm trong vòng lặp) cũng vậy.

**Quyết định.** Như ADR-M8-04 làm cho biến thể: khi một hậu điều kiện không chứng minh được ở khối `Return`, M7 đánh giá lại nó trên từng đường đi ngược (cùng giới hạn `SPLIT_DEPTH`, `SPLIT_PATHS`). Chỉ khi MỌI đường đều chứng minh được thì nghĩa vụ cũ được thay bằng các nghĩa vụ theo đường; chỉ nghĩa vụ đầu giữ chỗ chèn kiểm tra của chế độ `--checks=all`. Giá trị trả về của hàm có `⊲` được vào zone ngoài ngân sách, để `result ≤ s.len()` sống qua lúc biến cục bộ được trả về hết sống.

**Vì sao đúng.** Hợp các trạng thái theo đường vẫn phủ mọi trạng thái thật ở khối (cùng lý lẽ ADR-M8-04); mỗi nghĩa vụ theo đường đi qua kernel như mọi nghĩa vụ khác.

**Không đổi.** Chương trình không bị từ chối thêm. Hậu điều kiện sai trên một đường vẫn là N0902. Đo trên kho: không tệp nào đổi phán quyết, 27/42 gói bớt ghi chú giữ kiểm.

**Kiểm.** `crates/gt-driver/tests/post_paths_oracle.rs` (hàm ngẫu nhiên, đúng bộ chứng minh của `gritc`, `Checks::All` rồi thông dịch mọi đầu vào nhỏ). Đột biến tay: chỉ xét một đường ⇒ oracle báo âm tính giả; bỏ tách đường hoặc bỏ `_0` khỏi zone ⇒ danh sách phải-chứng-minh đỏ.

### LENV (2026-12-26) — cận là độ dài Vec bất biến

Với `i: usize` và `i < v.len()`, M8 chỉ thêm ứng viên khi đích gọi đã giải đúng là `$prelude::Vec<T0>::len`. Gốc phải là biến hoặc tham số bất biến, không qua `&!`. Cho phép Vec sở hữu, `&Vec` và trường một tầng chứa Vec trực tiếp. Theo luật mượn, không thể thay gốc hoặc lấy quyền sửa Vec qua các đường này. Gốc khai báo `μ` vẫn bị loại dù chỉ sửa trước vòng.

Ứng viên là `usize::MAX − i` trong số nguyên toán học. Cận cố định này bao phủ mọi độ dài Vec và không cần giả định mới về bộ nhớ trong M7. Như cũ, M7 phải chứng minh biến thể không âm tại đầu vòng và giảm nghiêm ngặt trên mọi cạnh lùi.

## ADR-M8-14 — Vòng `⟳ a ∨ b` chứng minh `↓` theo từng đường vào thân (2026-12-25; lệnh coordinator: vòng trộn hai dãy)

**Vấn đề.** `⟳ i < n ∨ j < m ↓ (n - i) + (m - j) { ⎇ i < n { i ← i + 1 } ⇝ { j ← j + 1 } }` bị E0702. Lối vào thân là điểm hợp của hai đường (`a` đúng; `a` sai và `b` đúng); zone hợp hai trạng thái nên trong nhánh `⇝` không còn biết `j < m`.

**Quyết định.** Chỉ khi cách thường thất bại, vòng có `↓` của người viết và điều kiện có vế `∨`: chép phần thân sau điểm hợp đầu tiên thành một bản cho mỗi đường vào (`gt-term/src/split.rs`), chạy lại phân tích trên thân đó và CHỈ đọc phán quyết biến thể của vòng này. Mọi nghĩa vụ khác vẫn lấy từ thân gốc; MIR đem dịch không đổi.

**Đúng đắn.** Khối chép nguyên văn, cạnh chỉ đổi đích sang bản chép của chính đích cũ, nên mỗi lượt chạy của thân gốc ứng với một lượt chạy của thân mới. Bất biến của thân mới vì thế đúng cho thân gốc. Chọn điểm tách sai chỉ mất độ chính xác. Tập nghĩa vụ rỗng không được coi là chứng minh.

**Chi phí và trần.** Thêm nhiều nhất MỘT lượt phân tích cho mỗi hàm (tách mọi vòng `∨` cùng lúc), chỉ khi có vòng bị bác. Đính chính 2026-12-25 (rà sau điểm bot nêu trên PR 63): bản đầu bỏ lượt này khi cả hàm cần quá 24 biến bóng, lại đếm trùng theo ứng viên, nên phán quyết của một vòng `∨` phụ thuộc số vòng khác; nay bỏ hẳn điều kiện đó. Tối đa 4 đường vào, 200 khối chép thêm, không tách khi phần chép chứa vòng lồng (vì thế vòng `∨` CHỨA vòng khác vẫn bị bác như cũ). Đính chính 2026-12-25: bản đầu của câu này nói cả vòng `∨` NẰM TRONG vòng khác bị bác; đo lại thì được nhận (`or_split.rs`). Vòng chứa vòng khác chưa làm: phải chép cả sự kiện của vòng trong và chi phí nhân lên theo độ lồng. Không thêm biến bóng, nên vòng đang qua không đổi chi phí (tránh lỗi ngân sách của PR 60).

**Không làm.** Không tự đoán biến thể cho `∨` (vẫn cần `↓`). Tổng BA hiệu `(n - i) + (m - j) + (k - h)` zone không chứng được, kể cả vòng không có `∨`.

**Thời gian check** (release, container 4 nhân đang tải, một lần đo): 6 vòng 0,5 → 0,8 s; 6 vòng mỗi vòng 20 rẽ nhánh 2,5 → 5,7 s; 1 vòng 60 rẽ nhánh 0,23 → 0,48 s; hàm quá 24 biến bóng (đã bị bác) nay chậm gấp đôi, ví dụ 32 vòng 20 rẽ nhánh 11 → 23 s, 64 vòng 16 → 32 s. Bản đầu (mỗi vòng một lượt) tốn 70 s thay vì 3 s ở 32 vòng.

**Đột biến** (`docs/MUT_M8_14.jsonl`): 42 chết, 8 sống, 7 không biên dịch. Tám con sống không đổi tính đúng: hai ở bộ lọc điểm hợp (chỉ độ chính xác), hai ở biên trần 200 khối (CHƯA KIỂM bằng test), một ở phép phòng thủ `ways` nằm trong phần chép, ba chỉ đổi chi phí (chạy lại thừa).

**Đo.** 1851 tệp `.gt`: không phán quyết nào đổi, một thông báo đổi. Test `gt-term/tests/or_split.rs` (5 ca qua, 6 ca bị bác). Săn ngẫu nhiên: xem báo cáo của luồng; chỉ là kiểm thử, KHÔNG phải chứng minh.

## ADR-M8-15 — Ứng viên tự suy cho vòng trộn và `x ≠ 0` (2026-12-25; lệnh coordinator: khảo sát thuật toán viết tự nhiên)

**Vấn đề.** Trộn hai dãy (`⟳ i < a.len() ∧ j < b.len()` hoặc `∨`) và `⟳ y ≠ 0` (gcd) bị E0701 dù chỉ cần viết `↓` là qua.

**Quyết định.** Thêm ứng viên, M7 vẫn chứng minh như mọi ứng viên: (1) điều kiện `∧` cho từ hai hiệu trở lên thì thêm tổng hai hiệu đầu; (2) điều kiện là `∨` của đúng hai phép so sánh (tổng ba hiệu zone không chứng được) thì ứng viên là tổng các hiệu, chứng theo đường vào (ADR-M8-14); (3) `x ≠ 0` thì ứng viên `x`, chỉ khi không có ứng viên nào khác. ADR-M8-14 viết "không tự đoán biến thể cho `∨`"; nay (2) thay câu đó.

**Đúng đắn.** Ứng viên chỉ được nhận khi M7 chứng được nó giảm nghiêm ngặt và không âm trên mọi cạnh lùi; đoán sai chỉ bị bác.

**Chi phí.** (1) dùng đúng biến của hai hiệu nên không thêm biến bóng. (2) và (3) chỉ đoán cho vòng trước đây chắc chắn bị E0701, nên hàm đang qua không đổi; ngoại lệ là chế độ thử nghiệm `--term=ranking`, nơi vòng ấy nay có thể lấy biến bóng của vòng đứng sau.

**Còn thiếu (đo được, chưa sửa).** `⟳ i < a.len() ∨ j < b.len()` mà thân KHÔNG đọc hay ghi phần tử nào vẫn bị bác kể cả khi viết `↓` (đã vậy từ ADR-M8-14); lưu `a.len()`, `b.len()` vào biến trước vòng thì qua.

Cùng loại: `(a ∨ b) ∧ h < k ∧ g < k` (vế `∨` đứng trước HAI vế so sánh) có thể không qua vì chỉ tách điểm hợp đầu tiên; đổi thứ tự vế thì qua. Chỉ là độ chính xác.

**Đột biến** (`docs/MUT_M8_15.jsonl`): 25 chết, 2 sống, 1 không biên dịch. Hai con sống ở `all_discharged` tương đương: `↓` người viết chỉ có một ứng viên.

## ADR-M8-16 — ĐỀ XUẤT (CHƯA DUYỆT, CHƯA VIẾT MÃ): vun đống `root < a.len() / 2` và `2*root + 1 < a.len()` (2026-12-25)

**Đo được** (`gritc check`, thân chỉ đọc):
- `μchild ≔ 2*root + 1; ⎇ … { child ← child + 1 } root ← child` dưới `root < a.len() / 2`: E0701, kể cả với `↓ a.len() - root`.
- Cùng vòng, viết `child ≔ 2*root + 1; root ← ⎇ … { child + 1 } ⇝ { child };` (biến bất biến): QUA.
- Điều kiện chỉ `2*root + 1 < a.len()`: E0701 cả khi viết lại; thêm `∧ root < a.len()` thì qua.

**Nguyên nhân (suy từ các phép thử, chưa soi trong bộ phân tích).** (1) biến `μ` nhận `2*root + 1` rồi gán lại mất quan hệ `child > root` ở điểm hợp; (2) từ `2*root + 1 < len` không suy ra `root < len`. Cả hai nằm ở sự kiện của `gt-oblig/src/analysis.rs`, `gt-term` không thêm sự kiện được.

**Đề xuất.** (1) giữ cận dưới `child ≥ root + 1` khi gán `c*x + d` (c ≥ 1, d ≥ 1, x không dấu) vào biến `μ`; (2) thêm sự kiện `x < y` từ điều kiện `c*x + d < y` cùng dạng, chỉ khi phép nhân và cộng là phép có kiểm tràn. Phải đo ngân sách 24 biến và thời gian check trước khi nhận.

## ADR-M8-17 — `↓` cho phương thức mặc định tự đệ quy (2026-12-25; lệnh coordinator: hạn chế của ADR-P2-19)

**Vấn đề.** Trong thân mặc định `self.m()` là `Callee::TraitMethod`; M7 chỉ sinh nghĩa vụ giảm biến thể cho `Callee::Fn` nên đồ thị coi là cạnh gián tiếp: E0703 dù có `↓`. Riêng cạnh của thân chưa ai gọi (impl generic, trait chưa có impl) lại coi là trực tiếp mà không có nghĩa vụ nào: nhận cả `↓` không giảm (FB-DEFREC-1).

**Quyết định.** Chỉ trong M8, trên bản sao thân mặc định của `m`: lời gọi `m` của chính trait đó với người nhận đúng kiểu `Self` đổi thành gọi thẳng chính thân này. Đúng đắn: thân này chỉ được dùng cho kiểu KHÔNG viết `m`, nên tại kiểu đó `x.m()` chạy lại chính nó. Mọi cạnh qua trait khác là gián tiếp (E0703 nếu trên chu trình).

**Không làm.** Hai phương thức mặc định gọi lẫn nhau, gọi `m` trên kiểu khác `Self`: đích tuỳ impl, vẫn E0703. MIR đem sinh mã không đổi.

**Đột biến** (tools/mut.py, tự động, các dòng mới, bộ `trait_default`): 10 chết, 3 không biên dịch, 2 sống tương đương (bộ lọc `defaults` thừa vì chỉ thành viên có thân mới tới đây; `changed` chỉ tránh chép thừa).


## ADR-M8-19 — Ứng viên tự suy `x` cho `⟳ y < x { x ← y; … }` (2026-12-26; lệnh coordinator: khảo sát từ chối oan)
**Bối cảnh:** lặp kiểu Newton (căn bậc hai nguyên, chia đôi cho tới khi không đổi) viết `⟳ y < x { x ← y; y ← …; }`. Điều kiện cho ứng viên `x − y`, hiệu này không giảm vì `y` được tính lại; đại lượng giảm là `x`. Người viết phải thêm `↓ x`.
**Quyết định:** với một vế điều kiện `y < x` hoặc `x > y` (hai biến nguyên) mà trong hàm có lệnh `x ← y`, thêm ứng viên `x` bên cạnh các ứng viên cũ.
**Đúng đắn:** chỉ là ứng viên. M7 (kernel duyệt) vẫn phải chứng minh `x` giảm nghiêm ngặt qua mọi đường của một vòng và `x ≥ 0`; không có luật chứng minh mới. Lọc theo `x ← y` chỉ để khỏi tốn biến bóng ở hàm khác.
**Không nhận:** `y ≤ x`; đường không thay `x`; `x` tăng lại; số có dấu không có cận dưới (`tests/next_value.rs`).
**Hệ quả:** hàm có mẫu này dùng thêm một biến bóng cho mỗi vòng như vậy.

## ADR-M8-20 — `v := k·y + c` (k ≥ 2) giữ quan hệ giữa `v` và `y` (2026-12-27; lệnh coordinator: vòng lặp bị từ chối oan, FB-SCALEVAR-1)
**Bối cảnh:** `c ≔ 2*i + 1` với `μc`, rồi `i ← c` (vun đống) bị E0702 vì `c` chỉ còn khoảng, mất `c > i`. Viết `i ← 2*i + 1` thì qua.
**Quyết định:** trong `Env::assign`, khi vế phải chỉ chứa một biến zone `y ≠ v` với dạng `k·y + c`, `k ≥ 2`: ghi `v − y ∈ (k−1)·y + c` theo khoảng hiện tại của `y`. Phép nhân, cộng cận dùng `checked_*`; tràn thì bỏ phía cận đó.
**Đúng đắn:** `v − y = (k−1)·y + c` là đẳng thức trên giá trị toán học; đường mà phép toán có kiểm tràn đã abort thì không chạy tiếp. Dạng bọc vòng (`*%`) không tới nhánh này. Đây là mã trong TCB của bộ chứng minh, không phải chỉ của `↓`: cận mới cũng được dùng để xoá check lúc chạy, nên cần đọc chéo.
**Đo:** `env_ref.rs` kiểm vét cạn `u4`, k 2..4, c −3..3, mọi khoảng của `y`. Đột biến riêng trên hàm mới: chỉ `k ≥ 2 → k ≥ 1` sống (k = 1 là quan hệ `y + c` đã ghi trước đó, cận tính ra vẫn đúng).
**Không nhận:** `v` bắt đầu đứng yên được (`2·i` từ 0), số có dấu âm, `c` bị gán lại, `c` tính từ biến khác (`tests/scaled_step.rs`).
**CHƯA KIỂM / CHƯA LÀM:** suy `y < n` từ `k·y + c < n` (ADR-M8-16 phần 2, cần `analysis.rs`). ADR-M8-16 phần (1) được ADR này giải quyết.

## ADR-M8-21 — kết quả lời gọi dùng ngay trong biểu thức giữ được `⊲` (2026-12-28; lệnh coordinator: vòng lặp bị từ chối oan, FB-CALLTEMP-1)
**Bối cảnh:** `e ≔ adv(i); i ← e + 1` được nhận nhưng `i ← adv(i) + 1` bị E0701/E0702: kết quả lời gọi nằm ở biến tạm, miền quan hệ của `gt-oblig` chỉ theo dõi biến có tên (và tạm của `/`, `%`).
**Quyết định:** làm ở `gt-term`, không đụng `analysis.rs`: khi một thân còn nghĩa vụ dừng chưa giải, phân tích thêm một lượt trên bản sao thân, trong đó biến tạm số nguyên nhận kết quả lời gọi được coi là biến bất biến có tên. Chỉ lấy thêm phán quyết "đã giải" của đúng nghĩa vụ đó.
**Đúng đắn:** bản sao tương đương chương trình người dùng viết được (`t ≔ f(..)`), đã được nhận từ trước; theo dõi thêm biến không thêm sự kiện nào không đúng. Không đổi việc xoá check lúc chạy (chỉ `gt-term`). Không nghĩa vụ nào đang qua bị mất.
**Đo:** 20 000 chương trình sinh ngẫu nhiên: nhận thêm 397, không mất cái nào. Lượt riêng 1 084 chương trình mới được nhận, mỗi cái 6 đầu vào, thông dịch: không treo, không lỗi lạ (cùng bộ sinh cho 120 vòng treo thật trong số chương trình bị bác, chạy với `div`). Test: `gt-term/tests/call_result_step.rs`.
**Đo LLVM:** 607 chương trình mới được nhận, 2 428 lần chạy, khớp thông dịch cả đầu ra lẫn mã thoát.
**CHƯA KIỂM:** kết quả lời gọi không phải số nguyên (tuple, `Option`); giá trị đọc từ mảng (`x ← par[x]` dưới `par[x] < x` vẫn bị bác).

## ADR-M7-CONST — hằng `□` biết được lúc biên dịch được coi như số viết thẳng (2026-12-28; lệnh coordinator)
**Bối cảnh:** MIR giữ `□` dưới dạng tham chiếu tới thân hằng và bộ chứng minh không đọc giá trị (trừ cận vòng lặp qua `loop_constants`). Cùng một
chương trình viết số thẳng và viết hằng cho phán quyết khác nhau: `E0901`, `E0601`–`E0604` mất, `↓`/bước vòng lặp dùng hằng bị bác oan, nhánh chết
theo hằng bị `E0601` oan. `□ K: u8 ≔ J + J` tràn vẫn được nhận, chỉ abort lúc chạy.
**Quyết định (bản hai, cùng ngày):** giá trị của `□` kiểu số nguyên, `bool`, `char` lấy bằng cách CHẠY chính thân MIR của hằng bằng bộ thông dịch
(`gt-mir/src/const_values.rs`), sau khi hạ mọi thân; mọi `Const::Item` của hằng đó được thay bằng số trong mọi thân. Không có bản tính riêng, nên
`/`, `%` số âm, `as` có kiểm, `+% +^`, `⎇` cho đúng giá trị lúc chạy. Hằng abort, hết nhiên liệu, có gọi hàm, hoặc phụ thuộc vòng thì giữ là tham
chiếu (chưa biết). `gt-term` đọc cùng bảng đó trong `↓`. Không đụng `analysis.rs`, `collect.rs`, `gt-types`. `■` không đổi.
(Bản đầu dùng hàm tính hằng-làm-pattern của `gt-types`, chỉ có `+ - *`; bỏ.)
**Đổi phán quyết:** hai chiều. Chương trình sai chắc chắn nay bị bác như khi viết số (gồm vi phạm trên một đường mà lần chạy cụ thể không đi tới);
chương trình bị bác oan và kiểm tra lúc chạy không cần thiết nay qua. MIR đổi nên băm của chương trình dùng `□` đổi.
**Đo:** 1.700 biểu thức hằng ngẫu nhiên: giá trị (hoặc việc bị bác) khớp với cùng biểu thức tính lúc chạy bằng LLVM. 1.500 chương trình hai dạng:
0 lệch; 20 chương trình bản cũ chạy xong nay bị bác đều có đầu vào gây abort thật. Test: `gt-driver/tests/const_as_literal.rs`.
**CHƯA LÀM:** `□` có gọi hàm vẫn là giá trị chưa biết. Hằng làm pattern và độ dài mảng vẫn theo hàm của `gt-types` (chỉ `+ - *`).

## ADR-M8-28 — đường đặt cờ rời vòng không phải cạnh lùi (2026-12-29; lệnh coordinator: tự chọn mục ngoài lõi)
**Vấn đề:** `⟳ lo < hi ∧ ¬found ↓ hi - lo { ⎇ … { found ← true; } ⇝ … }` bị E0702, `⟳ ¬done ∧ i < n` bị E0701: đường đặt cờ không làm biến thể giảm, dù lần kiểm điều kiện kế tiếp chắc chắn rời vòng.
**Quyết định:** chỉ khi vòng còn nghĩa vụ chưa được giải, `gt-term` chứng minh lại trên một thân MIR trong đó đường sau phép gán hằng cho biến `bool` được chép ra ngoài vòng, rẽ nhánh đã biết thay bằng nhảy thẳng. MIR được chạy KHÔNG đổi.
**Đúng đắn:** khối chép nguyên văn nên lượt chạy giữ nguyên. Bỏ bản chép nếu chuỗi chép có chu trình, hoặc sau khi chép đầu vòng còn quay lại đầu vòng hay khối gốc trong vòng. Biến bị mượn `&!` không được theo dõi; gán giá trị không biết thì quên giá trị cũ; chỉ biết hằng `true`/`false`, `¬` và bản sao của chúng.
**Giới hạn:** không suy giá trị cờ từ điều kiện rẽ (`⎇ done { … }`), không theo `done ← i == k`. Trần 200 khối chép mỗi đường, 2.000 mỗi thân.

## ADR-M8-30 — vế điều kiện không bao giờ tiến không được che ứng viên của vế khác (2026-12-29; lệnh coordinator: tự chọn dạng từ chối oan)
**Vấn đề:** `⟳ k < n / 2 ∧ n <= s.len()` (vun đống), `⟳ d ≠ 0 ∧ n <= s.len()` bị E0701 trong khi bỏ vế phụ thì qua: vế phụ cho một ứng viên "chính", nên ứng viên dự phòng (thương, `≠ 0`, ép kiểu) của vế tiến thật bị bỏ.
**Quyết định:** ứng viên chỉ gồm local bất biến bị bỏ khi còn ứng viên khác đổi được. Không còn ứng viên nào thì giữ như cũ.
**Đúng đắn:** chỉ đổi tập ứng viên; mỗi ứng viên vẫn phải được M7 chứng minh giảm và không âm.

## ADR-M8-32 — vòng rút `Vec` cho tới rỗng, chứng từ thân phương thức (2026-12-29; lệnh coordinator, FB-DRAIN-1)
`⟳ v.len() > 0usize { v.pop(); }` bị E0701: độ dài `Vec` không có biến trong M7/M8, và `pop` không có `⊲` nói được "ngắn hơn lúc vào".
**Quyết định:** phân tích riêng `gt-term/src/drain.rs` trên MIR, chỉ cho vòng `⟳ c` không có `↓`. Vòng được nhận khi có một `Vec` `v` (local hoặc
`&!Vec`) mà MỌI đường từ đầu vòng về đầu vòng làm `v` ngắn hẳn đi; khi đó `v.len()` là biến thể. Không tin tên hàm: phương thức nhận `v` (gồm `pop`
của std) được kiểm lại từ thân bằng cùng phân tích (ngắn đi, hoặc lúc vào đã rỗng). Chỉ tin năm hàm của prelude (`len`, `truncate`, `reserve`,
`as_slice`, `as_mut_slice`): không hàm nào làm `Vec` dài ra. `push`, gán lại `v`, chuyển `v`/`&!v` đi chỗ khác, phương thức đệ quy hay quá 16 tầng
⇒ không chứng được, xử như trước. Không thêm gì vào phần phải tin ngoài chính mô-đun này (vài trăm dòng), không sửa `analysis.rs`.
**Phần được tin (không kiểm thân), cả năm là hàm nội tại: thân rỗng trong `lib/core/prelude.gt` (D22), backend cài, hợp đồng ở
`docs/TCB_INTRINSICS.md` §B3.** `docs/spec/` KHÔNG mô tả chúng. M7 (`analysis.rs`, `vec_op_of`) đã dựa vào cùng các hợp đồng này.
| Hàm | Điều luật này dựa vào |
|---|---|
| `Vec::len` | trả đúng độ dài, không đổi gì |
| `Vec::as_slice` | không đổi độ dài (lát đúng `len`) |
| `Vec::as_mut_slice` | không đổi độ dài (ghi qua lát không đổi độ dài) |
| `Vec::reserve` | chỉ đổi dung lượng, `len` giữ nguyên |
| `Vec::truncate` | `len ← min(n, len)`, không bao giờ tăng |
Test đỏ khi nghĩa đổi: `gt-driver/tests/drain_trust.rs` (hai backend đo độ dài sau từng hàm; và năm dòng khai báo còn thân rỗng). `push`, `new` và
mọi hàm khác không nằm trong danh sách.
**Luật này DỰA VÀO bảng đó** (coordinator, 2026-12-30: bảng `docs/TCB_INTRINSICS.md` §B3 là tài liệu chính thức của phần tin cậy, nên luật không
mở rộng phần phải tin). Đổi hợp đồng của một trong năm hàm thì phải xét lại ADR này. Các dòng CÓ ĐIỀU KIỆN (Arena dùng chung) nói về bộ nhớ, không
về độ dài: `len` nằm trong chính `Vec`, cấp phát của `Vec` khác trên cùng Arena không ghi vào nó (đo: `drain_trust.rs`, hai `Vec` chung Arena).
**Chỉ chạy khi cần:** điều kiện vòng phải gọi phương thức lên một `Vec`, và chỉ xét các `Vec` đó.
**Phương án đã bỏ:** tin `std::Vec::pop` theo danh tính (rẻ hơn, nhưng mở rộng phần phải tin: việc của chủ dự án).
**Sửa (FB-DRAIN-2, 2026-12-30):** local được coi là `&v`/`&!v` chỉ theo luồng (gán bằng mượn `v` trên mọi đường, chưa bị ghi hay mượn ghi), không theo "có một phép gán như vậy".
**Phần thêm cùng ngày:** (a) `⟳ { ⌥ v.pop() { …, None ↦ { ⊠; } } }`: với mỗi giá trị trả về kiểu enum, ghi lại các biến thể CÓ THỂ có khi `v` chưa
ngắn đi (lấy từ thân phương thức); đi vào nhánh của biến thể khác thì `v` đã ngắn. (b) `v` có thể là trường (`s.items`, `self.stack`): một chỗ đi
từ local gốc chỉ qua `*` và trường; đụng chỗ chứa nó (cả struct) là không chứng được, trường khác thì không liên quan; chỉ số mảng không tính.
**Giới hạn:** vòng có `↓ v.len()`, phương thức qua trait, `Vec` là phần tử mảng: chưa làm.

## ADR-M8-33 — lời gọi trait trên chu trình có đúng một đích được kiểm như lời gọi thẳng (2026-12-30; lệnh coordinator: đệ quy qua trait)
**Vấn đề:** `walk<V: Visit>` gọi `v.visit(…)`, `visit` gọi lại `walk`, mọi hàm có `↓` giảm, vẫn E0703: cạnh trait là gián tiếp vì M7 chỉ sinh nghĩa vụ giảm biến thể cho `Callee::Fn`. Cùng lỗi: hàm trợ giúp generic trên lát (`sum<X: Size>`), hai thân mặc định đệ quy tương hỗ.
**Quyết định:** khi mọi instance (ADR-033 phụ lục) của một lời gọi trait trong thân hàm đều giải ra cùng một `(hàm, đối số kiểu)`, và hai hàm cùng chu trình, M8 đổi lời gọi đó thành `Callee::Fn` trên bản sao của riêng nó (như ADR-M8-17) rồi dựng lại đồ thị. Giữ nguyên (E0703) khi: hai đích trở lên, có instance "mẫu" với đích phụ thuộc kiểu chưa biết, lời gọi trong hợp đồng, qua giá trị hàm hoặc `Drop`. MIR cho codegen không đổi.
**Đúng đắn:** đích duy nhất nên lời gọi thẳng trên bản sao đúng là hàm chạy lúc chạy; phần còn lại là luật biến thể sẵn có (ADR-M8-01). Dựa trên điều đồ thị instance đã phải đúng: nó chứa mọi instance chạy được.
**Thay một phần ADR-M8-17:** vòng qua phương thức khác của trait, hoặc kiểu khác `Self`, nay được kiểm nếu đích duy nhất (không giảm thì E0702).
**Đổi phán quyết:** nhận thêm chương trình dừng; một số chương trình đỏ đổi E0703 → E0702. Ba test cũ đổi kỳ vọng, mỗi test giữ một ca không dừng phải bị bác.
**Còn lại lúc viết:** hai impl cùng được dùng (visitor hai loại): xem ADR-M8-34.
**Giới hạn (phụ thuộc cả chương trình):** "một đích" tính trên mọi instance của chương trình. Một chỗ dùng mới ở tệp khác (ví dụ gọi `walk` với một kiểu có impl `Visit` khác) làm hàm đang được nhận bị E0703. Lời báo nêu tên các đích (tối đa 4 rồi đếm phần còn lại; đường module, kiểu, trait), sắp theo chữ nên không phụ thuộc thứ tự tệp. Chỉ khai báo impl mà không dùng với `walk` thì không đổi gì.

## ADR-M8-34 — lời gọi trait trên chu trình có nhiều đích: kiểm từng bộ đích (2026-12-30; lệnh coordinator: visitor hai loại impl)
**Vấn đề:** `walk<V: Visit>` dùng với hai kiểu vẫn E0703 (ADR-M8-33 đòi đúng một đích), dù tách tay từng kiểu thì được nhận.
**Quyết định:** mỗi instance của thân gọi chọn đích cho mọi lời gọi trait trong thân. M8 gom các bộ đích khác nhau và thêm một bản thân cho mỗi bộ (đúng như thân đơn hình hoá của instance đó), chỉ để sinh nghĩa vụ biến thể của lời gọi đệ quy. Thân gốc vẫn dùng cho vòng lặp. Trần 16 bộ đích mỗi hàm; vượt trần thì E0703, lời báo nêu số bộ và tên đích.
**Đúng đắn:** (1) mỗi instance có đúng một bộ đích nên được một bản sao kiểm đúng nó, cần mọi instance đã biết đích (như ADR-M8-33). (2) Cạnh giữ nguyên biến thể được gộp theo HÀM, không theo bản, nên vòng đi chéo giữa các bản (A → B → A) vẫn bị thấy; gộp như thế chỉ bảo thủ hơn đồ thị instance. (3) Không đổi mọi lời gọi về riêng đích nằm trên vòng: phân tích sẽ dùng `⊲` của impl đó cho lời gọi có thể chạy impl khác.
**Giá:** mỗi bộ đích phân tích thân gọi thêm một lần (và một lần lượt `≤`), tối đa 16 lần cho một hàm.

## ADR-M8-35 — `&!*p` chỉ sống trong một lời gọi (2026-12-30; FB-REBORROW-1)

**Bối cảnh.** M7 bỏ biến trường của mọi local bị mượn `&!` ở bất kỳ đâu trong thân. Một hàm nhận `p: &!Parser`, gọi một hàm con với `p` rồi quét `⟳ p.pos < p.len`, bị E0701, kể cả khi lời gọi đứng sau vòng.

**Quyết định.** Chỉ trong gt-term, chỉ khi cách thường thất bại (`havoc.rs`): nếu mọi mượn `&!` của `p` thoả các điều kiện dưới, phân tích một bản thân trong đó các mượn đó không còn tính là bí danh và `p` bị quên (`StorageLive`) ngay sau mỗi lời gọi nhận nó. Không giả định gì về hàm được gọi: lời gọi nằm trong vòng vẫn làm vòng bị từ chối.

Giả định và chỗ kiểm (test `reborrow_call.rs`):
1. Tham chiếu chết khi lời gọi xong: kiểu trả về, mọi đối số khác, đối số kiểu và kiểu được trỏ tới không chứa `&!`, con trỏ thô, giá trị hàm hay tham số kiểu; hàm được gọi là hàm tên (không phải lời gọi trait).
2. Mượn là một biến tạm, được gán đúng một lần và nhắc đúng một lần nữa, làm đối số.
3. Với `p` là tham chiếu, chỉ tái mượn phần được trỏ (`&!*p`, `&!p.f`), không bao giờ `&!p`: con trỏ không đổi đích.
4. `p` là struct hoặc `&!` struct. Số nguyên và lát không áp dụng (phân tích đệ quy coi tham số không bị mượn là giữ giá trị lúc vào).
5. Một mượn `&!` không đạt thì cả `p` giữ cách cũ.

**Đo.** 20.000 chương trình ngẫu nhiên, 6.533 được nhận, không cái nào chạy không dừng. Cài lỗi "không quên" thì bộ sinh bắt 174/2.000; cài "chỉ quên sau lời gọi đầu tiên" bắt 41/2.000. 5.068 chương trình trong kho: phán quyết không đổi.

**Còn lại.** `s ≔ p.src; ⟳ i < s.len()` vẫn bị từ chối, cả khi không có lời gọi (hạn chế riêng). Lời gọi trong vòng cần hậu điều kiện nói được "không đổi `p.len`, không lùi `p.pos`": chưa có.

## ADR-M8-36 — `x ≤ k * x` sau phép nhân đã kiểm tràn (2026-12-30; FB-SIFT-1)

**Bối cảnh.** Vòng đẩy xuống của đống `⟳ 2*i+1 < m` bị E0701/E0702: miền hiệu không biểu diễn `2*i`, nên không rút được `i < m`.

**Quyết định.** Chỉ trong gt-term, chỉ khi các cách trước thất bại (`scaled.rs`): với phép nhân CÓ KIỂM TRA, kiểu không dấu, một thừa số hằng `k ≥ 1`, bản thân M8 thay phép chép `y = tích` bằng "`y` bất kỳ" rồi thêm rẽ nhánh `x ≤ y` (nhánh sai `Unreachable`). `y` được cấp biến miền. Thêm ứng viên biến thể `m − i` cho vế `k*i + c`, xếp sau mọi ứng viên cũ.

Giả định: phép nhân abort khi tràn (không `*%`, `*|`); kiểu không dấu; hằng ≥ 1; `x` là local trơn khác `y`, không đổi giữa phép nhân và chỗ rẽ. Mỗi giả định có chương trình phá trong `scaled_index.rs`. Ứng viên mới chỉ là đoán, vẫn phải qua kiểm tra biến thể.

**Đo.** Bộ sinh bắt cả ba lỗi cài cố ý (`<` thay `≤`: 8 ca treo trên 1.500; bỏ điều kiện `k ≥ 1`: 19 trên 1.200; bỏ điều kiện không dấu: 3 trên 1.200).

**Còn lại.** `i < s.len() / 2` và hằng ở dạng khác (`i << 1`) không đụng tới.

## ADR-M8-37 — `a +^ b` không dấu viết thành định nghĩa của nó cho nghĩa vụ dừng (2026-12-30; FB-SATSTEP-1)

**Bối cảnh.** Vòng sàng `⟳ m < c.len() { c[m] ← true; m ← m +^ p; }` bị E0701: M7 chỉ giữ một khoảng cho tổng bão hoà, không giữ `m mới > m`.

**Quyết định.** Chỉ trong gt-term, chỉ khi các cách trước thất bại (`saturate.rs`): trong bản thân riêng của M8, `t ← a +^ b` không dấu thành `⎇ a ≤ MAX − b { t ← a + b } ⇝ { t ← MAX }`; nhánh cộng có đúng hình "kiểm tràn rồi chép" của `a + b`. `t` được cấp biến miền.

Giả định duy nhất: đó là định nghĩa của `+^` không dấu, `MAX` theo độ rộng kiểu (usize 64 bit, `semantics.md` §1). Chỉ thêm rẽ nhánh, không bỏ đường chạy nào. Kiểu có dấu, `-^`, `*^` không đụng tới.

**Đo.** `saturating_step.rs` giữ ca phải bác (bước 0, `<=` tới cận trên, có dấu, `-^`, bước bị ghi qua tham chiếu). Bộ sinh chương trình u8: 8.000 chương trình, 485 được nhận mới so với bản trước, không vòng nào treo; lỗi cài (đảo hai nhánh) cho 33 ca treo trên 1.500.


## ADR-M8-39 — bộ soát độc lập cho các phép viết lại chép khối (2026-12-31; lệnh coordinator: ít mã phải tin hơn)
**Vấn đề:** ADR-M8-14 và 28 phán quyết trên một thân MIR đã viết lại. Lỗi trong mã viết lại có thể thành nhận sai, và không gì kiểm riêng nó.
**Quyết định:** `gt-term/copy_check.rs` nhận thân trước và thân sau, không gọi hàm nào của mã viết lại. Nó mô phỏng song song hai thân (bản sau chỉ được chép
khối, đổi tạm sang biến cùng khai báo, và biến `SwitchInt` đã biết cờ thành `Goto`), rồi trả các đầu vòng cũ mà phán quyết trên thân sau dùng được: mọi chu
trình bỏ đầu vòng nằm trong một vòng con, và mọi cạnh về đầu vòng từ khối đầu vòng tới được đều bị đầu vòng thống trị. gt-term chỉ đọc phán quyết của các đầu đó.
**Đúng đắn:** bộ soát chỉ bỏ bớt đầu vòng, nên chỉ làm từ chối thêm.
**Tìm thấy:** ADR-M8-28 chép đường đặt cờ đi vào giữa vòng trong, nhận chương trình không dừng (FB-FLAGEXIT-2, đã sửa ngay tại phép viết lại). Bộ soát là
lớp thứ hai cho cùng loại lỗi.
**Đo:** trên chồng core, 40.000 chương trình sinh và 2.261 tệp không đổi mã thoát, tổng thời gian `check` không tăng. Cài 15 lỗi vào mã viết lại: 12 lỗi bị
bộ soát bắt khi chương trình chạm tới, 3 lỗi còn lại không đổi tính đúng (biến tạm và đích lời gọi không bao giờ được dùng lại; chuỗi chép đã cấm chu trình).
**Các bước thử lại (`havoc`, `scaled`, `saturate`; ADR-M8-35/36/37):** không phải bản chép khối, soát riêng ở `gt-term/step_check.rs`, không gọi
hàm nào của ba bước đó. Mọi chỗ thân sau khác thân trước phải thuộc đúng một dạng có lý do: mượn `&!` thành `&` chỉ khi tham chiếu đi thẳng
vào một lời gọi không cất được nó và có `StorageLive` của gốc ngay sau; rẽ nhánh `Unreachable` mới phải thử đúng `x <= y` với `y = k * x`
(`k >= 1`, kiểu không dấu) là phép nhân trong thân; đoạn thay `+^` được tính thử trên 8 giá trị biên mỗi toán hạng (là kiểm thử, không phải chứng minh; giả định kiểm kiểu
"không cất được tham chiếu ghi" trùng với giả định của `havoc`, nên không độc lập về mặt ý tưởng ở điểm đó). Không soát được thì bỏ lượt đó.
**Đo:** cài lỗi trên main 744576b8, chưa có bộ soát, mỗi lô 1.500 chương trình sinh, số chương trình treo được nhận: quên sau lời gọi bị bỏ
297; `x < k*x` thay `x ≤ k*x` 7; `+^` cộng 1 thay vì cộng bước 49. Không lớp nào khác chặn. Có bộ soát: 0 trên 4.500 chương trình mỗi lỗi.
Không phán quyết nào đổi trên khoảng 12.000 chương trình sinh. `check` của hàm 10 hay 32 vòng mỗi dạng không chậm đi đo được.
**Chưa soát:** `reread` (chỉ có trên chồng core) và `drain`. `drain` không viết lại thân: nó là một phân tích riêng, bộ soát độc lập cho nó là
một bản cài đặt thứ hai của cả phân tích. Đối chứng "mọi `truncate` đều làm ngắn" (25/1.500 chương trình treo được nhận) bị
`gt-term/tests/drain_loops.rs` bắt; đó là lớp giữ duy nhất.

## ADR-M8-40 — ứng viên biến thể từ rẽ nhánh thoát trong thân (2027-01-01; lệnh coordinator: giảm bác oan)

**Bác oan:** `⟳ keys[i] ≠ k { …; tries ← tries + 1usize; ⎇ tries >= n { ⊠; } }` (dò bảng băm) bị E0701 "không suy ra được" dù `↓ n - tries` được nhận.
**Quyết định:** CHỈ khi điều kiện vòng không cho ứng viên nào: mỗi rẽ nhánh trong vòng mà một cạnh rời vòng, điều kiện là phép so sánh `< <= > >=`
giữa biến nguyên có tên hay hằng, cho một ứng viên từ điều kiện Ở LẠI (`tries < n` ⇒ `n − tries`). Tối đa hai ứng viên (`gt-term/exit_guard.rs`).
**Đúng đắn:** ứng viên chỉ là đoán. Nó phải qua đúng nghĩa vụ của `↓` viết tay (không âm, giảm nghiêm ngặt trên MỌI đường quay lại), nên đoán
sai chỉ bị bác. Không đổi phán quyết của vòng nào trước đây đã có ứng viên.
**Đo:** 4.000 chương trình sinh theo dạng này (bước đếm đúng hoặc sai, cận chạy theo, đặt lại bộ đếm, `⊡`): trước nhận 0, sau nhận 981, không cái
nào chạy quá trần. Đối chứng: cho "không tăng" thay "giảm" thì 42/300 chương trình treo được nhận, nên bộ sinh bắt được. 2.000 chương trình sinh
chung: không phán quyết nào đổi.
**Không làm:** vòng `⟳ { … }` không điều kiện vẫn đòi `div` (luật của ngôn ngữ).

## ADR-M8-41: phép bit `band` và `shr` trong nghĩa vụ dừng

**Vấn đề:** `band`, `shr` là hàm nội tại của prelude nên M7 không biết gì về kết quả. Các vòng đếm bit (`v ← band(v, v - 1)`), dịch dần
(`v ← shr(v, 1)`) và cây Fenwick (`i ← band(i, i - 1)`) bị E0701 dù chắc chắn dừng (3/30 hàm của khảo sát đợt 3).
**Quyết định:** CHỈ ở lượt thử lại của M8, viết lại thân: `d = shr(a, n)` với hằng `1 ≤ n < 32` thành `d = a / 2^n` (đúng bằng nhau trên u32);
sau `d = band(a, b)` thêm `d ≤ a`, `d ≤ b` với nhánh sai là `Unreachable` (luôn đúng với AND không dấu). Chỉ hàm khai trong prelude, không theo
tên (`gt-term/bits.rs`). Không đổi mã sinh ra, không đổi M7.
**Đúng đắn:** bản viết lại phải qua bộ soát viết riêng (`step_check::only_expands_bits`), không đạt thì bỏ.
**Đo:** khảo sát đợt 3: đỏ 9 còn 6. 6.000 vòng lặp sinh theo phép bit: nhận 1.818, không cái nào treo. Đối chứng cài lỗi (bỏ bộ soát): `d < a`
thay `≤` treo 460/3.000; cho `n = 0` và chia gấp đôi treo 62/3.000. Có bộ soát, lỗi `<` và lỗi chia gấp đôi: 0/3.000.
**Không làm:** chặn dưới cho `band` (`i ← i + band(i, bnot(i) + 1)` vẫn đỏ); `shr` theo biến; `bor`, `bxor`, `shl`; u64.

## ADR-M8-42: E0701 tự suy nói nguyên nhân đọc được từ mã

**Vấn đề:** thông báo chỉ nói "không chứng minh được" rồi gợi ý nhiên liệu, người viết không biết đại lượng nào đứng yên hay thiếu chặn gì.
**Quyết định:** thêm câu giải thích từ sự kiện trong MIR (`gt-term/explain.rs`): không biến nào của điều kiện được gán; có đường quay lại đầu
vòng không gán biến đó; biến vừa cộng vừa trừ; giá trị lấy từ lời gọi, phần tử, hay cộng một lượng không phải hằng; vòng `⟳ { }` có lối thoát so
sánh. Không chắc (trường struct, biến bị mượn `&!` từ ngoài vòng) thì không nói. Chỉ đổi thông báo.
**Đo:** 4.000 chương trình sinh: không phán quyết nào đổi, không lỗi sập.
**Không làm:** không hỏi bộ chứng minh xem nửa nào (`≥ 0` hay giảm) trượt.

## ADR-M8-43: bit thấp nhất `band(a, -a)` ít nhất là 1 khi `a ≥ 1`

**Vấn đề:** cập nhật cây Fenwick `i ← i + band(i, bnot(i) +% 1)` luôn dừng nhưng bị E0701 vì bộ kiểm không biết bước ≥ 1.
**Quyết định:** trong lượt thử lại của ADR-M8-41, khi một toán hạng của `band` đúng là `0 − a` (`0 -% a` hay `bnot(a) +% 1`, tính ngay trong hai
khối thẳng hàng trước lời gọi, `a` không bị gán ở giữa, và không biến nào trong hai biến đó bị mượn ở đâu trong thân: FB-LOWBIT-1) thì thêm
`1 ≤ a ⇒ 1 ≤ d`. Đúng vì `a & −a` là bit thấp nhất của `a`.
**Đúng đắn:** bộ soát viết riêng (`step_check::complement`) kiểm lại dạng phủ định; không đạt thì bỏ cả bản viết lại.
**Đo:** khảo sát đợt 3: đỏ 6 còn 5. 4.000 vòng lặp sinh: nhận 369, không cái nào treo. Cài lỗi, bỏ bộ soát: coi mọi toán hạng là phủ định treo
126/4.000; bỏ điều kiện `1 ≤ a` treo 348/4.000. Có bộ soát: 0/2.000 mỗi lỗi.

## ADR-M8-44: ứng viên từ lối thoát cũng được thử khi ứng viên của điều kiện trượt

**Vấn đề:** ADR-M8-40 chỉ dùng lối thoát khi điều kiện không cho ứng viên nào. `⟳ at < nodes.len() { ⎇ depth >= 32 { ⊠; } …; depth ← depth + 1; }`
(đi cây tiền tố) có ứng viên `len − at` nhưng `at` không tăng đều, nên bị E0701 dù độ sâu chặn vòng.
**Quyết định:** CHỈ khi mọi cách khác trượt, thay ứng viên của vòng đó bằng ứng viên lối thoát rồi phân tích lại (`retry_with_exit_guard`). Đủ
nghĩa vụ như cũ. Kèm thêm lời nhắc (chỉ đổi thông báo): điều kiện là lời gọi hàm; biến đi ngược chiều điều kiện; bước bão hoà; trường của
kết quả lời gọi hay phần tử.
**Đo:** 5.000 vòng lặp sinh: nhận 1.337 (trước 674), không cái nào treo. Cài lỗi (coi lượt thử luôn đạt): treo 255/1.500.

## ADR-M8-45: bộ soát độc lập cho luật rút `Vec` (ADR-M8-32)

**Vấn đề:** luật rút `Vec` là luật M8 duy nhất đưa thẳng ra phán quyết mà không có bộ soát; một giả định sai về đổi độ dài là nhận sai.
**Quyết định:** `drain_check.rs`, không gọi mã của `drain.rs`, xác nhận hai điều thô hơn: không gì làm `v` dài ra (đánh dấu mọi biến giữ được
`&!` tới `v`, đi cả vào hàm được gọi) và mọi đường quay lại đầu vòng qua một lời gọi rút (`truncate` về 0 hay `len − k`, hay hàm mà mọi đường
trả về đều rút hoặc đã biết `v` rỗng). Hàm bọc quanh `len` (`count`, `is_empty`) được đọc xuyên qua. Soát không được thì bỏ chứng từ. Dựa vào bộ kiểm mượn (`Vec` khác không trỏ cùng chỗ) và năm hàm
prelude không làm dài (có test chạy thật). KHÔNG soát: `v` có rỗng hay không lúc gọi một hàm rút, và `len − k` có dùng độ dài cũ không.
**Đo:** 1.806 thân vòng ghép: nhận 168 (bằng trước khi thêm bộ soát), không cái nào chạy mãi. Cài 5 lỗi vào luật (coi `push` vô hại, một đường
đạt là đủ, hàm lạ vô hại, ghi đè không thấy, hàm "có đổi" coi là "đã rút"): có bộ soát 0 vòng chạy mãi được nhận; tắt bộ soát 24 đến 93.

## ADR-M8-46: lời nhắc E0702 ở lời gọi đệ quy nói đúng nguyên nhân hay gặp (chỉ đổi thông báo)

Bối cảnh: khảo sát 30 hàm đệ quy (2027-01-01): mọi lần bị bác đều nhận cùng một câu, không nói phải sửa gì. Hai nguyên nhân hay gặp: (a) `↓` dùng `a.len()` của `a: &![T]` mà hàm ghi qua `a`, nên độ dài bị quên (họ ADR-M8-18, cần sửa `analysis.rs`, chưa làm); (b) `↓` là một hiệu và lời gọi không được chặn, nên không chứng minh được biến thể của lời gọi ≥ 0.

Quyết định: thêm một lời nhắc theo hình dạng, trong `gt-term`: (a) khi biến thể của hàm gọi chứa `len` của một tham số `&!` mà thân mượn `&!`; (b) ngược lại, khi biến thể có phép trừ. Không đổi nghĩa vụ, không đổi phán quyết. Vì không có luật nhận mới nên không thêm bộ soát.

Kiểm: `crates/gt-term/tests/recursion_hints.rs` (mỗi cách viết được nhắc đều được nhận), `tests/hints.txt` khối `rec_len_lost`, `rec_both_halves`.

## ADR-M8-47: bộ soát độc lập cho đệ quy

Bối cảnh: luật vòng lặp có bộ soát riêng (ADR-M8-39, ADR-M8-45); đệ quy thì chỉ có một đường (`judge_recursive_call` và `check_recursive_calls`).

Quyết định: `gt-term/rec_check.rs` tự làm lại từ MIR và cây cú pháp, không dùng `analysis.rs`, đồ thị gọi hay cách đọc `↓` của M8:
1. Đồ thị gọi theo instance, kiểu thay được suy từ kiểu thật của đối số và đích; cạnh gọi thẳng, trait (mọi impl khớp kiểu, thân mặc định), giá trị hàm, `drop` ngầm, hợp đồng. Hàm `{div}` được bỏ ra. Hàm generic không ai gọi không chạy được: lời gọi trait trên tham số kiểu còn trừu tượng của nó không dựng cạnh (mọi kiểu thật được soát ở instance cụ thể).
2. Đọc `↓` từ cây cú pháp, theo giá trị lúc vào.
3. Chạy ký hiệu từng đường, gộp khi quá 8 trạng thái (2 ở đầu vòng); vòng lặp chỉ giữ bất biến tự chứng minh quy nạp.
4. Bộ giải Fourier–Motzkin riêng (`rec_solve.rs`).
5. Ba lượt, lượt sau chỉ chạy khi lượt trước chưa đủ: không dò bất biến; dò bất biến của những biến chảy vào đối số lời gọi;
   dò mọi biến. Lần sau vào cùng một vòng chỉ dò lại các bất biến còn đứng lần trước, nên vòng lồng không nhân số lượt. Bộ giải
   thử phần hội của giả thiết trước, nhánh `∨` sau. Ngân sách mỗi lượt mỗi hàm tính theo số hàng bộ khử đi qua
   (`WORK = 20_000_000`, gấp khoảng 2 lần mức nhiều nhất đo được ở chương trình được nhận kiểu 16 vòng lồng hay 100 lời gọi nối
   tiếp), hết thì từ chối: hàm vài trăm lời gọi đệ quy nối tiếp dừng sau khoảng 7 giây thay vì quá 120 giây.
   **Giới hạn:** bộ soát có thể từ chối chương trình mà luật chính nhận (ở đây và ở bất kỳ chỗ nào nó suy yếu hơn); khi hết
   ngân sách, lời báo chỉ cách viết: rẽ nhánh so trực tiếp ngay trước lời gọi.
   Một ví dụ đã biết: `m` nhận ba giá trị theo đường đi (`n - 1`, `n - 2` hay `0`) rồi `f(m)` trong vòng lặp bị bác, vì ở đầu
   vòng quá 2 đường thì gộp làm một và mất `m < n`. Tăng số đường giữ lại làm vòng lồng tốn gấp bội, nên giữ nguyên.

Chia và lấy dư: `a = b·q + r` cắt về 0 cho số có dấu khi số chia chứng minh được là dương; số chia không phải hằng mà ≥ 2 và
`a ≥ 0` thì thêm `2q ≤ a`. Số chia âm không nói gì. Giới hạn 2.000 instance chỉ tính phần sinh THÊM ngoài một instance mỗi hàm.

Bộ soát chỉ chạy khi M8 không có chẩn đoán nào, nên chỉ từ chối thêm. Không chứng minh được thì E0702 (thông báo nêu ADR-M8-47).

Giả định còn chung: MIR đúng nghĩa chương trình; bảng `⊳`/`⊲` đã dịch (`ProgInfo::pre`/`post`).

Đo (2027-01-02): không đổi phán quyết trên 1.923 tệp `tests/`, 43 gói (`rig check`), 30 hàm khảo sát; 1.151 chương trình sinh được luật nhận
(hạt 40, 41) bộ soát nhận hết. Cài lỗi vào LUẬT chính rồi để bộ soát chặn: mọi chương trình không dừng mà luật hỏng đã nhận đều bị
chặn (bỏ đòi giảm ngặt: 28/28 chương trình sinh và 12/12 viết tay; bỏ xét chu trình: 28/28 và 12/12; tin tham số bị gán lại: 9/9;
bỏ đòi không âm: 7/7; bỏ cạnh `drop`, giá trị hàm, trait: 2/2, 2/2, 1/1). Thời gian: 8 vòng lồng cần bất biến qua mọi vòng thêm khoảng 0,02 giây (0,11 so với 0,09), 16 vòng thêm 0,3 giây (bản đầu:
17 giây ở 8 vòng, quá 200 giây ở 16 vòng).
Tỉa đường không tới được chỉ xét các điều kiện mới thêm cùng mọi điều kiện chung ẩn với chúng (phần còn lại đã biết không mâu
thuẫn): `apps/sheet`, `examples/json`, `capstone/solutions/calc` chậm thêm 3 đến 8% so với trước bộ soát, thay vì 25 đến 40%.

