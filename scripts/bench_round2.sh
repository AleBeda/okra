#!/usr/bin/env bash
# OCR engine benchmark, round 2 (see docs/BENCHMARK.md).
# Needs: poppler (pdftoppm, pdftotext), tesseract + tesseract-lang, oar (cargo install oar-ocr-cli),
# models in tests/models (tessdata_best/ for tessbest), corpus in tests/corpus (incl. gt/). Output in tests/derived/bench2/.
# CROP=1: only the 2-column sets (de, us), each page split at the gutter before OCR
# (as the real pipeline will do); results go to <name>_crop.
# ENGINES="tess tessbest": run only these engines (default: all for the set).
set -euo pipefail
cd "$(dirname "$0")/.."
C=tests/corpus; M=$PWD/tests/models; O=tests/derived/bench2
export OAR_HOME=$M
cargo build -q --release --example ocr_eval   # release: CER is O(n·m)
EVAL=target/release/examples/ocr_eval

# name | scan pdf | gt pdf (page-aligned) or "" | pages | tesseract lang | cjk flag
SETS=(
  "de|$C/de/DE_202013012697_U1.pdf|$C/gt/DE202013012697U1.pdf|2 4 6 8 10 12 14 16 18 20|deu|"
  "kr|$C/kr/KR_101444091_B1.pdf|$C/gt/KR101444091B1.pdf|4 7 10 13 16 19 22 25|kor|--cjk"
  "us|$C/us/US_9977536_B2.pdf||$(seq -s ' ' 34 55)|eng|"
)
CROP=${CROP:-0}
STAMP=$(date +%Y%m%d-%H%M%S)
# Nothing is deleted (owner): an earlier result is renamed for the owner to delete.
set_aside() { if [[ -d $1 ]]; then mv "$1" "$1-$STAMP.TO_BE_DELETED"; fi; }

# Split a 2-column page at the gutter: the widest run of near-blank pixel columns
# in the central 40–60% of the width. Writes <out>_L.png and <out>_R.png.
split_columns() { # $1 image, $2 output prefix
  local w x
  w=$(magick identify -format %w "$1")
  x=$(magick "$1" -resize "${w}x1!" -depth 8 gray:- | python3 -I -c '
import sys
col = sys.stdin.buffer.read(); w = len(col)
lo, hi = int(w * .4), int(w * .6)
best, run, start, bs = 0, 0, lo, lo
for i in range(lo, hi):
    if col[i] > 250:                       # near-white column
        if run == 0: start = i
        run += 1
        if run > best: best, bs = run, start
    else:
        run = 0
print(bs + best // 2 if best else w // 2)')
  magick "$1" -crop "${x}x+0+0" +repage "$2_L.png"
  magick "$1" -crop "+${x}+0" +repage "$2_R.png"
}

paddle() { # $1 det $2 rec $3 dict
  oar ocr --device cpu --det "$M/$1" --rec "$M/$2" --dict "$M/$3" "${@:4}"
}

timed() { # run "$@" (may be a shell function), print CPU seconds (user+sys, incl. children)
  local TIMEFORMAT='%U %S' t
  t=$( { time "$@" >/dev/null 2>&1; } 2>&1 )
  awk '{print $1+$2}' <<<"$t"
}

for set in "${SETS[@]}"; do
  IFS='|' read -r name scan gt pages tlang cjk <<<"$set"
  if [[ $CROP == 1 ]]; then
    [[ $name == kr ]] && continue
    src=$O/$name/img; name=${name}_crop
  fi
  d=$O/$name; set_aside "$d/gt"; mkdir -p "$d/img" "$d/gt"   # no stale reference pages
  imgs=()
  for p in $pages; do
    if [[ $CROP == 1 ]]; then
      [[ -f $d/img/p$(printf %02d "$p")_R.png ]] || split_columns "$src/p$(printf %02d "$p").png" "$d/img/p$(printf %02d "$p")"
      imgs+=("$d/img/p$(printf %02d "$p")_L.png" "$d/img/p$(printf %02d "$p")_R.png")
    else
      f=$d/img/p$(printf %02d "$p").png
      [[ -f $f ]] || pdftoppm -r 300 -gray -png -f "$p" -l "$p" -singlefile "$scan" "${f%.png}"
      imgs+=("$f")
    fi
    # zero-padded names keep pages in numeric order when concatenated
    [[ -n $gt ]] && pdftotext -f "$p" -l "$p" "$gt" "$d/gt/p$(printf %02d "$p").txt"
  done
  [[ -z $gt ]] && cp tests/derived/bench/us/gt_body.txt "$d/gt/doc.txt"

  engines=("tess" "v6tiny" "v6medium")
  case $name in
    de*) engines+=("latin5") ;; kr) engines+=("korean5") ;; us*) engines+=("en5") ;;
  esac
  [[ -n ${ENGINES:-} ]] && read -ra engines <<<"$ENGINES"
  for e in "${engines[@]}"; do
    out=$d/$e; set_aside "$out"; mkdir -p "$out"
    case $e in
      tess)     cpu=$(OMP_THREAD_LIMIT=1 timed bash -c 'for i in "$@"; do b=$(basename "$i" .png); tesseract "$i" "'"$out"'/$b" -l '"$tlang"' --psm 3; done; for f in "'"$out"'"/*.txt; do mv "$f" "${f%.txt}.md"; done' _ "${imgs[@]}") ;;
      tessbest) cpu=$(OMP_THREAD_LIMIT=1 timed bash -c 'for i in "$@"; do b=$(basename "$i" .png); tesseract "$i" "'"$out"'/$b" --tessdata-dir "'"$M"'/tessdata_best" -l '"$tlang"' --psm 3; done; for f in "'"$out"'"/*.txt; do mv "$f" "${f%.txt}.md"; done' _ "${imgs[@]}") ;;
      v6tiny)   cpu=$(timed oar ocr --device cpu --size tiny "${imgs[@]}" -o "$out") ;;
      v6medium) cpu=$(timed oar ocr --device cpu --size medium "${imgs[@]}" -o "$out") ;;
      latin5)   cpu=$(timed paddle pp-ocrv6_medium_det.onnx latin_pp-ocrv5_mobile_rec.onnx ppocrv5_latin_dict.txt "${imgs[@]}" -o "$out") ;;
      korean5)  cpu=$(timed paddle pp-ocrv6_medium_det.onnx korean_pp-ocrv5_mobile_rec.onnx ppocrv5_korean_dict.txt "${imgs[@]}" -o "$out") ;;
      en5)      cpu=$(timed paddle pp-ocrv6_medium_det.onnx en_pp-ocrv5_mobile_rec.onnx ppocrv5_en_dict.txt "${imgs[@]}" -o "$out") ;;
    esac
    n=$(wc -w <<<"$pages")
    if [[ -n $gt ]]; then
      cat "$d"/gt/*.txt > "$d/gt_all.txt"
    else
      cp "$d/gt/doc.txt" "$d/gt_all.txt"
    fi
    cat "$out"/*.md > "$out/_all.txt"
    printf "%-3s %-9s cpu/page=%6.1fs  %s\n" "$name" "$e" "$(echo "$cpu / $n" | bc -l)" "$($EVAL "$d/gt_all.txt" "$out/_all.txt" $cjk)"
  done
done
