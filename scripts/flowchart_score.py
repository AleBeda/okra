#!/usr/bin/env python3
"""Scores okra's Mermaid charts against the hand-made references in tests/data/flowref/
(owner's goal: > 95 % correct flow diagrams). Reads okra's Markdown output, finds each
reference's chart after its figure tag (`[[FIG. 2]]`) on the drawing sheet, and reports per
chart and in total:
  boxes   reference boxes found (matched by words and printed number, one to one)
  extra   boxes okra wrote that match no reference box
  number  matched boxes with the printed number right
  text    matched boxes whose text is exactly as printed (case, spaces and punctuation aside)
  arrows  precision / recall of arrows between matched boxes (direction counts)
  labels  reference arrow labels (Yes/No …) found on the matched arrow
  right   the chart is entirely right (all of the above)

Usage: scripts/flowchart_score.py [OUTPUT_DIR] [-v] [--causes]
  OUTPUT_DIR: okra's .md files named as by scripts/regress.sh (default
  tests/derived/regress/baseline).
  --causes: the failure table (owner, 2026-12-03): for each measure, what is lost to each
  cause, in points of that measure, largest first, with the charts losing most.
"""
import pathlib
import re
import sys

REFS = pathlib.Path("tests/data/flowref")
# reference file prefix -> okra output name (as scripts/regress.sh names it)
OUTPUT = {
    "US5913228": "us_US5913228.md",
    "EP3614251A1": "gt_EP3614251A1.md",
    "US8676707": "us_US8676707.md",
    "US8867847": "us_US8867847.md",
    # The owner's chart set (tests/corpus/charts), as the chart bench names it.
    "US12008727": "charts_US12008727.md",
    "US6061660": "charts_US6061660.md",
    "US11836240": "charts_US11836240.md",
}
NODE = re.compile(r'^\s*([A-Za-z_][\w]*)\s*[\[\(\{>]+[/\\]?"(.*)"[/\\]?[\]\)\}]+\s*$')
# Arrows: `-->` (and okra's `--->`), dashed `-.->`; no direction: plain `---`, dashed `-.-`,
# both ways `<-->`, `<-.->` (a two-way arrow matches okra's line either way, like a plain one).
EDGE = re.compile(r'^\s*([A-Za-z_]\w*)\s*(<-\.->|<-->|--->|-->|-\.->|-\.-|---)\s*(?:\|([^|]*)\|\s*)?([A-Za-z_]\w*)\s*$')
DIRECTED = {"-->", "--->", "-.->"}


def parse(src):
    nodes, edges = {}, []
    for line in src.splitlines():
        if line.strip().startswith("%%"):
            continue
        m = EDGE.match(line)
        if m:
            edges.append((m.group(1), m.group(4), (m.group(3) or "").strip(), m.group(2) in DIRECTED))
            continue
        # A box drawn around boxes is a subgraph: `subgraph n1200["1200: …"]`.
        m = NODE.match(re.sub(r"^(\s*)subgraph ", r"\1", line))
        if m:
            label = m.group(2).replace('\\"', '"').replace("#quot;", '"')
            num = None
            mm = re.match(r"^([A-Za-z]?\d+[A-Za-z]?)(?::\s*(.*))?$", label)
            if mm:
                num, label = mm.group(1), mm.group(2) or ""
            nodes[m.group(1)] = (num, label)
    return nodes, edges


def words(t):
    return re.findall(r"[a-z0-9]+", t.lower())


def sheets():
    """Reference stem -> drawing sheet number, from the README table (`9 (sheet 8)`)."""
    out = {}
    for line in (REFS / "README.md").read_text().splitlines():
        m = re.match(r"\|\s*(\S+)\.mmd\s*\|.*\(sheet (\d+)", line)
        if m:
            out[m.group(1)] = int(m.group(2))
    return out


