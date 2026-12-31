# Chemistry heuristics: what was tried

A record of every heuristic tried for reading chemistry in patent documents, in the order tried,
with its measured effect and whether it was kept (owner, 2026-12-03). Compiled from the decision
records (ADR-0033, ADR-0046, ADR-0051, ADR-0076, ADR-0077, ADR-0097, ADR-0163) and PROGRESS. Keep it up to
date: add a row for every heuristic tried, kept or not.

## Scope and how effects were measured

- **Formulas in running text** (`C₁-C₆ alkyl`, `NH₄Cl`, `SO₂Cl₂`): OCR reads them as one line
  of same-size letters and turns subscripts into letters and marks (`Ci-Cs`, `NH,Cl`).
- **Markush text** (owner, 2026-12-03): the definitions of a generic formula's groups
  (`wherein R¹ is H or C₁-C₆ alkyl; R² is …`, `NR⁶R⁷`, `R¹R²C=CR³R⁴`). OCR turns the group
  labels' superscripts into marks (`R%`, `R®`, `R’`) and their subscripts into letters (`Rs`).
- Chemical **structures** drawn on the text pages of patents (PLAN item 12), in two steps
  (owner, 2026-12-18): first **found** and marked in the text, `[[chemical structure (I)]]`, in
  place of the garbage OCR makes of bonds and atom labels (#35–#46, in okra); then **read** as
  SMILES by a structure-recognition model, MolScribe (#47–#52: `--smiles`, with a model
  add-on).
  Markush structures as CXSMILES come later. Structures were measured by marking by eye, on
  contact sheets of every page, which pages hold a structure, and counting the pages where one
  was found; the model on MolScribe's own benchmark of real images and on the boxes okra finds.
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
| 4 | `log` + one stray mark + `(` → `log₂(` / `logₑ(` / `log₁₀(` by the mark (owner: the base is 2, e or 10 in the vast majority of cases). A comma or other stray mark is taken for a subscript 2: a single small digit is what OCR turns into a mark, while a subscript `e` or `10` keeps its shape (`loge`, `log10`), and the natural logarithm is mostly written `ln` (owner, 2026-12-21). Undo this row if documents prove it wrong | US5913228's `log₂` lines right; no `log,(` left in the corpus | Kept |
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
| 35 | **Structures: a page score from a Hough transform** (owner's idea): OCR'd words blanked, thin strokes kept, line segments from a Hough transform at 150 dpi; the weight of segments at a hexagon's angles (30°/150°, 60°/120°) against other oblique ones | 0.4–0.8 on US 12 116 349's structure pages, at most 0.2 elsewhere; but 0.2 on a two-column claims page with small structures (US 12 304 903 B2 p. 21) | Dropped: decide per candidate (#36) |
| 36 | A candidate: segments grouped where their ends meet, four or more, 70 % of the oblique ones at a hexagon's angles | Hexagon systems found; pentagons (108°) missed; a box over the core only; 5 false alarms on 137 control pages (EP 1 725 046 B1 Fig. 4, a perspective view of two grids, the highest) | Replaced (#37) |
| 37 | **A closed ring**: a cycle of five or six corners, sides within 0.6–1.5 of their median, every corner turning the same way by the regular polygon's angle ±20° (straight corners under 20° dropped); segments of every direction | Pages with structures found: 8 of 9, 11 of 13, about 14 of 15, 25 of about 33 (see below); **no false alarm** on the 137 control pages; Haworth sugars (perspective rings) not found, by design | Kept |
| 38 | Bond ends joined also where the bonds' lines cross near both ends | The thin-stroke filter thins the corners: rings close that stayed open | Kept (part of #37) |
| 39 | One virtual edge across a blanked atom label (two loose ends within 20 px) | Rings with an `N` or `O` in them close | Kept |
| 40 | **Two thin-stroke passes** (24 and 32 of 49 pixels), candidates united | The strict pass erases double bonds, the lenient one joins other ink; each finds rings the other misses | Kept |
| 41 | The box: the ring system only | Substituents and chains cut off | Grown (#42) |
| 42 | **The box grown over the ink connected to it** (substituents, chains; atom labels within 14 px), not over a component over three times the box (frames, table rules); three steps, then six | MolScribe on US 12 116 349: a propyl and whole molecules no longer cut off with six steps (p. 12, 20, 21) | Kept (six steps) |
| 43 | … not along a reaction arrow or a rule (8 px thick or less, 90 px long or more) | A reaction's starting material and product boxed apart | Kept |
| 44 | Candidates that overlap join | One box for one structure found by both passes or by two rings | Kept |
| 45 | **No box over 15 % of the page** | The first regression's two false alarms (a sideways block diagram grown to 42 %, a WO front page) gone; the 130 structures of the five samples take at most 5 % | Kept |
| 46 | **The marker**: the lines inside a box (and a short unread line beside it) replaced by one paragraph, `[[chemical structure (I)]]`, with the label printed at its right (`(I)`, `(Ia)`, `(II-a)`, `(12)`) or named by the sentence before it (`… of formula (Ia):`); a caption inside the box (`[Chem. 7]`, `[化 1]`) stays text; not inside a table, not on drawing sheets | Four chemistry samples, US 2010/0282467 A1, US 2014/037559 A1, EP 2 423 290 A1 and an EP B1 marked; 38 ms a page, no measurable time in the regression | Kept |
| 47 | **Reading a structure: MolScribe** (MIT; PyTorch), as published | Right SMILES for the boxes tried; 3.8 s a structure, mostly in its Python post-processing (RDKit, a process pool per call) | Reference |
| 48 | MolScribe **exported to ONNX** in three parts (encoder, decoder over the whole prefix, bond predictor); the decoder's positional encoding added by position; **8-bit** matrix products (convolutions stay float: no 8-bit kernel on the CPU) | MolScribe's real images, stereo ignored: USPTO 191 of 200 (float), 190 of 200 (8-bit); CLEF 80 of 100 both; the two agree on 299 of 300; 136 MB on disk, 0.7 GB peak (float: 1.1 GB) | Kept (8-bit) |
| 49 | **In Rust** through ONNX Runtime (as PaddleOCR): MolScribe's preprocessing, greedy decoding with its output rule (after an x coordinate a y, after a y no coordinate), its tokens turned into SMILES without RDKit (`examples/molscribe_probe.rs`) | US 12 116 349's 25 boxes: the same molecules as MolScribe's own (25 of 25, stereo ignored); 0.6 s to load; per structure 0.15 s encoder, 0.1–0.7 s decoder (it grows with the molecule: no cache yet) | Kept; in okra as `--smiles` (#50–#52) |
| 50 | **The decoder with a cache** (owner): a context model (the memory's keys and values per layer, once per structure) and a step model (one token, with the keys and values of the tokens before it) | The same tokens as the whole-prefix decoder on 32 images in float32, and in 8-bit on all 25 structure crops; 0.18 s a structure on average (before 0.25–0.9 s); about 3 MB more memory | Kept (ADR-0170) |
| 51 | **Tokens tidied to plain SMILES without RDKit**: stereo marks and bond directions dropped (MolScribe replaces them from its bond predictor); punctuation OCR'd into an atom label dropped (`[OH,]`, `[Br;]`); MolScribe's abbreviations expanded from its table, the group written from its attaching atom (`[OMe]` → `O(C)`); R groups as numbered attachment points (`[R2]` → `[2*]`), other variables as `*` | Four samples: bracket tokens left only real atoms (before: `[OMe]`, `[X]`, `[NH2.]`, `[(X1)n1]`, `[N(Pri)2]` …); all 94 SMILES parsed by RDKit | Kept (ADR-0170) |
| 52 | A reading that is no well-formed SMILES (brackets, parentheses, ring closures; the length limit) leaves the marker alone | None of the four samples' 94 readings dropped | Kept |
| 53 | **A large component joins the box within 4 px** (was 2): on a deskewed page a bond stops up to 3 px short of an atom label the box took in (`O`, `NH`) | US 12 128 039 p. 16's malate salt whole (its quinoline was left out); four of WO 2005/011681 A1's molecules whole instead of two halves; EP 2 423 290 A1's formula (I) found; US 12 128 039: 24 of 27 readings exactly the published structure (was 21 of 25), the other grants unchanged | Kept |
| 54 | **A group without a ring looked at again in its own box**: the line search run on the box's ink alone. Over the whole page, a line running on through a column of text collects the stray pixels of every line of it and hides a short bond beside it (within 6° and 3 px), so a ring never closed | US 12 116 349 p. 19: both small pyrrolidine sulfonamides found (a pyrrolidine's upright side had 34 votes, the line through the text column beside it 71); with #55, structures marked on the three grants 70 → 112, every one exactly a published molecule or right on the drawing; one-molecule drawings read 15 → 18 of 18 (US 12 116 349) and 32 → 36 of 40 (US 12 304 903 B2, the cinchona catalyst found) | Kept |
| 55 | **Pieces found along a longer bond are dropped** before bond ends become atoms: the line search finds a bond also in pieces, and their ends, mid-bond, joined the atoms at both ends of it into one | The same pyrrolidine had collapsed to three atoms; with #54 above | Kept |
| 56 | **A scheme's compound label kept with its letter** (`f(1)`, `g(1)`; was only `(I)`, `(12)`), and a plain label under a structure read again, twice the size, when OCR dropped its letter: the letter kept if the reading starts with a lowercase letter and a bracket (Tesseract reads the crop as `f(1)`, `f()` or `fd)`; at page size `(1)`) | US 12 128 039: `f(1)`, `g(1)`, `e(2)`, `g(3)` (were `(1)` or none); its p. 9 has one label still wrong, `(1)` from the sentence before the drawing, which OCR read without the patent's `f` | Kept |
| 57 | **Labels matched to the structure they are under**, word by word: two compounds' labels side by side are read as one line (`e(1) f(1)`); a line of labels only, under structures, is their labels and no longer text (`[[formula]] g(1)`) | US 12 128 039 p. 9: the right label to each of two compounds (before, the line's last word to the first) | Kept |
| 58 | **A word in CJK script is blanked however tall** before strokes are looked for (a word over 1.6 times the median height is otherwise left, as OCR's reading of a drawing) | TW M670463 U p. 4: the heading `【新型說明書】`, in large type, no longer marked as a structure (#54 had found a pentagon in the boxes of its characters) | Kept |
| 59 | **The box does not grow over the lowercase words of a line of prose** (three or more words of three or more letters): their letters are small marks within reach of an atom label. Over the whole line, it also cut off atom labels OCR ran into the prose of the next column (US 12 116 349 p. 14: two `F` read as `*`) | FR 2 418 222 A2 p. 3: the sentence above a scheme (`selon le schéma réactionnel suivant`) no longer taken into it through the top `O`; the three grants' SMILES unchanged | Kept |
| 60 | **Variable groups named in CXSMILES atom labels** (owner's choice of CXSMILES, PLAN 12): each `*` labelled after the SMILES, an R group by its R-group reference (`_R2`), others as MolScribe printed them (`X`, `LG`, `(X1)n1`); atoms counted in the SMILES's order without a chemistry library | US 12 128 039 and US 12 304 903 B2: 22 structures carry labels (`X`, `X2`, `LG`, `_R1`, …); RDKit reads them back on their atoms; the SMILES and its accuracy unchanged (precision 30/30, 40/45, 34/37) | Kept |
| 61 | **The decoder's stereo marks kept** (`@`, `@@`, `/`, `\`; #51 dropped them, expecting the bond predictor): checked against the published structure files with stereo; MolScribe's own pipeline (bond predictor, wedges and the drawing's geometry through RDKit) read the three misses right, the bond predictor not used for now | Readings right with stereo: US 12 116 349 29 → 30 of 30, US 12 128 039 15 of 15 (none with stereo), US 12 304 903 B2 16 → 31 of 34 (three drawings of the (5S) isoxazoline read R) | Kept |
| 62 | **Stereocentres set again from the drawing** by MolScribe's bond predictor (`edges.onnx`, in the add-on): the decoder's hidden state at each atom; a marked centre with four neighbours and a wedge or hash at it gets `@`/`@@` from the signed volume of its drawn neighbours (the wedged one up or down, an implicit hydrogen on the far side); other marks as the decoder wrote them | Right with stereo: US 12 304 903 B2 31 → 34 of 34, the others unchanged (30 of 30, 15 of 15); five readings changed, all corrections (the three isoxazolines; a malate now L, as the text says; a cinchona catalyst now (R), (2S), as its name says) | Kept |
| 63 | **Structures found but not written**: a structure was written only where an OCR'd line lay in its box (atom labels read as letters), and OCR often leaves a drawing none. A label above the box's top right counts as beside it (US grants print the formula number flush right, level with the drawing's top); a structure with no line of its own goes before the first line below its top in its column (the line's middle within the box widened by its width, as OCR may run atom labels into the other column) | Markers: US 12 116 349 32 → 39, US 12 128 039 48 → 52, US 12 304 903 B2 39 → 57 (59 drawn), WO 2005/011681 A1 37 → 51, EP 2 423 290 A1 13 → 17, FR 2 418 222 A2 8 → 13, US 2010/0282467 A1 15 → 23, US 2014/037559 A1 14 → 15; readings exactly a published molecule 37 of 37, 44 of 49, 51 of 55 (were 30 of 30, 40 of 45, 34 of 37). Scheme pages keep OCR's junk around the new markers | Kept |
| 64 | **Protecting groups written the other way round** (`BnO`, `BzO`, `AcO`, `MsO`, `TfO`, `TsO`, `TBSO`, `TMSO`, `TBDPSO`; also `OTs`, `OTBS`, `OTMS`, `OTBDPS`) added to MolScribe's abbreviations: drawn left of a structure, they came out as `*` | WO 2025/049645 A1, compound 4 cropped by hand: tetra-O-benzyl glucopyranose (C₃₄H₃₆O₆), two of its groups `*` before; the three US grants unchanged | Kept |
| 65 | **Junk lines of a scheme's drawings go with the structure**: a line no structure holds whose words all lie in drawings' boxes and are at most two letters or digits (`OH cl`, `o 0 0 OH`), not a caption, is held by the drawing its first word lies in. Removing such words from lines that also hold text was tried first and withdrawn: a drawing's box grown over an arrow's conditions took `DMF, rt, 1h` and part of a formula | 11 documents: every line removed was atom labels, bonds read as letters or stray marks; conditions and `[Chem. 1]` captions stay | Kept |
| 66 | #63 **not on a document's first page**: there an office's logo and the abstract's drawing pass for structures | FR 3 143 390 A1 (the office's logo) and HK 40068085 A (a network drawing, on its image-only copy: precision 0.984 → 0.992, as at 0.17.0) lose a false marker; the structure documents keep all theirs | Kept |
| 67 | **A formula's left side read as a block of its own joins it**, first version: any line with a relation sign on a formula line's row | The left side (`Pressure (load) = ρ` beside its fractions) no longer starts the next paragraph; but in drawings, tables and logic listings text split into more `[[formula]]` lines (an EP B1's rotated drawing text, a JP lens table, a US logic listing) | Withdrawn |
| 68 | #67 **narrowed**: a block of one line ending in a relation sign (among its last two words), just left of the formula line (within four line heights) and on its row | The left side joins; the drawings, tables and listings of #67 as before | Kept |
| 69 | **A fraction's numerators joined to their formula**: a line of four words or fewer just above or below a formula line in its block, half of it or more over the formula's width, close to it (a gap of 0.3 line heights at most), no paragraph number, not ending a sentence or a hyphenated line | `Ax Ax` above `= ρ … = ρ …` inside the `[[formula]]` instead of closing the paragraph before; regression: `motion score =` and a fraction's numerator (`expfh;,)`) joined to theirs, a code line no longer tagged. Without the gap and the hyphen, a paragraph number (`[0076] À 2`), table headers and a chemical name's first line joined formulas | Kept |
| 70 | **`;,` → `;`** after a lower-case word of three letters or more or reference numerals in brackets of two digits or more (Tesseract's `eng` model adds the comma to a clean `;`); kept in a word with a capital (a formula's subscript 3 read `;`: `POCl;,`, `Al,O;,`), after one digit in brackets (`S(0);,`) and after one or two letters (`max(w;, 0)`: `wᵢ`, its subscript read `;`, which a first version took) | Seen in the owner's Windows runs, several files; regression: `barcodes (22);,`, `supra;,`, `thereof;,` fixed | Kept |
| 71 | **Lone formulas read as LaTeX** (`--latex`, a model add-on; ADR-0203): on scanned pages, a formula region (#2–#3) that white space sets apart above and below (half the column's median line gap; a page's or column's edge counts) and that is indented is cropped with the ink bands close to it (a fraction's parts, a sum's limits), without its equation number, and read by PP-FormulaNet+ L twice (as cropped, and enlarged on a white margin); the LaTeX is written only when both readings agree and look like a formula | 458 lone formulas of the corpus graded by eye: L reads 76 % right (S 38 %, M 68 %); with the two readings' agreement about 3 in 5 are written, nearly 9 in 10 of them right (84 of 97 in a sample). Off by default; nothing changes without the option (A/B on 77 pages: 40.24 s → 40.27 s) | Kept |
| 72 | **A number right after a flush-left formula** (German publications): the line ending short of the margin, a period or comma allowed after the number (`f(x) = … (2)`, `X = (a0, a1) (6).`); with a relation and not prose | DE 4 444 583 A1: no formula found → 133 (PLAN 54) | Kept |
| 73 | **A caption makes a formula** of the lines under it (`[Math Figure 1]`, `[Equation 2]`, `[수학식 3]`, `【数4】`; after a paragraph number or a stray mark too): at most four lines, not prose, the caption's number; first version took the caption itself and the prose after the formula, then the next paragraph's start (`[101] 여기서,`): now no caption, fewer than three real words, no paragraph number, no CJK text | Korean-origin EP and US texts: garbled, flush-left formulas found and numbered (EP 2 987 292 B1's `[Math Figure 1]`; a KR pamphlet's `[수식1]`–`[수식3]`) | Kept |
| 74 | **A short line needs less indentation**: ending 30 % of the column before its right edge, 5 % instead of 10 %, if it holds no real word and doesn't end with `.`, `;`, `,`; without the guard the last lines of French paragraphs (text indented from hanging numbers: `n2=1,485.`) and code (`p1 = start;`) were taken | A US column's formula at 9.7 % (`R=N,yo/Nre'R* Qv`), a Chinese page's at 7 % | Kept |
| 75 | **CJK pages**: the column from lines of 12 Han, kana or Hangul characters too (their long lines have few words); a line with two such characters or more is text (one is a caption, `式（2）`) | WO 2024/222003 A1: no formula → its display formulas (`Z₅I1 +MZeMTI= V1`); a JP table cell (`配置、L=3`) no longer taken | Kept |
| 76 | **Arrow lines are no formulas**: a line of dashes, tildes, arrows and relation signs alone (`— —>`, vector arrows over the letters read as a line). First tried as "two letters or digits at least": born-digital formulas whose symbols the PDF's fonts lose (`̂ = ( ) ∙ ( Δ ) .`) were lost. The fraction join (#69) takes no caption or CJK text; a Latin prose test there lost a numerator (`expfh;,)`) | Two texts for grant: paragraphs no longer cut at an arrow line | Kept |
| 77 | **Formulas drawn as pictures** in born-digital PDFs (PLAN 53, ADR-0207): a picture alone on its rows (only its number beside it), under a formula caption (at most 20 % of the page high) or a line ending with a colon (at most 6 % high, 3 times as wide as high), at most 3 % of the page below it, is marked `[[formula (N)]]` | First version, whole corpus: 145 pictures, some of them bars under page numbers, sequences and a table's heading | Narrowed by #78 |
| 78 | #77 **not** in the page's top 5 % and bottom 7 %, not under a colon after a line that speaks of a sequence (`SEQ ID NO`, `peptide`, `RNA`), nor for a piece of a table cut into pictures (a tall picture touching it, edges in line) | All the wrong ones gone | Kept |
| 79 | **Formula pictures one below the other**: a formula-shaped picture right under one already taken | EP 1 058 924 B1's groups of formulas whole; with #78, 172 pictures in the corpus, all formulas by eye | Kept |
| 80 | #71's **agreement of the two views without spacing and styling** commands and empty braces; scripts and arguments count (`x_{12}` is not `x_{1}2`) | On seven documents with formula pictures, 39 of 52 markers get LaTeX; a small misreading both views share still passes (`Slo\Length`) | Kept |
| 81 | **Paragraph numbers are on no drawing sheet**: two lines or more opening with a number of four digits (`[0069]`) | JP 7 443 652 B2: paragraphs 69–79, taken for three drawing sheets, are text again; JP 6 820 878 B2: three pages of tables | Kept |
| 71 | **Isolated display formulas read as LaTeX** (PLAN 41, probe outside okra): a formula set apart by white space cropped from the page image (its column's ink rows, neighbouring bands joined only when indented, a page's or column's edge counting as white space, the equation number dropped) and read by PP-FormulaNet+ S, twice (a second view scaled 1.3) | 37 of 48 regions of three documents cropped cleanly; typeset formulas mostly read right (a paper 12 of 12), scanned typewriter ones about half (primes, `η` read `n`). On 13 more documents most of okra's 423 formula regions are no formulas (code, tables, structures, drawings) and are rejected by the crop; of 78 crops passing, 22 real formulas, 15 read right; false ones read as garbage, mostly with the two views disagreeing | Not yet: PLAN 41 |

## Where Markush text stands

| Document | Labels repaired | Checked on the page images | Left as read |
|---|---|---|---|
| US 2010/0282467 A1 | ≈ 230 (`R¹`–`R⁵`, `R¹⁰`, `R¹⁴`, `Q⁴`; `R¹R²C=CR³R⁴`) | ≈ 10, all right | a few (`R*!`, dropped marks) |
| WO2005011681A1 | ≈ 120 (`R¹`–`R¹⁰`, `Q¹`, `Q²`; `NR⁶R⁷`, `-C(O)OR⁸`) | ≈ 30, all right | 17 (superscript dropped by OCR, or not read surely) |
| US12304903B2 | 15 (`R₅`) | 2, right | – |

No wrong digit was found; each formula reads consistently with the document's own definitions
(US 2010/0282467 A1: R¹ and R³ hydrocarbyl, R² and R⁴ hydrogen; WO2005011681A1: R⁷ is alkyl,
benzyl or R⁹R¹⁰). Real primes (`NR′R″`, `R′`, `R″`) stay.

## Where structures stand

Pages with a structure, marked by eye; a page counts as found when at least one of its
structures is marked (2026-12-18).

| Document | Pages with structures | Found | Missed |
|---|---|---|---|
| US 12 116 349 | 9 | 8 | a page whose only structure is a small pentagon |
| US 12 128 039 | 13 | 11 | – |
| US 12 304 903 B2 | about 15 | 14 | – |
| WO 2005/011681 A1 | 34 | 34 (2026-12-21; 25 on 2026-12-18) | – |
| WO 2025/049645 A1 | 8 | 0 | Haworth projections (perspective rings), by design; MolScribe reads them badly (2026-12-21: of five sugars cropped by hand from one scheme, three no reading, two partial) |
| 137 control pages without chemistry | 0 | 0 false alarms | – |

Per structure, recall is lower than per page: a page with three structures may have one
marked (US 12 304 903 B2 p. 4). Rows #54–#55 (2026-12-20) raised it: on the three US grants,
70 structures marked became 112 (see below).

## How well structures are read as SMILES

Against the structure files the USPTO publishes with each grant (MOL and CDX, with an image
of each drawing; `scripts/smiles_eval.py`, 2026-12-23, release 0.19.0, as at 0.18.0; no change to structures since). Stereochemistry is ignored (it is measured apart: #61) and a
variable group (R, X, LG) counts as `*`; a reading is right when its largest molecule is
exactly the published one.

| Grant | okra's SMILES | Exactly a published structure | Right on the drawing | One-molecule drawings read |
|---|---|---|---|---|
| US 12 116 349 | 37 | 37 | 37 | 18 of 18 |
| US 12 128 039 | 49 | 44 | 49 | 11 of 11 |
| US 12 304 903 B2 | 55 | 51 | 54, one not checked | 36 of 40 |

The published files are a weak ground truth. A label ChemDraw could not interpret
(`HN` stacked, `F.`, `X²`, `R₅`, `CF₃,`) is stored on a carbon, and `H₃CO` sometimes as
hydroxymethyl: 21 of US 12 128 039's 34 files carry such labels. Every disagreement was
checked against the drawing; the eight left after rows #54–#55 are the files' errors (variable
groups stored as atoms) or the files' gaps (a methyl ester drawn and named in US 12 304 903 B2
whose file has the acid). Row #63 added 29 readings, one of them (US 12 304 903 B2) a ninth disagreement not yet checked. The drawings okra does not read are molecules without a ring, which
the finder does not look for (four times). Before rows #54–#55 it also missed a small
sulfamide reagent (three times) and a cinchona catalyst drawn in perspective (four times).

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

Finding structures (#35–#46): 38 ms a page, on scanned text pages of patents; no measurable
time in the regression. Reading them (`--smiles`, #47–#52) costs 0.18 s a structure on
average and 0.7 GB while the model is loaded: an option, off by default, the model a separate
download (owner, 2026-12-19). US 12 116 349 (22 pages, 18 structures): 9.1 s against 6.6 s
without.

No measurable cost without chemistry, so the repairs always run: no `--chem` switch for them
(owner). A switch would still make sense for something costly, such as PaddleOCR on formula words
(#6) or a structure-recognition model.

## Known gaps and what is queued

- **Chemical-name repair** (#23–#29) repairs only `l` misread; other slips in names (`5` for `S`, a lost letter) stay. Roman numerals (#30–#31) and the formula leftovers (#32–#34) followed; a bond between longer groups (`R⁷—NH₂`) keeps its dash.

- **Superscripts dropped by OCR** (`R is` for `R⁵ is`: no mark left to replace) or not read surely (`R®` for `R⁹`) stay as read; superscripts on other letters (`X¹`, `L²`, `Z⁻`) are not handled.
- **Compound names in tables:** a misplaced name was a table's row structure, not a misread (EP 89908987: one OCR slip in 169 wrong cells); see the tables summary, #23.
- **`S(O)₂`:** the subscript falls outside the word box OCR gives; not handled.
- **Some two-digit subscripts stay garbled** (a `0` read alone is rarely sure).
- **Display formulas** are tagged `[[formula]]` with OCR's reading: Greek letters, fractions and sub- and superscripts garbled. Lone formulas are read as LaTeX with `--latex` (#71). Formulas the regions missed on scans (#72–#76, PLAN 54): on the 42 formula-rich publications markers 547 → 784. Formulas drawn as images in born-digital PDFs are PLAN 53.
- **PaddleOCR for formula words** (#6): only behind a `--chem` option, as it loads a model for
  Latin documents; later.
- **Structures not found:** Haworth projections (a vocabulary prior is queued: *glucose,
  pyranose, saccharide*), a lone small pentagon, some structures on pages where another was
  found. A reaction's `+` joins its reagents in one box.
- **Reading structures** (`--smiles`, #47–#52): measured on three US grants (above); stereo as the decoder read it,
  a stereocentre with a wedge read from the drawing (#61–#62); condensed formulas MolScribe's table lacks (`N(Pri)2`) come out as `*` (labelled with the
  text read). R groups are named (#60); Markush beyond that (variable attachment points,
  repeating units) is not represented; an InChIKey after the SMILES later. DECIMER only if
  MolScribe disappoints; not OSRA (GPL).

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
| 2 | ce6d806 | `src/pipeline/content/formulas.rs:215` |
| 3 | a8ef924 | `src/pipeline/content/formulas.rs:300` |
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
| 37 | 6c3a2cc | `src/pipeline/content/chem.rs:470` (`rings`), `:621` (`ring_shaped`) |
| 38, 39 | 6c3a2cc | `src/pipeline/content/chem.rs:470` |
| 40 | 6c3a2cc | `src/pipeline/content/chem.rs:69` |
| 42, 43 | 6c3a2cc | `src/pipeline/content/chem.rs:772` (`grow`) |
| 44 | 6c3a2cc | `src/pipeline/content/chem.rs:370` (`merge`) |
| 45 | 6c3a2cc | `src/pipeline/content/chem.rs:25`, `:109` |
| 46 | 6c3a2cc | `src/pipeline/content/chem.rs:816` (`label`); `src/pipeline/txt/flow.rs:446` (`structure`) |
| 49 | 6c3a2cc | `examples/molscribe_probe.rs` |
| 50–52 | 1263cdc | `src/pipeline/content/smiles.rs` (`Reader::read`, `tidy`, `well_formed`); `scripts/molscribe/export.py` |
| 53 | b55de8b | `src/pipeline/content/chem.rs` (`grow`); `scripts/smiles_eval.py` |
| 54 | a507803 | `src/pipeline/content/chem.rs` (`rings_alone`, `find`) |
| 55 | a507803 | `src/pipeline/content/chem.rs` (`along_longer`, `rings`) |
| 56 | a507803 | `src/pipeline/content/chem.rs` (`label`, `under`, `clipped_label`, `letter`); `src/pipeline/mod.rs`; `scripts/smiles_eval.py` |
| 57 | a507803 | `src/pipeline/txt/inserts.rs:293` (`Structures`) |
| 58 | a507803 | `src/pipeline/content/chem.rs` (`blank_text`) |
| 59 | a507803 | `src/pipeline/content/chem.rs` (`prose`, `find`) |
| 60 | 26a47fb | `src/pipeline/content/smiles.rs` (`tidy`, `atoms`) |
| 61 | 03433c2 | `src/pipeline/content/smiles.rs` (`tidy`, `tail`) |
| 62 | 7732e3b | `src/pipeline/content/smiles.rs` (`Reader::bonds`, `graph`, `restereo`), `scripts/molscribe/package.sh` |
| 63 | 87513b2 | `src/pipeline/content/chem.rs` (`beside`, `before`), `src/pipeline/txt/inserts.rs:293` (`Structures`) |
| 64 | 1fc6bce | `src/pipeline/content/smiles.rs` (`ABBREVIATIONS`) |
| 65 | 10620ec | `src/pipeline/content/chem.rs:934` (`junk_in`), `src/pipeline/txt/inserts.rs:345` |
| 66 | e7b97e1 | `src/pipeline/txt/inserts.rs:352` |
| 68 | dfd5985 | `src/pipeline/content/formulas.rs:406` (`beside`) |
| 69 | dfd5985 | `src/pipeline/content/formulas.rs:446` (`beside`) |
| 70 | dfd5985 | `src/pipeline/repair/fixups.rs:128` (`semicolon_comma`) |
| 71 | 2197230 | `src/pipeline/content/isolated.rs:138` (`isolate`), `src/pipeline/content/latex.rs:86` (`page`), `src/pipeline/content/latex.rs:206` (`view`), `src/addon.rs`, `scripts/formulanet/package.sh` |
| 72 | 5db5b11 | `src/pipeline/content/formulas.rs:167` (`formula_line`, the number after the formula) |
| 73 | 5db5b11 | `src/pipeline/content/formulas.rs:75` (`caption`), `src/pipeline/content/formulas.rs:121` (`CAPTIONED_LINES`), `src/pipeline/content/formulas.rs:333` (the lines under a caption) |
| 74 | 5db5b11 | `src/pipeline/content/formulas.rs:21` (`SHORT_INDENT`, `SHORT_GAP`) |
| 75 | 5db5b11 | `src/pipeline/content/formulas.rs:60` (`cjk_chars`), `src/pipeline/content/formulas.rs:118` (`CJK_PROSE`) |
| 76 | 5db5b11 | `src/pipeline/content/formulas.rs:180` (arrow lines), `src/pipeline/content/formulas.rs:465` (fraction join guards) |
| 77 | 14b0c22 | `src/pipeline/content/formulas.rs:576` (`pictures`), `src/pipeline/imaging/raster.rs:191` (`pictures`) |
| 78 | 14b0c22 | `src/pipeline/content/formulas.rs:549` (`PICTURE_MARGINS`), `src/pipeline/content/formulas.rs:563` (`announces_sequence`), `src/pipeline/content/formulas.rs:607` (`piece`) |
| 79 | 14b0c22 | `src/pipeline/content/formulas.rs:666` (`follows`) |
| 80 | 14b0c22 | `src/pipeline/content/latex.rs:277` (`bare`) |
| 81 | 14b0c22 | `src/pipeline/patent/drawings.rs:56` (`text_like`) |
