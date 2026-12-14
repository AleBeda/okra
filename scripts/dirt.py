"""Dust and scratches for scripts/degrade.sh (owner, 2026-12-01: real scans carry clumps of
varying size and thin curved streaks, not single pixels). Writes an ImageMagick draw file
(MVG) of dark shapes over a page: specks of a power-law size (many tiny, few large) with
irregular outlines, blotches (clusters of specks), fibres (short curved strands) and
scratches (long thin curves, some broken). Sizes are in millimetres, so the dirt is the
same on paper at any resolution. Seeded by level and page, so runs repeat.

Usage: python3 -I scripts/dirt.py WIDTH HEIGHT DPI LEVEL PAGE OUT.mvg
       LEVEL 1 light, 2 medium, 3 heavy (owner, 2026-12-06: the first heavy became medium;
       heavy has specks up to a letter's size, crossing the text); 4 local damage: a band of a
       few lines (15 mm) under heavy blotches and short scratches, the rest of the page clean
       (PLAN: the line-level re-read)"""
import math
import random
import sys

w, h, dpi, level, page, out = (
    int(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5]),
    sys.argv[6])
rnd = random.Random(1000 * level + page)
mm = dpi / 25.4  # pixels per millimetre

# Per level: specks, blotches, fibres, scratches per page; the largest speck and the
# scratches' width (mm).
SPECKS, BLOTCHES, FIBRES, SCRATCHES, BIGGEST, SCRATCH_W = {
    1: (60, 1, 2, 1, 0.6, 0.15),
    2: (1000, 12, 15, 8, 0.6, 0.15),
    3: (3000, 30, 40, 20, 1.2, 0.3),
    4: (0, 0, 0, 0, 1.2, 0.3),
}[level]

lines = ["stroke none"]


def grey():
    """A dark grey: dirt is rarely pure black."""
    return f"gray({rnd.randint(0, 35)}%)"


def size_mm(lo, hi, alpha=2.3):
    """A power-law size between lo and hi (mm): many small, few large."""
    u = rnd.random()
    a = 1 - alpha
    return (lo ** a + u * (hi ** a - lo ** a)) ** (1 / a)


def speck(x, y, r):
    """An irregular blob of radius about r (pixels) at (x, y)."""
    lines.append(f"fill {grey()}")
    if r < 1.2:
        lines.append(f"point {x:.1f},{y:.1f}" if r < 0.7 else
                     f"circle {x:.1f},{y:.1f} {x + r:.1f},{y:.1f}")
        return
    n = rnd.randint(5, 9)
    turn = rnd.uniform(0, 2 * math.pi)
    pts = []
    for k in range(n):
        a = turn + 2 * math.pi * k / n
        rr = r * rnd.uniform(0.55, 1.3)
        pts.append(f"{x + rr * math.cos(a):.1f},{y + rr * math.sin(a):.1f}")
    lines.append("polygon " + " ".join(pts))


def curve(length, width, broken):
    """A thin curve (cubic Bézier) of about `length` pixels."""
    x0, y0 = rnd.uniform(0, w), rnd.uniform(0, h)
    a = rnd.uniform(0, 2 * math.pi)
    x3, y3 = x0 + length * math.cos(a), y0 + length * math.sin(a)
    bend = length * 0.35
    c1 = (x0 + (x3 - x0) / 3 + rnd.uniform(-bend, bend), y0 + (y3 - y0) / 3 + rnd.uniform(-bend, bend))
    c2 = (x0 + 2 * (x3 - x0) / 3 + rnd.uniform(-bend, bend), y0 + 2 * (y3 - y0) / 3 + rnd.uniform(-bend, bend))
    lines.append("push graphic-context")
    lines.append(f"fill none stroke {grey()} stroke-width {max(width, 0.6):.2f} stroke-linecap round")
    if broken:
        dash, gap = rnd.uniform(3, 15) * mm, rnd.uniform(0.5, 4) * mm
        lines.append(f"stroke-dasharray {dash:.1f} {gap:.1f}")
    lines.append(f"path 'M {x0:.1f},{y0:.1f} C {c1[0]:.1f},{c1[1]:.1f} {c2[0]:.1f},{c2[1]:.1f} {x3:.1f},{y3:.1f}'")
    lines.append("pop graphic-context")


for _ in range(SPECKS):
    speck(rnd.uniform(0, w), rnd.uniform(0, h), size_mm(0.04, BIGGEST) * mm)
for _ in range(BLOTCHES):
    cx, cy, spread = rnd.uniform(0, w), rnd.uniform(0, h), rnd.uniform(0.5, 3) * mm
    for _ in range(rnd.randint(15, 60)):
        speck(rnd.gauss(cx, spread), rnd.gauss(cy, spread), size_mm(0.04, 0.35) * mm)
for _ in range(FIBRES):
    curve(rnd.uniform(2, 8) * mm, rnd.uniform(0.03, 0.08) * mm, False)
for _ in range(SCRATCHES):
    curve(rnd.uniform(10, 120) * mm, rnd.uniform(0.05, SCRATCH_W) * mm, rnd.random() < 0.5)

if level == 4:
    # One band across the text block, a few lines high: dense blotches and short scratches.
    top = rnd.uniform(0.3, 0.6) * h
    band = 15 * mm
    for _ in range(8):
        cx, cy = rnd.uniform(0.15 * w, 0.85 * w), rnd.uniform(top, top + band)
        for _ in range(rnd.randint(40, 90)):
            speck(rnd.gauss(cx, 4 * mm), rnd.gauss(cy, 1.5 * mm), size_mm(0.05, 0.5) * mm)
    for _ in range(6):
        x0, y0 = rnd.uniform(0.1 * w, 0.7 * w), rnd.uniform(top, top + band)
        x3, y3 = x0 + rnd.uniform(30, 90) * mm, y0 + rnd.uniform(-3, 3) * mm
        lines.append("push graphic-context")
        lines.append(f"fill none stroke {grey()} stroke-width {rnd.uniform(0.1, 0.3) * mm:.2f}")
        lines.append(f"path 'M {x0:.1f},{y0:.1f} L {x3:.1f},{y3:.1f}'")
        lines.append("pop graphic-context")

with open(out, "w") as f:
    f.write("\n".join(lines) + "\n")
