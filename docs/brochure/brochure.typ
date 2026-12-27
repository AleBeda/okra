// okra brochure: two A4 pages (front and back), white background for laser printers.
// Build with scripts/brochure.sh, which passes the release and the date:
//   typst compile --root . --input version=X.Y.Z --input date=YYYY-MM-DD \
//     docs/brochure/brochure.typ docs/brochure/okra-brochure.pdf
// Pictures come from docs/showcase (the same snippets SHOWCASE.md shows).

#let version = sys.inputs.at("version", default: "dev")
#let date = sys.inputs.at("date", default: "")

// The logo's greens: the logo, the section titles, the Markdown snippets and the closing box.
#let green = rgb("#4f9d3a")
#let dark = rgb("#2f6b22")
#let pale = rgb("#e8f2df")
#let grey = rgb("#5f6368")
#let ink = rgb("#1f2328")
#let tint = rgb("#f3f4f5")
#let rule = rgb("#c4c8cc")
// Colours for the tiles, boxes and steps (no green: it is the logo's).
#let accents = (
  (rgb("#2f7fbf"), rgb("#e6f0f9")), // blue
  (rgb("#d9822b"), rgb("#fcefe1")), // orange
  (rgb("#8a4fbf"), rgb("#f1e8f8")), // purple
  (rgb("#4a5f8c"), rgb("#e9edf5")), // slate
  (rgb("#c2410c"), rgb("#fbe9e1")), // brick
  (rgb("#0f8a8a"), rgb("#e0f3f3")), // teal
)

#let sans = ("Avenir Next", "Helvetica Neue", "DejaVu Sans")
#let mono = ("Menlo", "DejaVu Sans Mono")

#let links = (
  github: "https://github.com/AleBeda/okra",
  download: "https://github.com/AleBeda/okra/releases",
  manual: "https://github.com/AleBeda/okra/blob/main/docs/MANUAL.md",
  showcase: "https://github.com/AleBeda/okra/blob/main/docs/SHOWCASE.md",
)

#set document(title: "okra: patent documents, ready for AI", author: "okra")
#set page(
  paper: "a4",
  margin: (x: 15mm, top: 13mm, bottom: 12mm),
  header: context [
    #set text(size: 6.5pt, fill: grey)
    okra #version #h(1fr) brochure generated #date #h(1fr) page #counter(page).display() of 2
  ],
  header-ascent: 5mm,
)
#set text(font: sans, size: 10pt, fill: ink, lang: "en")
#set par(justify: false, leading: 0.55em, spacing: 0.75em)
#show link: set text(fill: ink)
#show raw: set text(font: mono, size: 7.8pt)

// A Markdown snippet exactly as okra writes it (a raw block: no smart quotes or dashes).
#let md(body, size: 7.8pt) = block(
  fill: rgb("#f6f8f5"),
  stroke: (left: 2.5pt + green),
  inset: (x: 8pt, y: 7pt),
  radius: (right: 4pt),
  width: 100%,
  text(font: mono, size: size, fill: ink, raw(body.trim(), block: true)),
)

// A framed picture of an original page.
#let page-pic(path, width: 100%, caption: none) = block[
  #box(stroke: 0.6pt + rule, inset: 3pt, radius: 2pt, image(path, width: width))
  #if caption != none [
    #v(-2pt)
    #text(size: 7pt, fill: grey, caption)
  ]
]

// A big figure with its explanation.
#let stat(c, tint, big, title, body) = block(
  fill: tint,
  inset: 9pt,
  radius: 6pt,
  width: 100%,
  height: 100%,
)[
  #text(size: 21pt, weight: "bold", fill: c, big) \
  #v(1pt)
  #text(size: 10pt, weight: "semibold", title)
  #v(1pt)
  #set text(size: 9pt)
  #body
]

// A feature tile: coloured top edge, title, one or two lines.
#let tile(i, title, body) = {
  let (c, tint) = accents.at(calc.rem(i, accents.len()))
  block(
    fill: tint,
    inset: (x: 8pt, top: 7pt, bottom: 8pt),
    radius: (bottom: 5pt),
    stroke: (top: 3pt + c),
    width: 100%,
    height: 100%,
  )[
    #text(size: 9.6pt, weight: "bold", fill: c, title)
    #v(-1pt)
    #set text(size: 8.4pt)
    #body
  ]
}

