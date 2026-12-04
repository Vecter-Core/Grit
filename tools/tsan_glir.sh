#!/bin/bash
# ThreadSanitizer cho đường GLIR→LLVM (ADR-P2-13 §5 S13; CHỈ LINUX). BUILD PHÂN TÍCH như tools/tsan_check.sh: lấy `.ll` do `spawn_gen` ghi (đường MIR→GLIR→LLVM, hồ sơ dev, ĐÃ qua verifier GLIR +
# Guard), chèn `sanitize_thread` (tools/tsan_inject.py), biên dịch bằng `clang -fsanitize=thread`, liên kết `gt-rt` dựng với TSan. KHÔNG phải binary đã qua Guard cuối.
#   GT_SPAWN_GEN_DUMP=<thư_mục> cargo test -p gt-glirllvm --test spawn_gen -- --test-threads=2     (ghi s<seed>.g.ll + ctl_*.g.ll)
#   bash tools/tsan_glir.sh <thư_mục> [N=20]      (N = số lần chạy mỗi chương trình)
# Đối chứng TRƯỚC (như tsan_check.sh): (1) `tests/tsan/*.ll` dương/âm cũ; (2) `ctl_mutex.g.ll` QUA ĐÚNG PIPELINE GLIR: bỏ khoá (`tsan_inject.py --drop-locks`) = dương PHẢI bị báo, giữ khoá = âm
# PHẢI không báo. Đối chứng trượt ⇒ thoát 4 "KHÔNG KIỂM ĐƯỢC". Dòng kết quả có tiền tố TSAN_GLIR_ để dán vào docs/TSAN_RESULTS.md.
# "Không báo gì" = "không phát hiện trong các mẫu/lần chạy đã thử", KHÔNG phải "không có đua dữ liệu".
set -u
cd "$(dirname "$0")/.." || exit 2
DIR="${1:-}"
N="${2:-20}"
[ -n "$DIR" ] && [ -d "$DIR" ] || { echo "TSAN_GLIR_RESULT KHÔNG KIỂM ĐƯỢC: cần thư mục chứa *.g.ll (GT_SPAWN_GEN_DUMP)"; exit 3; }
CLANG="${CLANG:-clang-20}"
RTA="${TSAN_RT_LIB:-runtime/gt-rt/target/x86_64-unknown-linux-gnu/release/libgt_rt.a}"
OUT=target/tsan_glir; rm -rf "$OUT"; mkdir -p "$OUT"
LIBS="-lpthread -ldl -lm -lgcc_s"
PY=python3; command -v python3 >/dev/null 2>&1 || PY=python
export TSAN_OPTIONS="${TSAN_OPTIONS:-halt_on_error=0 second_deadlock_stack=1}"
command -v "$CLANG" >/dev/null 2>&1 || { echo "TSAN_GLIR_RESULT KHÔNG KIỂM ĐƯỢC: không có $CLANG"; exit 3; }
[ -f "$RTA" ] || { echo "TSAN_GLIR_RESULT KHÔNG KIỂM ĐƯỢC: thiếu gt-rt dựng với TSan: $RTA"; exit 3; }
link() { "$CLANG" -fsanitize=thread -O1 -g "$1" "$RTA" $LIBS -o "$2" 2>"$2.link.log"; }
# mọi cảnh báo TSan có nghĩa trừ "thread leak" (spawn không join là ngữ nghĩa M8, đã biết)
races() { grep "WARNING: ThreadSanitizer:" "$1" 2>/dev/null | grep -vc "thread leak" || true; }
echo "TSAN_GLIR_ENV clang=$($CLANG --version | head -1) N=$N dir=$DIR"
ctl_fail=0
CR="${TSAN_CTL_RUNS:-30}"
rate_lines=""
run_rate() {
  hits=0
  for i in $(seq 1 "$CR"); do
    GRITRT_RESULT_FILE="$OUT/rate.res" timeout 120 "$1" > "$OUT/rate.out" 2>&1
    h=$(races "$OUT/rate.out"); [ "${h:-0}" -gt 0 ] && hits=$((hits+1))
  done
}
control() {  # NAME pos|neg EXE
  run_rate "$3"
  case "$2" in
    neg) if [ "$hits" = 0 ]; then echo "TSAN_GLIR_CONTROL $1 OK (đối chứng âm: 0/$CR báo, đúng)"; else echo "TSAN_GLIR_CONTROL $1 BÁO SAI ($hits/$CR)"; ctl_fail=1; fi ;;
    *) if [ "$hits" -ge 1 ]; then echo "TSAN_GLIR_CONTROL $1 CAUGHT detection_rate=$hits/$CR"; else echo "TSAN_GLIR_CONTROL $1 MISSED detection_rate=0/$CR (KHÔNG ĐỦ NHẠY)"; ctl_fail=1; fi
       rate_lines="$rate_lines $1=$hits/$CR" ;;
  esac
}
for c in race_pthread race_gritrt_spawn race_narrow_ir norace_atomic_pthread; do
  $PY tools/tsan_inject.py tests/tsan/$c.ll > "$OUT/$c.ll"
  if ! link "$OUT/$c.ll" "$OUT/$c.exe"; then echo "TSAN_GLIR_CONTROL $c LINK_FAIL"; head -5 "$OUT/$c.exe.link.log"; ctl_fail=1; continue; fi
  case "$c" in norace*) control "$c" neg "$OUT/$c.exe" ;; *) control "$c" pos "$OUT/$c.exe" ;; esac
