#!/usr/bin/env python3
"""What okra is tested on (docs/TESTING.md): for each regression suite, its documents and pages
by office, kind, scan or born-digital, language and era, from the corpus (tests/corpus, local:
it is not published) and the suite's last outputs. Prints Markdown; scripts/release_data.sh
saves it with each minor release.

Usage: python3 -I scripts/corpus_stats.py
"""
import re
from collections import Counter, defaultdict
from pathlib import Path

CORPUS = Path("tests/corpus")
SUITES = [  # name, corpus files, outputs, how a corpus path names its output
    ("Regression (`scripts/regress.sh`, before every commit)", "regress", Path("tests/derived/regress/baseline")),
    ("Extended regression (`scripts/regress_ext.sh`, for key decisions)", "extended", Path("tests/derived/regress-ext/baseline")),
]
OFFICES = ["EP", "WO", "US", "CN", "JP", "KR", "DE", "FR", "GB", "TW", "HK"]
OTHER = set()  # the codes of the offices counted as "other"
CJK = {"chi_sim": "Chinese", "chi_tra": "Chinese", "jpn": "Japanese", "kor": "Korean"}
LANG = {"eng": "English", "deu": "German", "fra": "French", **CJK}


def corpus_files(which):
    for f in sorted(CORPUS.rglob("*.pdf")):
        rel = f.relative_to(CORPUS).as_posix()
        if ".ORIG" in f.name:
            continue
        top = rel.split("/")[0]
        if which == "extended" and top == "extended":
            yield f, rel
        elif which == "regress" and top not in ("extended", "charts", "reviews"):
            yield f, rel


def output_stem(which, rel):
    if which == "extended":
        rel = rel.removeprefix("extended/")
    return re.sub(r"[/ ]", "_", rel).removesuffix(".pdf")


def office(rel):
    parts = rel.split("/")
    if "npl" in parts:
        return "Non-patent literature"
    name = parts[-1].upper()
    m = re.match(r"(EP|WO|US|CN|JP|KR|DE|FR|GB|TW|HK)[ _-]?[A-Z]?\d", name)
    if m:
        return m[1]
    if which_folder := next((p.upper() for p in parts[:-1] if p.upper() in OFFICES), None):
        return which_folder
    # EP register documents (file wrappers: folders named by the application number), EDREX
    # texts and pamphlets of EP applications.
    if any(re.fullmatch(r"(EP)?\d{8}", p) for p in parts) or parts[0] in ("edrex", "dither", "ep", "espacenet"):
        return "EP"
    # Offices with a few documents each, in folders named by their code (at/, au/ …): one row,
    # naming them.
    if len(parts) > 1 and re.fullmatch(r"[a-z]{2}", parts[-2]):
        OTHER.add(parts[-2].upper())
    return "other"


def kind(rel):
    name = rel.split("/")[-1]
    if "/npl/" in "/" + rel:
        return "non-patent literature"
    if re.search(r"\d{4}-\d{2}-\d{2}[-_]", name) or "EDREX" in name:
        return "register document"
    return "patent publication"


def year(rel, text):
    """The publication year: a register document's date in its name, else the first date of
    the front page's date fields (INID 43, 45, 22), else the first plausible year on it."""
    m = re.search(r"((?:19|20)\d\d)-\d\d-\d\d", rel.split("/")[-1])
    if m:
        return int(m[1])
    front = text[:6000]
    for code in ("45", "43", "22"):
        m = re.search(r"\[\[INID " + code + r"\]\].{0,120}?((?:19|20)\d\d)", front, re.S)
        if m:
            return int(m[1])
    years = [int(y) for y in re.findall(r"\b((?:19[5-9]|20[0-2])\d)\b", front)]
    return max(years) if years else None


def era(y):
    if y is None:
        return "unknown"
    if y < 1980:
        return "before 1980"
    if y < 2000:
        return "1980–1999"
    if y < 2011:
        return "2000–2010"
    return "2011 and later"


def table(title, counter, docs_pages, order=None):
    keys = order or [k for k, _ in counter.most_common()]
    out = [f"| {title} | Documents | Pages |", "|---|---|---|"]
    for k in keys:
        if counter[k]:
            label = f"other ({', '.join(sorted(OTHER))})" if k == "other" and OTHER else k
            out.append(f"| {label} | {counter[k]} | {docs_pages[k]:,} |")
    total_docs = sum(counter[k] for k in keys)
    total_pages = sum(docs_pages[k] for k in keys)
    out.append(f"| **Total** | **{total_docs}** | **{total_pages:,}** |")
    return out


def held_out():
    """The extended regression's held-out documents (scripts/regress_ext.sh's manifest)."""
    m = Path("tests/derived/regress-ext/manifest.tsv")
    if not m.exists():
        return set()
    rows = [l.split("\t") for l in m.read_text().splitlines()[1:]]
    return {"extended/" + r[0] for r in rows if len(r) > 3 and r[3] == "yes"}


def suite(name, which, outputs):
    docs = []
    held_paths = held_out()
    for f, rel in corpus_files(which):
        stem = output_stem(which, rel)
        err = outputs / (stem + ".pdf.err")
        txt = outputs / (stem + ".txt")
        if not err.exists():
            continue
        first = err.read_text(errors="ignore").splitlines()[:1]
        m = re.search(r"(\d+) pages \((\d+) OCR'd, (\d+) born-digital\)", first[0] if first else "")
        if not m:
            continue
        lang = re.search(r"language ([a-z_]+)", first[0])
        text = txt.read_text(errors="ignore") if txt.exists() else ""
        docs.append({
            "office": office(rel), "kind": kind(rel), "pages": int(m[1]), "ocr": int(m[2]),
            "digital": int(m[3]), "lang": LANG.get(lang[1], lang[1]) if lang else "?",
            "era": era(year(rel, text)) if kind(rel) != "non-patent literature" else "–",
            "heldout": rel in held_paths,
        })
    if not docs:
        return [f"### {name}\n", "(no outputs found)"]
    pages = sum(d["pages"] for d in docs)
    ocr = sum(d["ocr"] for d in docs)
    scanned = sum(1 for d in docs if d["digital"] == 0)
    digital = sum(1 for d in docs if d["ocr"] == 0)
    out = [f"### {name}\n",
           f"{len(docs)} documents, {pages:,} pages: {ocr:,} pages scanned (OCR'd), {pages - ocr:,} "
           f"born-digital (text taken from the PDF). {scanned} documents entirely scanned, {digital} "
           f"entirely born-digital, {len(docs) - scanned - digital} mixed."]
    held = [d for d in docs if d["heldout"]]
    if held:
        out[-1] += (f" Held out: {len(held)} documents ({sum(d['pages'] for d in held):,} pages), never "
                    "used to tune okra's rules, only to measure them.")
    out.append("")
    for title, key, order in [("Office", "office", None), ("Kind", "kind", None), ("Language (as okra detected it)", "lang", None),
                              ("Era (year published; a register document's date)", "era", ["before 1980", "1980–1999", "2000–2010", "2011 and later", "unknown", "–"])]:
        c, p = Counter(), defaultdict(int)
        for d in docs:
            c[d[key]] += 1
            p[d[key]] += d["pages"]
        out += table(title, c, p, order) + [""]
    return out


def main():
    print("<!-- generated by scripts/corpus_stats.py -->\n")
    for name, which, outputs in SUITES:
        print("\n".join(suite(name, which, outputs)))


if __name__ == "__main__":
    main()
