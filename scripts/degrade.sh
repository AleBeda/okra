#!/usr/bin/env bash
# Degradation series (owner, 2026-12-01): accuracy of okra's OCR on scans made from
# born-digital publications, clean and with one artefact at a time (skew, low resolution,
# pepper noise, dust and scratches, distortion, 1-bit fax, JPEG). For each sample (10 pages of one publication
# per language) the reference is okra's text of the original pages (the PDF's own text);
# each variant is an image-only PDF of the same pages, scored with examples/ocr_eval.
# Writes tests/derived/degrade/<date-time>/ (gitignored, the corpus may be confidential)
# with scores.tsv; scripts/performance_charts.py turns it into docs/ charts. Deletes nothing.
# Disk (owner, 2026-12-06: 18 GB of images and PDFs): only texts and scores are kept per
# variant (ref.txt, hyp.txt, hyp.err); the page images and PDFs are made in a scratch folder
# per language, tests/derived/degrade/work/<lang>, overwritten by each variant (a variant's
# pages can be remade any time; scripts/artefact_thumbs.sh shows each artefact).
#
# Usage: scripts/degrade.sh            all samples
#        ONLY=kor scripts/degrade.sh   one language
#        ARTEFACT=noise scripts/degrade.sh   one artefact (several: ARTEFACT=clean,dirt)
#        PRESET=accurate scripts/degrade.sh  okra's preset for the variants (default: fast)
set -uo pipefail
cd "$(dirname "$0")/.."
# OKRA, EVAL: other binaries (a trial build); otherwise the release build is made.
if [[ -z ${OKRA:-} ]]; then
  cargo build -q --release
  cargo build -q --release --example ocr_eval
fi
OKRA=${OKRA:-target/release/okra}
EVAL=${EVAL:-target/release/examples/ocr_eval}
OUT=tests/derived/degrade/$(date +%Y%m%d-%H%M%S)
mkdir -p "$OUT"

