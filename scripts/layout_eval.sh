#!/usr/bin/env bash
# Layout eval (Phase 3): scores the layout analysis on cached OCR pages against references.
# Needs: poppler (pdftotext), the corpus (tests/corpus, incl. gt/), and the OCR cache in
# tests/derived/ocrcache/<set>/ (fill it with `cargo run --release --example ocr_dump`,
# (us_a: tests/corpus/us/US5913228.pdf, eng),
# with `--digital` for the born-digital sets epd_a1, epd_b1, ded_u1, cnd_b, jpd_a and
# `--paddle` for krp_b1 (kor), cnp_b (chi_sim, CN raster copy), jpp_a (jpn, JP raster copy);
# see docs/BENCHMARK.md). References go to tests/derived/layoutref/<set>/.
# RAW=1 scores the Phase 2 output (no layout analysis) instead (gates not applied).
# Exits 1 if a set misses its gate (minimum word F1, 4-gram F1, paragraph-number recall,
# maximum leaked line numbers); see docs/BENCHMARK.md, "Layout eval".
set -euo pipefail
cd "$(dirname "$0")/.."
C=tests/corpus; O=tests/derived; R=$O/layoutref
cargo build -q --release --example layout_eval
EVAL=target/release/examples/layout_eval
rm -rf tests/derived/layoutref   # made again below, whole

# Page-aligned reference from a born-digital PDF, without number-only lines (line and page
# numbers) and lines matching the running header/footer regex $3.
ref_pages() { # $1 set, $2 gt pdf, $3 header regex
  local d=$R/$1 n p
  mkdir -p "$d"
  n=$(pdfinfo "$2" | awk '/^Pages/{print $2}')
  for ((p = 1; p <= n; p++)); do
    pdftotext -f $p -l $p "$2" - | grep -vE '^[[:space:]]*[0-9]{1,3}[[:space:]]*$' | grep -vE "$3" \
      > "$d/p$(printf %03d $p).txt" || true
  done
}

ref_pages ep_a1 $C/gt/EP3614251A1.pdf '^EP 3 614 251 A1$'
ref_pages ep_b1 $C/gt/EP3614251B1.pdf '^EP 3 614 251 B1$'
ref_pages de_u1 $C/gt/DE202013012697U1.pdf '^DE 20 2013 012 697 U1|^[0-9]+/[0-9]+$'
ref_pages kr_b1 $C/gt/KR101444091B1.pdf '^등록특허 10-1444091$'
ref_pages cn_b $C/cn/CN_110262743_B.pdf '^CN 110262743 B$|^(说|明|书|权|利|要|求)$|^[0-9]+/[0-9]+ 页$'
ref_pages jp_a $C/gt/JP2024177045A.pdf '^\([0-9]+\)$|^JP 2024-177045 A 2024\.12\.19$'
mkdir -p $R/us_b2; cp $O/bench/us/gt_body.txt $R/us_b2/body.txt
# Dithered EPO scan (ADR-0038): the WO A1 pamphlet of EP24727998 (image only, cache from
# `ocr_dump "tests/corpus/dither/24727998-…-A1.pdf" …/dith_a1 eng`, which thickens
# dithered pages as the pipeline does); reference: the description text from Espacenet
# (Word file, extracted by scripts/docx_text.py).
mkdir -p $R/dith_a1
python3 -I scripts/docx_text.py "$C/dither/EP4695665A1_Description_20261127_0101.docx" > $R/dith_a1/body.txt

# US grant (1999) with the USPTO's own OCR layer as reference (owner: published, not
# confidential): each column cropped separately, because the layer interleaves the columns
# line by line; scored lower-cased (--fold-case), because that OCR reads initial "s" as
# "S". Its line-end hyphens are dropped ("embodi ment"), which caps the scores.
ref_columns() { # $1 set, $2 pdf, $3 gutter x (pt), $4 header regex
  local d=$R/$1 n p w h
  mkdir -p "$d"
  n=$(pdfinfo "$2" | awk '/^Pages/{print $2}')
  read -r w h < <(pdfinfo "$2" | awk '/^Page size/{print int($3 + 1), int($5 + 1)}')
  for ((p = 1; p <= n; p++)); do
    { pdftotext -f $p -l $p -x 0 -y 0 -W $3 -H $h "$2" -
      pdftotext -f $p -l $p -x $3 -y 0 -W $((w - $3)) -H $h "$2" -; } |
      grep -vE '^[[:space:]]*[0-9]{1,3}[[:space:]]*$' | grep -vE "$4" \
      > "$d/p$(printf %03d $p).txt" || true
  done
}
ref_columns us_a $C/us/US5913228_with_orig_text_layer.pdf 286 '^5,913(,228)?$|^,228$'

# set | reference | body pages (description and claims, without front page and drawings)
#     | gate: min word F1, min 4-gram F1, min paragraph-number recall, max leaked line numbers
SETS=(
  "ep_a1|$R/ep_a1|2-27|0.960 0.905 0.995 2"
  "ep_b1|$R/ep_b1|3-30|0.955 0.889 0.995 2"
  "de_u1|$R/de_u1|2-37|0.990 0.977 0.995 2"
  "us_b2|$R/us_b2/body.txt|34-55|0.995 0.987 0 2"
  # born-digital originals (ocr_dump --digital): words from the PDF text, same layout
  "epd_a1|$R/ep_a1|2-27|0.999 0.995 0.995 2"
  "epd_b1|$R/ep_b1|3-30|0.999 0.992 0.995 2"
  "ded_u1|$R/de_u1|2-37|0.996 0.983 0.995 2"
  "us_a|$R/us_a|11-17|0.970 0.895 0 2|--fold-case"
  # leak 6: "FIG. 5", "35 U.S.C." are real; the reference writes "FIG.5" without a space
  "dith_a1|$R/dith_a1/body.txt|1-37|0.960 0.925 0.995 6"
  # CJK scans with PaddleOCR (ocr_dump --paddle), scored by characters (--cjk)
  "krp_b1|$R/kr_b1|3-31|0.990 0.960 0.995 2|--cjk"
  # cnp_b: tiny recognizer since ADR-0067 (paragraph recall 0.9945: 6 of 365 missed)
  "cnp_b|$R/cn_b|2-33|0.990 0.975 0.990 2|--cjk"
  "jpp_a|$R/jp_a|2-14|0.955 0.915 0 6|--cjk"
  # CJK born-digital
  "cnd_b|$R/cn_b|2-33|0.999 0.985 0.995 2|--cjk"
  "jpd_a|$R/jp_a|2-14|0.999 0.995 0 2|--cjk"
)
fail=0
for set in "${SETS[@]}"; do
  IFS='|' read -r name ref pages gate flags <<<"$set"
  out=$($EVAL $O/ocrcache/$name "$ref" "$pages" ${RAW:+--raw} $flags)
  verdict=$(awk -v g="$gate" '{
    split(g, m, " "); for (i = 1; i <= NF; i++) { split($i, kv, "="); v[kv[1]] = kv[2] }
    ok = v["wordF1"] >= m[1] && v["4gramF1"] >= m[2] && v["paraR"] >= m[3] && v["lineNumLeak"] <= m[4]
    print ok ? "ok" : "FAIL (gate " g ")" }' <<<"$out")
  [[ -n ${RAW:-} ]] && verdict=""
  printf "%-6s %s %s\n" "$name" "$out" "$verdict"
  [[ $verdict == FAIL* ]] && fail=1
done
exit $fail
