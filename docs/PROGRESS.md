# Progress

**Current phase:** 8 — Packaging (done: 0.2.0 released); Phase 9 next; Phase 4 leftovers open
**Next step:** (1) Owner: try the 0.2.0 Windows zip on Windows 11 (clean machine: VC++ DLLs app-local) and the TUI on both, report what to change. (2) Phase 9 (hardening). Phase 4 leftovers: vertical text, zh tiny vs medium, TW check. Carried over: header/footer re-OCR for single-digit page numbers; drawing light OCR and rotation (ADR-0018/0020).

## Phase checklist
- [x] 0. Scaffold (repo, docs, CI, version/build-time)
- [x] 1. Corpus & benchmark (fr reference and ja/zh-Hant exact references still open)
- [x] 2. Core pipeline v1 (PDF metadata marker moved to Phase 5)
- [x] 3. Layout engine (templates deferred, ADR-0027; ko/ja/zh scan layouts carried to Phase 4)
- [ ] 4. Languages
- [x] 5. File ops & dedup
- [x] 6. Watcher & scheduler
- [x] 7. TUI, settings, CLI
- [x] 8. Packaging
- [ ] 9. Hardening

## Open items
- **Owner's heuristic ideas (2026-11-28): implemented** (ADR-0046): hyphen compounds by their halves, symbol series repair, formula tags. Open: LaTeX for simple formulas or from born-digital/PDF-A structure; test formula tagging on the NPL papers when they arrive (only one formula-bearing document in the eval sets).
- **Non-patent literature (owner, 2026-11-27):** scientific papers (EPO `XP…`) first: design draft in `docs/NPL.md` (paper detection, patent steps off, tags `[[abstract]]`, `[[section 3.2]]`, `[[references]]`, `[[code]]…[[end code]]`, figure captions, photos left alone); waiting for the owner's examples and answers to its open questions.
- **Dithered pages in the log:** the log notes edrex files (ADR-0040); it could also say how many pages were treated as dithered (ADR-0038).
- **Verify on Windows (ADR-0040):** the Leptonica flood is gone and the bundle is optimised; needs a CI build (owner out of Actions credits since 2026-11-27: don't push until the owner says so).
- **Thin clean type (ADR-0038 follow-up):** dilation also helped the clean EP raster copy (word F1 +0.011) but hurt the US scan slightly; try a milder or stroke-width-based thickening.
- **Overlay pages lose Tesseract's paragraph grouping** (lines regrouped by position): a line ending a sentence inside a paragraph starts a new one (`[0003] …images.` / `Captured images…`). Possible fix: keep the scan's Tesseract blocks and insert the overlay lines into them.
- **edrex leftovers (ADR-0037):** (a) drawing sheets keep their edrex header; (b) check the long file EP25168970 end to end (page labels at the end were taken from the drawing sheets' `47/48 - 48/48`).
- **`log,(` for `log₂(` (us_a, ADR-0033):** subscript 2 read as a comma (7× in US5913228); not repaired, a guess could be wrong elsewhere.
- **Korean line joins (ADR-0032):** Korean lines are joined without a space, which glues two words when the line breaks between words (`순서도` + `도 6은` → `순서도도 6은`); Korean breaks lines both inside and between words. Needs evidence beyond the text (e.g. line fill, a dictionary); low priority.
- **Nice to have (owner, 2026-11-26):** Edge highlights in the text layer are still slightly off after the word/space fix (Acrobat perfect). Likely Edge's own highlight geometry (pdfium boxes match within 0.03 pt); try font metrics (Ascent/Descent, baseline position) with the owner checking in Edge, keeping Acrobat perfect. Tools: `examples/layer_check.rs`, `tests/data/viewer-check.pdf`.
- **Re-check the need for layout templates and a classifier** (ADR-0027 defers them; owner asked not to forget): after the PaddleOCR layouts (Phase 4) and again with the regression corpus (Phase 9). Trigger: any layout where the generic rules miss the gates.

## Log
### 2026-11-25 — Phase 0 (Opus)
- Interviewed the owner. Decisions recorded in PLAN.md and DECISIONS.md.
- Ran `cargo init` (edition 2024, v0.1.0). `build.rs` embeds the build time. `okra --version` prints `0.1.0 (built …)`.
- Added docs, MIT LICENSE (provisional pending the audit) and a GitHub Actions CI matrix (macOS, Windows).
- Pushed to github.com/AleBeda/okra.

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

### 2026-11-26 — Phase 2 start: core pipeline (Opus)
- Owner: viewer check passed in Preview (text selectable and searchable); Windows viewers not tried yet. The spike's text order was wrong (columns merged, paragraph numbers lumped), as expected: it had no reading order.
- `cmake` installed by the owner; tesseract-rs now builds Tesseract from source locally too.
- New modules: `pipeline::raster` (pdfium render at 300 dpi, grayscale, square pixels; visible-text check that looks into form XObjects; text extraction), `pipeline::ocr` (`OcrEngine` trait, `PageText` = paragraphs → lines → words; Tesseract engine via tesseract-rs, parsing TSV), `pipeline::pdfwrite` (strip Tr 3 text from old OCR, glyphless Type0 layer written in reading order with trailing spaces between words; CropBox/MediaBox inheritance, /Rotate via one display→user matrix), `pipeline::txt` (`[page N]` markers + form feeds, one line per paragraph, dehyphenated). CLI `okra process FILE [-o OUT] [-l LANG] [--tessdata DIR]`. `scripts/fetch-runtime.sh` puts pdfium + tessdata next to the dev binaries.
- Bugs found and fixed: Tesseract's library defaults to PSM_SINGLE_BLOCK (merged columns, CER 0.70); now PSM_AUTO like the CLI. Born-digital CN text sits in a form XObject, so the visible-text check now recurses into forms.
- Verified: US B2 (55 pp, 81 s on one core), body pages vs USPTO text word F1 **0.991**, CER 0.8% (matches the benchmark). EP A1 raster copy vs its born-digital text: F1 0.919 (gutter line numbers and 2-column handling are Phase 3). FR, US A1 run fine; the US A1's old OCR layer is replaced, not doubled. Rendering pixel-identical on all checked pages. CN/JP/EP born-digital: 0 pages OCR'd, text extracted. Unit tests (rotation matrix corners, Tr 3 stripping with q/Q, layer order, TSV grouping, txt format) + an end-to-end test on the committed synthetic `tests/data/sample.pdf`.
- CI: caches the tesseract-rs build, runs `fetch-runtime.sh` before the tests, `actions/checkout@v5` (Node 20 warning).
- Open: born-digital pages that also contain drawings as images get no OCR for the image part (ADR-0015 as written); the pdf marker (Phase 5); deskew.


### 2026-11-26 — Rename to okra; Markdown output (Opus)
- Renamed `ocrauto` → `okra` in the crate, binary, env var (`OKRA_BUILD_TIME`), font resource, code and all docs (ADR-0025). Git history unchanged. Pending: the owner renames the GitHub repo and the folder; then `git remote set-url origin https://github.com/AleBeda/okra.git`. Claude Code keeps per-project memory under `~/.claude/projects/<folder path>`; after the folder rename move `-Users-alexb-Documents-Rust-ocrauto` to the new path name to keep it.
- New `pipeline::md` and CLI options `--text txt,md|none` and `--md-name md|md.txt|_md.txt` (ADR-0024; ADR-0006 addendum). Saved settings/TUI controls in Phase 7.
- Verified: fmt, clippy, all tests; unit tests for Markdown escaping and the three file names; the end-to-end test now writes both outputs (`_md.txt`) and checks them.

### 2026-11-26 — Repo/folder renamed; deskew measured, Phase 2 closed (Opus)
- Owner renamed the GitHub repo and the folder to `okra`. `git remote` now points at https://github.com/AleBeda/okra.git; fetch works; CI green on the rename commit. Claude Code memory is already at the new project path.
- Deskew: measured skew on the corpus before writing any code (hOCR baseline slopes; method checked with a synthetic 2° rotation). All text pages ≤0.4°; Tesseract stays at word F1 ≥0.992 up to 2° of skew. No image deskew; the layout engine will be skew-aware instead (ADR-0026). Phase 2 is complete; the PDF metadata marker belongs to Phase 5.
- No code changes this session.

### 2026-11-26 — Phase 3: layout analysis, Latin layouts (Opus)
- Approach (ADR-0027, owner to confirm): post-OCR analysis of Tesseract word boxes, generic heuristics, no templates yet. New `pipeline::layout` (linenum, margins, pages, paragraphs, paranum: pure functions, evidence returned), wired into `pipeline::process`; `txt`/`md` render `PageLayout`; the PDF layer gets body text first, removed lines after.
- Eval harness: `examples/ocr_dump.rs` caches Tesseract TSV per page (`tests/derived/ocrcache/`, gitignored); `examples/layout_eval.rs` + `scripts/layout_eval.sh` score against clean references with gates; `examples/layout_blocks.rs` for debugging. New metrics in `eval.rs`: word n-gram F1, line-number leakage, paragraph-number placement, `levenshtein`.
- Results (BENCHMARK.md): line-number leakage 274/282/181 → 0/0/1 (EP A1/EP B1/US B2); paragraph numbers at paragraph start 277 → 341/341 (EP A1); para recall 1.000 on EP; US B2 word F1 0.991 → 0.997. Bugs found on the way: the footer page number joined the gutter band and broke it; then it was swallowed as a line number; US column numbers were missed (gap threshold); continuation joins fired on single-column pages; front-page INID fields were joined.
- Checked by reading: joins on FR, US A1, DE, file-wrapper DESC; page numbering offsets: EP/DE/JP 0, WO/FR −1, US A1 −16, US B2 none (column markers). End-to-end `okra process` on EP A1 raster (90 s) and US B2 (82 s): `.txt`/`.md` as expected, text layer intact.
- Not done: born-digital pages through the layout; templates/classifier (deferred by ADR-0027); single-digit page numbers are only filled by offset; KR/WO/JP need PaddleOCR (Tesseract output fragmented); drawing-page light OCR (ADR-0018).

### 2026-11-26 — ADR-0027 owner decisions (Opus)
- Owner confirmed: no templates/classifier yet (reminder added to Open items and PLAN Phase 9), running headers/footers dropped, paragraph-number repair.
- Column markers now stay inside a paragraph that runs over the column break (`… server 310, a [col. 14] mobile terminal …`; after the rejoined word when a hyphen splits it), so LLMs can count lines from the marker. Own line only before a paragraph that starts a column.
- Unnumbered pages at the start of a numbered document are `[cover page k]` (Markdown `## Cover page k`) instead of repeating physical numbers: US A1 cover pages 1–16, then page 1; WO/FR cover page 1. `layout::pages::PageNumber` (Printed/Cover).
- Verified: fmt, clippy, tests (new: inline markers, hyphen case, cover pages); `scripts/layout_eval.sh` gates unchanged and green.
- Owner: column markers on every two-column layout with printed column numbers, also when the page has a page number. Now on EP A1/B1 (26/27 and 27/28 body pages; the misses are last pages) and US B2 (22/22). One detected number is enough (the other inferred); only on columnar pages; missing numbers filled from the page progression (`pages::fill_columns`). DE U1 and US A1 print no column numbers, so none. The EP A1 eval range is now 2–27 (p28 is a drawing sheet); gates green.

### 2026-11-26 — Born-digital pages through the layout; Phase 3 closed (Opus)
- `raster::glyphs` (pdfium characters with boxes in the 300-dpi pixel grid via `points_to_pixels`; invisible text skipped) and `layout::digital` (characters → words → lines → blocks in content order, pure). `pipeline::process` lays out born-digital pages like OCR'd ones (`Page::Digital`), includes them in `reconcile` (page numbers, paragraph repair), writes no layer. `PageContent::Ocr` renamed `Layout`. ADR-0015 addendum.
- Found on the way: pdfium reports line-end hyphens as U+0002 (hyphen flag) → mapped to `-` (word F1 0.964 → 0.9995 on EP A1); born-digital line boxes include the line spacing, so interline gaps are ≤ 0 and the header gap threshold fell back to a full line height (DE headers missed) → median of all gaps, clamped at 0; text-page test counted words, so CJK pages were skipped → counts characters; CJK justification gaps and line breaks produced spaces → no word break / no space between two CJK characters; JP `【…】` headings ran into the previous paragraph → start a paragraph. `eval::dehyphenate` keeps a real hyphen before an uppercase letter (`Broadcast-Terrestrial`, `Wi-Fi`). A file with no OCR'd page was re-saved by lopdf (pre-existing) → now copied unchanged (verified byte-identical on EP A1).
- Gates (`scripts/layout_eval.sh`) now 7 sets incl. born-digital EP A1/B1, DE U1: 0.9995 / 0.9993 / 0.997 word F1, all paragraph numbers at paragraph start. CN/JP checked by reading. End-to-end `okra process` on EP A1, CN, JP born-digital: 0.1–0.2 s per document.
- Debug tools: `examples/pdf_chars.rs` (pdfium's special characters), `ocr_dump --digital`.
- Phase 3 closed: all PLAN items done or deferred by decision (templates: ADR-0027, reminder in Open items). Carried to Phase 4: ko/ja/zh scan layouts (need PaddleOCR boxes).

### 2026-11-26 — Phase 4: language detection and PaddleOCR (Opus)
- `pipeline/lang.rs` (ADR-0021, pure functions with evidence; fixtures from real front pages), `pipeline::detect_language` gathers the inputs (file name; page-1 English OCR or extracted text; OSD or text script of page 4; text sample for whatlang), `pipeline::engines` (engine per language on first use, Tesseract OSD at 150 dpi). CLI `-l auto` default, `--models`. New dependencies: oar-ocr (in the ADR-0022 audit), whatlang (MIT).
- Corpus check (`examples/lang_detect.rs`): 59/59 PDFs correct after fixing three things found on the way: page-1 office cues mislead in file-wrapper docs (now a hint only), OSD is noise at 300 dpi and says "Korean" not "Hangul" at 150 dpi, page 1 must keep the document language (bilingual front pages). ADR-0021 addendum.
- `ocr::paddle` with per-character boxes → words by the born-digital rules; `layout::order` (baseline merging, column order, blocks) for engines without reading order (ADR-0028). `ocr_dump --paddle`.
- Layout fixes found on CJK: header lines must also be short or sparse (Korean body lines full of reference numerals passed the digit rule); header/footer candidates confirmed by repetition across pages, one-offs restored to the body (`margins::repeated`; restored lines across the corpus are front-page titles and paragraph ends, all correct); recurring line-number columns applied to pages with too few numbers for a band (`linenum::recurring`, JP); Hangul gaps are word breaks (Han/kana gaps aren't). Eval: `--cjk` character scoring, `eval::fold_width`.
- Gates: 12 sets, all green, incl. KR scan 0.995, CN raster 0.995, JP raster 0.963 (char F1), CN/JP born-digital ≥0.9999. End-to-end `okra process` on the Korean WO (auto): kor from the page-4 script, 20 drawing/search-report pages switched to eng, 74 s for 71 pages.
- Open: Korean word spacing from Paddle (char content right, spaces often missing); vertical text; zh tiny vs medium; TW without reference.

### 2026-11-26 — Phase 5: in-place processing, backup, dedup (Opus, medium effort; state DB by a low-effort subagent)
- `fsops.rs`: backup clone (macOS clonefile + times; Windows CopyFileW + times via FILE_WRITE_ATTRIBUTES), atomic replace keeping creation time and permissions (read-only handled on Windows), rename retry while a viewer blocks it, stability check, backup/temp naming. `state.rs` (written by a subagent from a precise spec, reviewed): SQLite by BLAKE3 hash, done/failed/dismissed, attempts, log. `pdfwrite`: `/OkraVersion` marker and `has_marker`. `job.rs`: the in-place sequence (ADR-0029). CLI: `okra process FILE...` in place by default, `--state`; `--output` for one separate file. `MdName` moved to `pipeline::md`. Tesseract diagnostics silenced (`debug_file`).
- Verified on macOS: unit tests (clone keeps content, times incl. creation, read-only; replace keeps creation time and permissions, read-only too; numbered backups; stability), end-to-end `tests/inplace.rs` (scan replaced with backup and marker, no temp files left; second run, renamed copy and fresh DB all skipped; corrupt file fails twice, untouched, then skipped; born-digital byte-identical, text only). Real run on a read-only copy of the FR scan: birth time and mode kept on both files. A Windows-only test (viewer holding the file without delete sharing) runs in CI.
- Not preserved on the replaced file (documented in ADR-0029): Windows hidden/system attributes, explicit ACLs, alternate data streams (mark of the web); macOS xattrs. The backup keeps them.
- Owner: keep all backups (numbered names confirmed); keep/clone all attributes. Done: Windows replace via `ReplaceFileW` (creation time, DACL, attributes, named streams), backup DACL copy; macOS ACL (`copyfile`) and byte-exact xattr copy (copyfile rewrote `com.apple.quarantine`; clonefile dropped the ACL; both found by the new tests). Tests: macOS xattr + ACL, Windows hidden + Zone.Identifier stream + explicit ACE (icacls), on backup and replace.

### 2026-11-26 — Phase 6: watcher and scheduler (Opus, medium; watcher by a low-effort subagent)
- Owner decisions on Phase 5: keep all backups; keep all attributes. Implemented (Windows `ReplaceFileW` + DACL copy; macOS ACL + byte-exact xattrs); Windows CI green after fixing FFI pointer types; `fsops.rs` is now type-checked locally for `x86_64-pc-windows-msvc` with `rustc --emit=metadata`.
- Design ADR-0030; render thread (`pipeline::render`), pipeline stages, `job` split, `watch`, `sched`, CLI `watch`/`process --cores`. Paddle gets one ONNX Runtime thread per worker (`Engines::threads`).
- Verified: scheduler priority/drop/clear integration tests (`tests/scheduler.rs`, real OCR); watcher unit tests; headless `okra watch A B --cores 2`: a priority-1 file dropped while a 21-page priority-2 file ran finished first; okra's own replacement is re-queued by the watcher and skipped as output. US B2: 87 s → 11 s on 14 cores, text identical to the sequential run.
- Found: OSD calls drawing sheets "Japanese" (0.18–0.25), which switched a US drawing sheet to the Japanese engine; switching to CJK now needs confidence ≥ 0.5 (ADR-0021 addendum).

### 2026-11-26 — Phase 7: TUI and settings (Opus, low effort)
- `config.rs` (TOML settings, config dir, defaults for missing keys), `tui.rs` (ratatui: header with LONG_VERSION/state/cores/ETA, directories, per-file gauges, global gauge, log from the state DB, settings line, keys per ADR-0031), plain `okra` starts it with session overrides; UI changes saved field by field. Scheduler: `rerank`, `set_options`, `log`/`clear_log`; `fsops::clean_temps`; `State::clear_log`.
- Verified: unit tests (settings round trip and partial file; screen render on ratatui's TestBackend shows version, directories, queue gauge label, log, ETA; global progress; overrides not carried to the saved file; stale temp cleanup). Smoke run under a pseudo-terminal: watched directory processed, `q` quits. Not verified interactively (no real terminal here): owner to try.
- Known: `+`/`-` while paused resumes (cap reapplied).
- Windows CI found two Render services in one test process (pdfium binds once per process): `Render::start` now returns one shared service per process.

### 2026-11-26 — Windows viewer check; text layer word boxes (Opus)
- Owner on Windows 11: spike bundle runs, output byte-identical to CI; Acrobat Pro perfect (render, select, copy, search); Edge: highlight slightly low, search highlight short on the right. CJK "not carried over" was the English sample page read by the CJK engines (no CJK text in it); CJK extraction to check with a real Korean output.
- `examples/layer_check.rs` measures the layer as pdfium sees it (Edge's engine family): right edges were 0.3–0.9 pt short (worst 7 pt) because a word and its trailing space were scaled together. Fix in `pdfwrite`: word letters scaled to the word box, the space to the gap; now within 0.03 pt on all edges against the word and line boxes. Vertical already exact in pdfium, so Edge's remaining offset is its own drawing. `tests/data/viewer-check.pdf` (synthetic sample) for the owner's recheck.
- Owner recheck: Acrobat still perfect, Edge still slightly off. Deferred as nice to have (Open items).


### 2026-11-26 — Markdown column markers made uniform (Opus)
- Owner bug (`other/US5913228_pr2.pdf`): in Markdown, columns starting a paragraph were `### Column N` headings, columns starting mid-paragraph (2, 6, 10, 12, 14) inline `[col. N]`. Markdown now writes every column marker inline as `[col. N]` (before a paragraph: at the start of its first line), keeping markers inside paragraphs for line counts (ADR-0027 detail updated). Verified on the sample: all 14 columns in the same form.
- Owner discussion on page vs column breaks, decided as ADR-0032 (full reasoning, prior art and rejected alternatives recorded there): page and column breaks are both inline milestone markers `[[page N]]` / `[[cover page N]]` / `[[col. N]]` (in backticks in Markdown), paragraphs and split words (hyphen or CJK) run on across page breaks too (`paragraphs::continues_page`, only between text pages, one-line blocks no evidence), no form feeds or headings, and a `<!-- … -->` declaration line at the top of both files. Eval references are now joined without blank lines between pages; all 12 gates pass with equal or better scores; page joins inspected on EP, DE, KR, CN, JP sets and US5913228 (drawing sheets excluded after a first wrong join).
- Owner added `tests/corpus/us/US5913228.pdf` (image only) and the same with the USPTO's OCR layer (published, not confidential). New gated eval set `us_a` (pages 11–17) with the USPTO layer as reference: columns cropped separately (the layer interleaves them), `--fold-case` (USPTO reads initial s as S). Word F1 0.975, 4-gram 0.903, no leaked line numbers; okra's own residual errors ~0.4% of words, listed in BENCHMARK.md and as open item.
- Owner approved fixes 1 and 2 (ADR-0033, `pipeline::fixups`): a line-end hyphen is kept when the document writes the hyphenated form inside a line more often than the joined one (US5913228: `discontiguously-arranged` 23×, `prior-art` 10×, none glued; EP: `knockknock` stays, `pre-set`, `two-dimensional`, `broadcast-handheld` now right); OCR repairs `¢)` → `c)` and `™` closing a “-quote → `”` (US5913228: 4/4 and 3/3). Eval references get the same hyphen evidence; epd_b1 4-gram gate 0.993 → 0.992 because `pdftotext` glues line-end compounds in the reference (checked word by word). All 13 gates pass.
- Owner request: clearing the processed-files table (ADR-0034): `okra forget FILE...|--all`, TUI `F` (confirm, then the watcher re-hands all files). Converted files stay skipped by their marker; failed/dismissed ones are retried. Tested (unit tests for state and watcher; CLI end to end). Owner question on mouse-draggable pane dividers: ratatui has none built in; the owner chose a keyboard resize mode instead.
- TUI resize mode (owner's design, ADR-0031 addendum): `r`, arrows move the vertical and horizontal dividers, Esc leaves; saved as `split` / `log_height`. Unit-tested (limits, layout on a test terminal); the owner still has to try the TUI interactively.
- TUI scrolling (owner approved the proposal; ADR-0031 addendum): Tab cycles Directories → Queue → Log → Settings; ↑/↓, PgUp/PgDn, Home/End scroll the focused pane; scrollbar and visible range in the title when the content doesn't fit; a scrolled log keeps its entries in view as new ones arrive. Unit-tested (keys, log anchoring, rendered screen). Help line cut on narrow terminals: fixed in the next entry.
- TUI help line (owner): shortened, wrapped to max 2 lines between items, ` · …` when more is hidden (`tui::fit`, unit-tested); footer now 4 rows. Fits in 2 lines at 80 columns.

### 2026-11-26 — Phase 8: packaging (Opus)
- `scripts/bundle.sh` builds the portable bundle (ADR-0035): okra, pdfium, tessdata (eng, deu, fra, osd), PaddleOCR models, VC++ runtime DLLs on Windows, README.txt, LICENSE.txt, THIRD-PARTY-NOTICES.txt (cargo-about for 337 crates + native license texts in `packaging/licenses/`); downloads checked against `packaging/runtime.sha256`. Zips: macOS arm64 160 MB, Windows x64 145 MB.
- `.github/workflows/release.yml`: on tag `vX.Y.Z` builds, smoke-tests from the unpacked zip (English text checked, Korean via Paddle) and publishes the release with the CHANGELOG section; by hand it builds artifacts only. Test run 45892044970 green on both (first run failed: CRLF checkout of the checksum list on Windows; fixed, `.gitattributes`). Windows dependencies: system DLLs, UCRT, DirectML/d3d12 (System32), and the four VC++ DLLs shipped.
- Actions moved to Node.js 24 versions (cache v6, upload-artifact v7, download-artifact v8) after the owner noticed the deprecation warnings.
- macOS Intel (universal binary): `ort-sys` has no prebuilt ONNX Runtime for `x86_64-apple-darwin`. Options: (a) Apple Silicon only (macOS 26 is the last release for Intel Macs); (b) Intel build without Chinese/Japanese/Korean (Tesseract only); (c) ONNX Runtime loaded dynamically from Microsoft's universal2 dylib (changes ADR-0023's static linking; Intel untestable on our machines except a CI Intel runner). Owner to decide.
- Not signed or notarized (README.txt explains the macOS quarantine and SmartScreen).
- Owner decisions: Apple Silicon only (ADR-0035); release 0.2.0 now. Version bumped to 0.2.0, CHANGELOG section `[0.2.0] — 2026-11-26`, tag `v0.2.0` pushed.

### 2026-11-26 — TUI help and settings (Opus)
- Owner feedback on the TUI (ADR-0036): keys highlighted (bold cyan); settings in their own pane with keys and values, setting keys global, Settings out of the Tab cycle; `?`/F1 help overlay (scrollable) with overview, keys, commands, notes from `src/help.rs`, which also feeds `okra --help` (long form) — commands got one-line summaries, all options descriptions. Unit-tested (settings pane text, key styling, overlay content and scrolling, guide covers every key). Owner to try interactively.

### 2026-11-27 — EP "edrex" files (Opus)
- Owner report: edrex pages (page-size scan + text header) were taken for born-digital, nothing OCR'd. ADR-0037: page kinds Digital / Scan / Overlay (image ≥ 80% of the page + visible text); overlay pages OCR'd from a render without text and marks, merged by position with the PDF's own text (header, edits); edit marks (`#c0c0f0` bars and crosses) left out of text and layer.
- Verified on the edited pages the owner named (EP24727998 p. 1, 35–37, 39–40; EP24819479 p. 1–3, 8–10, 12, 32–37): edits land in the right place in the sentence (e.g. EP24819479 [0060] with four edits, claims 12–13), no marks in the text, okra's layer has only OCR'd words. Layout fixes along the way (header similarity, page furniture, continuations on double-spaced and edited pages, reference numerals) with all 13 gates unchanged or better. `process -o` now parallel.
- Debug tools: `examples/page_kinds.rs` (text chars and image share per page), `page_objects.rs` (objects with bounds and colours), `scan_image.rs` (the scan-only render), `page_layout.rs` (one page through the pipeline: blocks and flags).
- Owner: keep the edit marks visible but not selectable and out of all text. Bars were already paths; the `✗` glyphs are now removed from the page content and redrawn as two lines in the same colour (ADR-0037). Checked on EP24819479's edited pages: no `✗` in the output text, renders identical outside the cross boxes. Dithering: investigation plan in `docs/DITHERING.md`.

### 2026-11-27 — Dithered scans (Opus)
- Owner supplied `tests/corpus/dither/` (EP24727998: WO A1 pamphlet and edrex clean copy, both dithered; description from Espacenet as Word). Benchmark `examples/dither_eval.rs` of 9 preprocessing methods; winner: 3×3 dilation on pages detected as dithered (ADR-0038): word F1 0.869 → 0.965, 4-gram 0.612 → 0.931, paragraph numbers 5% → 100%, ~60–90 ms/page; clean scans unchanged. In the pipeline and in `ocr_dump`; gated set `dith_a1` (14 gates pass). EP24727998 edrex page 1 now reads `[0001]`, `example`, `electronic`, `stored in memory` correctly (`prionty` remains). Also: full open lines run on into capitalised words directly below.
- Owner: release 0.3.0 (TUI help/settings, edrex overlay pages and marks, dithered scans, parallel `process -o`). Version bumped, tag `v0.3.0` pushed.

### 2026-11-27 — Directory patterns, completion, core cap; release 0.4.0 (Opus)
- Owner request (ADR-0039): cores capped at the machine's; add-directory prompt with Tab completion and match list; `~` for home also on Windows; `/` on Windows; wildcard entries (`foo*`, `foo/*`, `foo/*/*`, `foo/**`) resolved by `dirspec`, ranks shared per entry, re-resolved every 30 s. Unit tests (patterns, completion, home, add-directory checks, core cap); `okra watch` with patterns and `~` checked live. Released as 0.4.0.

### 2026-11-27 — Owner feedback on 0.4.0 (Opus)
- Windows flood "Number of remaining pixels = 0": Leptonica built in Debug configuration via the CI cache (ADR-0040); fixed by a Release profile override for tesseract-rs, a new CI cache key and a silent Leptonica handler. Not verifiable here (macOS builds were already Release); needs CI.
- edrex edits now selected in place in the PDF: overlay pages' own text redrawn as image masks, okra's layer carries the merged text (ADR-0040). Checked with pdftotext and pixel comparison.
- Per-file processing time and time since queued in the log and CLI output; edrex note in the same line.
- Owner is out of GitHub Actions credits: committed locally, not pushed (no CI, no release).

### 2026-11-27 — Drawing sheets, step 1 (Opus)
- Owner: tag drawing sheets, then flowcharts → mermaid (step 2); multimodal model on hold. ADR-0041: drawing sheets recognised (labels, figures, numerals; US sheet header; figure-only lines, also next to sheets), labelled `[[drawing sheet n/m]]` (filled or counted), described by figures, reference-sign legend from the description, numerals and description words. Born-digital drawing sheets now OCR'd. Checked on US5913228, EP3614251 A1 (born-digital), edrex files; gates unchanged. Committed locally (no CI).

### 2026-11-27 — Flowcharts as mermaid, step 2 (Opus)
- ADR-0042: opt-in (`--mermaid`, TUI `g`) flowchart detector in pure Rust (boxes = enclosed white regions, text by majority of white around letters, ids from step numbers, connectors = remaining ink, direction from top contacts, only unambiguous fan-outs/joins). Mermaid block after the sheet line in `.txt`/`.md`. Checked on US5913228 FIG. 8A/8B and EP3614251 A1 FIG. 5/23: boxes and texts good, edges correct but incomplete (merged connector trees skipped). Next steps listed in ADR-0042. Committed locally (no CI).
- Flowcharts (ADR-0042 addendum): benchmark with hand-made references, skeleton connector tracing, crossings, line-end contacts, line-like OCR words kept, connector circles dropped, `%%` uncertainty comment. Arrow recall 0.19 → 0.53, precision 0.47 → 0.62.

### 2026-11-27 — Claims tagged (Opus)
- ADR-0043: `[[claim N]]` markers from runs numbered 1, 2, 3 … after a claims heading or with back-references; paragraphs split at claim numbers after a sentence end. Checked on 7 documents (US, EP A1/B1, edrex, JP, CN, KR): no wrong tags, a few misses on OCR'd CN/KR. Back references: not inline; owner approved the `[[claim tree]]` summary line (added, see ADR-0043 addendum). Committed locally (no CI).
- Claim tree (ADR-0043 addendum): `[[claim tree]] 1 ← 2, 3; …` before each claim set, back references parsed in 6 languages; checked on 7 documents; gates unchanged.
- TUI window size (ADR-0044): requested at start (saved size, else at least 110×34), saved at quit in settings.toml; Windows Terminal ignores the request (README/help hint). Owner to check in Terminal.app/iTerm2. Settings confirmed as editable TOML.
- TUI directory field (ADR-0045): line editor with selection and clipboard (arboard), bracketed paste, unescaping of pasted paths, `e` edit in place, `o` / ^O system folder chooser (osascript / PowerShell). Unit-tested; AppleScript syntax-checked; owner to try the dialog and clipboard interactively (macOS and Windows).
- TUI queue: file names left-aligned over their progress bars (own row drawing; ratatui's Gauge centres its label).
- Claim tree as a mermaid chart behind the mermaid switch (owner, 2026-11-28; ADR-0043 addendum). Checked on edrex EP22917455; gates unchanged.
- 2026-11-28: ADR-0046 — the owner's three heuristics (hyphen compounds, symbol series `pipeline::series`, formula tags `pipeline::formulas`). Unit-tested; eval scores unchanged; series dry run on 20 cached documents (9 repairs, plausible), formulas tag only US5913228's three log₂ lines among the eval sets.
- 2026-11-28: going public agreed but on hold until the NPL work is done (owner's go needed): plan, licence check and content audit in `docs/GO_PUBLIC.md`. Git identity of this repo set to `Alex Bedarida <96376540+AleBeda@users.noreply.github.com>`; the owner's email must never be published.
- 2026-11-28: TUI resize mode moves the vertical divider by one column (setting `split` is now a fractional percent, one decimal; old integer values load). NPL sample list written into `docs/NPL.md` §5.
- 2026-11-29: NPL corpus surveyed (`docs/NPL.md` §7, work plan). ADR-0047: font style on born-digital words, NPL heading tags (`pipeline::sections`), bold lines not furniture, hidden clipped text skipped. All 13 papers tagged correctly; patents unchanged. **Next step:** NPL step 3 — running headers/footers and page numbers of journals (`VOLUME 9, 2021 75189`, `Sensors 2023, 23, 3580 6 of 18`, Springer `6710 Multimed Tools Appl …`), then footnotes (step 4).
