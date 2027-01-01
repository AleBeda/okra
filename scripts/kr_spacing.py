"""Korean word spacing of okra's text against a reference (PLAN 37): okra's X.txt and a text
with the spacing right (e.g. the KIPO text Google Patents shows), aligned without spaces;
between two Hangul syllables, the spaces okra lost (two words glued: `순서도도`) and the
spaces it added (a word split: `정 보를`); and after a comma, full stop or semicolon before a
syllable (`있어서,상기`), counted on their own. Only the stretches both texts have count (the
reference may be the description alone). Usage: kr_spacing.py X.txt REF.txt [-v]
"""
import difflib, re, sys


def stream(text):
    """Characters without whitespace, and for each whether a space came before it."""
    chars, space = [], []
    gap = False
    for c in text:
        if c.isspace():
            gap = True
            continue
        chars.append(c)
        space.append(gap)
        gap = False
    return ''.join(chars), space


def hangul(c):
    return '가' <= c <= '힯'


def main():
    okra = open(sys.argv[1], encoding='utf-8').read()
    okra = re.sub(r'\[\[[^\]]*\]\]', ' ', okra)          # okra's markers
    okra = re.sub(r'<!--.*?-->', ' ', okra, flags=re.S)
    ref = open(sys.argv[2], encoding='utf-8').read()
    a, sa = stream(okra)
    b, sb = stream(ref)
    sm = difflib.SequenceMatcher(None, a, b, autojunk=False)
    lost = added = right = 0
    marks = glued = 0
    examples = []
    for i, j, n in sm.get_matching_blocks():
        for k in range(1, n):        # inside a matched run: the space before a[i+k]
            x, y = i + k, j + k
            if a[x - 1] in ',.;' and hangul(a[x]) and sb[y]:
                marks += 1
                glued += not sa[x]
            if not (hangul(a[x - 1]) and hangul(a[x])):
                continue
            if sa[x] == sb[y]:
                right += 1
            elif sb[y]:
                lost += 1
                examples.append(('lost', a[max(0, x - 6):x] + '|' + a[x:x + 6]))
            else:
                added += 1
                examples.append(('added', a[max(0, x - 6):x] + '|' + a[x:x + 6]))
    total = right + lost + added
    print(f"{sys.argv[1]}: Hangul pairs compared {total}; spaces lost {lost}, added {added}"
          f" ({100 * (lost + added) / max(total, 1):.2f} % wrong)")
    print(f"  after punctuation: {glued} of {marks} spaces lost")
    if '-v' in sys.argv:
        for kind, ctx in examples:
            print(f"  {kind:5} {ctx}")


if __name__ == '__main__':
    main()