# language (or language/name), pages: PDF:first-last, several joined with + (description
# pages). SAMPLES in the environment replaces them (scripts/release_data.sh: whole
# publications, ARTEFACT=clean).
DEFAULT_SAMPLES="
eng tests/corpus/ep/EP1058924B1.pdf:3-12
deu tests/corpus/de/DE102023124586A1.pdf:3-12
fra tests/corpus/fr/EP_4024803_A1.pdf:6-9+tests/corpus/fr/EP_4024803_A1.pdf:12-12+tests/corpus/fr/EP_4024803_A1.pdf:19-19
chi_sim tests/corpus/hk/HK40068085A.pdf:5-14
jpn tests/corpus/jp/JP7698797B2.pdf:3-12
kor tests/corpus/kr/KR20250078468A.pdf:6-15
"
SAMPLES=${SAMPLES:-$DEFAULT_SAMPLES}
# artefact, level, render dpi, ImageMagick operations on each 300-dpi (or lower) page.
# Noise (owner): single black pixels at random, 1, 4 or 16 specks per character of a typical
# patent page (5,000 characters; owner, 2026-12-06: 1/20 and 1/5 hardly mattered), at the
# variant's resolution (`noise150`, `noise120`: the same specks are larger next to the
# characters).
# Dirt (owner, 2026-12-01): dust and scratches (scripts/dirt.py), light, medium or heavy, the
# same on paper at 300 and 150 dpi. Local damage: a band of a few lines blotched and
# scratched, the rest clean (the line-level re-read).
VARIANTS="
clean|0|300|
skew|1|300|-background white -rotate 1 FIT
skew|2|300|-background white -rotate 2 FIT
skew|4|300|-background white -rotate 4 FIT
dpi|200|200|
dpi|150|150|
dpi|120|120|
dpi|75|75|
noise|1|300|PEPPER 1
noise|4|300|PEPPER 0.25
noise|16|300|PEPPER 0.0625
noise150|1|150|PEPPER 1
noise150|4|150|PEPPER 0.25
noise150|16|150|PEPPER 0.0625
noise120|1|120|PEPPER 1
noise120|4|120|PEPPER 0.25
noise120|16|120|PEPPER 0.0625
dirt|1|300|DIRT 1
dirt|2|300|DIRT 2
dirt|3|300|DIRT 3
dirt150|1|150|DIRT 1
dirt150|2|150|DIRT 2
dirt150|3|150|DIRT 3
local|1|300|DIRT 4
distortion|1|300|-background white -wave 4x1400 -distort Barrel 0,0,0.015,1
distortion|2|300|-background white -wave 9x1100 -distort Barrel 0,0,0.03,1
fax|200|200|-threshold 60% -type bilevel
jpeg|30|300|-quality 30
jpeg|15|300|-quality 15
"
printf 'lang\tartefact\tlevel\tsecs\tcer\tprecision\trecall\tf1\tparanum\n' > "$OUT/scores.tsv"
echo "$SAMPLES" | while read -r tag spec; do
  [[ -z $tag ]] && continue
  lang=${tag%%/*}   # a tag is the language, or language/name (several samples per language)
  [[ -n ${ONLY:-} && $lang != "$ONLY" ]] && continue
  d="$OUT/$tag"; mkdir -p "$d"
  scratch="tests/derived/degrade/work/$tag"; mkdir -p "$scratch/pages" "$scratch/v"  # overwritten
  # Only this sample's pages: the scratch folder keeps earlier runs' files, and a sample with
  # other parts or pages (scripts/quick_accuracy.sh) would take them in.
  k=0 parts=()
  for part in ${spec//+/ }; do
    pdf=${part%:*} range=${part##*:}
    k=$((k + 1))
    pdfseparate -f "${range%-*}" -l "${range#*-}" "$pdf" "$scratch/pages/s$k-p-%03d.pdf"
    for ((i = 10#${range%-*}; i <= 10#${range#*-}; i++)); do
      parts+=("$(printf '%s/pages/s%d-p-%03d.pdf' "$scratch" "$k" "$i")")
    done
  done
  pdfunite "${parts[@]}" "$scratch/original.pdf"
  "$OKRA" process "$scratch/original.pdf" --text txt -o "$scratch/ref.pdf" </dev/null >/dev/null 2>"$d/ref.err"
  cp "$scratch/ref.txt" "$d/ref.txt"
  case $lang in chi_sim|chi_tra|jpn|kor) cjk=--cjk;; *) cjk=;; esac
  echo "$VARIANTS" | while IFS='|' read -r art level dpi ops; do
    [[ -z $art ]] && continue
    [[ -n ${ARTEFACT:-} && ",$ARTEFACT," != *",$art,"* ]] && continue
    v="$scratch/v"                       # images and PDFs: scratch
    keep="$d/$art-$level"; mkdir -p "$keep"
    pdftoppm -r "$dpi" -gray -png "$scratch/original.pdf" "$v/p"
    ext=png; [[ $art == jpeg ]] && ext=jpg
    # Only this variant's pages (the scratch folder holds earlier variants' files too).
    made=()
    # pdftoppm pads page numbers to the width of the last one (p-1 or p-01 …).
    n=$(pdfinfo "$scratch/original.pdf" | awk '/^Pages/{print $2}')
    for ((i = 1; i <= n; i++)); do
      img=$(printf '%s/p-%0*d.png' "$v" "${#n}" "$i")
      made+=("${img%.png}.v.$ext")
      if [[ $ops == DIRT* ]]; then
        read -r w h < <(magick identify -format "%w %h" "$img")
        # The page number seeds the dirt (not `n`: that is the page count of the loop).
        pg=${img##*/p-}; pg=${pg%.png}
        python3 -I scripts/dirt.py "$w" "$h" "$dpi" "${ops#DIRT }" "$((10#$pg))" "${img%.png}.mvg"
        magick "$img" -draw "@${img%.png}.mvg" "${img%.png}.v.$ext"
      elif [[ $ops == PEPPER* ]]; then
        read -r w h < <(magick identify -format "%w %h" "$img")
        python3 -I scripts/pepper.py "$w" "$h" "${ops#PEPPER }" "${img%.png}.mask.pbm"
        magick "$img" "${img%.png}.mask.pbm" -compose Multiply -composite "${img%.png}.v.$ext"
      else
        # Back to the page's size: a skewed or curled scan keeps its paper size (ImageMagick
        # enlarges the canvas to fit rotated corners and waves). Skew (FIT): the turned page
        # is scaled into the paper, as when a sheet lies crooked on a larger scanner glass;
        # cropping would cut off its margins and corners.
        read -r w h < <(magick identify -format "%w %h" "$img")
        fit=""
        if [[ $ops == *FIT ]]; then ops=${ops% FIT}; fit="-resize ${w}x${h}"; fi
        # shellcheck disable=SC2086
        # +repage: rotate and wave leave a page offset that shifts the image in the PDF.
        magick "$img" $ops +repage $fit +repage -gravity center -background white -extent "${w}x${h}" +repage "${img%.png}.v.$ext"
      fi
    done
    magick "${made[@]}" -density "$dpi" -units PixelsPerInch "$v/image.pdf"
    t0=$(date +%s)
    # shellcheck disable=SC2086
    # A run that fails leaves the last variant's text in the scratch folder: never score it.
    if ! "$OKRA" process "$v/image.pdf" --text txt ${PRESET:+--preset $PRESET} -o "$v/hyp.pdf" </dev/null >/dev/null 2>"$keep/hyp.err"; then
      echo "$tag $art $level: okra failed (see $keep/hyp.err)"
      continue
    fi
    secs=$(( $(date +%s) - t0 ))
    cp "$v/hyp.txt" "$keep/hyp.txt"
    score=$("$EVAL" "$d/ref.txt" "$keep/hyp.txt" $cjk 2>/dev/null | sed 's/[a-zA-Z_]*=//g')
    printf '%s\t%s\t%s\t%s\t%s\n' "$tag" "$art" "$level" "$secs" "$score" >> "$OUT/scores.tsv"
    echo "$tag $art $level: $score"
  done
done
echo "scores: $OUT/scores.tsv"
