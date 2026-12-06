"""Charts for docs/PERFORMANCE.md from a scripts/degrade.sh run: small multiples of OCR
accuracy (word F1) per language as each artefact gets stronger, one SVG (light and dark
via prefers-color-scheme), plus a Markdown table of the same numbers.

Usage: python3 -I scripts/performance_charts.py tests/derived/degrade/<run>/scores.tsv
Writes docs/perf/degradation.svg and prints the table (Markdown) to stdout."""
import csv
import sys
from pathlib import Path

LANGS = [  # (code, label, light colour, dark colour, marker)
    ("eng", "English", "#257de0", "#338ced", "circle"),
    ("deu", "German", "#f47230", "#e76624", "square"),
    ("fra", "French", "#008a17", "#0aac23", "ring"),
    ("chi_sim", "Chinese (simpl.)", "#00b894", "#00a888", "diamond"),
    ("jpn", "Japanese", "#f2a600", "#d28e05", "triangle"),
    ("kor", "Korean", "#ee7fac", "#e24d8b", "cross"),
]
PANELS = [  # (title, artefact, [(level, x label)]); level "clean" is the clean copy
    ("Skew", "skew", [("clean", "0°"), ("1", "1°"), ("2", "2°"), ("4", "4°")]),
    ("Resolution", "dpi", [("clean", "300"), ("200", "200"), ("150", "150"), ("120", "120")]),
    ("Noise, 300 dpi", "noise", [("clean", "none"), ("20", "1/20"), ("5", "1/5"), ("1", "1/1")]),
    ("Noise, 150 dpi", "noise150", [("clean", "none"), ("20", "1/20"), ("5", "1/5"), ("1", "1/1")]),
    ("Noise, 120 dpi", "noise120", [("clean", "none"), ("20", "1/20"), ("5", "1/5"), ("1", "1/1")]),
    ("Dust and scratches, 300 dpi", "dirt",
     [("clean", "none"), ("1", "light"), ("2", "medium"), ("3", "heavy")]),
    ("Dust and scratches, 150 dpi", "dirt150",
     [("clean", "none"), ("1", "light"), ("2", "medium"), ("3", "heavy")]),
    ("Distortion", "distortion", [("clean", "none"), ("1", "mild"), ("2", "strong")]),
    ("JPEG quality", "jpeg", [("clean", "none"), ("30", "30"), ("15", "15")]),
    ("Fax (1-bit, 200 dpi)", "fax", [("clean", "clean"), ("200", "fax")]),
]
Y0, Y1 = 0.5, 1.0
PW, PH = 230, 170  # panel plot area
ML, MT, GAPX, GAPY = 46, 40, 34, 70
COLS = 4


def load(path):
    scores = {}
    for row in csv.DictReader(open(path), delimiter="\t"):
        f1 = float(row["f1"].replace("F1", "") or 0)
        scores[(row["lang"], row["artefact"], row["level"])] = f1
    return scores


def value(scores, lang, artefact, level):
    if level == "clean":
        return scores.get((lang, "clean", "0"))
    return scores.get((lang, artefact, level))


def marker(kind, x, y, cls):
    r = 4.5
    if kind == "circle":
        return f'<circle class="{cls}" cx="{x:.1f}" cy="{y:.1f}" r="{r}"/>'
    if kind == "square":
        return f'<rect class="{cls}" x="{x-r:.1f}" y="{y-r:.1f}" width="{2*r}" height="{2*r}" rx="1"/>'
    if kind == "diamond":
        return f'<path class="{cls}" d="M{x:.1f},{y-r-1:.1f} L{x+r+1:.1f},{y:.1f} L{x:.1f},{y+r+1:.1f} L{x-r-1:.1f},{y:.1f} Z"/>'
    if kind == "ring":
        return f'<circle class="{cls} o" cx="{x:.1f}" cy="{y:.1f}" r="{r}"/>'
    if kind == "triangle":
        return f'<path class="{cls}" d="M{x:.1f},{y-r-1:.1f} L{x+r+1:.1f},{y+r:.1f} L{x-r-1:.1f},{y+r:.1f} Z"/>'
    return (f'<path class="{cls} x" d="M{x-r:.1f},{y-r:.1f} L{x+r:.1f},{y+r:.1f} '
            f'M{x+r:.1f},{y-r:.1f} L{x-r:.1f},{y+r:.1f}"/>')


