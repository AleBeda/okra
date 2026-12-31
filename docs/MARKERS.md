# okra's markers: a reference

okra writes each document's text with **markers**: short tags in double brackets that make
the structure a reader sees explicit — where a printed page begins, where each claim begins
and which claims it depends on, which pages are drawing sheets. A reader can search for
them, and an AI tool can rely on them instead of guessing the structure from the words
(this kind of markup is also called *semantic annotation*).

This page lists every marker: what it means, when okra writes it, how it looks in `X.txt`
and in `X.md`, how far it can be trusted, and its counterpart in the full-text XML the
patent offices publish (the EPO's and USPTO's XML, WIPO standard ST.36), where there is one.
The first line of every text file repeats, briefly, the meaning of the markers it uses.

## How markers are written

- In `X.txt` a marker stands in the text as is: `[[claim 3]] 3. The device of claim 1 …`.
- In `X.md` the same marker is in backticks (`` `[[claim 3]]` ``), so Markdown viewers show
  it as code and don't take the brackets for a link.
- A marker is never part of the document's own words: removing every `[[…]]` gives the text
  as printed, in reading order.
- Paragraph and claim numbers are kept **as printed** (`[0012]`, `[48]`, `【0012】`, `1.`),
  next to the markers; okra never renumbers.

## All markers

