# Progress

**Current phase:** 1 — Corpus & benchmark (Opus)
**Next step:** Owner checks the spike PDFs in Acrobat, Edge and Preview (text selectable and searchable, incl. ko/zh) and runs the Windows bundle from a non-admin account. Then start Phase 2 (core pipeline, single-column English): add the deps per ADR-0023, cache the Tesseract build in CI, ship the VC++ runtime DLLs app-local. In parallel: error analysis for the post-correction proposal.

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

### 2026-11-26 — Engine strategy, language detection (Opus)
- Owner prefers the **hybrid** (Tesseract for en/de/fr, PaddleOCR for zh/ja, plus the Korean model for ko), on condition that the Tesseract `tessdata_best` models are benchmarked first. Downloaded eng/deu/fra/kor best models (Apache-2.0) to `tests/models/tessdata_best/`. `scripts/bench_round2.sh` gained the `tessbest` engine and an `ENGINES` override. Run in progress.
- Round 2b result: best = standard on en (0.9933 both), better on de (0.990 vs 0.988, paragraph numbers 1.000 vs 0.980), 2.3× CPU. ADR-0004 accepted: Tesseract (eng standard, deu/fra best) + PaddleOCR (v6 for zh/ja, Korean v5 for ko). Found and fixed a scoring bug (stale unpadded reference files).
- Language-detection test on front pages and body pages. Latin strings on page 1 give the office (decisive for national publications, not for WO/EP). Tesseract OSD on page 1 is wrong for bilingual WO front pages (answers "Latin" for ko/ja); on body page 4 it was correct for all 6 documents (ko ×2, ja, zh, Latin ×2). Recorded as **ADR-0021** (supersedes ADR-0013), with the owner requirement that every language heuristic lives in one module (`src/pipeline/lang.rs`) as pure functions.
- Open: owner's post-correction proposal (dictionary/heuristics or embedded ML/LLM, learning from user feedback, patent domain). Error analysis comes first.
- ADR-0009 confirmed by the owner.
- **Packaging spike** (`spikes/packaging`, throwaway; workflow `spike-packaging.yml`): pdfium render → Tesseract (tesseract-rs, static from-source build) or PaddleOCR (oar-ocr, static ONNX Runtime) → invisible glyphless-font text layer with lopdf. Green on Windows and macOS CI, run from a portable folder; Windows output verified (en/ko/zh text extracts correctly). On macOS also verified on corpus pages (en, ko, zh, ja): pixel-identical rendering, correct extraction. Found: Windows needs the VC++ runtime DLLs (ship app-local); PP-OCRv6 tiny has no kana (ja → medium); v6 medium dropped `[0006]` brackets. Recorded as ADR-0023; ADR-0012 accepted. Local from-source build needs `cmake` (not installed; the spike links Homebrew Tesseract via the `system-tesseract` feature).
- **License audit** (ADR-0022): 421 crates + native parts all permissive; MIT feasible; releases need a THIRD-PARTY-NOTICES file.
- Owner supplied the second sample batch. Scans moved to `tests/corpus/`: US_20100282467_A1 (US A1, scan with an old invisible OCR layer), FR_3147484_A1, TW_I611548_B (EPO copy) and TW_I611548_B_tipo (TIPO copy, same scan). Born-digital ones moved to `tests/corpus/gt/`: EP3614251A1/B1 (= EP19193791), JP2024177045A, with 300-dpi raster copies in `tests/derived/*.image.pdf`. Layouts catalogued in LAYOUTS.md (us-app, ep-a-b, fr-a, jp-a, tw-b). New finding: JP paragraph numbers use `【0001】` and JP line numbers sit in the right margin.

