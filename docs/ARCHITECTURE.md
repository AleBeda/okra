# Architecture

One Cargo package, a library and the program `okra`. Each module's own comment (`//!` at its top) says how it works and why; this page says where things are. `tests/changelog.rs` checks that every module is named here.

```
src/
  main.rs            the command line (clap): one function per command
  cli_progress.rs    progress bars of `okra process` and `okra watch`
  tui.rs             the terminal UI (ratatui): directories, queue, log, settings, keys (ADR-0031)
  browse.rs          the system's folder chooser (ADR-0045)
  lineedit.rs        a one-line text field (ADR-0045)
  startup.rs         signs of life while the terminal UI starts
  help.rs            the user guide: `?` in the terminal UI, `okra --help`
  demo.rs            `okra demo` (ADR-0196)

  watch.rs           monitored directories: new files found and handed out once stable (ADR-0030)
  dirspec.rs         directory entries as typed, patterns resolved (ADR-0039)
  links.rs           folders reached through aliases, shortcuts and links (PLAN 45)
  sched.rs           the queue: files and pages by priority, worker threads, events, ETA (ADR-0030, ADR-0206)
  job.rs             one file: known already?, outputs, backup, replacement, record, per-file log (ADR-0029)
  resume.rs          pages read before a quit, kept (PLAN 44)
  identity.rs        a born-digital file okra knows, saved again with annotations
  fsops.rs           backup clone, atomic replacement with retries, stability (ADR-0003, ADR-0029)
  state.rs           the SQLite state database: files by content hash, attempts, log (ADR-0007, ADR-0008)
  config.rs          the settings file (ADR-0031)

  addon.rs           model add-ons: found, installed, downloaded (ADR-0199, ADR-0200)
  update.rs          the check for a newer release (ADR-0194)
  crash.rs           crash reports (ADR-0195)
  priority.rs        thread priorities: the terminal UI stays responsive
  version.rs         version and build time (build.rs)

  stitch.rs          `okra stitch`: several texts in one file (ADR-0070)
  recipes.rs         which texts go into which collection (ADR-0192)
  compare/           `okra compare`: a text against another one
    mod.rs           the comparison: both sides read, cleaned, aligned, summed up
    xml.rs           patent office XML as a side
    clean.rs         what is compared and what is only counted
    align.rs         word alignment
    structure.rs     paragraph numbers and claims of a side
    patterns.rs, errors.rs      differences grouped by pattern and by cause
    report.rs, html.rs, batch.rs   the results: terminal, page, several documents
    review.rs, decisions.rs     the review page and the decisions saved from it
  eval.rs            OCR quality metrics, for the benchmarks

  pipeline/          a file's way from pages to text
    mod.rs           the stages and what passes between them: `plan` (page kinds, language, document kind), `page`, `assemble`
    detect.rs        what the language decision needs, read from the document
    page/            one page, from its image or its own text to its layout
      mod.rs         the steps of a scanned page in their order
      born_digital.rs a page laid out from the PDF's own text (ADR-0015)
      reading.rs     a scan read: its language, Tesseract, the doubtful parts by PaddleOCR
      sheet.rs       drawing sheets: their labels alone, then the reference signs skipped (ADR-0219)
      turning.rs     landscape drawing sheets scanned sideways: whether to turn them (ADR-0020)
      whole.rs       drawing sheets read whole by PaddleOCR (`--preset accurate`, ADR-0222)
      korean.rs      the figure labels of Korean publications read again (ADR-0222)
      margins.rs     claim and paragraph numbers left of the text, sideways form numbers (ADR-0071)
      lost.rs        short last lines OCR dropped, found by their ink and read again (ADR-0218)
      rereading.rs   parts read again: other languages, CJK quotes, doubtful words, symbols, subscripts, sequences
      contents.rs    tables and chemical structures on a scan
      charts.rs      charts on drawing sheets and NPL figures (ADR-0042)
    assemble.rs      the document as a whole: the PDF, the texts, the summary
    options.rs       the options of how pages are read and written
    engines.rs       OCR engines by language, made on first use; the PaddleOCR engines shared by the workers (ADR-0004) and let go when idle (ADR-0212)
    kept.rs          what takes much memory, let go when not used for a while (ADR-0210, ADR-0213)
    lang.rs          language detection: every language heuristic (ADR-0021)
    kind.rs          the document's kind: patent, non-patent literature … (ADR-0056)
    txt/             the text file, and the paragraphs both texts are made from (ADR-0032)
      mod.rs         markers, paragraphs, the order of the rules
      flow.rs        the paragraphs written page by page, joined over the breaks
      inserts.rs     what stands between running text: headings, tables, structures, code, formulas
      wording.rs     lines joined into a paragraph, its words repaired
      drawings.rs    a drawing sheet in a line, its charts
      rules.rs       rules on the finished paragraphs: numbered paragraphs, claims, embodiments
      declaration.rs the first line: what the file is, how to read its markers
    md.rs            the Markdown file: headings, escaping (ADR-0024)
    docx.rs          Word files with tracked changes (ADR-0153)
    report.rs        what the per-file log says about a page
    chartcache.rs    developers' capture of OCR readings and charts
    imaging/         page images and PDF files
      raster.rs      pdfium: page kinds, rendering, characters (ADR-0012, ADR-0037)
      render.rs      the thread that owns pdfium (ADR-0030)
      deskew.rs      pages straightened, cropped, laid out on a sheet (ADR-0059)
      dither.rs      dithered scans (ADR-0038)
      lineart.rs     a sheet's connected ink: line art told from labels (ADR-0219)
      pdfwrite.rs    the invisible text layer, okra's marker (ADR-0012)
    ocr/             the engines and their common result
      tesseract.rs, paddle.rs
      reread.rs      badly read scans read again (`--preset accurate`, ADR-0106)
    repair/          small repairs of OCR'd text, each checked against its context
      fixups.rs      recurring misreads, hyphens, Korean spacing (ADR-0033, ADR-0204)
      cjk.rs         Korean spaces after punctuation, Japanese look-alikes, broken English words (ADR-0222)
      spots.rs       non-prose spots read again with PaddleOCR (ADR-0105)
      runtogether.rs words run together
      articles.rs    an `a` joined to the next word, parted where the ink shows the space (ADR-0218)
      signs.rs       bullets and short dashes, told by their ink; what opens a list item (ADR-0208, ADR-0217)
      cjk_quotes.rs  Chinese, Japanese or Korean quoted in a Latin text
      doubtful.rs    words Tesseract was unsure of, read again (`--preset accurate`, ADR-0223)
      roman.rs       roman numerals
      subscripts.rs, superscripts.rs, groups.rs, formulas.rs, chemnames.rs   chemistry and small formulas
      step_numbers.rs, vocabulary.rs   flowchart boxes, from the description
    layout/          words into lines, blocks, reading order: pure functions with evidence (ADR-0027)
      mod.rs         `analyze` (a page), `reconcile` (the pages together)
      digital.rs     born-digital pages from their characters (ADR-0015)
      linenum.rs     printed line numbers (ADR-0011)
      margins.rs, running.rs   headers, footers, page and column numbers (ADR-0017, ADR-0060)
      pages.rs       page numbers over the whole document
      order.rs       reading order of unordered lines (ADR-0028)
      paragraphs.rs  paragraph numbers and breaks
    patent/          rules for patents
      claims.rs      claims and the claim tree (ADR-0043)
      paranum.rs, numbering.rs   paragraph numbers, numbering as a check (ADR-0019)
      drawings.rs    drawing sheets (ADR-0041)
      inid.rs, forms.rs, embodiments.rs   front-page codes, form numbers, numbered embodiments
    content/         kinds of content in the text
      tables.rs, rules.rs   tables, and their borders in scans (ADR-0055, ADR-0143, ADR-0224)
      formulas.rs    display formulas (ADR-0046, ADR-0205)
      isolated.rs, latex.rs   lone formulas cut out and read as LaTeX (ADR-0203)
      chem.rs, smiles.rs   chemical structures found, and read as SMILES (ADR-0163, ADR-0170)
      sequences.rs   sequence listings (ADR-0185)
      flowchart.rs, lines.rs, diamonds.rs, arrowheads.rs   charts on scans as Mermaid (ADR-0042)
      vflow.rs       charts from vector drawings (ADR-0068)
      redline.rs     struck and underlined words (ADR-0139)
      communications.rs   numbered sections of office communications (ADR-0201)
      sections.rs, footnotes.rs, code.rs, series.rs   headings, footnotes, program code, symbol series
```

