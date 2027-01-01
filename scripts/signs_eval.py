#!/usr/bin/env python3
"""Share of a description's reference signs that okra lists on the drawing sheets (ADR-0219).

    scripts/signs_eval.py DIR [-v]

DIR holds okra's text outputs (`*.txt`). A reference sign is a number of two to four digits,
perhaps with a letter, that the description puts after a term three times or more (`valve 12`,
`valve (12)`, `バルブ１２`): after the same word a third of the time, and mostly not after a word
that other numbers follow (`claim 12`, `about 50`, `SEQ ID NO 12`, `Example 14`; ADR-0222: until
0.20.8 those counted as signs too). Documents with fewer than six of them, or without drawing
sheets, are left out. Not every sign is printed on a sheet the document has, so 100 % is out of
reach. `-v` lists the documents, worst first, with the signs missing."""
import collections
import pathlib
import re
import sys
import unicodedata

SIGN = re.compile(
    r"([A-Za-zÀ-ÿ\u3040-\u9fff\uac00-\ud7af]{2,}) ?\(?(\d{2,4}[a-zA-Z]?)\)?"
    r"(?=[\s,.;:)、。はがをのにとでへもや의을를이가은는과와에로的和与])"
)
YEAR = re.compile(r"^(19|20)\d\d$")
ON_SHEET = re.compile(r"(?<![0-9A-Za-z.])(\d{1,4}[a-zA-Z]?)(?![0-9A-Za-z])")
# Words that numbers other than reference signs follow.
NO_TERM = set(
    """a about ab abb absatz abbildung age all also and ansprüche ansprüchen anspruch approximately
    approx are art article as at aus beispiel between bild bis by ca cas cd claim claims cm das day
    days de dem den der des die du each eine environ equals et etwa example examples exceeds
    exemple fig figs figur figure figures for formula formulas from germany has have having id in
    is item items japan japanese la le least les less line lines lu ma max maximum mean means mg
    min mindestens minimum ml mm month more most nach nature nm no nos number numbers of on option
    or ou over page pages par paragraph paragraphs patent pct per phase pour publication ref
    revendication revendications row rows rule sb science section seite selon seq serial since so
    table tableau tables tabelle than that the to und under unter until up us van version vol von
    was were when where which wo year years zeile zu zwischen
    請求項 乃至 または 及び 実施例 実施形態 表 图 図 圖 号 第 约 約 权利要求 實施例
    청구항 조항 항 도 또는 내지 약 제 표 실시예""".split()
)

rows = []
for path in sorted(pathlib.Path(sys.argv[1]).glob("*.txt")):
    # The first line describes the file.
    text = unicodedata.normalize("NFKC", path.read_text().split("\n", 1)[-1])
    sheets = [line for line in text.split("\n") if "[[drawing sheet" in line]
    body = "\n".join(line for line in text.split("\n") if "[[drawing sheet" not in line)
    if not sheets or len(body) < 8000:
        continue
    after = collections.defaultdict(collections.Counter)
    for word, sign in SIGN.findall(body):
        after[sign][word.lower()] += 1
    signs = set()
    for sign, words in after.items():
        terms = {w: n for w, n in words.items() if w not in NO_TERM}
        named = sum(terms.values())
        if named >= 3 and not YEAR.match(sign) and 3 * max(terms.values()) >= named:
            if 10 * named >= 6 * sum(words.values()):
                signs.add(sign)
    if len(signs) < 6:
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
