# Architecture Decision Records

Format: `ADR-NNNN — title` · status (Accepted / Proposed / Superseded by ADR-x) · date. Decisions from the 2026-11-25 interview are marked (owner).

## ADR-0001 — OCR only, offline · Accepted · 2026-11-25 (owner)
No fetching of official patent full text from EPO, USPTO or Google. Possible future phase.

## ADR-0002 — Always re-OCR · Accepted, amended by ADR-0015 · 2026-11-25 (owner)
The input is mixed. An existing invisible text layer (Tr 3) is stripped and replaced. Open: how to handle visible vector text (born-digital PDFs). Decide in Phase 1 from the samples.

## ADR-0003 — In-place output, `X.ORIG.pdf` backup · Accepted · 2026-11-25 (owner)
`X.pdf` is replaced by the searchable PDF (same name). The backup `X.ORIG.pdf` is a clone with identical creation/modification times and permissions. The monitor must exclude `*.ORIG.pdf`. Replacement: temp file in the same dir, then atomic rename. `X.pdf` keeps its creation time and permissions; mtime becomes the processing time. On Windows, retry while a viewer has the file locked.

## ADR-0004 — OCR engine chosen by benchmark · Accepted (hybrid) · 2026-11-25 (owner)
About 90% of the corpus is English, so English quality comes first. Phase 1 benchmarks Tesseract against PaddleOCR (PP-OCRv5 via `oar-ocr` / ONNX Runtime) on the owner's samples. Metrics: CER, paragraph-number accuracy, column order, speed. Engines sit behind a trait `OcrEngine`, so a hybrid (e.g. Tesseract for Latin, Paddle for CJK) remains possible. Notes: `oxidize-pdf` and `kreuzberg` wrap these engines rather than being engines themselves. `ocrs` handles Latin script only and can't cover CJK.
**Decision (2026-11-26, owner chose the hybrid after benchmark rounds 1, 2 and 2b, see BENCHMARK.md):**
- en: Tesseract, standard `eng` model (best model gives equal quality at 2.3× CPU). Re-check paragraph-number recall with best when a US A1 sample is available.
- de, fr: Tesseract, `tessdata_best` models (better words, paragraph-number recall 1.000 vs 0.980).
- zh-Hans, zh-Hant: PaddleOCR PP-OCRv6 via `oar-ocr` (tiny vs medium still to settle; medium is ~15× the CPU). ja: PP-OCRv6 medium (tiny has no kana, ADR-0023).
- ko: PaddleOCR Korean PP-OCRv5 recognizer with the PP-OCRv6 detector.
- The model per language is one table in the engine module, so changing it is a one-line change.
- Consequences: two engines to bundle (Tesseract + Leptonica, and ONNX Runtime), and the language must be known before OCR (ADR-0021).

## ADR-0005 — Top-level directory monitoring only · Accepted · 2026-11-25 (owner)

## ADR-0006 — .txt format · Accepted · 2026-11-25 (owner)
Reading order (columns in sequence). Each paragraph starts with its `[0012]` number. A form feed plus the page number at each page break. Line numbers removed; hyphens at line ends rejoined. The .txt is generated **from the OCR result** (not re-extracted with `anydoc`), so reading order and paragraph numbers survive exactly.
*Addendum 2026-11-26:* the `.txt` is now optional and can be written alongside, or replaced by, a Markdown file (ADR-0024). Its format is unchanged.
*Superseded in part by ADR-0032 (2026-11-26):* no form feed or page-marker line; page and column breaks are inline `[[page N]]` / `[[col. N]]` markers, paragraphs and words run on across them; the file starts with a `<!-- … -->` declaration line.

## ADR-0007 — Dedup: SQLite state DB + PDF marker · Accepted · 2026-11-25 (owner)
The DB (rusqlite, bundled) stores content hashes of inputs and outputs. The output PDF carries a custom metadata key (e.g. `/OkraVersion`), so a processed file is recognised after a rename or move. Clearing the queue marks files *dismissed*; they're picked up again only if their content changes.

## ADR-0008 — Failure policy · Accepted · 2026-11-25 (owner)
Wait until the file size and mtime stop changing before starting. On failure, retry once, then mark failed in the log and leave the original untouched.

## ADR-0009 — CLI overrides last for the session only · Accepted · 2026-11-25
CLI args override the saved settings for this run and are not written back. (Assumption, to be confirmed by the owner.)

## ADR-0010 — Page-level parallelism with strict directory priority · Accepted · 2026-11-25
Unit of work = one page. A single global priority queue ordered by (directory rank, file arrival, page). N workers (N = core cap). Directory k+1 gets a worker only if directories 1..k have no runnable page. ETA = remaining pages × EWMA(seconds/page) / active workers. New arrivals update the total.

## ADR-0011 — Template-first layout analysis · Accepted · 2026-11-25
There are fewer than 20 patent layout types. Each gets a TOML template (column boxes, line-number zones, header/footer/page-number zones) chosen by a classifier. Generic fallback: deskew, find the gutter by vertical projection, drop line numbers (small integers in a narrow aligned band, usually multiples of 5). Paragraph numbers `[\d{2,5}]` are repaired (O→0, I/l→1) and checked for monotonic order.

## ADR-0012 — PDF stack: pdfium-render + lopdf · Accepted · 2026-11-25 (validated by the packaging spike, ADR-0023)
pdfium (BSD/Apache) rasterizes; lopdf (MIT) adds an invisible text layer using a glyphless Identity-H font with ToUnicode (works for CJK). Avoid MuPDF (AGPL). Keeps an MIT project license feasible.

## ADR-0013 — Language detection · Superseded by ADR-0021 · 2026-11-25
Prior from the publication-number prefix on page 1 (US/EP/WO/DE/FR/JP/KR/CN/TW), then script detection, then `whatlang` for en/de/fr. Default en-US.

## ADR-0014 — TUI in Rust (ratatui) · Accepted · 2026-11-25
A single Rust binary keeps Windows user-mode deployment simple (no Python runtime).

