"""okra's SMILES (`--smiles`, X.txt) against the structure files the USPTO publishes with a
grant (weekly "Patent Grant Full Text Data with Embedded TIFF Images"; one patent's folder:
XML, C*.MOL, C*.CDX, C*.TIF). Usage: smiles_eval.py X.txt GRANT_DIR [-v]; needs RDKit.

Precision: okra's readings (the largest molecule of each) that are exactly a published
molecule. Coverage: published drawings of one molecule that okra read exactly (reaction
schemes, several molecules in one file, are left out). Stereochemistry ignored, variable
groups as *, molecules under 4 heavy atoms (reagents, ions) ignored.

The published files have errors of their own: a label ChemDraw could not interpret is kept
as an alias on a carbon (repaired here when it is an element: `HN`, `F.`; else the drawing is
left out), and a methoxy written `H3CO` is a superatom bonded through its carbon, which reads as
hydroxymethyl (repaired here: the bond moved to the oxygen). Check a disagreement against the
drawing (C*.TIF) before blaming okra."""
import re, sys, glob, os
from rdkit import Chem, RDLogger, DataStructs
from rdkit.Chem import rdFingerprintGenerator
RDLogger.DisableLog('rdApp.*')
GEN = rdFingerprintGenerator.GetMorganGenerator(radius=2, fpSize=2048)
PT = Chem.GetPeriodicTable()

def element(label):
    t = label.strip().rstrip('.,;:')
    t = re.sub(r'^H\d?(?=[A-Z])', '', t)          # HN -> N
    t = re.sub(r'(?<=[a-zA-Z])H\d?$', '', t)      # NH2 -> N
    try:
        n = PT.GetAtomicNumber(t)
        return n if n > 0 else None
    except Exception:
        return None

def read_mol(path):
    block = open(path, 'rb').read().decode('latin-1')
    m = Chem.MolFromMolBlock(block, sanitize=False, removeHs=False)
    if m is None:
        return None, True
    doubtful = False
    rw = Chem.RWMol(m)
    for a in rw.GetAtoms():
        if a.HasProp('molFileAlias'):
            lab = a.GetProp('molFileAlias')
            n = element(lab)
            if n:
                a.SetAtomicNum(n); a.SetNoImplicit(False); a.SetNumExplicitHs(0)
            elif re.fullmatch(r'R\d*\W*|X\d*|Ar|\*', lab.strip()):
                a.SetAtomicNum(0)
            else:
                doubtful = True
    # A methoxy superatom (`H3C^O`) bonded through its carbon: the two atoms swapped.
    for sg in Chem.GetMolSubstanceGroups(rw):
        if not sg.HasProp('TYPE') or sg.GetProp('TYPE') != 'SUP':
            continue
        label = re.sub(r'\\[sSn]|\^', '', sg.GetProp('LABEL') if sg.HasProp('LABEL') else '')
        ids = list(sg.GetAtoms())
        if label not in ('H3CO', 'CH3O', 'MeO') or len(ids) != 2:
            continue
        a, b = (rw.GetAtomWithIdx(i) for i in ids)
        outside = lambda x: any(n.GetIdx() not in ids for n in x.GetNeighbors())
        if {a.GetSymbol(), b.GetSymbol()} == {'C', 'O'}:
            inner = a if outside(a) else b
            if inner.GetSymbol() == 'C':
                other = b if inner is a else a
                inner.SetAtomicNum(8); other.SetAtomicNum(6)
    m = rw.GetMol()
    try:
        Chem.SanitizeMol(m)
    except Exception:
        return None, True
    return m, doubtful

def molecules(m, stereo=False):
    out = []
    for f in Chem.GetMolFrags(m, asMols=True, sanitizeFrags=False):
        f = Chem.RWMol(f)
        for a in f.GetAtoms():
            if a.GetAtomicNum() == 0:
                a.SetIsotope(0); a.SetAtomMapNum(0)
        f = f.GetMol()
        if not stereo:
            Chem.RemoveStereochemistry(f)
        try:
            f = Chem.RemoveHs(f)
        except Exception:
            pass
        if f.GetNumHeavyAtoms() >= 4:
            out.append(f)
    return out

txt, xmldir = sys.argv[1], sys.argv[2]
verbose = '-v' in sys.argv
okra = []
for line in open(txt, encoding='utf-8'):
    if line.startswith('<!--'):
        continue
    for mm in re.finditer(r'\[\[chemical structure( [a-z]?\([^)]*\))?\]\] ?(\S*)', line):
        okra.append(((mm.group(1) or '').strip(), mm.group(2)))
