# Architecture

Status: **planned**. Only `version` exists so far. Update this file as modules land.

Single Cargo package (lib + bin).

```
src/
  main.rs            CLI (clap) → TUI
  lib.rs
  version.rs         CARGO_PKG_VERSION + build time (build.rs)       [done]
  config.rs          settings TOML in the OS config dir (`directories`), CLI merge
  state/             SQLite: files, hashes, status, log
  watch/             notify + periodic rescan, stability check, *.ORIG.pdf exclusion
  sched/             page-level priority queue, worker pool (core cap), ETA
  pipeline/
    raster.rs        pdfium-render → page images (300 dpi)
    preprocess.rs    deskew, binarize
    layout/          template classifier, gutter detection, line-number removal, reading order
    ocr/             trait OcrEngine { tesseract, paddle }
    lang.rs          language detection: ALL language heuristics live here, pure functions (ADR-0021)
    paranum.rs       paragraph-number detection/repair
    pdfwrite.rs      strip old invisible text, add new text layer, metadata marker
    txt.rs           .txt writer
  fsops.rs           backup clone (macOS clonefile; Windows copy + set times/attrs), atomic replace
  tui/               ratatui UI
```

## Per-file flow
1. Watcher sees `X.pdf` (not `*.ORIG.pdf`) and waits until it's stable.
2. Dedup check (hash in the DB, or the marker in the PDF). Skip if already processed.
3. Clone `X.pdf` → `X.ORIG.pdf` (identical times and permissions).
4. Count pages, then enqueue page tasks under (directory rank, arrival, page).
5. Workers: raster → preprocess → layout → OCR → paragraph-number repair.
6. When all pages are done: write the text layer into a temp PDF, atomically replace `X.pdf`, write `X.txt`, record it in the DB, append to the log.
