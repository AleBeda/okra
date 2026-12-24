"""What okra gets wrong in the documents of EP file wrappers, and why (PLAN 55): okra's text
against reference texts, each difference sorted into a cause, the causes ranked two ways: by
occurrences over all documents, and by document (a cause's share of a document's errors,
averaged over the documents, so one bad document doesn't decide).

Usage: python3 -I scripts/ep_causes.py pages REFS HYPS [tune|held]
           REFS: the folder of the pages typed by hand (tests/corpus/ep-refs/pages: pages.tsv
           and NN.txt, see its README.txt); HYPS: okra's text of each page's whole document,
           NN.txt
       python3 -I scripts/ep_causes.py pairs PAIRS.TSV
           a line a document: okra's text <TAB> reference text (scripts/ep_xml_parts.py)
       -v before the mode lists every error (cause, reference, okra's text)

An error is a run of words that differ, whatever its length; a wrong paragraph break and a run
of words with the wrong amendment mark (~~…~~, <ins>…</ins>) are one error each. The causes
overlap at the edges (a dropped quote mark is punctuation, not text dropped): check them by eye
with -v before trusting a ranking."""
import re, sys, collections, difflib, pathlib

VERBOSE = '-v' in sys.argv
ARGS = [a for a in sys.argv[1:] if a != '-v']
QUOTES = str.maketrans({c: '"' for c in "“”„‟″'‘’‚`´"})
DASHES = str.maketrans({c: '-' for c in '‐‑‒–—−'})
GLYPHS = str.maketrans({'1': 'l', 'I': 'l', 'i': 'l', '|': 'l', '!': 'l', ']': 'l', '[': 'l', 'í': 'l',
                        '0': 'o', 'O': 'o', '5': 's', 'S': 's', '§': 's', '$': 's', '8': 'b', 'B': 'b'})


class Word:
    """A word, its amendment mark (None, 'ins', 'del') and whether a paragraph starts at it."""
    def __init__(self, text, mark, start):
        self.text, self.mark, self.start = text, mark, start
        self.key = text.translate(QUOTES).translate(DASHES)


def words(text):
    out, mark, line_start = [], None, True
    for line in text.split('\n'):
        line_start = True
        for piece in re.split(r'(<ins>|</ins>|~~)', line):
            if piece == '<ins>': mark = 'ins'; continue
            if piece == '</ins>': mark = None; continue
            if piece == '~~': mark = None if mark == 'del' else 'del'; continue
            joined = piece and out and not line_start and not piece[0].isspace() and not out[-1].spaced
            for i, w in enumerate(piece.split()):
                if i == 0 and joined and out[-1].mark == mark:
                    out[-1].text += w; out[-1].key += Word(w, None, False).key
                else:
                    out.append(Word(w, mark, line_start))
                line_start = False
                out[-1].spaced = True
            if piece and out: out[-1].spaced = piece[-1].isspace()
        # A mark doesn't run past its paragraph.
        mark = None
    return out


def okra(text):
    """okra's text without its own markup: the header comment, markers, claim trees."""
    text = re.sub(r'^<!--.*?-->', '', text, flags=re.S)
    text = re.sub(r'\[\[claim tree\]\][^\n]*', '', text)
    text = re.sub(r'</?u>', '', text)
    return text


def markers(text):
    return re.sub(r'\[\[[^\]\n]*\]\]', ' ', text)


