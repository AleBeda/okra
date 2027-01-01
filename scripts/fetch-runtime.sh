#!/usr/bin/env bash
# Puts the runtime files next to the dev binaries (target/debug, target/release), the same
# layout as the portable bundle (ADR-0023): the pdfium library, tessdata/ and, if the Paddle
# models are in tests/models (all of them, ~170 MB), a models/ link to them.
# Usage: scripts/fetch-runtime.sh   (re-run after `cargo clean`)
set -euo pipefail
cd "$(dirname "$0")/.."
cache=target/runtime; mkdir -p "$cache/tessdata"
pdfium=$(scripts/fetch-pdfium.sh "$cache")
# eng: standard model; deu/fra: best models (ADR-0004)
fetch() { [[ -f $cache/tessdata/$1.traineddata ]] || curl -sSfL --retry 3 --retry-all-errors -o "$cache/tessdata/$1.traineddata" "https://github.com/tesseract-ocr/$2/raw/main/$1.traineddata"; }
fetch eng tessdata; fetch deu tessdata_best; fetch fra tessdata_best
# osd: script detection for the language decision (ADR-0021)
fetch osd tessdata
# Without tests/models (CI): the PaddleOCR models the public test needs (186 MB): the Latin line
# model, for the non-prose spots (ADR-0105) every Latin document passes through, and those for
# Japanese, Chinese and Korean (PLAN 56; the medium one for Korean figure labels, ADR-0222);
# checked against packaging/runtime.sha256.
models=tests/models
if [[ ! -d $models ]]; then
  models=$cache/models; mkdir -p "$models"
  ms="https://www.modelscope.cn/api/v1/models/greatv/oar-ocr/repo?Revision=master&FilePath="
  for f in latin_pp-ocrv5_mobile_rec.onnx ppocrv5_latin_dict.txt \
    pp-ocrv6_medium_det.onnx pp-ocrv6_medium_rec.onnx pp-ocrv6_small_rec.onnx \
    ppocrv6_dict.txt \
    pp-ocrv6_tiny_rec.onnx ppocrv6_tiny_dict.txt \
    korean_pp-ocrv5_mobile_rec.onnx ppocrv5_korean_dict.txt; do
    [[ -f $models/$f ]] || curl -sSfL --retry 3 --retry-all-errors -o "$models/$f" "$ms$f"
    want=$(tr -d '\r' < packaging/runtime.sha256 | awk -v f="models/$f" '$2 == f {print $1}')
    got=$( (shasum -a 256 "$models/$f" 2>/dev/null || sha256sum "$models/$f") | cut -d' ' -f1)
    [[ $got == "$want" ]] || { echo "checksum mismatch: $f" >&2; mv "$models/$f" "$models/$f.TO_BE_DELETED"; exit 1; }
  done
fi
rm -rf target/debug/tessdata target/release/tessdata
for d in target/debug target/release; do
  mkdir -p "$d"; cp -R "$cache/tessdata" "$d/"
  # Moved into place, not copied over the old one: macOS kills a program that loads a library
  # overwritten in place (it remembers the old signature), and running okras use the old one.
  lib=$d/$(basename "$pdfium"); cp "$pdfium" "$lib.new"; mv -f "$lib.new" "$lib"
  # Windows' Git Bash copies instead of linking; a copy brought back by CI's cache is a real
  # folder, which ln cannot replace: refresh it instead.
  if [[ -d $d/models && ! -L $d/models ]]; then cp -R "$models/." "$d/models/"; else ln -sfn "$PWD/$models" "$d/models"; fi
done
echo "runtime files installed in target/debug and target/release"
