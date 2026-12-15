# Thiết kế LSP tối thiểu cho điều kiện #8 (M13)

Trạng thái: THIẾT KẾ, chưa có mã mới (2026-12-15, Opus đọc mã ở `0f91814`; KHÔNG chạy cargo). Phạm vi: chẩn đoán khi gõ, hover kiểu,
đi tới định nghĩa. KHÔNG hoàn thành mã, KHÔNG inlay hint, KHÔNG đổi tên/sửa nhanh. GRIT_PLAN §7 điều kiện 8: "M13 (LSP) hoàn thành và schema
JSON chẩn đoán đóng băng"; STATUS ghi #8 **Chưa** (schema đã khoá; LSP mới có chẩn đoán/định dạng/hover/định nghĩa cấp item).

## 0. Hiện trạng (đọc mã, không chạy)
- `gritc lsp` ĐÃ CÓ: `crates/gt-driver/src/lsp.rs` (900 dòng), test E2E `crates/gt-driver/tests/lsp.rs` (429 dòng, 6 `#[test]`) và 2 test
  khung trong `tests/dos_limits.rs` (V4-32). Tự viết JSON-RPC bằng `serde_json` (đã là phụ thuộc của gt-driver), không crate LSP ngoài.
- Có: `initialize`/`shutdown`/`exit`, `didOpen`/`didChange` (toàn văn, `textDocumentSync: 1`)/`didSave`/`didClose`, `publishDiagnostics`,
  `hover` (chẩn đoán + `explain_text`; kiểu M4 cho biểu thức ĐƯỜNG DẪN và chỗ khai báo biến cục bộ), `definition` (biến cục bộ qua
  `uses`/`decls`; item theo TÊN), `documentSymbol`, `formatting`. Trần: thông điệp 64 MiB, dòng tiêu đề 8 KiB, 64 dòng tiêu đề.
- Khoảng trống so với "hoàn thành" (đọc mã; hành vi lúc chạy CHƯA KIỂM):
  1. `definition` cấp item so khớp theo TÊN cuối (`d.path.rsplit("::")`) ⇒ trả MỌI item trùng tên, không theo phân giải thật.
  2. Hover kiểu chỉ cho `ExprKind::Path` và ident khai báo; trường `a.b`, lời gọi phương thức, literal: không có. `definition` không đi tới trường/phương thức.
  3. `type_at`/`resolve_inputs` gọi `gt_resolve`/`gt_types` TRỰC TIẾP trên luồng chính (không `gt_stack::run_with_big_stack`) ⇒ panic hoặc
     tràn stack do lồng sâu làm sập máy chủ (pipeline `check` thì đã bọc). Mỗi hover chạy `check` đầy đủ + `gt_types` lần nữa.
  4. Không có ngân sách thời gian: mỗi `didChange` chạy `check` đồng bộ; không gộp sửa đổi, không hủy.
  5. JSON hỏng (khung đúng) ⇒ `read_msg` trả `Err` ⇒ máy chủ thoát mã 1; `position` âm/không phải số ⇒ `unwrap_or(0)` (trả kết quả ở 0:0 thay vì lỗi).
  6. Chưa có fuzz cho khung JSON-RPC (fuzz của gt-driver chỉ có `fuzz_targets/check.rs`).

## 1. Crate: `gt-lsp` (ngoài TCB, không đổi hành vi compiler)
- **Vị trí:** `crates/gt-lsp` (lib). `gritc lsp` giữ nguyên lệnh (USAGE, `editors/vscode`): `cli.rs` gọi `gt_lsp::serve(stdin, stdout, &host)`.
- **Tránh vòng phụ thuộc:** bin `gritc` nằm trong gói gt-driver ⇒ gt-driver phụ thuộc gt-lsp, nên gt-lsp KHÔNG được phụ thuộc gt-driver. Dùng
  tiêm phụ thuộc: gt-driver đưa vào một `Host` gồm `check(&[SourceInput], edition) -> Result<Vec<Diag>, String>` (bọc `pipeline::check`),
  `explain(code) -> Option<&'static str>` (bọc `cli::explain_text`) và `prelude_text()`. Lợi ích phụ: test của gt-lsp tiêm được checker chậm/panic.
