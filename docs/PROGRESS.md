# Progress

**Current phase:** 1 — Corpus & benchmark (Opus)
**Next step:** Get the owner's answers to the open decisions below, then build the evaluation harness and the Tesseract vs PaddleOCR benchmark.

## Phase checklist
- [x] 0. Scaffold (repo, docs, CI, version/build-time)
- [ ] 1. Corpus & benchmark
- [ ] 2. Core pipeline v1
- [ ] 3. Layout engine
- [ ] 4. Languages
- [ ] 5. File ops & dedup
- [ ] 6. Watcher & scheduler
- [ ] 7. TUI, settings, CLI
- [ ] 8. Packaging
- [ ] 9. Hardening

## Open items
- Owner decisions needed: page-marker source (US column numbers / CN two systems), OCR depth on drawing sheets, paragraph-number format `[48]` (WO) in addition to `[0048]`.
- Install the Tesseract language packs (only `eng` is installed); confirm with the owner first (Homebrew).
- License audit: oxidize-pdf (possibly AGPL), kreuzberg, pdf-inspector, oar-ocr and model weights.
- Confirm the assumption that CLI overrides apply only to the session (ADR-0009).

## Log
### 2026-11-25 — Phase 0 (Opus)
- Interviewed the owner. Decisions recorded in PLAN.md and DECISIONS.md.
- Ran `cargo init` (edition 2024, v0.1.0). `build.rs` embeds the build time. `ocrauto --version` prints `0.1.0 (built …)`.
- Added docs, MIT LICENSE (provisional pending the audit) and a GitHub Actions CI matrix (macOS, Windows).
- Pushed to github.com/AleBeda/ocrauto.

### 2026-11-25 — Phase 1 start (Opus)
- Owner supplied the corpus in `tests/corpus/` (gitignored): CN B, DE U1, KR B1, US B2, WO A1, plus two full EPO file-wrapper downloads (EP17830981, EP19193791; 28 PDFs + toc.xml).
- Survey: every file except CN is image-only (300 dpi bilevel, no fonts or text). CN is born-digital (SimSun vector text), which gives free ground truth for zh-Hans.
- Stripping tools: Ghostscript `-sDEVICE=pdfimage8 -r300` rasterizes a born-digital PDF into an image-only copy (`tests/derived/`, gitignored); `-dFILTERTEXT` removes invisible OCR layers. No new tools needed.
- New ADR-0015 (born-digital: no OCR, extract text) and ADR-0016 (file-wrapper docs: generic OCR).
- First layout catalogue in `docs/LAYOUTS.md`: us-grant, de-u-b, kr-b, wo-a1, cn-b, plus file-wrapper types. Findings: hanging paragraph-number columns (KR/WO) risk false 2-column detection; WO uses `[48]` without leading zeros; US scan has non-square pixels; US gutter line numbers sit tight against the left column.
