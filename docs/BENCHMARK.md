# OCR engine benchmark (Phase 1)

## Round 1 — 2026-11-25 (preliminary, small sample)

Setup: pages rasterized with `pdftoppm -r 300 -gray`. Tesseract 5 (Homebrew, `tesseract-lang`), `--psm 3/4`. PaddleOCR through the `oar` CLI v0.11.0 (`cargo install oar-ocr-cli`), `OAR_HOME=tests/models`, CPU. Metrics come from `examples/ocr_eval.rs` (`src/eval.rs`). Working files are in `tests/derived/bench/` (gitignored).

### zh-Hans: CN_110262743_B pages 3, 6, 9, 12. Exact ground truth from the born-digital text layer
Char-bag F1 (order-insensitive) / CER (order-sensitive; the reference's own header order is quirky, so CER includes ordering noise):

| Page | Tesseract chi_sim | Paddle v6 tiny | Paddle v6 medium |
|---|---|---|---|
| 3 | 0.947 / 5.3% | 0.992 / 1.7% | 0.996 / 2.0% |
| 6 | 0.944 / 9.6% | 0.997 / 4.0% | 1.000 / 3.6% |
| 9 | 0.969 / 4.0% | 0.992 / 1.2% | 0.997 / 0.7% |
| 12 | 0.962 / 5.5% | 0.992 / 2.0% | 0.997 / 1.5% |

### en / de: word-level differences between engines, columns cropped (no ground truth yet; each difference checked against the image)
- **US_9977536_B2 p.36 (en, 2 columns, ~1150 words):** 19 differences. Tesseract: stray `- | ; :` tokens near the gutter line numbers, plus 1 real error. Paddle v6 medium: 2 real errors (`broadeast`, missing period). Both about 99.5% or better. Effectively a tie.
- **EP19193791 DESC p.3 (en, 1 column):** the only differences are the margin line numbers. Tie.
- **DE_202013012697_U1 p.3 (de, 2 columns, ~640 words):** Tesseract `deu` made 4 real errors (`Kann`, `Äntippen`, `7 Ui` for `U1`, `56`). Paddle v6 medium made 0. The Paddle Latin v5 model matched v6 medium. **Paddle better.**

### ja: EP17830981 A1 pamphlet p.3
Paddle v6 medium was clean. Tesseract `jpn` garbled the Latin header numbers (`2018/016464` came out as `20187016464`). **Paddle better.**

### ko: KR_101444091_B1 p.6
- Paddle v6 (default) has no Hangul in its dictionary, so the output is garbage. Use the **Korean v5 model** (`korean_pp-ocrv5_mobile_rec.onnx`).
- Paddle Korean: correct `[0015]`, good text, but sometimes drops the space after a comma (`탭은,제1`) or a comma.
- Tesseract `kor`: good text with spacing kept, but reads `[0015]` as `10015]` (repairable).
- **Roughly a tie.** Needs ground truth.

### Speed (rough, 4 CN pages, 8-core CPU, all threads)
Tesseract about 3 s/page on 1 thread. Paddle v6 tiny about 1.5 s/page and v6 medium about 10 s/page (wall clock, multi-threaded). Per-core throughput still to measure.

### Observations relevant to architecture
- Paddle returns line boxes in top-to-bottom order across the whole page, so the columns come out interleaved. Our layout engine (ADR-0011) must do the reading order. Tesseract's own segmentation got the columns right here, but we need line boxes for the text layer either way.
- Margin and gutter line numbers are also present in EPO DESC documents (left margin, every 5 lines).

### Preliminary recommendation
**PaddleOCR via oar-ocr as the primary engine**: v6 medium for Latin, zh and ja; the Korean v5 model for ko. Reasons: equal on English, better on de, zh and ja; pure Rust plus ONNX Runtime (simple user-mode install on Windows, no C++ toolchain); Apache-2.0. Keep the `OcrEngine` trait, so Tesseract remains a possible fallback (e.g. Korean) if round 2 justifies it.

## Round 2 — 2026-11-25 (real scans with exact references)

Script: `scripts/bench_round2.sh` (`CROP=1` splits 2-column pages at the gutter first). References (owner-supplied, `tests/corpus/gt/`):
- **de**: DE202013012697U1.pdf (DPMA, born-digital), page-aligned with the scan `DE_202013012697_U1.pdf`. 10 text pages.
- **ko**: KR101444091B1.pdf (KIPRIS, born-digital), page-aligned with `KR_101444091_B1.pdf`. 8 text pages.
- **en**: US9977536B2.html (USPTO Patent Public Search text view), document-level against the 22 description and claims pages of `US_9977536_B2.pdf`. The USPTO-added `(n)` paragraph numbers are stripped.
- Not usable as references: `US-10000000-B2.pdf` and `US-12800000-B2.pdf` (USPTO image-only scans), `US9977536B2.pdf` (scan + Google OCR layer), `WO2015020283A1.pdf` (image-only).

Evaluation: line-end hyphens joined, typographic quotes folded to ASCII, bag-of-words F1 (bag-of-chars for ko). CPU = user+sys seconds per page, all threads (Tesseract single-threaded). 2-column sets are scored on column crops (fair to Paddle, which interleaves columns on full pages).

| Set | Engine | CPU s/page | P | R | F1 |
|---|---|---|---|---|---|
| de (crop) | Tesseract deu | 2.7 | 0.985 | 0.991 | **0.988** |
| de (crop) | Paddle v6 tiny | 2.4 | 0.983 | 0.984 | 0.984 |
| de (crop) | Paddle v6 medium | 48.8 | 0.984 | 0.986 | 0.985 |
| de (full page) | Paddle Latin v5 | 10.3 | n/a (scored on full page, column interleaving) | | |
| en (crop) | Tesseract eng | 2.7 | 0.990 | 0.997 | **0.993** |
| en (crop) | Paddle v6 tiny | 2.8 | 0.977 | 0.991 | 0.984 |
| en (crop) | Paddle v6 medium | 56.4 | 0.980 | 0.992 | 0.986 |
| ko | Tesseract kor | 3.3 | 0.896 | 0.747 | 0.815 |
| ko | Paddle v6 tiny/medium | 2.1 / 33.4 | — | ~0.21 | (no Hangul in dictionary) |
| ko | **Paddle Korean v5** | 8.3 | 0.997 | 0.995 | **0.996** |

Notes:
- **en/de:** the remaining real recognition errors are few for both engines. Part of Paddle's deficit is an artifact: the page header (`US 9,977,536 B2`) is cut by the column split and Paddle merges the pieces into neighbouring lines (`state.77,536`), which also blocks some hyphen joins. Tesseract drops the gutter line numbers by itself. Paddle keeps them (the layout step removes them anyway).
- **ko:** Tesseract's page segmentation loses whole text blocks on the hanging-paragraph-number layout (10–40% of characters on 6 of 8 pages) and invents digits. Not usable.
- **Cost:** Paddle v6 medium is ~18–20× Tesseract's CPU for no quality gain on Latin text. Paddle v6 tiny costs about the same as Tesseract and is slightly worse.
- Paragraph-number recall: Paddle 1.000 on de/ko; Tesseract 0.98 on de, 0.49 on ko.
- Not run (script bug, fixed): Paddle Latin v5 / English v5 on crops.

## Round 2b — 2026-11-26: Tesseract `tessdata_best` vs standard models
Same pages and references as round 2. `tessdata_best` = float LSTM models (Apache-2.0, github.com/tesseract-ocr/tessdata_best); standard = Homebrew `tesseract-lang` (integer models). `ENGINES="tess tessbest" [CROP=1] scripts/bench_round2.sh`.

| Set | Model | CPU s/page | P | R | F1 | para_R |
|---|---|---|---|---|---|---|
| de (crop) | standard | 2.7 | 0.985 | 0.991 | 0.988 | 0.980 |
| de (crop) | **best** | 6.3 | 0.988 | 0.993 | **0.990** | **1.000** |
| en (crop) | standard | 2.7 | 0.990 | 0.997 | 0.9933 | n/a |
| en (crop) | best | 6.3 | 0.990 | 0.997 | 0.9933 | n/a |
| ko | standard / best | 3.2 / 4.9 | | | 0.815 / 0.816 | 0.49 / 0.26 |

- German: best is slightly better on words and gets right the 2 paragraph numbers the standard model misread (`[0088]`→`[0083]`, `[0138]`→`[0133]`: 8/3 confusion; both would also be caught by a sequence check, since they duplicate the preceding numbers). English: no measurable difference. The US grant has no paragraph numbers, so English paragraph-number recall is still unmeasured (needs a US A1 sample). Korean: best doesn't fix Tesseract's lost text blocks.
- Best costs ~2.3× the CPU of standard.
- Scoring bug found and fixed: stale unpadded reference files (`p2.txt` next to `p02.txt`) from an earlier run were concatenated into the reference. The script now rebuilds the reference folder on every run. Round 2 numbers above were scored before the stale files existed and are unaffected. (Uncropped de Paddle rows and kr Korean v5 CER come from old unpadded output names, so their CER is order-distorted; F1 is not.)

### Conclusion (round 1 + 2)
| Language | Best | Runner-up |
|---|---|---|
| en | Tesseract standard (0.993, 2.7 s); best equal at 6.3 s | Paddle v6 tiny (0.984, 2.8 s) |
| de (fr assumed similar) | Tesseract best (0.990, para_R 1.000) | Tesseract standard (0.988) ≈ Paddle (0.984–0.985) |
| zh | Paddle v6 (char F1 0.992–1.000) | Tesseract (0.94–0.97) |
| ja | Paddle v6 (round 1, qualitative) | Tesseract garbles Latin and digits |
| ko | Paddle Korean v5 (0.996) | Tesseract unusable (0.815) |

Open: fr not measured (no reference yet); ja and zh-Hant without exact references; per-core throughput under parallel load.

# Layout eval (Phase 3)

`scripts/layout_eval.sh` scores the layout analysis (`pipeline::layout`) on cached Tesseract results and exits 1 if a set misses its gate. Fill the cache first, once per document (Tesseract via the same library as `okra`; ~1.5 s/page):

```
cargo build --release --example ocr_dump && ln -sf ../libpdfium.dylib target/release/examples/
target/release/examples/ocr_dump tests/derived/EP3614251A1.image.pdf tests/derived/ocrcache/ep_a1 eng target/debug/tessdata
#   ep_b1: tests/derived/EP3614251B1.image.pdf · us_b2: tests/corpus/US_9977536_B2.pdf (eng)
#   de_u1: tests/corpus/DE_202013012697_U1.pdf (deu)
```

Page 28 of EP A1 is the first drawing sheet, so its body range is 2–27 (corrected 2026-11-26; earlier runs used 2–28). References: page-aligned `pdftotext` of the born-digital originals without number-only lines and the running header (EP A1/B1, DE U1); for US B2 the USPTO body text (document level). Metrics: word bag F1; word 4-gram F1 (order: merged columns and broken joins create wrong 4-grams); paragraph-number recall; paragraph numbers at a paragraph start vs inside one; leaked line numbers (standalone multiples of 5 beyond the reference's count). `examples/layout_blocks.rs` shows the blocks and flags of one cached page.

## 2026-11-26 — Phase 2 output (raw) vs layout analysis

| set (body pages) | word F1 raw → layout | 4-gram F1 | para numbers at start | leaked line numbers | gate (word, 4-gram, para R, leak) |
|---|---|---|---|---|---|
| EP A1 raster (2–27) | 0.957 → 0.966 | 0.897 → 0.911 | 277 → 341 of 341 | 273 → 0 | 0.960 0.905 0.995 2 |
| EP B1 raster (3–30) | 0.950 → 0.959 | 0.878 → 0.891 | 269 → 330 of 330 | 282 → 0 | 0.955 0.889 0.995 2 |
| DE U1 (2–37) | 0.989 → 0.992 | 0.975 → 0.979 | 343 → 343 of 343 | 36 → 0 | 0.990 0.977 0.995 2 |
| US B2 (34–55) | 0.991 → 0.997 | 0.978 → 0.988 | n/a | 181 → 1 | 0.995 0.987 – 2 |

Paragraph-number recall: EP A1 0.997 → 1.000, EP B1 0.994 → 1.000 (sequence repair). The remaining EP gap is OCR word spacing on the 300-dpi raster of tightly justified text ("stereoscopicimage"), not layout; a candidate for post-correction. Not gated: FR, US A1, WO, JP, file-wrapper DESC/CLMS (no clean reference; checked by reading the joins and page numbers), KR/WO Korean and JP (Tesseract output too fragmented, wait for PaddleOCR).

## 2026-11-26 — Born-digital pages through the layout

The born-digital originals (cache: `ocr_dump … --digital`), scored against the same references. Before the layout analysis these pages gave pdfium's raw text (EP A1: paragraph numbers at a paragraph start 11/341, 301 leaked line numbers).

| set (body pages) | word F1 | 4-gram F1 | para numbers at start | leaked line numbers | gate |
|---|---|---|---|---|---|
| EP A1 born-digital (2–27) | 0.9995 | 0.996 | 341/341 | 0 | 0.999 0.995 0.995 2 |
| EP B1 born-digital (3–30) | 0.9993 | 0.994 | 330/330 | 1 | 0.999 0.993 0.995 2 |
| DE U1 born-digital (2–37) | 0.997 | 0.984 | 343/343 | 1 | 0.996 0.983 0.995 2 |

The remaining DE differences are in the reference, not the output: `pdftotext` keeps the header date and drops real hyphens at line ends (`Drahtlos-AP-Informationen`). CN B and JP A (no clean reference) checked by reading: headers and JP right-margin line numbers removed, CN footer page numbers found on 32 pages (offset 0), every `[0001]` / `【０００１】` / `【請求項Ｎ】` starts a paragraph, no spaces at CJK line breaks.

## 2026-11-26 — CJK layouts (Phase 4), scored by characters

`--cjk` scores character F1 and character 6-grams, whitespace ignored, width forms folded. Scans OCR'd with PaddleOCR (`ocr_dump --paddle`, same engine as `okra`).

| set (body pages) | char F1 | char 6-gram F1 | para numbers at start | gate |
|---|---|---|---|---|
| KR B1 scan, Paddle Korean (3–31) | 0.995 | 0.970 | 343/343 | 0.990 0.960 0.995 2 |
| CN B raster copy, Paddle (2–33) | 0.995 | 0.981 | 365/365 | 0.990 0.975 0.995 2 |
| JP A raster copy, Paddle (2–14) | 0.963 | 0.927 | (【】 not counted) | 0.955 0.915 – 6 |
| CN B born-digital (2–33) | 1.000 | 0.991 | 365/365 | 0.999 0.985 0.995 2 |
| JP A born-digital (2–14) | 0.9999 | 0.998 | – | 0.999 0.995 – 2 |

JP Paddle differences: OCR errors (`。`/`0`, dropped `、`, `工`/`エ`) and formulas, which are images in the born-digital original (missing from the reference). Line numbers on JP pages with fewer than 3 visible are removed by the document's recurring column (`linenum::recurring`). WO (Korean) and TW have no text reference (the gt WO PDF is image-only); checked by reading: paragraph numbers `[48]` start paragraphs, the Korean and English pages are read by the right engine.


## 2026-11-26 — US grant 1999 against the USPTO's OCR layer (`us_a`)

`tests/corpus/us/US5913228.pdf` (image only, 17 pages, two columns, gutter line numbers; owner: published, not confidential) against the USPTO's own OCR text layer in `US5913228_with_orig_text_layer.pdf`. That layer is itself OCR, so it is a comparison, not ground truth: it reads every initial `s` as `S` (`Said`, `Space`; scored with `--fold-case`), drops line-end hyphens (`embodi ment`) and interleaves the two columns line by line (the reference crops each column separately with `pdftotext -x/-W`). Cache: `ocr_dump tests/corpus/us/US5913228.pdf tests/derived/ocrcache/us_a eng target/debug/tessdata`.

| set (body pages) | word F1 | 4-gram F1 | leaked line numbers | gate |
|---|---|---|---|---|
| US A 1999 scan (11–17) | 0.975 | 0.903 | 0 | 0.970 0.895 – 2 |

Word differences on the text pages (case-folded, USPTO hyphen splits rejoined): about 6,800 words, ~90 okra-only tokens, of which ~25 are real okra errors (~0.4%); the rest are the reference's errors. okra's errors: `log,(` for `log₂(` (subscript 2, 7×); `¢)` for the claim step `c)` (4×); `admask™` for `admask”` (closing quote, 3×); `ghit` for `qhit` (2×); a real hyphen dropped at a line end (`discontiguouslyarranged`, `priorart`, 4×; the same compounds appear hyphenated 9× elsewhere in the document); singles (`FIG. 5§`, `0]`). No line numbers or running headers leaked; column markers 1–14 in place.

After ADR-0033 (same day): the hyphen, `¢)` and `™` errors are fixed (US5913228: `discontiguously-arranged`/`prior-art` 0 glued, `c)` 4/4, `”` 3/3); us_a word F1 0.9757, 4-gram 0.9042. EP sets: corrected compounds (`pre-set`, `two-dimensional`, `broadcast-handheld`) count against a `pdftotext` reference that glues them; epd_b1 4-gram 0.9928, gate lowered to 0.992.

## 2026-11-27 — Dithered scans (ADR-0038)

`examples/dither_eval.rs` on 14 cores: render → preprocessing → Tesseract eng → layout; scored like the layout eval against a document-level reference. Dithered: the WO A1 pamphlet of EP24727998 (`tests/corpus/dither/`, pages 1–37) against its description from Espacenet (Word, 114 paragraphs). Clean: US5913228 (11–17, USPTO layer as reference, not case-folded here) and the EP3614251 A1 raster copy (2–27).

| method | dithered word / 4-gram / ¶ recall | prep ms/page | clean US word / 4-gram | clean EP raster word / 4-gram / ¶ |
|---|---|---|---|---|
| none | 0.869 / 0.612 / 0.05 | 0 | 0.9217 / 0.7349 | 0.9656 / 0.9093 / 1.00 |
| fill holes ≤ 8 px | 0.876 / 0.629 / 0.18 | 72 | | |
| close 3×3 | 0.950 / 0.874 / 0.82 | 112 | 0.9211 / 0.7331 | 0.9638 / 0.9038 / 1.00 |
| close 2×2 | 0.910 / 0.734 / 0.18 | 56 | 0.9213 / 0.7333 | 0.9647 / 0.9074 / 1.00 |
| median 3×3 | 0.805 / 0.455 / 0.00 | 80 | | |
| blur σ 1.2 | 0.895 / 0.687 / 0.14 | 22 | | |
| up ×2 + blur σ 1 | 0.819 / 0.484 / 0.00 | 1063 | | |
| dilate 2×2 | 0.952 / 0.879 / 0.55 | 31 | | |
| **dilate 3×3** | **0.965 / 0.931 / 1.00** | **57–79** | 0.9207 / 0.7306 | 0.9771 / 0.9352 / 0.99 |
| **auto** (dilate 3×3 if dithered) | **0.965 / 0.931 / 1.00** | 94 | unchanged | unchanged |

Absolute 4-gram scores are held down by the reference's formatting (front page, figure labels, `FIG.5` without a space); compare methods. Pinholes per ink pixel (×1000): dithered text pages 23–32, clean scans 1–7.5.

## 2026-11-27 — Flowcharts as mermaid (ADR-0042)

`examples/flowchart_eval.rs` against `tests/data/flowref/` (4 charts, 39 boxes, 47 arrows):

| version | node recall | node precision | arrow recall | arrow precision |
|---|---|---|---|---|
| connected components, top contacts | 0.77 | 0.75 | 0.19 | 0.47 |
| skeleton tracing, crossings, line ends only | 0.77 | 0.75 | 0.32 | 0.48 |
| + line-like OCR words kept in the connector ink | 0.77 | 0.71 | 0.53 | 0.56 |
| + off-page connector circles dropped | 0.77 | 0.79 | 0.53 | 0.62 |

### Chinese recognizer, tiny vs medium (2026-11-30, ADR-0067)
Image copies (Ghostscript `-sDEVICE=pdfimage8 -r300`, `tests/derived/cn/`) of the owner's born-digital CN118838502A, CN118885068A, CN119398463B, CN120216453A, OCR'd by `okra process`, scored against `okra process` on the originals (whitespace and markers ignored):

| | char F1 | 6-gram F1 | paragraph numbers | time (4 documents) |
|---|---|---|---|---|
| medium | 0.9852 | 0.9576 | 487/488 | 167 s |
| tiny | 0.9837 | 0.9497 | 488/488 | 25 s |

Gate cnp_b (CN 110262743 B raster copy) with tiny: 0.9988 / 0.9817 / paragraph recall 0.9945 (gate lowered to 0.990).