def window(ref, hyp):
    """The part of okra's words that is the reference page: from the first to the last run of
    four words they share, wide enough for the reference's words outside those."""
    grams = collections.defaultdict(list)
    for i in range(len(hyp) - 3): grams[tuple(w.key for w in hyp[i:i + 4])].append(i)
    hits = [(i, grams[g][0]) for i in range(len(ref) - 3)
            if len(grams.get(g := tuple(w.key for w in ref[i:i + 4]), ())) == 1]
    if not hits: return 0, len(hyp)
    # The runs that agree on where the page lies (an odd repeated phrase elsewhere doesn't).
    offsets = sorted(h - r for r, h in hits)
    mid = offsets[len(offsets) // 2]
    hits = [(r, h) for r, h in hits if abs(h - r - mid) < 60]
    (r0, h0), (r1, h1) = hits[0], hits[-1]
    return max(0, h0 - r0), min(len(hyp), h1 + len(ref) - r1)


def bare(t): return re.sub(r'\W', '', t)


def cause(a, b, furniture, marked):
    """The cause of one difference: `a` the reference's words, `b` okra's."""
    A, B = ' '.join(w.key for w in a), ' '.join(w.key for w in b)
    x, y = A.replace(' ', ''), B.replace(' ', '')
    if x == y: return 'space lost or added'
    if x.replace('-', '') == y.replace('-', ''): return 'hyphen'
    if bare(x) == bare(y):
        if x.replace('"', '') == y.replace('"', '') : return 'quote mark'
        return 'punctuation' if a and b else ('punctuation' if a else 'stray mark')
    if b and furniture and all(bare(w.key) in furniture for w in b if bare(w.key)) and not a:
        return 'page furniture left in'
    if marked: return 'amended text misread'
    if x.translate(GLYPHS).lower() == y.translate(GLYPHS).lower(): return 'glyph confusion (1/l/I, 0/O, 5/S)'
    if not a: return 'stray mark' if all(len(bare(w.key)) <= 2 for w in b) else 'text added'
    if not b: return 'text dropped'
    if len(b) - len(a) >= 5: return 'text added'
    if len(a) - len(b) >= 5: return 'text dropped'
    return 'word misread'


def errors(ref, hyp, furniture=frozenset(), breaks=True):
    out = []
    m = difflib.SequenceMatcher(None, [w.key for w in ref], [w.key for w in hyp], autojunk=False)
    pairs, runs = [], []
    for op, i, j, k, l in m.get_opcodes():
        if op == 'equal': pairs += zip(range(i, j), range(k, l))
        else: runs.append((ref[i:j], hyp[k:l]))
    # The same words missing in one place and added in another: read out of order.
    gone = {tuple(w.key for w in a) for a, b in runs if len(a) >= 3 and not b}
    for a, b in runs:
        ka, kb = tuple(w.key for w in a), tuple(w.key for w in b)
        if len(kb) >= 3 and not a and kb in gone: out.append(('reading order', '', ' '.join(kb))); continue
        if len(ka) >= 3 and not b and any(ka == tuple(w.key for w in q) for p, q in runs if not p): continue
        marked = bool(a) and any(w.mark for w in a)
        out.append((cause(a, b, furniture, marked), ' '.join(w.text for w in a), ' '.join(w.text for w in b)))
    run = False
    for i, k in pairs:
        wrong = ref[i].mark != hyp[k].mark
        if wrong and not run:
            out.append(('amendment mark', f'{ref[i].mark or "plain"}: {ref[i].text}', f'{hyp[k].mark or "plain"}: {hyp[k].text}'))
        run = wrong
        if breaks and i and ref[i].start != hyp[k].start:
            before = ' '.join(w.text for w in ref[max(0, i - 3):i])
            what = 'paragraphs joined' if ref[i].start else 'paragraph split'
            out.append((what, f'{before} ¶ {ref[i].text}', ''))
    return out


def report(rows, total):
    docs = sorted(total)
    occ = collections.Counter(c for _, c, _, _ in rows)
    per = {d: collections.Counter(c for e, c, _, _ in rows if e == d) for d in docs}
    share = collections.Counter()
    bad = [d for d in docs if per[d]]
    for d in bad:
        for c, n in per[d].items(): share[c] += n / sum(per[d].values()) / len(bad)
    n = sum(total.values())
    print(f'{len(docs)} documents, {n} words, {len(rows)} errors ({1000 * len(rows) / max(1, n):.1f} per 1,000 words)')
    print('\nBy occurrence:')
    for c, k in occ.most_common(): print(f'  {k:5d}  {100 * k / len(rows):5.1f} %  {c}')
    print('\nBy document (mean share of a document\'s errors):')
    for c, s in share.most_common():
        print(f'  {100 * s:5.1f} %  {c}   (in {sum(1 for d in docs if per[d][c])} of {len(docs)})')
    if VERBOSE:
        print()
        for d, c, a, b in sorted(rows, key=lambda r: (r[1], r[0])): print(f'{d}\t{c}\t{a}\t{b}')


rows, total = [], {}
if ARGS[0] == 'pages':
    refs, hyps = pathlib.Path(ARGS[1]), pathlib.Path(ARGS[2])
    for line in (refs / 'pages.tsv').read_text().splitlines():
        f = line.split('\t')
        if len(f) < 4 or f[0] == 'id' or (len(ARGS) > 3 and f[1] != ARGS[3]): continue
        text = (refs / f'{f[0]}.txt').read_text()
        body = '\n'.join(l for l in text.splitlines() if not l.startswith('#F'))
        own = {bare(w.key) for w in words(body)}
        fur = {bare(w.key) for l in text.splitlines() if l.startswith('#F ') for w in words(l[3:])} - {''}
        ref = words(body)
        hyp = words(markers(okra((hyps / f'{f[0]}.txt').read_text())))
        a, b = window(ref, hyp)
        total[f[0]] = len(ref)
        rows += [(f[0], *e) for e in errors(ref, hyp[a:b], fur)]
else:
    for line in pathlib.Path(ARGS[1]).read_text().splitlines():
        if not line.strip() or line.startswith('#'): continue
        h, r = line.split('\t')
        ref, hyp = words(pathlib.Path(r).read_text()), words(markers(okra(pathlib.Path(h).read_text())))
        a, b = window(ref, hyp)
        name = pathlib.Path(r).stem
        total[name] = len(ref)
        rows += [(name, *e) for e in errors(ref, hyp[a:b], breaks=False)]
report(rows, total)
