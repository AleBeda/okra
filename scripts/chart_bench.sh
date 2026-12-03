#!/usr/bin/env bash
# The chart stage alone on the captured sheets (ADR-0087), then the scores: the reference
# charts (per chart, per element, the failure table), chart detection on the owner's chart set,
# and the outgoing-arrow rule on every flowchart (scripts/chart_rules.py). Minutes, not
# the 36 of scripts/regress.sh, which stays the check before a commit.
#
# Capture once (and again after changes before the chart stage: OCR, layout, the page turn):
#   OKRA_OCR_CACHE=$PWD/tests/derived/chartbench/ocr OKRA_CHART_CACHE=$PWD/tests/derived/chartbench/charts \
#     scripts/regress.sh; (same variables) scripts/charts.sh
# Usage: scripts/chart_bench.sh [FILTER]     (FILTER: documents whose folder name contains it)
# Output: tests/derived/chartbench/out/ (the previous one renamed *.TO_BE_DELETED).
set -euo pipefail
cd "$(dirname "$0")/.."
B=tests/derived/chartbench
cargo build -q --release --example chart_bench
EX=target/release/examples
for d in tessdata models; do [[ -e $EX/$d ]] || ln -s ../$d "$EX/$d"; done
[[ -e $EX/libpdfium.dylib || ! -e target/release/libpdfium.dylib ]] || ln -s ../libpdfium.dylib "$EX/libpdfium.dylib"
if [[ -d $B/out ]]; then mv "$B/out" "$B/out-$(date +%Y%m%d-%H%M%S).TO_BE_DELETED"; fi
OKRA_OCR_CACHE=$PWD/$B/ocr "$EX/chart_bench" "$B/charts" "$B/out" "${1:-}"
python3 scripts/flowchart_score.py "$B/out" --causes
python3 scripts/charts_score.py "$B/out"
python3 scripts/chart_rules.py "$B/out"