// ───────────────────────────── Front ─────────────────────────────

#grid(
  columns: (44mm, 1fr),
  column-gutter: 8mm,
  align: (left + horizon, left + horizon),
  image("/docs/logo/okra-logo.svg", width: 44mm),
  // The links' last line on the subtitle's baseline: both cells end at their last baseline.
  grid(
    columns: (1fr, auto),
    column-gutter: 8mm,
    align: (left + bottom, right + bottom),
    [
      #set text(bottom-edge: "baseline")
      #text(size: 25pt, weight: "bold", fill: ink)[Your patent archive,\ ready for AI.]
      #v(2pt)
      #text(size: 11pt, fill: grey)[Free, open source, and runs on your own computer.]
    ],
    [
      #set text(size: 9pt, weight: "semibold", bottom-edge: "baseline")
      #set par(leading: 0.7em)
      #link(links.download)[Download ›] \
      #link(links.showcase)[Examples ›] \
      #link(links.manual)[Manual ›] \
      #link(links.github)[GitHub ›]
    ],
  ),
)

#v(4pt)
#text(size: 11.8pt)[
  okra is *not just another OCR app*. It is the bridge between legacy patent documents --
  decades of scanned pages, and born-digital PDFs too -- and today's language models. It turns
  each PDF into clean, structured Markdown that an LLM can read, quote and reason about:
  not only the text, but the *claims and their dependencies, the drawings and their reference
  signs, tables, flowcharts and chemistry*.
]

#v(6pt)
// Before and after: a scanned page and what okra writes for it.
#grid(
  columns: (64mm, 12mm, 1fr),
  align: (left + horizon, center + horizon, left + horizon),
  page-pic(
    "/docs/showcase/us5913228-p15-claims.png",
    caption: [A scanned patent page: the end of claim 1, and claim 2.],
  ),
  [
    #circle(radius: 4.6mm, fill: grey, stroke: none)[
      #set align(center + horizon)
      #text(size: 12pt, fill: white, weight: "bold")[→]
    ]
  ],
  [
    #text(size: 8.5pt, weight: "semibold", fill: ink)[What okra writes (Markdown)]
    #v(-3pt)
    #md(size: 8pt, "
`[[claim tree]]` 1 ← 2, 5, 6, 7; 2 ← 3, 4; 8 ← 9, 10, 11, …

f) generating a cacheable signal provided said first portion of said address matches said admask and provided said second portion of said address matches said tagmask.

`[[claim 2]]` 2. The method as recited in claim 1 further comprising the steps of:

g) comparing a third portion of said address to a stored address;
")
    #text(size: 7.5pt, fill: grey)[Every claim marked, lettered steps kept apart, and the claim tree
      written out (and drawn as a chart, on request).]
  ],
)

#v(8pt)
#text(size: 14pt, weight: "bold", fill: dark)[Why give your AI okra's Markdown instead of the PDF?]
#v(2pt)
#grid(
  columns: (1fr, 1fr),
  rows: (41mm, 41mm),
  gutter: 7pt,
  stat(accents.at(0).at(0), accents.at(0).at(1), [up to 40×], [fewer tokens])[
    Given a PDF, a model like Claude pays for a picture of every page (up to about 1,600
    tokens), plus its text when the PDF has one. okra's Markdown: a text page 1.5 to 5 times
    fewer tokens, a drawing sheet 10 to 40 times fewer. Less to pay, less to wait, more
    documents in one prompt.
  ],
  stat(accents.at(1).at(0), accents.at(1).at(1), [300 dpi], [read once, carefully])[
    A model given a PDF sees each page shrunk to about 930 × 1,320 pixels, where small print,
    subscripts and reference numerals blur; a sharp enough picture would cost about 4,800
    tokens a page. okra reads every page at full resolution, once.
  ],
  stat(accents.at(2).at(0), accents.at(2).at(1), [p. 11 · claim 12], [structure made explicit])[
    Printed pages and columns, claims and what they depend on, figures and their reference
    signs are marked in the text, so the model can cite them exactly instead of guessing.
  ],
  stat(accents.at(5).at(0), accents.at(5).at(1), [1 → ∞], [convert once, use everywhere])[
    Plain Markdown works with any LLM, chat or agent, any search index or retrieval
    pipeline, and your own scripts. `okra stitch` puts the documents of a case into one
    file. And okra itself never sends your documents anywhere.
  ],
)