| Marker | Meaning | When | Trust | Office XML |
|---|---|---|---|---|
| **▸ PAGES AND COLUMNS** | | | | |
| `[[page N]]` | Printed page N begins here; paragraphs and hyphenated words run on across it | Every document | As printed; else the PDF page number | — |
| `[[cover page N]]` | An unnumbered front page (N: the PDF page number) | Unnumbered front pages | As above | — |
| `[[col. N]]` | Printed column N begins here | Column-numbered publications (older EP, US) | As printed | — |
| **▸ FRONT PAGE** | | | | |
| `[[INID NN]]` | A bibliographic field of the front page, by its INID code (21 application number, 22 filing date, 72 inventor …) | Front pages (cover pages and page 1) of patent text | Code as printed, or restored from the field's label ¹⁰ | EP bibliographic XML: `<B210>`, `<B220>`, `<B721>` … |
| **▸ CLAIMS** | | | | |
| `[[claim N]]` | Claim N begins here | Claim sets in patent text ¹ | Numbering checked ² | `<claim num>` |
| `[[claim tree]]` | The claim set's dependencies follow: `1 ← 2, 3` means claims 2 and 3 refer back to claim 1; `1 ⇠ 8` means claim 8 is an independent claim of another category defined by reference to claim 1 (`Use of the transducer according to claim 1`, `An apparatus configured to carry out the method of claim 1`) | Claim sets with dependencies | Read from the claim texts ³ | `<claim-ref>` |
| **▸ DESCRIPTION** | | | | |
| `[[embodiment N]]` | Embodiment N is explained in detail here (its headline, or its first mention after the list of drawings) | Explicitly numbered embodiments | Only that place, not mentions | — |
| `[[formula (N)]]` | A display formula, numbered N if printed (`[[formula]]` if not); with `--latex`, a formula set apart on a scanned page, or drawn as a picture, is followed by its LaTeX in place of its lines (`[[formula (3)]] E(n)=X(2n)`) | Formulas set apart | As read ⁴ | `<maths>` |
| `[[chemical structure (I)]]` | A chemical structure drawn here, in place of what OCR makes of its bonds and atom labels; with its label, `(I)`, if one is printed beside it or the sentence before names it (`… of formula (Ia):`), else `[[chemical structure]]`; with `--smiles`, followed by the structure as SMILES (`[[chemical structure (I)]] CC(=O)Oc1ccccc1C(=O)O`) | Scanned text pages of patents ¹² | Found by its rings; the SMILES a model's reading ¹² | `<chemistry>` |
| `[[table]]` … `[[end table]]` | A table, as a pipe table, or an HTML table where cells span columns (first row: the header) | Ruled tables ⁵ | Cells exact ⁶ | `<tables>` |
| `[[code]]` … `[[end code]]` | Program code, line breaks and indentation as printed | Monospace lines in born-digital PDFs; JSON and XML listings in any PDF ⁷ | As extracted | — |
| `[[sequence listing]]` … `[[end sequence listing]]` | A page of a sequence listing, a row a line as printed: tags (`<210>`), nucleotides in groups of ten, amino-acid codes (`Met Ala`), position numbers | Pages of a WIPO ST.25 or ST.26 listing, or of an older one ¹³ | Nucleotides read again in `acgtun`, codes corrected to the nearest of the 25 | — (a separate file) |
| `[[footnote]]` | A footnote, moved after the paragraph it interrupted | Born-digital PDFs | As extracted | — |
| **▸ DRAWINGS** | | | | |
| `[[drawing sheet N/M]]` | Sheet N of M; then its figures, its reference signs with their terms (`Reference signs: 130 code data; …`), other numerals and words | Pages read as drawing sheets ⁸ | Terms from the description ⁹ | `<figure>` |
| `[[FIG. N]]` | Figure N on that sheet | Figure labels on a sheet (`FIG. 1`, `Figure 1`, `Figur 1`, `Abb. 1`, `図1` …) | As read (OCR) | `<figure num>`, `<figref>` |
| **▸ MARKED-UP DOCUMENTS** | | | | |
| `~~text~~` | Struck through: deleted by the amendment | Marked-up claims and descriptions ¹¹ | As seen in the scan (lines), the PDF's drawn lines, or Word's tracked changes | — |
| `<ins>text</ins>` | Underlined: inserted by the amendment | As above ¹¹ | As above | — |
| `~~text~~`, `<u>text</u>` | Struck through, underlined: as formatting (an examiner's struck features, quoted passages, headings) | Office and party documents | As seen in the scan (lines), or the PDF's drawn lines | — |
| **▸ ARTICLES, BOOKS, STANDARDS** | | | | |
| `[[section N]]` | The heading of section N, as numbered (`[[section]]` if unnumbered) | Numbered or styled headings | As printed | — |
| `[[abstract]]`, `[[keywords]]` | The abstract, the keywords | Where headed so | As printed | — |
| `[[contents]]` | A table of contents: headings and page numbers, not text | Where present | — | — |
| `[[references]]` | The bibliography begins: cited works, not the document's own content | Where headed so | — | — |
| `[[epo stamp]]` | The stamp the EPO added (XP number, download date): not part of the document | EPO copies of articles | — | — |

1. Claims, publications, texts for grant, priority documents; not office or party documents,
   unless they carry a claims heading (a reply with amended claims).
2. Claims run 1, 2, 3 … by rule: gaps, doubles or numbers out of order are reported after the
   file and in the log. In marked-up amended claims the numbers are inferred from the
   renumbering.
3. "according to claim 1", "nach Anspruch 1", "selon la revendication 1", "請求項1に記載の" …;
   "any of the preceding claims" counts as all earlier claims. A claim never right of an
   arrow is independent. With Mermaid charts on (settings `c`) the tree is also drawn as a
   chart: independent claims as rounded boxes, dependent ones as rectangles; it starts with a
   comment (`%% okra: claim dependencies read from the claim texts …`).
4. Its lines are as read: symbols, sub- and superscripts, fractions and roots may be missing or
   wrong; check the PDF. With `--latex` and the formula model add-on, the LaTeX is a model's
   reading, written only when it reads the formula the same twice (as cropped and enlarged).
   A marker with nothing after it is a formula that is a picture in a born-digital PDF: see
   the PDF, or use `--latex`.
5. In born-digital PDFs their borders are exact vector lines; on scanned pages the ruling lines
   are found in the image: with a table caption, also tables ruled only above and below; without
   one, full grids of filled cells on a page of text. Tables without rules (columns aligned by
   white space only) are reconstructed under a table caption (`Table 3`) or a `(continued)`
   line, also sideways ones; on scanned pages also without a caption where the columns are
   clear and the cells short and well read (the tables of an EPO communication); others come
   out as lines of text.
6. A table with a cell spanning several columns (a heading over a group of columns) is written
   as an HTML table, `<th colspan="3">`, which LLMs and Markdown viewers read; a cell spanning
   rows appears in one of them.
7. Not in office or party documents, where monospace text is quoted prior art. JSON and XML
   are recognised by their keys, strings and tags (`"type": "object",`, `</xs:sequence>`); a
   listing continued on the next page comes out as two blocks.
8. Sideways sheets are turned and read; pages of tables and reference lists are not drawing
   sheets.
9. The terms for reference signs come from the description; a numeral it doesn't explain is
   listed as an other numeral. With Mermaid charts on, flowcharts and block diagrams are
   redrawn as charts (boxes with numbers and texts, arrows, Yes/No labels), each starting with
   a comment that it is an uncertain machine reading and its size (`%% okra: uncertain machine
   reading of a flowchart drawing (5 boxes, 4 arrows) …`): simple charts on clean scans usually
   come out right, complex ones may be partial; check important charts against the drawing.
10. INID codes are WIPO standard ST.9. OCR often garbles the printed code (`1211` for `[21]`,
    `@`, `®`, `©` for the circled codes of German and French front pages); where a field label
    follows such a remnant (`Appl. No.`, `Anmeldetag`, `Date de dépôt` …), the code is taken
    from the label. A code that is unreadable and has no label after it is not marked.
11. Only in documents that say they are marked up: the file name (the Register's annotated
    amendments, `…-CLMS-HWA-Amended claims with annotations`; `annotations`, `redline`,
    `marked up`, `tracked changes`) or page 1 (`with annotations`, `marked-up copy` …). On scanned
    pages the lines are found in the image and removed before OCR, so struck words are read too;
    a struck or underlined word narrower than about two short words may be missed. On born-digital
    pages they are the PDF's own drawn lines. A Word file (`.docx`) gives its tracked changes
    exactly, in any document; a word changed in part is written as the old word struck and the
    new one inserted (`~~red~~ <ins>reed</ins>`). `--critic-markup` (or `critic_markup` in the settings file) writes CriticMarkup
    instead: `{--deleted--}`, `{++inserted++}`.
12. A structure is found by its closed rings (five or six bonds of about equal length at
    regular angles) and boxed with the bonds, chains and atom labels joined to them. Not found:
    a structure without a ring, and sugars drawn in perspective (Haworth projections). In a
    reaction scheme, reagents joined by `+` share one marker. Not inside a table, on drawing
    sheets or on born-digital pages. With `--smiles` and the chemistry model add-on, the
    structure is read by MolScribe and written as SMILES after the marker (in the Markdown file
    inside the marker's backticks): with stereochemistry as the model read it (`@`, `@@`, `/`,
    `\`), abbreviations expanded (`OMe`,
    `Ph`, `CF3`), variable groups as `*`, named in CXSMILES atom labels after the SMILES, one
    per atom in the SMILES's order, empty for the others: an R group as `_R2` (the R group R²),
    other variable groups as printed (`X`, `Ar`, `LG`), as in `C*.*C |$;_R2;X;$|`; a reading
    that is no well-formed SMILES is left out. Check
    important structures against the PDF.
13. A page is a listing's when it has three tag lines (`<210>` …) with a sequence type
    (`<212> DNA`, `RNA`, `PRT`) or a header tag (`<160>`, `<170>`); three headings of an older
    listing (`(2) INFORMATION FOR SEQ ID NO: 1:`, `(A) LENGTH:`, also in German and French) or
    of a printed ST.26 one (`3-1-1 Sequence Number [ID]`) with a row of residues; or five rows of
    nucleotides, amino-acid codes or one-letter protein codes. Where the claims begin on a
    listing's last page (at their heading, or at claim 1 right after the rows), the listing
    ends and the claims follow as text. On scanned pages each printed
    row is read again as one line: the nucleotides in their alphabet left of the row's position
    number, a group of the wrong length once more alone; three-letter codes in the letters of the codes, a misread letter corrected
    only where one code is nearest (`GIn` → `Gln`), or from the codon printed above it; one-letter
    protein codes in their letters, checked against the position numbers; the numbers under
    amino acids, which run in fives, from each other. Nucleotides in capitals are read the same
    way and written as printed. The listing filed as XML or text alongside the PDF is the exact
    one.

## Documents without the patent markers

okra decides what each file is — patent text, an office or party document, an article — mainly
from its file name, then from its first page (see the manual: *Patent text and other
documents: the file name matters*). Office and party documents (communications, search
reports and opinions, letters, forms) and pages carrying an office form number get no claim,
embodiment, drawing-sheet or code markers; their text is plain, with `[[page N]]` only. The
per-file log says how each file was decided.

## Stability

The markers are part of okra's output contract. A new marker is added to this page and to the
first line of the text files that use it; a change to an existing marker's form or meaning is
recorded in the changelog as a change, not slipped in.

Planned (see docs/PLAN.md): tables on scanned pages; deleted and inserted text in marked-up
amendments (`~~deleted~~`, `<ins>inserted</ins>`); independent claims defined by reference to
another category drawn as independent claims.
