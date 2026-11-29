# Non-patent literature (EPO "XP" documents): design draft

Owner request (2026-11-27): EPO prior art often includes non-patent literature, numbered
`XP…`: scientific papers, standards, website screenshots, theses and more. First target:
**scientific papers**. Examples to come from the owner; this draft is to be checked against
them before any code.

## 1. Recognise a paper (per document, in `plan`)
A document kind next to the page kinds: `Patent` (today's behaviour) or `Paper`.
- Strong: file name starting `XP` + digits; the EPO's `XP…` stamp on page 1.
- Paper signals: `Abstract`, `Keywords`, `Introduction`, `References`/`Bibliography`,
  DOI, journal/conference running header, author affiliations, `©`; numbered sections.
- Patent signals: INID codes `(11)` `(21)` `(22)`, kind codes (`A1`, `B2`), `[0001]`
  paragraph numbers, claims, `Fig. 1` sheets.
- Paper → the patent-specific steps are switched off: claims and claim tree (a numbered
  list must not become claims), drawing sheets with reference-sign legends, cover-page
  numbering, paragraph-number repair.

## 2. Layout of papers
- Two-column journal pages: the existing column reading order applies (OCR'd and born-digital).
- Page numbers often don't start at 1 (`1234`–`1245`): printed labels as today, but no
  "cover page" logic; a journal header with the volume/issue/pages range is a running
  header.
- No paragraph numbers: paragraphs from indentation and gaps (as for other non-numbered
  pages); hyphenation as today.
- Footnotes (small type at the page bottom): later; first keep them out of the paragraph
  they interrupt.

## 3. Tags (milestones, like `[[page N]]`)
- `[[abstract]]` where the abstract begins (heading `Abstract`, or the first block after the
  authors on page 1); `[[keywords]]` likewise.
- `[[section 3.2]]` before each numbered heading, with its number as printed: `1`, `3.2.1`,
  `II`, `II.B`, `A.1`, `Appendix A`; unnumbered standard headings (`Introduction`,
  `Conclusion`, `Acknowledgements`) get `[[section]]`. Hierarchy from the number's depth.
- `[[references]]` where the bibliography begins (`References`, `Bibliography`, `Literature
  cited`, `Literatur`, `Références`, `参考文献` …). The declaration line tells the reader:
  what follows is the list of cited works, whose words are not this document's content.
  Later perhaps `[[ref 12]]` per entry, to link `[12]` citations in the text.
- **Code:** `[[code]] … [[end code]]` in `.txt`, a fenced block in `.md`; inside, line
  breaks and indentation are kept (no joining, no dehyphenation). Detection: born-digital:
  monospace fonts (`Courier`, `Mono`, `Consolas` …); scans: lines dense in `{ } ( ) ; = < >`,
  keyword-led lines (`for`, `if`, `return`, `def`, `int`, `#include`), consistent indentation.
- **Figures and photos:** left alone. OCR words inside photos are noise: dropped from the
  text files (kept in the PDF layer). Captions (`Fig. 3.`, `Figure 3:`, `Table 2`) kept and
  marked `[[figure 3]]` / `[[table 2]]`. Mermaid only for an obvious flowchart (a stricter
  confidence gate than on patent drawing sheets).
- Formulas: OCR of display equations is mostly noise; perhaps `[[formula]]` placeholders
  later.

## 4. Owner's answers (2026-11-27) and what they change
1. **Old XP documents are scans (some bad), newer ones born-digital, the newest PDF/A: focus
   on recent ones.** So the main path is born-digital, where the PDF says more than OCR
   can: font size and weight (headings, captions, footnotes), font name (monospace code),
   exact reading order within columns. `Glyph` gets the font size, weight and a monospace
   flag from pdfium. PDF/A-*a* (accessible) files may carry a structure tree (headings,
   paragraphs, figures, tables, code): use it where present, layout heuristics where not
   (PDF/A-*b* has no tags). Scans keep today's OCR path plus the paper tags where the
   heuristics find them.
2. **Old ones may have the XP stamp in the pixels or as an overlay; new ones none.** Stamp
   lines are dropped like running headers (an overlay is an overlay page, ADR-0037); the
   document kind can't rely on the stamp, so the file name and the content signals decide.
3. **No bibliography parsing: mark the section** with `[[references]]` so LLMs can weigh it
   down, without deleting or blanking anything.
4. **Code in about 1 paper in 20, depending on the field:** worth the `[[code]]` block, with
   monospace detection on born-digital files first.
5. **Next NPL type: standards** — hundreds of pages, few drawings, many tables. Implication
   for later: table recognition (born-digital: cell positions → Markdown tables in `.md`,
   aligned rows in `.txt`) and deep clause numbering (`5.3.2.1`), which the `[[section]]`
   tags of papers already prepare.

## 5. Samples requested from the owner (2026-11-27)
Into `tests/corpus/npl/` (gitignored like the rest of the corpus):
- 3–5 **recent born-digital papers**, among them
  - a **two-column journal paper**, and
  - one with **program code** (listings or pseudo-code);
- if possible, one **PDF/A** file (ideally PDF/A-*a*, with a structure tree);
- one **older scan**, for comparison.

## 6. Benchmark
As for patents: a few recent (born-digital) XP papers with a known text (the publisher's born-digital PDF or HTML
as reference), gated in `scripts/layout_eval.sh`; plus a check that tags land where they
should (abstract, sections, references) on hand-made expectations.

## 7. Corpus survey (2026-11-29) and work plan
Owner's samples in `tests/corpus/npl/` (gitignored): 13 scientific papers, 3 standards
(ISO/IEC, 3GPP; tagged Word PDFs), 1 thesis (235 p.), 1 article, 1 book (215 p.),
2 datasheets (278 and 384 p.). Papers: 10 born-digital (IEEE two-column with Roman sections,
Springer and MDPI single-column with decimal sections, LaTeX), 3 scans (iText-wrapped, the
EPO stamp `XP-002464573` on page 1). Only XP_34155405 is tagged (Word).

**Working set** (most useful, varied): born-digital XP_32617066 (ICASSP two-column, many
numbered equations), XP_11856392 (IEEE Access, Roman sections, running header/footer,
5-digit page numbers), XP_36894465 (Springer, decimal sections to 3 levels, footnotes,
long references), XP_93277307 (MDPI, `References 1.` inline, algorithms); scan XP_2464573;
standards XP_30277541 (XML schema listings = code), XP_51475140 (3GPP, clauses, tables).
Thesis, book and datasheets: later, by sampled pages.

**What today's output gets right:** reading order of two-column pages; printed page numbers
on simple footers (ICASSP 2129–2133); formulas with a number on the same line; no false
claim, drawing-sheet or cover tags on papers (patent features don't fire).

**What's wrong, by priority:**
1. *Headings run into the paragraph* (`I. INTRODUCTION When using…`, `2.1 What is …`):
   born-digital headings need the font (size, bold) — `Glyph` has only char and box.
   → read font size, weight and monospace flag from pdfium per character.
2. *Tags:* `[[section N]]` (`I`, `II.B`, `2.3.1`), `[[abstract]]` (`Abstract`, `ABSTRACT`,
   `Abstract:`/`Abstract—`), `[[keywords]]` (`Keywords`, `Index Terms—`, `Author Keywords`),
   `[[references]]` (`REFERENCES`, `References`, `6. REFERENCES`, also `References 1.` run in).
3. *Running headers/footers and page numbers of journals:* `VOLUME 9, 2021 75189`,
   `K. B. Min, J. Seo: Efficient Typing…`, `Multimed Tools Appl (2015) 74:6709–6728`,
   `Sensors 2023, 23, 1234 2 of 18`: kept in the text today, and page labels fall back to
   1, 2, 3 (5-digit and `n of m` numbers not recognised).
4. *Footnotes interrupt paragraphs* mid-sentence (funding notes, author notes): small type
   at a column bottom → out of the paragraph, after it, marked `[[footnote]]`.
5. *Multi-line formulas fall apart* (fractions, sums, matrices; the number `(3)` on its own
   line): group a whole non-prose region between prose lines into one formula.
6. *Separate accents* from TeX (`Tel´ ecom`, `Universite ´`): merge a spacing accent glyph
   with the letter under it (`é`).
7. *Code:* monospace runs (XML schema in ISO standards, algorithms) → `[[code]]` blocks with
   line breaks and indentation kept.
8. *Document kind* (`XP` file name or stamp; paper signals) — mostly for the declaration
   line and to keep patent heuristics off; not urgent since they don't fire.
9. *Standards:* tables, clause numbering to 4–5 levels, `downloaded by EPO` stamp line.

**Done 2026-11-29:** steps 1–2 (font style, headings and tags, ADR-0047; hidden clipped
text skipped), 3 (running headers/footers, journal page numbers, ADR-0048), 4 (footnotes,
ADR-0049), 5 (multi-line formulas, ADR-0051), 6 (TeX accents, ADR-0050); the text files'
header now explains only the markers used; 7 (code blocks from monospace fonts, ADR-0053). 8 (document kind, ADR-0056); 9 (standards: contents, syntax tables, ruled and open tables, EPO stamp: ADR-0054, ADR-0055).

Steps 1–2 first (most value for LLM readers), then 3–4, then 5–7; each gated by a small
tag benchmark (hand-made expected tags per working-set paper) plus the patent eval gates.
