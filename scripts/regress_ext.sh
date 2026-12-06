#!/usr/bin/env bash
# Extended regression (owner, 2026-12-06): the rarer, longer check for key decisions, over
# tests/corpus/extended (a random sample by office, kind, era: tests/corpus/extended/
# SAMPLE.md). Like scripts/regress.sh: processes each PDF with `okra process -o` (txt, md,
# mermaid), compares with the baseline in tests/derived/regress-ext/baseline/ and reports per
# file the changed lines and time. Everything stays local (gitignored).
#
# Held out (never used to tune okra's rules, only to measure them): about a third of the
# documents, chosen by a fixed hash of the publication (its file name) or, for a file
# wrapper (a folder of an application's documents), of the folder, so a wrapper is held out
# whole. Marked `H` on each line; the totals count both sets apart. The list is written to
# tests/derived/regress-ext/manifest.tsv.
#
# Usage: scripts/regress_ext.sh            all documents, compared with the baseline
#                                          (first run: creates it)
#        scripts/regress_ext.sh --new      only documents with no baseline yet (added to the
#                                          corpus since): their outputs join the baseline
#        scripts/regress_ext.sh --accept   all documents, then make them the new baseline
#        FILTER=KR scripts/regress_ext.sh  only paths containing FILTER
#        PRESET=accurate scripts/regress_ext.sh   okra's preset (default fast)
# Per-file logs (detail, text and JSON) go to tests/derived/regress-ext/logs/ (logs-accurate/
# with PRESET=accurate), one per document, replaced by each run: the data for statistics
# over the corpus.
# OCR and chart results are cached in tests/derived/regress-ext/{ocr,charts} (unless
# OKRA_OCR_CACHE / OKRA_CHART_CACHE are set), so a rerun after a change in the text rules is
# fast. Nothing is deleted (owner): replaced runs and baselines are renamed
# *.TO_BE_DELETED, the output PDFs go to pdfs-<date-time>.TO_BE_DELETED/.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build -q --release
OKRA=target/release/okra
ROOT=tests/corpus/extended
D=tests/derived/regress-ext
CUR=$D/current BASE=$D/baseline
MODE=${1:-}
STAMP=$(date +%Y%m%d-%H%M%S)
export OKRA_OCR_CACHE=${OKRA_OCR_CACHE:-$PWD/$D/ocr} OKRA_CHART_CACHE=${OKRA_CHART_CACHE:-$PWD/$D/charts}
mkdir -p "$D" "$OKRA_OCR_CACHE" "$OKRA_CHART_CACHE"
if [[ $MODE == --new ]]; then
  OUTDIR=$D/new-$STAMP
else
  if [[ -d $CUR ]]; then mv "$CUR" "$D/current-$STAMP.TO_BE_DELETED"; fi
  OUTDIR=$CUR
fi
# While running a plain name (a *.TO_BE_DELETED folder may be deleted any time); renamed at
# the end.
PDFS=$D/pdfs-$STAMP
mkdir -p "$OUTDIR" "$PDFS"

# The held-out unit of a corpus path: its wrapper folder (OFFICE/folder/…) or its file.
unit() {
  local rel=${1#"$ROOT"/}
  local rest=${rel#*/}
  if [[ $rest == */* ]]; then printf '%s' "${rel%%/*}/${rest%%/*}"; else printf '%s' "${rel%.pdf}"; fi
}
heldout() {  # a third of the units, by a fixed hash
  local h
  h=$(printf '%s' "$1" | cksum | awk '{print $1}')
  [[ $((h % 3)) -eq 0 ]]
}

printf 'path\toffice\tunit\theldout\tpages\n' > "$D/manifest.tsv"
n=0 n_h=0 changed=0 changed_h=0 new=0 failed=0 pages_all=0
start_all=$(date +%s)
while IFS= read -r f; do
  rel=${f#"$ROOT"/}
  key=$(printf '%s' "$rel" | tr '/ ' '__')
  stem=${key%.pdf}
  u=$(unit "$f")
  h=" "; heldout "$u" && h=H
  pages=$(pdfinfo "$f" 2>/dev/null | awk '/^Pages/{print $2}')
  printf '%s\t%s\t%s\t%s\t%s\n' "$rel" "${rel%%/*}" "$u" "$([[ $h == H ]] && echo yes || echo no)" "${pages:-?}" >> "$D/manifest.tsv"
  if [[ $MODE == --new && -f "$BASE/$stem.txt" ]]; then continue; fi
  t0=$(date +%s)
  if ! "$OKRA" process "$f" --text txt,md --mermaid ${PRESET:+--preset $PRESET} --log detail \
      --log-dir "$PWD/$D/logs${PRESET:+-$PRESET}" -o "$OUTDIR/$key" </dev/null >/dev/null 2>"$OUTDIR/$key.err"; then
    echo "FAILED $h $rel"; failed=$((failed + 1)); continue
  fi
  secs=$(( $(date +%s) - t0 ))
  n=$((n + 1)); pages_all=$((pages_all + ${pages:-0}))
  [[ $h == H ]] && n_h=$((n_h + 1))
  if [[ -f "$BASE/$stem.txt" ]]; then
    # The first line names okra's version and build: not a change.
    d=$(diff <(tail -n +2 "$BASE/$stem.txt") <(tail -n +2 "$OUTDIR/$stem.txt") | grep -c '^[<>]' || true)
    if [[ $d -gt 0 ]]; then
      changed=$((changed + 1)); [[ $h == H ]] && changed_h=$((changed_h + 1))
      status="Δ$d"
    else
      status=ok
    fi
  else
    status=new; new=$((new + 1))
  fi
  printf '%-6s %s %4s pages %4s s  %s\n' "$status" "$h" "$pages" "$secs" "$rel"
  mv "$OUTDIR/$key" "$PDFS/" 2>/dev/null || true   # the PDF itself is large; text outputs are compared
done < <(find "$ROOT" -name '*.pdf' ! -name '*.ORIG*' | grep -- "${FILTER:-}" | sort)
secs_all=$(( $(date +%s) - start_all ))
mv "$PDFS" "$PDFS.TO_BE_DELETED" 2>/dev/null || true
echo "files: $n ($n_h held out), changed: $changed ($changed_h held out), new: $new, failed: $failed," \
  "pages: $pages_all, time: ${secs_all} s ($(( pages_all * 60 / (secs_all > 0 ? secs_all : 1) )) pages/min)"
if [[ $MODE == --new ]]; then
  mkdir -p "$BASE"
  cp -p "$OUTDIR"/* "$BASE"/ 2>/dev/null || true
  mv "$OUTDIR" "$D/new-$STAMP.TO_BE_DELETED"
  echo "added to the baseline: $new documents ($BASE)"
elif [[ $MODE == --accept || ! -d $BASE ]]; then
  if [[ -d $BASE ]]; then mv "$BASE" "$D/baseline-$STAMP.TO_BE_DELETED"; fi
  mv "$CUR" "$BASE"; echo "baseline updated: $BASE"
else
  echo "diff a file: diff $BASE/<name>.txt $CUR/<name>.txt"
fi
