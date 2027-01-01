# Damaged scans: confidence, plausibility and the second reading

A record of every heuristic tried for telling a badly read scan from a good one and for reading it
better, in the order tried, with its measured effect and whether it was kept (owner, 2026-12-07).
Compiled from the decision records (ADR-0124, ADR-0126, ADR-0127, ADR-0128, ADR-0130, ADR-0131, ADR-0137,
ADR-0145, ADR-0208, ADR-0217, ADR-0218, ADR-0223) and PROGRESS. Keep it up to date: add a row for every heuristic tried, kept or not.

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
| 17 | **A landscape page laid out on a landscape sheet** (a page shown turned, `/Rotate 90`, gets a sheet turned with it: 792 × 612 pt for Letter) instead of shrunk onto a portrait one | Owner's turned sheets (Windows): at full size again. OCR reads such sheets at full size too: CA 3 199 061 A1 gains figures; AU 1996/55572 B2's faint tables partly better, partly worse; CA 3 113 686 A1's halftone photograph loses its three labels (PLAN 33) | Kept |
| 18 | **A page carrying annotations not deskewed**: not straightened, cropped or laid out again, so highlights and stamps keep their places | Owner's Acrobat file: page 1 identical with its highlights and stamp (before: 0.6 inch higher, A4 laid out on Letter) | Kept |
| 19 | **A front page's columns split at the gutter**: on a patent's first page, a gap at 40–60 % of the width (three line heights wide) beside at least two lines of prose (four words or more, most lowercase) splits Tesseract's lines in two | Ten front pages read field by field, then the abstract (`(21) Appl. No.: 14/582,404 if audio is to be played …` before); no word lost. A first version without the prose test cut a grant's two columns of references cited and a figure's labels | Kept |
| 20 | #14 **in the direction OSD gives when it is sure**: only that turn tried; and a turn that reads a new figure label wins if it reads more words or more plausible text | Text upside down passes for words (`AHOW3W 3JNvHA`): EP 1 725 046 B1 sheets 2 and 47 turned the wrong way or not at all, EP 4 112 079 A1's two charts turned upside down; now right or left alone. Corpus: figure labels 35 → 43 (US 4 041 467), 49 → 57 (WO 96/05309 A2), 41 → 44 (US 2024/0313554 A1) | Kept |
| 21 | **A turned sheet keeps the sheet label read upright** (printed upright in the header, it is read sideways in the turned image) | `3/8` no longer read `2/308` (a clean copy for grant, sheet 3) | Kept |
| 22 | **Born-digital drawing sheets turned** (`--turn-sheets`, off by default): a page drawn as its own text by its characters' angles (sideways at least 10 and twice the upright ones), a drawing image under the office's header by #20's test; only `/Rotate` written; signed PDFs left alone (since ADR-0221 the second kind is read turned with the option off too, the page left as it is: [KIND #42](KIND_HEURISTICS.md)) | EP 1 725 046 B1: 9 sheets turned, all upright; 2 sideways sheets with figure labels not found | Kept |
| 23 | **A Latin first-line indent starts a paragraph** in text read by PaddleOCR (`--preset accurate`) and on born-digital pages, as a CJK one did: indented 0.4 to 4.5 line heights, the next line back at the previous line's edge, and the line before ending its paragraph (a sentence's end, or short). A line ending in `:` or opening with a bullet or INID code keeps the indented line after it | FR 2 276 260 A2 (`accurate`): a typewritten page no longer one paragraph (`Ledit élément …`, `L'invention a donc …` start theirs) | Kept |
| 24 | #20 **when OSD is very sure** (twice its threshold): a turn is also taken when the turned reading finds a figure label the upright one lacks, or reads as many words and is still a drawing sheet. With it, lines level with the sheet label count as the sheet's header | EP 1 725 046 B1 with `--turn-sheets`: Fig. 16 and Fig. 49 turned and read (47 drawing sheets, was 46); US 6 049 854 sheet 6/11 turned, its reference signs found; not US 4 041 467's sheet 23/118, whose turned diagram reads as more garbage | Kept |
| 25 | **Paragraphs OCR joined, parted by the space between them** (PLAN 55; the features of a claim, a heading and its text): lines 1.2 times the page's usual distance apart, the lower one indented, or the upper one short and ending with `.` `;` `:`, or a short heading before a capital; at the usual distance only when short, ended and indented together. A line ending with `,` `and` `or` only before an indented one in lower case; in a hanging indent only after a finished line; two rows of a table never. First versions without these conditions cut ragged lines at `and`, names in citations, the inventors of front pages and a table. A block of one line, always "full" up to its own right edge, is held against its column. Scanned text pages, Latin script; a line ending with a hyphen runs on | 26 pages of EP file wrappers: paragraphs joined 49 → 27 (addresses and `further comprising` + feature among those left), no new wrong split; in the corpus the claims, headings and front-page fields of US, WO, CA and AU scans too | Kept |
| 26 | **Bullets by their ink**: a line's first sign read `»`, `=`, `+`, `*`, `°`, `e` … that is a small filled disc or square at mid-height is `•` or `▪` (Tesseract's English model has no bullet) | The 13 misread bullets of those pages all right; a printed `=`, `+` or `e` stays | Kept |
| 27 | **Short dashes by their length**: `—` alone is `–` when its ink is shorter than 1.05 times the word height beside it (`–` 0.7–0.8, `—` 1.3 or more) | 11 of 11 on those pages. A numbered line after `–` stays a formula (a minus sign: three of DE 4 444 583 A1's were taken for list items) | Kept |
| 28 | **A sentence is no running line** (a capital, eight words or more, a full stop) unless it recurs word for word: lines of one pattern at two pages' ends (`In view of claim 5, reference is made …`) were removed as a footer | A line of an applicant's letter back | Kept |
| 29 | **One sign for every bullet, and each list item a paragraph** (0.20.5, ADR-0217): `•`, or `◦` for a ring, in the text and the PDF's text layer, `- ` in Markdown; the text after a list a paragraph too; lists inside lists set in by the bullets to the left | The items of one search opinion began with `*`, `+` or `»`. 136 of 1,961 documents changed, checked one by one | Kept |
| 30 | **Bullets OCR lost** looked for in the column of a sure one: not read, read as another sign, or joined to the first word; the ink decides, never the text alone | Any short sign with round ink as a bullet, tried first, took `.`, `:` and `&` in three documents. Punch holes, a table's `●` and a printed `*` stay out | Kept (narrowed) |
| 31 | **Lists made of dashes** (0.20.6, ADR-0218): a dash and a word at a line's start open an item where the line before has ended and another such line stands at the same place, or where three dashes stand in line and no other line starts there | 1,460 items in 144 documents are paragraphs. A dash at any line's start, tried first, parted sentences | Kept (narrowed) |
| 32 | **An `a` joined to the next word** (`auser interface`) parted where the page shows the space: a fifth of the word's height or more, nearly twice its other spaces; the joined form no English word, the rest one | 73 articles parted in the corpus | Kept |
| 33 | **Short last lines OCR dropped** (`(11)”` alone at a paragraph's end): ink as high as a line, at its paragraph's left edge, under a line that was read and with no word on it, is read by itself; kept at confidence 60, a single letter or digit at 90 | Lines found in 27 documents: a claim's, an inventor, a citation. Reading every page twice for them would double the time | Kept |
| 34 | #27 **after a word measured against the letters' width too**, to the ends of the ink | The `—` of `Attorney, Agent, or Firm —` on US front pages came out as `–` in some; one hairline dash is left (US 8 676 707) | Kept |
| 35 | **Whole lines with a doubtful word read again** by PaddleOCR's larger line recogniser (trial) | US 12 800 000 B2: 55 → 3 errors, but 74 s for 15 pages where `fast` takes 9 | No: too slow |
| 36 | **Single doubtful words read again with the word before and after them** (`accurate`, ADR-0223): confidence under 85 or the shape of a sign; by the small Latin recogniser (as good as the larger one here, a fifth of its time); the reading counts only where the neighbours agree | Seven publications against their official text, 70,263 words: 433 → 304 errors. Accents and umlauts in the German and French claims too | Kept |
| 37 | **What the recogniser may not change**: a paragraph number (`[003]` for `[0023]`), an English word into none, a word into one with digits, `°C`, a line-end hyphen, text apart from quotes, dashes and spaces; no reading with fewer words, or split into marks | Found on 137 more publications, three samples: 17 paragraph numbers had been lost in the first 37, now none | Kept |
| 38 | **Characters that look alike** (`0` `O`, `1` `l` `I` `i`): where the two readings differ only in them, the form that is right more often stays: `T1`, `O2`, `AlCl`, `WO`, `O-ring`, `g/l`, `l'une`, `methyl]`, `-4-ol` | `-4-o1` 29 times, `02` 29 times, `W0` 6 times in those samples; `Al` → `A1` and `HO4W` → `H04W` still corrected | Kept |
| 39 | **A number read with a digit fewer** kept as it was (as the recogniser does lose digits of `[0023]`) | Wrong: `14086`, `283`, `5183` are `1406`, `23`, `513` in the official texts | No |

## Where it stands

`--preset accurate` recovers much of the text on damaged Latin-script scans and costs about as much
as `fast` on clean ones (see docs/PERFORMANCE.md). On clean pages it reads the doubtful words again
(#36), which leaves formulas and indices as the largest group of errors in English patents. Not
reached: pages so noisy that Tesseract returns only a few right words.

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
| 3 | e3f067c | `src/pipeline/ocr/reread.rs:17`, `src/pipeline/ocr/tesseract.rs:204` |
| 4 | e3f067c | `src/pipeline/ocr/reread.rs:102`, `src/pipeline/ocr/reread.rs:206` |
| 6 | e3f067c | `src/pipeline/ocr/reread.rs:37` |
| 8 | e3f067c | `src/pipeline/ocr/reread.rs:22` |
| 10 | c1d3500 | `src/pipeline/layout/order.rs:175` |
| 11 | e3f067c | `src/pipeline/page/reading.rs:52` |
| 14 | 77c7f5f | `src/pipeline/page/turning.rs:65` |
| 15 | f7f7f5e | `src/pipeline/repair/fixups.rs:14` |
| 16 | f7f7f5e | `src/pipeline/page/mod.rs:328` |
| 17 | 990a9f6 | `src/pipeline/imaging/deskew.rs:21` |
| 18 | 990a9f6 | `src/pipeline/page/mod.rs:172` |
| 19 | 990a9f6 | `src/pipeline/layout/order.rs:43` |
| 20 | e8b04be | `src/pipeline/page/turning.rs:104`, `src/pipeline/page/turning.rs:171` |
| 21 | e8b04be | `src/pipeline/page/turning.rs:345`, `src/pipeline/page/mod.rs:99` |
| 22 | e8b04be | `src/pipeline/layout/digital.rs:341`, `src/pipeline/page/born_digital.rs:34`, `src/pipeline/page/turning.rs:421`, `src/pipeline/imaging/pdfwrite.rs:108` |
| 23 | 6c3a2cc | `src/pipeline/layout/digital.rs:154` (`blocks`) |
| 24 | 6c3a2cc | `src/pipeline/page/turning.rs:180` (`very_sure`) |
| 25 | 7886e2f | `src/pipeline/layout/paragraphs.rs:508` (`paragraph_break`), `src/pipeline/layout/paragraphs.rs:563` (`split_at_spaces`) |
| 26 | 7886e2f | `src/pipeline/repair/signs.rs:184` (`bullets`) |
| 27 | 7886e2f | `src/pipeline/repair/signs.rs:290` (`dashes`) |
| 28 | 7886e2f | `src/pipeline/layout/running.rs:39` (`sentence`), `src/pipeline/layout/mod.rs` (`running_lines`) |
| 29 | d69ea1b | `src/pipeline/repair/signs.rs:184` (`bullets`), `src/pipeline/layout/paragraphs.rs:402` (`list_starts`), `src/pipeline/txt/flow.rs:44` (`Lists`) |
| 30 | d69ea1b | `src/pipeline/repair/signs.rs:232` (`missed`) |
| 31 | 5e34956 | `src/pipeline/layout/paragraphs.rs:357` (`dash_columns`) |
| 32 | 5e34956 | `src/pipeline/repair/articles.rs:18` (`cut`) |
| 33 | 5e34956 | `src/pipeline/page/lost.rs:21` (`lines`) |
| 34 | 5e34956 | `src/pipeline/repair/signs.rs:290` (`dashes`) |
| 36 | 38ba179 | `src/pipeline/page/rereading.rs:115` (`doubtful_words`), `src/pipeline/repair/doubtful.rs:54` (`runs`) |
| 37 | 98994d3 | `src/pipeline/repair/doubtful.rs:70` (`settle`), `:145` (`word`) |
| 38 | c069861 | `src/pipeline/repair/doubtful.rs:193` (`trusted`) |