done
# đối chứng QUA PIPELINE GLIR: ctl_mutex.g.ll (hai worker cộng không nguyên tử vào ■ Mutex qua `with`, 400 lần mỗi worker)
if [ -f "$DIR/ctl_mutex.g.ll" ]; then
  $PY tools/tsan_inject.py --drop-locks "$DIR/ctl_mutex.g.ll" > "$OUT/ctl_nolock.ll"
  $PY tools/tsan_inject.py "$DIR/ctl_mutex.g.ll" > "$OUT/ctl_lock.ll"
  if ! link "$OUT/ctl_nolock.ll" "$OUT/ctl_nolock.exe" || ! link "$OUT/ctl_lock.ll" "$OUT/ctl_lock.exe"; then echo "TSAN_GLIR_CONTROL glir_mutex LINK_FAIL"; ctl_fail=1
  else control "glir_mutex_nolock" pos "$OUT/ctl_nolock.exe"; control "glir_mutex_lock" neg "$OUT/ctl_lock.exe"; fi
else
  echo "TSAN_GLIR_CONTROL glir_mutex THIẾU ($DIR/ctl_mutex.g.ll)"; ctl_fail=1
fi
echo "TSAN_GLIR_RATES (đối chứng dương, $CR lần/đối chứng):$rate_lines"
if [ "$ctl_fail" != 0 ]; then echo "TSAN_GLIR_RESULT KHÔNG KIỂM ĐƯỢC: đối chứng không đạt (xem TSAN_GLIR_CONTROL ở trên)"; exit 4; fi
total_reports=0; total_bad=0; failed=0; progs=0
for f in "$DIR"/s*.g.ll; do
  [ -f "$f" ] || continue
  s=$(basename "$f" .g.ll)
  $PY tools/tsan_inject.py "$f" > "$OUT/$s.tsan.ll"
  if ! link "$OUT/$s.tsan.ll" "$OUT/$s.exe"; then echo "TSAN_GLIR_SAMPLE $s LINK_FAIL"; head -5 "$OUT/$s.exe.link.log"; failed=$((failed+1)); continue; fi
  progs=$((progs+1))
  reports=0; bad_exit=0
  for i in $(seq 1 "$N"); do
    rm -f "$OUT/res.txt"
    GRITRT_RESULT_FILE="$OUT/res.txt" timeout 120 "$OUT/$s.exe" > "$OUT/$s.out.$i" 2>&1; rc=$?
    [ "$rc" != 0 ] && [ "$rc" != 66 ] && bad_exit=$((bad_exit+1))
    h=$(races "$OUT/$s.out.$i"); reports=$((reports + ${h:-0}))
    [ "${h:-0}" = 0 ] && rm -f "$OUT/$s.out.$i"
  done
  total_reports=$((total_reports + reports)); total_bad=$((total_bad + bad_exit))
  [ "$reports" != 0 ] || [ "$bad_exit" != 0 ] && echo "TSAN_GLIR_SAMPLE $s runs=$N bad_exit=$bad_exit data_race_reports=$reports"
  rm -f "$OUT/$s.exe" "$OUT/$s.tsan.ll"
done
[ "$failed" != 0 ] && { echo "TSAN_GLIR_RESULT KHÔNG KIỂM ĐƯỢC: $failed chương trình không liên kết được"; exit 5; }
[ "$progs" = 0 ] && { echo "TSAN_GLIR_RESULT KHÔNG KIỂM ĐƯỢC: không có s*.g.ll trong $DIR"; exit 3; }
echo "TSAN_GLIR_RESULT programs=$progs runs_each=$N reports_total=$total_reports bad_exit_total=$total_bad (đối chứng dương đã bắt; 'không báo' = không phát hiện trong các chương trình/lần chạy đã thử)"
ls "$OUT"/*.out.* 2>/dev/null | head -3 | while read -r f; do echo "--- $f"; head -40 "$f"; done
if [ "$total_reports" != 0 ] || [ "$total_bad" != 0 ]; then echo "TSAN_GLIR_RESULT ĐỎ: reports_total=$total_reports bad_exit_total=$total_bad"; exit 1; fi
exit 0