xml = open(glob.glob(os.path.join(xmldir, '*.XML'))[0], encoding='utf-8', errors='replace').read()
def largest(ms):
    return max(ms, key=lambda x: x.GetNumHeavyAtoms()) if ms else None

# Per published drawing: its molecules (a scheme has several).
drawings = []   # (file, sect, doubtful, [canonical])
for f in sorted(glob.glob(os.path.join(xmldir, '*.MOL'))):
    num = re.search(r'C(\d+)\.MOL$', f).group(1)
    i = xml.find(f'id="CHEM-US-{num}"')
    before = xml[:i]
    sect = 'claims' if before.rfind('<claims') > before.rfind('<description') else 'descr'
    m, doubtful = read_mol(f)
    drawings.append((f'C{num}', sect, doubtful, [Chem.MolToSmiles(x) for x in (molecules(m) if m else [])]))
allpub = {s for d in drawings for s in d[3]}
# Per okra marker: the largest molecule of its reading.
reads = []
for label, s in okra:
    m = Chem.MolFromSmiles(s) if s else None
    x = largest(molecules(m)) if m else None
    reads.append((label or '-', Chem.MolToSmiles(x) if x else None))
readset = {r for _, r in reads if r}
singles = [d for d in drawings if len(d[3]) == 1 and not d[2]]
schemes = [d for d in drawings if len(d[3]) > 1]
right = [r for r in reads if r[1] in allpub]
cov = [d for d in singles if d[3][0] in readset]
fps = {}
def fp(s):
    if s not in fps:
        fps[s] = GEN.GetFingerprint(Chem.MolFromSmiles(s))
    return fps[s]
def best(s, pool):
    return max(((DataStructs.TanimotoSimilarity(fp(s), fp(t)), t) for t in pool), default=(0, None))
print(f'{os.path.basename(txt)}: published drawings {len(drawings)} (single structures {len(singles)}, schemes {len(schemes)}, labels not repairable {sum(d[2] for d in drawings)}); okra markers {len(okra)}')
print(f'  precision: okra readings exactly a published molecule {len(right)}/{len(reads)}')
print(f'  coverage: single published structures read exactly {len(cov)}/{len(singles)}')
if verbose:
    for label, r in reads:
        if r not in allpub:
            sim, t = best(r, allpub) if r else (0, None)
            src = [d[0] for d in drawings if t in d[3]]
            print(f'  WRONG {label:6} best {sim:.2f} {src}\n     okra {r}\n     pub  {t}')
    for d in singles:
        if d[3][0] not in readset:
            sim, t = best(d[3][0], readset)
            print(f'  MISSED {d[0]}/{d[1]} best okra {sim:.2f}\n     pub  {d[3][0]}\n     okra {t}')

# --stereo: the readings right without stereochemistry, checked with it (the published files'
# wedges against okra's @/@@ and /\).
if '--stereo' in sys.argv:
    pub_st = {}
    for f in sorted(glob.glob(os.path.join(xmldir, '*.MOL'))):
        m, doubtful = read_mol(f)
        if m and not doubtful:
            for x in molecules(m, stereo=True):
                Chem.AssignStereochemistry(x, cleanIt=True, force=True)
                flat = Chem.Mol(x); Chem.RemoveStereochemistry(flat)
                pub_st.setdefault(Chem.MolToSmiles(flat), set()).add(Chem.MolToSmiles(x))
    def has_stereo(s):
        return '@' in s or '/' in s or '\\' in s
    n = with_st = ok = 0
    for label, s0 in okra:
        m = Chem.MolFromSmiles(s0) if s0 else None
        if not m:
            continue
        x = largest(molecules(m, stereo=True))
        if not x:
            continue
        flat = Chem.Mol(x); Chem.RemoveStereochemistry(flat)
        key = Chem.MolToSmiles(flat)
        if key not in pub_st:
            continue
        n += 1
        pubs = pub_st[key]
        if any(has_stereo(p) for p in pubs):
            with_st += 1
        mine = Chem.MolToSmiles(x)
        if mine in pubs:
            ok += 1
        elif verbose:
            print(f'  STEREO {label:6}\n     okra {mine}\n     pub  {sorted(pubs)}')
    print(f'  stereo: of {n} readings right without stereo ({with_st} published with stereo), {ok} right with it')
