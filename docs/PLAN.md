# okra — Project Plan

## Context
Original requirements: `docs/REQUIREMENTS.md` (the project brief, 2026-11-25). The requirements interview took place on 2026-11-25; its answers are recorded below. This plan is meant to be carried out in phases by Sonnet- or Opus-class LLMs across sessions. Progress lives in `docs/PROGRESS.md`. OCR work starts in Phase 1, after sample PDFs are supplied.

## Decisions from the interview
- Input is **mixed**: some PDFs have a text layer and some don't. **Always re-OCR**: strip any existing invisible text layer (text render mode 3) first. Open item to check against samples: PDFs with *visible* vector text, which would otherwise get duplicate text.
- **OCR only, offline.** Fetching official patent full text is noted as a possible future phase.
- The output replaces `X.pdf` in place as a searchable PDF (original image plus an invisible text layer). The backup is **`X.ORIG.pdf`**, a metadata-identical clone. The monitor must exclude `*.ORIG.pdf`.
- **OCR engine:** the default favours English (about 90% of the corpus). Phase 1 runs a **benchmark** of Tesseract against PaddleOCR (oar-ocr / ONNX) on your samples, then we pick one.
- The monitor scans **top level only**, with no recursion.
- **Samples arrive before Phase 1.** Proposed location: `tests/corpus/` (gitignored if confidential).
- **.txt format:** reading order, columns in sequence, each paragraph starting with its `[0012]` number, a form-feed plus the page number at page breaks, line numbers removed, and hyphens at line ends rejoined. *(2026-11-26: a Markdown output can be written instead of or alongside it, ADR-0024.)*
- **Dedup:** a SQLite state DB keyed by content hash, plus a custom metadata marker written into the output PDF.
- **Failures:** wait until the file size stops changing, retry once, then skip. Log it and leave the original untouched.
- **GitHub repo already exists.** https://github.com/AleBeda/okra (private).

## Challenges and recommendations recorded in docs/DECISIONS.md
1. **Write the .txt from the OCR result, not with `anydoc`.** The pipeline already has reading order, paragraph numbers and page numbers in hand. Re-extracting from the PDF would lose that order. Drop anydoc.
2. **oxidize-pdf and kreuzberg are wrappers, not engines.** The real choice is between Tesseract and PaddleOCR. ocrs handles Latin script only, so it can't cover the CJK documents. Check oxidize-pdf's license, which may be AGPL. Avoid MuPDF (AGPL). Use **pdfium-render** (pdfium is BSD/Apache) for rasterizing and **lopdf** (MIT) to write the text layer. That keeps **MIT** feasible: ONNX Runtime, PaddleOCR models, Tesseract, ratatui and rusqlite all have permissive licenses.
3. **Patent-specific language detection** (refined in ADR-0021): the office from the filename and from Latin strings on page 1, then script detection on a body page (not page 1), then `whatlang` for en/de/fr, with per-page checks. Default en-US. All of it is isolated in `lang.rs`.
4. **Parallelism at page level, not file level.** Pages become the unit of work in one global priority queue ordered by (directory rank, file arrival, page index). Even a single large file in directory 1 can then use every core, and directory 2 gets workers only when directory 1 has no runnable pages. This satisfies the prompt's strict priority rule.
5. **Template-first layout.** There are fewer than 20 layout types. Each gets a TOML template (column boxes, line-number zones, header/footer and page-number zones) selected by a classifier, with a generic fallback: deskew, find the gutter by vertical projection profile, and remove line numbers as small integers aligned in a narrow vertical band, typically multiples of 5.
6. **Clearing the queue** marks pending files as *dismissed* in the DB. Otherwise the next rescan would put them straight back. A dismissed file is picked up again only if its content changes.
7. **CLI overrides last for the session only** and are not written to the saved settings. (Assumption, listed in docs.)
8. **Replacing X.pdf:** write to a temp file in the same directory, then rename atomically over the original. Keep the original's creation time and permissions; mtime becomes now. On Windows, retry if a viewer has the file locked.

