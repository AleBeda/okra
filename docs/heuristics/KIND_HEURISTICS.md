# Document and page kinds: what okra treats as patent text

A record of every heuristic tried for deciding which documents and pages get okra's patent rules —
claims and the claim tree, paragraph-label repairs, embodiments, drawing sheets, the numbering
check — in the order tried, with its measured effect and whether it was kept (owner, 2026-12-07).
Compiled from the decision records (ADR-0071, ADR-0127, ADR-0128, ADR-0129, ADR-0131, ADR-0132, ADR-0133, ADR-0134,
ADR-0140, ADR-0211, ADR-0219, ADR-0221, ADR-0222) and PROGRESS.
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
| 28 | **A second look at the signs that reading skipped**: groups of two to five letters under no word, or under a doubtful one, side by side in one small picture (`accurate`, until #52: PaddleOCR, after two more readings of the sheet); numerals of two digits or more at confidence 70 or more | With #26, share of the signs named in the description that the sheets list, 18 documents, 166 sheets: 35 → 64 % with `fast`; on nine of them 71 % with `accurate` (0.20.6: 48 %) | Kept |
| 29 | #28 by PaddleOCR in `fast` | Loading its model cost 4 % of CPU time; the owner's limit was 0.1 % | Rejected |
| 30 | **No second look with more than 80 groups**: shading or a photograph | US 2013/0186636 A1: +67 % work → +6 %. Over the corpus, 11 such sheets had given 5 signs | Kept |
| 31 | **#23 for every sheet**: a sideways sheet is turned by its sure numerals, photograph or not; one with a figure label and three sure numerals upright is not tried turned | US 6 049 854 sheet 4, printed sideways: `81z, 917, 30z, 902, 20z` → 12 signs, `200` to `222`, and its block diagram; time saved on upright sheets | Kept |
| 32 | **A numeral on most sheets is kept if the description names it**: the device's own sign, not a page header | DE 20 2013 012 697 U1, a mobile terminal `100`: on 13 of 27 sheets → 21 of 28 | Kept |
| 33 | **A dependent claim makes a page text** (`11. The method of claim 9 or 10, …`, its reference within three lines), as a paragraph number does | The claims' last page, one or two short claims before the first drawing sheet, had become a sheet itself: with #35, #36 and #38, 54 claims in 18 documents are marked again (claim 74 of AU 199655572 B2, twelve claims of WO 2009/018551 A2, 270 to 274 of WO 98/27230 A1) | Kept |
| 34 | **Figure labels written out, in brackets or with a dash** (`Figure 1`, German `Figur 24`, `[Fig. 1]`, `Fig-1`), not only `FIG. 1` | Such sheets had no figure number, and one alone in its document was given back as text. Sheets with a figure number, whole corpus: 57 → 71 %, with #26 and #28 | Kept |
| 35 | **The labels' reading stands alone only with a figure label, or with a sheet label within 12 % of the page's edge** | EP 0 000 017 A1's search report: the patent class `A01N 9/22` made it sheet 9 of 22, and claim 6 on the page before it a sheet too | Kept |
| 36 | **An office's form is no drawing sheet**, told by its form number (`Form PCT/ISA/210`) | Search reports citing `Figur 1`, `Fig. 1` on a line of its own: WO 2012/139641 A1, WO 2016/085740 A1 (new with #34), EP 1 758 005 A1 (sheets 7 to 9 since long): text again | Kept |
| 37 | **#31 on pages that are no sheet** only if OSD is sure they are sideways | WO 2018/175733 A1: 24 upright tables of gene sequences had been turned (OSD: 0° at 0.4 to 1.4); about 50 sideways tables, garbage at 0.20.6, read turned (270° at 8 to 14) | Kept |
| 38 | **German sheets by the office's header** `ZEICHNUNGEN SEITE 3`: such a page is a sheet, its number, class and date no reference signs, and an `n/m` elsewhere on it no sheet label; nor is a patent class (`G06F 17/17`) or a print number (`508 025/761`) on any page | DE 44 44 583 A1: all its sheets were `17/17`, and with #26 a flowchart of whole sentences had become text; now sheets 1 to 11 of 11. The classes also made sheets of pages of text: the second pages of seven Korean publications (`H04W 24/08`), the last pages of four Japanese ones, pages of two Japanese priority documents, a Chinese utility model's front page | Kept |
| 39 | **No reference sign after a claim, figure, page, step or month in German and French either** (`nach Anspruch 10`, `22. Juni 1995`, `Fig. 3 et 4`), as in English | Terms such as `10 nach einem der ansprüche`, `5 april`, `3 filed july` gone (10 documents had dates for terms). Articles in German and French terms: #51 | Kept |
| 40 | **A page with five different INID codes, each with its field, is a front page and no drawing sheet** (release 0.20.3, before #26; ADR-0211); a figure's number under a heading that names the abstract's figure (`【指定代表圖】`) is no figure label of the page | Its short fields and the abstract's `【図１】` looked like a drawing's labels: title, dates, applicant and abstract lost on scans of JP 2024-177045 A, WO 2018/192582 A1, WO 2024/222003 A1, TW 202014437 A, TW 201517998 A. Of 563 documents' first two pages, these changed and no others | Kept |
| 41 | **A figure label read in one turn only decides the turn** (ADR-0221): none upright, its word `FIG.` wider than tall, no more sure numerals the other way but for two | 25 documents with many unlabelled sheets, with #44: sheets with a figure number 461 of 934 → 580 of 936, signs listed 63.5 → 65.4 %. Without the test of the word's shape, two sheets that Tesseract had turned back by itself were turned | Kept |
| 42 | **Digital PDFs with the drawing as a picture are tried like scans**, the page itself left as it is without `turn_sheets` | With #43 and #44, seven such documents: sheets with a figure number 76 of 216 → 195 of 222; sideways garbage gone from the text of EP 3 934 120 A1, EP 1 725 046 B1. Only sheets without a figure label, or that OSD is sure are sideways: trying the others too cost nine digital publications 50 % more instructions instead of 3 %, for 8 signs in the whole corpus | Kept |
| 43 | **A small drawing (5 % of the page) under no more than 60 characters of text is read** (before: 20 %) | About 104 pages of the corpus had been left unread, among them EP 1 725 046 B1 Fig. 22 and EP 3 827 300 B1 Fig. 7 | Kept |
| 44 | **Damaged figure labels** (`FI1G.9A`, `F1G. 3`, `F/G 6`, `FIC. 5`), `Fig.` and its number read as two lines, German `Abb. 6` | See #41; EP 2 399 996 B1 (`Abb.`): 0 → 8 of 12 sheets | Kept |
| 45 | **The figures missing between a sheet's neighbours**, from the figures the text names | Tried on sheets with known figures: right on 78 %; with one missing figure and all figures in order 97 %, for 77 sheets. Wrong where a sheet has several figures | Rejected |
| 46 | **A chart sideways over an upright label keeps the label read upright** | EP 4 112 079 A1 Figs. 14 and 15, EP 3 875 092 B1 Fig. 6a: lost with #42 | Kept |
| 47 | **Sheet numbers from their run**: most sheets agree on the total and the offset from the page, the others follow | 43 documents whose numbers were not in one run: 31 put right (`1–4/26 88/270 6–26/26` → `1–26/26`); most of the other 12 print them so (two series of sheets) | Kept |
| 48 | **Pages that exactly fill a gap between numbered sheets are sheets**, unless they hold a listing (1,500 characters), or, where the label counts all the document's pages, sentences without a figure label | A screen's picture full of words, a sideways sheet read as garbage: US 8 676 707 B2, US 10 392 616 B2. Without the last condition the last claims page of DE 10 2023 124 586 A1 (`43/82`) became a sheet | Kept |
| 49 | **`In der Beschreibung aufgeführte Dokumente`, `Zitate enthalten in der Beschreibung` and `Es folgen 8 Seiten Zeichnungen` make a page text**, as `References cited` does | The last page of European patents in German (EP 3 020 295 B1, EP 4 290 319 B1, EP 2 896 691 B1), the last claims page of DE 20 2023 000 093 U1 had been sheets | Kept |
| 50 | **A publication without drawings has no sheets**: none shows a figure label, and 1,000 words of text or more never speak of a drawing | Three documents of the corpus, all rightly: 22 pages of chemistry of WO 2009/018551 A2 (its claims too), search reports of EP 0 000 017 A1 and EP 0 112 169 A2 | Kept |
| 51 | **German and French terms by the paragraph's language**, told by its function words: they stop at articles, prepositions and verbs; the document's main language wins | 169 documents with German or French paragraphs: terms that start with an article 729 → 9 (whole corpus); 805 signs gained a term, as `der sensor` and `den sensor` no longer count apart, 79 lost one, nearly all false (`4 ep` from `EP 4 290 319`) | Kept |
| 52 | **A sheet read whole by PaddleOCR, with `accurate`** (ADR-0222): its detector finds short labels among line art. Its figure labels (on a line of their own, wider than tall) and its numerals of two digits or more, at confidence 70 or more, take the place of doubtful words; a word read surely stays. In place of the two more Tesseract readings and the second look by PaddleOCR of #28 | 33 documents not looked at while it was made: of the signs missing with `fast`, 92 found instead of 29 (0.20.8), 6 more numbers that the description never names. The two more Tesseract readings had added nothing to it, the second look 3 signs, and 11 more numbers never named on the other 33 documents | Kept |
| 53 | … **turned both ways** where the sheet has no figure label and some text runs up it, or three numbers do under an upright header; the way with the label or the most signs counts | CN 105266953 B sheet 2, drawn sideways under an upright `图2`: read as it is, `106` is `901` at confidence 99; turned, 17 of its 24 signs are right | Kept |
| 54 | … **on digital pages too**, whose drawings are pictures without text | Korean and Japanese publications since about 2005 | Kept |
| 55 | **A sign on most sheets stays if a Chinese, Japanese or Korean description names it** twice or more right after a word, in brackets or in a list after one (`드레인(102, 103)`, `電極１０、１１`); #32 looked for words with spaces around them | The device and its main parts were dropped as page headers in these languages | Kept |
| 56 | **Signs with a capital letter** (`29A`, `122B`; `A` to `H`), if the description names them | 22 documents of the corpus have such signs; the other letters are units and noise (`12V`, `35M`) | Kept |
| 57 | **The header of a sheet printed sideways is a column**, told by the shape of its sheet label; only what stands in that column is no sign | Level with the label stood the whole sheet: amended pages of a register file had none of their signs listed | Kept |
| 58 | **Korean figure labels read again** by PP-OCRv6 where KIPO prints them (left edge, one size): after a stray character or two for `도면` comes the number (`王2a`, `E91g`); a surer reading is a sign | 38 Korean publications: sheets with a figure number 170 → 208 of 225, each document's numbers in order; `FIG. 156` is `15b`. The Korean model reads `52` for 2, 21 and 24. Straightening the slanted type first did not help | Kept |
| 59 | **A figure's digits are read as letters** (`644` as `6AA`, `28` as `2B`) **only away from that number's neighbours**: not within three labels of a figure one or two off | Before, `24` became `2A` wherever a document has a Fig. 2A too: put right in 20 documents (WO 96/12606 A1 Figs. 24 and 28, US 9 977 536 B2 Fig. 24). Looked for anywhere in the document, the neighbours made `2B` of EP 0 804 331 B1 a `28`, which has both | Kept |

## Where it stands

Office and party documents of a file wrapper are read as plain text, by their document type and,
page by page, by their form number. Letters, sequence listings and cited literature carry no form
number; their document type decides. Uncaptioned table grids on scanned pages are looked for only on
text pages, never on drawing sheets or office form pages (see the tables summary, #18).

Reference signs on drawing sheets (1 January 2027, after release 0.20.8, not yet a release): okra
lists 76 % of the signs that the descriptions name three times or more (46 % at 0.20.6, 69 % at
0.20.7, 74 % at 0.20.8), over the 385 documents of the local corpus with drawing sheets and six such
signs or more (4,868 sheets; `scripts/signs_eval.py`, which since ADR-0222 no longer counts the
numbers of claims, examples and sizes; before that it gave 69 % for 0.20.8): 76 % on scanned
Latin-script documents, 81 % on digital ones, 78 % on scanned Chinese, Japanese and Korean ones.
With `accurate`, on every fifth of these documents, 84 % (0.20.8: 77 %). Of the corpus's 6,199 sheets
5,104 have a figure number (82 %; 57 % at 0.20.6, 72 % at 0.20.7), on the fifth read with `accurate`
89 % (83 %). Not reached: signs of a letter and digits (`D1`) or with a dash (`230-1`), handwritten
signs, handwritten and italic figure labels.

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
| 8 | 77c7f5f | `src/pipeline/page/turning.rs:65` |
| 9 | d9bea2f | `src/pipeline/patent/forms.rs:98` |
| 10 | d9bea2f | `src/pipeline/kind.rs:143` |
| 11 | d9bea2f | `src/pipeline/kind.rs:186` (the wrapper type decides before #10) |
| 12 | 496bb71 | `src/pipeline/kind.rs:47` |
| 13 | 496bb71 | `src/pipeline/kind.rs:274` |
| 14 | 11ba8b6 | `src/pipeline/txt/inserts.rs:76` |
| 15 | 32f4ef3 | `src/pipeline/kind.rs:66`, `src/pipeline/page/mod.rs:111` |
| 16 | 32f4ef3 | `src/pipeline/patent/drawings.rs:310` |
| 18 | 55c69ed | `src/pipeline/lang.rs:157`, `src/pipeline/lang.rs:172`, `src/pipeline/kind.rs:251` |
| 19 | 55c69ed | `src/pipeline/patent/drawings.rs:38`, `src/pipeline/patent/drawings.rs:56` |
| 20 | 6c3a2cc | `src/pipeline/content/code.rs:91` (`data`), `src/pipeline/content/code.rs:159` (`regions`) |
| 21 | 6c3a2cc | `src/pipeline/page/mod.rs:288`, `src/pipeline/page/turning.rs:352` (`halftone`), `src/pipeline/page/turning.rs:382` (`numerals_only`) |
| 22 | 55732f1 | `src/pipeline/txt/flow.rs:521` (`code_closed`), `src/pipeline/txt/flow.rs:457` |
| 23 | 55732f1 | `src/pipeline/page/turning.rs:266`, `src/pipeline/page/turning.rs:368` (`sure_numerals`) |
| 24 | 10620ec | `src/pipeline/page/turning.rs:382` (`numerals_only`) |
| 25 | 42d5b5f | `src/pipeline/layout/mod.rs:427` (`describe_drawings`) |
| 25 | 65dce6f | `src/pipeline/patent/drawings.rs:1353` (`sign_list`), `src/pipeline/layout/mod.rs:1618` |
| 26 | 1b8bc07 | `src/pipeline/imaging/lineart.rs:19` (`labels`), `src/pipeline/page/sheet.rs:41` (`recognize`) |
| 27 | b1c59e3 | `src/pipeline/imaging/lineart.rs:120` (`joined_letters`) |
| 28 | 1b8bc07 | `src/pipeline/page/sheet.rs:99` (`skipped_signs`), `src/pipeline/imaging/lineart.rs:34` (`signs`) |
| 30 | 977b285 | `src/pipeline/page/sheet.rs:23` (`MOST`) |
| 31 | 1b8bc07 | `src/pipeline/page/turning.rs:318`, `src/pipeline/page/turning.rs:368` (`sure_numerals`) |
| 32 | 1b8bc07 | `src/pipeline/layout/mod.rs:281` (`describe_drawings`) |
| 33 | 2e329ab, 5b189cc | `src/pipeline/patent/claims.rs:666` (`opens_dependent`), `src/pipeline/layout/mod.rs:1540` |
| 34 | 5b189cc | `src/pipeline/patent/drawings.rs:535` (`figure`) |
| 35 | 5b189cc | `src/pipeline/patent/drawings.rs:1282` (`label_at_edge`), `src/pipeline/page/sheet.rs:41` (`recognize`) |
| 36 | 9c7af46 | `src/pipeline/patent/drawings.rs:1273` (`office_form`) |
| 37 | 9c7af46 | `src/pipeline/page/turning.rs:124` (`Why::Numerals`) |
| 38 | 34604eb, a24775e | `src/pipeline/patent/drawings.rs:1247` (`german_header`), `src/pipeline/patent/drawings.rs:527` (`patent_class`), `src/pipeline/patent/drawings.rs:518` (`print_number`) |
| 39 | a896bbb, 34604eb | `src/pipeline/patent/drawings.rs:984` (`NOT_BEFORE`) |
| 40 | 281c42d | `src/pipeline/patent/inid.rs:49` (`front_page`), `src/pipeline/patent/drawings.rs:1457` (`has_figure_line`) |
| 41 | 9a9098a, f3f04b9 | `src/pipeline/page/turning.rs:133` (`by_label`) |
| 42 | 9a9098a, ccb8b08 | `src/pipeline/page/turning.rs:197` (`turn`), `src/pipeline/assemble.rs:197` (`own_and_read`) |
| 43 | 9a9098a | `src/pipeline/imaging/raster.rs:372` (`SMALL_DRAWING_SHARE`) |
| 44 | 9a9098a | `src/pipeline/patent/drawings.rs:725` (`damaged_fig`), `src/pipeline/patent/drawings.rs:702` (`number_beside`) |
| 46 | f3f04b9, 50828ad | `src/pipeline/page/mod.rs:105` (`upright_figures`) |
| 47 | 9049cb8 | `src/pipeline/patent/drawings.rs:1480` (`settle_labels`) |
| 48 | 9049cb8, f3f04b9 | `src/pipeline/layout/mod.rs:229` (`settle_sheets`) |
| 49 | f3f04b9 | `src/pipeline/patent/drawings.rs:56` (`text_like`) |
| 50 | f3f04b9 | `src/pipeline/layout/mod.rs:152` (`NO_DRAWINGS_WORDS`), `src/pipeline/patent/drawings.rs:938` (`names_drawings`) |
| 51 | 9049cb8 | `src/pipeline/patent/drawings.rs:962` (`prose`), `src/pipeline/patent/drawings.rs:1120` (`reference_signs`) |
