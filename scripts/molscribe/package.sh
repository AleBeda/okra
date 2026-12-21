#!/usr/bin/env bash
# Builds the chemistry model add-on for `--smiles` (PLAN 12, ADR-0170):
# dist/okra-chem-models-<version>.zip, holding molscribe/ (MolScribe's 8-bit encoder, the
# decoder's context and step models, the bond predictor for stereo, vocab.json), MolScribe's license and a README. Users
# unzip it into okra's models/ folder. Attach it to the GitHub release.
# Needs the models exported by export.py (default third-party-models/molscribe/onnx).
# Usage: scripts/molscribe/package.sh [ONNX_DIR]
set -euo pipefail
cd "$(dirname "$0")/../.."
version=$(awk -F'"' '/^version/{print $2; exit}' Cargo.toml)
src=${1:-third-party-models/molscribe/onnx}
out=dist/okra-chem-models-$version.zip
work=$(mktemp -d)
mkdir -p "$work/molscribe" dist
for f in encoder.int8.onnx context.int8.onnx step.int8.onnx edges.onnx vocab.json; do
  cp "$src/$f" "$work/molscribe/"
done
cp packaging/licenses/molscribe-LICENSE.txt "$work/molscribe/LICENSE-MolScribe.txt"
cat > "$work/molscribe/README.txt" <<TXT
okra $version: chemistry model add-on (--smiles)

MolScribe (Yujie Qian et al., MIT license: LICENSE-MolScribe.txt), exported to ONNX with
8-bit matrix products. With it, okra writes after each chemical structure it marks on a
scanned patent page the structure as SMILES:
  [[chemical structure (I)]] CC(=O)Oc1ccccc1C(=O)O

Install: unzip this archive into the models folder next to okra (models/molscribe/), then
turn it on with --smiles or smiles = true in the settings file.
TXT
if [[ -e $out ]]; then mv "$out" "$out.$(date +%Y%m%d-%H%M%S).TO_BE_DELETED"; fi
(cd "$work" && zip -qr - molscribe) > "$out"
ls -l "$out"
