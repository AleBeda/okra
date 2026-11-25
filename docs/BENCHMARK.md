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

## Round 2 — to do
- Ground truth for English: needs a born-digital English publication (best) or 3–5 hand-checked pages.
- More pages per language. Per-core throughput. Cropped-column vs full-page detection. Dedicated `en_pp-ocrv5` model vs v6 medium.