- **Phụ thuộc:** `gt-span`, `gt-ast`, `gt-diag`, `gt-resolve`, `gt-types`, `gt-fmt`, `gt-stack` (đường dẫn trong workspace) + `serde_json = "1"`
  (ĐÃ có trong Cargo.lock qua gt-driver). **Không thêm crate ngoài** (không `lsp-server`/`tower-lsp`/`lsp-types`/`tokio`) ⇒ `cargo deny` không
  đổi đầu vào. Nếu sau này cần crate ngoài: phải qua `deny.toml` hiện có (giấy phép trong danh sách `allow`, `wildcards = "deny"`, `yanked = "deny"`).
- **Ngoài TCB:** gt-lsp chỉ ĐỌC kết quả (`Diag`, `ResolveOutput`, `TypesOutput`); không gọi `build`/`run`, không có kiểu `Verdict` trong API ⇒
  không có đường đổi phán quyết. Không sửa gt-resolve/gt-types/pipeline. Thêm `gt-lsp` vào `members` của workspace; `gt-lsp` KHÔNG vào danh sách TCB.
- **Lint crate:** thêm `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]` ngoài lint workspace
  (`unsafe_code = forbid`, `clippy::all = deny` đã kế thừa). Cắt chuỗi bằng `str::get(..)`.

## 2. Giao thức stdio
- **Khung:** `Content-Length: N\r\n\r\n<json>` (giữ nguyên trần hiện có). Lỗi KHUNG (thiếu/quá trần `Content-Length`, tiêu đề quá dài/quá nhiều,
  thân bị cắt) ⇒ thoát mã 1 như nay (không đồng bộ lại được luồng byte). Lỗi JSON trong khung ĐÚNG ⇒ trả `-32700` (`id: null`) và chạy tiếp
  (đổi hành vi hiện tại — cần duyệt, mục 6).
- **Vòng đời:** `initialize` → capabilities `{textDocumentSync: 1, hoverProvider, definitionProvider}` (+ `documentFormattingProvider`,
  `documentSymbolProvider` đang có, giữ). `shutdown` → `null`; `exit` → mã 0 nếu đã `shutdown`, 1 nếu chưa. Yêu cầu lạ có `id` → `-32601`;
  thông báo lạ → bỏ qua. Yêu cầu trước `initialize` → `-32002` (CHƯA có ở mã hiện tại).
- **Đồng bộ:** chỉ toàn văn. `didChange` lấy phần tử cuối của `contentChanges`; giữ `version`. `didClose` → publish `[]` (tài liệu không còn mở).
- **Tham số sai** (`position` thiếu/âm/không phải số nguyên, `uri` không phải `file://`) → `-32602`, không đoán 0:0.
- **Ngân sách (fail-closed):** kiểm chạy trên MỘT luồng nền (`gt_stack::run_with_big_stack`, bắt panic); luồng chính chỉ đọc/ghi khung. Sửa
  liên tiếp cùng `uri` được GỘP: luồng nền luôn lấy bản mới nhất. Quá `T_CHECK` (đề xuất 10 s, cần duyệt) ⇒ publish MỘT chẩn đoán Error
  `E9901` "chưa kiểm xong trong ngân sách" — KHÔNG BAO GIỜ publish `[]` cho bản chưa kiểm xong (`[]` nghĩa là "sạch"). Panic/ICE ⇒ `E9901` như
  `raw_diagnostics` đang làm. Hover/definition trả từ kết quả phân tích của ĐÚNG `version` hiện tại; chưa có ⇒ `null` (không trả dữ liệu cũ
  vì `NodeId` không ổn định qua chỉnh sửa — KNOWN_LIMITATIONS).
- **Bộ nhớ:** số tài liệu mở tối đa `MAX_DOCS` (đề xuất 256) và tổng byte tối đa (đề xuất 64 MiB); vượt ⇒ `didOpen` bị từ chối bằng
  chẩn đoán `E9901` trên tài liệu đó. Giá trị cụ thể: CHƯA KIỂM so với trần nguồn của `gritc check` (chưa tìm thấy hằng trần nguồn trong `src/`).

