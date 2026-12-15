#!/usr/bin/env python3
"""Figures for the docs that report results (docs/PERFORMANCE.md, docs/heuristics/*_HEURISTICS.md,
docs/SHOWCASE.md), from one run of scripts/regress.sh: the corpus, speed by page type, claims
found against the owner's counts, okra's numbering check, how often each marker is written, the
tables against the EPO's XML (scripts/table_eval.py) and the flowcharts against their references
(scripts/flowchart_score.py). Prints Markdown; scripts/release_data.sh saves it per release.

Usage: python3 -I scripts/release_stats.py RUN_DIR REGRESS_LOG
  RUN_DIR      the outputs of a regression run (tests/derived/regress/current or baseline)
  REGRESS_LOG  what scripts/regress.sh printed for that run (its per-file lines)
"""
import re
import subprocess
import sys
from collections import Counter
from pathlib import Path

CJK = {"chi_sim", "chi_tra", "jpn", "kor"}
# The EPO's XML of two B1 publications whose tables are the yardstick (ADR-0143).
TABLE_XML = [
    "tests/corpus/espacenet/EP90309597NWB1/EP90309597NWB1.xml",
    "tests/corpus/espacenet/EP89908987NWB1/EP89908987NWB1.xml",
    "tests/corpus/espacenet/EP10075154NWB1/EP10075154NWB1.xml",
    "tests/corpus/espacenet/EP93120283NWB1/EP93120283NWB1.xml",
    "tests/corpus/espacenet/EP95929591NWB1/EP95929591NWB1.xml",
    "tests/corpus/espacenet/EP95931822NWB1/EP95931822NWB1.xml",
    "tests/corpus/espacenet/EP97905191NWB1/EP97905191NWB1.xml",
    "tests/corpus/espacenet/EP97930274NWB2/EP97930274NWB2.xml",
    "tests/corpus/espacenet/EP98117605NWB1/EP98117605NWB1.xml",
    "tests/corpus/espacenet/EP10767165NWB1/EP10767165NWB1.xml",
    "tests/corpus/espacenet/EP16702586NWB1/EP16702586NWB1.xml",
]
MARKERS = [
    ("tables", r"\[\[table\]\]"),
    ("HTML tables", r"\[\[table\]\]\s*<table>"),
    ("INID fields", r"\[\[INID \d+\]\]"),
    ("claims", r"\[\[claim \d+\]\]"),
    ("claim trees", r"\[\[claim tree\]\]"),
    ("drawing sheets", r"\[\[drawing sheet "),
    ("figures", r"\[\[FIG\. "),
    ("formulas", r"\[\[formula"),
    ("Mermaid charts", r"```mermaid"),
    ("code blocks", r"\[\[code\]\]"),
    ("footnotes", r"\[\[footnote\]\]"),
    ("embodiments", r"\[\[embodiment \d+\]\]"),
]


def runs(run_dir):
    """Per file: pages, OCR'd pages, born-digital pages, seconds, language, check lines."""
    out = {}
    for err in sorted(run_dir.glob("*.pdf.err")):
        lines = err.read_text(errors="ignore").splitlines()
        m = re.search(r"(\d+) pages \((\d+) OCR'd, (\d+) born-digital\) in ([\d.]+) s", lines[0] if lines else "")
        if not m:
            continue
        lang = re.search(r"language ([a-z_]+)", lines[0])
        out[err.name[: -len(".pdf.err")]] = {
            "pages": int(m[1]),
            "ocr": int(m[2]),
            "digital": int(m[3]),
            "secs": float(m[4]),
            "lang": lang[1] if lang else "?",
            "check": [l.strip() for l in lines if l.strip().startswith("check the text")],
        }
    return out


def speed(files):
    """Pages per second for files of one kind only (all born-digital, all OCR'd Latin, all
    OCR'd CJK): mixed files are left out."""
    kinds = {"Born-digital pages": [], "Scanned pages, Latin script": [], "Scanned pages, CJK": []}
    for f in files.values():
        if f["ocr"] == 0:
            kinds["Born-digital pages"].append(f)
        elif f["digital"] == 0:
            key = "Scanned pages, CJK" if f["lang"] in CJK else "Scanned pages, Latin script"
            kinds[key].append(f)
    rows = ["| Page type | Files | Pages | Pages per second |", "|---|---|---|---|"]
    for k, fs in kinds.items():
        pages = sum(f["pages"] for f in fs)
        secs = sum(f["secs"] for f in fs)
        rate = f"{pages / secs:.1f}" if secs else "–"
        rows.append(f"| {k} | {len(fs)} | {pages} | {rate} |")
    return rows