## Architecture (single Cargo package: lib + bin)
```
src/
  main.rs            CLI (clap) → TUI
  lib.rs
  config.rs          settings TOML (directories crate), CLI merge
  version.rs         CARGO_PKG_VERSION + build timestamp (build.rs)
  state/             SQLite (rusqlite bundled): files, hashes, status, log
  watch/             notify + periodic rescan, stability check, *.ORIG.pdf exclusion
  sched/             page-level priority queue, worker pool capped at N cores, ETA (EWMA s/page)
  pipeline/
    raster.rs        pdfium-render → page images (300 dpi)
    preprocess.rs    deskew, binarize (image/imageproc)
    layout/          template classifier, gutter detection, line-number removal, reading order
    ocr/             trait OcrEngine { tesseract, paddle } (picked in Phase 1)
    lang.rs          office prefix + body-page script + whatlang; all heuristics isolated here (ADR-0021)
    paranum.rs       [0012] detect/repair (O→0, I/l→1), sequence validation
    pdfwrite.rs      strip old Tr3 text, add invisible text layer (GlyphLess Identity-H font + ToUnicode, works for CJK), metadata marker
    txt.rs
    md.rs            Markdown output (ADR-0024)
  fsops.rs           clone backup: macOS clonefile; Windows copy + std FileTimes set_created/modified + readonly attr
  tui/               ratatui: dirs pane, queue + per-file progress bars, global bar + ETA, log, settings, clear actions, version/build in header
tests/ examples/ docs/ build.rs
```

## Phases (recommended model in brackets)
- **0. Scaffold [Sonnet]:** cargo init (0.1.0), build.rs build timestamp, .gitignore, MIT LICENSE (provisional), README, a project-level CLAUDE.md (how to resume work, conventions), and docs/{PLAN, PROGRESS, DECISIONS, ARCHITECTURE, LAYOUTS}.md, CHANGELOG.md. Git init, push to the existing private repo, and add a GitHub Actions CI matrix for macOS and Windows (fmt, clippy, test). *Done 2026-11-25.*
- **1. Corpus and benchmark [Opus]:** catalogue the sample layouts in LAYOUTS.md, write ground-truth .txt for about 10–20 pages, and build an evaluation harness (CER, paragraph-number accuracy, column-order check, line-number leakage). Benchmark Tesseract against PaddleOCR (EN first, then DE/FR/CJK) and record the result as an ADR. Final license audit.
- **2. Core pipeline v1 [Opus design, Sonnet impl]:** raster → preprocess → OCR → text-layer PDF writer → txt, for single-column English. CLI `okra process FILE`.
- **3. Layout engine [Opus]:** templates, classifier, gutter and two-column handling, line-number removal, paragraph-number repair, page numbers kept. Gated by eval-harness thresholds.
- **4. Languages [Sonnet; Opus for CJK layout]:** language detection, DE/FR/JA/KO/zh-Hans/zh-Hant models, vertical-text check.
- **5. File operations and dedup [Sonnet, Opus review for Windows]:** backup clone with identical times and permissions (tested on both OSes), atomic replace, hash DB plus PDF marker, failure and retry policy.
- **6. Watcher and scheduler [Opus design, Sonnet impl]:** directory-priority page queue, core cap that can change while running, live global ETA that takes new arrivals into account.
- **7. TUI, settings, CLI [Sonnet]:** every UI feature in the prompt, with settings, log and state persisted; includes the text-output settings of ADR-0024.
- **8. Packaging [Sonnet]:** macOS Apple Silicon binary (universal dropped, ADR-0035); Windows portable zip with pdfium.dll, onnxruntime.dll and models, no admin rights. Release workflow, semver tags.
- **9. Hardening [Opus]:** run the regression corpus in CI, check performance, document every layout template. Re-check whether layout templates and a classifier are needed (ADR-0027).
- **10. Clues made for human readers [Opus]** (owner, 2026-12-01): use what a reader sees at a glance. (a) Horizontal rules as hard boundaries (header above the rule, body below, footnotes; nothing joins across one): vector paths in born-digital PDFs, long thin dark runs in scans. (b) First-line indentation and equal indents across claims/paragraphs as paragraph starts (CN/HK claims: the number at the indent, continuation lines further left). (c) Font-size and typeface changes as boundaries in scans. (d) For pages where the rest fails, "ink without words": dilate the ink (run-length smoothing) and cut the page into blocks along white channels (XY-cut); re-read with OCR only the ink blobs where no words were found, keeping plausible tokens and inserting them by position. It would generalise the margin pass (ADR-0071) and the sparse re-read of drawing sheets (ADR-0057). Each step judged on the corpus and the owner's claim counts (`tests/derived/claims.tsv`).

