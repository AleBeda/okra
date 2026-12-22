"""Scores okra's text of an image-only copy of a French EP publication against the EPO's XML
of the same publication (PLAN 36: an exact text of a whole publication).

    python3 -I scripts/fr_score.py PUBLICATION.xml OKRA.txt [--tsv TAG]

Words count, lower case, accents kept (`[^\\W_]+`: `l'invention` is `l` and `invention` on
both sides). Two scores:
  - all: the XML's abstract, description and claims (every language it has) against okra's
    whole text, less its drawing sheets, charts, claim trees and markers; okra's front page keeps
    bibliographic lines the XML holds only as codes, which costs some precision;
  - claims: the XML's French claims against okra's first claim set (from the first
    `[[claim 1]]` to the next set or the end).
Each as word F1 and word 4-gram F1 (bags, order-insensitive), with the claim counts and the
words most often missed and added."""
import collections, html, re, sys, unicodedata

def words(s):
    # NFKC: the XML's micro sign `µ` and OCR's Greek `μ` are one letter.
    return re.findall(r'[^\W_]+', unicodedata.normalize('NFKC', s).lower())

def grams(s, n=4):
    return [' '.join(s[i:i + n]) for i in range(len(s) - n + 1)]

def f1(ref, hyp):
    a, b = collections.Counter(ref), collections.Counter(hyp)
    m = sum((a & b).values())
    p, r = m / max(1, sum(b.values())), m / max(1, sum(a.values()))
    return 2 * p * r / max(1e-9, p + r)

def text_of(s):
    # Super- and subscripts stay with their word (`m<sup>2</sup>`: `m2`, as OCR reads it);
    # other tags become spaces: `<p>…</p><p>…` must not run two words together.
    s = re.sub(r'</?(sup|sub|b|i|u)>', '', s)
    return html.unescape(re.sub(r'<[^>]+>', ' ', s))

xml = open(sys.argv[1], encoding='utf-8-sig').read()
bodies = re.findall(r'<(?:abstract|description|claims)\b.*?</(?:abstract|description|claims)>', xml, flags=re.S)
ref_all = words(text_of(' '.join(bodies)))
fr_claims = re.findall(r'<claims\b[^>]*lang="fr"[^>]*>.*?</claims>', xml, flags=re.S)
ref_claims = words(text_of(' '.join(fr_claims)))
n_ref = len(re.findall(r'<claim[\s>]', ' '.join(fr_claims)))

text = open(sys.argv[2], encoding='utf-8').read()
text = text.split('\n', 1)[1] if text.startswith('<!--') else text
text = re.sub(r'```mermaid.*?```', '', text, flags=re.S)
claims_hyp = ''
m = re.search(r'\[\[claim 1\]\]', text)
if m:
    tail = text[m.end():]
    # The set ends where the next begins (its tree or its first claim), or at the drawings
    # (an A publication: drawings, then the search report).
    end = re.search(r'\[\[claim tree\]\]|\[\[claim 1\]\]|\[\[drawing sheet', tail)
    claims_hyp = '[[claim 1]]' + (tail[:end.start()] if end else tail)
# Drawing sheets and okra's claim trees (`9 ← 10, 11`) are not in the XML.
text = '\n'.join(l for l in text.split('\n')
                 if not l.startswith('[[drawing sheet') and not re.search('[←⇠]', l))
n_hyp = len(set(re.findall(r'\[\[claim (\d+)\]\]', claims_hyp)))
markers = r'\[\[[^\]]*\]\]'
hyp_all = words(re.sub(markers, ' ', text))
hyp_claims = words(re.sub(markers, ' ', claims_hyp))

scores = (f1(ref_all, hyp_all), f1(grams(ref_all), grams(hyp_all)),
          f1(ref_claims, hyp_claims), f1(grams(ref_claims), grams(hyp_claims)))
if '--tsv' in sys.argv:
    tag = sys.argv[sys.argv.index('--tsv') + 1]
    print(tag, *(f'{s:.4f}' for s in scores), f'{n_hyp}/{n_ref}', sep='\t')
    sys.exit(0)
print(f"all     word F1 {scores[0]:.4f}  4-gram F1 {scores[1]:.4f}  ({len(ref_all)} reference, {len(hyp_all)} okra)")
print(f"claims  word F1 {scores[2]:.4f}  4-gram F1 {scores[3]:.4f}  ({n_hyp} of {n_ref} claims found)")
for what, ref, hyp in (('claims', ref_claims, hyp_claims), ('all', ref_all, hyp_all)):
    a, b = collections.Counter(ref), collections.Counter(hyp)
    print(f"{what}, missed:", ' '.join(f'{w}×{n}' for w, n in (a - b).most_common(20)))
    print(f"{what}, added: ", ' '.join(f'{w}×{n}' for w, n in (b - a).most_common(20)))
