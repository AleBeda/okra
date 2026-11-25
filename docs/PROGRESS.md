# Progress

**Current phase:** 1 — Corpus & benchmark (Opus)
**Next step:** Owner decides the engine strategy from `docs/BENCHMARK.md` round 2 (hybrid Tesseract for Latin + Paddle for CJK, or Paddle only). Then build the evaluation harness and the Tesseract vs PaddleOCR benchmark.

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
- ADR-0020: rotate landscape drawing sheets permanently in the output (owner idea).
- Owner decisions: ADR-0017 (page markers), ADR-0018 (light OCR on drawings), ADR-0019 (paragraph numbers as printed). Owner approved `brew install tesseract-lang` and downloading the Paddle models to `tests/models/`.
- Added `src/eval.rs` (CER, bag P/R/F1, paragraph-number extraction) and `examples/ocr_eval.rs`. Installed `tesseract-lang` and `oar-ocr-cli`; models in `tests/models/` (gitignored, ~170 MB).
- Benchmark round 1 (`docs/BENCHMARK.md`): Paddle >= Tesseract on en, better on de/zh/ja, about equal on ko (needs the Korean model). Preliminary recommendation: PaddleOCR via oar-ocr.
- Tried Google Patents for English ground truth: blocked automated requests (not worked around).
- Owner added references in `tests/corpus/gt/`: born-digital DE and KR (page-aligned with the corpus scans), USPTO text-view HTML for US9977536B2. The two new USPTO PDFs turned out to be image-only.
- Benchmark round 2 (`scripts/bench_round2.sh`, `docs/BENCHMARK.md`): en/de Tesseract ≈ Paddle (Tesseract slightly ahead, ~20× cheaper than Paddle medium); ko Paddle Korean v5 far ahead (Tesseract drops text blocks); zh/ja Paddle. `src/eval.rs` gained `dehyphenate` and `fold_quotes`.