- **12. Chemical structures [Opus]** (owner, 2026-12-01; after the current work, samples in `tests/corpus/chemistry`): structures drawn in patents written as text with a tag, e.g. `` `[[chemical structure (I)]]` `CC(=O)Oc1ccccc1C(=O)O` ``. Owner's choice: **SMILES** for structures, **CXSMILES** (ChemAxon extended SMILES: R groups, attachment points) for Markush structures; an InChIKey may follow a plain structure, computed from the SMILES. Reading from scans (OCSR): candidates MolScribe and DECIMER (MIT; run through ONNX if their models export), not OSRA (GPL). First step: look at the samples (plain molecules or Markush, drawing style, scan quality), try a model, measure before proposing. Formulas in text: subscripts are read again glyph by glyph (`repair/subscripts.rs`, ADR-0077, done 2026-12-01); next: superscripts (`R¹`), `S(O)₂`, optionally PaddleOCR for formula words under a `--chem` option (owner). Structures: no model download for now (owner, 2026-12-01): first understand the cost — a specialised OCSR network (~100–400 MB, ~0.5–1 GB memory while loaded, ~0.3–3 s per structure), opt-in.
- **13. User manual [Sonnet]** (owner, 2026-12-02; **at the first opportunity**): `docs/MANUAL.md`, linked from the README, with screenshots taken on macOS (`docs/manual/*.png`). Public page: the owner reviews it locally before it is pushed. Once it exists, showcase sections link to the manual's anchors where useful (e.g. `--mermaid`) (owner). Outline (owner):
  1. Why okra, which problems it solves.
  2. Installation.
  3. First run with the TUI; anatomy of the screen; Tab navigation.
  4. TUI: watching directories.
  5. TUI: processing files; progress bars.
  6. TUI: what runs in parallel and what runs one after the other (including directory priority).
  7. TUI: number of cores (including fewer than the maximum when the machine is too slow for other work).
  8. TUI: understanding the log.
  9. TUI: advanced directory patterns (`dir/**`, `dir/**/` …).
  10. TUI: `.txt` and `.md` output, the Markdown extension options (when `*.md.txt` is useful).
  11. TUI: Mermaid and the other advanced options.
  12. TUI: clearing the log, forget, and the like.
  13. CLI: the same, much shorter (the concepts are known by then).
  14. Inspecting and editing the settings, log, caches and database.
  15. Giving feedback to the developer.
