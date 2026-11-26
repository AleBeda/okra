# Architecture

Status: `version`, `eval` and the Phase 2 pipeline (`pipeline/{raster,ocr,pdfwrite,txt,md}`) exist; the rest is planned. Update this file as modules land.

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
  pipeline/
    mod.rs           process(): render → OCR → text layer + .txt/.md                 [done, Phase 2]
    raster.rs        pdfium-render → page images (300 dpi); visible-text check; characters with pixel boxes [done]
    render.rs        render thread owning pdfium and open documents, used by all workers [done]
    preprocess.rs    (none yet: no image deskew, ADR-0026; layout is skew-aware)
    layout/          on OCR word boxes, pure functions with evidence (ADR-0027)          [Phase 3 done]
      mod.rs         analyze(page) → PageLayout; reconcile(pages): page numbers, paragraph-number repair
      digital.rs     born-digital pages: pdfium characters → words, lines, blocks (ADR-0015)
      linenum.rs     line-number bands (constant pitch, multiples of 5) and removal
      margins.rs     running headers/footers (digit rule), printed page and column numbers
      pages.rs       document-level page-number offset fill
      order.rs       reading order for unordered engine lines (Paddle): baselines, columns, blocks
      paragraphs.rs  hanging/lone paragraph numbers, splits at numbers, continuations
      paranum.rs     paragraph-number recognition and sequence repair (ADR-0019)
    ocr/             trait OcrEngine + PageText (paragraphs/lines/words); tesseract, paddle [done]
    engines.rs       engine per language, created on first use; Tesseract OSD (150 dpi) [done]
    lang.rs          language detection: ALL language heuristics live here, pure functions (ADR-0021) [done]
    pdfwrite.rs      strip old invisible text, add text layer in reading order, /OkraVersion marker [done]
    raster.rs        pdfium: page kinds (Digital/Scan/Overlay), rendering, glyphs, scan-only render (ADR-0037)
    fixups.rs        post-correction: line-end hyphen evidence, OCR repairs (ADR-0033) [done]
    txt.rs           .txt writer: declaration line, inline [[page N]]/[[col. N]] markers (ADR-0032) [done]
    md.rs            Markdown writer: markers in backticks, escaping (ADR-0024, ADR-0032) [done]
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
