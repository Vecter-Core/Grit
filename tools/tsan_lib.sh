# Dùng chung cho hai pipeline. Chỉ miễn thread leak khi tính races.
tsan_reports() {
  awk '/(WARNING|ERROR|FATAL): ThreadSanitizer/ {n++} END {print n+0}' "$1"
}

races() {
  awk '/(WARNING|ERROR|FATAL): ThreadSanitizer/ && !/thread leak/ {n++} END {print n+0}' "$1"
}

bad_exit() {
  case "$1" in
    0) return 1 ;;
    66) if [ "$(tsan_reports "$2")" -gt 0 ]; then return 1; fi ;;
  esac
  return 0
}

# Cộng vào hai bộ đếm của mẫu hiện tại.
sample_result() {
  local h
  if ! h=$(races "$2"); then
    bad_exit=$((bad_exit+1))
    return 0
  fi
  if bad_exit "$1" "$2"; then
    bad_exit=$((bad_exit+1))
  elif [ "$(tsan_reports "$2")" = 0 ]; then
    rm -f "$2"
  fi
  reports=$((reports+h))
}

run_rate() {
  local i rc h
  hits=0
  bad=0
  for i in $(seq 1 "$CR"); do
    rm -f "$OUT/rate.res"
    GRITRT_RESULT_FILE="$OUT/rate.res" timeout 120 "$1" > "$OUT/rate.out" 2>&1
    rc=$?
    if bad_exit "$rc" "$OUT/rate.out" || ! h=$(races "$OUT/rate.out"); then
      bad=$((bad+1))
    elif [ "$h" -gt 0 ]; then
      hits=$((hits+1))
    fi
  done
}

control() {
  local hits bad
  run_rate "$3"
  if [ "$bad" -gt 0 ]; then
    echo "${4}_CONTROL $1 BAD_EXIT bad_exit=$bad/$CR"
    ctl_fail=1
    return
  fi
  case "$2" in
    neg) if [ "$hits" = 0 ]; then echo "${4}_CONTROL $1 OK (đối chứng âm: 0/$CR báo, đúng)"; else echo "${4}_CONTROL $1 BÁO SAI ($hits/$CR)"; ctl_fail=1; fi ;;
    *) if [ "$hits" -ge 1 ]; then echo "${4}_CONTROL $1 CAUGHT detection_rate=$hits/$CR"; else echo "${4}_CONTROL $1 MISSED detection_rate=0/$CR (KHÔNG ĐỦ NHẠY)"; ctl_fail=1; fi
       rate_lines="$rate_lines $1=$hits/$CR" ;;
  esac
}
