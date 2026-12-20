#!/usr/bin/env bash
# The okra brochure (docs/brochure/okra-brochure.pdf, two A4 pages) from docs/brochure/brochure.typ,
# with the release from Cargo.toml and today's date. Needs Typst (https://typst.app; brew install typst).
# Pictures are the snippets in docs/showcase. Fonts: Avenir Next and Menlo (macOS), else Helvetica Neue
# or DejaVu Sans and DejaVu Sans Mono.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
date=$(date +%Y-%m-%d)
typst compile --root . --input "version=$version" --input "date=$date" \
  docs/brochure/brochure.typ docs/brochure/okra-brochure.pdf
echo "docs/brochure/okra-brochure.pdf (okra $version, $date)"
