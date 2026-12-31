# Amended text: what was tried for struck and underlined words

A record of every heuristic tried for reading marked-up documents (an amended claim set or
description with its deletions struck through and its insertions underlined), in the order
tried, with its measured effect and whether it was kept (owner, 2026-12-14). Compiled from the
decision records (ADR-0139, ADR-0151, ADR-0188) and PROGRESS. Keep it up to date: add a row for every
heuristic tried, kept or not, and refresh the figures with each minor release.

## Scope and how effects were measured

- **Marked-up documents on scanned pages:** the EPO Register's `HWA` documents (`… Amended
  claims with annotations`, `… Amended description with annotations`) and the like. Deleted text
  is written `~~…~~`, inserted text `<ins>…</ins>` (`--critic-markup`, `critic_markup` in the
  settings file: `{--…--}`, `{++…++}`); the claim and numbering rules read the text without the
  markers.
- **Not covered yet:** text marked by colour alone; real born-digital marked-up PDFs and Word
  files to measure #12–#13 on (only test files made for them so far).
- **Measured with:**
  - `scripts/redline_text_eval.py`: seven annotated sets in the corpus (EP 13817261 twice,
    EP 17830981 three times, one of them a description, EP 24943010, EP 25914918), each
    against the clean copy filed the same day. The clean copy is the amended text, or (in a
    Euro-PCT case's claims) the text before amendment, so both readings are compared: struck
    words removed (the new text) and inserted words removed (the old one), the better kept. The
    count is the clean copy's words matched in order (difflib over word sequences, okra's
    markers left out), and the stray words: those in okra's reading but not in the clean copy.
  - The claim count of each set against the baseline (`[[claim N]]` markers).
  - `examples/redline_probe.rs`: one page's words as OCR reads them, struck and underlined
    shown, for looking at single lines.
  - The corpus regression (`scripts/regress.sh`): no document that is not marked up may change.

## The heuristics, in order

| # | Heuristic | Effect (measured or observed) | Kept? |
|---|---|---|---|
| 1 | **Only marked-up documents analysed**: the file name (`HWA`, `annotations`, `annotated`, `redline`, `marked up`, `tracked changes`) or page 1 (`with annotations`, `marked-up copy`, `mit Anmerkungen`, `avec annotations` …) says so; elsewhere an underline is emphasis or a heading | No document outside the seven sets changes in the regression | Kept |
| 2 | **Marks found under each OCR word**: a dark row across 85 % of the word's box or more, gaps between its letters included, at mid-height (struck) or at the baseline (underlined) | Few struck words found: a strike joins the letters and words it crosses, and OCR reads them as one damaged token (`compact optical` → `eempaet-optical`, `and vice versa — or` → `and-viee-versa—or`), whose box no longer matches the line; unmatched words 1,629 → 1,621 only. Serifs and letter tops along a row passed for underlines | Replaced by #4 |
| 3 | #2 with 95 % of the box | Fewer serif underlines, the struck words still unread | Replaced by #4 |
| 4 | **Lines found in the page image first**: runs of ink (grey below 170: annotations are often printed grey), a one-pixel gap bridged, rows one under the other merged, at most 5 rows thick, mostly white two rows above and below (not a stroke inside a letter, not a filled box) | Struck passages found whole, whatever OCR makes of them | Kept |
| 5 | **The lines erased in a copy that OCR reads**, the PDF showing the scan unchanged; each word marked by a line under half its width or more: through its middle (struck), at its baseline down to a third of its height below (underlined) | Struck claims read at all: whole pages of EP 24943010 and EP 25914918 had been lost | Kept |
| 6 | #4–#5 with lines from 36 pixels (at 300 dpi) and whole rows erased | Serifs and letter tops touching along a row inside a word (`see`, `nn`) make runs of 40–80 pixels; erasing them spoilt the OCR throughout (`see` → `scc`), and erasing whole rows cut struck letters in two | Dropped |
| 7 | **Lines of 100 pixels or more** (about two short words: a strike or underline crosses the white between words) | The `scc` misreadings gone; a struck word narrower than that alone on its line is missed | Kept |
| 8 | **Column-selective erasing**: in each column of a line its pixels go unless a letter's stroke runs on just above or below | Struck letters keep their stems; OCR of struck passages readable (`~~an~~ ~~eyepiece~~ ~~(310)~~ ~~configured~~ …`) | Kept |
| 9 | **Runs written as one**: struck or inserted words next to each other, over line and paragraph joins, one `~~…~~` or `<ins>…</ins>`; the rules (claims, numbering) read the text without the markers | Claim counts unchanged or higher (EP 25914918 13 → 24 claims); no `[[claim N]]` lost to a marker before its number | Kept |
| 10 | **Measuring against one direction only** (struck words removed, compared with the clean copy) | EP 24943010 and EP 25914918 seemed to lose hundreds of words: their clean copy is the text before amendment (a Euro-PCT case's `CLMS`); the evaluation now compares both readings | Replaced (evaluation) |
| 11 | **No thickening of dithered pages in marked-up documents**: the grey print of the Register's annotated copies passes the dithered-scan test (ADR-0038), and closing its pinholes merged the letters (`A control apparatus` → `A eontrol apparatus`, `according` → `awordmg`) | Matched words 14,087 → 15,221, stray words 1,677 → 235; EP 17830981's annotated description 758 → 1,783 words matched | Kept |
| 12 | **Born-digital pages: the PDF's own lines**: in a marked-up document, the page's thin horizontal vector paths are its strikes and underlines (none meeting a vertical rule at an end: a table's grid); words marked as on scans | Test file (drawn strikes and underlines in Courier claims): every mark right, CriticMarkup too, nothing marked under another name; no real file yet | Kept |
| 13 | **Word files read directly**: `w:del` / `w:ins` (and moves) exact, Word's list numbers rebuilt from `numbering.xml`, a wholly deleted or inserted paragraph's number marked with it; a word changed in part written as the old word struck and the new one inserted | Test file (claims in a Word list, a word replaced, a claim deleted, one inserted): numbers, marks, claims and claim tree right; no real file yet | Kept |
| 14 | **Office and party documents too, as formatting** (ADR-0188): an examiner's communication strikes the features a citation lacks and underlines the passages it relies on, a reply underlines its headings. Their lines are found as in #4, but kept only when they end where the words they mark end, within a letter's height (a form's field lines and a table's rules run on past their words), and not under fewer than three letters; written `~~struck~~` and `<u>underlined</u>`, whatever the CriticMarkup setting | Of the 140 office and party documents of the regression, 115 read as before and 21 gained marks, each checked on its page (headings, links, quoted passages underlined; features struck in two search opinions and an annex). Open: a letter under a strike reads less well (`head` → `hoad`), an erased underline may change one (`immersive` → `immersiye`) | Kept |
| 15 | **One role per line, by majority**: a line marks all its words the same way, struck or underlined, as most of them see it (in any document) | An underline under `may` is no longer a strike where the descender lifts the box; the marked-up description that changed lost a wrong strike (`is`, underlined on the page) | Kept |
| 16 | #14's box test **narrowed**: the twin line that makes a line a box's edge must mark no words of its own (PLAN 55). A justified paragraph's struck lines are as long as each other and were all taken for box edges, so nothing was erased and the lines were not read at all | A search opinion's six struck lines, lost without a word before, are read and marked | Kept |
| 17 | **Light grey print darkened for OCR** in marked-up documents: a stroke whose darkest pixel lies between 110 and 205 is stretched to black, black print and its smoothed edges stay (the Register prints coloured insertions grey, 160 of 255; OCR's one threshold a page takes them for paper) | One annotated claim set gains every inserted reference sign (`(100)`, `(140)` …), and its claims, broken at the gaps, are whole again. In another the underline of an inserted space, too short for a rule, was then read as `_` (`plate_(20)`, 13 times): taken off (`spaced`) | Narrowed by #21 |
| 18 | #8 with **every underline's columns erased whole**, for the dots and dashes that letters standing on the line leave under a word (Tesseract dropped a whole line for them) | That line back; but where the line lies lower, the tails of semicolons went with it: `;` read `:` about 40 times on one page | Narrowed by #19 |
| 19 | #18 **only where the underline lies at the letters' feet**: a letter's stroke ends on it in 5.5 % of its columns or more (0.07–0.09 measured there, 0.04 at most where only commas reach the line) | The line back, the semicolons as before | Kept |
| 20 | **The bars of struck `e`s**: a strike at the height of the bar takes it along (`usor`, `imago`, `modoe`). A struck word that is not English and becomes one English word when some of its `o`s and `c`s (`oe`, `eo`) are read `e` is rewritten; of several, the one on the page; ten rare words (`tho`, `boing`) count as none. English pages only | Struck words misread on the 26 pages of PLAN 55: 15 → 7, with #16 bringing six struck lines more | Kept |
| 21 | #17 **only on pages with light grey print**: ten letters' worth or more of connected strokes, 15 pixels high, with nothing darker than 140 in them (a struck line, whose letters hang together, counts for as many letters as it is wide); print between 110 and 140 stays as it is, OCR reads it (a coloured insertion at 133). Measured at the merge, set by set: on black and white scans #17 blackened loose dots and smoothed edges. Pages with light grey print have 20 such strokes or more, at 163; the scans 8 at most, at about 120 | Two sets with light grey print keep all they gained; one set of claims 174 → 131 words not in the dictionary and the numbers of its eight deleted claims back, another its marker of claim 9 | Kept |

## Where it stands

- **Seven annotated sets (2026-12-14, #1, #4, #5, #7–#9, #11):** words of the clean copies
  matched, before the work on marked-up documents → now: 12,739 → 15,221 (+19 %); stray words
  1,630 → 235. With #1–#9 alone (pages thickened): 14,087 and 1,677 (EP 24943010 and
  EP 25914918: pages of struck claims read at all).
- **The annotated documents of the corpus (2026-12-25, #16–#20):** stray words of the better
  reading 694 → 632; in one claim set with light grey insertions, words of the clean copy
  matched 1,895 → 2,016 of 2,017. In one set, 8 fewer (a claim's number, struck and replaced in
  one token, read worse; put right by #21).
- **Open:** real born-digital marked-up PDFs and Word files to measure #12–#13 (a PDF drawing
  many lines as one path is not read by #12; Word's tables, footnotes and style-based numbering
  not by #13); a struck word narrower than the shortest line (#7); grey struck pages partly
  missed; a struck word and the inserted word after it still read as one token now and then.
  The dithered-scan test does take other grey scans for dithered ones, harmlessly
  (`docs/DITHERING.md`, 2026-12-14).
- **A Word file as reference (2026-12-16):** the EP Register publishes applicants' Word files.
  In one file wrapper, the amended description in Word (clean) against okra's text of its
  scanned clean copy (`DESCABEX`) and of its marked-up copy (`DESC-HWA`): 99.3 % of the words
  agree in both (the rest mostly display equations, objects in Word, and OCR slips such as
  `Al` for `AI`). It measures no mark: the description's one amendment, an inserted sentence,
  is a blank on the Register's black-and-white image of the marked-up copy, beside a change
  bar in the margin (coloured insertions lost in its conversion, it seems), and nothing is
  struck. okra marks nothing there, rightly. Open: whether other marked-up copies lose their
  insertions so; a blank beside a change bar could be marked as text the image does not show.

## Lessons

- **Find the marks before reading the words.** A strike changes what OCR reads, so marks
  looked for under OCR's words (#2–#3) came too late: the words were already merged and
  misread. Taking the lines out of the image first made the struck text readable at all.
- **An eraser is a filter on OCR's input: measure it on the OCR, not on the lines found.**
  Shorter lines (#6) found more marks and spoilt the text around them; the threshold was set by
  what the OCR read afterwards.
- **An old remedy can be the next problem.** The thickening of dithered scans was right for the
  scans it was made for; the annotated copies' grey print passed its test and lost more words to
  it than to every strike and underline together (#11).
- **Check which text the reference holds.** A clean copy filed the same day is not always the
  amended text; measuring one direction only (#10) showed losses that were gains.

## Appendix: where the kept heuristics are

Each kept heuristic of the table above with the commit that introduced it (`git show HASH`) and
where it is implemented now (line numbers as of the commit that last updated this appendix;
later changes move them).

| # | Commit | Where |
|---|---|---|
| 1 | 594fc9a | `src/pipeline/kind.rs:101` (`marked_up`), `src/pipeline/mod.rs` (`Plan::marked_up`) |
| 4 | 594fc9a | `src/pipeline/content/redline.rs:126` (`rules`) |
| 5 | 594fc9a | `src/pipeline/content/redline.rs:318` (`marks`), `src/pipeline/mod.rs` (OCR of the erased copy) |
| 7 | 594fc9a | `src/pipeline/content/redline.rs:41` (`MIN_RUN`) |
| 8 | 594fc9a | `src/pipeline/content/redline.rs:195` (`erased`) |
| 9 | 594fc9a | `src/pipeline/txt/mod.rs:296` (`marked_line`), `src/pipeline/txt/mod.rs:334` (`finish_marks`), `src/pipeline/txt/mod.rs:283` (`visible_text`) |
| 11 | 594fc9a | `src/pipeline/page/mod.rs:46` (`dithered`, not for `plan.marked_up`) |
| 12 | 55c69ed | `src/pipeline/content/redline.rs:230` (`vector_rules`), `src/pipeline/page/born_digital.rs:65` |
| 13 | 55c69ed | `src/pipeline/docx.rs:187` (`parse`), `src/pipeline/docx.rs:63` (`lists`), `src/pipeline/docx.rs:322` (`words`), `src/pipeline/docx.rs:444` (`docx_text`) |
| 14 | 73b50cc | `src/pipeline/content/redline.rs:255` (`fitted`), `src/pipeline/mod.rs:137` (`Plan::reads_marks`) |
| 15 | 73b50cc | `src/pipeline/content/redline.rs:318` (`marks`) |
| 16 | 7886e2f | `src/pipeline/content/redline.rs:255` (`fitted`, `boxed`) |
| 17 | 7886e2f | `src/pipeline/content/redline.rs:89` (`darkened`), `src/pipeline/page/reading.rs:84`, `src/pipeline/content/redline.rs:387` (`spaced`) |
| 19 | 7886e2f | `src/pipeline/content/redline.rs:195` (`erased`, `at_feet`) |
| 20 | 7886e2f | `src/pipeline/content/redline.rs:423` (`barred`) |
| 21 | 24f0003 | `src/pipeline/content/redline.rs:68` (`light_letters`) |