## Per-file flow
1. The watcher sees `X.pdf` (not `*.ORIG.pdf`) and waits until it is stable.
2. **Prepare:** known already (hash in the state database, okra's marker in the PDF)? Then skipped. Otherwise its page kinds and language are found, pages kept from before a quit are taken, and the others are queued by directory rank, arrival and page.
3. **Page**, on any worker: render → script and orientation → OCR in the page's language → repairs → layout. A born-digital page is laid out from its own characters.
4. **Finish**, when all pages are done: page numbers, paragraph numbers and claims over the whole document; the text layer written into a temporary PDF; `X.txt` and the Markdown file; the original cloned to `X.ORIG.pdf`, `X.pdf` replaced atomically; the result recorded.

A step that fails, by an error or a panic, fails the file: tried once more, then left alone until its content changes. `okra process X.pdf -o OUT` takes the same pipeline without the scheduler, backup and database.

## Threads and locks
- One thread owns pdfium (`render`). Each worker has its own Tesseract engines; PaddleOCR's, larger, are lent from a pool (`engines::Pool`).
- The scheduler has two locks, the schedule and the state database. Neither is taken while the other is held (ADR-0206). Whether okra knows a file, and whether a queued file is still there, is looked up on the disk with both free.
- The UI's thread only tries the state database's lock when it refreshes the log: a worker using it doesn't hold up the screen.