def svg(scores):
    rows = (len(PANELS) + COLS - 1) // COLS
    width = ML + COLS * PW + (COLS - 1) * GAPX + 20
    height = 70 + rows * (PH + GAPY) + 10
    style = ["text{font-family:-apple-system,'Segoe UI',Helvetica,Arial,sans-serif;fill:#191919}",
             ".t{font-size:13px;font-weight:600}.s{font-size:11px;fill:#666666}",
             ".g{stroke:#e6e6e6;stroke-width:1}.a{stroke:#b3b3b3;stroke-width:1}",
             "rect.bg{fill:#ffffff}"]
    dark = ["text{fill:#efefef}", ".s{fill:#9c9c9c}", ".g{stroke:#2e2e2e}", ".a{stroke:#555555}",
            "rect.bg{fill:#191919}"]
    for i, (_, _, light, darkc, _) in enumerate(LANGS):
        style.append(f".l{i}{{stroke:{light};stroke-width:2;fill:none}}"
                     f".m{i}{{fill:{light};stroke:#ffffff;stroke-width:1.5}}"
                     f".m{i}.x{{stroke:{light};stroke-width:2.5}}"
                     f".m{i}.o{{fill:#ffffff;stroke:{light};stroke-width:2.5}}")
        dark.append(f".l{i}{{stroke:{darkc}}}.m{i}{{fill:{darkc};stroke:#191919}}.m{i}.x{{stroke:{darkc}}}"
                    f".m{i}.o{{fill:#191919;stroke:{darkc}}}")
    out = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
           f'viewBox="0 0 {width} {height}" role="img" aria-labelledby="title desc">',
           '<title id="title">okra OCR accuracy on degraded scans, per language</title>',
           '<desc id="desc">Word F1 against the original text for each artefact and level; '
           'the same numbers are in the table in docs/PERFORMANCE.md.</desc>',
           "<style>" + "".join(style) + "@media (prefers-color-scheme: dark){" + "".join(dark) + "}</style>",
           f'<rect class="bg" width="{width}" height="{height}"/>']
    # Legend, one row above the panels.
    lx = ML
    for i, (_, label, _, _, kind) in enumerate(LANGS):
        out.append(f'<line class="l{i}" x1="{lx}" y1="22" x2="{lx+22}" y2="22"/>')
        out.append(marker(kind, lx + 11, 22, f"m{i}"))
        out.append(f'<text class="s" x="{lx+30}" y="26">{label}</text>')
        lx += 44 + 7 * len(label) - (8 if "(" in label else 0)
    out.append(f'<text class="s" x="{width-20}" y="26" text-anchor="end">word F1 (1.0 = all words right)</text>')
    for p, (title, artefact, levels) in enumerate(PANELS):
        ox = ML + (p % COLS) * (PW + GAPX)
        oy = 70 + (p // COLS) * (PH + GAPY)
        out.append(f'<text class="t" x="{ox}" y="{oy-14}">{title}</text>')
        ys = lambda v: oy + PH - (max(Y0, min(Y1, v)) - Y0) / (Y1 - Y0) * PH
        for t in [0.5, 0.6, 0.7, 0.8, 0.9, 1.0]:
            y = ys(t)
            out.append(f'<line class="g" x1="{ox}" y1="{y:.1f}" x2="{ox+PW}" y2="{y:.1f}"/>')
            if p % COLS == 0:
                out.append(f'<text class="s" x="{ox-8}" y="{y+4:.1f}" text-anchor="end">{t:.1f}</text>')
        out.append(f'<line class="a" x1="{ox}" y1="{oy+PH}" x2="{ox+PW}" y2="{oy+PH}"/>')
        n = len(levels)
        xs = [ox + 14 + k * (PW - 28) / (n - 1) for k in range(n)]
        for k, (_, xl) in enumerate(levels):
            out.append(f'<text class="s" x="{xs[k]:.1f}" y="{oy+PH+16}" text-anchor="middle">{xl}</text>')
        for i, (code, label, _, _, kind) in enumerate(LANGS):
            pts = [(xs[k], value(scores, code, artefact, lv)) for k, (lv, _) in enumerate(levels)]
            pts = [(x, v) for x, v in pts if v is not None]
            if len(pts) >= 2:
                d = " ".join(f"{'M' if j == 0 else 'L'}{x:.1f},{ys(v):.1f}" for j, (x, v) in enumerate(pts))
                out.append(f'<path class="l{i}" d="{d}"/>')
            for x, v in pts:
                out.append(f"<g>{marker(kind, x, ys(v), f'm{i}')}<title>{label}, {title}: F1 {v:.3f}</title></g>")
    out.append("</svg>")
    return "\n".join(out)


def table(scores):
    lines = ["| Artefact | Level | " + " | ".join(l[1] for l in LANGS) + " |",
             "|---|---|" + "---|" * len(LANGS)]
    for title, artefact, levels in PANELS:
        for lv, xl in levels:
            if lv == "clean" and artefact != "skew":
                continue
            vals = [value(scores, c, artefact, lv) for c, *_ in LANGS]
            name = "clean" if lv == "clean" else title
            lines.append(f"| {name} | {'' if lv == 'clean' else xl} | "
                         + " | ".join("—" if v is None else f"{v:.3f}" for v in vals) + " |")
    return "\n".join(lines)


if __name__ == "__main__":
    scores = load(sys.argv[1])
    Path("docs/perf").mkdir(parents=True, exist_ok=True)
    Path("docs/perf/degradation.svg").write_text(svg(scores))
    print(table(scores))
