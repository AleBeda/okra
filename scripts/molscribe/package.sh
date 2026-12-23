#!/usr/bin/env bash
# Builds the chemistry model add-on for `--smiles` (PLAN 12, ADR-0170):
# dist/okra-chem-models-<N>.zip, holding molscribe/ (MolScribe's 8-bit encoder, the
# decoder's context and step models, the bond predictor for stereo, vocab.json, VERSION),
# MolScribe's license and a README. Users unzip it into okra's models/ folder.
# N is the add-on's own number (`VERSION` in src/pipeline/content/smiles.rs, PLAN 49,
# ADR-0199), raised only when the models change. Publish it once, on a release of its own
# that is not marked latest (okra's update check reads the latest release):
#   gh release create chem-models-N dist/okra-chem-models-N.zip --latest=false \
#     --title "okra chemistry models N" --notes-file NOTES
# Needs the models exported by export.py (default third-party-models/molscribe/onnx).
# Usage: scripts/molscribe/package.sh [ONNX_DIR]
set -euo pipefail
cd "$(dirname "$0")/../.."
n=$(awk '/^pub const VERSION: u32 = /{gsub(";", "", $NF); print $NF; exit}' src/pipeline/content/smiles.rs)
[[ $n =~ ^[0-9]+$ ]] || { echo "no add-on number in smiles.rs" >&2; exit 1; }
src=${1:-third-party-models/molscribe/onnx}
out=dist/okra-chem-models-$n.zip
work=$(mktemp -d)
mkdir -p "$work/molscribe" dist
for f in encoder.int8.onnx context.int8.onnx step.int8.onnx edges.onnx vocab.json; do
  cp "$src/$f" "$work/molscribe/"
done
cp packaging/licenses/molscribe-LICENSE.txt "$work/molscribe/LICENSE-MolScribe.txt"
echo "$n" > "$work/molscribe/VERSION"
cat > "$work/molscribe/README.txt" <<TXT
okra chemistry model add-on $n (--smiles)

MolScribe (Yujie Qian et al., MIT license: LICENSE-MolScribe.txt), exported to ONNX with
8-bit matrix products. With it, okra writes after each chemical structure it marks on a
scanned patent page the structure as SMILES:
  [[chemical structure (I)]] CC(=O)Oc1ccccc1C(=O)O

Install: unzip this archive into the models folder next to okra (models/molscribe/), then
turn it on with --smiles or smiles = true in the settings file. The add-on has a number
of its own (VERSION); okra says which number it needs if another one is installed.
TXT
if [[ -e $out ]]; then mv "$out" "$out.$(date +%Y%m%d-%H%M%S).TO_BE_DELETED"; fi
(cd "$work" && zip -qr - molscribe) > "$out"
ls -l "$out"
