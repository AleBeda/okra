# Investigation: dithered scans (owner request, 2026-11-27)

**Result (2026-11-27, ADR-0038):** detect dithered pages (pinholes per ink pixel) and thicken their ink with a 3×3 dilation before OCR: word F1 0.869 → 0.965, paragraph numbers 5% → 100% on the benchmark; clean scans unchanged. Numbers in `docs/BENCHMARK.md`, "Dithered scans". The plan below is kept for the record.

Many EPO scans (e.g. `tests/corpus/edrex/EP24727998-EDREX_CLEAN.pdf`) have thin serif type whose strokes are full of small white pinholes: dithering left by an earlier grey-to-bilevel conversion. Tesseract misreads them (`prionty`, `{6601}` for `[0001]`, `mchude an ambient Hight sensor`); `tessdata_best` doesn't help. Goal: find image preprocessing that restores the strokes before OCR, measure what it gains and costs, and apply it only where needed.

## Candidate methods
1. **Pinhole filling by area** (most targeted): binarize; fill white connected components that are enclosed by ink and smaller than a few pixels (pinholes), keeping real counters (`e`, `o`, `a`, which are much larger). Implementable with `imageproc` (MIT) connected components.
2. **Morphological closing** (dilate, then erode; 2×2 or 3×3): fills holes and gaps, but may merge letters in tight type.
3. **Median filter** 3×3 on grey, then threshold.
4. **Gaussian blur** (σ ≈ 0.7–1.2 px) then a local threshold (Sauvola): turns the dither back into grey ink and re-binarizes.
5. **Upscale ×2** (bicubic) + blur + threshold: Tesseract prefers a larger x-height; doubles OCR time.
6. **Tesseract settings**: its own Sauvola thresholding (`thresholding_method`), no preprocessing at all.

## When to apply
Detect dithering per page before OCR: share of tiny enclosed white holes per unit of ink (cheap with the same connected components). Only flagged pages pay the cost; clean scans and born-digital pages are untouched.

## Benchmark
- **Data:** dithered pages with a known text. Best: the same document as a born-digital publication: e.g. the EP A1 (or WO) publication of EP24727998 from the EP Register / Espacenet (owner to download into `tests/corpus/dither/`), page-aligned like the other layout references. Plus 1–2 more dithered EPO scans with references, and the clean sets of `scripts/layout_eval.sh` as a no-harm check.
- **Metrics:** word F1 and 4-gram F1 (as `layout_eval`), paragraph-number recall (`[0001]` misreads), and milliseconds per page for the preprocessing and for OCR (preprocessing can change OCR time too).
- **Procedure:** an `examples/dither_eval.rs` that renders each page, applies each method (with its parameters), OCRs it and scores it; a table in `docs/BENCHMARK.md`. Pick the method with the best F1 gain per millisecond; gate the dithered set in `layout_eval.sh`.

## Thin clean type (follow-up, 2026-11-29): closed, no change
Question (ADR-0038 open item): should clean, thin type be thickened too? `dither_eval`, word F1, none → 3×3 dilation (2×2 in brackets):

| set | none | dilate | |
|---|---|---|---|
| EP A1 image copy (pp. 2–27) | 0.9656 | 0.9771 (+0.0115) | 2×2: 0.9743 |
| EP B1 image copy (pp. 3–30) | 0.9581 | 0.9683 (+0.0102) | |
| US5913228 scan (pp. 11–17) | 0.8675 | 0.8666 (−0.0009) | 2×2: 0.8667 |
| US_9977536_B2 scan (pp. 34–55) | 0.9979 | 0.9974 (−0.0005) | |
| DE_202013012697_U1 scan (pp. 2–37, eng model) | 0.8977 | 0.8955 (−0.0022) | |

The gain is on the EP "image copies" — okra's own anti-aliased greyscale renders of the born-digital documents (`tests/derived/*.image.pdf`), not real EPO raster files — and every real scan loses a little. No page feature separates the two groups: stroke width (median horizontal ink run 3 px everywhere, DE 4), pinholes per ink pixel (0.0041–0.0054), grey share at stroke edges (EP 0.28, US 0.66–0.77, DE 0). Kept as is: thickening only on dithered pages. Reopen if real EPO raster copies with thin type turn up.

## Grey scans taken for dithered ones (follow-up, 2026-12-14): closed, no change
Question (REDLINE_HEURISTICS #11): does the test take other grey scans for dithered ones, as it
took the Register's annotated copies? Yes, often, but harmlessly:

- In the extended corpus, 226 documents have pages counted as dithered. Most are right: dithered
  drawing sheets (EP 3 827 300 B1: its text pages measure 3 pinholes per thousand ink pixels,
  its 43 drawing sheets 55–107) and letters scanned dithered throughout (a reply of 2025 and a
  signed authorisation of 2015: 90–335 per thousand inside the letters).
- Others are pages of clean text with a small dithered graphic: a letterhead's logo, the EPO's
  logo on a receipt, a form's grey shading. Measured tile by tile (1 cm squares, the median over
  the squares with ink), 136 pages of the 138 short documents drop below the threshold (EP
  14716780's amendments: 38 and 104 per thousand over the page, 4 and 5 by tiles), while truly
  dithered pages measure the same both ways (EP 24727998's pamphlet 23–35, WO 2024/238178 41–44).
- Taking those pages out of the thickening changes their text little and not for the better:
  on ten English documents the share of dictionary words stayed the same or fell by 0.01–0.02
  (a receipt's words improved, `recelpt` → `receipt`, but its fields came apart; a German
  letter gained `an` for `at` and lost `flüssige` to `Füssige`). On these 1-bit scans the
  thickening does clean text no measurable harm.

Kept as is: the page-wide test. The annotated copies remain the exception (their grey print was
merged by the thickening, REDLINE_HEURISTICS #11), handled by not thickening marked-up documents.
