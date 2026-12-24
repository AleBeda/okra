# okra — from scanned page to clean Markdown

okra turns patent PDFs — scanned or born-digital — into searchable PDFs and clean text. The Markdown version keeps what matters for reading and citing a patent: where pages and columns begin, the claims and how they depend on each other, what is on each drawing sheet, and even flowcharts, redrawn as Mermaid charts.

Here is what that looks like on real documents: each example shows a piece of the original page, then the Markdown okra wrote for it (okra 0.20.0, `okra --text md --mermaid`).

## Pages and columns

okra marks where each printed page begins (`[[page N]]`) and, in US patents, each printed column (`[[col. N]]`), so a passage can be cited by column. Paragraphs run on across lines, columns and pages.

![US 5,913,228, page 11: column numbers 1 and 2, the title, line number 5 in the gutter, a formula at the top of column 2](showcase/us5913228-p11-columns.png)

*US 5,913,228, page 11 of the PDF (top).*

```markdown
`[[page 11]]` `[[col. 1]]` METHOD AND APPARATUS FOR CACHING DISCONTIGUOUS ADDRESS SPACES WITH SHORT CACHE TAGS

TECHNICAL FIELD

The present claimed invention relates to the field of semiconductor devices. More specifically, the present claimed invention relates to semiconductor cache memory controllers.
…
`[[col. 2]]` `[[formula]]` log₂(256 MB/256 KB)=10.

Hence, in the embodiment of Prior Art FIG. 2 the cache tag need only be 10 bits wide for the CPU to reconstruct the 28-bit address necessary to identify a cache line within the 256 MB of cacheable space 204. …
```

## Line numbers and hyphenation

Line numbers printed in the margin or between the columns (`5`, `10`, `15` …) are recognised as such and left out, and words hyphenated at a line end are joined, so the text reads as continuous prose.

![US 5,913,228, page 11: line numbers 10, 15 and 20 between the columns, hyphenated words](showcase/us5913228-p11-line-numbers.png)

*US 5,913,228, page 11 of the PDF (both columns, upper third).*

```markdown
BACKGROUND ART

Within most computer systems, a central processing unit (CPU) is connected to cache memory. Cache memory can be quickly accessed by the CPU. As a result, data can be stored in or retrieved from cache memory much faster than the same data could be stored in or retrieved from various other storage media coupled to the CPU. Cache memory is located within a cache memory unit comprised of computer system hardware (e.g., random access memory (RAM), read only memory (ROM), busses, logic components, etc.). Data in a cache memory is organized in “lines”. A cache line is the addressable entity of a cache memory.
…
When the cacheable space is discontiguously-arranged throughout the addressable space, the cache tag width cannot be minimized using prior-art methods. A typical prior-art method of caching data within discontiguously-arranged cacheable space requires two steps. First, the total amount of memory locations between, and including, the lowest cacheable address location and the highest cacheable address location is calculated in such a way that the size if this total amount of memory is a power of two and is aligned to a multiple of its size. …
```

A compound word broken at a line end keeps its hyphen; only a word split into syllables is joined:

![US 5,913,228, page 12: "prior- / art" and "discontiguously- / arranged" broken at line ends, "vir- / tually" split into syllables](showcase/us5913228-p12-compounds.png)

*US 5,913,228, page 12 of the PDF (a paragraph from each column).*

```markdown
Prior Art FIG. 2 represents a reduced cacheable space with contiguous memory addresses associated with a prior-art method of reconstructing the address of a cache line.
…
The general purpose of the present invention is to “virtually” abut the discontiguously-arranged cacheable spaces of FIG. 4 so that a shorter cache tag width can be used to access the cacheable space. “Abutted” image 408 represents the 16 MB of cacheable ROM cache space 402 abutted next to the 112 MB of cacheable RAM cache space 404. The present invention is able to abut the two discontiguously-arranged cacheable spaces of FIG. 4 by using a “tagmask” and “admask” as part of its operation.
```

## Claims

Each claim starts a paragraph marked `[[claim N]]`; lettered steps keep their own paragraphs. The claims section begins with a `[[claim tree]]` line listing which claims depend on which.

