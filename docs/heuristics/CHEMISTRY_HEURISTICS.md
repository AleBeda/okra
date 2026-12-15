# Chemistry heuristics: what was tried

A record of every heuristic tried for reading chemistry in patent documents, in the order tried,
with its measured effect and whether it was kept (owner, 2026-12-03). Compiled from the decision
records (ADR-0033, ADR-0046, ADR-0051, ADR-0076, ADR-0077, ADR-0097) and PROGRESS. Keep it up to
date: add a row for every heuristic tried, kept or not.

## Scope and how effects were measured

- **Formulas in running text** (`C₁-C₆ alkyl`, `NH₄Cl`, `SO₂Cl₂`): OCR reads them as one line
  of same-size letters and turns subscripts into letters and marks (`Ci-Cs`, `NH,Cl`).
- **Markush text** (owner, 2026-12-03): the definitions of a generic formula's groups
  (`wherein R¹ is H or C₁-C₆ alkyl; R² is …`, `NR⁶R⁷`, `R¹R²C=CR³R⁴`). OCR turns the group
  labels' superscripts into marks (`R%`, `R®`, `R’`) and their subscripts into letters (`Rs`).
- Chemical **structures** drawn in figures (SMILES; Markush structures as CXSMILES) are a future
  development (PLAN item 12, owner): they need a structure-recognition model, whose cost the owner
  wants to understand first.
- **Samples:** five chemistry patents in the local corpus (`tests/corpus/chemistry/`, not
  cleared for publication) and US 2010/0282467 A1 (public: a page excerpt is in the public
  regression set). Markush text: WO2005011681A1 (claims and definitions), US 2010/0282467 A1
  (olefin formulas, catalyst ligands), US12304903B2 (`R₅`). Effects were measured by counting corrected formula words and checking them
  against the page images, and by the 140-file regression (no change outside formulas).
- One trial set: the 39 carbon ranges on pages 5–9 of WO2005011681A1 (OCR alone: 2 of 39 right).

## The heuristics, in order

