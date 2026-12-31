# Paragraph and claim numbers: what was tried

A record of every heuristic tried for reading paragraph numbers, claim numbers and numbered
embodiments in patent documents, in the order tried, with its measured effect and whether it was
kept (owner, 2026-12-04). Compiled from the decision records (ADR-0006, ADR-0011, ADR-0019,
ADR-0043, ADR-0058, ADR-0071, ADR-0072, ADR-0103, ADR-0108, ADR-0112, ADR-0113, ADR-0135, ADR-0136, ADR-0208,
ADR-0220, ADR-0221) and PROGRESS. Keep
it up to date: add a row for every heuristic tried, kept or not.

## Scope and how effects were measured

- **Paragraph numbers** (`[0012]`, `[00395]`, WO-style `[48]`, JP `【0012】`) are kept as printed
  (ADR-0019) and start their paragraphs; **claim numbers** (`1.`, `Claim 1`, `【請求項1】`,
  `청구항1`, `[Revendication 1]`) start claims tagged `[[claim N]]` with a claim tree (ADR-0043).
  Both run 1, 2, 3 … by rule, so a gap, a double or a number out of order is an error without
  any reference: the numbering check (#27) reports them.
- **Embodiments** numbered explicitly (`Embodiment 2`, `第2実施形態`) get `[[embodiment N]]`
  where each is explained in detail (#33).
- **Measured with:** the owner's true claim counts for 25 documents (`tests/derived/claims.tsv`;
  `scripts/regress.sh` prints found/expected), the corpus regression (140–190 files over time),
  okra's numbering check over the regression outputs, the owner's reviews against the EPO's XML
  (EP 0 197 648 B1), and `okra compare`'s structure summary.

## The heuristics, in order

| # | Heuristic | Effect (measured or observed) | Kept? |
|---|---|---|---|
| 1 | **Paragraph numbers recognised and kept as printed**: 1–5 digits in `[…]` or `【…】`, full-width digits too; never normalised | `[48]` stays `[48]`, `[0048]` stays `[0048]` | Kept |
| 2 | **Misread numbers repaired from the sequence** (`O`→`0`, `I`/`l`→`1`), only within two character edits of the value the neighbours imply | Numbers that break the sequence repaired; correct ones never touched | Kept |
| 3 | **A paragraph number starts a paragraph** | Paragraphs joined by OCR separated at their numbers | Kept |
| 4 | **A lone number on its own line** goes with the text after it | Numbers printed in a hanging column stay with their paragraph | Kept |
| 5 | **Claims tagged** (`[[claim N]]`): runs numbered 1, 2, 3 … (up to two missing numbers tolerated; a new 1 is another set), counted after a claims heading or with back-references | US5913228 1–25, EP3614251 A1 1–15, B1 1–11 ×3, JP2024177045 A 1–10, CN 17 of 20, KR 11 of 13; no wrong tags | Kept |
| 6 | **A claim number after a sentence end starts a paragraph** | CN claims no longer joined (`…停用。 10 .根据权利要求9…`) | Kept |
| 7 | **FR hanging claim labels** `[Revendication N]` (two OCR words) joined into one label beside their text | FR 3 147 484 A1: 0 → 9 claims | Kept |
| 8 | A claim number read with a comma (`4, The`) continues a run when it is the next number and a capital follows | EP17830981 CLMS: claim 4 back | Kept |
| 9 | **Numbered documents:** a block after a numbered one that starts without a number continues it (not a claim, item or heading) | Split-off description paragraphs on three edrex files 10 → 2, 143 → 30, 58 → 12; no words lost | Kept |
| 10 | **A claims heading glued to claim 1** (`Claims 1. A mobile robot`, `CLAIMS:`, `Patentansprüche`, `Revendications`) no longer hides it | EP24819479: 15 claims tagged | Kept |
| 11 | **Margin re-read for claim labels**: the strip left of the body's edge read again as one block; `N.`, `[N]`, `【N】`, and a bare `N` only aligned with an `N.` of the strip | EP13817261 A2 3 → 46, EDREXFINAL 0 → 37, EP14896903 A1 7 → 16/20 | Kept |
| 12 | **Labels attached, never inserted**: each to the front of the text line beside it; a label beside no line is dropped | A page's last claim no longer goes to the footer; no `9.` from a cover page | Kept |
| 13 | **Hanging `N.`** in the margin or at a first-line indent (a lone bare `N` when aligned with the page's labels) | A word `100.` wrapped at a column's end stays (a column gap away) | Kept |
| 14 | **Claim runs**: a document labels its claims one way; OCR damage counts only as the next expected number in a claim that refers back (`1.` for `11.`, `. The`, `36 The`, `4, The`, or the run's opening words) | All 25 documents with the owner's counts exact | Kept |
| 15 | `[N]` (1–3 digits) as a claim number | 36 false claims in WO2015020283 (KR WO publications number paragraphs `[1]`, `[2]`) | Rejected |
| 16 | **CJK sentence ends** (`。！？：；．`) end paragraphs; a page starting with a claim is never joined to the page before | HK40075306B 0 → 17/17 claims, HK40068085A 17 → 20/20 | Kept |
| 17 | **KR/TW claim labels are never page furniture** (`청구항 ##` recurring at page tops); `請求項N】` with its `【` lost | KR and TW claims kept | Kept |
| 18 | **Last gaps**: `. An optical …` as claim 1 before claim 2; unnumbered paragraphs that start with a capital and refer back fill a gap of exactly as many numbers | CLMSABEX claim 1, HWA 2017 claim 28 | Kept |
| 19 | **Bracketless paragraph numbers** (`0001]` → `[0001]`, word level) | KR paragraph-number recall 0 → 0.91–1.0 | Kept |
| 20 | A paragraph naming a claim in its first 100 characters as a claim start (owner's suggestion) | Examination documents ("The subject-matter of claim 2 …") got false claim trees; KR clauses became claims | Rejected |
| 21 | **A paragraph's first line at a page top is no running header** (words, half the width, a lowercase word follows) | Three lost paragraph openings back (owner's review); 11 corpus files gain lines | Kept |
| 22 | **Claim numbers in a two-column scan's gutter**: a label strip read at every column's left edge | EP 0 197 648 B1: claim markers 9 → 26 (owner's review: 19 spots "only in the XML") | Kept |
| 23 | **Labels in a strip's line-number column dropped** (three or more bare multiples of 5 in line) | A US grant's `30` read as `5.` gone; two French claims lost a stray `25.` | Kept |
| 24 | **A lone label joined to the next paragraph** when that has no number and the label continues the numbering (1, or at most two past the last) | EP 0 197 648 B1's German claim 1; without the numbering condition a stray `31.` broke WO2005011681's claims | Kept (with the condition) |
| 25 | **OCR's form of the German claims heading** (`Patentanspriiche`, `-ansprueche`) | The German claim set recognised | Kept |
| 26 | **Application numbers and dated footers as running lines** (six digits or more with `. , / -`: `24943010.9`, `1 09.07.2026`, `4,041,467`) | EP 24943010 description: 50 stray numbers gone, paragraph 0021 whole again; footers and headers gone in three more files | Kept |
| 27 | **Numbering check**: paragraph and claim numbers missing, doubled or out of order, reported after the file and in the log | Flags 31 of 168 corpus files; the rest of this table's last rows came from what it found | Kept |
| 28 | **Damaged label double-check**: a missing number looked for between its neighbours as OCR misread it (`.0177]`, `[0097`, a bare `0097` after a sentence end, `。` included); the paragraph starts there | KR 10-1444091 B1: 0177 back; JP pamphlet (EP17830981): gaps from about 30 ranges to 16 | Kept |
| 29 | **Run-together claims split** where a missing claim's label stands inside the claim before (`청구항N`, `【請求項N】`, `N.` after a sentence end before a capital) | KR 10-1444091 B1: 11 → 15 claims (deleted claims 4, 5, 13, 14 on one line); US12116349 claim 52 back | Kept |
| 30 | **Lost label brackets restored** at a paragraph start (`0096`, `[0102` → `[0096]`, `[0102]`), with two intact labels of that width or five such starts in order | JP pamphlet (EP17830981): paragraph numbers 4 → 119; FR A1s +1 to +3 each | Kept |
| 31 | **CJK paragraphs at first-line indents** (a CJK line indented 1.2–4.5 characters, the next back at the edge; a hanging indent is the other shape) | WO 2025/255847 A1 (Chinese): one paragraph per page before; seven CN/HK/JP corpus files gain paragraph breaks | Kept |
| 32 | **CJK claims headings glued to claim 1** (`权利要求书 1. 一种…`, `特許請求の範囲`, `청구범위`) | WO 2025/255847 A1: 0 → 18 claims | Kept |
| 33 | **`[[embodiment N]]`** at each explicitly numbered embodiment's headline (Japanese publications head them: owner), else at its first mention in the detailed description (from its heading, else after the list of drawings) up to the claims; numbered in order, at least two | EP 24943010: 5 at their detailed parts; EP 1 725 046 B1: 9 on their headlines; JP pamphlet: 4 on their headlines; no other corpus file tagged | Kept |
| 34 | **Embodiment headlines glued to the paragraph before** split off (`… can be reduced. Embodiment 3.`, after a section heading too); a headline's opening bracket lost to the paragraph number given back (`[0097] [第2実施形態]`) | EP 1 725 046 B1: nine headlines on their own | Kept |
| 35 | **A line opening a numbered paragraph is never header or footer** (margin group, running lines) | EP 24943010 (born-digital): paragraphs 0206, 0229, 0230, 0286 back (one-line paragraphs recurring at page bottoms) | Kept |
| 36 | **A top or bottom line carrying on the sentence before it is text** (the line before open; this one lowercase, or after *to*/*of*/… a capital with two lowercase words; never furniture-like), the previous page's last line counting | EP 24943010: 0207, 0230, 0241, 0287, 0288 whole again; EP 25168970: recurring page-bottom lines kept | Kept |
| 37 | Protected lines dropped from the repetition count | A header recurring on other pages fell below three pages and stayed everywhere (`Vossius & Partner`) | Rejected (protected lines count, only their removal is skipped) |
| 38 | **The share for joining unnumbered blocks counts sentence starts** where a born-digital document's blocks are lines | EP 24943010: 0021 whole (407 numbered of 1533 line-blocks before); for every document it took claims printed without a full stop (claim 36, `S.`) | Kept, born-digital line-blocks only |
| 39 | **A block after an open full line of prose continues it** whatever its first word (`(ISP), a …`, `100. The …`), not a damaged paragraph label | Split paragraphs joined in 23 corpus files, no word changed; first without the conditions it joined headings' claims, Korean words and `[002'9]` | Kept (with the conditions) |
| 40 | **A page with a paragraph number starting a line of text is a text page**, however little text it has (fewer than 8 full lines above a table) | EP 4 024 803 A1: pages 10–11 (`[0064]`, `[0065]`, Tableau 2) had been read as drawing sheets, two paragraphs lost; also US 2010/0282467 A1 p. 12, EP 24727998 EDREX p. 2 | Kept |
| 41 | **A paragraph number is no page furniture**: the last or first block of a page that is only a short number-like token (`-10-`) is a page number, but not `[0266]` | EP 1 725 046 B1: `[0266]` alone above a formula image at a page foot was removed as a page number | Kept |
| 42 | **A lone number is merged into the block below it only when that block starts within three line heights and has no number of its own** | `[0265]` above a formula image kept its own paragraph (was glued to the heading five lines down); CN, HK: `[0086]` above a table image no longer swallowed into `[0087] …` (counted as one) | Kept |
| 43 | … in the text pass, a bracketed number alone is not joined to a following heading (≤12 words, no closing punctuation) | `[0265]` / `1-3) Isotropic Transformation …` | Kept |
| 44 | **A paragraph number left of a table's first row is kept before the table** | KR 2024-0162524 A: `[0043]`, `[0065]`, `[0067]`, `[0069]` had been swallowed by their tables | Kept |
| 45 | **Hanging numbers that lost a bracket** (`[0061`, `[0062` in a margin column beside short formula lines) attach to the text line beside them; brackets restored later (#30) | French A1 scans (INPI): FR 3 141 379 A1 17 missing → 0, FR 3 143 918 A1 9 → 0, FR 3 139 915 A1 16 → 0, FR 3 132 576 A1 8 → 2; the noise OCR reads beside the column (`is A RE Ces DC`) now ends the paragraph before; a formula line that got its number back loses its `[[formula]]` tag (FR 3 132 576 A1) | Kept |
| 46 | **Header and footer lines removed on other pages count for the running-line test**: first any similar one | CN 2024 18885068 A: `CN 118885068 A` left in the short last claims page once the last description page counted as text (#40); but a thesis lost its contents heading and an entry like its chapter running heads, and US 8 676 707 lost `phone` (the end of `Tele-` at a column top) | Narrowed (#47) |
| 47 | … only the same line, and only one with a number | CN header and stray page numbers gone; other running headers and form footers removed in 30 files (`VOLUME 9, 2021`, `US 12,128,039 B2 35`, `EPO Form 1200…`) | Kept |
| 48 | **A run-together claim label `청구항 N` also with a space** (KR prints both) | KR 10-1444091 B1: deleted claims `청구항 3 삭제청구항 4 삭제청구항 5 …` split, claims 4, 5, 13, 14 back | Kept |
| 49 | **A missing claim's `N.` inside a paragraph also after page and column markers** (the sentence end is before them) | US 12 128 039 B2: `-4-ol. [[page 21]] [[col. 35]] 9. The method of claim 8` | Kept |
| 50 | … **and as `N,`** (OCR's comma for the full stop), written `N.` | WO 2005/011681 A1 `H. 4, A compound`, WO 2024/238178 A1 (two copies) `environment. 2, The method` | Kept |
| 51 | … **and after a lone mark of noise opening the paragraph**, which goes | EP 19193791 CLMS: `~ 11. The mobile terminal` | Kept |
| 52 | **Claim 1 misread after a claims heading**: the first numbered paragraph after the heading, independent, before claim 2, is claim 1 (`4.` for `1.`) | A German priority document (EP 23715853): no claims → 24 of 24 | Kept |
| 53 | **Renumbering marks of marked-up amended claims**: the new number printed beside the struck-out old one read as one (`34.`, `1149.`, `64H.`); its prefix that continues the run is the claim | Four annotated claim sets (CLMS-HWA): 2 → 12 of 15, 4 → 11 of 11, 1 → 10 of 13; no other change over the fast regression | Kept |
| 54 | **Struck word labels** (`{Revendieation4{[Revendication 18]`): the new label's number; a claim stuck behind a struck label inside the previous claim split off | A French letter's annex of amended claims (EP 23715825): 11 → 19 of 19 | Kept |
| 55 | **A digit misread as a mark** (`1%.` for `11.`, in a dependent claim) and a stray underscore after the number (`21. _Herstellungsverfahren`) | The priority document's claims 11 and 21 | Kept |
| 56 | **Marked-up amended claims as a sequential renumbering** (owner: claims are mostly deleted or merged, so new numbers run on and old ones only grow): every label's candidate new numbers (the last of a separated pair `6-3.`, any split of a glued one `1149.`), the numbering that explains the most claims chosen by dynamic programming | 22 annotated sets against their clean copies: 246 → 287 of 301 claims (82 → 95 %), none beyond the clean count; 3 of 287 unlike the clean claim, from an error in one clean copy | Kept |
| 57 | … checking the old numbers' offset (never decreasing under deletions) | Struck digits misread (`42-10.` for 12 → 10): the old numbers would mislead; used only to tell that a set is marked up | Not used |
| 58 | **Deleted claims whose struck numbers OCR misread**: a number one digit off the expected one (`11.` for 41, `13.` for 43, `77.` for 74) when the next claim number found carries on from it; an unnumbered claim in a gap of one that opens like the claim after it (`~~A compact optical …` before `~~39. A compact optical …`) | EP 13817261's 2020 marked-up claims: deleted claims 38, 41, 43 and 44 marked (all ten now), no longer flagged by the check; EP 0 768 277 A1 claim 74 | Kept |
| 59 | **Independent claims of another category defined by reference** (PLAN 17; `1 ⇠ 8`, a dotted arrow in the chart): no definite article, and before its reference the claim names something else, a category noun not its own (method, use, program, medium, user interface, signal, product: device, apparatus, system, composition; German and French too) or, naming none, a thing while the claims it refers to are of another category; only linking words (`A method as described in claim 16`) make it dependent | 32 corpus files: devices, media and programs for methods, processes and uses of products, compositions of particles made by a process. Read first from the claim referred to: `In a computer system …, a method` taken for a system made its method claims look like another category (US 6 049 854); then from any words before the reference: `A process for producing zinc oxide particles according to claim 1` (EP 0 768 277 A1, 35 claims) and `zur Verwendung nach Anspruch 1` marked; both rejected | Kept |
| 60 | **Claim labels at a page's edge** never running lines (`[Claim 4]` the last line of a page, `[Claim 9]` the first), and a label closed by a parenthesis (`[Claim 11)`, printed `【Claim 11】`) still a label | EP 24823691's CLMSABEX: 13 of 13 claims (the owner's Windows run lost 4 and 9; the Mac lost 11) | Kept |
| 61 | #59's category nouns: **`module`** (`Modul`, `module`) names a product, like `device` (owner) | Owner's addition; no regression file changed | Kept |
| 62 | **Section numbers drawn after the text of a born-digital page joined to their paragraphs**: a section number alone on its line (one or two digits, up to four parts), in the left margin, joins the line to its right that starts at a left edge of the text; not a column of line numbers (multiples of 5, right-aligned). Built in drawing order, the numbers came last on the page and were removed as page furniture | A born-digital EPO search opinion: every section number found, each starting its paragraph (`3.1 D3 discloses …`); a scan of the same communication had them already. Regression: two papers' footnote markers and a datasheet's register bit numbers join their text; nothing else changed | Kept |
| 63 | **Only the page before decides whether a page's first block continues it**: a flag a block got from a block above it on its page that was removed later (a running header) is cleared; and **a comma closing a page runs on**, however short the line (in scripts without lower case the only sign) | A set of marked-up claims: claim 12, under a header, no longer run into claim 11. Regression: finished paragraphs no longer joined across pages (IPRPs, a cover page, references); 76 page breaks after a comma in 40 files now joined, all rightly but four that pull in a header or footer not removed | Kept |
| 64 | **A struck number glued to the new one after a separator**: a paired claim label also offers the endings of its last digit group (`4+512.`: 15 struck, read `4+5`, then 12); the claim sequence chooses, as for glued labels (#56) | A set of marked-up claims: claim 12 found, all 15 claims | Kept |
| 65 | **Older TW claim labels** `【第6項】` (a number closed by `項】`, so `【第一實施例】` stays out), and their back-references `如申請專利範圍第2項` for the claim tree | TW I611548 B (two copies) and TW 202014437 A: no claims found before; now 9 of 9 and 26 of 26, with their trees | Kept |
| 66 | **A running header OCR spaced differently is still the same line**: two lines whose characters, sorted and joined, are the same match (CJK: `115年07月02日 所提修正` read with and without its spaces; Latin: `EP 13 817 261.4`) | TW I938972 B's amendment header gone from pp. 35 and 37. Regression: headers removed in 10 more files (DE, JP, KR, US, TW: `第53 頁(發明說明書)`, `Jun. 30, 2016`); a Korean IPRP keeps one form footer of two either way | Kept |
| 67 | **A section number's lost dot put back from its neighbours** (scanned EPO communications, PLAN 25): a paragraph's leading number that doesn't follow the one before (the first child, or the next at the same or a higher level) is read again with dots inserted (parts of one or two digits, no leading zero); taken only when exactly one reading follows the number before and is followed by the next paragraph's | Two scanned search opinions: `41` → `4.1`, `45.3` → `4.5.3`, `441` → `4.4.1`, `4.54` → `4.5.4` (a misplaced dot); a real `41` after `40` stays | Kept |
| 68 | **A heading run into its section split off** (scanned EPO communications): one to four words, the first capitalised, letters and hyphens only, then a one-level section number and an article or rule (`Art.`, `Rule` …) with `EPC`/`PCT` within twelve words, then the end of the paragraph or the subsection number (`3.1` after `3`) followed by a word; split into heading, section and subsection. Prose naming an article (`See 3 Art. 54 EPC above.`) has neither ending | The same two: `Novelty 3 Art. 54(1) and (2) EPC 3.1 D1 …`, `Amendments`, `Clarity`, `Inventive Step`, `Form and Content` now on their own; nothing else in the regression changed by it | Kept |
| 69 | **Page labels of EPO files with a typed header** (`EP … DESCRIPTION (date) 1 → 1(a)`, drawn over the scan): the label before the arrow is the page's own, read also when the header comes as several lines or stays a body line at the page's top; an inserted page (`1a`, also read `la`/`Ia`) and a page's second part (`1 (part 2)`, marked as printed) don't count in the numbering, and a page with such a header is a text page however little it holds (a two-line inserted page was taken for a drawing sheet) | Four EP files of the regression: page markers now as printed. Before: one a page off throughout; three with `[[cover page N]]` on their first pages and the pages after an inserted page or a second part one too high, one of them numbering its claims on from the description (`[[page 190]]` for the claims' page 1); `la` in the text | Kept |
| 70 | **Paragraph numbers mended at a line's start before the layout** (ADR-0220): four to six digits starting with a zero, between two brackets of which one is square (`(0096]`, `[0017}`, `\|0008]`, `[0026)]`), `o` for a zero, or an opening square bracket alone before CJK text (`[0007また`). `{0012}` only beside another number on the page, `(0012)` never, nor a citation broken in its brackets (`(paragraphs [0301] and` / `[0302))`) | With #71 to #73: whole corpus of 1,961 documents, numbers missing in short gaps 996 → 484, out of order 142 → 88, numbers that start a paragraph 42,162 → 42,722; of the new ones four are out of sequence | Kept |
| 71 | **A number with its text right after the bracket** starts its paragraph (`[0103]このように`, `[0042]S301`); not before punctuation (`[0016], …`) | See #70 | Kept |
| 72 | **The search for a missing number goes on past the first one not found** in a gap, and takes bare numbers glued to CJK text (`0045バンドパス`) | See #70 | Kept |
| 73 | **A leading zero read as another digit** (`[8022]`, `[6042]`) is a zero again where that puts the number between its neighbours, several in a row too | WO 2024/063993 A1: 69 such numbers → 9 | Kept |
| 74 | **A number on a line of its own stays in its column**: where lines of text begin at its place and the line beside it is more than three line heights away, it is no margin number | Japanese publications in two columns, with `【0001】` above its heading: 41 documents, numbers missing 115 → 21, out of order 30 → 7; word F1 of the Japanese sample 0.969 → 0.975 | Kept |
| 75 | **The lists of cited documents at the end of EP patents** (`… cited in the description`, German, French): a number after an entry belongs to the entry | Numbers opening a paragraph there: 129 → 21 | Kept |
| 76 | **#59 reads the whole claim**, not its first paragraph (release 0.20.1, before #70; ADR-0208): since a claim's features are paragraphs of their own (SCAN #25), its reference may stand in a later one (`… using the system of claim 29`) | An EP claim set: `29 ⇠ 53` instead of a dependent claim | Kept |
| 77 | **A claim number misread** by a digit or two, or with a stray digit before or after it (ADR-0221), is taken where the claims after it carry on from it | With #78 and #79, the 67 documents of the corpus with gaps in their claims: claims marked 2,143 → 2,213, missing 126 → 67; three wrong numbers corrected (US 4 038 895 A claim 24) | Kept |
| 78 | **A claim without its number** fills a gap of one: a paragraph that opens as a dependent claim does (`The method according to claim 3, …`) or as its neighbours do | See #77. The claims found again were read one by one: all genuine | Kept |
| 79 | **A claim run into the one before** is split where the number fits the gap and a claim opens after it, after a comma too (`… container, 19. An article as claimed …`), and `17. (Canceled.)` | See #77 | Kept |

## Where the corpus stands

**Claims:** all 664 claims of the 26 counted documents found, every document exactly (2026-12-24, release 0.20.0, as at 0.16.0 to 0.19.0; at 0.15.0, 651 of 25). Claims an amendment deletes (struck through from their number on, `~~38. …~~`) are not counted: since struck text is read, the two marked-up claim sets of EP 13817261 show their deleted claims 38–46, and the regression counted them as extra claims until its count left them out.

At release 0.14.0, okra's numbering check over the 195 regression outputs (2026-12-13) flagged 24 files. Most
are documents without a full numbering of their own: amended descriptions and claims, replies that
quote a few paragraphs, partial documents, reference lists. The rest are paragraphs whose number
OCR lost completely, usually beside formulas or images, and paragraph
numbers in a Japanese pamphlet whose brackets and spaces OCR lost together. Each report names the
numbers, so such a file can be checked by hand. Six of the 24 are a false alarm of the check
itself: the bracketed INID codes of old US front pages (`[21] Appl. No.`, `[22] Filed`, `[51]`)
are counted as WO-style paragraph numbers (US 4 041 467, US 5 913 228 and its copies,
US 5 937 170, US 6 049 854). Since then (after 0.14.0) the check leaves out lines marked `[[INID NN]]`: these six are no longer flagged, nor HK 40075306 B, whose front-page codes `[11]`, `[12]` … were counted as its paragraphs 11, 12 … twice (17 files flagged).

At release 0.15.0 (2026-12-14) the check flags 36 of 260 files. Of the 195 above, 16: TW 2024-27674 A and a copy of WO 2015/020283 A1 are no longer flagged, and the 2020 marked-up claims of EP 13817261 are: of the claims the amendment deletes, 39, 40, 42, 45 and 46 are marked as claims, 38, 41, 43 and 44 are not (their struck numbers not read as claim numbers). The other 20 are among the 65 documents added since: EP A1 and B1 publications (ten, seven of them with paragraph numbers found twice), JP, KR, WO, CA, CH, DE and US publications and a paper; not yet looked into one by one. Since (2026-12-16, #58) EP 13817261's 2020 claims are no longer flagged: 35 files.

At release 0.16.0 (2026-12-17) the check flags 35 of 374 files. Of the 260 above, 34: EP 13817261's 2020 claims (#58) and EP 0 768 277 A1 are no longer flagged (its claim 74, read `77.`, now taken in sequence). Of the 114 documents added since, mostly EP register documents, one: EP 24819479's priority document, whose paragraph numbers run past the counted range (`193–1183 missing`: numbers of another kind read as paragraphs); not yet looked into.

At release 0.17.0 (2026-12-20) the check flags 36 of 417 files: the same 35 of the 374 above, and of the 43 EP register documents added since, one set of marked-up claims, whose claim 12 begins a page as a renumbered label (`13` struck, `12` inserted) and is run into claim 11. At release 0.18.0 (2026-12-21) it flags 34 of the same 417: that set and another (claim 12 read `4+512.`) are complete (#63–#64), and nothing new is flagged. At release 0.19.0 (2026-12-23) it flags 37 of 424 files: the same 34, two of the seven publications added (a French B1 with paragraph 21 read twice, and a TW publication whose sequence listing has 12 rows that don't add up to their position numbers), and WO 96/05309 A2, newly checked by the sequence-listing check (22 of 298 rows). JP 2010-192104 A misses no number any more (KIND #25). At release 0.20.0 (2026-12-24) it flags 49 of 466 files: the same 37, and 12 of the 42 formula-rich publications added for PLAN 41, where numbers beside or among formulas are lost or read twice (paragraph numbers in four scans and two JP publications, claims in six).

Lost numbers hunted on 2026-12-06 (#40–#47), by cause: a text page read as a drawing sheet; a
number alone above a formula or table image, dropped as a page number or glued to the next block;
a number swallowed by a table's first row; hanging numbers that lost a bracket in French scans.
After them the check flags no missing number in the CN, KR, EP B1 and French A1 files of the
corpus but FR 3 132 576 A1 (2) and US 2010/0282467 A1 (2, old invisible OCR layer); duplicates in
HK 4 0075306 B are a different matter.

Running line numbers in a WO pamphlet's margin (`00071`, `00072` …) no longer become
paragraph numbers: they are removed before either reading is used (scans summary, #15).

## Appendix: where the kept heuristics are

Each kept heuristic of the table above with the commit that introduced it (`git show HASH`) and
where it is implemented now (line numbers as of the commit that last updated this appendix; later
changes move them).

| # | Commit | Where |
|---|---|---|
| 1 | d8b3711 | `src/pipeline/patent/paranum.rs:30` |
| 2 | d8b3711 | `src/pipeline/patent/paranum.rs:84` |
| 3 | d8b3711 | `src/pipeline/layout/paragraphs.rs:469` |
| 4 | d8b3711 | `src/pipeline/layout/paragraphs.rs:210` |
| 5 | 9b03828 | `src/pipeline/patent/claims.rs:54` |
| 6 | cddf5c8 | `src/pipeline/layout/paragraphs.rs:240` |
| 7 | 27bd854 | `src/pipeline/layout/paragraphs.rs:58` |
| 8 | 27bd854 | `src/pipeline/patent/claims.rs:54` |
| 9 | 2461544 | `src/pipeline/layout/mod.rs:551` |
| 10 | 2461544 | `src/pipeline/patent/claims.rs:628` |
| 11 | 12cff7c | `src/pipeline/page/margins.rs:35` |
| 12 | 12cff7c | `src/pipeline/page/margins.rs:94` |
| 13 | 12cff7c | `src/pipeline/layout/paragraphs.rs:44` |
| 14 | 12cff7c | `src/pipeline/patent/claims.rs:54` |
| 16 | 325f6bf | `src/pipeline/layout/paragraphs.rs:798` |
| 17 | 12cff7c | `src/pipeline/patent/claims.rs:242` |
| 18 | 12cff7c | `src/pipeline/patent/claims.rs:54` |
| 19 | 0271be1 | `src/pipeline/repair/fixups.rs:64` |
| 21 | de5ff6e | `src/pipeline/layout/mod.rs:876` |
| 22 | 1d128c0 | `src/pipeline/page/margins.rs:35` |
| 23 | 1d128c0 | `src/pipeline/page/rereading.rs:688` |
| 24 | 1d128c0 | `src/pipeline/txt/rules.rs:487` |
| 25 | 1d128c0 | `src/pipeline/patent/claims.rs:18` |
| 26 | b10d272 | `src/pipeline/layout/mod.rs:965` |
| 27 | b10d272 | `src/pipeline/patent/numbering.rs:202` |
| 28 | b10d272 | `src/pipeline/txt/rules.rs:246` |
| 29 | b10d272 | `src/pipeline/txt/rules.rs:371` |
| 30 | b10d272 | `src/pipeline/txt/rules.rs:188` |
| 31 | b10d272 | `src/pipeline/layout/digital.rs:154` |
| 32 | b10d272 | `src/pipeline/patent/claims.rs:635` |
| 33 | b10d272 | `src/pipeline/txt/rules.rs:187` |
| 34 | b10d272 | `src/pipeline/patent/embodiments.rs:187` |
| 35 | e4469cb | `src/pipeline/layout/margins.rs:40` |
| 36 | e4469cb | `src/pipeline/layout/mod.rs:952` |
| 38 | e4469cb | `src/pipeline/layout/mod.rs:566` |
| 39 | e4469cb | `src/pipeline/layout/mod.rs:624` |
| 40 | e09718f | `src/pipeline/layout/mod.rs:1524` |
| 41 | e09718f | `src/pipeline/layout/margins.rs:171` |
| 42 | e09718f | `src/pipeline/layout/paragraphs.rs:210` |
| 43 | e09718f | `src/pipeline/txt/rules.rs:743` |
| 44 | e09718f | `src/pipeline/txt/flow.rs:407` |
| 45 | e09718f | `src/pipeline/layout/paragraphs.rs:98` |
| 47 | e09718f | `src/pipeline/layout/mod.rs:1202` |
| 48 | 09b6528 | `src/pipeline/txt/rules.rs:452` |
| 49 | 09b6528 | `src/pipeline/txt/rules.rs:465` |
| 50 | 09b6528 | `src/pipeline/txt/rules.rs:469` |
| 51 | 09b6528 | `src/pipeline/txt/rules.rs:493` |
| 52 | e505417 | `src/pipeline/patent/claims.rs:66` |
| 53 | e505417 | `src/pipeline/patent/claims.rs:262` |
| 54 | e505417 | `src/pipeline/patent/claims.rs:390`, `src/pipeline/txt/rules.rs:566` |
| 55 | e505417 | `src/pipeline/patent/claims.rs:373`, `src/pipeline/patent/claims.rs:768` |
| 56 | 6b9f530 | `src/pipeline/patent/claims.rs:365`, `src/pipeline/patent/claims.rs:418` |
| 58 | e25ee1f | `src/pipeline/patent/claims.rs:601` |
| 59 | e25ee1f | `src/pipeline/patent/claims.rs:924`, `src/pipeline/patent/claims.rs:996` |
| 60 | 990a9f6 | `src/pipeline/layout/mod.rs:1025`, `src/pipeline/patent/paranum.rs:12` |
| 61 | 990a9f6 | `src/pipeline/patent/claims.rs:850` |
| 62 | 44ab4b9 | `src/pipeline/layout/digital.rs:474` (`hanging_numbers`) |
| 63 | 55732f1 | `src/pipeline/layout/mod.rs:676` (`join_pages`), `src/pipeline/layout/paragraphs.rs:888` (`continues_page`) |
| 64 | 55732f1 | `src/pipeline/patent/claims.rs:401` (`label_candidates`) |
| 65 | eb2d24f | `src/pipeline/patent/claims.rs:1162` (`leading_number`), `src/pipeline/patent/claims.rs:641` (`CLAIM_WORDS`) |
| 66 | 65dce6f | `src/pipeline/layout/margins.rs:110` (`joined`) |
| 67 | dfd5985 | `src/pipeline/content/communications.rs:71` (`renumber`), `src/pipeline/txt/rules.rs:80` (`communication_sections`) |
| 68 | dfd5985 | `src/pipeline/content/communications.rs:97` (`run_in`), `src/pipeline/txt/rules.rs:80` (`communication_sections`) |
| 69 | dfd5985 | `src/pipeline/layout/margins.rs:247` (`edrex_label`), `src/pipeline/layout/margins.rs:222` (`inserted`), `src/pipeline/layout/pages.rs:135` (`inserted`), `src/pipeline/layout/mod.rs:1505` (`edrex_text_page`) |
| 70 | dfc9ebe | `src/pipeline/patent/numbering.rs:98` (`mend_labels`), `src/pipeline/patent/numbering.rs:65` (`mended_label`) |
| 71 | dfc9ebe | `src/pipeline/patent/numbering.rs:43` (`glued_label`) |
| 72 | dfc9ebe | `src/pipeline/txt/rules.rs:390` (`split_damaged_labels`), `src/pipeline/txt/rules.rs:695` (`find_damaged`) |
| 73 | dfc9ebe | `src/pipeline/patent/paranum.rs:84` (`repair_sequence`) |
| 74 | dfc9ebe | `src/pipeline/layout/paragraphs.rs:78` (`attach_hanging`) |
| 75 | dfc9ebe | `src/pipeline/txt/rules.rs:292` (`join_cited_paragraphs`) |
| 76 | 7886e2f | `src/pipeline/txt/rules.rs:898` (`tag_claims`) |
| 77 | 9dc83bd | `src/pipeline/patent/claims.rs:269` (`misread_labels`), `src/pipeline/patent/claims.rs:345` (`extra_digit`) |
| 78 | 9dc83bd | `src/pipeline/patent/claims.rs:350` (`dependent_opening`), `src/pipeline/patent/claims.rs:356` (`open_alike`) |
| 79 | 9dc83bd | `src/pipeline/txt/rules.rs:480` (`split_run_together_claims`), `src/pipeline/txt/rules.rs:551` (`claim_label_inside`) |
