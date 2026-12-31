# Sequence listings: what was tried

A record of every heuristic tried for reading the pages of a sequence listing (nucleotide and
amino-acid sequences printed at the end of biotech publications), in the order tried, with its
measured effect and whether it was kept (owner, 2026-12-22). Compiled from the decision record
(ADR-0185 to ADR-0187, ADR-0190) and PROGRESS. Keep it up to date: add a row for every heuristic tried, kept or not,
and refresh the figures with each minor release.

## Scope and how effects were measured

- **Listings in WIPO ST.25 form:** tags (`<210>` sequence number, `<211>` length, `<212>` type,
  `<400>` the sequence), nucleotides in groups of ten, sixty to a row with the row's last
  position at the right; a coding sequence (CDS) as codons over the amino acids they code for,
  numbered in fives under them; proteins as three-letter codes (`Met Ala`), sixteen to a row.
  Older listings (`(2) INFORMATION FOR SEQ ID NO: 1:`) have the same rows, often in capitals.
- **Listings in WIPO ST.26 form, printed:** numbered items (`3-1-1 Sequence Number [ID] 1`,
  `3-1-5 Residues`) in a ruled table, nucleotides or one-letter protein codes in groups of ten,
  the row's last position at the right; or as `SEQ ID NO: 1 moltype = AA length = 11` with the
  same rows.
  okra marks a listing's pages `[[sequence listing]]` … `[[end sequence listing]]` and writes
  them a row a line, as printed.
- **Not covered yet:** the check of a decoded listing in okra's run log. Born-digital listings
  are only marked (their text is exact already; their rows are written the same way).
