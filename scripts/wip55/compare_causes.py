"""Sort okra compare's differences into causes (PLAN 55) and rank the causes two ways: by
occurrences over all documents, and by document (each cause's share within a document,
averaged over documents). Input: okra compare outputs (full listing), one per document."""
import re,sys,collections,pathlib
GLYPH=str.maketrans({'1':'l','I':'l','i':'l','|':'l','!':'l','0':'o','O':'o','5':'s','S':'s','8':'b','B':'b'})
def norm(w): return w.replace('rn','m').translate(GLYPH).lower()
LABEL=re.compile(r'^\[?(Claims?|CLAIMS|DESCRIPTION|ABSTRACT|Equation|Table|Math|수학식|수식)\b')
def cause(kind,a,b):
    A,Bw=a.split(),b.split()
    # Printed in the wrapper document, not in the XML: headings, titles, labels; okra's claim tree.
    if kind=='only in first' and (LABEL.match(a) or (len(A)>=1 and all(w.isupper() or not re.search('[a-z]',w) and not re.search(r'\d',w) for w in A))
                                  or re.fullmatch(r'[\d,; ]+(Claims 1\.)?',a.replace('…','')) ):
        return 'not in the reference (heading, label)'
    # Formula symbols: the XML writes a formula out, the scan's formula is tagged or garbled.
    if re.search('[θΔ∆λΣ∑]',a+b) or (kind=='only in second' and len(Bw)<=4 and all(len(w)<=2 for w in Bw)): return 'formula'
    # Items of a list in two columns, read in the wrong order (U.S. Patent No. …).
    if re.search(r'Patent (Application )?(Publication )?No\.?',a+b) and kind in ('only in second','only in first','passage'): return 'reading order'

    if a and b and norm(a.replace(' ',''))==norm(b.replace(' ','')): return 'glyph confusion (1/l/I, 0/O, 5/S)'
    # Code listings (JSON, programs): `_` lost or spaced, `$` read `S`, quotes.
    if re.search(r'["“”{}\[\]]|\$|S(ref|schema)',a+b) and re.search(r'[":{}]',a+b): return 'code listing'
    if kind in('passage','moved'): return 'reading order'
    if kind=='split or joined': return 'space lost or added'
    if kind=='only in second': return 'text dropped'
    if kind=='only in first':
        if all(len(re.sub(r'\W','',w))<=2 for w in A): return 'stray marks'
        return 'text added'
    if kind=='character' and len(A)==1 and len(Bw)==1:
        x,y=A[0],Bw[0]
        if norm(x)==norm(y): return 'glyph confusion (1/l/I, 0/O, 5/S)'
        core=lambda w: re.sub(r'^\W+|\W+$','',w)
        cx,cy=core(x),core(y)
        if cy and cx!=cy and (cx.endswith(cy) or cx.startswith(cy)) and len(cx)-len(cy)<=2: return 'stray marks'
        if cx==cy: return 'punctuation'
        return 'other misread'
    return 'word misread'
rows=[]
for f in sys.argv[1:]:
    t=pathlib.Path(f).read_text(errors='ignore')
    doc=pathlib.Path(f).stem
    for m in re.finditer(r'^#\d+ (.+?) \(p\.[^\n]*\n  first:  .*?\[(.*?)\].*\n  second: .*?\[(.*?)\]',t,re.M):
        rows.append((doc,cause(m[1],m[2],m[3]),m[2],m[3]))
    # furniture left in okra's text (counted, not compared)
    fur=re.search(r'page or column numbers\s+(\d+)',t); hdr=re.search(r'running headers\s+(\d+)',t); mar=re.search(r'margin line numbers left\s+(\d+)',t)
    n=sum(int(x[1]) for x in (fur,hdr,mar) if x)
    rows+= [(doc,'page furniture left in','','')]*n
docs=sorted({r[0] for r in rows})
SKIP='not in the reference (heading, label)'
print(f"set aside, {SKIP}: {sum(1 for r in rows if r[1]==SKIP)}")
rows_all=rows; rows=[r for r in rows if r[1]!=SKIP]
occ=collections.Counter(r[1] for r in rows)
per={d:collections.Counter(r[1] for r in rows if r[0]==d) for d in docs}
share=collections.Counter()
for d in docs:
    tot=sum(per[d].values())
    for c,n in per[d].items(): share[c]+=n/tot/len(docs)
print(f"{len(docs)} documents, {len(rows)} errors\n\nBy occurrence:")
for c,n in occ.most_common(): print(f"  {n:5d}  {100*n/len(rows):5.1f} %  {c}")
print("\nBy document (mean share within a document):")
for c,s in share.most_common(): print(f"  {100*s:5.1f} %  {c}   (in {sum(1 for d in docs if per[d][c])} of {len(docs)} documents)")
if '-v' in sys.argv[0:1] or True:
    out=pathlib.Path(sys.argv[1]).parent/'causes.tsv'
    out.write_text(''.join(f"{d}\t{c}\t{a}\t{b}\n" for d,c,a,b in rows_all))
