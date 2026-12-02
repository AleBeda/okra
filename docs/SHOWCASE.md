# okra — what the Markdown output looks like

Real examples: a snippet of the original page and the Markdown okra wrote for it (okra 0.7.2, `okra --text md --mermaid`). The Markdown is copied from okra's output unchanged; `…` marks where it was shortened.

> **Disclaimer.** Patent documents and their scans vary enormously: layouts, languages, typefaces, scan quality. The examples below show typical results on the documents okra was tested on; they are not a guarantee for any other document. Always check important text, claims and charts against the original.

**Approximate hit rates on the test sample** (small; see [PERFORMANCE.md](PERFORMANCE.md)):

| What | Result on the sample |
|---|---|
| Claims marked with their number | 651 of 651 claims, in 25 hand-counted documents (scanned and born-digital; English, German, French, Chinese, Korean) |
| Flowcharts and block diagrams found in scanned drawings | about 34 of about 38, in two hand-checked US patents; 2 false charts (sideways screenshots) |
| Words read correctly in scans of known text | 92–100 % depending on language and document |

---

## Pages and columns

okra marks where each printed page begins (`[[page N]]`) and, in US patents, each printed column (`[[col. N]]`), so a passage can be cited by column. Line numbers in the gutter between the columns are removed, and paragraphs run on across lines and columns.

![US 5,913,228, page 11: column numbers 1 and 2, the title, line number 5 in the gutter, a formula at the top of column 2](showcase/us5913228-p11-columns.png)

*US 5,913,228, page 11 of the PDF (top).*

```markdown
`[[page 11]]` `[[col. 1]]` METHOD AND APPARATUS FOR CACHING DISCONTIGUOUS ADDRESS SPACES WITH SHORT CACHE TAGS

TECHNICAL FIELD

The present claimed invention relates to the field of semiconductor devices. More specifically, the present claimed invention relates to semiconductor cache memory controllers.
…
`[[col. 2]]` `[[formula]]` log,(256 MB/256 KB)=10.

Hence, in the embodiment of Prior Art FIG. 2 the cache tag need only be 10 bits wide for the CPU to reconstruct the 28-bit address necessary to identify a cache line within the 256 MB of cacheable space 204. …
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

Display formulas are tagged `[[formula]]` rather than transcribed: OCR loses subscripts, superscripts, fraction bars and roots, so the text after the tag is only a search aid (here the subscript ₂ of log₂ became a comma).

![US 5,913,228, page 11: log₂(4 GB/256 KB)=14.](showcase/us5913228-p11-formula.png)

*US 5,913,228, page 11 of the PDF (column 2).*

```markdown
`[[formula]]` log,(4 GB/256 KB)=14.
```

## Drawing sheets

Each drawing sheet gets a `[[drawing sheet N/M]]` line with its figure label, the reference signs matched with the terms the description uses for them, the other numerals and the words on the sheet.

![US 5,913,228, sheet 3 of 9: FIG. 3 (prior art), memory map with reference signs 300–306](showcase/us5913228-sheet3.png)

*US 5,913,228, drawing sheet 3 of 9 (page 4 of the PDF).*

```markdown
`[[drawing sheet 3/9]]` FIG. 3. Reference signs: 302 cacheable rom cache space; 300 addressable space; 301 cache memory; 304 cacheable ram cache space. Other numerals: 16, 306, 240. Words: Memory ROM Space Unused Space RAM Space Prior Art
```

## Flowcharts as Mermaid

With `--mermaid` (terminal UI: `g`), flowcharts and block diagrams on drawing sheets are written as Mermaid charts after the sheet's line; GitHub and many editors draw them. In scans the box texts are OCR and can contain errors; the boxes and arrows are usually right for simple charts, while large charts often come out partial. Born-digital drawings are read from the PDF's own shapes and text, with exact box texts.

### A column of steps

![US 8,676,707 B2, FIG. 9: four boxes joined by arrows](showcase/us8676707-fig9.png)

*US 8,676,707 B2, FIG. 9, drawing sheet 9 of 27 (page 12 of the PDF).*

````markdown
```mermaid
flowchart TD
    %% okra: uncertain machine reading of a flowchart drawing (4 boxes, 3 arrows); box texts are OCR, arrows may be missing or wrong, loops back are usually missing; check the drawing
    n2["sending limited use credit card oumber activated yet"]
    n9["receiving acknowledgment of delivery of the limited credit card number yet activated"]
    b3["communicating between and an issuer to.activate the card"]
    b4["validating the limited use creditcardto have associated limited properties"]
    n2 --> n9
    n9 --> b3
    b3 --> b4
```
````

```mermaid
flowchart TD
    n2["sending limited use credit card oumber activated yet"]
    n9["receiving acknowledgment of delivery of the limited credit card number yet activated"]
    b3["communicating between and an issuer to.activate the card"]
    b4["validating the limited use creditcardto have associated limited properties"]
    n2 --> n9
    n9 --> b3
    b3 --> b4
```

*All boxes and arrows found; OCR dropped some short words from the box texts ("to a customer", "not").*

### Decisions and loops

![US 8,676,707 B2, FIG. 2: a flowchart with three decisions and loops back](showcase/us8676707-fig2.png)

*US 8,676,707 B2, FIG. 2, drawing sheet 2 of 27 (page 5 of the PDF).*

````markdown
```mermaid
flowchart TD
    %% okra: uncertain machine reading of a flowchart drawing (6 boxes, 9 arrows); box texts are OCR, arrows may be missing or wrong, loops back are usually missing; check the drawing
    b1(["a %"])
    n202["Allocata New Limited-use Card(s)"]
    n204{"Recelve Request for More Cards?"}
    b4{"fransaction Qcourred With Limited-use Card”?"}
    b5{"Deaclivate Limited-use Card?"}
    n210["Deactivata"]
    b1 --> n202
    n202 --> n204
    n204 -->|Yes| n202
    n204 --> b4
    b4 --> n204
    b4 --> b5
    b5 --> n204
    b5 --> n210
    n210 --> n202
```
````

```mermaid
flowchart TD
    b1(["a %"])
    n202["Allocata New Limited-use Card(s)"]
    n204{"Recelve Request for More Cards?"}
    b4{"fransaction Qcourred With Limited-use Card”?"}
    b5{"Deaclivate Limited-use Card?"}
    n210["Deactivata"]
    b1 --> n202
    n202 --> n204
    n204 -->|Yes| n202
    n204 --> b4
    b4 --> n204
    b4 --> b5
    b5 --> n204
    b5 --> n210
    n210 --> n202
```

*All six boxes and nine arrows found, including the loops back; the box texts carry OCR errors ("a %" for START, "Allocata" for Allocate), and two "No" labels are missing.*