- **Measured with:**
  - **The listing's own checks**, which need no reference text: each nucleotide row's letters
    against the difference of its position numbers; each codon against the amino acid printed
    under it (the genetic code); a protein against the translation of its CDS, aligned. A
    script (not in the repository) counts them in okra's text.
  - **Three scanned copies of one filed listing** (the EP Register's, as filed and on file):
    a 16,000-nucleotide sequence, a 1,917-nucleotide CDS with its translation, and the
    638-residue protein. Copies b and c are poorer scans than a.
  - **The corpus regression** (`scripts/regress.sh`, 466 files): which pages are marked, and
    that no page outside a listing changes.
  - **A batch of 21 publications with listings** (AU, CN, DE, EP, FR, US, WO; 1994–2026),
    outside the regression: pages marked, rows fitting their position numbers, older
    sequences against the length their heading gives, claim markers kept.
  - **An image-only copy of a born-digital ST.26 listing** (AU 2025 241 694 A1, 16 pages at
    300 dpi): its residue groups against the born-digital text, in order.

## The heuristics, in order

| # | Heuristic | Effect (measured or observed) | Kept? |
|---|---|---|---|
| 1 | **A listing's page**: three tag lines (`<210>` …, at most twelve words) with a sequence type (`<212> DNA`, `RNA`, `PRT`) or a header tag (`<160>`, `<170>`), or five rows of nucleotides or amino-acid codes | Regression: 132 pages in 5 documents marked (EP 10075154 B1, EP 16702586 B1, EP 95929591 B1, WO 96/05309 A2, TW 202014437 A), no other page; a Korean description whose paragraphs mention `<210>` is not taken | Kept |
| 2 | **A nucleotide row**: two groups or more (one with a position number), three in four starting lower case, three in four clean (1–14 letters), 70 % or more of the letters in `acgtun` | Rows told from prose and amino-acid rows; first with groups of at most 11 letters and a stricter share, widened because a poor copy's rows full of misreads (`ce` for `cc`) failed | Kept, widened |
| 3 | **An amino-acid row**: four codes or more, 75 % of the words codes | — | Kept |
| 4 | **OCR's pieces joined into printed rows**: OCR reads a listing's groups of ten as columns; lines overlapping by more than half the smaller height are one row, each compared with the last three rows | The rows come out as printed instead of column by column | Kept |
| 5 | #4 with rows grown word by word | A codon row and the amino acids under it, printed tight, merged into one row | Replaced by #6 |
| 6 | #4 with rows anchored on their first word | Amino-acid rows with descenders split | Replaced by #4 (lines, not words) |
| 7 | **The group pitch**: the groups' positions on a grid of fixed spacing, to find lost and split groups | Superseded by #8: reading each row again needs no grid | Dropped |
| 8 | **Printed rows from the ink profile, each read again as one line**: runs of rows with ink (more than 2 dark pixels); a band 1.6 times the median height or more split into as many lines, each cut at the thinnest row near where it is expected (a CDS's codons touch the amino acids under them) | Before (OCR's page reading): 119 of 1,564 groups malformed, the CDS not decodable. Now every row is read whole, as one line | Kept |
| 9 | #8's nucleotides read in the full IUPAC alphabet (`n`, `r`, `y`, `d` … for ambiguous bases) | Tesseract chose `d` and `y` for `a` and `g` | Replaced by #10 |
| 10 | **Nucleotides read again in `acgtun`** | The misreads of #9 gone | Kept |
| 11 | #10 with digits allowed, the row's position number in the same reading | A `g` read as `9` | Replaced by #12 |
| 12 | **The residues read left of the position number**, the number from the plain reading | — | Kept |
| 13 | **A group of the wrong length read again alone** (its box widened by 6 pixels), taken if it then has the group's length; the last group is whole when the position numbers say the row is full | Groups that lost or gained a letter in the row's reading set right | Kept |
| 14 | **The new reading taken when its groups fit** (all of the group size, the last at most), or when it has as many groups as the plain reading; else the plain reading stays | A poor new reading does not replace a good plain one | Kept |
| 15 | **Amino-acid codes read again in the codes' letters**; a word one edit from exactly one code set to it: a lower-case two-letter end of one code (`al` → `Val`), a four-letter word one deletion away (`Sser` → `Ser`), a capitalised word one letter away (`GIn` → `Gln`, `Mct` → `Met`) | Codes OCR misread corrected; a word near two codes left alone (`al` was also near `Ala` as a beginning: only endings count) | Kept |
| 16 | **A code from the codon above it**: under a codon row, a word that is no code becomes the codon's translation; words that are no code dropped when there are more words than codons | The three copies: codons matching the amino acid printed under them 638/638, 622/622, 638/638 | Kept |
| 17 | **Numbers read again in digits**, only all-digit words kept | Specks OCR made of descenders (`305 310 315 ) 320`) gone | Kept |
| 18 | **A listing page is one block a row, no paragraphs**, written verbatim between its markers | First as one block for the page: the document's block counts changed (`join_unnumbered`); a block a row keeps them as before | Kept |
| 19 | **A listing page doesn't count against a born-digital document**: in `join_unnumbered`, a scanned listing page in a born-digital publication no longer makes the document a scan | Regression: EP 16702586 B1 (born-digital, its listing scanned) had stopped joining paragraphs across 16 pages; back as before | Kept |
| 20 | **Other rows (tags, headings) as read again (#8)** | A band of specks or a stamp became a garbage line (TW 202014437 A p. 90: `JINJLua\J LT T`); a running header read right by OCR (`202014437`) was garbled and no longer removed | Replaced by #21 |
| 21 | **Other rows as the page's OCR read them**: its words whose middle lies in the band; none, no line | TW 202014437 A p. 90 as before; tags with Chinese text (`<213> 人工序列`) as the Chinese model read them | Kept |
| 22 | **CJK pages read again in English**: the residues and numbers are Latin in any document | TW 202014437 A's listing pages are mostly detected as English already: no change measured | Kept |
| 23 | **DNA read without `u`** unless a `<212> RNA` is on the page (a `gg` set wide reads as `gu`) | TW 202014437 A: rows fitting their numbers 44 → 40 of 72 | Dropped |
| 24 | **Nucleotides in capitals read again too** (`ATG TGC`, older listings): in `ACGTUN`, checked as lower case, written as printed | EP 0 777 732 B1 p. 69: `CTIT` → `CTT`, `C1G` → `CTG`; the codons now also fill the codes under them (#16) | Kept |
| 25 | **Numbers under amino acids run in fives**: right after a row of amino acids, the numbers evenly spaced (none lost), a row that doesn't run in fives set from the numbers that agree most (a tie to the later one) | EP 0 777 732 B1 p. 69: `0 58 60` → `50 55 60` | Kept |
| 26 | **Headings of older listings mark a page**: three of `INFORMATION FOR SEQ ID`, `SEQUENCE DESCRIPTION`, `LENGTH:`, `TOPOLOGY:` … (and German, French: `ANGABEN ZU SEQ ID`, `SEQUENZBESCHREIBUNG`, `LÄNGE:`) with a residue row, or six of them | EP 0 726 274 B1 (German): 14 pages marked, none before; the pages of headings only marked too: EP 95929591 B1 6 → 50 pages, WO 96/05309 A2 14 → 52 | Kept |
| 27 | **ST.26 headings mark a page**: a numbered item (`3-1-1`) followed by `Sequence`, `Molecule`, `Length`, `Features`, `Residues`; counted in rows, since OCR reads the printout's columns apart | AU 2025 241 694 A1: 16 pages marked, 4 before | Kept |
| 28 | **One-letter protein rows**: groups of 1–10 letters of the 25 codes and a trailing position, all groups but the last of ten letters, the last agreeing with the position (`… DAEGTAVAPP PSEQ 114`), under 90 % `ACGTUN` | AU 2025 241 694 A1: no block written as code any more (19 before) | Kept |
| 29 | **Protein rows read again** in 23 letters (not `O`, `U`), a group of the wrong length once more alone; taken when the letters add up to the difference of the row's position and the previous row's | Image-only copy of AU 2025 241 694 A1: 1,511 of 1,602 groups identical, in order, to the born-digital text | Kept |
| 30 | **An ST.26 printout's rules whitened** before the ink profile: columns dark over a third of the height, rows dark over four fifths of the width | The copy's pages had made one band (the vertical rules), then rows read with `\|` no longer ended in their position; with the rules whitened 1,554 of 1,602 groups identical | Kept |
| 31 | **A listing's own lines kept**: tags, older and ST.26 headings, ST.26 feature words (`NonEnglishQualifier Value`) and residue rows never removed as running headers or footers; a listing page's rules take no part in rule margins | ST.26 headings recur at page tops (`3-38 Sequences`, `3-44-5 Residues PGYYALYFDY 10`) and were removed, in the born-digital text too: the copy 1,556 of 1,602; EP 95929591 B1 p. 86 keeps `(ii) MOLECULE TYPE` | Kept |
| 32 | **A row's label left out of its residues**: the leading words that are not all letters (`3-1-5 Residues`) | A misread first group (`€gc`) taken for a label: copy a's codons 638 → 622 | Replaced by #33 |
| 33 | **#32 for item numbers only** (`3-1-5`, and `Residues`); a row without a label read from the page's edge | Copy a back to 638 / 638 | Kept |
| 34 | **Nucleotides in capitals only beside a heading or a tag**, read with the ambiguity codes the row was printed with (`CAYACYAARG`) | EP 10075154 B1 p. 20, a list of primers in the description, marked with #26–#33 and its ambiguity codes lost (`CAYACYAARG` → `CAACTAAG`): no longer marked, read as before | Kept |
| 35 | **The sequence's length from its heading** (`LENGTH:`, `LÄNGE:`, `<211>`) completes a last row without a position number | EP 0 726 274 B1: 31 of 33 sequences as long as their heading says | Kept |
| 36 | **A page where the claims begin is no listing page**: a claims heading alone, before a colon (`I claim:` read `1 claim: ing a CDRL1 …`), or glued to claim 1 (`Patentansprüche 1. …`); the listing's end is read as text with the claims | EP 95929591 B1 p. 119 keeps claims 1–7 (lost when marked); claim markers back in US 11753450 B2 (0 → 21), US 10392616 B2 (0 → 32), EP 3543697 B1 (11 → 16) | Replaced by #38 |
| 37 | **Listing pages give no terms to reference signs** | TW 202014437 A's sheets lose `300 ctccggctcc ggaagcggaa …`, WO 96/05309 A2's `20 gtgcagcttt aattgtgagc` | Kept |
| 38 | **A listing's last page split where the claims begin**: the rows above written as the listing, the rest laid out as text; the claims begin at a heading (#36) or, without one, at a line `1.` and a capital right after the rows; the row blocks carry a mark, since page-level steps remove and join blocks | #36's text ran the listing's end and claim 1 into one paragraph (US 12522651 B2 p. 38); claims after the last row without a heading stayed listing rows. US 12522651 B2: 20 claims marked (none); US 2026/0335418 A1: 57 (none); EP 95929591 B1 p. 119's listing part marked, its claims kept | Kept |
| 39 | **A group still short read letter by letter where the row is set in fixed-width letters**: the pitch from the group starts (a group and a space apart, evenly), the group cut into that many cells, set a cell apart on white, read again; taken when it has the group's length; only for groups short of letters (OCR runs two alike into one: `cc` → `c`) | TW 202014437 A: rows not adding up to their numbers 28 → 12 of 284; the batch of 21: 2,877 → 2,964 of 3,314 nucleotide rows fit, none lost (EP 3 858 999 A1 717 → 762, US 2026/0335418 A1 859 → 891). Also on longer groups: rows mixing codons and groups of ten had their groups of ten cut to three (WO 96/05309 A2), so only short ones | Kept |
| 40 | **The listing's own checks reported with the numbering check**: nucleotide rows against their position numbers, amino-acid rows against the numbers under them (every fifth, the first), codons against the amino acid under them (lined up from the left or the right: a codon before the start codon has none), rows of misread codes counted; the count taken again after a line not read as a row, from the next numbers where a page begins inside a sequence; numbers OCR ran together (`1 5` read `15`) accepted when their digits are right | `check the text: sequence listing: 12 of 284 rows don't add up to their position numbers` (TW 202014437 A); EP 16702586 B1 and 9 of the batch with nothing to report; what is reported was checked against the pages (rows lost whole, letters lost, codes misread) | Kept |

## Where it stands

- **Three scanned copies of one filed listing (2026-12-22):**

  | Copy | Rows fitting their numbers | Codons matching the code under them | Protein against the CDS's translation |
  |---|---|---|---|
  | a | 306 / 307 | 638 / 638 | 638 / 638 |
  | b | 305 / 307 | 622 / 622 | 622 / 638 (a CDS row lost) |
  | c | 306 / 307 | 638 / 638 | 638 / 638 |

  Across the copies, the 16,000-nucleotide sequence differs in 2 letters between a and c; b
  has two `a`/`g` substitutions and lost one group of ten `c`.
- **Regression:** TW 202014437 A, 272 of 284 rows add up to their numbers (#39, #40);
  EP 10075154 B1, 72 of 74 rows fit their numbers; EP 0 777 732 B1 p. 69 (the
  SHOWCASE example) as printed. Five documents have listing pages; no other page is marked.
- **The batch of 21 (2026-12-22):** the 16 that print a listing all have it marked (5 print
  none); 2,964 of 3,314 nucleotide rows fit their position numbers (2,877 before #39;
  born-digital AU 2019 202 199 B2 365 / 374, scanned EP 3 858 999 A1 762 / 850); EP 0 726 274 B1's older sequences 31 of 33 as
  long as their headings say.
- **AU 2025 241 694 A1, image-only:** 1,556 of 1,602 residue groups identical, in order; one
  group misread (`IIL` → `ITL`), one row of four groups lost.
- **Open:**
  - TW 202014437 A's listing, its letters set wide: 12 of 284 rows still short of letters,
    where the groups' boxes are off and the cells miss their letters.
  - A row lost whole is reported (#40), not restored.
  - OCR may read a claims heading and the next column's words as one line (`1 claim: ing a
    CDRL1 …`, US 12522651 B2): those words stay on the heading's line.
  - The check compares rows with their numbers and codons with the amino acid under them;
    a protein against the translation of its coding sequence is not checked.

## Lessons

- **A regular layout is a check.** Position numbers, groups of ten and the genetic code say
  where OCR went wrong without any reference text; every row of the table above was measured
  with them.
- **Read a row as a row.** OCR's page analysis cut the listing into columns; most of the gain
  came from finding the printed lines in the ink and reading each one alone in its alphabet
  (#8, #10), not from correcting OCR's page reading.
- **Watch the document-wide rules.** A page laid out differently changes counts made over the
  whole document: the listing pages changed paragraph joining in the text before them (#18,
  #19). The regression found it; the listing's own checks could not.

## Appendix: where the kept heuristics are

Each kept heuristic of the table above with the commit that introduced it (`git show HASH`) and
where it is implemented now (line numbers as of the commit that last updated this appendix;
later changes move them).

| # | Commit | Where |
|---|---|---|
| 1 | f7ad6e6 | `src/pipeline/content/sequences.rs:702` (`listing_page`), `src/pipeline/layout/mod.rs:1602` |
| 2 | f7ad6e6 | `src/pipeline/content/sequences.rs:183` (`nucleotide_row`) |
| 3 | f7ad6e6 | `src/pipeline/content/sequences.rs:613` (`amino_row`) |
| 4 | f7ad6e6 | `src/pipeline/content/sequences.rs:620` (`rows`), `src/pipeline/content/sequences.rs:635` (`row_groups`) |
| 8 | f7ad6e6 | `src/pipeline/content/sequences.rs:515` (`bands`), `src/pipeline/page/rereading.rs:329` (`sequence_page`) |
| 10, 12–14 | f7ad6e6 | `src/pipeline/page/rereading.rs:329` (`sequence_page`), `src/pipeline/content/sequences.rs:240` (`group_size`), `src/pipeline/content/sequences.rs:250` (`fits`) |
| 15 | f7ad6e6 | `src/pipeline/content/sequences.rs:560` (`amino`) |
| 15–16 | f7ad6e6 | `src/pipeline/page/rereading.rs:589`, `src/pipeline/content/sequences.rs:264` (`translate`) |
| 17 | f7ad6e6 | `src/pipeline/content/sequences.rs:477` (`number_row`), `src/pipeline/page/rereading.rs:619` |
| 18 | f7ad6e6 | `src/pipeline/layout/mod.rs:1602`, `src/pipeline/txt/flow.rs:257` |
| 19 | f7ad6e6 | `src/pipeline/layout/mod.rs:585` (`join_unnumbered`) |
| 21 | 2a42ba1 | `src/pipeline/page/rereading.rs:642` |
| 22 | f7ad6e6 | `src/pipeline/page/rereading.rs:351` |
| 24 | 2a42ba1 | `src/pipeline/page/rereading.rs:426` (`capitals`), `src/pipeline/content/sequences.rs:223` (`capitals`) |
| 25 | 2a42ba1 | `src/pipeline/page/rereading.rs:629`, `src/pipeline/content/sequences.rs:488` (`protein_numbers`) |
| 26 | 7fa1700 | `src/pipeline/content/sequences.rs:44` (`old_heading`), `src/pipeline/content/sequences.rs:702` (`listing_page`) |
| 27 | 7fa1700 | `src/pipeline/content/sequences.rs:83` (`st26_heading`) |
| 28 | 7fa1700 | `src/pipeline/content/sequences.rs:112` (`protein_row`) |
| 29 | 7fa1700 | `src/pipeline/page/rereading.rs:533` (`sequence_page`) |
| 30 | 7fa1700 | `src/pipeline/page/rereading.rs:354` (`sequence_page`) |
| 31 | 7fa1700 | `src/pipeline/content/sequences.rs:139` (`listing_line`), `src/pipeline/layout/mod.rs:1157` (`running_lines`), `src/pipeline/layout/mod.rs:822` (`rule_margins`) |
| 33 | 7fa1700 | `src/pipeline/content/sequences.rs:160` (`label_words`), `src/pipeline/page/rereading.rs:457` |
| 34 | 7fa1700 | `src/pipeline/content/sequences.rs:726` (`listing_page`), `src/pipeline/page/rereading.rs:436` |
| 35 | 7fa1700 | `src/pipeline/content/sequences.rs:73` (`heading_length`), `src/pipeline/page/rereading.rs:653` |
| 36 | 7fa1700 | `src/pipeline/patent/claims.rs:583` (`opens_claims`), `src/pipeline/content/sequences.rs:702` (`listing_page`) |
| 37 | 7fa1700 | `src/pipeline/layout/mod.rs:456` (`describe_drawings`) |
| 38 | 2a65edb | `src/pipeline/content/sequences.rs:679` (`claims_cut`), `src/pipeline/layout/mod.rs:1575` (`analyze`), `src/pipeline/txt/flow.rs:257` (`listing`), `src/pipeline/page/rereading.rs:343` (`sequence_page`) |
| 39 | 05111dc | `src/pipeline/content/sequences.rs:435` (`pitch`), `src/pipeline/content/sequences.rs:453` (`spaced_cells`), `src/pipeline/page/rereading.rs:507` |
| 40 | 05111dc | `src/pipeline/content/sequences.rs:285` (`check`), `src/pipeline/patent/numbering.rs:222` |
