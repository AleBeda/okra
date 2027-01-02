# How okra reads patent documents: the heuristics

Much of what okra does beyond plain OCR is heuristics: rules that recognise what a reader sees
at a glance, such as a drawing sheet, a claim number lost in a margin, a table without rules or
a word struck through. These pages record every heuristic tried, one page per family, in the
order tried, **kept or not**: what was tried, what it changed when measured, and why it was kept
or dropped. They are written for anyone who wants to know how far okra can be trusted on a kind
of document, and for whoever changes these rules next.

## The pages

| Page | What it covers | Where it stands |
|---|---|---|
| [Document and page kinds](KIND_HEURISTICS.md) | Which documents and pages get okra's patent rules (claims, paragraph-number repairs, drawing sheets, the numbering check), and which are office forms, letters or literature | Described in words: no single measure |
| [Languages](LANGUAGE_HEURISTICS.md) | Which OCR model reads each document, page and paragraph | Not measured yet: a reference of page languages is the next step |
| [Damaged scans](SCAN_HEURISTICS.md) | Telling a badly read scan from a good one, and reading it again (`--preset accurate`) | Word accuracy on damaged scans: see [PERFORMANCE](../PERFORMANCE.md#damaged-scans-with---preset-accurate) |
| [Paragraph and claim numbers](NUMBERING_HEURISTICS.md) | Paragraph numbers, claim numbers and numbered embodiments; the numbering check | All 664 claims of 26 documents counted by hand found |
| [Tables](TABLE_HEURISTICS.md) | Finding tables, ruled or not, and reading them into rows and cells | 93.9 % of 7,873 cells right, against the EPO's XML of eleven patents (0.20.9) |
| [Chemistry](CHEMISTRY_HEURISTICS.md) | Chemical names, formulas, the labels of Markush structures (`R¹`, `Q²`), and structures drawn on text pages | About 365 labels repaired in three documents, those checked on the page images all right; structures found on 67 of about 71 pages in four samples, no false alarm on 137 control pages; read as SMILES on three US grants, 132 of 141 exactly a molecule the USPTO published, 8 of the other 9 right on the drawing (one not checked) |
| [Flowcharts and block diagrams](FLOWCHART_HEURISTICS.md) | Reading charts on drawing sheets as Mermaid diagrams | On 22 reference charts: boxes 95.9 % precision, 94.6 % recall; lines 96.7 %, 89.3 % (2026-12-31, released with 0.20.7) |
| [Struck and underlined text](REDLINE_HEURISTICS.md) | Amendments marked up with deletions struck through and insertions underlined; Word's tracked changes; struck and underlined words in office and party documents | Words of seven annotated sets matched: 12,739 → 15,221 (+19 %) |
| [Sequence listings](SEQUENCE_HEURISTICS.md) | Marking the pages of a sequence listing and reading its rows again: nucleotides, amino-acid codes, position numbers | On three scanned copies of one listing: 305–306 of 307 rows fit their position numbers; the protein agrees with the translation of its coding sequence in 638, 622 and 638 of 638 places (2026-12-22, not yet a release) |

The figures are those of the last minor release; each page dates its own.

## How to read a page

Every page has the same parts:

- **Scope and how effects were measured:** what the family covers, and the yardstick: a
  reference made by hand, the EPO's own text of a publication, the corpus regression, or
  observation where nothing could be counted.
- **The heuristics, in order:** one row per heuristic, numbered in the order tried. *Effect*
  is what changed when it was measured or, where no measure existed, what was seen. *Kept?*
  says whether it stayed: kept, dropped, narrowed or widened by a later row, or replaced.
  Dropped heuristics stay in the table: knowing what did not work is half the record.
- **Where it stands:** the current figures and what is still open.
- **Lessons**, on some pages: what the family taught about heuristics in general.
- **Appendix: where the kept heuristics are:** for each kept heuristic, the commit that
  introduced it (`git show HASH`) and where it is implemented now, file and line.

How the test corpus is made up, and what each test suite checks, is described in
[How okra is tested](../TESTING.md); measured results of the whole program are in
[PERFORMANCE](../PERFORMANCE.md).

Each page is kept up to date as heuristics are tried, and its figures, its "where it stands" and
its appendix are refreshed at each minor release.
