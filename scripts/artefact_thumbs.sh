#!/usr/bin/env bash
# Thumbnails of the degradation series' artefacts for docs/PERFORMANCE.md (owner,
# 2026-12-06): the same 30 × 17 mm of one sample page (four lines), clean and with each artefact at each
# level, made exactly as scripts/degrade.sh makes them (its VARIANTS list is read from
# there). Shown at the scale of 300 dpi: lower resolutions are enlarged without smoothing,
# so their pixels show. Writes docs/perf/artefacts/<artefact>-<level>.png. Deletes nothing.
#
# Usage: scripts/artefact_thumbs.sh
set -euo pipefail
cd "$(dirname "$0")/.."
PDF=tests/corpus/ep/EP1058924B1.pdf
PAGE=4                       # one of the English sample's pages (degrade.sh: 3-12)
X=25 Y=86.7 W=30 H=16.7      # the crop, in mm from the top left: four whole lines
OUT=docs/perf/artefacts
TMP=$(mktemp -d "${TMPDIR:-/tmp}/okra-thumbs.XXXXXX")
mkdir -p "$OUT"

px() { python3 -c "print(round($1 * $2 / 25.4))"; }   # mm at dpi → pixels

VARIANTS=$(sed -n '/^VARIANTS="/,/^"/p' scripts/degrade.sh | sed '1d;$d')
echo "$VARIANTS" | while IFS='|' read -r art level dpi ops; do
  [[ -z $art ]] && continue
  img="$TMP/p.png"
  pdftoppm -f "$PAGE" -l "$PAGE" -r "$dpi" -gray -png -singlefile "$PDF" "${img%.png}"
  ext=png; [[ $art == jpeg ]] && ext=jpg
  v="$TMP/v.$ext"
  read -r w h < <(magick identify -format "%w %h\n" "$img")
  if [[ $ops == DIRT* ]]; then
    python3 -I scripts/dirt.py "$w" "$h" "$dpi" "${ops#DIRT }" "$PAGE" "$TMP/d.mvg"
    magick "$img" -draw "@$TMP/d.mvg" "$v"
  elif [[ $ops == PEPPER* ]]; then
    python3 -I scripts/pepper.py "$w" "$h" "${ops#PEPPER }" "$TMP/m.pbm"
    magick "$img" "$TMP/m.pbm" -compose Multiply -composite "$v"
  else
    fit=""
    if [[ $ops == *FIT ]]; then ops=${ops% FIT}; fit="-resize ${w}x${h}"; fi
    # shellcheck disable=SC2086
    magick "$img" $ops +repage $fit +repage -gravity center -background white -extent "${w}x${h}" +repage "$v"
  fi
  cw=$(px "$W" "$dpi") ch=$(px "$H" "$dpi") cx=$(px "$X" "$dpi") cy=$(px "$Y" "$dpi")
  magick "$v" -crop "${cw}x${ch}+${cx}+${cy}" +repage -filter point \
    -resize "$(px "$W" 300)x$(px "$H" 300)!" -strip "$OUT/$art-$level.png"
  echo "$OUT/$art-$level.png"
done
echo "(temporary files in $TMP)"
