#!/usr/bin/env bash
# Puts the runtime files next to the dev binaries (target/debug, target/release), the same
# layout as the portable bundle (ADR-0023): the pdfium library, tessdata/ and, if the Paddle
# models are in tests/models (not fetched here, ~170 MB), a models/ link to them.
# Usage: scripts/fetch-runtime.sh   (re-run after `cargo clean`)
set -euo pipefail
cd "$(dirname "$0")/.."
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) pkg=pdfium-mac-arm64.tgz lib=lib/libpdfium.dylib ;;
  Darwin-x86_64) pkg=pdfium-mac-x64.tgz lib=lib/libpdfium.dylib ;;
  Linux-x86_64) pkg=pdfium-linux-x64.tgz lib=lib/libpdfium.so ;;
  Linux-aarch64) pkg=pdfium-linux-arm64.tgz lib=lib/libpdfium.so ;;
  MINGW*|MSYS*) pkg=pdfium-win-x64.tgz lib=bin/pdfium.dll ;;
  *) echo "unsupported platform" >&2; exit 1 ;;
esac
cache=target/runtime; mkdir -p "$cache/tessdata"
[[ -f $cache/$(basename $lib) ]] || {
  curl -sSfL "https://github.com/bblanchon/pdfium-binaries/releases/latest/download/$pkg" | tar xz -C "$cache" "$lib"
  mv "$cache/$lib" "$cache/"
}
# eng: standard model; deu/fra: best models (ADR-0004)
fetch() { [[ -f $cache/tessdata/$1.traineddata ]] || curl -sSfL -o "$cache/tessdata/$1.traineddata" "https://github.com/tesseract-ocr/$2/raw/main/$1.traineddata"; }
fetch eng tessdata; fetch deu tessdata_best; fetch fra tessdata_best
# osd: script detection for the language decision (ADR-0021)
fetch osd tessdata
# Without tests/models (CI): PaddleOCR's Latin line model alone (8 MB), for the non-prose spots
# (ADR-0105) every Latin document passes through; checked against packaging/runtime.sha256.
models=tests/models
if [[ ! -d $models ]]; then
  models=$cache/models; mkdir -p "$models"
  ms="https://www.modelscope.cn/api/v1/models/greatv/oar-ocr/repo?Revision=master&FilePath="
  for f in latin_pp-ocrv5_mobile_rec.onnx ppocrv5_latin_dict.txt; do
    [[ -f $models/$f ]] || curl -sSfL --retry 3 -o "$models/$f" "$ms$f"
    want=$(tr -d '\r' < packaging/runtime.sha256 | awk -v f="models/$f" '$2 == f {print $1}')
    got=$( (shasum -a 256 "$models/$f" 2>/dev/null || sha256sum "$models/$f") | cut -d' ' -f1)
    [[ $got == "$want" ]] || { echo "checksum mismatch: $f" >&2; mv "$models/$f" "$models/$f.TO_BE_DELETED"; exit 1; }
  done
fi
for d in target/debug target/release; do
  mkdir -p "$d"; cp "$cache/$(basename $lib)" "$d/"; rm -rf "$d/tessdata"; cp -R "$cache/tessdata" "$d/"
  # Windows' Git Bash copies instead of linking; a copy brought back by CI's cache is a real
  # folder, which ln cannot replace: refresh it instead.
  if [[ -d $d/models && ! -L $d/models ]]; then cp -R "$models/." "$d/models/"; else ln -sfn "$PWD/$models" "$d/models"; fi
done
echo "runtime files installed in target/debug and target/release"
