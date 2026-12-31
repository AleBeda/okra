# Document and page kinds: what okra treats as patent text

A record of every heuristic tried for deciding which documents and pages get okra's patent rules —
claims and the claim tree, paragraph-label repairs, embodiments, drawing sheets, the numbering
check — in the order tried, with its measured effect and whether it was kept (owner, 2026-12-07).
Compiled from the decision records (ADR-0071, ADR-0127, ADR-0128, ADR-0129, ADR-0131, ADR-0132, ADR-0133, ADR-0134,
ADR-0140, ADR-0211, ADR-0219) and PROGRESS.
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
| 26 | **A scanned sheet told by its ink before OCR, and read without its line art** (Latin scripts, patent text; ADR-0219): at least a fifth of the connected ink in pieces larger than a letter, fewer than five lines of 16 letters. It is read once, in sparse mode, from a copy with its letters only; without a sheet or figure label in that reading, the page is read as before too, and that reading decides whether it is a sheet | With #28, see there. Numerals the description never names: 7 % of those listed → 1 %. The reading takes 231 ms a sheet, the old one 281. Pages of tables, forms and references became sheets until the second reading decided | Kept |
| 27 | … **letters that touch stay** (as high as letters, long, a quarter to four fifths full of ink), and so do the dots above letters | US 8 676 707, whose scan joins letters: `Database` had been left `Da`, `initiate` read `imbate`; box texts right in its FIG. 16 82 % at 0.20.6, 18 % without this rule, 82 % with it | Kept |
| 28 | **A second look at the signs that reading skipped**: groups of two to five letters under no word, or under a doubtful one, side by side in one small picture (`accurate`: PaddleOCR, after two more readings of the sheet); numerals of two digits or more at confidence 70 or more | With #26, share of the signs named in the description that the sheets list, 18 documents, 166 sheets: 35 → 64 % with `fast`; on nine of them 71 % with `accurate` (0.20.6: 48 %) | Kept |
| 29 | #28 by PaddleOCR in `fast` | Loading its model cost 4 % of CPU time; the owner's limit was 0.1 % | Rejected |
| 30 | **No second look with more than 80 groups**: shading or a photograph | US 2013/0186636 A1: +67 % work → +6 %. Over the corpus, 11 such sheets had given 5 signs | Kept |
| 31 | **#23 for every sheet**: a sideways sheet is turned by its sure numerals, photograph or not; one with a figure label and three sure numerals upright is not tried turned | US 6 049 854 sheet 4, printed sideways: `81z, 917, 30z, 902, 20z` → 12 signs, `200` to `222`, and its block diagram; time saved on upright sheets | Kept |
| 32 | **A numeral on most sheets is kept if the description names it**: the device's own sign, not a page header | DE 20 2013 012 697 U1, a mobile terminal `100`: on 13 of 27 sheets → 21 of 28 | Kept |
| 33 | **A dependent claim makes a page text** (`11. The method of claim 9 or 10, …`, its reference within three lines), as a paragraph number does | The claims' last page, one or two short claims before the first drawing sheet, had become a sheet itself: with #35, #36 and #38, 54 claims in 18 documents are marked again (claim 74 of AU 199655572 B2, twelve claims of WO 2009/018551 A2, 270 to 274 of WO 98/27230 A1) | Kept |
| 34 | **Figure labels written out, in brackets or with a dash** (`Figure 1`, German `Figur 24`, `[Fig. 1]`, `Fig-1`), not only `FIG. 1` | Such sheets had no figure number, and one alone in its document was given back as text. Sheets with a figure number, whole corpus: 57 → 71 %, with #26 and #28 | Kept |
| 35 | **The labels' reading stands alone only with a figure label, or with a sheet label within 12 % of the page's edge** | EP 0 000 017 A1's search report: the patent class `A01N 9/22` made it sheet 9 of 22, and claim 6 on the page before it a sheet too | Kept |
| 36 | **An office's form is no drawing sheet**, told by its form number (`Form PCT/ISA/210`) | Search reports citing `Figur 1`, `Fig. 1` on a line of its own: WO 2012/139641 A1, WO 2016/085740 A1 (new with #34), EP 1 758 005 A1 (sheets 7 to 9 since long): text again | Kept |
| 37 | **#31 on pages that are no sheet** only if OSD is sure they are sideways | WO 2018/175733 A1: 24 upright tables of gene sequences had been turned (OSD: 0° at 0.4 to 1.4); about 50 sideways tables, garbage at 0.20.6, read turned (270° at 8 to 14) | Kept |
| 38 | **German sheets by the office's header** `ZEICHNUNGEN SEITE 3`: such a page is a sheet, its number, class and date no reference signs, and an `n/m` elsewhere on it no sheet label; nor is a patent class (`G06F 17/17`) or a print number (`508 025/761`) on any page | DE 44 44 583 A1: all its sheets were `17/17`, and with #26 a flowchart of whole sentences had become text; now sheets 1 to 11 of 11. The classes also made sheets of pages of text: the second pages of seven Korean publications (`H04W 24/08`), the last pages of three Japanese ones, pages of two Japanese priority documents, a Chinese utility model's front page | Kept |
| 39 | **No reference sign after a claim, figure, page, step or month in German and French either** (`nach Anspruch 10`, `22. Juni 1995`, `Fig. 3 et 4`), as in English | Terms such as `10 nach einem der ansprüche`, `5 april`, `3 filed july` gone (10 documents had dates for terms). Articles still stand in German and French terms (`31 der grundplatte`) | Kept |
| 40 | **A page with five different INID codes, each with its field, is a front page and no drawing sheet** (release 0.20.3, before #26; ADR-0211); a figure's number under a heading that names the abstract's figure (`【指定代表圖】`) is no figure label of the page | Its short fields and the abstract's `【図１】` looked like a drawing's labels: title, dates, applicant and abstract lost on scans of JP 2024-177045 A, WO 2018/192582 A1, WO 2024/222003 A1, TW 202014437 A, TW 201517998 A. Of 563 documents' first two pages, these changed and no others | Kept |

## Where it stands

Office and party documents of a file wrapper are read as plain text, by their document type and,
page by page, by their form number. Letters, sequence listings and cited literature carry no form
number; their document type decides. Uncaptioned table grids on scanned pages are looked for only on
text pages, never on drawing sheets or office form pages (see the tables summary, #18).

Reference signs on drawing sheets: on 31 December 2026, after release 0.20.6, okra lists 65 % of the signs
that the descriptions name three times or more (45 % at 0.20.6), over the 420 documents of the
local corpus with drawing sheets and eight such signs or more (5,230 sheets;
`scripts/signs_eval.py`): 67 % on scanned Latin-script documents (41 %), 70 % on scanned Chinese,
Japanese and Korean ones (70 %, read by PaddleOCR as before). Not reached: signs of a letter and
digits (`D1`), handwritten signs, German and French terms without their articles.

## Appendix: where the kept heuristics are

Each kept heuristic of the table above with the commit that introduced it (`git show HASH`) and
where it is implemented now (line numbers as of the commit that last updated this appendix; later
changes move them).

| # | Commit | Where |
|---|---|---|
| 2 | c1d3500 | `src/pipeline/kind.rs:141`, `src/pipeline/kind.rs:16` |
| 3 | c1d3500 | `src/pipeline/txt/rules.rs:18` |
| 4 | 888adca | `src/pipeline/patent/forms.rs:14`, `src/pipeline/txt/rules.rs:26` |
| 5 | 888adca | `src/pipeline/page/margins.rs:13` |
| 7 | 77c7f5f | `src/pipeline/patent/drawings.rs:56` |
| 8 | 77c7f5f | `src/pipeline/page/turning.rs:57` |
| 9 | d9bea2f | `src/pipeline/patent/forms.rs:98` |
| 10 | d9bea2f | `src/pipeline/kind.rs:143` |
| 11 | d9bea2f | `src/pipeline/kind.rs:186` (the wrapper type decides before #10) |
| 12 | 496bb71 | `src/pipeline/kind.rs:47` |
| 13 | 496bb71 | `src/pipeline/kind.rs:274` |
| 14 | 11ba8b6 | `src/pipeline/txt/inserts.rs:76` |
| 15 | 32f4ef3 | `src/pipeline/kind.rs:66`, `src/pipeline/page/mod.rs:95` |
| 16 | 32f4ef3 | `src/pipeline/patent/drawings.rs:287` |
| 18 | 55c69ed | `src/pipeline/lang.rs:157`, `src/pipeline/lang.rs:172`, `src/pipeline/kind.rs:251` |
| 19 | 55c69ed | `src/pipeline/patent/drawings.rs:38`, `src/pipeline/patent/drawings.rs:56` |
| 20 | 6c3a2cc | `src/pipeline/content/code.rs:91` (`data`), `src/pipeline/content/code.rs:159` (`regions`) |
| 21 | 6c3a2cc | `src/pipeline/page/mod.rs:275`, `src/pipeline/page/turning.rs:287` (`halftone`), `src/pipeline/page/turning.rs:317` (`numerals_only`) |
| 22 | 55732f1 | `src/pipeline/txt/flow.rs:521` (`code_closed`), `src/pipeline/txt/flow.rs:457` |
| 23 | 55732f1 | `src/pipeline/page/turning.rs:216`, `src/pipeline/page/turning.rs:303` (`sure_numerals`) |
| 24 | 10620ec | `src/pipeline/page/turning.rs:317` (`numerals_only`) |
| 25 | 42d5b5f | `src/pipeline/layout/mod.rs:356` (`describe_drawings`) |
| 25 | 65dce6f | `src/pipeline/patent/drawings.rs:1045` (`sign_list`), `src/pipeline/layout/mod.rs:1542` |
| 26 | 1b8bc07 | `src/pipeline/imaging/lineart.rs:19` (`labels`), `src/pipeline/page/sheet.rs:41` (`recognize`) |
| 27 | b1c59e3 | `src/pipeline/imaging/lineart.rs:120` (`joined_letters`) |
| 28 | 1b8bc07 | `src/pipeline/page/sheet.rs:99` (`skipped_signs`), `src/pipeline/imaging/lineart.rs:34` (`signs`) |
| 30 | 977b285 | `src/pipeline/page/sheet.rs:23` (`MOST`) |
| 31 | 1b8bc07 | `src/pipeline/page/turning.rs:258`, `src/pipeline/page/turning.rs:303` (`sure_numerals`) |
| 32 | 1b8bc07 | `src/pipeline/layout/mod.rs:214` (`describe_drawings`) |
| 33 | 2e329ab, 5b189cc | `src/pipeline/patent/claims.rs:563` (`opens_dependent`), `src/pipeline/layout/mod.rs:1464` |
| 34 | 5b189cc | `src/pipeline/patent/drawings.rs:511` (`figure`) |
| 35 | 5b189cc | `src/pipeline/patent/drawings.rs:974` (`label_at_edge`), `src/pipeline/page/sheet.rs:41` (`recognize`) |
| 36 | 9c7af46 | `src/pipeline/patent/drawings.rs:965` (`office_form`) |
| 37 | 9c7af46 | `src/pipeline/page/turning.rs:114` (`Why::Numerals`) |
| 38 | 34604eb, a24775e | `src/pipeline/patent/drawings.rs:939` (`german_header`), `src/pipeline/patent/drawings.rs:503` (`patent_class`), `src/pipeline/patent/drawings.rs:494` (`print_number`) |
| 39 | a896bbb, 34604eb | `src/pipeline/patent/drawings.rs:739` (`NOT_BEFORE`) |
| 40 | 281c42d | `src/pipeline/patent/inid.rs:49` (`front_page`), `src/pipeline/patent/drawings.rs:1149` (`has_figure_line`) |
