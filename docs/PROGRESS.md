# Progress

**Current phase:** 1 — Corpus & benchmark (Opus)
**Next step:** Owner puts sample PDFs in `tests/corpus/`. Then catalogue their layouts in `docs/LAYOUTS.md` and start the evaluation harness + Tesseract vs PaddleOCR benchmark.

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
- Sample PDFs (owner to provide before Phase 1).
- Check whether any samples contain *visible* vector text (born-digital). "Always re-OCR" could then duplicate text. See ADR-0002.
- License audit: oxidize-pdf (possibly AGPL), kreuzberg, pdf-inspector, oar-ocr and model weights.
- Confirm the assumption that CLI overrides apply only to the session (ADR-0009).

## Log
### 2026-11-25 — Phase 0 (Opus)
- Interviewed the owner. Decisions recorded in PLAN.md and DECISIONS.md.
- Ran `cargo init` (edition 2024, v0.1.0). `build.rs` embeds the build time. `ocrauto --version` prints `0.1.0 (built …)`.
- Added docs, MIT LICENSE (provisional pending the audit) and a GitHub Actions CI matrix (macOS, Windows).
- Pushed to github.com/AleBeda/ocrauto.