def claims(log):
    """Documents and claims found exactly, from the regression log's `claims found/expected`."""
    docs = exact = found = want = 0
    wrong = []
    for line in log.splitlines():
        m = re.search(r"claims (\d+)/(\d+)(!?)", line)
        if not m:
            continue
        docs += 1
        f, w = int(m[1]), int(m[2])
        found += min(f, w)
        want += w
        if f == w and not m[3]:
            exact += 1
        else:
            wrong.append(re.sub(r"^\S+\s+\d+ pages\s+\d+ s\s+", "", line.strip()))
    return docs, exact, found, want, wrong


def markers(run_dir):
    counts, files = Counter(), Counter()
    for txt in run_dir.glob("*.txt"):
        t = txt.read_text(errors="ignore")
        for name, pat in MARKERS:
            n = len(re.findall(pat, t))
            counts[name] += n
            files[name] += n > 0
    return counts, files


def table_eval(run_dir):
    args = []
    for xml in TABLE_XML:
        md = run_dir / (str(Path(xml).with_suffix("")).replace("tests/corpus/", "").replace("/", "_") + ".md")
        if Path(xml).exists() and md.exists():
            args += [xml, str(md)]
    if not args:
        return ["(the EPO's XML or okra's Markdown not found)"]
    r = subprocess.run([sys.executable, "-I", "scripts/table_eval.py", *args], capture_output=True, text=True)
    return [l for l in r.stdout.splitlines() if "cells right" in l]


def flowcharts(run_dir):
    r = subprocess.run(
        [sys.executable, "-I", "scripts/flowchart_score.py", str(run_dir)], capture_output=True, text=True
    )
    lines = r.stdout.strip().splitlines()
    return lines[-6:] if lines else ["(no output: " + r.stderr.strip()[:200] + ")"]


def main():
    run_dir, log = Path(sys.argv[1]), Path(sys.argv[2]).read_text(errors="ignore")
    files = runs(run_dir)
    pages = sum(f["pages"] for f in files.values())
    ocr = sum(f["ocr"] for f in files.values())
    secs = sum(f["secs"] for f in files.values())
    langs = Counter(f["lang"] for f in files.values())
    print("## Corpus (scripts/regress.sh)\n")
    print(f"{len(files)} documents, {pages} pages ({ocr} OCR'd, {pages - ocr} born-digital), "
          f"{secs / 60:.0f} minutes of processing in total.")
    print("Languages: " + ", ".join(f"{k} {v}" for k, v in langs.most_common()) + ".\n")
    print("## Speed (PERFORMANCE.md, Speed)\n")
    print("\n".join(speed(files)) + "\n")
    docs, exact, found, want, wrong = claims(log)
    print("## Claims (PERFORMANCE.md, Claims; NUMBERING_HEURISTICS.md)\n")
    print("| Documents | Claims | Found exactly |\n|---|---|---|")
    print(f"| {docs} | {want} | {exact} of {docs} documents, {found} of {want} claims |")
    if wrong:
        print("\nNot exact: " + ", ".join(wrong))
    flagged = {k: v["check"] for k, v in files.items() if v["check"]}
    print(f"\n## Numbering check (NUMBERING_HEURISTICS.md)\n\n{len(flagged)} of {len(files)} files flagged:\n")
    for k, c in sorted(flagged.items()):
        print(f"- {k}: " + "; ".join(x.removeprefix("check the text: ") for x in c)[:300])
    counts, with_ = markers(run_dir)
    print("\n## Markers written (MARKERS.md; the heuristics pages)\n")
    print("| Marker | Count | Files |\n|---|---|---|")
    for name, _ in MARKERS:
        print(f"| {name} | {counts[name]} | {with_[name]} |")
    print("\n## Tables against the EPO's XML (TABLE_HEURISTICS.md; scripts/table_eval.py)\n")
    print("\n".join(f"- {l}" for l in table_eval(run_dir)))
    print("\n## Flowcharts against the references (FLOWCHART_HEURISTICS.md; scripts/flowchart_score.py)\n")
    print("```\n" + "\n".join(flowcharts(run_dir)) + "\n```")


if __name__ == "__main__":
    main()
