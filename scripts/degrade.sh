#!/usr/bin/env bash
# Degradation series (owner, 2026-12-01): accuracy of okra's OCR on scans made from
# born-digital publications, clean and with one artefact at a time (skew, low resolution,
# pepper noise, distortion, 1-bit fax, JPEG). For each sample (10 pages of one publication
# per language) the reference is okra's text of the original pages (the PDF's own text);
# each variant is an image-only PDF of the same pages, scored with examples/ocr_eval.
# Writes tests/derived/degrade/<date-time>/ (gitignored, the corpus may be confidential)
# with scores.tsv; scripts/performance_charts.py turns it into docs/ charts. Deletes nothing.
#
# Usage: scripts/degrade.sh            all samples
#        ONLY=kor scripts/degrade.sh   one language
set -uo pipefail
cd "$(dirname "$0")/.."
cargo build -q --release
cargo build -q --release --example ocr_eval
OKRA=target/release/okra
EVAL=target/release/examples/ocr_eval
OUT=tests/derived/degrade/$(date +%Y%m%d-%H%M%S)
mkdir -p "$OUT"

# language, publication, first page, last page (description pages).
SAMPLES="
eng tests/corpus/ep/EP1058924B1.pdf 3 12
deu tests/corpus/de/DE102023124586A1.pdf 3 12
chi_sim tests/corpus/hk/HK40068085A.pdf 5 14
jpn tests/corpus/jp/JP7698797B2.pdf 3 12
kor tests/corpus/kr/KR20250078468A.pdf 6 15
"
# artefact, level, render dpi, ImageMagick operations on each 300-dpi (or lower) page.
VARIANTS="
clean|0|300|
skew|1|300|-background white -rotate 1
skew|2|300|-background white -rotate 2
skew|4|300|-background white -rotate 4
dpi|200|200|
dpi|150|150|
dpi|120|120|
noise|1|300|-attenuate 0.15 +noise Impulse -threshold 55%
noise|2|300|-attenuate 0.35 +noise Impulse -threshold 55%
distortion|1|300|-background white -wave 4x1400 -distort Barrel 0,0,0.015,1
distortion|2|300|-background white -wave 9x1100 -distort Barrel 0,0,0.03,1
fax|200|200|-threshold 60% -type bilevel
jpeg|30|300|-quality 30
jpeg|15|300|-quality 15
"
printf 'lang\tartefact\tlevel\tsecs\tcer\tprecision\trecall\tf1\tparanum\n' > "$OUT/scores.tsv"
echo "$SAMPLES" | while read -r lang pdf first last; do
  [[ -z $lang ]] && continue
  [[ -n ${ONLY:-} && $lang != "$ONLY" ]] && continue
  d="$OUT/$lang"; mkdir -p "$d/pages"
  pdfseparate -f "$first" -l "$last" "$pdf" "$d/pages/p-%03d.pdf"
  pdfunite "$d"/pages/p-*.pdf "$d/original.pdf"
  "$OKRA" process "$d/original.pdf" --text txt -o "$d/ref.pdf" </dev/null >/dev/null 2>"$d/ref.err"
  case $lang in chi_sim|chi_tra|jpn|kor) cjk=--cjk;; *) cjk=;; esac
  echo "$VARIANTS" | while IFS='|' read -r art level dpi ops; do
    [[ -z $art ]] && continue
    v="$d/$art-$level"; mkdir -p "$v"
    pdftoppm -r "$dpi" -gray -png "$d/original.pdf" "$v/p"
    ext=png; [[ $art == jpeg ]] && ext=jpg
    for img in "$v"/p-*.png; do
      # shellcheck disable=SC2086
      magick "$img" $ops "${img%.png}.v.$ext"
    done
    magick "$v"/p-*.v.$ext -density "$dpi" -units PixelsPerInch "$v/image.pdf"
    t0=$(date +%s)
    "$OKRA" process "$v/image.pdf" --text txt -o "$v/hyp.pdf" </dev/null >/dev/null 2>"$v/hyp.err"
    secs=$(( $(date +%s) - t0 ))
    score=$("$EVAL" "$d/ref.txt" "$v/hyp.txt" $cjk 2>/dev/null | sed 's/[a-zA-Z_]*=//g')
    printf '%s\t%s\t%s\t%s\t%s\n' "$lang" "$art" "$level" "$secs" "$score" >> "$OUT/scores.tsv"
    echo "$lang $art $level: $score"
  done
done
echo "scores: $OUT/scores.tsv"
