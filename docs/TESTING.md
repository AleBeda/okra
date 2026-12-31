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
  wrappers of the EP Register, scans of every quality, chemistry, formulas, flowcharts, tables, and
  non-patent literature (papers, standards, datasheets, theses, books).
- **Extended regression** (`scripts/regress_ext.sh`), run for key decisions: a seeded random
  sample by office, kind and era, so that it is not biased towards the documents the rules were
  written for. About a third of it is **held out**: never used to tune a rule, only to measure.
- **Measurements against references:**
  - word accuracy on scans of known text: born-digital publications rendered to image-only PDFs,
    OCR'd, and compared with their own text, clean and with simulated scan artefacts (skew, low
    resolution, noise, dust and scratches, distortion, fax, JPEG; `scripts/degrade.sh`, results
    in [PERFORMANCE.md](PERFORMANCE.md));
  - claims found, against the true count of 26 documents counted by hand;
  - tables, against the tables of the EPO's XML of eleven granted patents (`scripts/table_eval.py`);
  - flowcharts, against 22 charts (flowcharts and block diagrams) drawn by hand as references (`scripts/flowchart_score.py`);
  - reference signs, against the signs the description names (`scripts/signs_eval.py`);
  - the owner's reviews: front pages, claims and descriptions checked against the page images,
    and okra's text compared with the EPO's full text (`okra compare`).
- **Unit and integration tests** (`cargo test`), run on the Mac before every push, and by CI on Windows and Linux:
  each heuristic with the cases that shaped it, mostly taken from the corpus.

What each heuristic changed on these suites is recorded in the [heuristics pages](heuristics/README.md):
[scans](heuristics/SCAN_HEURISTICS.md), [document kinds](heuristics/KIND_HEURISTICS.md),
[paragraph and claim numbers](heuristics/NUMBERING_HEURISTICS.md), [tables](heuristics/TABLE_HEURISTICS.md),
[chemistry](heuristics/CHEMISTRY_HEURISTICS.md), [flowcharts](heuristics/FLOWCHART_HEURISTICS.md),
[struck and underlined text](heuristics/REDLINE_HEURISTICS.md), [languages](heuristics/LANGUAGE_HEURISTICS.md).

## The corpus in figures

"Scanned" pages have no usable text in the PDF and are OCR'd; "born-digital" pages carry their
text, which okra takes from the PDF. Register documents are file-wrapper documents of the EP
Register (claims, amendments, search reports, communications, letters); their era is their
date. Languages are as okra detected them per document.


### Regression (`scripts/regress.sh`, before every commit)

466 documents, 12,738 pages: 9,443 pages scanned (OCR'd), 3,295 born-digital (text taken from the PDF). 383 documents entirely scanned, 22 entirely born-digital, 61 mixed.

| Office | Documents | Pages |
|---|---|---|
| EP | 296 | 5,247 |
| US | 43 | 1,422 |
| Non-patent literature | 27 | 1,601 |
| WO | 18 | 1,543 |
| KR | 13 | 333 |
| DE | 12 | 467 |
| JP | 12 | 538 |
| other (AT, AU, CA, CH, IN) | 11 | 444 |
| FR | 11 | 230 |
| TW | 10 | 552 |
| CN | 9 | 236 |
| GB | 2 | 47 |
| HK | 2 | 78 |
| **Total** | **466** | **12,738** |

| Kind | Documents | Pages |
|---|---|---|
| register document | 252 | 3,423 |
| patent publication | 187 | 7,714 |
| non-patent literature | 27 | 1,601 |
| **Total** | **466** | **12,738** |

| Language (as okra detected it) | Documents | Pages |
|---|---|---|
| English | 344 | 8,957 |
| Chinese | 33 | 1,233 |
| German | 29 | 699 |
| French | 26 | 466 |
| Korean | 20 | 756 |
| Japanese | 14 | 627 |
| **Total** | **466** | **12,738** |

| Era (year published; a register document's date) | Documents | Pages |
|---|---|---|
| before 1980 | 8 | 219 |
| 1980–1999 | 34 | 1,628 |
| 2000–2010 | 24 | 1,048 |
| 2011 and later | 363 | 7,987 |
| unknown | 10 | 255 |
| – | 27 | 1,601 |
| **Total** | **466** | **12,738** |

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

Figures of 24 December 2026.
