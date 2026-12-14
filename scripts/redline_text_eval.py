#!/usr/bin/env python3
"""Struck and inserted text in marked-up documents (PLAN phase 16) against their clean copies:
an annotated claim set or description with its deletions (`~~…~~`) removed and its insertions
(`<ins>…</ins>`) kept should read as the clean copy filed the same day. For each pair, the
share of the clean copy's words matched (difflib over word sequences, okra's markers left out),
reading the annotated text as is, as the new text (struck words removed) and as the old one
(inserted words removed): a same-day clean copy is the amended text or, in a Euro-PCT case's
`CLMS`, the claims before the amendment.

Usage: scripts/redline_text_eval.py RUN_DIR   (okra's .md outputs named as by scripts/regress.sh;
       the clean copies' outputs from the same directory)
"""
import difflib, os, re, sys
run = sys.argv[1]
pairs = []
for root, _, files in os.walk('tests/corpus'):
    if '/extended' in root:
        continue
    for f in files:
        if 'HWA' not in f or not f.endswith('.pdf'):
            continue
        date, typ = f[9:19], f.split('-')[4]
        cands = sorted(g for g in files if f'-{date}-' in g and 'HWA' not in g
                       and (g.split('-')[4] in (typ + 'ABEX', typ)))
        if cands:
            pairs.append((os.path.join(root, f), os.path.join(root, cands[0])))
def key(p):
    rel = os.path.relpath(p, 'tests/corpus')
    return os.path.join(run, re.sub(r'[/ ]', '_', rel)[:-4] + '.md')
def words(t):
    t = re.sub(r'```mermaid.*?```', ' ', t, flags=re.S)
    t = re.sub(r'`\[\[[^\]]*\]\]`|\[\[[^\]]*\]\]', ' ', t)
    t = t.replace('<ins>', ' ').replace('</ins>', ' ').replace('\\', '')
    return re.findall(r'\w+', t.lower())
tot_a = tot_b = tot_n = 0
for hwa, clean in sorted(pairs):
    try:
        a = open(key(hwa)).read().split('\n', 1)[1]
        c = open(key(clean)).read().split('\n', 1)[1]
    except (FileNotFoundError, IndexError):
        continue
    cw = words(c)
    def share(t):
        sm = difflib.SequenceMatcher(None, words(t), cw, autojunk=False)
        return sum(b.size for b in sm.get_matching_blocks()), len(words(t))
    readings = {
        'as is': a.replace('~~', ' '),
        'new': re.sub(r'~~.*?~~', ' ', a, flags=re.S),
        'old': re.sub(r'<ins>.*?</ins>', ' ', a.replace('~~', ' '), flags=re.S),
    }
    res = {k: share(t) for k, t in readings.items()}
    # The clean copy is the amended text or the one before it: the better of the two.
    best = max(('new', 'old'), key=lambda k: res[k][0] - (res[k][1] - res[k][0]))
    struck = len(re.findall(r'~~.*?~~', a, flags=re.S))
    ins = a.count('<ins>')
    line = '; '.join(f"{k} {m}/{n}" for k, (m, n) in res.items())
    print(f"{os.path.basename(hwa)[:28]}: clean {len(cw)}; {line} (matched/words); clean = {best} "
          f"({struck} struck runs, {ins} inserted)")
    m0, n0 = res['as is']; m1, n1 = res[best]
    tot_a += n0 - m0; tot_b += n1 - m1; tot_n += m1 - m0
print(f"words not in the clean copy: as is {tot_a}, the better reading {tot_b}; matched words gained {tot_n}")
