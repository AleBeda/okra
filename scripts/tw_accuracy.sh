#!/usr/bin/env bash
# Accuracy on real Taiwanese scans (PLAN 36): each TW publication in the corpus that has
# TIPO's XML of the same document beside it (tests/corpus/tw/<NAME>/<NAME>.pdf with
# <NAME>-grant.xml or <NAME>-publication.xml) is OCR'd and scored by scripts/tw_score.py:
# CJK character and 4-gram F1, the whole text and the claims, and the claims found.
#
# Usage: scripts/tw_accuracy.sh            → tests/derived/tw/<date-time>/scores.tsv
#        OKRA=path/to/okra scripts/tw_accuracy.sh
# Deletes nothing.
set -euo pipefail
cd "$(dirname "$0")/.."
OKRA=${OKRA:-target/release/okra}
OUT=tests/derived/tw/$(date +%Y%m%d-%H%M%S)
mkdir -p "$OUT"
printf 'name\tall_char_f1\tall_4gram_f1\tclaims_char_f1\tclaims_4gram_f1\tclaims\tsecs\n' > "$OUT/scores.tsv"
for dir in tests/corpus/tw/*/; do
  name=$(basename "$dir")
  pdf=$dir$name.pdf
  xml=$(ls "$dir$name"-grant.xml "$dir$name"-publication.xml 2>/dev/null | head -1 || true)
  [[ -f $pdf && -n $xml ]] || continue
  start=$(date +%s)
  if ! "$OKRA" process "$pdf" --text txt -o "$OUT/$name.pdf" < /dev/null > /dev/null 2> "$OUT/$name.err"; then
    echo "$name: okra failed (see $OUT/$name.err)"
    continue
  fi
  secs=$(( $(date +%s) - start ))
  row=$(python3 -I scripts/tw_score.py "$xml" "$OUT/$name.txt" --tsv "$name")
  printf '%s\t%s\n' "$row" "$secs" | tee -a "$OUT/scores.tsv"
  python3 -I scripts/tw_score.py "$xml" "$OUT/$name.txt" > "$OUT/$name.score.txt"
done
echo "scores: $OUT/scores.tsv"
