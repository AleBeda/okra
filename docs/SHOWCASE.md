# okra — from scanned page to clean Markdown

okra turns patent PDFs — scanned or born-digital — into searchable PDFs and clean text. The Markdown version keeps what matters for reading and citing a patent: where pages and columns begin, the claims and how they depend on each other, what is on each drawing sheet, and even flowcharts, redrawn as Mermaid charts.

Here is what that looks like on real documents: each example shows a piece of the original page, then the Markdown okra wrote for it (okra 0.14.0, `okra --text md --mermaid`).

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

---

<sub>**About these examples.** The Markdown above is okra's output, copied unchanged (`…` marks where it was shortened). Patent documents and scans vary enormously, so results on other documents may differ: check important text, claims and charts against the original. For a rough idea, on our own (small) test set okra marked all 651 claims of 25 hand-counted documents, found about 34 of 38 flowcharts and block diagrams in two scanned US patents, and read 92–100 % of the words correctly in scans, depending on language and document. More figures: [PERFORMANCE.md](PERFORMANCE.md). The page crops come from US patent documents (source: USPTO); sources and notices: [PATENT_SOURCES.md](PATENT_SOURCES.md).</sub>

