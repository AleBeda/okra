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
