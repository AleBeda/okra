#!/usr/bin/env python3
"""Waterfall charts for the heuristics pages (PLAN 19 b): one SVG per data file.

    scripts/waterfall.py docs/heuristics/charts/data/*.json

writes each `NAME.json` as `docs/heuristics/charts/NAME.svg`. A data file:

    {"title": "...", "subtitle": "...",
     "start": {"label": "0.7.4 (before the flowchart plan)", "value": 57.5},
     "steps": [{"label": "#22 straight-line mask", "value": 61.5},
               {"label": "scorer: glued words matched", "value": 72.2, "scorer": true}],
     "end": "now"}

Each step gives the measure after it (as measured, not a difference): the bar runs from
the value before to it, blue for a heuristic, grey for a fix to the scorer, red for a loss.
Only measured steps belong here; redraw at each minor release with the new measures.
"""

import json
import sys
from pathlib import Path

WIDTH, LEFT, RIGHT, TOP, ROW = 900, 330.0, 840.0, 75, 30
INK, MUTED, GRID = "#191919", "#666666", "#ececec"
TOTAL, GAIN, LOSS, SCORER, LINK = "#5c5c5c", "#257de0", "#d0453b", "#b8b8b8", "#9c9c9c"


def esc(t):
    return t.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def fmt(v, digits):
    return f"{v:.{digits}f}"


def chart(d):
    scale = (RIGHT - LEFT) / 100.0
    x = lambda v: LEFT + v * scale
    rows = [("total", d["start"]["label"], d["start"]["value"], None)]
    prev = d["start"]["value"]
    for s in d["steps"]:
        kind = "scorer" if s.get("scorer") else ("gain" if s["value"] >= prev else "loss")
        rows.append((kind, s["label"], s["value"], prev))
        prev = s["value"]
    rows.append(("total", d.get("end", "now"), prev, None))
    # Whole numbers if every measure is one, else one decimal.
    values = [d["start"]["value"]] + [s["value"] for s in d["steps"]]
    digits = 0 if all(float(v).is_integer() for v in values) else 1
    height = TOP + ROW * len(rows) + 45
    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{height}" '
        f'viewBox="0 0 {WIDTH} {height}" font-family="-apple-system, Segoe UI, Helvetica, Arial, sans-serif">',
        f'<rect width="{WIDTH}" height="{height}" fill="#ffffff"/>',
        f'<text x="20" y="28" font-size="17" font-weight="600" fill="{INK}">{esc(d["title"])}</text>',
        f'<text x="20" y="50" font-size="12.5" fill="{MUTED}">{esc(d["subtitle"])}</text>',
    ]
    bottom = TOP + ROW * len(rows) - 5
    for p in range(0, 101, 20):
        out.append(f'<line x1="{x(p):.1f}" y1="64" x2="{x(p):.1f}" y2="{bottom}" stroke="{GRID}" stroke-width="1"/>')
        out.append(f'<text x="{x(p):.1f}" y="{bottom + 18}" font-size="11.5" fill="{MUTED}" text-anchor="middle">{p} %</text>')
    for i, (kind, label, value, before) in enumerate(rows):
        y = TOP + ROW * i
        out.append(f'<text x="{LEFT - 10:.0f}" y="{y + 14}" font-size="12.5" fill="{INK}" text-anchor="end">{esc(label)}</text>')
        if kind == "total":
            a, b, color, note = 0.0, value, TOTAL, f"{fmt(value, digits)} %"
        else:
            a, b = sorted((before, value))
            color = {"gain": GAIN, "loss": LOSS, "scorer": SCORER}[kind]
            delta = value - before
            note = f"{'+' if delta >= 0 else '−'}{fmt(abs(delta), digits)}"
        w = max((b - a) * scale, 1.0)
        out.append(f'<rect x="{x(a):.1f}" y="{y}" width="{w:.1f}" height="20" rx="3" fill="{color}"/>')
        if i + 2 < len(rows):
            out.append(f'<line x1="{x(value):.1f}" y1="{y + 20}" x2="{x(value):.1f}" y2="{y + ROW}" stroke="{LINK}" stroke-width="1"/>')
        out.append(f'<text x="{x(b) + 6:.1f}" y="{y + 14}" font-size="12" fill="{INK}">{note}</text>')
    out.append("</svg>")
    return "\n".join(out) + "\n"


def main(paths):
    for p in map(Path, paths):
        d = json.loads(p.read_text(encoding="utf-8"))
        target = p.parent.parent / (p.stem + ".svg")
        target.write_text(chart(d), encoding="utf-8")
        print(target)


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    main(sys.argv[1:])
