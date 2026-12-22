"""Scores okra's text of a Taiwanese scan against TIPO's XML of the same publication (PLAN 36:
TW publications are scans; TIPO's open data has their text, one XML file per case).

    python3 -I scripts/tw_score.py PUBLICATION.xml OKRA.txt [--tsv TAG]

Only CJK characters count: Latin letters, digits, punctuation and spaces are written
differently on each side (full and half width, line breaks). Two scores:
  - all: the whole text, less okra's drawing sheets and charts (not in the XML); okra's front
    page keeps bibliographic lines the XML lacks, which costs some precision;
  - claims: the XML's claims against okra's text from `[[claim 1]]` to the last claim's end,
    the same text on both sides.
Each as character F1 and 4-gram F1 (bags, order-insensitive), with the claim counts and the
characters most often missed and added."""
import collections, html, re, sys

def cjk(s):
    return [c for c in s if '㐀' <= c <= '鿿' or '豈' <= c <= '﫿']

def grams(s, n=4):
    return [''.join(s[i:i + n]) for i in range(len(s) - n + 1)]

def f1(ref, hyp):
    a, b = collections.Counter(ref), collections.Counter(hyp)
    m = sum((a & b).values())
    p, r = m / max(1, sum(b.values())), m / max(1, sum(a.values()))
    return 2 * p * r / max(1e-9, p + r)

def strip_tags(s):
    return html.unescape(re.sub(r'<[^>]+>', '', s))

xml = open(sys.argv[1], encoding='utf-8-sig').read()
# The English abstract and title are not in the scan's Chinese text.
xml = re.sub(r'<(abstract|invention-title) lang="en">.*?</\1>', '', xml, flags=re.S)
ref_claims_xml = re.findall(r'<claim\b.*?</claim>', xml, flags=re.S)
ref_all, ref_claims = cjk(strip_tags(xml)), cjk(strip_tags(''.join(ref_claims_xml)))

text = open(sys.argv[2], encoding='utf-8').read()
text = re.sub(r'```mermaid.*?```', '', text, flags=re.S)
lines = [l for l in text.split('\n') if not l.startswith('[[drawing sheet')]
text = '\n'.join(lines)
claims_hyp = ''
m = re.search(r'\[\[claim 1\]\]', text)
if m:
    tail = text[m.start():]
    # The claims end at the claim tree okra adds, or the end of the text.
    tail = re.split(r'\[\[claim tree\]\]', tail)[0]
    claims_hyp = tail
# okra's claim labels (`【請求項1】`, `【第1項】`): the XML numbers its claims in a tag.
labels = r'【(請求項|第)\s*\d+\s*項?】'
text = re.sub(labels, '', text)
claims_hyp = re.sub(labels, '', claims_hyp)
hyp_all = cjk(re.sub(r'\[\[[^\]]*\]\]', '', text))
hyp_claims = cjk(re.sub(r'\[\[[^\]]*\]\]', '', claims_hyp))
n_ref = len(ref_claims_xml)
n_hyp = len(set(re.findall(r'\[\[claim (\d+)\]\]', text)))

scores = (f1(ref_all, hyp_all), f1(grams(ref_all), grams(hyp_all)),
          f1(ref_claims, hyp_claims), f1(grams(ref_claims), grams(hyp_claims)))
if '--tsv' in sys.argv:
    tag = sys.argv[sys.argv.index('--tsv') + 1]
    print(tag, *(f'{s:.4f}' for s in scores), f'{n_hyp}/{n_ref}', sep='\t')
    sys.exit(0)
print(f"all     char F1 {scores[0]:.4f}  4-gram F1 {scores[1]:.4f}  ({len(ref_all)} reference, {len(hyp_all)} okra)")
print(f"claims  char F1 {scores[2]:.4f}  4-gram F1 {scores[3]:.4f}  ({n_hyp} of {n_ref} claims found)")
a, b = collections.Counter(ref_claims), collections.Counter(hyp_claims)
print("claims, missed:", ' '.join(f'{c}{n}' for c, n in (a - b).most_common(15)))
print("claims, added: ", ' '.join(f'{c}{n}' for c, n in (b - a).most_common(15)))
a, b = collections.Counter(ref_all), collections.Counter(hyp_all)
print("all, missed:   ", ' '.join(f'{c}{n}' for c, n in (a - b).most_common(15)))
print("all, added:    ", ' '.join(f'{c}{n}' for c, n in (b - a).most_common(15)))
