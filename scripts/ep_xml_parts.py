"""An EPO publication's XML as plain-text parts, references for scripts/ep_causes.py (PLAN 55):
the description, the English claims (`1. …`) and the abstract, one paragraph or claim a line,
without the spaces the XML's tags leave before punctuation. No paragraph numbers: the
publication's are not the filed document's.

Usage: python3 -I scripts/ep_xml_parts.py FILE.xml …
Writes parts/<name>.description.txt, .claims.txt and .abstract.txt beside each file."""
import re, sys, html, pathlib


def text(x):
    x = re.sub(r'<!--.*?-->', '', x, flags=re.S)
    x = re.sub(r'</?(sub|sup|b|i|u|o)\b[^>]*>', '', x)
    # Mathematics is a tree of single symbols: no text to compare with.
    x = re.sub(r'<maths.*?</maths>', ' ', x, flags=re.S)
    x = re.sub(r'<[^>]+>', ' ', x)
    x = re.sub(r'\s+', ' ', html.unescape(x)).strip()
    return re.sub(r'(?<=\S) (?=[,.;:)\]](\s|$|[)\];,.]))', '', re.sub(r'([(\[]) (?=\S)', r'\1', x))


for f in sys.argv[1:]:
    s, stem = open(f, encoding='utf-8').read(), pathlib.Path(f).stem
    out = pathlib.Path(f).parent / 'parts'
    out.mkdir(exist_ok=True)
    d = re.search(r'<description[^>]*>(.*?)</description>', s, re.S)
    if d:
        lines = [text(body) for _, body in re.findall(r'<(heading|p)\b[^>]*>(.*?)</\1>', d[1], re.S)]
        (out / f'{stem}.description.txt').write_text('\n'.join(lines) + '\n')
    for c in re.findall(r'<claims[^>]*lang="en"[^>]*>(.*?)</claims>', s, re.S)[:1]:
        claims = re.findall(r'<claim [^>]*num="(\d+)"[^>]*>(.*?)</claim>', c, re.S)
        (out / f'{stem}.claims.txt').write_text(''.join(f'{int(n)}. {text(b)}\n' for n, b in claims))
    a = re.search(r'<abstract[^>]*>(.*?)</abstract>', s, re.S)
    if a: (out / f'{stem}.abstract.txt').write_text(text(a[1]) + '\n')
