# Architecture Decision Records

Format: `ADR-NNNN — title` · status (Accepted / Proposed / Superseded by ADR-x) · date. Decisions from the 2026-11-25 interview are marked (owner).

## ADR-0001 — OCR only, offline · Accepted · 2026-11-25 (owner)
No fetching of official patent full text from EPO, USPTO or Google. Possible future phase.

## ADR-0002 — Always re-OCR · Accepted, amended by ADR-0015 · 2026-11-25 (owner)
The input is mixed. An existing invisible text layer (Tr 3) is stripped and replaced. Open: how to handle visible vector text (born-digital PDFs). Decide in Phase 1 from the samples.

## ADR-0003 — In-place output, `X.ORIG.pdf` backup · Accepted · 2026-11-25 (owner)
`X.pdf` is replaced by the searchable PDF (same name). The backup `X.ORIG.pdf` is a clone with identical creation/modification times and permissions. The monitor must exclude `*.ORIG.pdf`. Replacement: temp file in the same dir, then atomic rename. `X.pdf` keeps its creation time and permissions; mtime becomes the processing time. On Windows, retry while a viewer has the file locked.

## ADR-0004 — OCR engine chosen by benchmark · Proposed · 2026-11-25 (owner)
About 90% of the corpus is English, so English quality comes first. Phase 1 benchmarks Tesseract against PaddleOCR (PP-OCRv5 via `oar-ocr` / ONNX Runtime) on the owner's samples. Metrics: CER, paragraph-number accuracy, column order, speed. Engines sit behind a trait `OcrEngine`, so a hybrid (e.g. Tesseract for Latin, Paddle for CJK) remains possible. Notes: `oxidize-pdf` and `kreuzberg` wrap these engines rather than being engines themselves. `ocrs` handles Latin script only and can't cover CJK.

## ADR-0005 — Top-level directory monitoring only · Accepted · 2026-11-25 (owner)

## ADR-0006 — .txt format · Accepted · 2026-11-25 (owner)
Reading order (columns in sequence). Each paragraph starts with its `[0012]` number. A form feed plus the page number at each page break. Line numbers removed; hyphens at line ends rejoined. The .txt is generated **from the OCR result** (not re-extracted with `anydoc`), so reading order and paragraph numbers survive exactly.

## ADR-0007 — Dedup: SQLite state DB + PDF marker · Accepted · 2026-11-25 (owner)
The DB (rusqlite, bundled) stores content hashes of inputs and outputs. The output PDF carries a custom metadata key (e.g. `/OcrAutoVersion`), so a processed file is recognised after a rename or move. Clearing the queue marks files *dismissed*; they're picked up again only if their content changes.

## ADR-0008 — Failure policy · Accepted · 2026-11-25 (owner)
Wait until the file size and mtime stop changing before starting. On failure, retry once, then mark failed in the log and leave the original untouched.

## ADR-0009 — CLI overrides last for the session only · Proposed · 2026-11-25
CLI args override the saved settings for this run and are not written back. (Assumption, to be confirmed by the owner.)

## ADR-0010 — Page-level parallelism with strict directory priority · Accepted · 2026-11-25
Unit of work = one page. A single global priority queue ordered by (directory rank, file arrival, page). N workers (N = core cap). Directory k+1 gets a worker only if directories 1..k have no runnable page. ETA = remaining pages × EWMA(seconds/page) / active workers. New arrivals update the total.

## ADR-0011 — Template-first layout analysis · Accepted · 2026-11-25
There are fewer than 20 patent layout types. Each gets a TOML template (column boxes, line-number zones, header/footer/page-number zones) chosen by a classifier. Generic fallback: deskew, find the gutter by vertical projection, drop line numbers (small integers in a narrow aligned band, usually multiples of 5). Paragraph numbers `[\d{2,5}]` are repaired (O→0, I/l→1) and checked for monotonic order.

## ADR-0012 — PDF stack: pdfium-render + lopdf · Proposed · 2026-11-25
pdfium (BSD/Apache) rasterizes; lopdf (MIT) adds an invisible text layer using a glyphless Identity-H font with ToUnicode (works for CJK). Avoid MuPDF (AGPL). Keeps an MIT project license feasible.

## ADR-0013 — Language detection · Proposed · 2026-11-25
Prior from the publication-number prefix on page 1 (US/EP/WO/DE/FR/JP/KR/CN/TW), then script detection, then `whatlang` for en/de/fr. Default en-US.

## ADR-0014 — TUI in Rust (ratatui) · Accepted · 2026-11-25
A single Rust binary keeps Windows user-mode deployment simple (no Python runtime).

## ADR-0015 — Born-digital PDFs are not OCR'd · Accepted · 2026-11-25 (owner)
Applies to PDFs whose visible content is vector text with embedded fonts (e.g. the CN B publication in the corpus). Re-OCR could only add errors. These files are left unchanged. The text is extracted from the PDF and run through the same reading-order, line-number and paragraph-number processing to produce `X.txt`. Existing *invisible* OCR layers (Tr 3 over page images) are still stripped and re-OCR'd (ADR-0002). Detection is per page: if a page has visible text, extract it; if it's image-only (or has only invisible text), OCR it. Mixed documents are possible.

## ADR-0016 — Scope: publications get layout templates, file-wrapper docs get generic OCR · Accepted · 2026-11-25 (owner)
Patent publications (A/B/U kinds, WO pamphlets) are matched to layout templates (ADR-0011). Other documents (EPO file-wrapper items such as search reports, communications, replies, priority documents, drawings, annotated claims) get generic OCR: deskew, automatic column detection, no template. Templates for common file-wrapper types (e.g. EPO DESC/CLMS) can be added later if they prove frequent.

## ADR-0017 — .txt page markers use printed page numbers; US grants use column markers · Accepted · 2026-11-25 (owner)
The page marker carries the main printed page number (CN: the overall footer number, not the per-section "n/m页" header). US grants have no page numbers; a `col. N` marker goes before each column's text, so "col. 5, line 12" citations still work after line numbers are removed. If no printed number is found, fall back to the physical page index.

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