## 3. Lấy kiểu/định nghĩa từ API đã có (không thêm API vào crate kiểm)
| Nhu cầu | API đã có (đọc mã) | Ghi chú |
|---|---|---|
| Chẩn đoán | `gt_driver::pipeline::check(&[SourceInput], &Options) -> Result<CheckResult, String>`; `res.report.diagnostics[i]` có `file`, `span`, `level`, `code`, `message` | qua `Host`; vị trí byte → (dòng, cột UTF-16) như `position()` hiện có |
| Giải tên | `gt_resolve::Prelude::from_source`, `module_file_name_for`, `resolve_program_with_edition` → `ResolveOutput { defs, uses: BTreeMap<NodeId, Res>, decls: BTreeMap<NodeId, LocalId>, programs, module_names }` | |
| Kiểu | `gt_types::check_program_with_edition` → `TypesOutput { types: BTreeMap<NodeId, Ty>, locals: BTreeMap<LocalId, (String, String, Ty)>, methods: BTreeMap<NodeId, MethodRes>, resolve }`; `Ty::render(&defs)` | resolve có lỗi ⇒ `empty_output` (không kiểu) ⇒ hover `null` |
| Item chính xác (khoảng trống 1) | `uses[path_id] == Res::Def(d)` → `defs[d.index()]` (`name_span`, `file`) | thay so khớp theo tên; `DefId::index` có (CHƯA KIỂM `d.index()` luôn < `defs.len()` ⇒ dùng `defs.get`) |
| Hover mọi biểu thức (khoảng trống 2) | `types` khoá theo `NodeId` BIỂU THỨC; duyệt AST ghi (span, id) cho MỌI `Expr`, không chỉ `Path` | chọn nút hẹp nhất chứa con trỏ |
| Đi tới phương thức | `methods[call_id] == MethodRes::Impl { impl_node, member, .. }` → item `⊐` có `id == impl_node` trong `programs` → `members[member].func` | biến thể khác của `MethodRes` (trait/intrinsic): CHƯA KIỂM; không có ⇒ `null` |
| Đi tới trường | kiểu của `base` (`types`) → `Ty` ADT → `DefId` → item `Struct` trong `programs` → ident trường | CHƯA KIỂM `Ty` có lấy được `DefId` công khai không; nếu KHÔNG: cần thêm accessor chỉ-đọc `pub` trong gt-types |
- **Có chạm TCB không:** mọi hàng trên chỉ ĐỌC cấu trúc `pub` hiện có ⇒ không sửa crate kiểm. Ngoại lệ duy nhất có thể: accessor `DefId` của `Ty`
  (hàng cuối) — thêm hàm `pub` chỉ đọc trong gt-types là sửa mã crate kiểm (dù không đổi hành vi) ⇒ cần Opus/Giang duyệt; nếu không duyệt, bỏ "đi tới trường".
- **Chạy gt-types hai lần** (một trong `check`, một cho hover) là chấp nhận được; KHÔNG mở `TypesOutput` từ pipeline (pipeline là cổng phán quyết).
  Kết quả được nhớ theo `(uri, version)`.

## 4. Kiểm thử (AGENTS: E2E trước; không test cấu trúc nội bộ)
- **E2E qua pipe** (giữ nơi đặt: `crates/gt-driver/tests/lsp.rs`, vì chỉ test trong gói gt-driver có `CARGO_BIN_EXE_gritc`): sinh `gritc lsp`,
  ghi khung JSON-RPC vào stdin, đọc khung ra, so trường quan sát được (mã chẩn đoán, range, nội dung hover, uri+range định nghĩa).
- **Mẫu `.gt` có đánh dấu:** thư mục `tests/lsp/` (mới), mỗi tệp chứa chú thích kỳ vọng, ví dụ `// lsp-hover 3:9 => \`x\`: \`i32\`` và
  `// lsp-def 7:5 => 2:4`. Một test duyệt mọi tệp; thiếu tệp hoặc kỳ vọng sai ⇒ đỏ (đòi ĐÚNG như `corpus_e2e.rs`).
- **Oracle chéo (mạnh, rẻ):** với MỌI mẫu `tests/{pass,fail,warn}/*.gt`, tập `(code, dòng)` do LSP publish == tập do `gritc check --json`
  in ra (cùng edition). Lệch ⇒ đỏ. Đây là bằng chứng "LSP không giấu lỗi".