| # | Heuristic | Effect (measured or observed) | Kept? |
|---|---|---|---|
| 1 | `log,(` (subscript 2 read as a comma) left as read | A guess could be wrong elsewhere | Not repaired (then #4) |
| 2 | **Formula lines tagged** `[[formula (N)]]`: a line set apart (indented, or numbered at the right), not prose, with a relation or operator | Display formulas marked so readers check them; eval scores unchanged | Kept |
| 3 | **Multi-line formulas as one region** (fractions, sums, matrices across blocks; lone equation numbers) | ICASSP paper: ten equations as ten tagged blocks; a chart axis no longer passes | Kept |
| 4 | `log` + one stray mark + `(` → `log₂(` / `logₑ(` / `log₁₀(` by the mark (owner: the base is 2, e or 10 in the vast majority of cases) | US5913228's `log₂` lines right | Kept |
| 5 | Enlarging the formula word before OCR (1×, 3×, 5×) | `Cy-C3`, `Cy-Cs`: no better; subscripts are 15–26 px tall at 300 dpi | Dropped |
| 6 | PaddleOCR (`chi_sim`) on formula words | All 39 trial ranges right, two-digit ones too; but loads an ONNX model for Latin documents | Not adopted; candidate for a `--chem` option (owner) |
| 7 | **Subscripts read again glyph by glyph** (`repair::subscripts`): for words that look like garbled formulas (carbon ranges; `CH`/`NH`/`SO`/`CF`/`CO`/`Cl` + a mark), glyphs 0.5–0.85 as tall as the word's tallest, on its baseline, each read alone as a digit at 2×, 3×, 4×; kept only when the readings agree and one reaches confidence 85 | 427 formula words corrected in the six chemistry patents (`C₁-C₆` 85×, `C₁-C₄` 47×, `NH₂`, `SO₂Cl₂`, `NH₄OH`, `CH₃CN`, `CF₃` …); no wrong digit found on the page images; no other file changed | Kept |
| 8 | Glyphs as low as 0.4 of the word's height counted as subscripts | A comma read as `3` (`CF₃CO₂,`) | Changed to 0.5 (part of #7) |
| 9 | A two-digit subscript read as one word | Digits right, but confidences 0–46 even for a clean `1`: no check possible | Dropped |
| 10 | A position rule against commas | Excluded this document's low subscripts | Dropped |
| 11 | Skipping the word's last mark as punctuation | In `C3-C,` the `,` is the subscript 6 | Dropped |
| 12 | A confidence threshold alone | Drops every correct `4` (Times' small 4: 97 at 2×, 14 at 3×) | Dropped (agreement across scales kept) |
| 13 | **A number takes as many marks as it has digits** (`C,-C,,` is `C₁-C₂₀`) | No spurious comma after `C₁-C₂₀` (200× in US 2010/0282467 A1) | Kept |
| 14 | A full-size `C1-C6` (capacitors) left alone | No subscripts there: unchanged | Kept (by design of #7) |
| 15 | **Superscripts of R-group labels read again glyph by glyph** (`repair::superscripts`): `R`/`Q` + one or two marks (`R’`, `R%`, `R®`, `R?`, `NR®R’`); glyphs 0.4–0.75 as tall as a capital, at the capitals' top and well above the baseline, read alone as digits (same agreement rule as #7) | ≈ 350 labels in three documents (US 2010/0282467 A1 ≈ 230, WO2005011681A1 ≈ 120: `R¹`–`R¹⁰`, `Q¹`, `Q²`, `R¹R²C=CR³R⁴`); no wrong digit on the page images; real primes (`NR′R″`) kept | Kept |
| 16 | Chemistry pages only: three chemistry words (`alkyl`, `aryl` …) | WO2005011681A1's group list page (no such words) not repaired: 50 labels left | Widened (#17) |
| 17 | … or four group labels with a non-digit mark on the page | 17 labels left there; no file outside chemistry changed (full-size `R1`, `R2` don't count) | Kept |
| 18 | **R subscripts** (`Rs`, `Ry` → `R₅`) through #7, on chemistry pages only (`Rs` is a series resistor elsewhere) | 15 × `R₅` in US12304903B2, matching the drawings' `R₅` | Kept |
| 19 | `Y` as a garbled `¹` (`RY,` → `R¹,`) after any group letter | All-caps words (`MEMORY`, `CARRY`) counted as labels and opened the chemistry gate on an electronics patent (US4041467; nothing rewritten: no raised digit) | Narrowed (#20) |
| 20 | … `Y` only after a free-standing `R`/`Q` (word start, `(`, `-`, or right after another label: `R°RY®` is `R⁹R¹⁰`); dropping `Y` altogether lost 5 right `R¹` and one `R⁹R¹⁰` in two documents | `MEMORY`, `CARRY` no longer labels; every `RY` repair kept (outputs identical to before) | Kept |
| 21 | **Non-prose spots read again with PaddleOCR** (ADR-0105; all text pages, not chemistry only): lines with a likely misread symbol word re-read by PaddleOCR, merged word by word | In chemistry: NMR couplings `J=8.42` (read `/=8.42`, `7=12.01`), `δ` for `8`/`5`, `μm`, `1-methyl-1H-pyrazol` (`14-pyrazol`), `c-Kit` (`c¢-Kit`), `cis` (`c¢is`), `-(CH2)m-N=C=D`; okra's own sub- and superscript repairs are protected from it | Kept: PP-OCRv5 Latin in `fast`, PP-OCRv6 medium in `accurate` (ADR-0106) |
| 22 | **Owner's reviews of four EP scans** (silver truth): okra's leading chemistry errors are `l→i` in names (43: `alkyi`, `chioroform`, `dimethyiformamide`), `l→!` (`ethy!`), `l→t` (`thiazote`), braces for brackets in names (`{3-…}`), names split at line ends (`2- methoxyethyl`) | Next: chemical names decomposed into their parts (owner's idea, like German compounds) to repair such slips | Done: #23–#29 |
| 23 | **Chemical names decomposed into IUPAC parts** (owner's idea; `repair::chemnames`): a word that is neither English nor a name, but decomposes once a misread `l` is undone (`i`, `!`, `1` between letters; the fewest substitutions, none if two repairs tie), is repaired; each piece of a long name between hyphens and brackets likewise | EP 0 014 057 B1: owner's decided spots fixed 11 → 52 of 145, none newly wrong, differences with the XML 459 → 361; `alkyi`, `chioroform`, `methyithio`, `cyciohexyl`, `alkoxyalky!`, French and German names (`méthyithio`, `Alkyiteil`, `pyridylaikyle`); corpus: `triftuoromethyl`, `heteroaryi`, `n-propy!` | Kept |
| 24 | `t` read for `l` anywhere in a word of six, then eight letters | `Informationen` → `Informalionen` (89 ×), `opération`, `Ethylacetat`, `glutamate`: short parts (*in, form, al, ique*) let German and French words decompose once `t` is `l`; French `azote` (nitrogen) → `azole` | Narrowed (#25) |
| 25 | … `t` for `l` only in an azole read as `-ote` (eight letters, `az` before it) | `thiazote` → `thiazole`; no other word changed | Kept |
| 26 | **English words with `i` for `l`** in English paragraphs (`biocked`, `formuia`, `exampie`: half of the review's `l→i`) … first for any English word | Names changed (`Voit` → `Volt`, `Poika` → `Polka`, `Gulis` → `Gulls`), guesses (`fiing` → `fling`) | Narrowed (#27) |
| 27 | … only an English word the document writes elsewhere | `exampie`, `resuits`, `dispiay`, `crystailine`, `uitrasonic` repaired; names stay | Kept |
| 28 | **Brackets that don't pair** (`{…)`, `(…}`) made to pair; braces that pair stay (nested names use them); only when the result balances and encloses something | `2-{2-methylguanidino)` → `2-(…)`, `{decomp.)`, `{s)`; also legal citations (`159(1}(a)`); `Error(s})` stays | Kept |
| 29 | **Names split at a line end** after a locant's hyphen joined (`2- methoxyethyl`, `3,5- dibromopyridine`) when the two make a name; `mi.`/`mt.` after a number is `ml.` in chemistry | Joins throughout the chemistry patents; 17 units | Kept |
| 30 | **Roman numerals misread** (all documents, `repair::roman`): `l`, `i`, `|`, `L` taken for `I` after a numbering word (*formula, compound, example, table, chapter, level, group*…, German, French), in a list continuing one, or alone in brackets | Formula numbers right (`Vil`, `VIll`, `X|`, `Ill`) but 54 lowercase numerals made capitals (`(iii)`, `step i)`), `(IL)` (Israel), `type L`, French `exemple il` | Narrowed (#31) |
| 31 | … not `L`; lowercase numerals stay; a token without a capital or `|` (`lll`) only inside a list | EP 0 014 057 B1: `formula Il, lll, IV` → `II, III, IV`, `formula VIll` → `VIII`; `Chapter Il`, `Level Il`, `Groups I and II` in other documents; corpus: no wrong change | Kept |
| 32 | **`5` read as `S` in the label R5** (`NHRS`, `NCORS`, `RS`) in chemistry documents that write R5 elsewhere, in the document's own form (`R⁵`); `(RS)` stays (a configuration) | EP 0 014 057 B1: 12 labels, English, German and French text | Kept |
| 33 | **A subscript 2 read as a comma** after `SO`, `CO`, `NO` followed by more formula (`NSO,R3`, `NCO,R`), or by a second comma | `NNO,,` → `NNO₂,` (as the EPO's XML) but `K,CO,,` (K₂CO₃) → `K,CO₂,` | Narrowed: second comma after `NO` only; kept |
| 34 | **Dashes in formula chains** of single group letters (`—A—-B`, `A———B`) as one hyphen each: the bond as the EPO's XML and line notations write it (owner: hyphen) | 22 chains in EP 0 014 057 B1 (English, German, French claims) | Kept |

## Where Markush text stands

| Document | Labels repaired | Checked on the page images | Left as read |
|---|---|---|---|
| US 2010/0282467 A1 | ≈ 230 (`R¹`–`R⁵`, `R¹⁰`, `R¹⁴`, `Q⁴`; `R¹R²C=CR³R⁴`) | ≈ 10, all right | a few (`R*!`, dropped marks) |
| WO2005011681A1 | ≈ 120 (`R¹`–`R¹⁰`, `Q¹`, `Q²`; `NR⁶R⁷`, `-C(O)OR⁸`) | ≈ 30, all right | 17 (superscript dropped by OCR, or not read surely) |
| US12304903B2 | 15 (`R₅`) | 2, right | – |

No wrong digit was found; each formula reads consistently with the document's own definitions
(US 2010/0282467 A1: R¹ and R³ hydrocarbyl, R² and R⁴ hydrogen; WO2005011681A1: R⁷ is alkyl,
benzyl or R⁹R¹⁰). Real primes (`NR′R″`, `R′`, `R″`) stay.

## Runtime

Measured on 2026-12-03 (owner's question: does this need a `--chem` switch?). On pages without
chemistry the repairs only check OCR's words as text; the image work runs for the rare word that
looks like a formula, and changes nothing without small raised or lowered digits.

| Document (scan) | Pages | Formula pass | Words examined | Share of page work |
|---|---|---|---|---|
| US8676707 | 54 | 18 ms | 4 | 0.01 % |
| US8867847 | 62 | 5 ms | 3 | 0.00 % |
| US 2024/0313554 A1 | 81 | 6 ms | 2 | 0.00 % |
| US4041467 | 152 | 84 ms | 44 | 0.03 % |
| DE 20 2013 012 697 U1 | 66 | 5 ms | 1 | 0.00 % |
| US6049854 | 20 | 1 ms | 1 | 0.00 % |
| WO2005011681A1 (chemistry) | 79 | 1.8 s | 255 | 1.6 % |

The chemical-name repair (#23–#29), measured on 2026-12-06 the same way: +0.1 % on eight ordinary documents (within noise).

No measurable cost without chemistry, so the repairs always run: no `--chem` switch for them
(owner). A switch would still make sense for something costly, such as PaddleOCR on formula words
(#6) or a structure-recognition model.

## Known gaps and what is queued

- **Chemical-name repair** (#23–#29) repairs only `l` misread; other slips in names (`5` for `S`, a lost letter) stay. Roman numerals (#30–#31) and the formula leftovers (#32–#34) followed; a bond between longer groups (`R⁷—NH₂`) keeps its dash.

- **Superscripts dropped by OCR** (`R is` for `R⁵ is`: no mark left to replace) or not read surely (`R®` for `R⁹`) stay as read; superscripts on other letters (`X¹`, `L²`, `Z⁻`) are not handled.
- **Compound names in tables:** a misplaced name was a table's row structure, not a misread (EP 89908987: one OCR slip in 169 wrong cells); see the tables summary, #23.
- **`S(O)₂`:** the subscript falls outside the word box OCR gives; not handled.
- **Some two-digit subscripts stay garbled** (a `0` read alone is rarely sure).
- **PaddleOCR for formula words** (#6): only behind a `--chem` option, as it loads a model for
  Latin documents; later.
- **Chemical structures** (PLAN item 12): SMILES for plain structures, CXSMILES for Markush
  structures, from a structure-recognition model (MolScribe or DECIMER, not OSRA: GPL); no model
  download until the owner decides on the cost (~100–400 MB, ~0.5–1 GB memory, ~0.3–3 s per
  structure).

## Lessons

- **Check every repair against the page images**: a repair that guesses is worse than OCR's
  visible error. Every kept rule writes a digit only when sure, else leaves the word as read.
- **A repair that decomposes words needs a narrow trigger**: with short parts in the list, many
  ordinary German and French words decompose too (#24); the trigger (which slip, in which word)
  must be as narrow as the evidence, and the regression over all documents shows where it is not.
- **Rules that looked general broke on one document** (#10, #11, #12): the samples differ in
  fonts (Times' small `4`), subscript height and punctuation; each rule was tried on all six.

## Appendix: where the kept heuristics are

Each kept heuristic of the table above with the commit that introduced it (`git show HASH`)
and where it is implemented now (line numbers as of the commit that last updated this
appendix; later changes move them).

| # | Commit | Where |
|---|---|---|
| 2 | ce6d806 | `src/pipeline/content/formulas.rs:117` |
| 3 | a8ef924 | `src/pipeline/content/formulas.rs:201` |
| 4 | bd3c11e | `src/pipeline/repair/formulas.rs:22` |
| 7 | dd59efc | `src/pipeline/repair/subscripts.rs:30` |
| 13 | f19afa7 | `src/pipeline/repair/subscripts.rs:166` |
| 14 | dd59efc | `src/pipeline/repair/subscripts.rs:59` |
| 15 | ee501d7 | `src/pipeline/repair/superscripts.rs:93` |
| 17 | ee501d7 | `src/pipeline/repair/superscripts.rs:50` |
| 18 | ee501d7 | `src/pipeline/repair/subscripts.rs:44` |
| 20 | 53f9a15 | `src/pipeline/repair/superscripts.rs:15` |
| 21 | e318385 | `src/pipeline/repair/spots.rs:101` |
| 23 | 5e73edd | `src/pipeline/repair/chemnames.rs:348` |
| 25 | 5e73edd | `src/pipeline/repair/chemnames.rs:383` |
| 27 | 5e73edd | `src/pipeline/repair/chemnames.rs:423` |
| 28 | 5e73edd | `src/pipeline/repair/chemnames.rs:462` |
| 29 | 5e73edd | `src/pipeline/repair/chemnames.rs:524` |
| 31 | bbcade2 | `src/pipeline/repair/roman.rs:86` |
| 32 | bbcade2 | `src/pipeline/repair/groups.rs:19` |
| 33 | bbcade2 | `src/pipeline/repair/groups.rs:27` |
| 34 | bbcade2 | `src/pipeline/repair/groups.rs:47` |