![US 5,913,228, page 15: the end of claim 1 and claim 2](showcase/us5913228-p15-claims.png)

*US 5,913,228, page 15 of the PDF (column 10, lower half).*

```markdown
c) determining whether said first portion of said address matches said admask;

d) comparing a second portion of said address to a tagmask;

e) determining whether said second portion of said address matches said tagmask; and

f) generating a cacheable signal provided said first portion of said address matches said admask and provided said second portion of said address matches said tagmask.

`[[claim 2]]` 2. The method as recited in claim 1 further comprising the steps of:

g) comparing a third portion of said address to a stored address;

h) determining whether said third portion of said address matches said stored address; and

i) generating a qualified hit signal provided a cacheable signal was generated in step f) and provided said third portion of said address matches said stored address.
```

The claim dependencies of the same patent, as written at the start of its claims (the Mermaid chart is shortened here and drawn in full below):

````markdown
`[[claim tree]]` 1 ← 2, 5, 6, 7; 2 ← 3, 4; 8 ← 9, 10, 11, 12, 13, 14; 14 ← 15, 16, 17; 17 ← 18, 19, 20; 20 ← 21, 22; 23 ← 24, 25

```mermaid
flowchart BT
    %% okra: claim dependencies read from the claim texts ("according to claim N" and the like); check the claims
    c1(["claim 1"])
    c2["claim 2"]
    …
    c2 --> c1
    c3 --> c2
    …
```
````

```mermaid
flowchart BT
    %% okra: claim dependencies read from the claim texts ("according to claim N" and the like); check the claims
    c1(["claim 1"])
    c2["claim 2"]
    c3["claim 3"]
    c4["claim 4"]
    c5["claim 5"]
    c6["claim 6"]
    c7["claim 7"]
    c8(["claim 8"])
    c9["claim 9"]
    c10["claim 10"]
    c11["claim 11"]
    c12["claim 12"]
    c13["claim 13"]
    c14["claim 14"]
    c15["claim 15"]
    c16["claim 16"]
    c17["claim 17"]
    c18["claim 18"]
    c19["claim 19"]
    c20["claim 20"]
    c21["claim 21"]
    c22["claim 22"]
    c23(["claim 23"])
    c24["claim 24"]
    c25["claim 25"]
    c2 --> c1
    c3 --> c2
    c4 --> c2
    c5 --> c1
    c6 --> c1
    c7 --> c1
    c9 --> c8
    c10 --> c8
    c11 --> c8
    c12 --> c8
    c13 --> c8
    c14 --> c8
    c15 --> c14
    c16 --> c14
    c17 --> c14
    c18 --> c17
    c19 --> c17
    c20 --> c17
    c21 --> c20
    c22 --> c20
    c24 --> c23
    c25 --> c23
```

*The chart as okra wrote it, drawn by GitHub (independent claims rounded).*

## Formulas

Display formulas are tagged `[[formula]]`, so they are easy to find. OCR tends to lose subscripts, superscripts, fraction bars and roots; okra puts back the common cases, such as the small base of a logarithm, but for anything complex the text after the tag is a search aid rather than a transcription.

![US 5,913,228, page 11: log₂(4 GB/256 KB)=14.](showcase/us5913228-p11-formula.png)

*US 5,913,228, page 11 of the PDF (column 2).*

```markdown
`[[formula]]` log₂(4 GB/256 KB)=14.
```

## Chemical formulas

In chemistry patents, OCR turns the small subscripts of formulas into letters and commas: `C₁-C₂₀ alkoxy` comes out as `C,-C,, alkoxy`. okra reads each subscript again from the image and writes it back, but only when it is certain of the digit; otherwise the word stays as OCR read it.

![US 2010/0282467 A1, page 23: a list of groups with carbon ranges such as C1-C20 and C5-C24, printed with subscripts](showcase/us20100282467-p23-chemistry.png)

*US 2010/0282467 A1, page 23 of the PDF (column 2).*

