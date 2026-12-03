#!/usr/bin/env python3
"""Chart detection on the chart set (scripts/charts.sh) against the owner's index.

The index (tests/corpus/charts/Index of chart pages.txt) lists per document the physical
pages with charts, by type: `# FILE.pdf`, then lines `Block diagrams: 3-6, 15-17.`. In
okra's text file every page starts with a page marker ([[page N]], [[cover page N]],
[[drawing sheet N/M]]), in page order, so the k-th marker is physical page k; a Mermaid
block (other than a claim tree) belongs to the page of the last marker before it.

Usage: scripts/charts_score.py [OUTPUT_DIR] [-v]
Per document and type: pages found / listed; pages with a chart not in the index (extra).
Code listings are listed as pages that are no charts: "code listing 0/5" is right.
-v lists the pages missed and the extra ones.
"""
import re
import sys
from pathlib import Path

INDEX = Path("tests/corpus/charts/Index of chart pages.txt")
MARKER = re.compile(r"\[\[(?:page [^\]]+|cover page \d+|drawing sheet[^\]]*)\]\]")


def pages(spec):
    out = set()
    # Notes in parentheses ("(fig. 9-24 in each quarter)") are no pages.
    for part in re.findall(r"\d+(?:-\d+)?", re.sub(r"\([^)]*\)", "", spec)):
        a, _, b = part.partition("-")
        out.update(range(int(a), int(b or a) + 1))
    return out


def index():
    docs, cur = {}, None
    for line in INDEX.read_text().splitlines():
        line = line.strip()
        if line.startswith("#"):
            cur = line.lstrip("# ").strip()
            docs[cur] = {}
        elif cur and ":" in line:
            kind, spec = line.split(":", 1)
            docs[cur][kind.strip()] = pages(spec)
    return docs


def charts(txt):
    """Physical page -> number of charts written there, and the page count."""
    found, page = {}, 0
    # The header comment explains the markers: no pages.
    if txt.startswith("<!--"):
        txt = txt[txt.index("-->") + 3:]
    events = [(m.start(), "page") for m in MARKER.finditer(txt)]
    events += [(m.start(), "chart") for m in re.finditer(r"```mermaid\n(.*?)```", txt, re.S)
               if "claim dependencies" not in m.group(1)]
    for _, kind in sorted(events):
        if kind == "page":
            page += 1
        else:
            found[page] = found.get(page, 0) + 1
    return found, page


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("-")]
    verbose = "-v" in sys.argv
    out = Path(args[0] if args else "tests/derived/charts/current")
    totals = {}
    for doc, kinds in index().items():
        txt = out / (Path(doc).stem + ".txt")
        if not txt.exists():  # the chart bench names documents by folder too
            txt = out / ("charts_" + Path(doc).stem + ".txt")
        if not txt.exists():
            print(f"{doc}: no output")
            continue
        found, n = charts(txt.read_text())
        listed = set().union(*kinds.values()) if kinds else set()
        line = []
        for kind, ps in kinds.items():
            hit = ps & found.keys()
            t = totals.setdefault(kind, [0, 0])
            t[0] += len(hit)
            t[1] += len(ps)
            line.append(f"{kind.lower()} {len(hit)}/{len(ps)}")
            if verbose and ps - hit:
                line[-1] += f" (missed {fmt(ps - hit)})"
        extra = sorted(set(found) - listed)
        totals.setdefault("extra", [0, 0])[0] += len(extra)
        x = f"; extra {len(extra)}" + (f" ({fmt(extra)})" if verbose and extra else "")
        print(f"{doc} [{n} pages]: " + ", ".join(line) + x)
    print("all: " + ", ".join(
        f"{k.lower()} {a}/{b}" if k != "extra" else f"extra {a}" for k, (a, b) in totals.items()))


def fmt(ps):
    ps, runs = sorted(ps), []
    for p in ps:
        if runs and p == runs[-1][1] + 1:
            runs[-1][1] = p
        else:
            runs.append([p, p])
    return ", ".join(f"{a}" if a == b else f"{a}-{b}" for a, b in runs)


if __name__ == "__main__":
    main()
