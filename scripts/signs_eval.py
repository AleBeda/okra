#!/usr/bin/env python3
"""Share of a description's reference signs that okra lists on the drawing sheets (ADR-0219).

    scripts/signs_eval.py DIR [-v]

DIR holds okra's text outputs (`*.txt`). A reference sign is a number of two to four digits,
perhaps with a letter, that the description puts after a word three times or more (`valve 12`,
`valve (12)`, `バルブ１２`). Documents with fewer than eight of them, or without drawing
sheets, are left out. Not every such number is printed on a sheet (sizes, temperatures), so
100 % is out of reach. `-v` lists the documents, worst first, with the signs missing."""
import collections
import pathlib
import re
import sys
import unicodedata

SIGN = re.compile(
    r"[A-Za-zÀ-ÿ\u3040-\u9fff\uac00-\ud7af]{2,} ?\(?(\d{2,4}[a-zA-Z]?)\)?"
    r"(?=[\s,.;:)、。はがをのにとでへもや의을를이가은는과와에로的和与])"
)
YEAR = re.compile(r"^(19|20)\d\d$")
ON_SHEET = re.compile(r"(?<![0-9A-Za-z.])(\d{1,4}[a-zA-Z]?)(?![0-9A-Za-z])")

rows = []
for path in sorted(pathlib.Path(sys.argv[1]).glob("*.txt")):
    # The first line describes the file.
    text = unicodedata.normalize("NFKC", path.read_text().split("\n", 1)[-1])
    sheets = [line for line in text.split("\n") if "[[drawing sheet" in line]
    body = "\n".join(line for line in text.split("\n") if "[[drawing sheet" not in line)
    if not sheets or len(body) < 8000:
        continue
    counts = collections.Counter(SIGN.findall(body))
    signs = {s for s, n in counts.items() if n >= 3 and not YEAR.match(s)}
    if len(signs) < 8:
        continue
    listed = signs & set(ON_SHEET.findall(" ".join(sheets)))
    rows.append((len(listed), len(signs), len(sheets), path.stem, sorted(signs - listed)))

if not rows:
    sys.exit("no document with drawing sheets and reference signs")
found, named = sum(r[0] for r in rows), sum(r[1] for r in rows)
mean = sum(r[0] / r[1] for r in rows) / len(rows)
print(
    f"{len(rows)} documents, {sum(r[2] for r in rows)} sheets: "
    f"{found} of {named} signs = {found / named:.1%}; mean per document {mean:.1%}"
)
if "-v" in sys.argv:
    for found, named, sheets, name, missing in sorted(rows, key=lambda r: r[0] / r[1]):
        print(f"{found}/{named} on {sheets} sheets  {name}  missing: {' '.join(missing[:14])}")
