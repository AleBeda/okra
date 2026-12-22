#!/usr/bin/env bash
# The data for the docs that report results, gathered at each minor release (owner,
# 2026-12-13: docs/PERFORMANCE.md, docs/SHOWCASE.md and every docs/heuristics/*_HEURISTICS.md are updated
# then; see CLAUDE.md, "Minor release"). Run on an idle machine (speed is measured). Writes
# tests/derived/release/<version>-<date>/ (gitignored: the corpus may be confidential):
#   regress.log, stats.md   the regression and scripts/release_stats.py's figures (corpus,
#                           speed, claims, numbering check, markers, tables, flowcharts)
#   corpus.md               scripts/corpus_stats.py: both suites by office, kind, language and
#                           era (docs/TESTING.md)
#   accuracy.tsv            word F1 of whole publications OCR'd from image-only copies
#                           (PERFORMANCE.md, Accuracy on scans of known text)
#   tw_accuracy.tsv         TW scans against TIPO's XML (scripts/tw_accuracy.sh)
#   fr_accuracy.tsv         French EP publications, image-only copies, against the EPO's
#                           XML (scripts/fr_accuracy.sh)
#   degrade/, accurate/     the artefact series, --preset fast and accurate (PERFORMANCE.md,
#                           Robustness; charts by scripts/performance_charts.py)
#   showcase/               okra's text of the SHOWCASE.md pages, to compare with the page
# Then update the Markdown pages from these files (numbers, the version and date they name).
# Nothing is deleted.
#
# Usage: scripts/release_data.sh          everything (hours: the artefact series is the most)
#        QUICK=1 scripts/release_data.sh  regression, stats and showcase only (about 1.5 h)
#        REUSE=1 ...                      take the last regression run (tests/derived/regress/
#                                          current and the log given in REGRESS_LOG) instead
set -euo pipefail
# Keep a Mac awake while this runs: it takes up to hours, and an idle sleep stalls it
# (2026-12-16: a regression run left on overnight did 50 minutes' work in six hours).
if [[ -z ${OKRA_AWAKE:-} ]] && command -v caffeinate >/dev/null; then
  OKRA_AWAKE=1 exec caffeinate -i "$0" "$@"
fi
cd "$(dirname "$0")/.."
version=$(awk -F'"' '/^version/ {print $2; exit}' Cargo.toml)
OUT=tests/derived/release/$version-$(date +%Y%m%d)
mkdir -p "$OUT"
cargo build -q --release
cargo build -q --release --example ocr_eval

# 1. The regression: every corpus file processed, compared with the baseline.
if [[ -n ${REUSE:-} ]]; then
  cp "${REGRESS_LOG:?REUSE needs REGRESS_LOG, the log of that run}" "$OUT/regress.log"
else
  scripts/regress.sh > "$OUT/regress.log" 2>&1
fi
python3 -I scripts/release_stats.py tests/derived/regress/current "$OUT/regress.log" > "$OUT/stats.md"
echo "stats: $OUT/stats.md"
# The corpus in figures (docs/TESTING.md), from both suites' last accepted outputs.
python3 -I scripts/corpus_stats.py > "$OUT/corpus.md"
echo "corpus: $OUT/corpus.md"

# 2. Showcase: the pages SHOWCASE.md shows, as okra reads them now.
mkdir -p "$OUT/showcase"
for f in tests/corpus/us/US5913228.pdf tests/corpus/us/US8867847.pdf tests/corpus/us/US_20100282467_A1.pdf; do
  [[ -f $f ]] || { echo "showcase: $f missing"; continue; }
  n=$(basename "$f" .pdf)
  target/release/okra process "$f" --text txt,md --mermaid -o "$OUT/showcase/$n.pdf" </dev/null >/dev/null 2>"$OUT/showcase/$n.err"
done
# Old and damaged scans (SHOWCASE.md), in both presets; the EPO's XML gives EP 0 014 057 B1's
# and EP 0 000 655 B1's agreement.
for f in de/DE_1952862_A1.pdf espacenet/EP80300119NWB1/EP80300119NWB1.pdf espacenet/EP78300185NWB1/EP78300185NWB1.pdf extended/EP/EP_0112169_A2.pdf extended/EP/EP_0000017_A1.pdf extended/EP/EP_0197157_B1.pdf fr/FR_2276260_A2.pdf fr/FR_2418222_A2.pdf; do
  [[ -f tests/corpus/$f ]] || { echo "showcase: $f missing"; continue; }
  n=$(basename "$f" .pdf)
  for p in fast accurate; do
    mkdir -p "$OUT/showcase/$p"
    target/release/okra process "tests/corpus/$f" --preset $p --text txt,md -o "$OUT/showcase/$p/$n.pdf" </dev/null >/dev/null 2>"$OUT/showcase/$p/$n.err"
  done
