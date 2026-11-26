#!/usr/bin/env bash
# Layout eval (Phase 3): scores the layout analysis on cached OCR pages against references.
# Needs: poppler (pdftotext), the corpus (tests/corpus, incl. gt/), and the OCR cache in
# tests/derived/ocrcache/<set>/ (fill it with `cargo run --release --example ocr_dump`,
# with `--digital` for the born-digital sets epd_a1, epd_b1, ded_u1;
# see docs/BENCHMARK.md). References go to tests/derived/layoutref/<set>/.
# RAW=1 scores the Phase 2 output (no layout analysis) instead (gates not applied).
# Exits 1 if a set misses its gate (minimum word F1, 4-gram F1, paragraph-number recall,
# maximum leaked line numbers); see docs/BENCHMARK.md, "Layout eval".
set -euo pipefail
cd "$(dirname "$0")/.."
C=tests/corpus; O=tests/derived; R=$O/layoutref
cargo build -q --release --example layout_eval
EVAL=target/release/examples/layout_eval

# Page-aligned reference from a born-digital PDF, without number-only lines (line and page
# numbers) and lines matching the running header/footer regex $3.
ref_pages() { # $1 set, $2 gt pdf, $3 header regex
  local d=$R/$1 n p
  rm -rf "$d"; mkdir -p "$d"
  n=$(pdfinfo "$2" | awk '/^Pages/{print $2}')
  for ((p = 1; p <= n; p++)); do
    pdftotext -f $p -l $p "$2" - | grep -vE '^[[:space:]]*[0-9]{1,3}[[:space:]]*$' | grep -vE "$3" \
      > "$d/p$(printf %03d $p).txt" || true
  done
}

ref_pages ep_a1 $C/gt/EP3614251A1.pdf '^EP 3 614 251 A1$'
ref_pages ep_b1 $C/gt/EP3614251B1.pdf '^EP 3 614 251 B1$'
ref_pages de_u1 $C/gt/DE202013012697U1.pdf '^DE 20 2013 012 697 U1|^[0-9]+/[0-9]+$'
mkdir -p $R/us_b2; cp $O/bench/us/gt_body.txt $R/us_b2/body.txt

# set | reference | body pages (description and claims, without front page and drawings)
#     | gate: min word F1, min 4-gram F1, min paragraph-number recall, max leaked line numbers
SETS=(
  "ep_a1|$R/ep_a1|2-27|0.960 0.905 0.995 2"
  "ep_b1|$R/ep_b1|3-30|0.955 0.889 0.995 2"
  "de_u1|$R/de_u1|2-37|0.990 0.977 0.995 2"
  "us_b2|$R/us_b2/body.txt|34-55|0.995 0.987 0 2"
  # born-digital originals (ocr_dump --digital): words from the PDF text, same layout
  "epd_a1|$R/ep_a1|2-27|0.999 0.995 0.995 2"
  "epd_b1|$R/ep_b1|3-30|0.999 0.993 0.995 2"
  "ded_u1|$R/de_u1|2-37|0.996 0.983 0.995 2"
)
fail=0
for set in "${SETS[@]}"; do
  IFS='|' read -r name ref pages gate <<<"$set"
  out=$($EVAL $O/ocrcache/$name "$ref" "$pages" ${RAW:+--raw})
  verdict=$(awk -v g="$gate" '{
    split(g, m, " "); for (i = 1; i <= NF; i++) { split($i, kv, "="); v[kv[1]] = kv[2] }
    ok = v["wordF1"] >= m[1] && v["4gramF1"] >= m[2] && v["paraR"] >= m[3] && v["lineNumLeak"] <= m[4]
    print ok ? "ok" : "FAIL (gate " g ")" }' <<<"$out")
  [[ -n ${RAW:-} ]] && verdict=""
  printf "%-6s %s %s\n" "$name" "$out" "$verdict"
  [[ $verdict == FAIL* ]] && fail=1
done
exit $fail
