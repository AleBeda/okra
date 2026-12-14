# How okra is tested

okra's rules were developed and checked on a local corpus of patent documents and non-patent
literature. The corpus is not published: it holds documents chosen for the project, some of
them confidential, and literature under copyright. This page describes it instead, and says what
each suite checks. The figures are produced by `scripts/corpus_stats.py` and refreshed with
each minor release.

## The suites

- **Regression** (`scripts/regress.sh`), run before every commit: every document is processed
  and its text and Markdown are compared with the accepted outputs, line by line. It judges
  change, not correctness: each change is looked at and either fixed or accepted as the new
  baseline. Its documents were chosen for what they test: layouts, languages, offices, file
  wrappers of the EP Register, scans of every quality, chemistry, flowcharts, tables, and
  non-patent literature (papers, standards, datasheets, theses, books).
- **Extended regression** (`scripts/regress_ext.sh`), run for key decisions: a seeded random
  sample by office, kind and era, so that it is not biased towards the documents the rules were
  written for. About a third of it is **held out**: never used to tune a rule, only to measure.
- **Measurements against references:**
  - word accuracy on scans of known text: born-digital publications rendered to image-only PDFs,
    OCR'd, and compared with their own text, clean and with simulated scan artefacts (skew, low
    resolution, noise, dust and scratches, distortion, fax, JPEG; `scripts/degrade.sh`, results
    in [PERFORMANCE.md](PERFORMANCE.md));
  - claims found, against the true count of 25 documents counted by hand;
  - tables, against the tables of the EPO's XML of two granted patents (`scripts/table_eval.py`);
  - flowcharts, against 22 charts (flowcharts and block diagrams) drawn by hand as references (`scripts/flowchart_score.py`);
  - the owner's reviews: front pages, claims and descriptions checked against the page images,
    and okra's text compared with the EPO's full text (`okra compare`).
- **Unit and integration tests** (`cargo test`), run by CI on macOS and Windows for every push:
  each heuristic with the cases that shaped it, mostly taken from the corpus.

What each heuristic changed on these suites is recorded in the heuristics pages:
[scans](SCAN_HEURISTICS.md), [document kinds](KIND_HEURISTICS.md),
[paragraph and claim numbers](NUMBERING_HEURISTICS.md), [tables](TABLE_HEURISTICS.md),
[chemistry](CHEMISTRY_HEURISTICS.md), [flowcharts](FLOWCHART_HEURISTICS.md),
[struck and underlined text](REDLINE_HEURISTICS.md), [languages](LANGUAGE_HEURISTICS.md).

## The corpus in figures

"Scanned" pages have no usable text in the PDF and are OCR'd; "born-digital" pages carry their
text, which okra takes from the PDF. Register documents are file-wrapper documents of the EP
Register (claims, amendments, search reports, communications, letters); their era is their
date. Languages are as okra detected them per document.


### Regression (`scripts/regress.sh`, before every commit)

195 documents, 6,741 pages: 4,293 pages scanned (OCR'd), 2,448 born-digital (text taken from the PDF). 140 documents entirely scanned, 17 entirely born-digital, 38 mixed.

| Office | Documents | Pages |
|---|---|---|
| EP | 115 | 2,770 |
| Non-patent literature | 21 | 1,514 |
| US | 20 | 758 |
| WO | 6 | 388 |
| FR | 6 | 169 |
| TW | 6 | 314 |
| DE | 5 | 288 |
| CN | 5 | 133 |
| KR | 5 | 229 |
| JP | 4 | 100 |
| HK | 2 | 78 |
| **Total** | **195** | **6,741** |

| Kind | Documents | Pages |
|---|---|---|
| register document | 96 | 2,054 |
| patent publication | 78 | 3,173 |
| non-patent literature | 21 | 1,514 |
| **Total** | **195** | **6,741** |

| Language (as okra detected it) | Documents | Pages |
|---|---|---|
| English | 140 | 4,594 |
| Chinese | 21 | 845 |
| German | 12 | 409 |
| French | 9 | 237 |
| Korean | 8 | 491 |
| Japanese | 5 | 165 |
| **Total** | **195** | **6,741** |

| Era (year published; a register document's date) | Documents | Pages |
|---|---|---|
| before 1980 | 2 | 172 |
| 1980–1999 | 6 | 137 |
| 2000–2010 | 10 | 404 |
| 2011 and later | 153 | 4,419 |
| unknown | 3 | 95 |
| – | 21 | 1,514 |
| **Total** | **195** | **6,741** |

### Extended regression (`scripts/regress_ext.sh`, for key decisions)

1443 documents, 15,071 pages: 14,560 pages scanned (OCR'd), 511 born-digital (text taken from the PDF). 1409 documents entirely scanned, 2 entirely born-digital, 32 mixed. Held out: 455 documents (4,097 pages), never used to tune okra's rules, only to measure them.

| Office | Documents | Pages |
|---|---|---|
| EP | 1195 | 7,812 |
| WO | 81 | 4,279 |
| US | 60 | 1,425 |
| JP | 29 | 383 |
| CN | 28 | 349 |
| KR | 25 | 376 |
| FR | 10 | 171 |
| GB | 6 | 68 |
| DE | 5 | 49 |
| TW | 4 | 159 |
| **Total** | **1443** | **15,071** |

| Kind | Documents | Pages |
|---|---|---|
| register document | 1148 | 6,702 |
| patent publication | 295 | 8,369 |
| **Total** | **1443** | **15,071** |

| Language (as okra detected it) | Documents | Pages |
|---|---|---|
| English | 961 | 9,942 |
| French | 207 | 1,303 |
| German | 139 | 1,313 |
| Japanese | 66 | 1,343 |
| Chinese | 45 | 794 |
| Korean | 25 | 376 |
| **Total** | **1443** | **15,071** |

| Era (year published; a register document's date) | Documents | Pages |
|---|---|---|
| before 1980 | 12 | 543 |
| 1980–1999 | 36 | 633 |
| 2000–2010 | 558 | 4,081 |
| 2011 and later | 818 | 9,308 |
| unknown | 19 | 506 |
| **Total** | **1443** | **15,071** |

Figures of 13 December 2026.
