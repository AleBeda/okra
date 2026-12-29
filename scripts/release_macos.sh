#!/usr/bin/env bash
# The macOS part of a release, on the Mac (ADR-0216): builds the tagged commit, assembles the
# bundle, checks that the executable needs only libraries macOS has, runs release.yml's smoke
# test from the unpacked zip, and adds the zip to the draft release that release.yml made.
# Usage: scripts/release_macos.sh vX.Y.Z   (the tag checked out, no changes)
set -euo pipefail
cd "$(dirname "$0")/.."
tag=$1
[[ $(git rev-parse HEAD) == "$(git rev-parse "$tag^{commit}")" && -z $(git status --porcelain) ]] ||
  { echo "check out $tag first, without changes" >&2; exit 1; }
cargo build --release
scripts/bundle.sh
bundle=okra-${tag#v}-macos-arm64
if otool -L "dist/$bundle/okra" | tail -n +2 | grep -vE '^[[:space:]]+(/usr/lib/|/System/)'; then
  echo "the executable needs the libraries above, which macOS doesn't have" >&2; exit 1
fi

rm -rf dist/smoke; mkdir -p dist/smoke
ditto -x -k "dist/$bundle.zip" dist/smoke
cp tests/data/sample.pdf dist/smoke/
(
  set -x
  cd dist/smoke
  unset TESSDATA_PREFIX OKRA_MODELS
  "$bundle/okra" --version | grep -F "okra ${tag#v} "
  "$bundle/okra" process sample.pdf -o eng.pdf
  grep -q "sensing unit detects a sequence of taps" eng.txt
  "$bundle/okra" process sample.pdf -l kor -o kor.pdf
  test -s kor.pdf
)
rm -rf dist/smoke

gh release upload "$tag" "dist/$bundle.zip"