#v(10pt)
#text(size: 14pt, weight: "bold", fill: dark)[From paper to prompt, without lifting a finger]
#v(2pt)
// From paper to prompt.
#let step(c, title, body) = block(
  stroke: 1pt + c,
  radius: 5pt,
  inset: (x: 6pt, y: 6pt),
  width: 100%,
  height: 100%,
)[
  #text(size: 9.6pt, weight: "bold", fill: c, title) \
  #text(size: 8.4pt, body)
]
#let arrow = text(size: 14pt, fill: grey, weight: "bold")[→]
#grid(
  columns: (1fr, auto, 1fr, auto, 1fr, auto, 1fr),
  rows: 17mm,
  column-gutter: 4pt,
  align: horizon,
  step(accents.at(0).at(0), [Drop PDFs in a folder])[or call okra from a script],
  arrow,
  step(accents.at(3).at(0), [okra watches])[and reads them, many at a time],
  arrow,
  step(accents.at(1).at(0), [You get])[a searchable PDF, `X.txt` and `X.md`],
  arrow,
  step(accents.at(2).at(0), [Then your AI reads it])[chat, agents, search, your own tools],
)

#v(1fr)
#block(
  stroke: 1pt + rule,
  radius: 6pt,
  inset: (x: 9pt, y: 6pt),
  width: 100%,
)[
  #text(size: 11pt, weight: "bold")[okra needs no AI to run.]
  #text(size: 9pt)[It uses no AI service and needs no internet connection: its OCR runs on your
    computer, and your documents never leave it. The AI is yours, used afterwards on okra's
    files -- or not at all: the searchable PDFs and text files are useful on their own.]
]

#pagebreak()

// ───────────────────────────── Back ─────────────────────────────

#text(size: 17pt, weight: "bold", fill: dark)[What okra reads]
#v(-2pt)
#text(size: 9.5pt, fill: grey)[Patent publications from any office (US, EP, WO, DE, FR, JP, KR, CN and more), the
  papers, books and datasheets cited in them, office communications and replies, and Word files.]
#v(3pt)

#grid(
  columns: (1fr, 1fr, 1fr),
  rows: 18.5mm,
  gutter: 4.5pt,
  tile(0, [Scanned and born-digital])[Every PDF becomes searchable; the text goes to `.txt` and `.md`, the
    original is kept.],
  tile(1, [Pages and columns])[`[[page 11]]` `[[col. 2]]` mark where each printed page and column begins,
    for exact citations.],
  tile(2, [Claims])[Each claim marked, with the claim tree: which claim depends on which.],
  tile(3, [Drawing sheets])[Figure labels, and the reference signs matched with the terms the
    description uses.],
  tile(4, [Flowcharts as charts])[Flowcharts and block diagrams redrawn as Mermaid charts, which
    many editors draw.],
  tile(5, [Tables])[Written as real tables, even when they run over several pages; sequence listings
    row by row.],
  tile(0, [Formulas and chemistry])[Subscripts restored (C#sub[1]-C#sub[20] alkoxy, not
    "C,-C,, alkoxy"); lone formulas as LaTeX with the free formula add-on.],
  tile(1, [Chemical structures])[Marked where drawn, and read as SMILES, stereochemistry included, with the
    free chemistry add-on.],
  tile(2, [Seven languages])[English, German, French, Japanese, Korean, and Chinese (simplified and
    traditional).],
  tile(3, [Old and damaged scans])[Straightened and cleaned; low-resolution, JPEG and fax-like scans
    still read well.],
  tile(4, [Amendments])[Struck and inserted text of marked-up claims and description kept as such, Word's
    tracked changes too.],
  tile(5, [Hands-off batches])[Watches your folders, with a terminal UI to follow it; a file interrupted
    half-way goes on from there.],
  tile(0, [Scriptable])[`okra process X.pdf` from shell, Python or any script; every option is a
    command-line flag.],
  tile(1, [Clean running text])[Margin line numbers removed, hyphenated words joined, paragraphs run
    on across columns.],
  tile(2, [A second look])[An accurate mode reads faint and damaged pages a second time, typewritten
    forms too.],
)

