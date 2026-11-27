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

## 4. Open questions for the owner
1. Are XP documents mostly scans (as the A1 pamphlets) or born-digital PDFs from publishers?
2. Does the EPO add a cover page or stamp with the XP number?
3. Tag each bibliography entry and link citations, or just mark where the bibliography starts?
4. Code: how common, and in which form (listings in monospace, pseudo-code)?
5. After papers: which NPL type next (standards, theses, website captures)?

## 5. Benchmark
As for patents: a few XP papers with a known text (the publisher's born-digital PDF or HTML
as reference), gated in `scripts/layout_eval.sh`; plus a check that tags land where they
should (abstract, sections, references) on hand-made expectations.
