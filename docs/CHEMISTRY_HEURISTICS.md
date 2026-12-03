# Chemistry heuristics: what was tried

A record of every heuristic tried for reading chemistry in patent documents, in the order tried,
with its measured effect and whether it was kept (owner, 2026-12-03). Compiled from the decision
records (ADR-0033, ADR-0046, ADR-0051, ADR-0076, ADR-0077, ADR-0097) and PROGRESS; no new tests. Keep it up
to date: add a row for every heuristic tried, kept or not.

## Scope and how effects were measured

- **Formulas in running text** (`C₁-C₆ alkyl`, `NH₄Cl`, `SO₂Cl₂`) are the subject so far: OCR
  reads them as one line of same-size letters and turns subscripts into letters and marks
  (`Ci-Cs`, `NH,Cl`). Chemical **structures** drawn in figures (SMILES, Markush/CXSMILES) are
  planned (PLAN item 12) but not started: the owner wants to understand the cost of a
  structure-recognition model first.
- **Samples:** six chemistry patents in the local corpus (`tests/corpus/chemistry/`, not
  cleared for publication) and US 2010/0282467 A1 (public: a page excerpt is in the public
  regression set). Effects were measured by counting corrected formula words and checking them
  against the page images, and by the 140-file regression (no change outside formulas).
- One trial set: the 39 carbon ranges on pages 5–9 of WO2005011681A1 (OCR alone: 2 of 39 right).

## The heuristics, in order

| # | Date | Heuristic | Effect (measured or observed) | Kept? |
|---|---|---|---|---|
| 1 | 11-26 | `log,(` (subscript 2 read as a comma) left as read | A guess could be wrong elsewhere | Not repaired (then #4) |
| 2 | 11-28 | **Formula lines tagged** `[[formula (N)]]`: a line set apart (indented, or numbered at the right), not prose, with a relation or operator | Display formulas marked so readers check them; eval scores unchanged | Kept |
| 3 | 11-29 | **Multi-line formulas as one region** (fractions, sums, matrices across blocks; lone equation numbers) | ICASSP paper: ten equations as ten tagged blocks; a chart axis no longer passes | Kept |
| 4 | 12-01 | `log` + one stray mark + `(` → `log₂(` / `logₑ(` / `log₁₀(` by the mark (owner: the base is 2, e or 10 in the vast majority of cases) | US5913228's `log₂` lines right | Kept |
| 5 | 12-02 | Enlarging the formula word before OCR (1×, 3×, 5×) | `Cy-C3`, `Cy-Cs`: no better; subscripts are 15–26 px tall at 300 dpi | Dropped |
| 6 | 12-02 | PaddleOCR (`chi_sim`) on formula words | All 39 trial ranges right, two-digit ones too; but loads an ONNX model for Latin documents | Not adopted; candidate for a `--chem` option (owner) |
| 7 | 12-02 | **Subscripts read again glyph by glyph** (`repair::subscripts`): for words that look like garbled formulas (carbon ranges; `CH`/`NH`/`SO`/`CF`/`CO`/`Cl` + a mark), glyphs 0.5–0.85 as tall as the word's tallest, on its baseline, each read alone as a digit at 2×, 3×, 4×; kept only when the readings agree and one reaches confidence 85 | 427 formula words corrected in the six chemistry patents (`C₁-C₆` 85×, `C₁-C₄` 47×, `NH₂`, `SO₂Cl₂`, `NH₄OH`, `CH₃CN`, `CF₃` …); no wrong digit found on the page images; no other file changed | Kept |
| 8 | 12-02 | Glyphs as low as 0.4 of the word's height counted as subscripts | A comma read as `3` (`CF₃CO₂,`) | Changed to 0.5 (part of #7) |
| 9 | 12-02 | A two-digit subscript read as one word | Digits right, but confidences 0–46 even for a clean `1`: no check possible | Dropped |
| 10 | 12-02 | A position rule against commas | Excluded this document's low subscripts | Dropped |
| 11 | 12-02 | Skipping the word's last mark as punctuation | In `C3-C,` the `,` is the subscript 6 | Dropped |
| 12 | 12-02 | A confidence threshold alone | Drops every correct `4` (Times' small 4: 97 at 2×, 14 at 3×) | Dropped (agreement across scales kept) |
| 13 | 12-02 | **A number takes as many marks as it has digits** (`C,-C,,` is `C₁-C₂₀`) | No spurious comma after `C₁-C₂₀` (200× in US 2010/0282467 A1) | Kept |
| 14 | 12-02 | A full-size `C1-C6` (capacitors) left alone | No subscripts there: unchanged | Kept (by design of #7) |
| 15 | 12-03 | **Superscripts of R-group labels read again glyph by glyph** (`repair::superscripts`): `R`/`Q` + one or two marks (`R’`, `R%`, `R®`, `R?`, `NR®R’`); glyphs 0.4–0.75 as tall as a capital, at the capitals' top and well above the baseline, read alone as digits (same agreement rule as #7) | ≈ 350 labels in three documents (US 2010/0282467 A1 ≈ 230, WO2005011681A1 ≈ 120: `R¹`–`R¹⁰`, `Q¹`, `Q²`, `R¹R²C=CR³R⁴`); no wrong digit on the page images; real primes (`NR′R″`) kept | Kept |
| 16 | 12-03 | Chemistry pages only: three chemistry words (`alkyl`, `aryl` …) | WO2005011681A1's group list page (no such words) not repaired: 50 labels left | Widened (#17) |
| 17 | 12-03 | … or four group labels with a non-digit mark on the page | 17 labels left there; no file outside chemistry changed (full-size `R1`, `R2` don't count) | Kept |
| 18 | 12-03 | **R subscripts** (`Rs`, `Ry` → `R₅`) through #7, on chemistry pages only (`Rs` is a series resistor elsewhere) | 15 × `R₅` in US12304903B2, matching the drawings' `R₅` | Kept |

## Known gaps and what is queued

- **Superscripts dropped by OCR** (`R is` for `R⁵ is`: no mark left to replace) or not read surely (`R®` for `R⁹`) stay as read; superscripts on other letters (`X¹`, `L²`, `Z⁻`) are not handled.
- **`S(O)₂`:** the subscript falls outside the word box OCR gives; not handled.
- **Some two-digit subscripts stay garbled** (a `0` read alone is rarely sure).
- **`--chem` option with PaddleOCR for formula words** (owner): later.
- **Chemical structures** (PLAN item 12): SMILES for plain structures, CXSMILES for Markush
  structures, from a structure-recognition model (MolScribe or DECIMER, not OSRA: GPL); no model
  download until the owner decides on the cost (~100–400 MB, ~0.5–1 GB memory, ~0.3–3 s per
  structure).

## Lessons

- **Check every repair against the page images**: a repair that guesses is worse than OCR's
  visible error. Every kept rule writes a digit only when sure, else leaves the word as read.
- **Rules that looked general broke on one document** (#10, #11, #12): the samples differ in
  fonts (Times' small `4`), subscript height and punctuation; each rule was tried on all six.