#v(6pt)
#text(size: 13pt, weight: "bold", fill: dark)[A few things it does that you may not expect]
#v(3pt)
#grid(
  columns: (1fr, 1fr),
  column-gutter: 8mm,
  [
    #grid(
      columns: (34mm, 1fr),
      column-gutter: 4mm,
      align: (left + top, left + top),
      page-pic("/docs/showcase/us8867847-fig3.png", caption: [FIG. 3 of a patent.]),
      [
        #text(size: 9pt, weight: "semibold")[A flowchart, redrawn as a chart]
        #v(-2pt)
        #md("
flowchart TD
  n300[\"300: CHOOSE …\"]
  n310[\"310: PROCESS …\"]
  n320[\"320: CONNECT …\"]
  n300 --> n310
  n310 --> n320
  …
")
        #text(size: 7.5pt, fill: grey)[Each box keeps its number; GitHub and many editors draw it.]
      ],
    )
  ],
  [
    #page-pic("/docs/showcase/us12128039-p16-structure.png", caption: [A structure drawn in a patent.])
    #v(-2pt)
    #text(size: 9pt, weight: "semibold")[A molecule, read as SMILES]
    #v(-2pt)
    #md("
`[[chemical structure]]` COC1=CC2=C(C=C1OC)N=CC=C2
OC1=CC=C(NC(=O)C2(C(=O)NC3=CC=C(F)C=C3)CC2)C=C1
")
    #text(size: 7.5pt, fill: grey)[Exactly cabozantinib (one line in the file), ready for chemistry
      software and databases.]
  ],
)

#v(6pt)
#grid(
  columns: (1fr, 1fr, 1fr),
  gutter: 6pt,
  rows: 27.5mm,
  stat(accents.at(3).at(0), accents.at(3).at(1), [93–100 %], [of the words right])[on scans of known text, by language and
    document.],
  stat(accents.at(2).at(0), accents.at(2).at(1), [664 of 664], [claims found])[in 26 documents whose
    claims were counted by hand.],
  stat(accents.at(0).at(0), accents.at(0).at(1), [≈ 1,900], [documents tested])[about 28,000 pages
    from sixteen patent offices and the literature.],
)

#v(1fr)
#block(
  fill: pale,
  radius: 6pt,
  inset: (x: 10pt, y: 9pt),
  width: 100%,
)[
  #grid(
    columns: (1fr, auto),
    column-gutter: 8mm,
    align: (left + horizon, right + horizon),
    [
      #text(size: 12pt, weight: "bold", fill: dark)[Try it on your own documents.] \
      #text(size: 9pt)[Free and open source (MIT licence). macOS and Windows -- no installer, no
        administrator rights -- and Linux (experimental). Unpack, run `okra`, add a folder; or
        see `okra demo` read two sample patents first.]
    ],
    [
      #set text(size: 8.6pt)
      #set par(leading: 0.5em)
      #show link: set text(fill: dark)
      #table(
        columns: 2,
        stroke: none,
        inset: (x: 3pt, y: 2pt),
        align: (right, left),
        text(weight: "semibold")[Download], link(links.download)[github.com/AleBeda/okra/releases],
        text(weight: "semibold")[Examples], link(links.showcase)[…/okra/blob/main/docs/SHOWCASE.md],
        text(weight: "semibold")[Manual], link(links.manual)[…/okra/blob/main/docs/MANUAL.md],
        text(weight: "semibold")[Project], link(links.github)[github.com/AleBeda/okra],
      )
    ],
  )
]

#v(4pt)
#text(size: 6.3pt, fill: grey)[
  Tokens: Anthropic's PDF documentation (2026) counts each PDF page as its extracted text plus
  an image of at most 1,568 tokens (a scanned page without text: the image alone); a picture at
  the models' full resolution costs up to 4,784. okra's Markdown measured on five patents of 17 to
  79 pages (text pages: about 370 to 1,100 tokens; drawing sheets: about 40 to 170), at about
  four characters a token.
  Accuracy figures: okra's own tests, see the project's performance page.
]
