#!/usr/bin/env python3
"""Tables in okra's Markdown output against the tables of the EPO's XML of the same publication
(PLAN 15): for each XML table the okra table sharing most cells, and how many of the XML's cells
okra has with exactly the same text (spaces, case and the shape of an apostrophe ignored). Pipe and HTML tables are read.

Usage: scripts/table_eval.py [-v] XML1 MD1 [XML2 MD2 ...]   (-v: a line per XML table)
e.g.   scripts/table_eval.py tests/corpus/espacenet/EP90309597NWB1/EP90309597NWB1.xml out/EP90309597NWB1.md
Measured 2026-12-12: EP90309597NWB1 85 %, EP89908987NWB1 47 % (ADR-0143, ADR-0144).
"""
import re,sys,html
from collections import Counter
def norm(c): return re.sub(r'\s+','',html.unescape(re.sub(r'<[^>]+>','',c))).lower().replace('−','-').replace('’',"'")
def xml_tables(p):
    x=open(p,encoding='utf-8',errors='ignore').read()
    out=[]
    for t in re.findall(r'<table\b.*?</table>',x,re.S):
        rows=[[norm(e) for e in re.findall(r'<entry\b[^>]*>(.*?)</entry>',r,re.S)] for r in re.findall(r'<row\b.*?</row>',t,re.S)]
        out.append([c for r in rows for c in r if c])
    return out
def md_tables(p):
    t=open(p).read(); out=[]
    for b in re.findall(r'`\[\[table\]\]`(.*?)`\[\[end table\]\]`',t,re.S):
        if '<table>' in b:
            cells=[norm(c) for c in re.findall(r'<t[hd][^>]*>(.*?)</t[hd]>',b)]
        else:
            cells=[norm(c) for l in b.split('\n') if l.startswith('|') and not l.startswith('| ---') for c in l.strip().strip('|').split('|')]
        out.append([c for c in cells if c])
    return out
verbose=sys.argv[1:2]==['-v']
pairs=sys.argv[1+verbose:]
for xmlp,mdp in zip(pairs[0::2],pairs[1::2]):
    X=xml_tables(xmlp); M=md_tables(mdp)
    tot=hit=0; found=0
    for xt in X:
        best=max(M,key=lambda m: sum((Counter(xt)&Counter(m)).values()),default=[])
        h=sum((Counter(xt)&Counter(best)).values()) if best else 0
        tot+=len(xt); hit+=h; found+= h>0.3*len(xt)
        if verbose:
            print(f"  {h:4}/{len(xt):<4} {' | '.join(xt[:4])[:90]}")
    print(f"{mdp.split('/')[-1]}: XML tables {len(X)}, okra tables {len(M)}, matched {found}; cells right {hit}/{tot} ({100*hit//max(tot,1)} %)")
