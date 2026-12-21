#!/bin/bash
cd "$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
B=./target/release/examples/rankbench
for f in tests/pass/*.gt tests/fail/*.gt; do
  a=$(GT_SRC=$f timeout 60 $B 2>/dev/null | grep '^M8' )
  b=$(GT_FIELD_COPY=1 GT_SRC=$f timeout 60 $B 2>/dev/null | grep '^M8' )
  echo "$f|$a|$b"
done > ${OUT:-/tmp/field_copy_corpus.txt}
echo DONE >> ${OUT:-/tmp/field_copy_corpus.txt}
