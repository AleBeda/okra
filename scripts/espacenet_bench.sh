#!/usr/bin/env bash
# okra against the European Patent Office's own texts (PLAN item 14, ADR-0099–0102): for each
# publication downloaded from the European Publication Server into
# tests/corpus/espacenet/<publication>/ (the scanned PDF with the EPO's text layer, and the
# EPO's XML), okra reads a copy of the PDF, then `okra compare` sets its text against the XML
# and against the PDF's text layer. Scans only: a typeset publication (most of its pages carry
# real text, as the EPO's PDFs do from about 1998) is left out, since okra takes its text as
# it is and the comparison would set the EPO's text against itself. Everything goes to tests/derived/espacenet/ (gitignored):
#   okra/<pub>.txt, .md, .pdf        okra's reading (the downloads stay untouched)
#   combined-xml.html, -layer.html   one report over all publications (and pairs-*.tsv)
#   <pub>/vs-xml.html, vs-layer.html summary pages
#   <pub>/review.html                review page (vs the text layer: the snippets come from
#                                     the office PDF); its saved decisions go to
#                                     decisions/<pub>-pdf.decisions.json
#   <pub>/errors.tsv                 okra's errors by cause (from the decisions if saved,
#                                     else automatic hints against the XML)
# Usage: scripts/espacenet_bench.sh [FILTER]   (only publications whose name contains FILTER)
#        FRESH=1 scripts/espacenet_bench.sh    (read every PDF again, e.g. after changing okra)
set -euo pipefail
cd "$(dirname "$0")/.."
okra=${OKRA:-target/release/okra}
src=tests/corpus/espacenet
out=tests/derived/espacenet
filter=${1:-}
mkdir -p "$out/okra" "$out/decisions"
: > "$out/pairs-xml.tsv"
: > "$out/pairs-layer.tsv"
for dir in "$src"/*/; do
  pub=$(basename "$dir")
  [[ -n $filter && $pub != *"$filter"* ]] && continue
  pdf=$(ls "$dir"*.pdf 2>/dev/null | head -1 || true)
  xml=$(ls "$dir"*.xml 2>/dev/null | grep -vi '/toc\.xml$' | head -1 || true)
  [[ -z $pdf ]] && { echo "$pub: no PDF, skipped"; continue; }
  txt=$out/okra/$pub.txt
  if [[ -n ${FRESH:-} || ! -f $txt || $okra -nt $txt ]]; then
    cp "$pdf" "$out/okra/$pub.orig.pdf"
    "$okra" process "$out/okra/$pub.orig.pdf" --text txt,md --no-progress -o "$out/okra/$pub.pdf" \
      > "$out/okra/$pub.log" 2>&1
    echo "$pub: $(head -1 "$out/okra/$pub.log" | sed 's/^ *//')"
  fi
  # Typeset publications (the EPO's PDFs from about 1998 on carry real text): okra takes that
  # text as it is, so the comparison would set the EPO's text against itself. Scans only.
  read -r ocrd born < <(head -1 "$out/okra/$pub.log" | sed -E 's/.*\(([0-9]+) OCR.d, ([0-9]+) born-digital\).*/\1 \2/')
  if [[ ${born:-0} -gt ${ocrd:-0} ]]; then
    echo "$pub: typeset ($born of $((ocrd + born)) pages carry text), not a scan: left out"
    continue
  fi
  mkdir -p "$out/$pub"
  dl=$out/decisions/$(basename "${pdf%.*}")-pdf.decisions.json
  dx=$out/decisions/$(basename "${xml%.*}")-xml.decisions.json
  # Paths in the lists are relative to the lists' folder.
  printf '%s\t%s%s\n' "okra/$pub.txt" "../../../$pdf" "$([[ -f $dl ]] && printf '\tdecisions/%s' "$(basename "$dl")")" >> "$out/pairs-layer.tsv"
  dec=()
  [[ -f $dl ]] && dec=(--decisions "$dl")
  "$okra" compare "$txt" "$pdf" --summary --html "$out/$pub/vs-layer.html" \
    --review "$out/$pub/review.html" ${dec[@]+"${dec[@]}"} > /dev/null
  if [[ -n $xml ]]; then
    printf '%s\t%s%s\n' "okra/$pub.txt" "../../../$xml" "$([[ -f $dx ]] && printf '\tdecisions/%s' "$(basename "$dx")")" >> "$out/pairs-xml.tsv"
    "$okra" compare "$txt" "$xml" --summary --html "$out/$pub/vs-xml.html" > /dev/null
  fi
  # okra's errors: from the review verdicts if saved, else hints against the XML (the cleaner
  # of the two office texts).
  if [[ -f $dl ]]; then
    "$okra" compare "$txt" "$pdf" --summary --decisions "$dl" --errors "$out/$pub/errors.tsv" > /dev/null
  elif [[ -n $xml ]]; then
    "$okra" compare "$txt" "$xml" --summary --errors "$out/$pub/errors.tsv" > /dev/null
  fi
done
echo
echo "=== okra against the EPO's XML"
"$okra" compare --pairs "$out/pairs-xml.tsv" --html "$out/combined-xml.html"
echo
echo "=== okra against the EPO's text layer"
"$okra" compare --pairs "$out/pairs-layer.tsv" --html "$out/combined-layer.html"
echo
echo "Pages in $out: combined-xml.html, combined-layer.html, <publication>/review.html"
