# Document and page kinds: what okra treats as patent text

A record of every heuristic tried for deciding which documents and pages get okra's patent rules —
claims and the claim tree, paragraph-label repairs, embodiments, drawing sheets, the numbering
check — in the order tried, with its measured effect and whether it was kept (owner, 2026-12-07).
Compiled from the decision records (ADR-0071, ADR-0127, ADR-0128, ADR-0129, ADR-0131, ADR-0132, ADR-0133, ADR-0134,
ADR-0140) and PROGRESS.
Keep it up to date: add a row for every heuristic tried, kept or not.

## Scope and how effects were measured

- **The problem:** a patent office's file wrapper holds, beside the claims, description and
  drawings, letters, communications, opinions, search reports, forms and receipts; the patent
  rules made claims of a communication's numbered points and formulas of a form's `=` lines
  (owner, 2026-12-06). Within patent text, pages of tables and lists passed for drawing sheets.
- **Measured with:** the extended corpus (924 EP file-wrapper documents and 295 publications,
  `scripts/regress_ext.sh` with per-file logs), the corpus regression (191 files), and a trial of
  a layout model (docling-layout-heron) on 300 sampled pages as an outside check.

## The heuristics, in order

| # | Heuristic | Effect (measured or observed) | Kept? |
|---|---|---|---|
| 1 | **The file name decides**: an EPO XP number is non-patent literature, a patent office's number a patent, an EP application number (a file-wrapper document) a patent | Every one of 924 file-wrapper documents was a patent: communications got claim markers (9 of 20), replies (13 of 23), search reports and opinions some; receipts formula markers (33 of 41) | Narrowed (#2) |
| 2 | **The file-wrapper document type decides** (the Register's code in the name, `…-2906-…`): claims, description, drawings, abstract, publications, texts for grant, priority and cited patent documents are patent text; any other type an *office or party document*, read without the patent rules and without formula markers | Communications, search reports, receipts read as plain text; unknown types land on the safe side | Kept |
| 3 | … also without the claim rules in a party document with a claims heading | A reply to the written opinion lost its amended claim set (`Claims 1. A … (paragraphs [0322]-[0325])`) | Fixed: a claims heading paragraph brings the claim rules back (only them) |
| 4 | **The office form number on each page** (`EPO Form 2906`, `Formblatt 1038`, `Form PCT/ISA/237`, `PTO/SB/08`), page furniture included; a page with one is an office page, its paragraphs left by the patent rules (owner) | 151 of 286 office pages found, 1 of 516 patent-text pages (rightly: a USPTO form page in a priority document); a WO pamphlet's international search report no longer adds 7 claims | Kept |
| 5 | … sideways form numbers: the margins read turned, in office documents and those of unknown kind | `EPO FORM P0459` up a search report annex's left edge found; 3 more pages of 286 | Kept |
| 6 | **A layout model in place of okra's drawing-sheet decision** (docling-layout-heron, Apache-2.0, 164 MB, 0.29 s a page) | On 300 sampled pages ≈93 % right, like okra, with different errors: it misses sparse line drawings; okra missed sideways circuit diagrams and took tables for drawing sheets | Not adopted; okra's two errors fixed (#7, #8) |
| 7 | **No drawing sheet under a table heading** (`Table 3`, `Tabelle`, `Tableau`) or a reference-list heading, or with eight or more lines of a numeral and a word in one column — unless a figure label is on the page | EP 0 416 833 B1's four table pages, reference-numeral lists in TW I611548 B and a Japanese WO pamphlet read as text; block diagrams (labels scattered) stay sheets | Kept |
| 8 | **Sideways diagram sheets turned** when they read as garbage upright (see the scans summary) | WO 79/00318: 16 → 32 sideways pages turned | Kept |
| 9 | **PCT form numbers OCR garbled at their small size**, after `Form`/`Formblatt`/`Formulaire`: slashes lost or misread (`PCTASA/237`), a space before the number | A German written opinion's foot (EP 14716780) found on both pages; no change over the fast regression | Kept |
| 10 | **Words in the file name that say what the document is** (`WOISA`, `ISR`, `IPRP`, `written opinion`, `search report`), before the office code at its start | `WO2014161234_WOISA.pdf` (Patentscope's naming) an office document, though named after a WO number (owner) | Kept, after #11 |
| 11 | … before the file-wrapper document type | `…-CLMSABEX-Amended claims filed after receipt of (European) search report.pdf` lost its 37 claims | Fixed: the wrapper type decides first |
| 12 | **One canonical file name for every name rule** (owner): lower case, no extension, spaces, hyphens and underscores one separator | `Written-opinion---Form-237` read as `written opinion form 237`; names in two spellings decide alike | Kept |
| 13 | **A form number on page 1 makes an office document** when the name and INID codes leave the kind open | The owner's `WOISA-Written-opinion---Form-237_2.pdf` had been `unknown`, so read as patent text; `Form-237_2.pdf` now an office document by `PCT/ISA/237 on page 1` | Kept |
| 14 | **No code blocks in office and party documents**: neither monospace lines nor program syntax tagged `[[code]]` there; quotations stay untagged | The extended corpus's ten documents with code blocks were all office or party documents (OCR'd letterheads, prior art quoted in Courier): now none; patents and articles keep both rules | Kept |
| 15 | **Every page of a file wrapper's drawings document is a drawing sheet**, however much text it carries | The owner's drawings file: a landscape block diagram and two flowcharts of full sentences had passed for text pages; three pages of drawings documents in the regression now sheets | Kept |
| 16 | **Cross-references to other sheets are no labels of the sheet**: `TO`, `FROM`, `SEE`, `CONT` in capitals (or OCR's `T0`, `IO`) less than a line height above a label with its middle over it, or just left of it on its line; kept when the sheet has no label of its own | The owner's drawings file: 20 of 22 sheets with exactly their own figures (before: 5); facing sheets of EP 24943010 no longer list each other's figures | Kept |
| 17 | #16 in any case and within two line heights | Real labels dropped in 12 documents; US 4 041 467 lost 17 labels of old circuit sheets | Dropped |
| 18 | **An office's code before a publication number anywhere in the file name** (owner: names vary, don't assume one pattern), not only at its start: after a separator, a number of five digits or more (separators allowed: `KR 10-2006-0039825`, `US 5,913,228`), the code in capitals unless it touches the number; of several codes the first with a national language (an EPO citation `D-PCT_KR20201234567A_EP12345678`: KR, not the citing case EP). For the kind, `EP`/`WO` further in the name don't count (an application number names a wrapper's documents of every kind) | The owner's two Korean citations had no office (the name starts with `D`), so their language fell to OSD on a 300-dpi Hangul scan and okra 0.14.0 read them as English (`®CH &t 9l =&` for `대한민국특허청`); now Korean, like the same publications under their plain names. Over the 1748 corpus names, only three file-wrapper names change, gaining office EP (no language, no kind) | Kept |
| 19 | **A figure label under a heading naming the abstract's figure** (`【指定代表圖】` over `圖2`; JP `【選択図】`, KR `대표도`, `representative drawing`) is not the page's own label, so #7 still applies | TW I611548 B (and its TIPO copy): the abstract's last page, with its reference-sign list, became a drawing sheet once read in Chinese (LANGUAGE_HEURISTICS #18); text again | Kept |
| 20 | **Data notation is code**, in any document but office letters: JSON members, inline objects, lone brackets and strings, XML tags (with attributes when words follow the name); two such lines up to five lines apart with no prose between make one listing. Not prose quoting a term, nor a heading in angle brackets | A description printing JSON and XML in tables: about 49 `[[code]]` listings with their indentation, no longer broken tables or run-on paragraphs. A listing continued on the next page: #22 | Kept |
| 21 | **Reference numerals of a sheet without a readable figure label kept**, and a **halftone sheet also read smoothed**: on a sheet mostly mid-grey (a photograph), sparse mode reads a blurred copy too; without a figure label, numerals of two digits or more read with confidence 60 or more, on lines of numerals only, are kept if the page is still a drawing with the same sheet label | CA 3 113 686 A1 Figure 3B: `28` and `58` found (`42`, `54` still missed). Single digits and unsure numerals were noise in a first try | Kept |
| 22 | #20 **across a page break**: a listing opening a page joins the listing just written when nothing but the page marker came between, unless that one closed (`}`, `]` or `};` at the margin); the page marker goes after the listing | EP 21798680's description: 50 listings became 41; two standards' XML schemas joined likewise; each join checked a true continuation (a closing tag after an open element, the next member of an object) | Kept |
| 23 | **A sideways halftone sheet turned by its reference numerals**: on a mostly mid-grey page tried for a turn, each way is also read in sparse mode; with no turn chosen otherwise, the way with three sure numerals or more (two to four digits, confidence 90 or more), twice the upright page's and the other way's, is taken, its numerals merged in | WO 2016/001908 sheet 3/7, a photograph set sideways: a drawing sheet with `320`, `330`, `340`, was two lines of noise. Smoothing the turned page for its figure label was tried first: Tesseract's reading changed with the stated resolution, upside down at 300 dpi | Kept |
| 24 | #21 and #23 **with numerals in brackets**: `(310)`, as printed beside a photograph, is the numeral, also with one bracket lost (`310)`) | WO 2016/001908 sheet 3/7: `310` found beside `320`, `330`, `340` | Kept |
| 25 | **A lone sheet given back as text is split at its numbers**: a page taken for a drawing sheet with neither a sheet label nor a figure label and no sheet beside it is text after all (an inserted page of a register file); it is now split at its paragraph numbers and headings, as a short page that is no sheet already was | JP 2010-192104 A: two pages of formula coefficients between numbered paragraphs (pp. 102 and 120) had run their paragraphs together since the lighter Japanese recogniser; its numbering check now misses no number (before: 484–489, 577–580, 588–591, 612, 713–714). Two headings in a Japanese PCT pamphlet and a TW utility model stand apart from the paragraph after them. Nothing else changed in the regression | Kept |
| 25 | **A list of reference signs in two columns is text, not a drawing sheet**: on a page that is no text page, 8 or more numeral lines (a digit first, at most 6 characters, a colon allowed), 70 % of them with a CJK line to their right on the same row, put back together row by row (`20 ：基板`) | TW I938972 B pp. 30–32 (`【符號說明】`, 300 characters) were drawing sheets 1–3, their text lost; now text, sheets numbered x/24. TW M671748 U p. 2, the representative drawing beside its sign list, becomes text: the terms kept, the drawing's numerals among them, no `[[FIG. 11]]` | Kept |

## Where it stands

Office and party documents of a file wrapper are read as plain text, by their document type and,
page by page, by their form number. Letters, sequence listings and cited literature carry no form
number; their document type decides. Not reached: a reference list with a figure-label line on
the same page (EP 1 758 005 A1). Uncaptioned table grids on scanned pages are looked for only on
text pages, never on drawing sheets or office form pages (see the tables summary, #18).

## Appendix: where the kept heuristics are

Each kept heuristic of the table above with the commit that introduced it (`git show HASH`) and
where it is implemented now (line numbers as of the commit that last updated this appendix; later
changes move them).

| # | Commit | Where |
|---|---|---|
| 2 | c1d3500 | `src/pipeline/kind.rs:141`, `src/pipeline/kind.rs:16` |
| 3 | c1d3500 | `src/pipeline/txt.rs:1331` |
| 4 | 888adca | `src/pipeline/patent/forms.rs:14`, `src/pipeline/txt.rs:1343` |
| 5 | 888adca | `src/pipeline/mod.rs:258` |
| 7 | 77c7f5f | `src/pipeline/patent/drawings.rs:56` |
| 8 | 77c7f5f | `src/pipeline/mod.rs:635` |
| 9 | d9bea2f | `src/pipeline/patent/forms.rs:98` |
| 10 | d9bea2f | `src/pipeline/kind.rs:143` |
| 11 | d9bea2f | `src/pipeline/kind.rs:186` (the wrapper type decides before #10) |
| 12 | 496bb71 | `src/pipeline/kind.rs:47` |
| 13 | 496bb71 | `src/pipeline/kind.rs:274` |
| 14 | 11ba8b6 | `src/pipeline/txt.rs:791` |
| 15 | 32f4ef3 | `src/pipeline/kind.rs:66`, `src/pipeline/mod.rs:920` |
| 16 | 32f4ef3 | `src/pipeline/patent/drawings.rs:279` |
| 18 | 55c69ed | `src/pipeline/lang.rs:157`, `src/pipeline/lang.rs:172`, `src/pipeline/kind.rs:251` |
| 19 | 55c69ed | `src/pipeline/patent/drawings.rs:38`, `src/pipeline/patent/drawings.rs:56` |
| 20 | 6c3a2cc | `src/pipeline/content/code.rs:91` (`data`), `src/pipeline/content/code.rs:159` (`regions`) |
| 21 | 6c3a2cc | `src/pipeline/mod.rs:868`, `src/pipeline/mod.rs:2069` (`halftone`), `src/pipeline/mod.rs:2102` (`numerals_only`) |
| 22 | 55732f1 | `src/pipeline/txt.rs:457` (`code_closed`), `src/pipeline/txt.rs:1184` |
| 23 | 55732f1 | `src/pipeline/mod.rs:666`, `src/pipeline/mod.rs:2088` (`sure_numerals`) |
| 24 | 10620ec | `src/pipeline/mod.rs:2102` (`numerals_only`) |
| 25 | 42d5b5f | `src/pipeline/layout/mod.rs:351` (`reconcile`) |
| 25 | 65dce6f | `src/pipeline/patent/drawings.rs:926` (`sign_list`), `src/pipeline/layout/mod.rs:1502` |
