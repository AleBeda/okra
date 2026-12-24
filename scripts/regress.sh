#!/usr/bin/env bash
# Regression run over the local corpus (Phase 9): processes every PDF in tests/corpus (not
# tests/corpus/extended: scripts/regress_ext.sh; nor the owner's reviews in tests/corpus/reviews) with
# `okra process -o` (text files: txt and md; mermaid on), compares the outputs with the
# baseline in tests/derived/regress/baseline/ and reports per file: changed lines and time.
# The corpus and the outputs stay local (gitignored; the corpus may be confidential).
#
# Usage: scripts/regress.sh            compare with the baseline (first run: creates it)
#        scripts/regress.sh --accept   make the current outputs the new baseline
#        FILTER=npl scripts/regress.sh only files whose path contains FILTER
#        JOBS=2 scripts/regress.sh     two documents at a time: sooner done, but a document's
#                                      seconds then don't compare with other runs'
#        CACHE=1 scripts/regress.sh    OCR readings kept in tests/derived/regress/ocr and used
#                                      again, for changes after the OCR only: a reading is found
#                                      by its image, not by okra's OCR settings or models. Never
#                                      the run that decides a push, nor with --accept.
# Claim counts: tests/derived/claims.tsv (corpus path <TAB> number of claims) adds
# "claims found/expected" to each listed file's line ("!" when they differ), with the claim
# numbers missing from 1..expected and any extra (above expected, or found twice).
# Nothing is deleted (owner): what is no longer wanted is renamed with a .TO_BE_DELETED
# suffix for the owner to delete: the previous run ($D/current-<date-time>.TO_BE_DELETED),
# a replaced baseline ($D/baseline-<date-time>.TO_BE_DELETED) and each run's output PDFs
# ($D/pdfs-<date-time>.TO_BE_DELETED/).
set -euo pipefail
# Keep a Mac awake while this runs: it takes up to hours, and an idle sleep stalls it
# (2026-12-16: a regression run left on overnight did 50 minutes' work in six hours).
if [[ -z ${OKRA_AWAKE:-} ]] && command -v caffeinate >/dev/null; then
  OKRA_AWAKE=1 exec caffeinate -i "$0" "$@"
fi
cd "$(dirname "$0")/.."
D=tests/derived/regress
if [[ -n ${CACHE:-} ]]; then
  if [[ ${1:-} == --accept ]]; then echo "--accept needs a run without CACHE" >&2; exit 1; fi
  export OKRA_OCR_CACHE=$PWD/$D/ocr; mkdir -p "$OKRA_OCR_CACHE"
fi
cargo build -q --release
OKRA=target/release/okra
CUR=$D/current BASE=$D/baseline
STAMP=$(date +%Y%m%d-%H%M%S)
if [[ -d $CUR ]]; then mv "$CUR" "$D/current-$STAMP.TO_BE_DELETED"; fi
# While running a plain name (a *.TO_BE_DELETED folder may be deleted any time); renamed at
# the end.
PDFS=$D/pdfs-$STAMP
mkdir -p "$CUR" "$PDFS"
CLAIMS=tests/derived/claims.tsv
# One document: its line of the report.
one() {
  set -euo pipefail
  local f=$1
  rel=${f#tests/corpus/}
  key=$(printf '%s' "$rel" | tr '/ ' '__')
  pages=$(pdfinfo "$f" 2>/dev/null | awk '/^Pages/{print $2}')
  t0=$(date +%s)
  # --npl-figure-charts (off by default, ADR-0147) keeps that pass under test.
  if ! "$OKRA" process "$f" --text txt,md --mermaid --npl-figure-charts -o "$CUR/$key" </dev/null >/dev/null 2>"$CUR/$key.err"; then
    echo "FAILED  $rel"; return 0
  fi
  secs=$(( $(date +%s) - t0 ))
  stem=${key%.pdf}
  if [[ -f "$BASE/$stem.txt" ]]; then
    # The first line names okra's version and build: not a change.
    n=$(diff <(tail -n +2 "$BASE/$stem.txt") <(tail -n +2 "$CUR/$stem.txt") | grep -c '^[<>]' || true)
    status=$([[ $n -gt 0 ]] && echo "Δ$n" || echo ok)
  else
    status=new
  fi
  claims=""
  want=$( [[ -f $CLAIMS ]] && awk -F'\t' -v k="$rel" '$1==k {print $2}' "$CLAIMS" || true)
  if [[ -n $want ]]; then
    # A claim whose text starts struck through (~~38. …~~, or its number lost: ~~A compact …)
    # is deleted by the amendment of a marked-up document: not counted.
    found=$( (grep -oE '\[\[claim [0-9]+\]\]( ~~)?' "$CUR/$stem.txt" || true) | { grep -v '~~' || true; } | tr -dc '0-9\n')
    got=$(printf '%s' "$found" | grep -c . || true)
    # Missing: 1..want not found; extra: found above want, or found twice.
    gaps=$(printf '%s\n' "$found" | awk -v w="$want" 'NF { c[$1]++ }
      END { for (i = 1; i <= w; i++) if (!c[i]) m = m " " i
            for (k in c) if (k + 0 > w || c[k] > 1) x = x " " k
            if (m != "") printf " missing%s", m; if (x != "") printf " extra%s", x }')
    flag=""; if [[ $got != "$want" || -n $gaps ]]; then flag=" !"; fi
    claims="  claims $got/$want$flag$gaps"
  fi
  printf '%-6s %4s pages %4s s  %s%s\n' "$status" "$pages" "$secs" "$rel" "$claims"
  mv "$CUR/$key" "$PDFS/" 2>/dev/null || true   # the PDF itself is large; text outputs are compared
}
export -f one
export OKRA CUR BASE PDFS CLAIMS
LINES_FILE=$D/lines-$STAMP
start_all=$(date +%s)
find tests/corpus -name '*.pdf' ! -name '*.ORIG*' ! -path 'tests/corpus/charts/*' \
  ! -path 'tests/corpus/extended/*' ! -path 'tests/corpus/reviews/*' | grep -- "${FILTER:-}" | sort \
  | tr '\n' '\0' | xargs -0 -n 1 -P "${JOBS:-1}" bash -c 'one "$1"' _ | tee "$LINES_FILE"
# Of the lines "status N pages N s …" (not FAILED): files, changed ones, pages.
read -r total changed pages_all < <(awk '$3 == "pages" { n++; p += $2; if ($1 ~ /^Δ/) c++ }
  END { print n + 0, c + 0, p + 0 }' "$LINES_FILE")
mv "$LINES_FILE" "$CUR/report.lines"
secs_all=$(( $(date +%s) - start_all ))
mv "$PDFS" "$PDFS.TO_BE_DELETED" 2>/dev/null || true
echo "files: $total, changed: $changed, pages: $pages_all, time: ${secs_all} s ($(( pages_all * 60 / (secs_all > 0 ? secs_all : 1) )) pages/min)"
if [[ ${1:-} == --accept || ! -d $BASE ]]; then
  if [[ -d $BASE ]]; then mv "$BASE" "$D/baseline-$STAMP.TO_BE_DELETED"; fi
  mv "$CUR" "$BASE"; echo "baseline updated: $BASE (the previous one: $D/baseline-$STAMP.TO_BE_DELETED)"
else
  echo "diff a file: diff $BASE/<name>.txt $CUR/<name>.txt"
fi
