#!/usr/bin/env bash
# Chart-set run: processes the PDFs in tests/corpus/charts/ (local, gitignored) with
# `okra process --mermaid` and scores chart detection against the owner's index of chart
# pages (tests/corpus/charts/Index of chart pages.txt; physical page numbers) with
# scripts/charts_score.py. Separate from scripts/regress.sh, which skips this folder.
# Nothing is deleted (owner): the previous run is renamed $D/current-<date-time>.TO_BE_DELETED.
#
# Usage: scripts/charts.sh             run and score
#        FILTER=US6061 scripts/charts.sh   only files whose name contains FILTER
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build -q --release
OKRA=${OKRA:-target/release/okra}
D=tests/derived/charts
CUR=$D/current
STAMP=$(date +%Y%m%d-%H%M%S)
if [[ -d $CUR ]]; then mv "$CUR" "$D/current-$STAMP.TO_BE_DELETED"; fi
mkdir -p "$CUR"
start_all=$(date +%s)
for f in tests/corpus/charts/*.pdf; do
  [[ $f == *"${FILTER:-}"* ]] || continue
  name=$(basename "$f")
  t0=$(date +%s)
  if ! "$OKRA" process "$f" --text txt --mermaid -o "$CUR/$name" </dev/null >/dev/null 2>"$CUR/${name%.pdf}.err"; then
    echo "FAILED  $name"; continue
  fi
  printf '%4s s  %s\n' "$(( $(date +%s) - t0 ))" "$name"
  mv "$CUR/$name" "$CUR/${name%.pdf}.out.pdf.TO_BE_DELETED"
done
echo "time: $(( $(date +%s) - start_all )) s"
python3 scripts/charts_score.py "$CUR"
