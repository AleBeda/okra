# Sequence listings: what was tried

A record of every heuristic tried for reading the pages of a sequence listing (nucleotide and
amino-acid sequences printed at the end of biotech publications), in the order tried, with its
measured effect and whether it was kept (owner, 2026-12-22). Compiled from the decision record
(ADR-0185) and PROGRESS. Keep it up to date: add a row for every heuristic tried, kept or not,
and refresh the figures with each minor release.

## Scope and how effects were measured

- **Listings in WIPO ST.25 form:** tags (`<210>` sequence number, `<211>` length, `<212>` type,
  `<400>` the sequence), nucleotides in groups of ten, sixty to a row with the row's last
  position at the right; a coding sequence (CDS) as codons over the amino acids they code for,
  numbered in fives under them; proteins as three-letter codes (`Met Ala`), sixteen to a row.
  Older listings (`(2) INFORMATION FOR SEQ ID NO: 1:`) have the same rows, often in capitals.
  okra marks a listing's pages `[[sequence listing]]` … `[[end sequence listing]]` and writes
  them a row a line, as printed.
- **Not covered yet:** printed ST.26 listings (none in the corpus), born-digital listings (their
  text is exact already; their rows are written the same way), and the check of a decoded
  listing in okra's run log.
- **Measured with:**
  - **The listing's own checks**, which need no reference text: each nucleotide row's letters
    against the difference of its position numbers; each codon against the amino acid printed
    under it (the genetic code); a protein against the translation of its CDS, aligned. A
    script (not in the repository) counts them in okra's text.
  - **Three scanned copies of one filed listing** (the EP Register's, as filed and on file):
    a 16,000-nucleotide sequence, a 1,917-nucleotide CDS with its translation, and the
    638-residue protein. Copies b and c are poorer scans than a.
  - **The corpus regression** (`scripts/regress.sh`, 424 files): which pages are marked, and
    that no page outside a listing changes.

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

## Where it stands

- **Three scanned copies of one filed listing (2026-12-22):**

  | Copy | Rows fitting their numbers | Codons matching the code under them | Protein against the CDS's translation |
  |---|---|---|---|
  | a | 306 / 307 | 638 / 638 | 638 / 638 |
  | b | 305 / 307 | 622 / 622 | 622 / 638 (a CDS row lost) |
  | c | 306 / 307 | 638 / 638 | 638 / 638 |

  Across the copies, the 16,000-nucleotide sequence differs in 2 letters between a and c; b
  has two `a`/`g` substitutions and lost one group of ten `c`.
- **Regression:** EP 10075154 B1, 72 of 74 rows fit their numbers; EP 0 777 732 B1 p. 69 (the
  SHOWCASE example) as printed.
- **Open:**
  - TW 202014437 A's listing, its letters set wide: 44 of 72 rows fit; letters are lost inside
    the groups.
  - A row lost whole (copy b) is not noticed: the position numbers would show it.
  - Older listings are marked only where their residue rows are found; their tag pages
    (`(A) LENGTH: 23 base pairs`) are not.
  - Printed ST.26 listings, born-digital listings: untested.
  - The listing's checks (rows, codons, translation) are not reported in the run log.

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
| 1 | f7ad6e6 | `src/pipeline/content/sequences.rs:334` (`listing_page`), `src/pipeline/layout/mod.rs:1384` |
| 2 | f7ad6e6 | `src/pipeline/content/sequences.rs:48` (`nucleotide_row`) |
| 3 | f7ad6e6 | `src/pipeline/content/sequences.rs:272` (`amino_row`) |
| 4 | f7ad6e6 | `src/pipeline/content/sequences.rs:279` (`rows`), `src/pipeline/content/sequences.rs:294` (`row_groups`) |
| 8 | f7ad6e6 | `src/pipeline/content/sequences.rs:174` (`bands`), `src/pipeline/mod.rs:1412` (`sequence_page`) |
| 10, 12–14 | f7ad6e6 | `src/pipeline/mod.rs:1499`–`1529` (`sequence_page`), `src/pipeline/content/sequences.rs:94` (`group_size`), `src/pipeline/content/sequences.rs:104` (`fits`) |
| 15 | f7ad6e6 | `src/pipeline/content/sequences.rs:219` (`amino`) |
| 15–16 | f7ad6e6 | `src/pipeline/mod.rs:1530`, `src/pipeline/content/sequences.rs:118` (`translate`) |
| 17 | f7ad6e6 | `src/pipeline/content/sequences.rs:136` (`number_row`), `src/pipeline/mod.rs:1560` |
| 18 | f7ad6e6 | `src/pipeline/layout/mod.rs:1384`, `src/pipeline/txt.rs:698` |
| 19 | f7ad6e6 | `src/pipeline/layout/mod.rs:468` (`join_unnumbered`) |
| 21 | 2a42ba1 | `src/pipeline/mod.rs:1583` |
| 22 | f7ad6e6 | `src/pipeline/mod.rs:1427` |
| 24 | 2a42ba1 | `src/pipeline/mod.rs:1476` (`capitals`), `src/pipeline/content/sequences.rs:77` (`capitals`) |
| 25 | 2a42ba1 | `src/pipeline/mod.rs:1570`, `src/pipeline/content/sequences.rs:147` (`protein_numbers`) |