def chart_in(md, fig, sheet=None):
    """The mermaid block of drawing sheet `sheet` (if known), else of the sheet that carries
    `[[FIG. fig]]`. `None` if neither is found."""
    if sheet:
        m = re.search(r"\[\[drawing sheet %d/\d+\]\]" % sheet, md)
        i, tag = (m.start(), m.group(0)) if m else (-1, "")
    else:
        tag = f"[[FIG. {fig}]]"
        i = md.find(tag)
    if i < 0:
        return None
    end = md.find("[[drawing sheet", i + len(tag))
    block = md[i : end if end > 0 else len(md)]
    m = re.search(r"```mermaid\n(.*?)```", block, re.S)
    return m.group(1) if m else ""


def match(ref, out):
    """One-to-one node matching, best pairs first, by word Jaccard plus 0.3 when both carry
    the same printed number; a pair needs 0.34. (Words alone hid arrows to boxes whose text
    OCR garbled; the number alone moved a wrongly numbered box onto another box.)"""
    pairs = []
    for r, (rn, rt) in ref.items():
        rw = set(words(rt))
        for o, (on, ot) in out.items():
            ow = set(words(ot))
            j = len(rw & ow) / len(rw | ow) if rw and ow else 0.0
            # The same letters with words glued or split (`CONTINUELOOP`): the same box (its
            # text still counts as not exact).
            if rw and "".join(words(rt)) == "".join(words(ot)):
                j = 1.0
            if rn and rn == on:
                j += 0.3
            if j >= 0.34:
                pairs.append((j, r, o))
    m, used = {}, set()
    for j, r, o in sorted(pairs, reverse=True):
        if r not in m and o not in used:
            m[r] = o
            used.add(o)
    return m


def junctions(src):
    """Ids of bus nodes (`id(("…"))`)."""
    return set(re.findall(r'^\s*([A-Za-z_]\w*)\(\("', src, re.M))


def expand_buses(nodes, edges, buses):
    """Bus nodes replaced by plain lines between every two boxes on the same bus (buses
    joined to each other count as one): a bus has no text to match, what it joins counts."""
    if not buses:
        return nodes, edges
    parent = {b: b for b in buses}
    def root(b):
        while parent[b] != b:
            b = parent[b]
        return b
    for a, b, _, _ in edges:
        if a in buses and b in buses:
            parent[root(a)] = root(b)
    members = {}
    kept = []
    for a, b, lab, d in edges:
        if a in buses and b in buses:
            continue
        if a in buses or b in buses:
            bus, box = (a, b) if a in buses else (b, a)
            members.setdefault(root(bus), set()).add(box)
        else:
            kept.append((a, b, lab, d))
    for boxes in members.values():
        boxes = sorted(boxes)
        for i, x in enumerate(boxes):
            for y in boxes[i + 1:]:
                kept.append((x, y, "", False))
    return {k: v for k, v in nodes.items() if k not in buses}, kept


