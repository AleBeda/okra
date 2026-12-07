# Document and page kinds: what okra treats as patent text

A record of every heuristic tried for deciding which documents and pages get okra's patent rules —
claims and the claim tree, paragraph-label repairs, embodiments, drawing sheets, the numbering
check — in the order tried, with its measured effect and whether it was kept (owner, 2026-12-07).
Compiled from the decision records (ADR-0071, ADR-0127, ADR-0128, ADR-0129, ADR-0131, ADR-0132, ADR-0133) and PROGRESS.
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

## Where it stands

Office and party documents of a file wrapper are read as plain text, by their document type and,
page by page, by their form number. Letters, sequence listings and cited literature carry no form
number; their document type decides. Not reached: a reference list with a figure-label line on
the same page (EP 1 758 005 A1).

## Appendix: where the kept heuristics are

Each kept heuristic of the table above with the commit that introduced it (`git show HASH`) and
where it is implemented now (line numbers as of the commit that last updated this appendix; later
changes move them).

| # | Commit | Where |
|---|---|---|
| 2 | c1d3500 | `src/pipeline/kind.rs:55`, `src/pipeline/kind.rs:16` |
| 3 | c1d3500 | `src/pipeline/txt.rs:900` |
| 4 | 888adca | `src/pipeline/patent/forms.rs:14`, `src/pipeline/txt.rs:912` |
| 5 | 888adca | `src/pipeline/mod.rs:216` |
| 7 | 77c7f5f | `src/pipeline/patent/drawings.rs:43` |
| 8 | 77c7f5f | `src/pipeline/mod.rs:405` |
| 9 | d9bea2f | `src/pipeline/patent/forms.rs:98` |
| 10 | d9bea2f | `src/pipeline/kind.rs:76` |
| 11 | d9bea2f | `src/pipeline/kind.rs:119` (the wrapper type decides before #10) |
| 12 | 496bb71 | `src/pipeline/kind.rs:47` |
| 13 | 496bb71 | `src/pipeline/kind.rs:187` |