- **14. `okra compare` [Opus]** (owner, 2026-12-03): measure okra against the text the patent offices offer for older scanned documents (USPTO, EPO/Espacenet, JPO, KIPO, CNIPA), starting from the scan, with no source of truth. `okra compare FIRST SECOND` aligns okra's `.txt`/`.md` with another text (a PDF text layer, plain text, another okra output) so that differences stay local, lists them with page and context, and sums up (`--summary`): paragraph numbers and claims on each side (gaps, doubles, order), page furniture and margin line numbers left in (counted, not compared: they mislead LLMs, owner), agreement, differences by kind. Steps: (1) the command and terminal summary (done 2026-12-03); (2) `--html` summary page with simple charts (agreement along the document, differences by kind, furniture per side) (done 2026-12-03); (3) review page: each difference with both readings and the image snippet, one key per verdict (okra right / other right / both wrong), live tally with error estimates, decisions saved and loaded again to resume (done 2026-12-03); first round (owner); (4) more inputs: office XML (EPO, USPTO, WIPO, OPS full text; done 2026-12-03), Espacenet's text as the owner downloads it, Word (`.docx`, later); (5) `--decisions` read back into the summary (done 2026-12-03); (6) a combined report over several documents: one row per document, pooled totals (done 2026-12-04); (7) okra's errors exported grouped by cause (`--errors`), and decided spots re-checked on later okra versions (verdicts as a growing reference set) (done 2026-12-04); (8) a fixed benchmark list of Espacenet documents run before each release. Runs locally, so the owner can compare semi-confidential documents on another computer.
- **15. Tables on scanned pages [Opus]** (owner, 2026-12-08; before the chemical structures of phase 12, since tables are used everywhere, not just in chemistry). Today only ruled tables of born-digital PDFs become pipe tables (`content/tables.rs`: their borders are exact vector paths); on scanned pages, where most patent tables are, a table comes out as lines of words and an LLM can't tell which value belongs to which column. In this order: (a) **scanned ruled tables**: ruling lines found in the image, the grid built from them, the OCR words assigned to cells; written as Markdown pipe tables (LLMs read them reliably, consistent with the rest of the file; CSV is worse for patents: decimal commas need quoting and the header is easily lost), with an HTML table where cells are merged (a header over several columns), which pipe tables can't express; measured against the EPO's XML of B1 publications, which holds the tables as markup (estimate 2–3 sessions); (b) **unruled tables**, columns aligned by white space only (harder: indented text and lists must not pass for tables; 2+ sessions); (c) **tables in drawings** (often sideways and sparse, rarer).
- **11. Linux [Opus]** (owner, 2026-12-01, next minor release): x86_64 portable `.tar.gz` built on Ubuntu 24.04 (22.04 impossible: ONNX Runtime's prebuilt library needs glibc 2.38, ADR-0095); CI and release matrix; Linux help text and paths; experimental until a user has tried the terminal UI on a desktop; aarch64 on request.

Progress tracking: docs/PROGRESS.md holds a checklist per phase with dated entries and a "next step" line. Every session reads CLAUDE.md, then PROGRESS.md, and updates both before it ends. ADRs go in DECISIONS.md.

## Verification (Phase 0)
- `cargo build && cargo test && cargo clippy -- -D warnings` pass. `cargo run -- --version` prints 0.1.0 and the build date/time.
- `git log` shows the initial commit, it's pushed to the remote, and CI is green on macOS and Windows.
- The docs contain this plan, the interview decisions and the open items (samples, check for visible-text PDFs, oxidize-pdf license).

## Future directions (open-ended, not scheduled)
Ideas the owner wants kept in view; none is in the work queue (PROGRESS "Next step").

- **Other document domains** (owner, 2026-12-01). Could okra serve a different field (legal documents, scientific literature, technical manuals) by swapping the patent rules for another set? Assessment at the time: feasible, not futile. About 15% of the ~20,000 lines are patent-specific (claims and the claim tree, drawing sheets and figure labels, paragraph numbers `[0001]`, gutter line numbers, patent-office hints for the language, register copies, edrex, INID front pages); the rest is general (watching, scheduling, TUI, file handling, rendering, OCR, deskew and orientation, the searchable-PDF writer, layout: columns, headers/footers, paragraphs, reading order, tables, formulas; language by script and statistics; text/Markdown output, flowchart readers, `stitch`). Non-patent literature is already a second "kind" with its own rules (headings, footnotes, code), so the core already serves two domains. The obstacle is coupling, not size: patent rules are called from about a dozen points inside general layout steps (e.g. "a claim label is never page furniture", "a page that starts with a claim does not continue the previous page", hanging claim numbers). The clean way: a **domain profile** interface consulted at those points (is this line a structural label: claim, article, clause, section? which units does the document have? which page conventions: figure sheets, line numbers, paragraph numbers? what does the file name say about language or source? which markers go into the text?), with the patent rules as one implementation and NPL as another. Effort: a moderate refactor guarded by the corpus regression and the owner's claim counts (output must not change); a new domain is then mostly new rules. **Do it only when a concrete second domain and corpus exist**: the hooks it needs decide where the interface goes. Until then keep each new heuristic in its own pure function (memory: isolate tunable heuristics), so the extraction stays mechanical.

- **OCR engine per language, configurable** (owner, 2026-12-01; set aside). A setting in the TOML and the CLI only (not the TUI), e.g. `[ocr.engine] kor = "tesseract"`, replacing the fixed choice (Tesseract for Latin scripts, PaddleOCR for CJK) in the one place that picks the engine. Assessment: the switch itself is easy (about a day with validation and tests); the cost is elsewhere: every selectable pair needs its model in the package (Tesseract CJK traineddata 10–50 MB each, PaddleOCR's Latin model) or an optional download, and the layout code relies on each engine's output shape (PaddleOCR: CJK lines without spaces; Tesseract: CJK characters with spaces), so each pair needs checking on the corpus and the image-copy scores. If it resurfaces: first a hidden option to measure PaddleOCR on Latin scripts against Tesseract on the degradation series (Tesseract is the one hurt by noise at low resolution); expose it only if a pair is clearly better. Strongest argument found so far (degradation series, 2026-12-01): pepper noise on scans below 300 dpi costs Tesseract a lot (English F1 0.99 → 0.73, German → 0.58 at 120 dpi with one speck per character) while PaddleOCR on CJK is unaffected (≥ 0.94); a despeckle filter was tried and withdrawn, since the harmful specks lie next to the text, where they can't be told from i-dots, umlauts and punctuation.

- **JSON as a text output** (owner's question, 2026-12-08; considered and shelved). Not for LLMs: they have read far more Markdown than text packed into JSON strings, JSON costs some 10–30 % more tokens (quotes, keys, escaped line breaks), long passages inside string values are slightly harder to follow, and the structure an LLM needs (paragraph numbers, `[[claim N]]`, the claim tree, pages) is already in the Markdown — a marginal gain at best, more often a small loss. Useful for programs (claims with their dependencies for a script, chunks per paragraph or claim for a search index, batch statistics), and okra already writes its per-file log as JSON. Effort about one session, mostly a schema worth keeping stable. Taken up when a concrete tool needs it.

- **A local layout model in place of the layout heuristics** (owner, 2026-12-06). Tried 2026-12-07 (ADR-0128): docling-layout-heron decides drawing sheet against text page about as well as okra (≈93 % on 300 sampled pages) with different errors; not adopted. Found with it, okra errors fixed 2026-12-07 (ADR-0131): sideways circuit-diagram sheets read as text pages, tables and reference lists taken for drawing sheets. Headers, footers, tables not compared (okra's logs don't record them per page).

- **Extended corpus and a second, rarer regression** (owner, 2026-12-06; script and first baseline done, ADR-0125: `scripts/regress_ext.sh`, the corpus growing as the owner fetches documents). The current regression (191 files, ~15 min) stays the everyday check; an extended set (~300 more public documents, sampled by office, kind, era and field, part of it held out from tuning) runs for key decisions only, 5–10× more rarely (~45–60 min). Sampling plan: owner's question of 2026-12-06, answered in chat.

- **Realistic dirt in the degradation series** (owner, 2026-12-01). Done 2026-12-06 (ADR-0124): dust and scratches drawn by `scripts/dirt.py`.

- **Dust and scratches on Latin-script scans** (2026-12-06, from ADR-0124). Done for whole pages (ADR-0126: `--preset accurate` reads low-confidence pages again with PaddleOCR). Open: damage confined to a few lines (a scratch, a stain), which a page's mean confidence hides: read only the low-confidence lines again, as the non-prose spots (ADR-0105); and pages so noisy that Tesseract returns only a few words (noise 16× at 150 and 120 dpi), which would need another sign (ink against words found) that also touches drawing sheets.

- **Form numbers on file-wrapper pages** (owner, 2026-12-06). Done 2026-12-07 (ADR-0129).
