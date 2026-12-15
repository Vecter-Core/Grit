#!/usr/bin/env bash
# Chạy N phiên fuzz KHUNG LSP (gt-driver, target `lsp_frame`: gt_driver::lsp::serve trên byte tùy ý, checker giả nhanh), mỗi phiên T giây, giữ corpus.
# Điều kiện sạch: không panic, kết thúc (-timeout), mã thoát 0/1, đầu ra là chuỗi khung hợp lệ, không E9901 (target tự assert). Xem docs/LSP_DESIGN.md Q-LSP6.
# Hạt giống: sinh từ `tests/lsp/*.gt` ≤ 1500 byte (phiên có didOpen + hover + định nghĩa) và khung thô; Python 3 có sẵn trong môi trường công cụ.
# Dùng:  tools/fuzz_lsp.sh [số_phiên=1] [giây_mỗi_phiên=600]      (log mỗi phiên: fuzz/logs/lsp_session_<i>.log)
set -u
N="${1:-1}"; T="${2:-600}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT/crates/gt-driver" || exit 2
mkdir -p fuzz/logs fuzz/corpus/lsp_frame
PY="$(command -v python3 || command -v python)"
"$PY" - "$ROOT" <<'PYEOF'
import glob, json, os, sys
root = sys.argv[1]
out = os.path.join(root, "crates", "gt-driver", "fuzz", "corpus", "lsp_frame")
def line(o): return json.dumps(o, separators=(",", ":"))
def session(text, uri="file:///a.gt"):
    return [
        line({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
        line({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {"uri": uri, "languageId": "grit", "version": 1, "text": text}}}),
        line({"jsonrpc": "2.0", "id": 2, "method": "textDocument/hover", "params": {"textDocument": {"uri": uri}, "position": {"line": 2, "character": 4}}}),
        line({"jsonrpc": "2.0", "id": 3, "method": "textDocument/definition", "params": {"textDocument": {"uri": uri}, "position": {"line": 3, "character": 6}}}),
        line({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {"textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": text + "\n!"}]}}),
        line({"jsonrpc": "2.0", "id": 4, "method": "textDocument/documentSymbol", "params": {"textDocument": {"uri": uri}}}),
        line({"jsonrpc": "2.0", "id": 5, "method": "textDocument/formatting", "params": {"textDocument": {"uri": uri}, "options": {}}}),
        line({"jsonrpc": "2.0", "id": 6, "method": "shutdown"}),
        line({"jsonrpc": "2.0", "method": "exit"}),
    ]
n = 0
for f in sorted(glob.glob(os.path.join(root, "tests", "lsp", "*.gt"))):
    t = open(f, encoding="utf-8").read()
    if len(t.encode()) > 1500: continue
    open(os.path.join(out, f"seed_lsp_{n:02d}"), "wb").write(b"\x01" + "\n".join(session(t)).encode())
    n += 1
msgs = session("fn main() {}\n")
raw = b"".join(f"Content-Length: {len(m.encode())}\r\n\r\n".encode() + m.encode() for m in msgs)
open(os.path.join(out, "seed_raw_frames"), "wb").write(b"\x00" + raw)
open(os.path.join(out, "seed_bad_json"), "wb").write(b"\x01{\n" + msgs[0].encode() + b"\n[1,2]\n" + msgs[-2].encode())
PYEOF
export ASAN_OPTIONS="quarantine_size_mb=8:allocator_may_return_null=1"
# `-detect_leaks=0`: `serve` trả về khi gặp `exit`/EOF TRONG KHI một luồng kiểm đã khởi chạy còn chạy (BỎ RƠI CÓ CHỦ ĐÍCH, docs/KNOWN_LIMITATIONS.md "LSP bước 1":
# luồng quá hạn/đang chạy không giết được, tự kết thúc sau); libFuzzer thấy bộ nhớ của luồng đó chưa trả ở cuối lượt và báo "leak" (phiên 2026-12-15, 660 s, 6912 lượt:
# 13 cấp phát/1050 byte, toàn bộ từ `fake_check` trong luồng nền). Đó KHÔNG phải rò rỉ; rò rỉ thật vẫn lộ qua `-rss_limit_mb`. Mọi kiểm khác (panic, treo, khung ra) giữ nguyên.
fails=0
for i in $(seq 1 "$N"); do
  log="fuzz/logs/lsp_session_$i.log"
  echo "== phiên lsp_frame $i/$N, ${T}s: $(date -u +%FT%TZ)" | tee -a fuzz/logs/summary.log
  cargo +nightly fuzz run lsp_frame -- -max_total_time="$T" -max_len=4096 -timeout=60 -rss_limit_mb=4096 -detect_leaks=0 -print_final_stats=1 > "$log" 2>&1
  code=$?
  runs=$(grep -o 'number_of_executed_units: [0-9]*' "$log" | tail -1)
  echo "   exit=$code $runs" | tee -a fuzz/logs/summary.log
  if [ "$code" -ne 0 ]; then fails=$((fails+1)); fi
done
echo "== xong: $fails/$N phiên lỗi" | tee -a fuzz/logs/summary.log
exit "$fails"
