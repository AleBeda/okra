# Damaged scans: confidence, plausibility and the second reading

A record of every heuristic tried for telling a badly read scan from a good one and for reading it
better, in the order tried, with its measured effect and whether it was kept (owner, 2026-12-07).
Compiled from the decision records (ADR-0124, ADR-0126, ADR-0127, ADR-0128, ADR-0130, ADR-0131, ADR-0137,
ADR-0145) and PROGRESS. Keep it up to date: add a row for every heuristic tried, kept or not.

## Scope and how effects were measured

- **The problem:** Tesseract, okra's OCR for English, German and French, loses much of the text
  on damaged scans — dust and scratches, heavy noise, low resolution — where PaddleOCR still reads
  it; on clean pages Tesseract is as good or slightly better and twice as fast. `--preset
  accurate` reads a doubtful page a second time with PaddleOCR and keeps the better reading.
- **Measured with:** the degradation series (`scripts/degrade.sh`: ten pages per language with
  each artefact at each level, word F1 against the publication's own text), the extended corpus
  (1,219 documents, 13,696 pages, `scripts/regress_ext.sh`), the owner's decided spots on
  EP 0 014 057 B1 against the EPO's XML, and the owner's reviews of `accurate` against `fast`
  on three old scans (`okra compare` review pages).

## The heuristics, in order

| # | Heuristic | Effect (measured or observed) | Kept? |
|---|---|---|---|
| 1 | **Dust and scratches in the degradation series**: specks of a power-law size, blotches, fibres, scratches, sized in mm; levels light, medium, heavy | Showed what pepper noise hid: Tesseract loses 4–5 points of word F1 at medium dirt, 10–13 at heavy; PaddleOCR under 1 | Kept |
| 2 | **PaddleOCR for every Latin page** (trial switch) | Damaged scans: 75 dpi 0.81–0.89 → 0.98–0.99, heavy dust 0.63–0.70 → 0.88–0.92, noise 16× at 150 dpi 0.01 → 0.84–0.94; clean pages equal or worse (French −0.01–0.02, German at 150 dpi 0.996 → 0.937); twice the time | Replaced by #3–#6 |
| 3 | **Tesseract's mean word confidence** (weighted by characters, from its TSV) as the sign of a badly read page; read again below 88 | On the series below about 86 PaddleOCR wins nearly always; clean pages score 91–93 | Kept |
| 4 | **Plausibility of a reading**: the share of characters in tokens that look like words (lower case, capitals, capitalised), numbers, labels; the more plausible reading kept | Over the series never worse than Tesseract alone: mean F1 0.740 → 0.882 (a perfect choice: 0.907); 53 of 60 variants chosen right | Kept |
| 5 | … choosing by the amount of plausible text instead of its share | 49 of 60 right: Tesseract's garbage is often short plausible-looking words | Rejected |
| 6 | **Text pages only**: a drawing sheet's scattered labels always read with low confidence | US 4 041 467: 117 drawing sheets among its 122 low-confidence pages | Kept |
| 7 | … telling text pages by the layout analysis | +62 % time in `fast` on US 4 041 467 (0.2 s a page on drawing sheets) | Replaced by a line count (8 lines of 20 characters) on the OCR's lines |
| 8 | **Pages reduced to garbage** (plausibility below 0.5) read again even if they pass for no text page | Noise at 150/120 dpi reached on one page; most such pages give Tesseract a few right words and stay unreached | Kept |
| 9 | **Bottom quintile or decile of the confidences** instead of the mean (owner's question) | On the series equal (AUC 0.93); in okra on 279 real text pages nearly the same pages (68 / 71, 61 in common); the decile's extra pages were formula pages, where PaddleOCR doesn't help | Rejected |
| 10 | **Two stacked lines merged** when their boxes overlapped by half their height (`layout::order`) | PaddleOCR's reading of a skewed page interleaved the words of two lines (owner's review: `or an II, alkyl, iII, alkenyl, …`) | Fixed: only pieces side by side merged; EP 0 014 057 B1 309 → 295 differences with the XML |
| 11 | **`accurate` on real scans** (extended corpus, overnight) | 2,859 of 13,185 scanned pages read again (21.7 %), PaddleOCR kept on 78 %; owner's reviews: where they differ the scan supports `accurate` 42 times, `fast` 10; about 0.5 s a re-read page | Kept |
| 12 | **Skipping a second reading when Tesseract's text already looks clean** | Saves 4–12 % of re-reads and loses real gains (of 407 pages: 90 kept Tesseract's reading, 90 changed under 10 %, 227 substantially) | Rejected |
| 13 | **A higher threshold by office, era or source** (owner's idea: scanners improved at known dates) | Pages at 88–93: 2–7 % substantially changed in every group (publications before 1980: 3 %); not worth 0.5 s a page | Rejected |
| 14 | **Garbage text pages tried turned 90° and 270°**, a turn kept when it reads clearly more plausible text | WO 79/00318: 16 → 32 sideways pages turned, 76 → 80 drawing sheets; US 8 676 707 sheet 19 turned right | Kept |
| 15 | **Running line numbers removed** in both readings: eight lines or more opening with a zero-padded number of four or five digits that runs up by one to three from line to line lose it, lines left empty go; no share of the page's lines required (Tesseract reads the number column as a block of one-word lines) | WO 93/13365 A1 (owner's review): running numbers 98 → 1 (`fast`) and 0 (`accurate`), bogus paragraph numbers 19 → 0; of the owner's decided spots 36 no longer differ; no change over the regression | Kept |
| 16 | **No second reading on a page with an office form number** | A WO pamphlet's search report annex (`PCT/ISA/210`), whose table PaddleOCR garbled, kept as Tesseract read it | Kept |

## Where it stands

`--preset accurate` recovers much of the text on damaged Latin-script scans and costs about as much
as `fast` on clean ones (see docs/PERFORMANCE.md). Not reached: damage confined to a few lines (a
page's mean confidence hides it; reading only the doubtful lines again would be the remedy), and
pages so noisy that Tesseract returns only a few right words.

OCR engines change underneath okra: after a macOS update (2026-12-13) every CJK output of the
regression changed (PaddleOCR; Tesseract's Latin outputs did not), the text 99.6–100 % the same
but paragraphs split differently. Where the new reading was worse it was fixed (a Korean paragraph
number now returned on one line with its text, ADR-0145), elsewhere it was accepted.

## Appendix: where the kept heuristics are

Each kept heuristic of the table above with the commit that introduced it (`git show HASH`) and
where it is implemented now (line numbers as of the commit that last updated this appendix; later
changes move them).

| # | Commit | Where |
|---|---|---|
| 1 | b0ff8e7 | `scripts/dirt.py` |
| 3 | e3f067c | `src/pipeline/ocr/reread.rs:16`, `src/pipeline/ocr/tesseract.rs:182` |
| 4 | e3f067c | `src/pipeline/ocr/reread.rs:103`, `src/pipeline/ocr/reread.rs:125` |
| 6 | e3f067c | `src/pipeline/ocr/reread.rs:36` |
| 8 | e3f067c | `src/pipeline/ocr/reread.rs:21` |
| 10 | c1d3500 | `src/pipeline/layout/order.rs:49` |
| 11 | e3f067c | `src/pipeline/mod.rs:390` |
| 14 | 77c7f5f | `src/pipeline/mod.rs:424` |
| 15 | f7f7f5e | `src/pipeline/repair/fixups.rs:13` |
| 16 | f7f7f5e | `src/pipeline/mod.rs:382` |
