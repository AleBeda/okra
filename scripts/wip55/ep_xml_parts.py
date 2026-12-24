"""Split an EPO publication XML into plain-text parts (description, claims, abstract), one
paragraph or claim a line with its number as okra writes it ([0001], N.), for okra compare."""
import re,sys,html,pathlib
def text(x):
    x=re.sub(r'<!--.*?-->','',x,flags=re.S)
    x=re.sub(r'<(sub|sup)>(.*?)</\1>',r'\2',x,flags=re.S)
    x=re.sub(r'<[^>]+>',' ',x)
    return re.sub(r'\s+',' ',html.unescape(x)).strip()
for f in sys.argv[1:]:
    s=open(f,encoding='utf-8').read(); stem=pathlib.Path(f).stem
    out=pathlib.Path(f).parent/'parts'
    d=re.search(r'<description[^>]*>(.*?)</description>',s,re.S)
    if d:
        lines=[]
        for m in re.finditer(r'<heading[^>]*>(.*?)</heading>|<p[^>]*?(?:num="(\d+)")?[^>]*>(.*?)</p>',d[1],re.S):
            if m[1] is not None: lines.append(text(m[1]))
            else: lines.append((f'[{m[2]}] ' if m[2] else '')+text(m[3]))
        (out/f'{stem}.description.txt').write_text('\n'.join(lines)+'\n')
    for i,c in enumerate(re.findall(r'<claims[^>]*lang="en"[^>]*>(.*?)</claims>',s,re.S)[:1]):
        lines=[f'{int(n)}. '+text(b) for n,b in re.findall(r'<claim [^>]*num="(\d+)"[^>]*>(.*?)</claim>',c,re.S)]
        (out/f'{stem}.claims.txt').write_text('\n'.join(lines)+'\n')
    a=re.search(r'<abstract[^>]*>(.*?)</abstract>',s,re.S)
    if a: (out/f'{stem}.abstract.txt').write_text(text(a[1])+'\n')
