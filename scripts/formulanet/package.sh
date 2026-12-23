#!/usr/bin/env bash
# Builds the formula model add-on for `--latex` (PLAN 41, ADR-0203):
# dist/okra-formula-models-<N>.zip, holding formulanet/ (PaddleOCR's PP-FormulaNet+ L as
# ONNX, its tokenizer, VERSION), PaddleOCR's license and a README. Users unzip it into
# okra's models/ folder. N is the add-on's own number (`VERSION` in
# src/pipeline/content/latex.rs), raised only when the model changes. Publish it once, on a
# release of its own that is not marked latest (okra's update check reads the latest
# release):
#   gh release create formula-models-N dist/okra-formula-models-N.zip --latest=false \
#     --title "okra formula models N" --notes-file NOTES
# The model and tokenizer come from the ONNX exports oar-ocr publishes (as scripts/bundle.sh
# fetches PaddleOCR's text models); a folder holding them already can be given instead.
# Usage: scripts/formulanet/package.sh [DIR]
set -euo pipefail
cd "$(dirname "$0")/../.."
n=$(awk '/^pub const VERSION: u32 = /{gsub(";", "", $NF); print $NF; exit}' src/pipeline/content/latex.rs)
[[ $n =~ ^[0-9]+$ ]] || { echo "no add-on number in latex.rs" >&2; exit 1; }
src=${1:-third-party-models/formulanet}
ms="https://www.modelscope.cn/api/v1/models/greatv/oar-ocr/repo?Revision=master&FilePath="
mkdir -p "$src"
[[ -s $src/pp-formulanet_plus-l.onnx ]] || curl -fL -o "$src/pp-formulanet_plus-l.onnx" "${ms}pp-formulanet_plus-l.onnx"
[[ -s $src/pp-formulanet-tokenizer.json ]] || curl -fL -o "$src/pp-formulanet-tokenizer.json" "${ms}pp-formulanet-tokenizer.json"
out=dist/okra-formula-models-$n.zip
work=$(mktemp -d)
mkdir -p "$work/formulanet" dist
cp "$src/pp-formulanet_plus-l.onnx" "$work/formulanet/"
cp "$src/pp-formulanet-tokenizer.json" "$work/formulanet/tokenizer.json"
cp packaging/licenses/paddleocr-LICENSE.txt "$work/formulanet/LICENSE-PaddleOCR.txt"
echo "$n" > "$work/formulanet/VERSION"
cat > "$work/formulanet/README.txt" <<TXT
okra formula model add-on $n (--latex)

PP-FormulaNet+ L of PaddleOCR (PaddlePaddle authors, Apache License 2.0:
LICENSE-PaddleOCR.txt), as ONNX. With it, okra writes a display formula set apart on a
scanned page as LaTeX after its marker, in place of its OCR'd lines, when the model reads
it the same twice:
  [[formula (3)]] E(n)=X(2n)

Install: unzip this archive into the models folder next to okra (models/formulanet/),
then turn it on with --latex or latex = true in the settings file. The add-on has a
number of its own (VERSION); okra says which number it needs if another one is installed.
TXT
if [[ -e $out ]]; then mv "$out" "$out.$(date +%Y%m%d-%H%M%S).TO_BE_DELETED"; fi
(cd "$work" && zip -qr - formulanet) > "$out"
ls -l "$out"