- **Fail-closed E2E:** JSON hỏng → `-32700` rồi vẫn trả lời `shutdown`; `position` âm → `-32602`; tài liệu lồng sâu (dùng bộ sinh lồng sâu
  đang có trong `dos_limits.rs`) → máy chủ sống và publish `E9901`/chẩn đoán, không thoát. Ngân sách: test trong gt-lsp tiêm `Host` chậm/panic
  (qua `serve`, vẫn là hành vi quan sát qua khung, không xem cấu trúc) ⇒ phải thấy `E9901`, không bao giờ `[]`.
- **Hồi quy chi tiết:** chỉ cho FB thật (ghi `docs/FIELD_BUGS.md`, test đỏ trước, kiểm bằng cách tắt bản sửa).
- **Fuzz:** target mới `crates/gt-driver/fuzz/fuzz_targets/lsp_frame.rs` (hoặc `crates/gt-lsp/fuzz`) đưa byte tùy ý vào
  `gt_lsp::serve(Cursor, Vec<u8>, &host_giả)`; thuộc tính: không panic, kết thúc, đầu ra là chuỗi khung hợp lệ. Thêm từ điển `Content-Length`,
  `\r\n\r\n`, tên method. Không tính vào giờ của điều kiện #2.

## 5. Các bước cho Sonnet (mỗi bước: preflight, `CARGO_BUILD_JOBS=2`, `--test-threads=2`, commit riêng)
1. **Tách crate, KHÔNG đổi hành vi.** Tạo `crates/gt-lsp` + `Host`; chuyển mã `lsp.rs` sang; `cli.rs` gọi `gt_lsp::serve`. Xong khi: 6 test
   `tests/lsp.rs` + 2 test LSP của `dos_limits.rs` xanh KHÔNG sửa test; `cargo tree -p gt-lsp` không có gt-driver; `cargo deny check` không
   có crate mới; xoá `src/lsp.rs` ghi vào `docs/DELETIONS.md`.
2. **Cứng hoá (fail-closed).** Bọc resolve/types bằng `run_with_big_stack`; `-32700`/`-32602`/`-32002`; lint deny unwrap/expect/panic/indexing;
   target fuzz `lsp_frame`. Xong khi: test E2E mới cho từng lỗi (đỏ trước bản sửa); fuzz chạy ≥ 30 phút không lỗi, ghi `docs/FUZZ_LOG.jsonl`.
3. **Luồng nền + ngân sách + gộp sửa.** Xong khi: 50 `didChange` liên tiếp ⇒ lần publish cuối khớp bản cuối; `Host` chậm ⇒ `E9901` "chưa
   kiểm xong", không có `[]`; hover theo `version` cũ ⇒ `null`.
4. **Hover/định nghĩa đầy đủ.** Item theo `Res::Def`; hover mọi biểu thức; định nghĩa phương thức (+ trường nếu mục 3 được duyệt). Xong khi:
   ≥ 1 mẫu `tests/lsp/*.gt` cho mỗi loại (local, item cùng tệp, item tệp khác, item trùng tên ở module khác ⇒ đúng MỘT vị trí, phương thức,
   trường) xanh.
5. **Oracle chéo + tài liệu + cổng.** Test oracle LSP ≡ `check --json` trên toàn corpus; cập nhật `docs/STATUS.md` (#8), `KNOWN_LIMITATIONS.md`,
   `editors/vscode`; `bash tools/gate_clean.sh <commit> <thư_mục_ngoài>` xanh liền mạch. Chỉ khi đó mới đề nghị đổi nhãn #8.

## 6. Cần Giang/Opus quyết
- Q-LSP1: Tách `gt-lsp` (thiết kế này) hay giữ trong gt-driver (ít việc hơn, nhưng mã LSP nằm trong gói chứa cổng phán quyết).
- Q-LSP2: Định nghĩa "M13 hoàn thành" = bước 1–5 ở trên (đề xuất), hay tối thiểu hơn.
- Q-LSP3: JSON hỏng: trả `-32700` và chạy tiếp (đề xuất, đúng chuẩn LSP) hay giữ thoát mã 1.
- Q-LSP4: Giá trị `T_CHECK`, `MAX_DOCS`, tổng byte.
- Q-LSP5: Cho phép thêm accessor chỉ-đọc `pub` trong gt-types cho "đi tới trường" hay bỏ tính năng đó.
- Q-LSP6: Fuzz `lsp_frame` có bắt buộc số giờ tối thiểu cho #8 không.