```markdown
… Examples of functional groups here include carboxyl, C₁-C₂₀ alkoxy, C₅-C₂₄ aryloxy, C₂-C₂₀ alkoxycarbonyl, C₅-C₂₄ alkoxycarbonyl, C₂-C₂₄ acyloxy, C₁-C₂₀ alkylthio, C₅-C₂₄ arylthio, C₁-C₂₀ alkylsulfonyl, and C₁-C₂₀ alkylsulfinyl, optionally substituted with one or more moieties selected from C₁-C₁₂ alkyl, C₁-C₁₂ alkoxy, C₅-C₁₄ aryl, …
```

For comparison, OCR alone: `carboxyl, C,-C,, alkoxy, Cs-C,, aryloxy, C,-C,, alkoxycarbonyl, …`

## Chemical structures

On scanned pages of patents, okra marks each chemical structure where it is drawn, instead of the stray letters OCR makes of its bonds and atom labels. With [`--smiles`](MANUAL.md#text-outputs-txt-and-md) and the chemistry model add-on, it also reads the drawing and writes the molecule after the marker as [SMILES](https://en.wikipedia.org/wiki/Simplified_Molecular_Input_Line_Entry_System), which chemistry software and databases understand (stereochemistry included, as the model read it). Here the drawing is read exactly: it is cabozantinib.

![US 12,128,039 B2, page 16: cabozantinib, a dimethoxyquinoline joined through an oxygen to a phenyl, a cyclopropane with two amides, a fluorophenyl](showcase/us12128039-p16-structure.png)

*US 12,128,039 B2, page 16 of the PDF (top of column 26). `--smiles` is new in okra 0.17.0.*

```markdown
`[[page 16]]` `[[col. 25]]` `[[chemical structure]] COC1=CC2=C(C=C1OC)N=CC=C2OC1=CC=C(NC(=O)C2(C(=O)NC3=CC=C(F)C=C3)CC2)C=C1`
```

In three US chemistry patents, all 70 structures okra read as SMILES are the molecules drawn, checked against the structure files the USPTO publishes with each grant (and against the drawing where those files are wrong).

## Sequence listings

A sequence listing's page is marked `[[sequence listing]]` … `[[end sequence listing]]` and written a row a line, as printed: nucleotides in groups, codons over the amino acids they code for, position numbers. On a scan each printed row is read again in its own alphabet: nucleotides in `ACGTN`, amino acids in the letters of their three-letter codes, numbers in digits. A code OCR still misreads is set to the one code it is nearest to, or to the translation of the codon above it; the numbers under the amino acids run in fives and are set right from each other.

![EP 0 777 732 B1, page 69: a DNA sequence with its coding sequence, codons in capitals over the amino acids Met Cys Trp …, numbers 1 to 60 under them, row positions 56 to 248 at the right](showcase/ep0777732-p69-sequence.png)

*EP 0 777 732 B1, page 69 of the PDF (scanned; top). Before okra 0.19 its columns were read one by one: `TGC TGG 5 Cys Trp`, `TAT GTT Tyr Val`, `TCG GTA Ser Val S0`.*

````markdown
`[[page 69]]` `[[sequence listing]]`
```
GGATCCCTGC TCCAGCAGCT GCAAGGTGCA AGAAGAAGAA GATCCCAGGG AGGAAA 56
ATG TGC TGG AGA CCC CTG TGT CGG TTC CTG TGG CTT TGG TCC TAT CTG 104
Met Cys Trp Arg Pro Leu Cys Arg Phe Leu Trp Leu Trp Ser Tyr Leu
1 5 10 15
TCT TAT GTT CAA GCA GTG CCT ATC CAG AAA GTC CAG GAT GAC ACC AAA 152
Ser Tyr Val Gln Ala Val Pro Ile Gln Lys Val Gln Asp Asp Thr Lys
20 25 30
ACC CTC ATC AAG ACC ATT GTC ACC AGG ATC AAT GAC ATT TCA CAC ACG 200
Thr Leu Ile Lys Thr Ile Val Thr Arg Ile Asn Asp Ile Ser His Thr
35 40 45
CAG TCG GTA TCC GCC AAG CAG AGG GTC ACT GGC TTG GAC TTC ATT CCT 248
Gln Ser Val Ser Ala Lys Gln Arg Val Thr Gly Leu Asp Phe Ile Pro
50 55 60
…
```
````

## Tables

Tables come out as tables: a pipe table, or an HTML table where a heading spans columns, between `[[table]]` and `[[end table]]`. A table continued on the next page is one table. Superscripts and subscripts are written on the line (`2-2` for 2⁻², `q1` for q₁).

![EP 0 416 833 B1, page 13: Table 3, headings d = 1 and d = 2 each over three columns, a third heading row, 21 rows of numbers and dashes, a footnote row](showcase/ep0416833-p13-table.png)

*EP 0 416 833 B1, page 13 of the PDF (born-digital). Against the EPO's own markup of this table, every one of its cells is right.*

```markdown
`[[table]]`

<table>
<tr><th colspan="2"></th><th colspan="3">d = 1</th><th colspan="3">d = 2</th></tr>
<tr><td>I</td><td>UPA=UPB=0</td><td>UPA=1</td><td colspan="2">UPB=1</td><td>UPA=1</td><td colspan="2">UPB=1</td></tr>
<tr><td></td><td>I'</td><td>I'</td><td>I'</td><td>EX</td><td>I'</td><td>I'</td><td>EX</td></tr>
<tr><td>1</td><td>1</td><td>2</td><td>1</td><td>1</td><td>3</td><td>1</td><td>1</td></tr>
<tr><td>2</td><td>2</td><td>3</td><td>1</td><td>0</td><td>-</td><td>-</td><td>-</td></tr>
<tr><td>3</td><td>3</td><td>4</td><td>2</td><td>0</td><td>5</td><td>1</td><td>0</td></tr>
…
<tr><td>21</td><td>21</td><td>21</td><td>20</td><td>0</td><td>21</td><td>19</td><td>0</td></tr>
<tr><td colspan="8">(-) indicates don't care.</td></tr>
</table>

`[[end table]]`
```

## Drawing sheets

Each drawing sheet gets a `[[drawing sheet N/M]]` line with its figure labels as tags (`[[FIG. 3]]`, so a figure can be found by search), the reference signs matched with the terms the description uses for them, the other numerals and the words on the sheet.

![US 5,913,228, sheet 3 of 9: FIG. 3 (prior art), memory map with reference signs 300–306](showcase/us5913228-sheet3.png)

*US 5,913,228, drawing sheet 3 of 9 (page 4 of the PDF).*

```markdown
`[[drawing sheet 3/9]]` `[[FIG. 3]]` (Prior Art). Reference signs: 302 cacheable rom cache space; 300 addressable space; 301 cache memory; 304 cacheable ram cache space. Other numerals: 16, 306, 240. Words: Memory ROM Space Unused Space RAM Space
```

## Flowcharts as Mermaid

With [`--mermaid`](MANUAL.md#mermaid-charts-and-other-options) (terminal UI: `c` in the settings, `s`), flowcharts and block diagrams on drawing sheets are written as Mermaid charts after the sheet's line, and GitHub and many editors draw them. Each box keeps its printed number (`300: …`). On scans the boxes, numbers and arrows of simple charts usually come out right, while box texts are only as good as the scan; labels on arrows such as Yes/No are often missing, and large charts may come out partial. Born-digital drawings are read from the PDF's own shapes and text.

![US 8,867,847 B2, FIG. 3: nine steps joined by arrows](showcase/us8867847-fig3.png)

*US 8,867,847 B2, FIG. 3, drawing sheet 3 of 34 (page 11 of the PDF).*

````markdown
```mermaid
flowchart TD
    %% okra: uncertain machine reading of a flowchart drawing (9 boxes, 8 arrows); box texts are OCR, arrows may be missing or wrong, loops back are usually missing; check the drawing
    n300["300: CHOOSE APPROPRIATE GRANULARITY AND STORE IN MODEL"]
    n310["310: PROCESS TRAINING IMAGE TO OBTAIN BOUNDARY POINTS"]
    n320["320: CONNECT NEIGHBORING BOUNDARY POINTS THAT HAVE CONSISTENT DIRECTIONS"]
    n330["330: ORGANIZE CONNECTED BOUNDARY POINTS INTO CHAINS"]
    n340["340: REMOVE SHORT OR WEAK CHAINS"]
    n350["350: DIVIDE CHAINS INTO SEGMENTS OF LOW CURVATURE SEPARATED BY CORNERS OF HIGH CURVATURE"]
    n360["360: DETERMINE PROBE SPACING SO AS TO DISTRIBUTE A PREDETERMINED TARGET NUMBER OF PROBES EVENLY ALONG SEGMENTS, BUT NOT BEYOND A PREDETERMINED MINIMUM AND MAXIMUM SPACING"]
    n370["370: CREATE PROBES EVENLY SPACED ALONG SEGMENTS AND STORE IN MODEL"]
    n380["380: DETERMINE PATTERN CONTRAST AND STORE IN MODEL"]
    n300 --> n310
    n310 --> n320
    n320 --> n330
    n330 --> n340
    n340 --> n350
    n350 --> n360
    n360 --> n370
    n370 --> n380
```
````

```mermaid
flowchart TD
    n300["300: CHOOSE APPROPRIATE GRANULARITY AND STORE IN MODEL"]
    n310["310: PROCESS TRAINING IMAGE TO OBTAIN BOUNDARY POINTS"]
    n320["320: CONNECT NEIGHBORING BOUNDARY POINTS THAT HAVE CONSISTENT DIRECTIONS"]
    n330["330: ORGANIZE CONNECTED BOUNDARY POINTS INTO CHAINS"]
    n340["340: REMOVE SHORT OR WEAK CHAINS"]
    n350["350: DIVIDE CHAINS INTO SEGMENTS OF LOW CURVATURE SEPARATED BY CORNERS OF HIGH CURVATURE"]
    n360["360: DETERMINE PROBE SPACING SO AS TO DISTRIBUTE A PREDETERMINED TARGET NUMBER OF PROBES EVENLY ALONG SEGMENTS, BUT NOT BEYOND A PREDETERMINED MINIMUM AND MAXIMUM SPACING"]
    n370["370: CREATE PROBES EVENLY SPACED ALONG SEGMENTS AND STORE IN MODEL"]
    n380["380: DETERMINE PATTERN CONTRAST AND STORE IN MODEL"]
    n300 --> n310
    n310 --> n320
    n320 --> n330
    n330 --> n340
    n340 --> n350
    n350 --> n360
    n360 --> n370
    n370 --> n380
```

*All nine boxes, their numbers and the eight arrows found; every box text as printed.*

## Old and damaged scans

The pages above are clean. Much of the prior art is not: typewritten pages from the 1960s to the 1980s, copied and scanned more than once, faint, speckled and skewed. The seven pages below show what to expect from okra on them, from pages read almost as well as clean ones to pages it cannot read. They are not a benchmark: measured figures for damaged scans are in [PERFORMANCE.md](PERFORMANCE.md#damaged-scans-with---preset-accurate). The text is okra's (0.15.0, `okra --text md`), from the default preset, `fast`, unless noted.

### Better than expected

**Typewritten claims, 1969.** Faded typewriter type, a dark gutter shadow down both margins, a ring drawn by hand around claim 1:

![DE 1 952 862 A1, page 3: typewritten claims 1 and 2, gutter shadow on both sides, a hand-drawn ring around the number 1](showcase/de1952862-p3-claims.png)

*DE 1 952 862 A1 (filed 1969), page 3 of the PDF.*

```markdown
`[[claim tree]]` 1 ← 2, 7, 8; 2 ← 3, 4, 5, 6, 8; 3 ← 5, 6, 8; 4 ← 5, 6, 8; 5 ← 6, 8; 6 ← 8; 7 ← 8; 9

`[[claim 1]]` { 1. Verfahren zum Herstellen einer Preßverbindung zwischen einem für eine Beanspruchung in seiner Längsrichtung geschenen langgestreckten Kürper, insbesondere einem Stahlseil, und einem den langgestreckten Körper in einem Kanal aufnehmenden Klem Mmenkörper, dadurch gekennzeichnet, daß Partikel (6) vor dem Verpressen des Klemmenkörpers‘ (7) in“den:!Kanal‘ ". (4) eingebracht und fest mit der Wandung des Kanals verbunden werden.

`[[claim 2]]` E 42. Verfahren nach Anspruch 1, dadurch gekennzeichnet, daß ‘die Partikel (6) mit.els eines aushärtenden, im ausgehärte- ‚ten Zustand temperatur- und druckfesten Bindemittels (5) mit: ;der Kanalwandung verbunden werden und daß das Verpressen nach dem Aushärten erfolgt,
```

*Every claim found and the claim tree complete; a few words misread (`geschenen`, `Kürper`) and the speckled shadow read as stray marks (`in“den:!Kanal‘`, `E 42.` for `2.`).*

**A speckled copy, 1975.** Typewritten, copied until the paper's grain and dirt came through as grey speckle all over the page, with a smudged left margin and broken letters:

![FR 2 276 260 A2, page 2: typewritten French text under grey speckle, a dirty left margin, broken letters](showcase/fr2276260-p2-speckled.png)

*FR 2 276 260 A2 (1975), page 2 of the PDF.*

With `--preset accurate`:

```markdown
`[[page 1]]` La présente invention a pour objet un procedé d'épuration des fumées et des gaz, et de production d'acide sulfurique à partir des composés sulfurés extraits desdites fumées et desdits gaz. On a décrit au brevet principal un procédé d'épuration des fumées et des gaz de combustion par élimination de l'anhydride sulfureux forme par oxydation des dérivés du soufre contenus dans un combustible et de production concomittante d'acide sulfurique à partir dudit anhydride sulfureux, procédé comprenant notamment un lavage desdites fumées et desdits gaz au moyen d'une solution aqueuse apte à oxyder ledit anhydride sulfureux et à former de l'acide sulfurique, ledit lavage étant effectué en présence d'oxygène, …
```

With `--preset fast`:

```markdown
`[[page 1]]` La préseñte invention a pour objet un procédé d'épuration des fumées et des gaz, eË de production d'acide sulfurique ä partir des. - composés sulfurés extraits desdites fumées et desdits gaz.

On a déciit. au brevet principal - un procédé d' épuration des fumées ‘et - des.

gaz de ‘combustion par élimination de L'antydride sulfureux formé par oxydation Cu des dérivés du soufre contenus dans un combustible et de production concomit-
```

*With `accurate`, about 15 slips in the page's 420 words, nearly all of them accents (`procedé`, `forme` for `formé`); the paragraphs run together. Both presets give the printed page number right. `fast` takes the speckle for punctuation and breaks the lines apart. The next page, more heavily speckled, comes out less clean in both.*

**Small type, uneven ink, 1985.** A granted European patent with long chemical names, read against the EPO's own full text of it:

![EP 0 014 057 B1, page 2: the start of the description in small type](showcase/ep0014057-p2-description.png)

*EP 0 014 057 B1 (1985), page 2 of the PDF.*

```markdown
This invention relates to guanidine derivatives which are histamine H—2 antagonists and which inhibit gastric acid secretion.

it is postulated that the physiologically-active compound histamine, which occurs naturally within the animal body, is able to combine, in the course of exerting its activity, with certain specific receptors of which there are at least two distinct and separate types. The first has been named the H—1 receptor {Ash and Schild, Brit.J. Pharmac., 1966, 27, 427) and the action of histamine at this receptor is blocked (antagonised) by classical “antihistamine’ drugs such as mepyramine. …
```

*93 % of okra's words agree with the EPO's text of the whole patent (94 % with `--preset accurate`); EP 0 000 655 B1 (1980) agrees at 95 %. Most differences are single characters (`it` for `It`, `{` for `(`) and the formulas.*

### Partly readable

**A page stamped "BAD ORIGINAL", 1984.** The first line is printed so faintly that its letters break apart; the rest of the page is typewritten clearly:

![EP 0 112 169 A2, page 3: a faint first line, then clear typewritten text and a structural formula](showcase/ep0112169-p3-bad-original.png)

*EP 0 112 169 A2 (1984), page 3 of the PDF.*

```markdown
Hoiroen o jert of this dnvention tc Frovidge e p}r‘.cQ:.l.'?.:,z..!xsg conpocition thet is suitzble for exposure by either argon-ion lec:ir or tungsten helide light. kecording to the invention, there is provided a photoconductive composition comprising at least one photoconductor and, as sensitiser, a compound having the formula:

`[[chemical structure]]`

vherein R represents alkyl;

R1 represents alkyl or aryl;
```

*The broken first line is lost ("It is an object of this invention to provide a photoconductive composition that is suitable for exposure by either argon-ion laser or tungsten halide light"); the text recovers within two lines. The structural formula is marked `[[chemical structure]]` where it stands (see below).*

**A search report filled in on a typewriter, 1978.** Faint grey form lines and a typewritten citation, the kind of page `--preset accurate` is for: pages read with low confidence are read a second time with another recogniser.

![EP 0 000 017 A1, search report: a typewritten citation "FR - A - 2 323 629 (ICI) & DE - A - 2 540 823" in a faint printed form](showcase/ep0000017-search-report.png)

*EP 0 000 017 A1 (1978), the European search report (page 43 of the PDF).*

With `--preset fast`:

```markdown
rie vn > FR- A D 503 620 (ICZI) 15 ‘ EL 2 man N AT 1 J Q t & DE — A- 2540 522 ] . A ; \* Patentansprüche, Seiten 24-25 + ; { 1 \_ d j \| \| \| \| \| ! i ] . 1 ; ; \| ı A013 9/22 i ; C 07 D 249/08 ! …
```

With `--preset accurate`:

```markdown
FR - A - 2 323 629 (ICI) & DE - A - 2. 540 823 \* Patentanspriche, Seiten 24-25 \*
```

*`fast` reads the form's lines as text and gets both document numbers wrong; `accurate` gets the cited documents right. The form's printed headings stay garbled in both (`Rectercherbericht`).*

### Beyond reach

**Typed equations.** Equations set on a typewriter with Greek letters, subscripts and superscripts on separate half-lines:

![EP 0 197 157 B1, page 5: a typewritten equation with μ, φ, ρ, subscripts and superscripts](showcase/ep0197157-p5-equations.png)

*EP 0 197 157 B1 (1991), page 5 of the PDF.*

```markdown
`[[formula]]` X a = ( ki /sin 0) X 1 0 x [1 -exp {- (us”

; / sin O+U 1\* /sin O4) X Ts } ]

`[[formula (2)]]` x [(W, x (u/p)\* )
\+ (u 1" /sin O +4 4° /sin 0 à ) )
(2)
```

*The equations are found and marked `[[formula]]`, but the symbols are lost: μ is read as `u`, φ as `0` or `O`, and the indices are lost. Read such passages from the page.*

**Drawn structural formulas.** Rings, bonds and substituents drawn by hand or with a stencil, here between lines of typewriter text:

![FR 2 418 222 A2, page 2: a structural formula with a benzene ring, OH, X1, X2, X3 and C=N-CnH2n-COR](showcase/fr2418222-p2-formula.png)

*FR 2 418 222 A2 (1979), page 2 of the PDF.*

```markdown
`[[chemical structure]]`

`[[formula]]` C=N- CH, - COR (I)
```

*The drawn ring is marked `[[chemical structure]]` where it stands, in place of the letters OCR made of it; the chain typed beside it stays text, a formula with its number (I). Read as SMILES (`--smiles`), drawings of this age come out in fragments: the drawing is the reference.*

---

<sub>**About these examples.** The Markdown above is okra's output, copied unchanged (`…` marks where it was shortened). Patent documents and scans vary enormously, so results on other documents may differ: check important text, claims and charts against the original. For a rough idea, on our own (small) test set okra marked all 664 claims of 26 hand-counted documents, found about 34 of 38 flowcharts and block diagrams in two scanned US patents, and read 93–100 % of the words correctly in scans, depending on language and document. More figures: [PERFORMANCE.md](PERFORMANCE.md). The page crops come from US, European, German and French patent documents (sources: USPTO, EPO, DPMA, INPI); sources and notices: [PATENT_SOURCES.md](PATENT_SOURCES.md).</sub>

