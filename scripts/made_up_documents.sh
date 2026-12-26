#!/usr/bin/env bash
# The made-up documents of the public test (PLAN 56): tests/public/made-up/*.typ typeset and
# turned into scans, tests/public/<name>.pdf: 300 dpi, black and white, a little skewed, no
# text layer. For languages of which no publication could be cleared, and for an
# office communication, whose real pages name people. Run it after a change to a source, then
# OKRA_BLESS=1 cargo test --release --test public.
# Needs macOS (its Japanese and Chinese fonts), Typst, poppler and ImageMagick.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
skew=(0.3 -0.2 0.15 -0.35)
for typ in tests/public/made-up/*.typ; do
  name=$(basename "$typ" .typ)
  typst compile "$typ" "$work/$name.pdf"
  pdftoppm -r 300 -gray "$work/$name.pdf" "$work/$name"
  pages=()
  i=0
  for pgm in "$work/$name"-*.pgm; do
    magick "$pgm" -virtual-pixel white -distort SRT "${skew[i % 4]}" -blur 0x0.7 \
      -threshold 58% -type bilevel -density 300 -units PixelsPerInch -compress Group4 "$pgm.tif"
    pages+=("$pgm.tif")
    i=$((i + 1))
  done
  magick "${pages[@]}" -compress Group4 "tests/public/$name.pdf"
  echo "tests/public/$name.pdf: $i pages"
done
