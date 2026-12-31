#!/usr/bin/env bash
# Unpacks the pinned pdfium build (bblanchon/pdfium-binaries) for this platform into a folder,
# checked against its SHA-256: the library, its licenses and headers.
# The same build for development, CI and releases: with "latest", a release shipped a pdfium no
# regression had run on. To move on: change the number and the sums (the release page lists
# them), run scripts/fetch-runtime.sh, then scripts/regress.sh and the public test.
# Usage: scripts/fetch-pdfium.sh DIR   prints the library's path
set -euo pipefail
build=8230   # 2026-12-23
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) p=mac-arm64 lib=lib/libpdfium.dylib sum=ff40366e606f1e8fc60a1bc263794f386ec6ce0c891f714d87f2e7c38e324110 ;;
  Darwin-x86_64) p=mac-x64 lib=lib/libpdfium.dylib sum=2904d29403216a75542c0aa4e3a93854962f46d1ec5cbbc1dac4dd5a4c817a0d ;;
  Linux-x86_64) p=linux-x64 lib=lib/libpdfium.so sum=c6574db9540041abed514ec5ab51a764a281b9c36bee764b81397ac39ead63a8 ;;
  Linux-aarch64) p=linux-arm64 lib=lib/libpdfium.so sum=2aa7b6864f8640a3d529ccbb9658c57c43a95eb311e0e6eafcf663dd44ae5842 ;;
  MINGW*|MSYS*) p=win-x64 lib=bin/pdfium.dll sum=87e9e231c61305fb571cd18e2fa19f9d95a2f3604bd2214a82153da9bfaebdfa ;;
  *) echo "unsupported platform: $(uname -s)-$(uname -m)" >&2; exit 1 ;;
esac
dir=$1/pdfium-$build
if [[ ! -f $dir/$lib ]]; then
  mkdir -p "$dir"
  curl -sSfL --retry 3 --retry-all-errors -o "$dir/pdfium.tgz" \
    "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F$build/pdfium-$p.tgz"
  got=$( (shasum -a 256 "$dir/pdfium.tgz" 2>/dev/null || sha256sum "$dir/pdfium.tgz") | cut -d' ' -f1)
  [[ $got == "$sum" ]] || { echo "checksum mismatch: pdfium-$p.tgz of build $build" >&2; exit 1; }
  tar xzf "$dir/pdfium.tgz" -C "$dir"
fi
echo "$dir/$lib"
