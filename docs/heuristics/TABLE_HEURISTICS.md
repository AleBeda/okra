# Tables: what was tried

A record of every heuristic tried for finding tables and reading them into rows and cells, in the
order tried, with its measured effect and whether it was kept (owner, 2026-12-13). Compiled from
the decision records (ADR-0055 and its addendum on open tables, ADR-0143, ADR-0144 and its
addenda) and PROGRESS. Keep it up to date: add a row for every heuristic tried, kept or not, and
refresh the figures with each minor release (`scripts/release_data.sh`).

## Scope and how effects were measured

- **Ruled tables** (a grid of vertical and horizontal rules) and **open tables** (horizontal
  rules only: a top rule, a header rule, a bottom rule; most journals and US patents), on
  born-digital and scanned pages. Written between `[[table]]` and `[[end table]]` as a pipe
  table, or as an HTML table where a cell spans columns (ADR-0144); the table's words leave the
  running text.
- **Tables without any rule** (columns aligned by white space only, PLAN 15 (b)): only under
  a table caption (#26).
- **Not covered yet:** uncaptioned tables without rules beyond short grids (#50–#51), cells
  spanning rows, scanned sideways tables, tables in drawings (PLAN 15 (c)).
- **Measured with:**
  - `scripts/table_eval.py` (`scripts/table_eval_all.sh` for all; `-v`: a line per table): the
    EPO's XML of a B publication holds its tables as markup; for each XML table, the okra table
    sharing most cells, and the share of the XML's cells okra has with exactly the same text
    (spaces and case aside). Until 2026-12-13 two B1 publications: EP 0 416 833 B1 (EP
    90309597, two tables of numbers) and the B1 of EP 89908987 (sixteen tables of compound
    names); since then eleven (#26 on), 7,873 cells: chemistry, pharmacology, materials,
    biology, in English, German and French, tables ruled, open, without rules, over several
    pages, as images on text pages.
  - The corpus regression (`scripts/regress.sh`, 140–195 files over time): what changed in every
    output; it judges change, not correctness, so every changed table was looked at.
  - Single tables checked against the page: US 12 116 349 Tables 1 and 2, US 2010/0282467
    Tables 1 and 2, 3GPP's Table 5.1-1, the definition tables of two MPEG standards.

## The heuristics, in order

| # | Heuristic | Effect (measured or observed) | Kept? |
|---|---|---|---|
| 1 | **Ruled grids from the PDF's vector paths**: thin paths (≤ 1.5 pt) that touch form groups; ≥ 3 vertical and ≥ 3 horizontal positions make a grid (a frame around a listing does not); each word to the cell holding its centre; empty rows and columns dropped; two rows and two used columns at least | 3GPP's Table 5.1-1 (11 columns) one table; the tables of three standards and three papers clean; patents unchanged | Kept |
| 2 | **A table resuming at the top of the next page with as many columns** continues the previous one, the page marker after it | 3GPP's Table 5.1-1 over two pages one table | Kept |
| 3 | A table whose lines are mostly program code stays a code block | Indentation kept where it matters | Kept |
| 4 | **Open tables**: a stack of 2–3 horizontal rules of the same width (≥ 200 px, within 2400 px, no vertical rule between, not overlapping a ruled table): top, a header rule when the first gap holds one or two lines, bottom; rows are the lines between; columns are white channels through every row wider than 0.8 × the median word height; a row with an empty first column continues the row above | ISO 21000-7: 6 → 40 tables; Springer's ten tables with wrapped cells joined; results tables of IEEE, LNCS and ACL papers | Kept |
| 5 | **Ruling lines from the image** on scanned pages: dark runs ≥ 1 cm long, ≤ 0.7 mm thick, breaks of 4 px bridged (letter strokes and dot leaders are shorter); only on pages with a table caption (`Table 3`, `TABLE II`, `Tabelle`, `Tableau`) | EP 90309597 42 → 84 %, EP 89908987 7 → 43 %; new tables in seven documents, no word lost | Kept |
| 6 | **Stacked rows split**: a ruled row in which two cells or more stack three short values (lines of 12 characters or less) becomes one row per text line, matched across cells by height | A table body without rules between its rows read row by row | Kept |
| 7 | The same split also for cells of wrapped prose or long names | Prose and compound names cut into fragment rows | Dropped |
| 8 | **Lines held by an image table only when every word is inside its box** (a character's slack); tables from vector rules keep "the line's middle inside" | US 12 116 349: a line of prose reaching into a scanned frame no longer loses its outside words | Kept |
| 9 | The strict rule of #8 for vector tables too | Tables whose rows reach past their rules dropped | Dropped |
| 10 | **Header lines joined**: in a split row, the lines above the first line of values (short, at most two letters, no parenthesis) are one header row; a line whose only filled cell is wrapped prose continues the row above | A datasheet's header of short wrapped words one row again (`GTSup (MMIO Offset 0030h) \| … \| Address Translation Features …`); nine documents with joined headers | Kept |
| 11 | **Cells spanning columns**: a row is split at a column edge only where a vertical rule crosses half of it at least; elsewhere the cells on both sides are one | EP 89908987's `Beispiel Nr.` (its column rule starts below it) found: 43 → 47 % | Kept |
| 12 | **HTML tables** where a cell spans columns (`<th colspan="3">`), pipe tables otherwise; a continued table joins an HTML table before its end, a pipe table only with rows without spanning cells | EP 90309597 84 → 85 % (`d = 1` / `d = 2` over three columns each); seven documents with HTML tables; no word lost or added | Kept |
| 13 | **Taller open-table headers** (three lines or more) taken when the body below has at least as many rows and no caption (`TABLE 6`, `Example B-1`: the next table's top rule) | US 12 116 349 Table 1 whole; US 2010/0282467 55 → 63 table rows; a first version without the caption guard lost a formulation table to its neighbour. Still text: Table 2 (eight header lines over five rows) | Superseded by #15 |
| 14 | **A caption between the top rule and the table** stays text, the table starting below it (never above the top rule: born-digital word boxes include the line spacing); a caption line has three words or more, two thirds of them of two letters or more, no column gap, over half the table's width, centred with a margin on each side; rules with only caption lines between them are no table | US 12 116 349 Table 2 whole; not a row of values whose boxes touch (US 12 128 039 `Initial T = 0 …`), nor justified prose between two tables (a standard) | Kept |
| 15 | **Taller headers over a body set in columns**: two rows of two cells or more, or a first row of two cells or more with words whose other lines stay under its second column | US 12 116 349 Table 2 (five rows); US 2010/0282467 Tables 1 and 2 whole (eleven and four columns), their rows no longer a run of text; a standard's definition tables (each entry wrapped over several lines) kept | Kept |
| 16 | #15 with two rows of several cells only | A paper's chart frame (axis labels over tick numbers and the axis title) read as a table; three definition tables of a standard lost | Dropped |
| 17 | #15 without "under its second column" | A numbered heading over prose (`L.2.4  Semantics …`) taken for the body of a definition table's first entry; that table lost | Dropped |
| 18 | **Grids without a caption on scanned pages** (not drawing sheets, not office forms), kept only when their cells are mostly filled (two thirds, a spanning cell counted once) with text of 12 characters on average, on a page with 15 % of its words or more in lower case | A table continued from the page before (WO 2025/049645: enzymes and where they are described); the fee tables of EPO letters, a supplementary European search report; no drawing read as a table but two | Kept |
| 19 | #18 without the cell and prose filter | Junk tables from the boxes of drawings not known as drawings: rotated sheets (DE 10 2023 107 060, EP 1 725 046, EP 87309082), a memory map inside a US description (US 6,049,854), a flowchart sheet (EP 1 058 924) | Dropped |
| 20 | **A row cut by a page break**: the first row of a continued pipe table joins the previous page's last row when its first cell is empty and every filled cell starts with a lower-case letter | A standard's `… optional byte-order` / `mark.` one row; 1 of 98 continued tables in the corpus | Kept |
| 21 | #20 with "first cell empty" alone | Would join the new entries of WO 2025/049645's table, listed under a first cell spanning rows (`Bifidobacterium longum`) | Dropped |
| 22 | **Tables ruled between their rows**: four rules or more of the same width one below the other, each band between two of them in two columns or more (a band of prose, a caption or nothing ends the run): one row per band, its lines joined cell by cell, another row where a line fills the first cell anew (unless that cell so far ends with a comma or a hyphen: a list of names), the first band the header | XP 30277541's definition tables 47 → 31 tables, every entry in its table (`minPUSize` was text between two fragments); a thesis's research-question table and a paper's comparison table whole; no word lost or added | Kept |
| 23 | **A ruled row split at its entry numbers**: when the first cell stacks two plain numbers or more (digits only), one per line, beside cells with as many lines or more, each number starts a row and the other cells' lines go to the number at or above them | EP 89908987 47 → 73 % (`11` … `15` beside five compound names were one row; all 16 XML tables now matched); EP 90309597 unchanged | Kept |
| 24 | #22 with one row per band only | A thesis's table ruled between groups of rows merged `RQ1` and `RQ2` into one row | Dropped |
| 25 | #23 with any short code as an entry number | A datasheet's bit range over its offset (`2` / `+00`) split into two rows, the description cut in two | Dropped |
| 26 | **Captioned tables without any rule**: a layout block that starts with a table caption (`Table III`), title lines in one piece under it (kept as text), then rows whose words fall into columns parted by white channels through every row (through the rows under the header when a header cell bridges two columns); most rows with two cells or more; a row with an empty first column continues the row above; not a list of tables (a caption a line) | EP 2 202 308 B1 0 → 41 % (Table III exact); US 4,041,467's Table 4 a table | Kept |
| 27 | **Values beside names**: a ruled row whose cells hold several lines with no rules between them split line by line also when only one cell stacks values (three short lines or more, two thirds of them numbers, grades or signs: one letter at most, not a bullet) beside lines of another cell, with about as many lines, at the same heights; a name wrapped over two lines continues its row; not in a table's first row, nor beside entry numbers (#23) | EP 2 423 290 B1 33 → 87 %, EP 0 880 564 B1 19 → 62 %, EP 0 893 409 B1 46 → 56 % | Kept |
| 28 | #27 with any short lines as values, or values beside any number of lines | A paper's cells wrapped one word a line (`Intel` / `RealSense` / `depth` / `camera`, XP 34155405), a datasheet's signal names (`GPIO[17]#`), states (`G1/S4`), bulleted items (`• G3`) and bit ranges beside long descriptions split into rows | Dropped |
| 29 | #27 in a table's first row too | A header wrapped line by line (`Admixtures` / `(weight %)`, EP 0 804 331 B1) split into three header rows | Dropped |
| 30 | **Continued tables over many pages**: the page marker a continued table leaves waiting stays waiting at the next page start (it had become a paragraph of its own, which parted the table: every other page joined) | EP 3 242 684 B1's gene table over six pages one table (50 → 81 % for the document); WO 2025/049645's table and its cut row joined; a datasheet's tables continued over up to seven pages | Kept |
| 31 | **EP margin line numbers make no drawing sheet**: six or more of `5`, `10` … in steps of five, each alone on its line, down one column; on a page with little text of its own (a table or a sequence listing as an image) only these lines are removed | EP 3 242 684 B1: pages with a gene table as an image no longer `[[drawing sheet 1/72]]`; EP 4 024 803 A1 p. 11 without `5` … `55`; EP 0 416 833 B1 p. 13 85 → 100 % | Kept |
| 32 | #31 laying the page out as a text page | Its line-number removal also took a scanned table's first columns of small numbers (EP 0 416 833 B1 p. 13, 85 → 75 %) | Dropped |
| 33 | #30 dropping a header repeated on the continued page | No cell gained; between a datasheet's register tables joined as one (`Bit \| Description` each, nothing between) the repeated header is the only mark where the next begins | Dropped |
| 34 | #26 on any captioned block | A datasheet's list of tables (`Table 34: COMPLETION_WAIT Fields . . . 117`) read as a table | Dropped |
| 35 | **Sideways tables without rules**: a captioned block whose lines run down the page (a born-digital landscape table) turned into reading coordinates for its columns, the box kept in the page's | EP 0 777 732 B1 Table 3 a table (its primers, images, empty) | Kept |
| 36 | **Rows in blocks of their own** join the captioned table above while their first line falls into its columns; wrapped lines of three words or fewer (`40` under `39`) no longer veto a table | EP 0 777 732 B1 Table 3: every row; the document 26 → 43 % | Kept |
| 37 | **`(continued)` opens a table** like a caption (`Fortsetzung`, `suite`), and goes into the table's box, out of the text, so the table joins the one it continues | EP 0 777 732 B1 Table 3 over two pages one table: 43 → 51 % | Kept |
| 38 | **Blocks the PDF draws late** (born-digital pages and scans with a text layer): a block wholly above everything drawn before it, overlapping it in x, goes before it; a line in the top band too, one at the foot never | EP 3 242 684 B1 p. 42: the gene table's end joins its beginning, 81 → 96 %; continued tables' headers drawn after their rows put back above them: EP 89908987 73 → 82 %, EP 0 804 331 B1 88 → 95 %, EP 0 880 564 B1 62 → 70 %; EP front pages: the opposition notice after the fields, not before them | Kept |
| 39 | **Words hyphenated inside cells** joined by the document's own counts (`clas- sification`), not before a conjunction (`pre- and post-treatment`) | Observed in a paper's table; no cell of the XML set affected | Kept |
| 40 | **Sequence listings are no drawing sheets**: pages of amino-acid codes, nucleotide runs or the listing's tags | EP 3 242 684 B1: 50 pages of sequences no longer `[[drawing sheet …]]`; their grid comes out scattered (open) | Kept |
| 41 | #36 with any block whose first line splits in two | Once #38 put a paragraph after EP 2 202 308 B1's Table IV (`[0145]  Brackets …`, split at its number), the paragraph joined the table and its columns went: 47 → 35 %. Now the block's parts must lie each over one column, none past the table's right side: 50 % | Replaced |
| 42 | #41 with the table's left side as a bound too | Row names under an empty corner (`< 10 g` under `control (n = 41)  GTG (n = 93)`, EP 0 777 732 B1 Table 2) no longer joined: 51 → 49 % | Dropped |
| 43 | #38 without top-band lines | The EPO's names on a front page parted: `European Patent Office` before the notice, `Europäisches Patentamt` after it (the top line counts as a running line) | Dropped |
| 44 | **A table without rules gives way to lines it did not read**: no line of another block inside its box (else the line would leave the text and go into no cell) | WO 96/05309: a scanned table set sideways no longer swallows `D7S2185` and its primers; EP 2 202 308 B1 two cells fewer | Kept |
| 45 | **A quarter line of slack** at the top and bottom of a table's box without rules | US 4,041,467's TABLE 1: its last line (`CD/REQF = NARMF :`) was in the table and in the text (a skewed scan's first word below the line's middle) | Kept |
| 46 | **No hyphen dropped inside an address** (`www.brenda- enzymes.org`) when joining words in cells (#39) | WO 2025/049645's enzyme table keeps `brenda-enzymes.org` | Kept |
| 47 | **A frame with column rules and none between its rows** a table when its cells give values beside names line by line, three rows or more (EP 0 609 533 B1: `Eisenoxid-Gehalt (Gew.-%)` … beside `0,5 - 50` …) | EP 0 609 533 B1 70 → 79 %, EP 0 804 331 B1 95 → 97 %, EP 0 942 928 B2 80 → 82 %; 87.0 → 88.0 % in all | Kept |
| 48 | **Values with units** beside names (`10 parts by weight`: a digit first, at most 24 characters) | EP 0 893 409 B1's formulations: 56 → 72 %; 88.3 % | Kept |
| 49 | **Even lines in a frame**: three cells or more holding the same lines at the same heights are rows, two rows enough (`Wavelength:` / `Transmission (%):` beside `350 nm` / `86` …) | EP 0 893 409 B1 72 → 78 % (its words had been put after [0278], see #53) | Kept |
| 50 | **A grid without a caption** opens a table without rules like a caption: at most two title lines, then three lines or more, four in five in two columns or more, short cells (median five words or fewer) | `Chain  CDR  Mutated residues`, EP 0 777 732 B1's primers and `Batch:` medium found; 32 more tables than before in the eleven, nearly all wrong (below) | Replaced by #51 |
| 51 | #50 but not a bulleted list (`•  WO 9522625 A [0009]`, `-  121 g …`), a front page's classes or citations flowed in columns (`A23L 27/20 (2016.01)`, `EP-A1- 1 176 135`), terms with their definitions (`d:  number average particle size`), nor text with paragraph numbers | The wrong tables gone, the three right ones kept: 88.6 % | Kept |
| 52 | **Even lines in any ruled row**: two cells of four lines or more at the same heights are rows (wrapped text rarely shares so many) | EP 0 880 564 B1's thirteen filters (`Benzophénone-3` … beside `UVINUL M-40` … and `BASF` …): 70 → 86 %; EP 2 423 290 B1 87 → 98 %; 89.3 % | Kept |
| 53 | **A late-drawn block between others**: #38 generalised: when the blocks drawn before it are, in order, all wholly above it and then all wholly below it (one at least), one in its column, it goes between them | EP 0 893 409 B1 p. 34's small table back under [0274]; EP 89908987's `(continued)` tables placed where printed | Kept |
| 54 | #53 **not counting the blocks it already moved**, as #38 did | Counting them, EP 89908987's front-page note at the foot (drawn first) came right after the office's names, before every field: once the names were moved above it, no later field had only the note below it. Not counting them, the note is last again | Kept |
| 55 | #51 also **not a table of contents** (dot leaders: `1.4  Ethics . . .  14`), **a listing with line numbers** (the first column rising by one, more where an empty line has no cell; most lines with code: a call written without a space, `=`, `:`, quotes, `#`, brackets), **nor a reference list** under its heading (`REFERENCES`) | Found reviewing the corpus regression of #47–#54: a thesis's contents had become 15 tables, a datasheet's 7, a standard's 1, a book's Python listings and a scanned paper's two-column references 1 each; all text again (30 tables in 8 documents). The thesis's 3 real new tables (acronyms, research questions, participants) stay. A first version wanted exactly two cells and numbers rising by one: the book's longer listing (an empty line `102`, a line in three cells) stayed a table | Kept |
| 56 | #51's classes also **in full-width characters and in cells of their own** (`Ａ６３Ｆ  13/80  (2014.01)`), and **INID codes run into their field's name** (`(21)出願番号  特願2025-…`) | Three JP front pages: their classes and fields had become 5 tables; text again | Kept |
| 57 | **Grids without rules or caption on scans** (PLAN 25 a): #50's test on a scanned page's blocks, if four rows or more, cells of six words at most, half of them with three letters or digits, the words read with a mean confidence of 70; not with an INID code in a cell, two columns one of which is only marks of three characters at most (a bulleted list; a column of US citations, `2004/0068469 | Al`), two thirds of the lettered cells in capitals, an EPO form's header (`Datum`, `Blatt`, `Box No.`), fewer than half the rows with two cells filled, nor half the cells codons or amino acids (a sequence listing) | EP 26206547's search opinion: its summary of requirements a table; in the corpus an amino-acid table, a neuron count, US references-cited lists and a search report's family annex found. Before the guards (first regression): a typewritten justified line, a photograph's garbage, front-page fields, a structure's atom labels, a bulleted list, flowchart boxes on a sheet read as text, EPO form headers, three lines of a reference-sign list, columns of US citations and a sequence listing's entries had become tables | Kept |
| 58 | **Mean thickness of a scan's rule**: its ink over its length at most 0.7 mm, not its whole extent: a long line drifts sideways even on a straightened page | AU 199655572 B2's Table 1: twelve lines 5–6 px thick, drifting 10–22 px, had been dropped as filled areas; five merged columns → eleven, every number in its cell. CN 110320653 B's lens data 43 → 92 rows; patent-family pages of scanned WO publications and search reports now tables. In 144 documents with tables, rows 10,646 → 11,420 (with #59–#64), some 320 of the new ones patent families; the last two rows of a table in WO 2011/023321, on a page of their own, lost | Kept |
| 59 | **No ruled table on a scanned front page** (five different INID codes, each opening a line with its field); three lines with any field were tried first and took the tables of letters and forms away | With #58 a WO pamphlet's frame (WO 91/02317, AU 199655572 B2) became a table, its field markers lost | Kept |
| 60 | **Columns without a line between them**: in a ruled column, white channels through every text line under the first ruled row, four lines or more, each part filled in half of them; a heading over several parts a row of its own | EP 0 777 732 B1's Table 1 (`Days  n  Mean  Std. Error  p` under `WEIGHT CHANGE`), with #61 6 → 91 of 91 cells. The only such table among 76 documents with tables; no false one | Kept |
| 61 | **Stacked numbers in three cells or more** at the same heights, the other cells' lines at those heights: rows, two lines enough; not in the first row, nor with parentheses (`59%` / `(9.0%)`) | The same table's `protein` / `vehicle`; patent families in search reports (`EP 3244794 A1 22-11-2017` a row each) | Kept |
| 62 | **`(continued)` above a ruled table** into its box, as #37 for tables without rules | EP 0 777 732 B1's Table 12 one table over two pages, 90 → 190 of 196 cells | Kept |
| 63 | **A line of values under a group's name is a row**: first column empty, two cells or more, one a quantity under a quantity | EP 0 777 732 B1's medium (`Batch:  10 g/L  Yeast extract` over `5.25 g/L  (NH4)2SO4`) 5 → 39 of 39 cells | Kept |
| 64 | **Marks that are lines**: a `\|` within 1.4 mm of a column's rule, and anything read between the two lines of a double rule (under 1.7 mm), no text | `\| acetic acid`, `yethanol \|` in cells; 429 → 161 such marks in 144 documents | Kept |

## Where it stands

- **EPO XML, eleven publications (cells exactly right):** 2027-01-02 (release 0.20.9) **93.9 %** of
  7,873 after #58–#64 and ADR-0225 (the symbols `µ` and `±`, 100 cells); 89.6 % before, which is
  the 89.3 % of 2026-12-14 to 0.20.8 with the shape of an apostrophe ignored. 87.0 % after
  #35–#46, 78.8 % after #35–#37; 2026-12-13 76.3 % (60.7 % before #26–#31). EP 0 416 833 B1 and
  EP 2 423 290 B1 100 %, EP 0 942 928 B2 98 %, EP 0 804 331 B1 97 %, EP 3 242 684 B1 96 %,
  EP 0 777 732 B1 89 % (53 % before), EP 0 880 564 B1 86 %, EP 0 609 533 B1 83 %, EP 89908987
  82 %, EP 0 893 409 B1 78 %, EP 2 202 308 B1 59 % (one cell in seven is a picture in the
  PDF; a list in two columns without lines scrambled over a page break). The charts below stop
  at 0.20.8.

  ![Cells right in the eleven publications, heuristic by heuristic](charts/table-cells-11-waterfall.svg)

  ![EP 89908987's cells right, heuristic by heuristic](charts/table-cells-ep89908987-waterfall.svg)

  ![EP 90309597's cells right, heuristic by heuristic](charts/table-cells-ep90309597-waterfall.svg)

- **The first two (2026-12-13, before #26):** EP 90309597 85 %, EP 89908987 73 %. The
  second's misses were thought to be OCR slips in long compound names (PLAN 15 item 7); counted
  cell by cell, nearly all were names read right but put in the wrong row (several entries per
  ruled row, #23). What is left is mostly rows and headers, not characters.
- **Corpus (2026-12-24, release 0.20.0, 466 files):** 1,340 tables in 119 files, 209 of them
  HTML tables (at 0.19.0, 424 files: 1,252 in 106, 207 HTML; at 0.18.0 and 0.17.0, 417 files: 1,249 in 105, 205 HTML; at 0.16.0, 374 files: 1,206 in 87, 203 HTML; at 0.15.0, 260 files: 1,090 in 67, 173 HTML; at 0.14.0, 195 files: 772 in 38, 108 HTML); most in standards and datasheets (born-digital), then EP and US patents. Before #18–#23:
  776 tables in 32 files (grids without a caption added files; definition tables once cut into
  pieces are one table each).
- **Open:** tables without any rule and without a caption that #51 misses (EP 2 202 308 B1's
  Table I continued under its title alone; its list of polypeptide names in two columns);
  two values one over the other in a cell where the rest of the row has one line (EP 0 777 732 B1's `39` / `40`); multi-line headers of tables without rules (`Wild-Type Amino` /
  `Acid`); scanned sideways tables (EP 3 242 684 B1 pp. 33–34 read transposed); cells spanning
  rows; sequence listings as a grid (#40: no longer drawing sheets, their columns scattered); columns closer than about a line's height merge (an
  ACL paper; US 12 116 349's capsule table, columns 25 and 100); two drawings still pass #18 (a paper's block diagram, a Japanese
  front-page drawing: frames of long labels on a page with some prose); tables in drawings.

## Lessons

- **Count the errors before choosing the remedy.** Item 7 was planned as a second OCR reading
  of long cells; sorting EP 89908987's wrong cells showed one OCR slip among 169 — the rest were
  right text in the wrong row. The fix was a rule of a dozen lines, at no cost in time.

- **Every guard needs its counter-example in the corpus before it is trusted.** Three of the
  taller-header guards (#13, #16, #17) each fixed one document and broke another; only the full
  regression showed it.
- **A table found where there is none costs more than a table missed.** A missed table stays
  readable text; a drawing's boxes read as a table scramble its labels into cells. So the
  uncaptioned grids (#18) ask for evidence of a real table, not the absence of a drawing.
- **Measure page by page before choosing a threshold.** The share of lower-case words separated
  drawings from text pages only together with the cell statistics; either alone let through
  junk or dropped the CJK search reports' tables.

## Appendix: where the kept heuristics are

Each kept heuristic of the table above with the commit that introduced it (`git show HASH`) and
where it is implemented now (line numbers as of the commit that last updated this appendix;
later changes move them).

| # | Commit | Where |
|---|---|---|
| 1 | cd8cc32 | `src/pipeline/content/tables.rs:91` |
| 2 | cd8cc32 | `src/pipeline/txt/inserts.rs:145` |
| 3 | cd8cc32 | `src/pipeline/txt/inserts.rs:260` |
| 4 | feba283 | `src/pipeline/content/tables.rs:433` |
| 5 | 2a5df07 | `src/pipeline/content/rules.rs:19`, `src/pipeline/content/tables.rs:939` |
| 6 | 2a5df07 | `src/pipeline/content/tables.rs:181` |
| 8 | 2a5df07 | `src/pipeline/content/tables.rs:915` |
| 10 | 84607b4 | `src/pipeline/content/tables.rs:256`, `src/pipeline/content/tables.rs:301` |
| 11 | 84607b4 | `src/pipeline/content/tables.rs:128` |
| 12 | 84607b4 | `src/pipeline/content/tables.rs:808`, `src/pipeline/txt/flow.rs:384` |
| 14 | 159b60e | `src/pipeline/content/tables.rs:486`, `src/pipeline/content/tables.rs:770` |
| 15 | 159b60e | `src/pipeline/content/tables.rs:521` |
| 18 | 159b60e | `src/pipeline/content/tables.rs:852`, `src/pipeline/page/contents.rs:18` |
| 20 | 159b60e | `src/pipeline/content/tables.rs:886`, `src/pipeline/txt/flow.rs:432` |
| 22 | b4e870e | `src/pipeline/content/tables.rs:638` |
| 23 | b4e870e | `src/pipeline/content/tables.rs:198` |
| 26 | 73bb787 | `src/pipeline/content/tables.rs:1003`, `src/pipeline/page/born_digital.rs:105`, `src/pipeline/page/mod.rs:247` |
| 27 | 73bb787 | `src/pipeline/content/tables.rs:386`, `src/pipeline/content/tables.rs:220` |
| 30 | 73bb787 | `src/pipeline/txt/flow.rs:110` |
| 31 | 73bb787 | `src/pipeline/patent/drawings.rs:143`, `src/pipeline/patent/drawings.rs:128`, `src/pipeline/layout/mod.rs:1524` |
| 35 | 594fc9a | `src/pipeline/content/tables.rs:1004` |
| 36 | 594fc9a | `src/pipeline/content/tables.rs:1314` |
| 37 | 594fc9a | `src/pipeline/content/tables.rs:995`, `src/pipeline/content/tables.rs:1434` |
| 38 | 594fc9a | `src/pipeline/layout/mod.rs:1446` |
| 39 | 594fc9a | `src/pipeline/txt/wording.rs:120` |
| 40 | 594fc9a | `src/pipeline/patent/drawings.rs:135` |
| 44 | 594fc9a | `src/pipeline/content/tables.rs:1467` |
| 45 | 594fc9a | `src/pipeline/content/tables.rs:1446` |
| 46 | 594fc9a | `src/pipeline/txt/wording.rs:142` |
| 47 | 55c69ed | `src/pipeline/content/tables.rs:220` |
| 48 | 55c69ed | `src/pipeline/content/tables.rs:386` |
| 49 | 55c69ed | `src/pipeline/content/tables.rs:218` |
| 51 | 55c69ed | `src/pipeline/content/tables.rs:1043`, `src/pipeline/content/tables.rs:1289` |
| 52 | 55c69ed | `src/pipeline/content/tables.rs:218` |
| 53 | 55c69ed | `src/pipeline/layout/mod.rs:1446` |
| 54 | 55c69ed | `src/pipeline/layout/mod.rs:1446` |
| 55 | 55c69ed | `src/pipeline/content/tables.rs:1154`, `src/pipeline/content/tables.rs:1177`, `src/pipeline/content/tables.rs:1181` |
| 56 | 55c69ed | `src/pipeline/content/tables.rs:1074`, `src/pipeline/content/tables.rs:1113` |
| 58 | c5157f7 | `src/pipeline/content/rules.rs:42` |
| 59 | c83cf21 | `src/pipeline/page/contents.rs:24`, `src/pipeline/patent/inid.rs:49` |
| 60 | c5157f7 | `src/pipeline/content/tables.rs:101` |
| 61 | c5157f7 | `src/pipeline/content/tables.rs:326` |
| 62 | c5157f7 | `src/pipeline/content/tables.rs:1133` |
| 63 | c5157f7 | `src/pipeline/content/tables.rs:895` |
| 64 | c5157f7 | `src/pipeline/content/tables.rs:218` |
