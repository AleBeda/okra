#!/usr/bin/env bash
# Assembles the portable bundle (ADR-0023, ADR-0035) from a release build:
#   okra[.exe], the pdfium library, tessdata/ (eng, deu, fra, osd), models/ (PaddleOCR),
#   on Windows the Visual C++ runtime DLLs, samples/ (okra demo, PLAN 48), README.txt,
#   LICENSE, THIRD-PARTY-NOTICES.txt;
# then archives it as dist/okra-<version>-<platform>.zip (Linux: .tar.gz, which keeps the
# executable bit). Downloads are checked against
# packaging/runtime.sha256. Needs: a `cargo build --release` first, curl, cargo-about.
# Usage: scripts/bundle.sh            (the platform is the one it runs on)
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(awk -F'"' '/^version/{print $2; exit}' Cargo.toml)
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) platform=macos-arm64 pkg=pdfium-mac-arm64.tgz lib=lib/libpdfium.dylib exe=okra ;;
  MINGW*|MSYS*) platform=windows-x64 pkg=pdfium-win-x64.tgz lib=bin/pdfium.dll exe=okra.exe ;;
  Linux-x86_64) platform=linux-x64 pkg=pdfium-linux-x64.tgz lib=lib/libpdfium.so exe=okra ;;
  *) echo "unsupported platform: $(uname -s)-$(uname -m)" >&2; exit 1 ;;
esac
name=okra-$version-$platform
dist=dist; b=$dist/$name; work=$dist/work
rm -rf "${b:?}" "${work:?}"; mkdir -p "$b/tessdata" "$b/models" "$work"

cp "target/release/$exe" "$b/"

# pdfium (bblanchon/pdfium-binaries, latest) with its license files.
curl -sSfL "https://github.com/bblanchon/pdfium-binaries/releases/latest/download/$pkg" | tar xz -C "$work"
cp "$work/$lib" "$b/"

# OCR models: eng standard, deu/fra best (ADR-0004), osd (ADR-0021); PaddleOCR (ADR-0028).
fetch() { curl -sSfL --retry 3 -o "$b/$1" "$2"; }
fetch tessdata/eng.traineddata https://github.com/tesseract-ocr/tessdata/raw/main/eng.traineddata
fetch tessdata/osd.traineddata https://github.com/tesseract-ocr/tessdata/raw/main/osd.traineddata
fetch tessdata/deu.traineddata https://github.com/tesseract-ocr/tessdata_best/raw/main/deu.traineddata
fetch tessdata/fra.traineddata https://github.com/tesseract-ocr/tessdata_best/raw/main/fra.traineddata
ms="https://www.modelscope.cn/api/v1/models/greatv/oar-ocr/repo?Revision=master&FilePath="
for f in pp-ocrv6_medium_det.onnx pp-ocrv6_medium_rec.onnx ppocrv6_dict.txt \
         pp-ocrv6_tiny_rec.onnx ppocrv6_tiny_dict.txt pp-ocrv6_small_rec.onnx \
         korean_pp-ocrv5_mobile_rec.onnx ppocrv5_korean_dict.txt \
         latin_pp-ocrv5_mobile_rec.onnx ppocrv5_latin_dict.txt; do
  fetch "models/$f" "$ms$f"
done
# (tr: a Windows checkout may have CRLF line ends.)
sums=$PWD/packaging/runtime.sha256
if [[ $platform == macos-* ]]; then (cd "$b" && tr -d '\r' < "$sums" | shasum -a 256 -c --quiet -)
else (cd "$b" && tr -d '\r' < "$sums" | sha256sum -c --quiet -); fi

# Visual C++ runtime, app-local (ADR-0023).
if [[ $platform == windows-x64 ]]; then
  vs=$("/c/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe" -latest -property installationPath)
  crt=$(find "$vs/VC/Redist/MSVC" -type d -path "*/x64/Microsoft.VC14*.CRT" | sort | tail -1)
  cp "$crt"/vcruntime140*.dll "$crt"/msvcp140*.dll "$b/"
fi

# The chemistry add-on's own number (PLAN 49).
chem=$(awk '/^pub const VERSION: u32 = /{gsub(";", "", $NF); print $NF; exit}' src/pipeline/content/smiles.rs)
formula=$(awk '/^pub const VERSION: u32 = /{gsub(";", "", $NF); print $NF; exit}' src/pipeline/content/latex.rs)
sed -e "s/@VERSION@/$version/" -e "s/@CHEM@/$chem/g" -e "s/@FORMULA@/$formula/g" packaging/README.txt > "$b/README.txt"
cp LICENSE "$b/LICENSE.txt"
# The samples of `okra demo`: two of the author's patents, cleared for publication.
mkdir -p "$b/samples"
cp tests/public/US5937170.pdf tests/public/DE10313645B4.pdf "$b/samples/"

# Third-party notices (ADR-0022): Rust crates via cargo-about, then the native parts.
{
  echo "okra $version — third-party software"
  echo "======================================"
  echo
  echo "okra includes the following software and data, under their own licenses."
  echo
  cargo about generate -c packaging/about.toml packaging/about.hbs 2>/dev/null
  section() { printf '\n%s\n%s\n%s\n\n' "================================================================================" "$1" "================================================================================"; }
  section "Tesseract OCR 5.5.2 (Apache-2.0), linked statically; also the glyphless font embedded in output PDFs"
  cat packaging/licenses/tesseract-LICENSE.txt
  section "Leptonica 1.87 (BSD-2-Clause), linked statically"
  cat packaging/licenses/leptonica-LICENSE.txt
  section "ONNX Runtime (MIT), linked statically"
  cat packaging/licenses/onnxruntime-LICENSE.txt
  section "ONNX Runtime third-party notices"
  cat packaging/licenses/onnxruntime-ThirdPartyNotices.txt
  section "PDFium binaries (bblanchon/pdfium-binaries), $(basename "$lib")"
  cat "$work/LICENSE"
  for f in "$work"/licenses/*; do section "PDFium component: $(basename "$f")"; cat "$f"; done
  section "Tesseract models tessdata (eng, osd) (Apache-2.0)"
  cat packaging/licenses/tessdata-LICENSE.txt
  section "Tesseract models tessdata_best (deu, fra) (Apache-2.0)"
  cat packaging/licenses/tessdata_best-LICENSE.txt
  section "PaddleOCR models PP-OCRv6 medium and tiny, Korean and Latin PP-OCRv5 mobile (Apache-2.0), via oar-ocr"
  cat packaging/licenses/paddleocr-LICENSE.txt
  section "SCOWL / English Speller Database word list (size 60), embedded in the binary"
  cat packaging/licenses/scowl-LICENSE.txt
} > "$b/THIRD-PARTY-NOTICES.txt"

rm -rf "${work:?}"
if [[ $platform == linux-* ]]; then
  archive=$name.tar.gz
  (cd "$dist" && tar czf "$archive" "$name")
else
  archive=$name.zip
  (cd "$dist" && rm -f "$archive" && if [[ $platform == windows-x64 ]]; then 7z a -tzip -bso0 "$archive" "$name"; else ditto -c -k --keepParent "$name" "$archive"; fi)
fi
echo "$dist/$archive ($(du -h "$dist/$archive" | cut -f1))"
