#!/usr/bin/env bash
# Regression run over the local corpus (Phase 9): processes every PDF in tests/corpus with
# `okra process -o` (text files: txt and md; mermaid on), compares the outputs with the
# baseline in tests/derived/regress/baseline/ and reports per file: changed lines and time.
# The corpus and the outputs stay local (gitignored; the corpus may be confidential).
#
# Usage: scripts/regress.sh            compare with the baseline (first run: creates it)
#        scripts/regress.sh --accept   make the current outputs the new baseline
#        FILTER=npl scripts/regress.sh only files whose path contains FILTER
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build -q --release
OKRA=target/release/okra
D=tests/derived/regress
CUR=$D/current BASE=$D/baseline
rm -rf "$CUR"; mkdir -p "$CUR"
total=0 changed=0 pages_all=0
start_all=$(date +%s)
while IFS= read -r f; do
  rel=${f#tests/corpus/}
  key=$(printf '%s' "$rel" | tr '/ ' '__')
  pages=$(pdfinfo "$f" 2>/dev/null | awk '/^Pages/{print $2}')
  t0=$(date +%s)
  if ! "$OKRA" process "$f" --text txt,md --mermaid -o "$CUR/$key" >/dev/null 2>"$CUR/$key.err"; then
    echo "FAILED  $rel"; continue
  fi
  secs=$(( $(date +%s) - t0 ))
  total=$((total + 1)); pages_all=$((pages_all + ${pages:-0}))
  stem=${key%.pdf}
  if [[ -f "$BASE/$stem.txt" ]]; then
    # The first line names okra's version and build: not a change.
    n=$(diff <(tail -n +2 "$BASE/$stem.txt") <(tail -n +2 "$CUR/$stem.txt") | grep -c '^[<>]' || true)
    if [[ $n -gt 0 ]]; then changed=$((changed + 1)); fi
    printf '%-6s %4s pages %4s s  %s\n' "$([[ $n -gt 0 ]] && echo "Δ$n" || echo ok)" "$pages" "$secs" "$rel"
  else
    printf '%-6s %4s pages %4s s  %s\n' "new" "$pages" "$secs" "$rel"
  fi
  rm -f "$CUR/$key"            # the PDF itself is large; text outputs are compared
done < <(find tests/corpus -name '*.pdf' ! -name '*.ORIG*' | grep -- "${FILTER:-}" | sort)
secs_all=$(( $(date +%s) - start_all ))
echo "files: $total, changed: $changed, pages: $pages_all, time: ${secs_all} s ($(( pages_all * 60 / (secs_all > 0 ? secs_all : 1) )) pages/min)"
if [[ ${1:-} == --accept || ! -d $BASE ]]; then
  rm -rf "$BASE"; mv "$CUR" "$BASE"; echo "baseline updated: $BASE"
else
  echo "diff a file: diff $BASE/<name>.txt $CUR/<name>.txt"
fi
