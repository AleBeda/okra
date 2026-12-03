#!/usr/bin/env python3
"""Structural scorecard for flowcharts (owner, 2026-12-03): every box has an outgoing arrow,
a decision one per answer (two: Yes/No), the end box none. A box short of that is likely
missing an arrow, so the check needs no reference and runs on every chart okra writes.

Usage: scripts/chart_rules.py [OUTPUT_DIR] [--refs] [-v]
  OUTPUT_DIR (default tests/derived/chartbench/out): okra's .md/.txt outputs; every
    flowchart in them (not claim trees, block diagrams with subgraphs or buses, or charts
    without directed arrows) is checked: boxes short of outgoing arrows, per chart and in all.
  --refs: check the rule on the hand-made references (how often it holds), and against
    okra's charts of them, how well "short of an arrow" finds the arrows really missing.
"""
import re
import sys
import pathlib

NODE = re.compile(r'^\s*(?:subgraph\s+)?([A-Za-z_]\w*)\s*(\[\[|\[/|\[\\|\(\[|\(\(|\[|\(|\{)"(.*)"')
EDGE = re.compile(r'^\s*([A-Za-z_]\w*)\s*(<-\.->|<-->|--->|-->|-\.->|-\.-|---)\s*(?:\|([^|]*)\|\s*)?([A-Za-z_]\w*)\s*$')
END_WORDS = re.compile(r"\b(end|stop|return|returns|exit|finish|finished|done|terminate)\b", re.I)


def parse(src):
    nodes, edges = {}, []
    for line in src.splitlines():
        if line.strip().startswith("%%"):
            continue
        m = EDGE.match(line)
        if m:
            edges.append((m.group(1), m.group(4), (m.group(3) or "").strip(), m.group(2) in ("-->", "--->", "-.->")))
            continue
        m = NODE.match(line)
        if m:
            nodes[m.group(1)] = (m.group(2), m.group(3))
    return nodes, edges


def expected(shape, text):
    """Outgoing arrows a box should have: 0 for an end, 2 for a decision, else 1."""
    if END_WORDS.search(text) and shape in ("([", "(", "[", "(("):
        return 0
    return 2 if shape == "{" else 1


def shortfall(nodes, edges):
    """Boxes short of outgoing arrows: {box: missing}. One box with none is allowed as the
    chart's end even without an end word (the last step)."""
    out = {}
    for a, b, lab, directed in edges:
        if directed and a != b:
            out.setdefault(a, set()).add((b, lab))
    short = {}
    for k, (shape, text) in nodes.items():
        n = len(out.get(k, ()))
        want = expected(shape, text)
        if n < want:
            short[k] = want - n
    sinks = [k for k in short if k not in out and expected(*nodes[k]) == 1]
    if sinks:
        # The chart's end: the lowest box of the drawing, which okra writes last.
        last = max(sinks, key=lambda k: list(nodes).index(k))
        del short[last]
    return short


def is_flowchart(src, nodes, edges):
    return ("claim dependencies" not in src and "subgraph" not in src and "((" not in src
            and any(d for *_, d in edges) and len(nodes) >= 3)


def charts(text):
    return re.findall(r"```mermaid\n(.*?)```", text, re.S)


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("-")]
    out_dir = pathlib.Path(args[0] if args else "tests/derived/chartbench/out")
    verbose = "-v" in sys.argv
    if "--refs" in sys.argv:
        return refs(out_dir, verbose)
    total = checked = boxes = short_boxes = missing = 0
    worst = []
    for f in sorted(out_dir.glob("*.md")):
        for src in charts(f.read_text()):
            nodes, edges = parse(src)
            if not is_flowchart(src, nodes, edges):
                continue
            checked += 1
            s = shortfall(nodes, edges)
            boxes += len(nodes)
            short_boxes += len(s)
            missing += sum(s.values())
            if s:
                worst.append((sum(s.values()), f.stem, len(nodes)))
        total += 1
    print(f"{checked} flowcharts in {total} documents: {boxes} boxes, {short_boxes} short of an "
          f"outgoing arrow ({100 * short_boxes / max(1, boxes):.1f} %), {missing} arrows missing by the rule; "
          f"{checked - len(worst)} charts complete by the rule")
    if verbose:
        for n, doc, nb in sorted(worst, reverse=True)[:25]:
            print(f"  {n:3} missing  {nb:3} boxes  {doc}")


def refs(out_dir, verbose):
    sys.path.insert(0, str(pathlib.Path(__file__).parent))
    import flowchart_score as fs
    holds = boxes = 0
    found = flagged = flagged_right = 0
    sheet_of = fs.sheets()
    for ref in sorted(fs.REFS.glob("*.mmd")):
        rsrc = ref.read_text()
        rn, re_ = parse(rsrc)
        s = shortfall(rn, re_)
        boxes += len(rn)
        holds += len(rn) - len(s)
        if verbose and s:
            print(f"  rule broken in the reference {ref.stem}: {s}")
        doc, fig = ref.stem.rsplit("-fig", 1)
        md = out_dir / fs.OUTPUT[doc]
        if not md.exists():
            continue
        out = fs.chart_in(md.read_text(), fig.upper(), sheet_of.get(ref.stem)) or ""
        _, rn2, on2, m = fs.score(rsrc, out)
        on, oe = parse(out)
        inv = {o: r for r, o in m.items()}
        short = shortfall(on, oe)
        # Reference boxes really missing an outgoing arrow in okra's chart (matched boxes).
        got = {(inv.get(a), inv.get(b)) for a, b, _, d in oe if d}
        really = {a for a, b, _, _ in re_ if a in m and (a, b) not in got}
        found += len(really)
        flagged += len(short)
        flagged_right += sum(1 for o in short if inv.get(o) in really)
        if verbose:
            print(f"  {ref.stem}: flagged {sorted(short)}; really missing an arrow out of {sorted(really)}")
    print(f"references: the rule holds for {holds} of {boxes} boxes ({100 * holds / max(1, boxes):.1f} %)")
    print(f"okra's charts of them: {flagged} boxes flagged short, {flagged_right} of them really missing "
          f"an outgoing arrow (precision {100 * flagged_right / max(1, flagged):.0f} %); "
          f"{found} matched boxes really missing one (recall {100 * flagged_right / max(1, found):.0f} %)")


if __name__ == "__main__":
    main()
