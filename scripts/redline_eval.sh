#!/bin/bash
# Claims found in annotated (redlined) amended claim sets against their clean copies.
# For each file-wrapper document `…-CLMS-HWA-…` in tests/corpus, the clean copy filed the same
# day (`CLMSABEX`, else `CLMS`) gives the true claim count; okra reads both.
# Usage: scripts/redline_eval.sh [OUT_DIR]   (OKRA: binary, default target/release/okra)
set -u
cd "$(dirname "$0")/.."
OKRA=${OKRA:-target/release/okra}
OUT=${1:-tests/derived/redline}
export OKRA_OCR_CACHE=${OKRA_OCR_CACHE:-$PWD/tests/derived/regress-ext/ocr2}
mkdir -p "$OUT"
claims() { grep -o '\[\[claim [0-9]*\]\]' "$1" 2>/dev/null | grep -o '[0-9]*' | sort -n | uniq | tr '\n' ' '; }
total=0; found=0; right=0; extra=0
printf "%-58s %5s %5s %5s  %s\n" "annotated claim set" clean found wrong missing
while IFS= read -r hwa; do
  dir=$(dirname "$hwa"); day=$(basename "$hwa" | cut -d- -f1-4)
  clean=$(ls "$dir/$day"-CLMSABEX-*.pdf 2>/dev/null | head -1)
  [ -n "$clean" ] || clean=$(ls "$dir/$day"-CLMS-Claims.pdf 2>/dev/null | head -1)
  [ -n "$clean" ] || continue
  for f in "$hwa" "$clean"; do
    b=$(basename "$f" .pdf)
    [ -s "$OUT/$b.txt" ] && [ "$OUT/$b.txt" -nt "$OKRA" ] && continue
    "$OKRA" process "$f" --text txt --no-progress -o "$OUT/$b.pdf" </dev/null >/dev/null 2>&1
  done
  want=$(claims "$OUT/$(basename "$clean" .pdf).txt" | wc -w | tr -d ' ')
  got=$(claims "$OUT/$(basename "$hwa" .pdf).txt")
  ok=0; bad=0; miss=""
  for n in $got; do if [ "$n" -le "$want" ]; then ok=$((ok + 1)); else bad=$((bad + 1)); fi; done
  for n in $(seq 1 "$want"); do case " $got " in *" $n "*) ;; *) miss="$miss $n" ;; esac; done
  total=$((total + want)); right=$((right + ok)); extra=$((extra + bad))
  printf "%-58s %5s %5s %5s %s\n" "$(basename "$hwa" .pdf | cut -c1-58)" "$want" "$ok" "$bad" "$miss"
done < <(find tests/corpus -name "*-CLMS-HWA-*.pdf" -not -path "*ORIGINALS*" | sort)
echo "claims: $total, found: $right ($(( 100 * right / (total > 0 ? total : 1) )) %), numbers beyond the clean count: $extra"