## ADR-0015 — Born-digital PDFs are not OCR'd · Accepted · 2026-11-25 (owner)
Applies to PDFs whose visible content is vector text with embedded fonts (e.g. the CN B publication in the corpus). Re-OCR could only add errors. These files are left unchanged. The text is extracted from the PDF and run through the same reading-order, line-number and paragraph-number processing to produce `X.txt`. Existing *invisible* OCR layers (Tr 3 over page images) are still stripped and re-OCR'd (ADR-0002). Detection is per page: if a page has visible text, extract it; if it's image-only (or has only invisible text), OCR it. Mixed documents are possible.
*Addendum 2026-11-26 (Phase 3):* born-digital pages now go through the same layout analysis (ADR-0027): pdfium's characters (visible ones only; its line-end hyphen marker U+0002 mapped back to `-`) are grouped into words, lines and blocks in content order (`layout::digital`), in the pixel grid of the 300-dpi render, so all layout heuristics apply unchanged. Only pages whose text pdfium can't map to characters fall back to the raw extraction. A file with no OCR'd page is copied byte for byte, not re-saved.

## ADR-0016 — Scope: publications get layout templates, file-wrapper docs get generic OCR · Accepted · 2026-11-25 (owner)
Patent publications (A/B/U kinds, WO pamphlets) are matched to layout templates (ADR-0011). Other documents (EPO file-wrapper items such as search reports, communications, replies, priority documents, drawings, annotated claims) get generic OCR: deskew, automatic column detection, no template. Templates for common file-wrapper types (e.g. EPO DESC/CLMS) can be added later if they prove frequent.

## ADR-0017 — .txt page markers use printed page numbers; US grants use column markers · Accepted · 2026-11-25 (owner)
The page marker carries the main printed page number (CN: the overall footer number, not the per-section "n/m页" header). US grants have no page numbers; a `col. N` marker goes before each column's text, so "col. 5, line 12" citations still work after line numbers are removed. If no printed number is found, fall back to the physical page index.
*Marker spelling and position superseded by ADR-0032 (2026-11-26):* `[[page N]]`, `[[col. N]]` inline where the page or column begins.

## ADR-0018 — Drawing sheets get light OCR · Accepted · 2026-11-25 (owner)
Pages classified as drawings get OCR without layout analysis: "FIG. n" labels, reference numerals and text in boxes. Rotated sheets are handled by orientation detection.

## ADR-0019 — Paragraph numbers are kept as printed · Accepted · 2026-11-25 (owner)
`[48]` (WO) stays `[48]`; `[0048]` stays `[0048]`. No normalization. Detection regex `\[\d{1,5}\]`, plus a monotonic-sequence check for repairs.

## ADR-0020 — Landscape drawing sheets are saved rotated in the output PDF · Accepted · 2026-11-25 (owner)
When orientation detection finds that the figure on a drawing sheet is landscape (its labels and numerals read at 90° or 270°), the output PDF rotates that page permanently so the figure reads upright. The sheet header ("U.S. Patent … Sheet n of m") then ends up sideways. This is accepted.
- Implementation: set the page's `/Rotate` entry (lossless; the scanned image is not re-encoded). The OCR text layer is written in the unrotated page coordinate space, so text selection follows the rotation automatically.
- The direction (90° vs 270°) comes from the orientation of the figure text, **excluding the header band**, because the header keeps the portrait orientation.
- Mixed sheets (both orientations): rotate only if landscape text clearly dominates (by count/area of text boxes); otherwise leave the page as is.
- Applies to drawing pages only (ADR-0018). Text pages are deskewed for OCR but never re-oriented in the output.
- The `.ORIG.pdf` backup keeps the original orientation.

## ADR-0021 — Language detection: layered evidence, isolated in one module · Accepted · 2026-11-26 (owner)
Supersedes ADR-0013. Based on a test on the corpus front pages and body pages (2026-11-26, see PROGRESS).

Evidence, strongest first:
1. **Issuing office** from the filename prefix and from Latin strings on page 1. Even Asian-language front pages carry them: the publication number ("CN 110262743 B", "WO 2015/020283"), INID codes, "PCT/KR2013/…", "Tokyo (JP)", citation lists. Decisive for national publications (KR → ko, JP → ja, CN → zh-Hans, TW → zh-Hant, DE → de, US → en). Not decisive for WO and EP: "PCT/KR" names the receiving office, not the publication language, and WO pamphlets and EP publications can be in several languages. Field (26), Publication Language, is printed *in* that language, so English OCR garbles it. That is only a weak hint.
2. **Script of a body page** (Tesseract OSD, about 0.1 s/page at 150 dpi). Don't use page 1: bilingual front pages make OSD answer "Latin" for the Korean and Japanese WO pamphlets. Page 4 was classified correctly in all 6 test documents.
3. **Statistical language** (`whatlang`) on the first OCR'd body text, to separate en/de/fr.
4. **Han script:** Simplified vs Traditional comes from the office (CN vs TW), else from counting characters that exist in only one form.
5. Default en-US.

The document-level decision is a prior. Each page is checked against it (script per page), because documents mix languages, e.g. a Korean WO pamphlet ends with an English search report.

**Code isolation (owner requirement).** These heuristics will change and be tuned over time, so they all live in one module, `src/pipeline/lang.rs`, and nowhere else:
- Pure functions in, decision out: inputs are the filename, page-1 Latin OCR text, per-page script results and an OCR text sample. The output is the language per page plus the evidence that led to it, which is logged so wrong decisions can be diagnosed.
- Tables (office → language, regexes for publication numbers and INID fields) and thresholds are constants in that module.
- No OCR or I/O inside: the pipeline gathers the inputs and calls the module.
- Unit tests use the strings observed on real front pages as fixtures, so tuning can't silently break known cases.

