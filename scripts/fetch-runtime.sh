#!/usr/bin/env bash
# Puts the runtime files next to the dev binaries (target/debug, target/release), the same
# layout as the portable bundle (ADR-0023): the pdfium library and tessdata/.
# Usage: scripts/fetch-runtime.sh   (re-run after `cargo clean`)
set -euo pipefail
cd "$(dirname "$0")/.."
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) pkg=pdfium-mac-arm64.tgz lib=lib/libpdfium.dylib ;;
  Darwin-x86_64) pkg=pdfium-mac-x64.tgz lib=lib/libpdfium.dylib ;;
  Linux-x86_64) pkg=pdfium-linux-x64.tgz lib=lib/libpdfium.so ;;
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
for d in target/debug target/release; do
  mkdir -p "$d"; cp "$cache/$(basename $lib)" "$d/"; rm -rf "$d/tessdata"; cp -R "$cache/tessdata" "$d/"
done
echo "runtime files installed in target/debug and target/release"