def score(ref_src, out_src):
    rn, re_ = expand_buses(*parse(ref_src), junctions(ref_src))
    on, oe = expand_buses(*parse(out_src or ""), junctions(out_src or ""))
    m = match(rn, on)
    s = {"boxes": (len(m), len(rn)), "extra": len(on) - len(m)}
    numbered = [r for r in m if rn[r][0]]
    s["number"] = (sum(1 for r in numbered if on[m[r]][0] == rn[r][0]), len(numbered))
    s["text"] = (sum(1 for r in m if words(on[m[r]][1]) == words(rn[r][1])), len(m))
    inv = {o: r for r, o in m.items()}
    ref_e = {(a, b): lab for a, b, lab, _ in re_}
    out_e = {}
    for a, b, lab, _ in oe:
        if a in inv and b in inv:
            out_e[(inv[a], inv[b])] = lab
    # A plain line (no arrowhead) in the reference matches okra's line either way.
    plain = {(a, b) for a, b, _, d in re_ if not d}
    hit = {e for e in ref_e if e in out_e or (e in plain and (e[1], e[0]) in out_e)}
    s["arrows"] = (len(hit), len(out_e), len(ref_e))
    labelled = [e for e, lab in ref_e.items() if lab]
    s["labels"] = (sum(1 for e in labelled if e in out_e and out_e[e].lower() == ref_e[e].lower()), len(labelled))
    # Per element (owner): boxes, lines whatever their direction, the direction of the
    # lines found (arrowheads), labels; each as (hits, okra's count, the reference's count).
    ref_u = {frozenset(e) for e in ref_e if e[0] != e[1]}
    out_u = {frozenset(e) for e in out_e if e[0] != e[1]}
    lines_hit = ref_u & out_u
    directed = {(inv[a], inv[b]) for a, b, _, d in oe if d and a in inv and b in inv}
    # Direction: only the reference's arrows (plain lines have none).
    arrowed = [(a, b) for a, b, _, d in re_ if d]
    dir_ok = sum(1 for e in arrowed if frozenset(e) in lines_hit and e in directed)
    dir_n = sum(1 for e in arrowed if frozenset(e) in lines_hit
                and (e in directed or (e[1], e[0]) in directed))
    # okra's labelled arrows between matched boxes (the right ones are among them).
    out_lab = [e for e, lab in out_e.items() if lab]
    lab_ok = sum(1 for e in labelled if e in out_e and (out_e[e] or "").lower() == ref_e[e].lower())
    s["elements"] = {
        "boxes": (len(m), len(on), len(rn)),
        "lines": (len(lines_hit), len(out_u), len(ref_u)),
        "direction": (dir_ok, dir_n, dir_n),
        "labels": (lab_ok, len(out_lab), len(labelled)),
    }
    s["right"] = (
        s["boxes"][0] == s["boxes"][1]
        and s["extra"] == 0
        and s["number"][0] == s["number"][1]
        and s["text"][0] == s["text"][1]
        and len(hit) == len(ref_e) == len(oe)
        and s["labels"][0] == s["labels"][1]
    )
    return s, rn, on, m


def causes(ref_src, out_src, s, rn, on, m, tally, stem):
    """Adds this chart's failures to `tally[measure][cause]` = [count, {chart: count}]."""
    def add(measure, cause, n=1):
        if n:
            c = tally.setdefault(measure, {}).setdefault(cause, [0, {}])
            c[0] += n
            c[1][stem] = c[1].get(stem, 0) + n
    _, re_ = expand_buses(*parse(ref_src), junctions(ref_src))
    _, oe = expand_buses(*parse(out_src or ""), junctions(out_src or ""))
    inv = {o: r for r, o in m.items()}
    free = [o for o in on if o not in inv]
    ref_numbers = {num for num, _ in rn.values() if num}
    for r, (num, t) in rn.items():
        o = m.get(r)
        if o is None:
            rw = set(words(t))
            near = any(set(words(on[x][1])) & rw or (num and on[x][0] == num) for x in free)
            add("boxes", "no chart on the sheet" if not out_src else
                "found, text too garbled to match" if near else "not found")
            continue
        onum, ot = on[o]
        if num and onum != num:
            add("number", "number missing" if not onum else
                "a neighbour's number" if onum in ref_numbers else "misread number")
        rw, ow = words(t), words(ot)
        if rw != ow:
            add("text", "words missing" if set(ow) < set(rw) else
                "extra words" if set(rw) < set(ow) else "words misread")
    out_e = {}
    for a, b, lab, _ in oe:
        if a in inv and b in inv:
            out_e[(inv[a], inv[b])] = lab
    for a, b, lab, d in re_:
        e = (a, b)
        # A line without direction in the reference (plain, two-way) is found either way.
        if not d and (b, a) in out_e:
            continue
        if e not in out_e:
            add("arrow recall", "box at an end missing" if a not in m or b not in m else
                "reversed" if (b, a) in out_e else "no line between found boxes")
        if lab:
            if e not in out_e:
                add("labels", "arrow missing or reversed")
            elif not out_e[e]:
                add("labels", "label not found")
            elif out_e[e].lower() != lab.lower():
                add("labels", "wrong label")
    ref_e = {(a, b) for a, b, _, _ in re_}
    plain = {(b, a) for a, b, _, d in re_ if not d}
    for e in out_e:
        if e not in ref_e and e not in plain:
            add("arrow precision", "reversed" if (e[1], e[0]) in ref_e else "arrow not in the drawing")


