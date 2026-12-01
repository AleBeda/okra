"""Pepper noise for scripts/degrade.sh: a PBM mask (black = speck) of single pixels at
random positions, one per N characters of a typical patent page (5,000 characters), at
any resolution. Seeded, so runs repeat.
Usage: python3 -I scripts/pepper.py WIDTH HEIGHT N OUT.pbm"""
import random
import sys

CHARACTERS = 5000
w, h, per, out = int(sys.argv[1]), int(sys.argv[2]), float(sys.argv[3]), sys.argv[4]
row = (w + 7) // 8
bits = bytearray(row * h)
rnd = random.Random(7)
for _ in range(round(CHARACTERS / per)):
    x, y = rnd.randrange(w), rnd.randrange(h)
    bits[y * row + x // 8] |= 0x80 >> (x % 8)
with open(out, "wb") as f:
    f.write(b"P4\n%d %d\n" % (w, h))
    f.write(bits)
