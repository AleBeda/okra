# Architecture

Status: all modules below exist (2026-12-02). Update this file as modules land or move.

Single Cargo package (lib + bin).

```
src/
  main.rs            CLI (clap) → TUI
  lib.rs
  version.rs         CARGO_PKG_VERSION + build time (build.rs)       [done]
  config.rs          settings TOML in the OS config dir, session overrides (ADR-0031)    [done]
  state.rs           SQLite: files by content hash, status, attempts, log (ADR-0029)      [done]
  job.rs             one file in place: dedup, temp files, backup, replace, retry (ADR-0029) [done]
  watch.rs           ranked top-level directories, notify + 30 s rescan, stability (ADR-0030) [done]
  sched.rs           page-level priority queue, workers with live cap, events, ETA (ADR-0030) [done]
  pipeline/          grouped by purpose (ADR-0078); each heuristic family a module of pure functions with tests
    mod.rs           process(): plan → render → OCR → repairs → layout → reconcile → PDF text layer + .txt/.md
    engines.rs       engine per language, created on first use; Tesseract OSD (150 dpi)
    ocr/             trait OcrEngine + PageText (paragraphs/lines/words); tesseract, paddle
    lang.rs          language detection: ALL language heuristics live here (ADR-0021, ADR-0072)
    kind.rs          document kind (patent, NPL …), decided once (ADR-0056)
    txt.rs, md.rs    writers: declaration line, inline [[…]] markers, Markdown escaping (ADR-0024, ADR-0032)
    imaging/         page images and PDF files
      raster.rs      pdfium: page kinds (Digital/Scan/Overlay), rendering, glyphs (ADR-0037)
      render.rs      render thread owning pdfium and open documents, used by all workers
      deskew.rs      straighten, crop borders, page size (ADR-0059)
      dither.rs      dithered scans: detection and thickening (ADR-0038)
      pdfwrite.rs    strip old invisible text, add the text layer, /OkraVersion marker
    repair/          text repairs after OCR
      fixups.rs      recurring misreads, line-end hyphen evidence, page-word repair (ADR-0033, ADR-0076)
      formulas.rs    small-formula repairs (log₂) (ADR-0076)
      subscripts.rs  chemical-formula subscripts read again from the image (ADR-0077)
    layout/          general page layout on word boxes, pure functions with evidence (ADR-0027)
      mod.rs         analyze(page) → PageLayout; reconcile(pages)
      digital.rs     born-digital pages: pdfium characters → words, lines, blocks (ADR-0015)
      linenum.rs     line-number bands (constant pitch, multiples of 5) and removal
      margins.rs     printed page and column numbers
      running.rs     running headers/footers (ADR-0060)
      pages.rs       document-level page-number offset fill
      order.rs       reading order for unordered engine lines (Paddle); overlay merge
      paragraphs.rs  hanging/lone paragraph numbers, splits, continuations
    patent/          patent-specific rules
      claims.rs      claim runs, [[claim N]], the claim tree (ADR-0043)
      drawings.rs    drawing sheets, figure labels and tags, reference signs (ADR-0076)
      paranum.rs     paragraph numbers [0012], claim labels, sequence repair (ADR-0019)
    content/         content types inside the text
      tables.rs      ruled and open tables (ADR-0055)
      formulas.rs    [[formula]] tags (ADR-0046, ADR-0051)
      flowchart.rs   flowcharts from scans as Mermaid (ADR-0042, ADR-0074, ADR-0076)
      vflow.rs       flowcharts from born-digital vector drawings
      footnotes.rs, code.rs, sections.rs, series.rs   NPL footnotes, code blocks, headings; symbol series
  fsops.rs           backup clone (macOS clonefile; Windows copy + set times/attrs), atomic replace with retry, stability check [done]
  tui.rs             ratatui UI: dirs, queue bars, global bar + ETA, log, settings, keys (ADR-0031) [done]
```

## Per-file flow
1. Watcher sees `X.pdf` (not `*.ORIG.pdf`) and waits until it's stable.
2. Dedup check (hash in the DB, or the marker in the PDF). Skip if already processed.
3. Clone `X.pdf` → `X.ORIG.pdf` (identical times and permissions).
4. Count pages, then enqueue page tasks under (directory rank, arrival, page).
5. Language decided once per file (ADR-0021); workers: raster → page script (OSD) → OCR with that language's engine → layout analysis per page (ADR-0027, ADR-0028).
6. When all pages are done: document-level layout pass (page numbers, paragraph-number repair), write the text layer into a temp PDF, atomically replace `X.pdf`, write `X.txt` and/or the Markdown file (ADR-0024), record it in the DB, append to the log.