done
for n in EP80300119NWB1 EP78300185NWB1; do
  for p in fast accurate; do
    echo "$n $p: $(target/release/okra compare "$OUT/showcase/$p/$n.txt" "tests/corpus/espacenet/$n/$n.xml" --summary | grep -m1 'of words agree')"
  done
done > "$OUT/showcase/agreement.txt"
echo "showcase: $OUT/showcase/"
[[ -n ${QUICK:-} ]] && exit 0

# 3. Accuracy on scans of known text: whole born-digital publications, OCR'd from image-only
# copies (scripts/degrade.sh's clean variant), against their own text.
ACCURACY="
deu/DE102023107060A1 tests/corpus/de/DE102023107060A1.pdf:1-ALL
deu/DE102023124586A1 tests/corpus/de/DE102023124586A1.pdf:1-ALL
eng/EP1058924B1 tests/corpus/ep/EP1058924B1.pdf:1-ALL
eng/EP1725046B1 tests/corpus/ep/EP1725046B1.pdf:1-ALL
deu/EP4290319B1 tests/corpus/ep/EP4290319B1.pdf:1-ALL
chi_sim/HK40068085A tests/corpus/hk/HK40068085A.pdf:1-ALL
chi_sim/HK40075306B tests/corpus/hk/HK40075306B.pdf:1-ALL
jpn/JP2025502847A tests/corpus/jp/JP2025502847A.pdf:1-ALL
jpn/JP7605548B1 tests/corpus/jp/JP7605548B1.pdf:1-ALL
jpn/JP7698797B2 tests/corpus/jp/JP7698797B2.pdf:1-ALL
kor/KR20240162524A tests/corpus/kr/KR20240162524A.pdf:1-ALL
kor/KR20250043401A tests/corpus/kr/KR20250043401A.pdf:1-ALL
kor/KR20250078468A tests/corpus/kr/KR20250078468A.pdf:1-ALL
"
# `1-ALL`: every page (the page count from pdfinfo).
samples=$(echo "$ACCURACY" | while read -r tag spec; do
  [[ -z $tag ]] && continue
  pdf=${spec%:*}
  n=$(pdfinfo "$pdf" | awk '/^Pages/{print $2}')
  echo "$tag ${spec/ALL/$n}"
done)
SAMPLES=$samples ARTEFACT=clean scripts/degrade.sh | tee "$OUT/accuracy.log"
cp "$(ls -d tests/derived/degrade/2*/ | tail -1)scores.tsv" "$OUT/accuracy.tsv"

# 3b. Real Taiwanese scans against TIPO's XML of the same publications (PLAN 36).
scripts/tw_accuracy.sh | tee "$OUT/tw_accuracy.log"
cp "$(ls -d tests/derived/tw/2*/ | tail -1)scores.tsv" "$OUT/tw_accuracy.tsv"

# 3c. Whole French publications against the EPO's XML of the same publications (PLAN 36).
scripts/fr_accuracy.sh | tee "$OUT/fr_accuracy.log"
cp "$(ls -d tests/derived/fr/2*/ | tail -1)scores.tsv" "$OUT/fr_accuracy.tsv"

# 4. The artefact series, fast and accurate (the samples of scripts/degrade.sh).
scripts/degrade.sh | tee "$OUT/degrade.log"
cp -R "$(ls -d tests/derived/degrade/2*/ | tail -1)" "$OUT/degrade"
PRESET=accurate scripts/degrade.sh | tee "$OUT/accurate.log"
cp -R "$(ls -d tests/derived/degrade/2*/ | tail -1)" "$OUT/accurate"
echo "charts: python3 -I scripts/performance_charts.py $OUT/degrade/scores.tsv"
echo "        python3 -I scripts/performance_charts.py --accurate $OUT/degrade/scores.tsv $OUT/accurate/scores.tsv"
echo "done: $OUT"
