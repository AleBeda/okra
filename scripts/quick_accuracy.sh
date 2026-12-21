#!/usr/bin/env bash
# Quick accuracy check (PLAN 35, owner 2026-12-21): okra's OCR on image-only copies of
# born-digital publications, one per language (the front page and ten description pages; the
# whole Chinese one, whose front-page drawing passed for a structure only in the whole document),
# scored against the PDF's own text, and Korean word spacing against KIPO's text
# (scripts/kr_spacing.py), compared with the last accepted run. The everyday
# regression reads the born-digital originals, so a change to the OCR path showed only in the
# release data (0.18.0: HK 40068085 A's front-page drawing written as a structure). About
# five minutes; run it before pushing a change to the pipeline.
#
# Usage: scripts/quick_accuracy.sh          run, compare with the accepted scores
#        ACCEPT=1 scripts/quick_accuracy.sh  run and accept the scores (after an intended change)
# Writes tests/derived/quick/<date-time>.tsv; the accepted scores are tests/derived/quick/
# accepted.tsv (the first run's, if none). Exit status 1 when a score dropped. Deletes nothing.
set -euo pipefail
cd "$(dirname "$0")/.."
Q=tests/derived/quick
mkdir -p "$Q"
SAMPLES="
eng tests/corpus/ep/EP1058924B1.pdf:1-1+tests/corpus/ep/EP1058924B1.pdf:3-12
deu tests/corpus/de/DE102023124586A1.pdf:1-1+tests/corpus/de/DE102023124586A1.pdf:3-12
fra tests/corpus/fr/EP_4024803_A1.pdf:1-1+tests/corpus/fr/EP_4024803_A1.pdf:6-9+tests/corpus/fr/EP_4024803_A1.pdf:12-12+tests/corpus/fr/EP_4024803_A1.pdf:19-19
chi_sim tests/corpus/hk/HK40068085A.pdf:1-37
jpn tests/corpus/jp/JP7698797B2.pdf:1-1+tests/corpus/jp/JP7698797B2.pdf:3-12
kor tests/corpus/kr/KR20250078468A.pdf:1-1+tests/corpus/kr/KR20250078468A.pdf:6-15
"
SAMPLES=$SAMPLES ARTEFACT=clean scripts/degrade.sh
run=$(ls -d tests/derived/degrade/2*/ | tail -1)
now="$Q/$(date +%Y%m%d-%H%M%S).tsv"
cp "$run/scores.tsv" "$now"
# Korean word spacing (PLAN 37), which the character scores of CJK ignore: the Korean
# sample's spaces between Hangul syllables against KIPO's text (Google Patents' copy, in the
# corpus), as a score (1 − share of wrong ones).
kref=tests/corpus/kr/references/KR20250078468A.kipo.txt
if [[ -f $kref ]]; then
  w=$(python3 -I scripts/kr_spacing.py "$run/kor/clean-0/hyp.txt" "$kref" | sed -nE 's/.*\(([0-9.]+) % wrong\).*/\1/p')
  printf 'kor-spacing\tclean\t0\t0\t-\t-\t-\tF1%.4f\t-\n' "$(echo "1 - $w / 100" | bc -l)" >> "$now"
fi
if [[ ! -f $Q/accepted.tsv || -n ${ACCEPT:-} ]]; then
  cp "$now" "$Q/accepted.tsv"
  echo "accepted: $now"
  exit 0
fi
# Word F1 (column 8, `F1…`) per sample against the accepted run; a drop of 0.001 or more is
# flagged (the scores are deterministic: the same build gives the same text).
python3 -I - "$Q/accepted.tsv" "$now" <<'EOF'
import sys
def load(p):
    d = {}
    for line in open(p):
        f = line.rstrip('\n').split('\t')
        try:
            d[f[0]] = float(f[7].replace('F1', ''))
        except (IndexError, ValueError):
            pass
    return d
old, new = load(sys.argv[1]), load(sys.argv[2])
worse = 0
for k in sorted(set(old) - set(new)):
    print(f"{k:10} {old[k]:.4f} → no score (okra failed?)  ← lower")
    worse += 1
for k in sorted(new):
    a, b = old.get(k), new[k]
    mark = ''
    if a is not None and b <= a - 0.001:
        mark, worse = '  ← lower', worse + 1
    elif a is not None and b >= a + 0.001:
        mark = '  ← higher'
    print(f"{k:10} {'–' if a is None else f'{a:.4f}'} → {b:.4f}{mark}")
print('lower: none' if not worse else f'lower: {worse} (look at the text: tests/derived/degrade/<run>/<lang>/)')
sys.exit(1 if worse else 0)
EOF