def print_causes(tally, tot):
    # Each measure's total, for points.
    a = tot["arrows"]
    totals = {"boxes": tot["boxes"][1], "number": tot["number"][1], "text": tot["text"][1],
              "arrow recall": a[2], "arrow precision": a[1], "labels": tot["labels"][1]}
    rows = []
    for measure, cs in tally.items():
        for cause, (n, charts) in cs.items():
            worst = sorted(charts.items(), key=lambda x: -x[1])[:2]
            rows.append((100 * n / max(1, totals[measure]), measure, cause, n,
                         ", ".join(f"{c} {k}" for c, k in worst)))
    print("\nfailure table: points lost per cause, largest first")
    print(f"{'points':>7}  {'measure':16} {'cause':34} {'n':>4}  charts losing most")
    for pts, measure, cause, n, worst in sorted(rows, reverse=True):
        print(f"{pts:7.1f}  {measure:16} {cause:34} {n:>4}  {worst}")


def pct(a, b):
    return f"{100 * a / b:5.1f}%" if b else "   — "


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("-")]
    verbose = "-v" in sys.argv
    tally = {} if "--causes" in sys.argv else None
    out_dir = pathlib.Path(args[0] if args else "tests/derived/regress/baseline")
    tot = {"boxes": [0, 0], "extra": 0, "number": [0, 0], "text": [0, 0], "arrows": [0, 0, 0], "labels": [0, 0], "right": [0, 0]}
    print(f"{'chart':24} {'boxes':>7} {'extra':>5} {'number':>7} {'text':>7} {'arrow P':>8} {'arrow R':>8} {'labels':>7}  right")
    sheet_of = sheets()
    for ref in sorted(REFS.glob("*.mmd")):
        doc, fig = ref.stem.rsplit("-fig", 1)
        if not (out_dir / OUTPUT[doc]).exists():
            continue  # a partial run (the chart bench on some documents)
        md = (out_dir / OUTPUT[doc]).read_text()
        out = chart_in(md, fig.upper(), sheet_of.get(ref.stem))
        s, rn, on, m = score(ref.read_text(), out)
        if tally is not None:
            causes(ref.read_text(), out, s, rn, on, m, tally, ref.stem)
        a = s["arrows"]
        print(
            f"{ref.stem:24} {s['boxes'][0]:>3}/{s['boxes'][1]:<3} {s['extra']:>5} {pct(*s['number']):>7} {pct(*s['text']):>7}"
            f" {pct(a[0], a[1]):>8} {pct(a[0], a[2]):>8} {pct(*s['labels']):>7}  {'yes' if s['right'] else 'no'}"
            + ("" if out else "   (no chart)" if out is not None else "   (sheet not found)")
        )
        if verbose:
            for r, (num, t) in rn.items():
                o = m.get(r)
                got = f"{on[o][0]}: {on[o][1]}" if o else "—"
                if not o or on[o][0] != num or words(on[o][1]) != words(t):
                    print(f"      {num}: {t}\n   -> {got}")
        for k, v in s["elements"].items():
            acc = tot.setdefault("elements", {}).setdefault(k, [0, 0, 0])
            for i in range(3):
                acc[i] += v[i]
        for k in ("boxes", "number", "text", "labels"):
            tot[k][0] += s[k][0]
            tot[k][1] += s[k][1]
        tot["extra"] += s["extra"]
        for i in range(3):
            tot["arrows"][i] += a[i]
        tot["right"][0] += s["right"]
        tot["right"][1] += 1
    a = tot["arrows"]
    print(
        f"{'TOTAL':24} {pct(*tot['boxes']):>7} {tot['extra']:>5} {pct(*tot['number']):>7} {pct(*tot['text']):>7}"
        f" {pct(a[0], a[1]):>8} {pct(a[0], a[2]):>8} {pct(*tot['labels']):>7}  {tot['right'][0]}/{tot['right'][1]}"
    )
    el = tot["elements"]
    print("\nper element      precision   recall")
    for k in ("boxes", "lines", "direction", "labels"):
        h, o, r = el[k]
        print(f"  {k:12} {pct(h, o):>11} {pct(h, r):>8}   ({h} right; okra {o}, reference {r})")
    if tally is not None:
        print_causes(tally, tot)


if __name__ == "__main__":
    main()
