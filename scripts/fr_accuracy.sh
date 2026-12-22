#!/usr/bin/env bash
# Accuracy on whole French publications (PLAN 36): each born-digital EP publication in French
# in the corpus that has the EPO's XML beside it (tests/corpus/fr/<NAME>/<NAME>.pdf with
# <NAME>.xml, or tests/corpus/fr/<NAME>.pdf with <NAME>.xml) is turned into an image-only
# copy (300 dpi, grey), OCR'd, and scored by scripts/fr_score.py: word and word 4-gram F1,
# the whole text and the French claims, and the claims found.
#
# Usage: scripts/fr_accuracy.sh            → tests/derived/fr/<date-time>/scores.tsv
#        OKRA=path/to/okra scripts/fr_accuracy.sh
# The page images and image-only PDFs go to tests/derived/fr/work (overwritten each time).
# Deletes nothing.
set -euo pipefail
cd "$(dirname "$0")/.."
OKRA=${OKRA:-target/release/okra}
OUT=tests/derived/fr/$(date +%Y%m%d-%H%M%S)
WORK=tests/derived/fr/work
mkdir -p "$OUT" "$WORK"
printf 'name\tall_word_f1\tall_4gram_f1\tclaims_word_f1\tclaims_4gram_f1\tclaims\tsecs\n' > "$OUT/scores.tsv"
for pdf in tests/corpus/fr/*/*.pdf tests/corpus/fr/*.pdf; do
  xml=${pdf%.pdf}.xml
  [[ -f $xml ]] || continue
  name=$(basename "${pdf%.pdf}")
  # The image-only copy: every page at 300 dpi in grey, as a scanner would give it.
  w=$WORK/$name
  mkdir -p "$w"
  pdftoppm -r 300 -gray -png "$pdf" "$w/p"
  magick "$w"/p-*.png -density 300 -units PixelsPerInch "$w/$name.pdf"
  start=$(date +%s)
  if ! "$OKRA" process "$w/$name.pdf" --text txt -o "$OUT/$name.pdf" < /dev/null > /dev/null 2> "$OUT/$name.err"; then
    echo "$name: okra failed (see $OUT/$name.err)"
    continue
  fi
  secs=$(( $(date +%s) - start ))
  row=$(python3 -I scripts/fr_score.py "$xml" "$OUT/$name.txt" --tsv "$name")
  printf '%s\t%s\n' "$row" "$secs" | tee -a "$OUT/scores.tsv"
  python3 -I scripts/fr_score.py "$xml" "$OUT/$name.txt" > "$OUT/$name.score.txt"
done
echo "scores: $OUT/scores.tsv"