*Addendum 2026-11-26 (Phase 4, implemented in `pipeline/lang.rs`, inputs gathered by `pipeline::detect_language`):* checked on all 59 corpus PDFs (`examples/lang_detect.rs`), all decided correctly after these changes:
- **Page-1 office is a hint, not a decision.** In EPO file-wrapper documents the first publication number on page 1 is often a citation or priority (the English translated search report, description and IPRP cite `JP2017/025880`; an English ABEX cites a DE document). Only the office in the file name decides. A page-1 office only chooses Traditional Han (TW) when the body script is Han.
- **OSD at 150 dpi.** At 300 dpi Tesseract OSD returns noise ("Other", confidence 0.02) on the Korean pages; at 150 dpi it answers "Korean" (not "Hangul") with confidence 0.2–0.7, Latin text ~2, drawing sheets ~0. Confidence threshold 0.1.
- **Page 1 always takes the document's language** (bilingual front pages: English bibliographic data, abstract in the publication language; Paddle's Korean/Chinese/Japanese models read the Latin parts too). Other pages switch when their script differs (Korean WO: drawing sheets with Latin labels and English search-report pages → Tesseract eng).
- CLI: `-l auto` (default) or one language code for every page.
- *2026-11-26 (Phase 6 run):* drawing sheets read "Japanese" at OSD confidence 0.18–0.25 in US, DE and Korean WO documents, which switched a US drawing sheet to the Japanese engine (garbage). A page now switches **to a CJK script only at confidence ≥ 0.5**; to Latin still at ≥ 0.1 (a CJK document's drawing sheet read in English costs little). Checked: US B2 and US A1 stay English on all pages, the Korean WO keeps its 52 Korean pages and 19 English ones.

## ADR-0022 — License audit: MIT project license is feasible · Accepted · 2026-11-26
Audited the dependency tree of the packaging spike (`spikes/packaging`, same stack as the product: tesseract-rs, oar-ocr/ort, pdfium-render, lopdf, image): 421 crates, all permissive (MIT, Apache-2.0, BSD-2/3, ISC, Zlib, Unicode-3.0, BSL-1.0, CC0, Unlicense). Special cases: `r-efi` is MIT OR Apache-2.0 OR LGPL-2.1 (we take MIT); `webpki-root-certs` is CDLA-Permissive-2.0 (certificate data, only used for downloads).

Native components and data shipped with the program:
| Component | License | Linked |
|---|---|---|
| Tesseract 5.5.2 | Apache-2.0 | static (built from source by tesseract-rs) |
| Leptonica 1.87 | BSD-2-Clause | static |
| ONNX Runtime | MIT (+ third-party notices) | static (ort `download-binaries`) |
| pdfium (bblanchon/pdfium-binaries) | BSD-3/Apache-2.0; bundled FreeType (FTL), libjpeg-turbo, OpenJPEG, lcms2, zlib, ICU: all permissive | dynamic library next to the executable |
| tessdata / tessdata_best models | Apache-2.0 | data files |
| PaddleOCR models (via oar-ocr, ModelScope mirror) | Apache-2.0 | data files |
| Glyphless font (`pdf.ttf` from Tesseract) | Apache-2.0 | embedded in output PDFs |

No GPL/AGPL anywhere; MuPDF, oxidize-pdf, kreuzberg and pdf-inspector are not used. Obligation: releases ship a `THIRD-PARTY-NOTICES` file with the license texts and Apache NOTICE files (generate the crate part with `cargo about`; add the native components by hand). Re-check on every dependency change (CLAUDE.md convention).

## ADR-0023 — Build and packaging · Accepted · 2026-11-26
Validated by the packaging spike (`spikes/packaging`, CI workflow `spike-packaging.yml`, run 45729603485, green on windows-latest and macos-latest).
- **Tesseract:** crate `tesseract-rs` (MIT), which builds Tesseract 5.5.2 + Leptonica 1.87 from source with cmake and links them statically. Needs cmake at build time (preinstalled on CI runners; `brew install cmake` locally). The spike's `system-tesseract` feature links Homebrew's Tesseract instead, for local builds without cmake. The from-source build takes ~2.5 min on macOS and ~14.5 min on Windows CI, so CI must cache it.
- **PaddleOCR:** `oar-ocr` (Apache-2.0) with `ort` `download-binaries`, which links ONNX Runtime statically.
- **pdfium:** `pdfium-render`, binding at runtime to `pdfium.dll` / `libpdfium.dylib` from bblanchon/pdfium-binaries, placed next to the executable.
- **Text layer:** lopdf writes a Type0/Identity-H glyphless font (Tesseract's `pdf.ttf`, embedded) with ToUnicode, text render mode 3, one text object per OCR box, Tz-scaled to the box. Verified on corpus pages (en, ko, zh, ja) on macOS: extracts correctly and in reading order, pixel-identical rendering. *2026-11-26, owner on Windows 11:* the spike bundle runs (output byte-identical to CI's); Acrobat Pro: rendering, selection, copy and search perfect; Edge: highlight a few pixels low, search highlight short on the right. The right edge was ours: each word and its trailing space were stretched together, so the letters ended early; words and spaces are now separate pieces, each scaled to its own box (pdfium character boxes now match the OCR boxes within 0.03 pt, measured with `examples/layer_check.rs`). Vertically pdfium matches the line box exactly, so the remaining Edge offset comes from Edge's own highlight drawing; recheck with `tests/data/viewer-check.pdf`.
- **Portable layout** (no installer, no admin): `okra.exe`, `pdfium.dll`, `tessdata/`, `models/` in one folder. The program ran from such a folder on Windows CI.
- **Windows runtime dependencies** (dumpbin): system DLLs plus `DirectML.dll` (in System32 since Windows 10 1903; pulled in by ONNX Runtime) and the **Visual C++ runtime** (`VCRUNTIME140(_1).dll`, `MSVCP140(_1).dll`), which a clean Windows 11 may lack. Decision: ship the VC++ runtime DLLs app-local in the folder (Microsoft allows this for the redistributable files). A static CRT (`+crt-static`) would need every C++ part built /MT, including the prebuilt ONNX Runtime, so it's not worth it.
- **macOS dependencies:** system libraries only (libc++, libSystem, libiconv, libobjc) plus `libpdfium.dylib`.
- **Models:** PP-OCRv6 *tiny* has no Japanese kana (dictionary of 6,904 Chinese characters), so ja must use PP-OCRv6 *medium* (or another kana-capable recognizer). PP-OCRv6 medium dropped the brackets of `[0006]` on a JP page, so the layout/paragraph-number step must restore them.


## ADR-0024 — Text outputs: `.txt` and/or Markdown, user-selectable · Accepted · 2026-11-26 (owner)
The owner doesn't yet know which text format will be most useful, so both are offered, both rendered from the same in-memory page text:
- **Setting "text outputs"**: any of `txt`, `md`, or none (PDF only). Default `txt`. CLI: `--text txt,md` / `--text none`.
- **Setting "Markdown file name"**: `X.md` (default), `X.md.txt` or `X_md.txt`; the last two exist because some LLM upload forms reject `.md`. CLI: `--md-name md|md.txt|_md.txt`. All three differ from `X.txt`, so both files can coexist.
- **Markdown format**: each page under a `## Page N` heading (instead of form feed + `[page N]`); paragraphs as in the `.txt` (one line each, `[0012]` first, dehyphenated) separated by blank lines; characters Markdown would read as markup are backslash-escaped (`\ * _ ` < |`, and line starts `#`, `>`, `-`, `+`, `=`, `1.`). Born-digital pages keep their extracted lines.
- The heading style is fixed for now; a heading/comment toggle can be added if needed. Richer structure (titles, claims, tables) comes with the layout engine.
- *Superseded in part by ADR-0032 (2026-11-26):* no `## Page N` / `### Column N` headings; markers inline in backticks (`` `[[page 5]]` ``) and a `<!-- … -->` declaration line.
- Module `pipeline::md`. The eval harness keeps scoring the `.txt`. Saved settings and the TUI controls arrive in Phase 7; until then the CLI flags are the only way to choose.

## ADR-0025 — Project renamed `okra` · Accepted · 2026-11-26 (owner)
The project, crate, binary and GitHub repo are renamed from `ocrauto` to `okra` (catchier). Build env var `OKRA_BUILD_TIME`; PDF font resource `OkraGlyphless`; planned dedup marker `/OkraVersion`. Git history is kept as is. The name `okra` is taken on crates.io (unrelated crate); irrelevant as the crate isn't published.

## ADR-0026 — No image deskew in the pipeline for now; measure skew, act only if needed · Accepted · 2026-11-26
Measured before implementing `preprocess.rs` deskew (Phase 2 plan item). Method: median slope of Tesseract hOCR line baselines (verified: a page rotated by a known 2° reads +2.00°).
- **Corpus:** pages 1, 2, middle and last of all 10 scanned publications, plus page 1 of all 28 EPO file-wrapper PDFs. Every text page is within ±0.4° (most read 0.00°). The only larger value, −2.2°, is a KR drawing sheet with 11 short label lines.
- **Tesseract tolerance** (US B2 p40, word-bag F1 against the unrotated page): 0.5° 0.997, 1° 0.994, 2° 0.992, 3° 0.793, 5° 0.425.
- **Decision:** no image rotation before OCR. Deskewing would not improve OCR on this corpus, and every word box would then have to be mapped back to page coordinates for the text layer. ADR-0011/0016's "deskew" in the generic fallback becomes "skew-aware": the layout engine (Phase 3) estimates the page skew (e.g. from Tesseract baselines) and allows for it in projection profiles; 0.4° shifts a vertical projection by about 20 px over a 300-dpi page.
- **Revisit** if a scan measures above about 1.5° (Tesseract's quality falls between 2° and 3°): then rotate the image for OCR and map the boxes back with the inverse rotation. Pages are never re-oriented in the output (ADR-0020 covers drawings only).

## ADR-0027 — Layout analysis on OCR word boxes, generic first; templates only where needed · Accepted · 2026-11-26 (owner confirmed 2026-11-26)
Amends ADR-0011 (template-first) and adds to ADR-0006, ADR-0017 and ADR-0019. Measured with `scripts/layout_eval.sh` (docs/BENCHMARK.md, "Layout eval").
- **Where:** after OCR, on the word boxes (`pipeline::layout`), not by cropping the image before OCR. Tesseract's automatic page segmentation already reads EP, US and DE two-column pages in the right order (word 4-gram F1 0.89–0.99 against the references), and in the samples no word crosses the gutter. Engine-neutral: it will run on PaddleOCR boxes too.
- **Generic first:** one set of heuristics, no templates and no classifier yet. It handles EP A1/B1, US B2/A1, DE U1, FR A1, WO and the EPO DESC/CLMS file-wrapper texts without per-layout settings. A template (ADR-0011) is added only for a layout the generic rules get wrong; the classifier comes with the first template. This changes ADR-0011's order of work, not its fallback. **Owner: re-check whether templates are needed** once more layouts and engines are in (PaddleOCR layouts in Phase 4, the regression corpus in Phase 9); tracked in PROGRESS.md open items.
- **Kept out of the `.txt`/Markdown** (still in the PDF text layer, after the body): printed line numbers (a vertical band of multiples of 5 at a constant pitch); running headers and footers (lines within 12 % of the page edge, each with a digit, set off by a gap of at least 1.5× the normal interline gap).
- **Page markers (ADR-0017):** the printed number from the header/footer (centred `N`, `-N-`, `N/M`, or `(N)` anywhere). OCR misses most single-digit numbers, so a document-level pass fills the gaps from the most common printed−physical offset (at least 3 pages, at least half of those found), up to a page that shows a different offset (new numbering). In a numbered document, the unnumbered pages before the first numbered one are marked `[[cover page k]]` (ADR-0032), so they don't repeat the numbers that follow (owner; US A1: cover pages 1–16, then page 1). Column markers `[col. N]` are written on every two-column page whose columns are numbered (US grants and EP publications; owner 2026-11-26: in addition to the page marker). Column numbers: isolated, non-centred numbers in the header, `n` left and `n + 1` right; if OCR found only one, the other is inferred; only on columnar pages (most lines within one half, which includes a last page with a short right column). Numbers OCR missed altogether are filled from the document's progression (left = 2 × page + constant, at least 3 pages agreeing) up to one page after the last numbered one. Layouts without printed column numbers (DE U1, US A1) get none. Marker spelling and position: ADR-0032 (inline `[[col. N]]` where the column begins, also inside a paragraph that runs over the break, after a word a hyphen splits across it; the paragraph stays whole and an LLM can still count lines from the marker; owner).
- **Paragraphs:** a line starting with a paragraph number starts a paragraph (OCR merges short ones); a hanging number (KR, WO, FR margin column) is moved to the line beside it; a number alone on its line (JP) joins the next paragraph. A paragraph broken by a column change or split by OCR inside a column is joined again: at a column break on two-column pages if the text ends in a hyphen, continues in lowercase, or ends unfinished on a full-width line; inside a column only for directly adjacent lines with hyphen + lowercase or lowercase after an unfinished full-width line. Never when the next block starts with a bracket (paragraph number, INID field, JP section marker). A line starting with `【` (JP section heading, claim) starts a new paragraph. Line breaks between two CJK characters are joined without a space; a line-end hyphen before an uppercase letter is a real hyphen and is kept (`Broadcast-Terrestrial`).
- **Paragraph-number repair (ADR-0019):** a number whose neighbours imply a different value (previous + 1 = next − 1) is replaced by that value if it is within 2 character edits (`[0066]` → `[0056]`, `[00568]` → `[0058]`); 5 such fixes in 7 documents, none wrong.
- **Drawings:** pages with fewer than 8 lines of at least 20 characters (characters, so CJK lines count) keep the raw OCR result (ADR-0018 light OCR to come).
- **Limits:** a document without any detected numbering (US B2, most file-wrapper texts) uses the physical index for every page. Born-digital pages keep the physical index too. Korean, Japanese and Chinese layouts can't be tuned with Tesseract's output (fragmented); they wait for the PaddleOCR engine (ADR-0004, Phase 4).

## ADR-0028 — PaddleOCR in the pipeline: character boxes, own reading order, engine per page · Accepted · 2026-11-26
Implements the CJK half of ADR-0004.
- **Engine:** `ocr::paddle` (oar-ocr 0.11, already covered by the ADR-0022 license audit), models by language in one table (`ocr::paddle::models`): PP-OCRv6 medium detector for all; PP-OCRv6 medium recognizer for zh-Hans, zh-Hant, ja (tiny vs medium for zh still open); Korean PP-OCRv5 recognizer for ko. `return_word_box` gives one box per character (from the CTC timesteps); characters become words with the born-digital rules (`layout::digital`), so the layout sees the same kind of input from all engines.
- **Reading order is ours** (`layout::order`, engine-neutral, pure): Paddle returns lines in detection order. Lines on the same baseline in the same column are merged (a hanging paragraph number and its line, a line number beside the text); on two-column pages each band between full-width lines is read left column first; lines are grouped into blocks like born-digital lines.
- **Engines per page** (`pipeline::engines`): created on first use; the page's language (ADR-0021) picks Tesseract (Latin) or Paddle. Models directory: `models/` next to the executable (bundle layout, ADR-0023), `$OKRA_MODELS` or `--models`; `scripts/fetch-runtime.sh` links `tests/models` there for development. CI has no Paddle models and doesn't need them.
- **Results** (`scripts/layout_eval.sh`, scored by characters): KR B1 scan 0.995 char F1, all 343 paragraph numbers at paragraph start; CN B raster copy 0.994, 365/365; JP A raster copy 0.963 (OCR errors 。/0 and formulas missing from the reference). Speed: ~5 CPU-s per page (≈1 s wall per page on 8 cores).
- **Limits:** Paddle's Korean output often drops the spaces between words (character content is right; the boxes are spread evenly, so gaps don't show word breaks). A line break between two CJK characters is joined without a space, Hangul included (Korean lines in patents break inside words about twice as often as between words). Width forms are written as recognized (`0004` for a printed `０００４`); the eval folds them (`eval::fold_width`).

## ADR-0029 — In-place processing: order of steps, backup names, marker, state DB · Accepted · 2026-11-26 (backup naming and attributes: owner, 2026-11-26)
Implements ADR-0003, ADR-0007 and ADR-0008 (`src/fsops.rs`, `src/state.rs`, `src/job.rs`; `okra process FILE...` without `--output`).
- **Order** (a failure at any step leaves `X.pdf` as it was): skip backups, known files and okra output → process into temporary files next to `X.pdf` (`.X.pdf.<kind>.okra-tmp`, not `.pdf`, so a watcher ignores them) → write `X.txt`/Markdown → clone `X.ORIG.pdf` → replace `X.pdf` atomically → record input and output hashes. Temporary files are removed on every failure path.
- **Born-digital files** (no page OCR'd): no backup, `X.pdf` untouched (ADR-0015); only the text files are written.
- **Backup:** never overwritten. If `X.ORIG.pdf` exists (a backup of an earlier version of `X.pdf`), the next free name is used: `X.ORIG.2.pdf`, `X.ORIG.3.pdf`, … A backup with the same content as the current `X.pdf` (left by an interrupted run) is reused. Backups match `fsops::is_backup` (`*.ORIG.pdf`, `*.ORIG.N.pdf`); the watcher (Phase 6) must exclude both. Owner: keep all backups; deleting them is up to the user.
- **All attributes are kept** (owner) on both the backup and the replaced `X.pdf`: times, permissions, ACLs, extended attributes / alternate data streams (e.g. the mark of the web), file attributes (hidden, system).
- **Clone:** macOS `clonefile` (copy on write, keeps extended attributes; falls back to a copy on volumes without cloning), then the ACL (`copyfile(COPYFILE_ACL)`), extended attributes byte for byte (`copyfile(COPYFILE_XATTR)` would rewrite `com.apple.quarantine`), permissions and creation, modification and access times. Windows `CopyFileW` (content, attributes, streams), then the DACL (Get/SetNamedSecurityInfoW, with its inheritance protection) and the times, set through a handle opened with `FILE_WRITE_ATTRIBUTES` only (works on read-only files).
- **Replace:** macOS: the new file gets the old one's ACL, extended attributes, mode and creation time, then is renamed over it. Windows: `ReplaceFileW`, which keeps the replaced file's creation time, DACL, attributes and named streams; the read-only attribute is cleared and restored around it. The modification time is the processing time. A replace that another program blocks (access denied, sharing or lock violation, ReplaceFileW's "unable to remove/move" codes) is retried 30 times, 1 s apart. A file whose ACL forbids deletion can't be replaced (the attempt fails and is recorded).
- **Marker (ADR-0007):** `/OkraVersion (x.y.z)` in the output's Info dictionary. lopdf writes all objects uncompressed, so detection is a byte search for `/OkraVersion` (the file is read for its hash anyway). A marked file unknown to the DB (another machine, a new DB) is recorded and skipped.
- **State DB:** SQLite (rusqlite, bundled; MIT), keyed by the BLAKE3 content hash (blake3: CC0/Apache-2.0); statuses done (input and output hash), failed (attempt count), dismissed; append-only log. Default path `okra/state.sqlite` in the user's local data directory (macOS `~/Library/Application Support`, Windows `%LOCALAPPDATA%`), `$OKRA_STATE` or `--state`; settings in Phase 7.
- **Failures (ADR-0008):** two attempts per content hash; then skipped until the content changes. The stability check (`fsops::wait_stable`) is for the watcher; files given on the command line are taken as they are.
- `--output FILE` keeps the old behaviour (one file to a separate output, no backup, no DB) for tests and trials.


## ADR-0030 — Watcher and scheduler design · Accepted · 2026-11-26
Implements ADR-0005 (top-level directories), ADR-0008 (stability) and ADR-0010 (page-level parallelism, strict directory priority). Modules:
- **`watch`** (one thread-free struct, polled by the main loop): ranked directory list (rank = position, changeable at runtime), top level only. Candidates: `*.pdf` (case-insensitive), not hidden (`.` prefix), not a backup (`fsops::is_backup`), not a temporary file. Change notifications (`notify` crate, CC0) mark directories dirty; a full rescan every 30 s as well (network shares, missed events). **Stability:** a candidate is handed out once its size and modification time haven't changed for `settle` (default 3 s); it is handed out again only if they change later (a new version; okra's own replacement is then skipped by the dedup check).
- **`render`**: one thread owns pdfium and keeps recently used documents open (pdfium documents can't move between threads); workers send requests (page count and page kinds, render page, page characters, page text) and wait for the reply. Rendering is ~0.1 s/page against 1.5–5 CPU-s/page of OCR, so serialising it costs little.
- **`pipeline` in stages**, shared by `okra process` and the scheduler: `plan` (page kinds, language decision; ADR-0021) → `page` (one page: render + OCR + layout, or characters + layout) → `assemble` (document-level pass, PDF and text outputs). `job` splits likewise: `prepare` (dedup, hash; ADR-0029) and `finish` (persist, backup, replace, state DB).
- **`sched`**: one global priority queue of work items keyed by (directory rank, file arrival, stage): `Finish` before `Prepare` before `Page(i)` in page order. N worker threads, N = core cap; the cap can change while running (workers above the cap park; more are started when it grows). Each worker owns its engines (Tesseract, and Paddle with one ONNX Runtime thread, so N workers use N cores). A file's pages become runnable after its `Prepare`; its `Finish` runs when its last page is done. A page failure fails the file (its other pages are dropped); a failed file is prepared again once (ADR-0008). Files already queued or running aren't queued twice. Removing a directory drops its queued work; clearing the queue marks queued files dismissed (ADR-0007).
- **Progress and ETA:** events (queued, prepared with page counts, page done, finished, skipped, failed) on a channel for the UI (Phase 7) and the headless CLI. ETA = Σ over page classes (Latin OCR, CJK OCR, born-digital) of remaining pages × EWMA seconds per page for that class ÷ active workers; files not yet prepared count with the average page count of prepared files. New arrivals enter the total as soon as they're queued.
- **CLI:** `okra watch DIR...` (headless, ranked in the given order, `--cores N`, default all cores); `okra process FILE...` uses the same scheduler, so one file's pages run in parallel too.
- Memory: each worker holds its own engines (Paddle ~100 MB per worker when CJK pages appear); acceptable for N ≤ 16.
- *Implemented 2026-11-26:* `pipeline::render` (render thread, 16 open documents), `pipeline::{plan, page, assemble}`, `job::{check, finish, record}`, `watch` (written by a low-effort subagent from the spec), `sched` (cap 0 pauses; `drop_where`, `clear`, `status`, `wait_idle`), CLI `okra watch DIR... --cores N` and `okra process FILE... --cores N`. Measured: US B2 (55 pages) 87 s sequential → 11 s on 14 cores, text byte-identical. Not yet: re-ranking queued files when the directory order changes (Phase 7 UI), cleanup of stale `*.okra-tmp` after a crash.

## ADR-0031 — Terminal UI and settings · Accepted · 2026-11-26
- **Start:** `okra` without a command opens the terminal UI (ratatui + crossterm, MIT). `okra process` and `okra watch` stay as headless commands.
- **Settings** (`config::Settings`): monitored directories in priority order, core cap (0 = all cores), language (`auto` or a code), text outputs (`txt`, `md`, Markdown name). TOML file `okra/settings.toml` in the user's config directory (macOS `~/Library/Application Support`, Windows `%APPDATA%`), or `--settings FILE`. Missing keys take defaults.
- **Command-line overrides** (`--dir` repeatable, `--cores`, `--lang`, `--text`, `--md-name`) apply to the session only (ADR-0009). Changes made in the UI are saved, field by field, so an override the user didn't touch in the UI never reaches the file.
- **Screen:** header with `LONG_VERSION`, run state, core cap and ETA; directories (priority order); queue with a progress bar per file; global progress bar (pages done this session against those plus the remaining ones; files not yet prepared count with the average page count); log from the state DB (persists across runs); settings line and key help.
- **Keys:** `a` add directory, `x` remove, `K`/`J` move up/down (queued files are re-ranked), `D` clear directories, `c` clear queue (files dismissed, ADR-0007), `L` clear log, `p` pause/resume, `+`/`-` cores (applied at once), `Tab` settings (`l` language, `t` txt, `m` md, `n` Markdown name), `q` quit. Clearing asks y/n.
- *Addendum 2026-11-26:* `F` forgets all files in the state database (ADR-0034).
- *Addendum 2026-11-26:* settings pane, global setting keys, help overlay: ADR-0036.
- *Addendum 2026-11-26 (owner):* **help line.** Shortened (`c/L/D clear queue/log/dirs`, `Tab pane`) and wrapped to at most 2 lines, broken between ` · ` items (long prompts between words); if it needs more, the second line ends with ` · …` (or `…`), so the user knows to widen the terminal. The footer is 4 rows (border, settings, 2 help lines). Full help fits one line from about 125 columns, two lines from 80.
- *Addendum 2026-11-26 (owner):* **scrolling.** Tab cycles the focus Directories → Queue → Log → Settings (focused border cyan). In the focused pane ↑/↓ (`k`/`j`) scroll one line, PgUp/PgDn one page, Home/End to the ends; in Directories they move the selection (the list follows). A pane whose content doesn't fit shows a scrollbar on its right border and the visible range in its title (`Log (21–40 of 200)`). While the log is scrolled down, new entries don't move the view (the same entries stay shown); at the top, new entries come into view. The log holds the newest 200 entries.
- *Addendum 2026-11-26 (owner):* pane sizes are adjusted in a **resize mode** rather than with the mouse or extra hot keys: `r` enters it, ←/→ move the vertical divider (directories | queue, 5% steps, 15–85%), ↑/↓ the horizontal one (top of the log pane, 1 row, from 3 rows up to what leaves the queue 6), Esc/Enter/`r` leave; the dividers' panes are drawn yellow meanwhile. Saved as `split` and `log_height` in the settings. Mouse dragging was rejected for now: ratatui has no built-in dividers, and capturing the mouse disables the terminal's own text selection. One divider of each kind, so the arrows are unambiguous; more panes would need a divider selector.
- **Startup and directory changes:** temporary files older than 10 minutes in monitored directories are removed (leftovers of an interrupted run); removing a directory drops its queued files.


## ADR-0032 — Page and column breaks as inline milestone markers; format declaration line · Accepted · 2026-11-26 (owner)
Supersedes in part ADR-0006 (form feed and `[page N]` line), ADR-0017 and ADR-0027 (marker spelling and position) and ADR-0024 (`## Page N` / `### Column N` headings). Decided with the owner after a long discussion. The reasoning is recorded here so it isn't reopened without new facts.

**Problem.** Column markers had to go inside paragraphs (so an LLM can count lines from them, ADR-0027), but in Markdown a column that began with a new paragraph got a `### Column N` heading and one that began mid-paragraph got inline `[col. N]`, so the same thing looked two ways (owner, US5913228). Then the owner asked the deeper question: what is the difference between a page and a column that begins mid-paragraph? **None.** Both are physical breaks in a logical text, and either can split a sentence or a word. Yet pages cut paragraphs in two (and left `typ-` / `ically` split across the form feed) while columns joined them.

**Prior art (all agree: the logical text is primary, breaks are markers inside it).**
- TEI (Text Encoding Initiative, the standard for digitised texts): empty "milestone" elements `<pb n="5"/>` (page) and `<cb n="14"/>` (column) exactly where the break falls, also mid-sentence; `break="no"` when the break splits a word.
- EPUB / DAISY: inline `doc-pagebreak` markers; accessibility guidance moves them to the nearest word boundary rather than split a word.
- Legal "star paging" (Westlaw, Lexis): inline `*123` mid-paragraph where the printed page changes, so pages can be cited from flowing text, like patents' "col. 3, l. 25".

**Decision.**
1. Page and column breaks are treated alike: an inline marker where the page or column begins. A paragraph running over either break stays whole (`reconcile` marks a page's first block as continuing the previous text page's last block: `paragraphs::continues_page`, the column-break rule; a one-line last block is no evidence; drawing sheets never join). A word split by the break (hyphen, or CJK characters on both sides) is rejoined and the marker goes after it (`typically [[page 5]] include`); in unspaced CJK the word runs to the next space or clause punctuation. Before a paragraph that starts the page or column, the marker begins its first line. A page with no text gets a paragraph of just its marker.
2. Spelling: `[[page N]]`, `[[cover page N]]`, `[[col. N]]` in the `.txt`; the same in backticks in Markdown: `` `[[page 5]]` ``. No form feeds, no page or column headings.
3. The first line of both files is an HTML comment declaring the format, e.g. `<!-- X.pdf as text, by okra 0.1.0. [[page N]] marks where printed page N begins (…), [[col. N]] where printed column N begins; paragraphs and hyphenated words run on across them. In Markdown the markers are in backticks. -->`. Hidden when Markdown is rendered (standard CommonMark comment); an LLM reading the file gets the reading instructions for free; a human recognises it as not part of the document.
4. okra reserves the markers: a literal `[[page `, `[[cover page ` or `[[col. ` in the recognised text is written `[ [page ` etc., so every marker in the output is okra's.

**Alternatives considered and rejected (owner 2026-11-26).**
- *Keep page boundaries (form feed + marker line), markers inline only for columns:* inconsistent; cuts sentences and words at page breaks, which hurts search and LLM reading. The form feed's one use (tools splitting by page) is lost; `[[page` is easy to split on instead.
- *Single brackets `[page 5]`:* indistinguishable from patent text, which uses square brackets constantly (`[0012]`, `[1]`, claim references, chemical names).
- *Special brackets `⟦page 5⟧` (U+27E6/7):* unambiguous, but uncertain rendering in some fonts, hard to type in a search field, and users may not even notice they aren't ordinary brackets.
- *TEI itself (`<pb n="5"/>`):* in Markdown the tag is passed through as HTML and renders as nothing (or is stripped, e.g. GitHub): markers invisible to humans. In `.txt` cryptic and awkward to search; `typ<pb/>ically` breaks word search. Full TEI is an XML document (header, `<text><body><p>`, escaping): a possible separate `--text tei` output one day, not a marker style for `.txt`/`.md`.
- *Bold in Markdown (`**[[page 5]]**`):* Obsidian and other wiki-style editors turn `[[…]]` into links to a note "page 5" (clicking creates an empty note); escaping (`\[\[`) uglifies the raw file and breaks searching for `[[page`.
- *`[**[page 5]**]` in both files:* no wiki link and identical bytes, but the `.txt` shows literal asterisks and the raw search string becomes `[**[page`, which nobody would guess.

**Why `[[…]]` plus backticks in Markdown.** ASCII, typeable, self-describing (`page`, `col.`), doubled brackets read as markup; in the corpus `[[` occurs only in OCR garbage (2 of 436 text files) and the exact patterns never; in Markdown a code span renders set off (monospace, usually shaded), is never parsed as a wiki link, and the search string `[[page 5]]` is the same in the raw `.txt`, the raw `.md` and the rendered view.

**Consequences.** Line counts from a marker stay right for columns (US "col. 5, l. 12") and pages (EP "page 4, line 10"). Eval: reference pages are joined without a blank line so words hyphenated across a page break are scored rejoined (`examples/layout_eval.rs`); all 12 gates pass with equal or better scores. Known limit: Korean lines are joined without a space, which glues two words when a line breaks between words (`순서도` + `도 6은`); the text alone can't tell, open item.

## ADR-0033 — Post-correction: document evidence for line-end hyphens, context-checked OCR repairs · Accepted · 2026-11-26 (owner)
Found on `us_a` (US5913228 against the USPTO layer); the owner approved both fixes. All heuristics are in `pipeline::fixups` (pure functions; isolate-tunable-heuristics rule).
- **Line-end hyphens.** Before: a hyphen before a lowercase line start was always dropped, so real compounds split at a line end were glued (`discontiguouslyarranged`, `priorart`). Now the hyphen is kept when the document writes `stem-next` inside a line **more often** than `stemnext` (`fixups::word_counts` over all laid-out lines, `keep_hyphen`; `eval::dehyphenate_keeping`). More often, rather than merely present: EP3614251 writes `knockknock` ~20× and `knock-knock` 2× inside lines, so its 18 line-end `knock-`/`knock` splits stay `knockknock`. Without evidence either way the old rule applies (drop). The rule applies to OCR'd and born-digital pages; the PDF text layer is unchanged (it keeps the printed hyphen).
- **OCR repairs** (OCR'd pages only, before the layout, so the text layer gets them too; `fixups::ocr`): `¢)` / `(¢)` → `c)` / `(c)` (claim/list steps; a cent sign before a parenthesis doesn't occur in patents); `™` closing a quotation opened by `“` on the same line → `”` (`“admask™`). A `™` without an open quote is left alone (real trademarks, `Brand™`).
- **Not done:** `log,(` for `log₂(` (subscript): guessing the subscript could be wrong elsewhere.
- **Eval:** the reference's line-end hyphens get the same evidence (`examples/layout_eval.rs`). `pdftotext` already joins hyphenated line ends itself, blindly (`twodimensional`, `broadcasthandheld` mid-line in the EP B1 reference), so the corrected output scores slightly lower there: epd_b1 4-gram gate 0.993 → 0.992; every changed word was checked to be a correction (`pre-set`, `two-dimensional`, `broadcast-handheld`).

## ADR-0034 — Forgetting files in the state database · Accepted · 2026-11-26 (owner request)
The owner asked for a way to clear the table of processed files.
- **CLI:** `okra forget FILE...` deletes the records of those files (matched by content hash, as original or as okra's output); `okra forget --all` deletes every record (done, failed, dismissed). Logged. **TUI:** `F` (with a y/n question) forgets all, then the watcher hands every file in the monitored directories to the scheduler again (`Watcher::rehand`).
- **Effect:** failed (2 attempts) and dismissed files are tried again. Files okra already converted are **not** OCR'd again: they carry the `/OkraVersion` marker (ADR-0007, ADR-0029), so the check skips them and records them anew. That's deliberate: re-OCRing okra's own output would OCR the OCR'd file and make another backup. To OCR a document again, process its backup `X.ORIG.pdf` copied to a new name. A "re-OCR from backup" command can be added if the owner wants it.
- The log is separate (`L` / `clear_log`), unchanged.

## ADR-0035 — Release bundles and workflow · Accepted · 2026-11-26
Implements ADR-0022 and ADR-0023 (Phase 8).
- **Bundles:** `okra-<version>-macos-arm64.zip` and `okra-<version>-windows-x64.zip`, one folder each: `okra[.exe]`, the pdfium library, `tessdata/` (eng standard, deu/fra best, osd), `models/` (PP-OCRv6 medium det/rec + dict, Korean PP-OCRv5 mobile rec + dict), on Windows the VC++ runtime DLLs (`vcruntime140*.dll`, `msvcp140*.dll` from the build machine's Visual Studio redist), `README.txt` (start, first-start hints), `LICENSE.txt`, `THIRD-PARTY-NOTICES.txt`. ~160 MB zipped, mostly the CJK models. Built by `scripts/bundle.sh` (also locally); model and tessdata downloads are checked against `packaging/runtime.sha256` (the files the evals were run with), so an upstream change fails the build instead of shipping silently. pdfium is the latest bblanchon build (its license files go into the notices).
- **Notices:** `cargo about` (config `packaging/about.toml`: accepted licenses, no GPL/AGPL; template `packaging/about.hbs`) for the 337 Rust crates, then the native parts' license texts kept in `packaging/licenses/` (Tesseract 5.5.2, Leptonica 1.87, ONNX Runtime MIT + ThirdPartyNotices (taken from the onnxruntime 1.32.0 wheel, as the GitHub repository wasn't reachable under its usual name), tessdata, tessdata_best, PaddleOCR) and pdfium's own `LICENSE` + `licenses/*`.
- **Workflow** `.github/workflows/release.yml`: on a tag `vX.Y.Z` (must equal `Cargo.toml`'s version) builds on macos-latest and windows-latest, assembles the bundle, prints the executable's dependencies, smoke-tests from the unpacked zip without dev environment variables (English via Tesseract, text checked; Korean via PaddleOCR), then publishes a GitHub release with both zips and the CHANGELOG section `## [X.Y.Z]` as notes. `workflow_dispatch` runs the same without publishing (artifacts only).
- **Unsigned:** no Apple notarization or Windows code signing (needs paid certificates). `README.txt` explains removing the macOS quarantine (`xattr -dr com.apple.quarantine`) and SmartScreen's "Run anyway". Revisit if the owner distributes beyond a few users.
- **macOS Intel:** the plan said universal binary, but ONNX Runtime has no prebuilt static library for `x86_64-apple-darwin` (`ort-sys`: "no prebuilt binaries available"), checked 2026-11-26. **Owner decision (2026-11-26): Apple Silicon only** (`macos-arm64`); macOS 26 is the last macOS for Intel Macs. Rejected: an Intel build without Chinese/Japanese/Korean, and ONNX Runtime loaded dynamically from Microsoft's universal2 library (would change ADR-0023's static linking, testable only on a CI Intel runner). Supersedes PLAN.md's "macOS universal binary".

## ADR-0036 — TUI settings pane, highlighted keys, help overlay and shared guide · Accepted · 2026-11-26 (owner)
Owner feedback: keys didn't stand out; the settings keys were invisible until Tab reached a status line that looked like part of the help; no help screen.
- **Keys highlighted** (bold cyan) in the help lines, the settings pane and the help overlay. Help-line items are `KEY what`; the first word is the key.
- **Settings pane:** its own bordered pane `Settings` showing each setting with its key and value (`l language auto · t txt on · m md off · n md name X.md · +/- cores 4`). The setting keys `l t m n + -` now work from any pane; Settings left the Tab cycle (Directories → Queue → Log). Supersedes the Settings focus of ADR-0031. The help lines (max 2, ADR-0031 addendum) sit below the pane, unboxed.
- **Help overlay:** `?` (or F1) opens a centred, scrollable popup (↑↓ PgUp/PgDn Home/End; Esc, `?`, `q` close): overview, keys, commands, notes.
- **One guide for UI and CLI:** `src/help.rs` holds the overview and notes (as macros, so `concat!` builds clap's `long_about` / `after_long_help` at compile time), the command summary and the key list. `okra --help` shows the overview, the commands and options, then the notes; `okra -h` the short form. Commands got one-line summaries (first doc paragraph) and every top-level option a description. A test checks that the guide lists every key.
