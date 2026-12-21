#!/bin/bash
# So mã M8 trên corpus khi tắt và bật một cờ nghiên cứu (biến môi trường $FLAG, mặc định GT_BOOL_FLAG — R8 §13).
cd "$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
B=./target/release/examples/rankbench
FLAG=${FLAG:-GT_BOOL_FLAG}
for f in tests/pass/*.gt tests/fail/*.gt; do
  a=$(GT_SRC=$f timeout 60 $B 2>/dev/null | grep '^M8' )
  b=$(env "$FLAG=1" GT_SRC=$f timeout 60 $B 2>/dev/null | grep '^M8' )
  echo "$f|$a|$b"
done > ${OUT:-/tmp/flag_corpus.txt}
echo DONE >> ${OUT:-/tmp/flag_corpus.txt}
