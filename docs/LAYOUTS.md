# Layout catalogue

Every document layout okra has been tuned on, with what is peculiar about it and how okra handles it. Source: the samples in `tests/corpus/` (gitignored); first survey 2026-11-25, second batch 2026-11-26, edrex/dithered/NPL/old US scans added 2026-11-27…29; **updated for 0.6.0 (Phase 9, 2026-11-29).**

**No templates.** All layouts below go through the same generic rules (ADR-0027): there is no per-layout template and no classifier. The only per-document switches are the language (ADR-0013/0028) and the document kind, patent / NPL / unknown (ADR-0056). Re-checked in Phase 9: see "Templates and classifier: still not needed" at the end.

Fields per layout: columns · line numbers · paragraph numbers · page number · header/footer · pitfalls · **0.6.0**: how it is handled and what checks it. Checks: a set in `scripts/layout_eval.sh` (word F1 / 4-gram F1 / paragraph-number recall / leaked line numbers against a reference, with a gate), and/or the whole-file regression run `scripts/regress.sh` (diffs against a baseline).

## Patent publications

### `us-grant` — US B1/B2 (sample: US_9977536_B2, 55 pp.)
- Page structure: front page (bibliographic data + abstract + figure), references continued (p.2, 2 columns), drawing sheets (pp.3–33, header "U.S. Patent · date · Sheet n of m · US x,xxx,xxx B2"), then description + claims in **2 columns** (pp.34–55).
- **Line numbers in the gutter**, every 5 lines (5…65), sitting very close to the end of the left column's lines (e.g. "transmits 35 communication"). A crop at the gutter centre is not enough: they need removing by position/shape (narrow band, right-aligned small integers).
- **No paragraph numbers** (US grants don't use them; US A1 applications do; no sample yet).
- Page reference = **column numbers** printed above each column (5, 6, …); header "US 9,977,536 B2". There is no conventional page number.
- Pitfall: the page image is 2560×3300 (US Letter) stretched onto an A4 page → **non-square pixels** (310×282 dpi). Resample to square pixels before OCR.
- **0.6.0:** gutter line numbers removed by band detection (`layout::linenum`, propagated across pages); `[[col. N]]` from the printed column numbers, inferred where OCR missed them (ADR-0017/0032); drawing sheets tagged with figures and legends (ADR-0041/0057). Gate `us_b2` (pp. 34–55): word F1 0.998.

### `de-u-b` — DE U1 (likely also DE A1/B4) (sample: DE_202013012697_U1, 66 pp.)
- Front page: bibliographic block + abstract + figure. Body: **2 columns**, then drawings ("Figur n").
- **No line numbers.**
- Paragraph numbers **inline, bold**, `[0016]` (4 digits, leading zeros) at the start of each paragraph.
- Header "DE 20 2013 012 697 U1 2018.09.13"; footer page number "3/66". Centred section headings ("Vorteilhafte Wirkungen").
- Language: German.
- **0.6.0:** inline `[0016]` kept and used for paragraph joins (ADR-0019); `3/66` footers as page labels. Gates `de_u1` (scan, 0.993) and `ded_u1` (born-digital, 0.997).

### `kr-b` — KR B1 (sample: KR_101444091_B1, 56 pp.)
- **Single column** body; drawings at the end ("도면n").
- No line numbers.
- Paragraph numbers `[0015]` in a **hanging left-margin column**, separated from the text by a wide gap. Pitfall: generic column detection would mistake it for a 2-column layout. The number must be joined to the start of its paragraph.
- Header right "등록특허 10-1444091". Section headings in a decorative/italic font.
- Language: Korean (with embedded Latin terms).
- **0.6.0:** PaddleOCR (ADR-0028), reading order from its boxes (`layout::order`); hanging numbers attached to their paragraphs (`paragraphs::attach_hanging`). Gate `krp_b1` (characters, 0.995). Open: Korean line joins (ADR-0032).

### `wo-a1` — WO A1 pamphlet (samples: WO_2015020283_A1 in Korean, 71 pp.; EP17830981 A1PAMPHLET in Japanese, 65 pp.)
- Front page: bilingual bibliographic block (English + publication language), abstract, figure, barcode. Body: **single column**; drawings; an international search report at the end (English, tabular forms).
- No line numbers.
- Paragraph numbers in a **hanging left column**, written `[48]`: **no leading zeros**, variable digits (the brief assumed 2–5 digits with leading zeros). The JP pamphlet uses `[0001]` 4-digit style.
- Header: centred page number "5"; left "WO 2015/020283", right "PCT/KR2013/011885".
- Language: publication language (here ko, ja). The front page is partly English.
- **0.6.0:** language from the body (page 4), not the bilingual front page (ADR-0013); `[48]` accepted; the search report at the end is read as forms. Checked by the regression run (both pamphlets).

### `cn-b` — CN B (sample: CN_110262743_B, 63 pp.; **born-digital**, ADR-0015)
- **Single column**; claims are numbered "16." (no brackets); the description uses `[0001]` (to be confirmed on later pages).
- No line numbers.
- Header: "CN 110262743 B · 权利要求书 (section name) · 3/3页" (page within section); footer: overall page number "4".
- Language: zh-Hans. Text layer extractable → ground truth for OCR evaluation (raster copy in `tests/derived/`).
- **0.6.0:** born-digital, so its own text (ADR-0015), laid out by the same rules (ADR-0027 addendum); the overall footer number is the page label. Gates `cnd_b` (1.000) and, on the raster copy with PaddleOCR, `cnp_b` (0.999).

### `us-app` — US A1 application (sample: US_20100282467_A1, 46 pp.; scan with an existing invisible OCR layer)
- Body in **2 columns**; paragraph numbers **inline, bold**, `[0152]`. No line numbers.
- Header "US 2010/0282467 A1 · page number (centre) · date". Drawing sheets "Patent Application Publication · date · Sheet n of m".
- Chemistry content: structural formulas, tables (TABLE 4/5), sub/superscripts. Expect lower OCR quality on tables and formulas.
- Page image is 2560×3300 (US Letter) on a Letter page here, so the pixels are square (unlike the US B2 sample).
- Has an invisible OCR text layer (Courier, ImageMagick producer), so it's a test case for stripping and re-OCRing (ADR-0002).
- **0.6.0:** old OCR layer stripped and replaced; cover pages `[[cover page k]]` before page 1 (ADR-0032); `log,(` for `log₂(` left alone (ADR-0033). Gate `us_a` (pp. 11–17, 0.976).

### `ep-a-b` — EP A1 / B1 (samples: EP3614251 A1 and B1 in `gt/`, **born-digital**, 59/60 pp.; raster copies in `tests/derived/`)
- Body in **2 columns** with **gutter line numbers** every 5 lines (5…55); paragraph numbers inline `[0027]`.
- Column numbers at the top of each column ("5 · EP 3 614 251 A1 · 6"), page number at the bottom centre.
- Born-digital, so ADR-0015 applies (extract, don't OCR). The raster copies are the best 2-column + gutter-line-number test with exact ground truth.
- Same application as the EP19193791 file wrapper in the corpus.
- **0.6.0:** gates `ep_a1`/`ep_b1` (raster copies, 0.966/0.958) and `epd_a1`/`epd_b1` (born-digital, 0.999). The best test of two columns plus gutter line numbers.

### `fr-a` — FR A1 (sample: FR_3147484_A1, 21 pp.; scan)
- **Single column**; paragraph numbers `[0001]` in a **hanging left column** (KR-like false 2-column risk). No line numbers.
- Page number at the top centre. Bold centred headings ("Description", "Etat de la technique").
- French, with chemical formulas (sub/superscripts) and bracketed citation numbers `[1]`, which look like paragraph numbers but sit inside the text.
- Claims: each labelled `[Revendication N]` in the hanging column.
- **0.6.0:** hanging numbers attached; inline `[1]` citations not taken as paragraph numbers; formulas tagged `[[formula]]` (ADR-0046/0051); claim labels hang like paragraph numbers (ADR-0043 addendum, after 0.6.0). In the public regression set (`tests/public/`); no exact French reference yet (Phase 4 leftover).

### `jp-a` — JP A (sample: JP2024177045A in `gt/`, **born-digital**, 22 pp.; raster copy in `tests/derived/`)
- **Single column**, horizontal text.
- Paragraph numbers in **full-width lenticular brackets** on their own line: `【０００１】`/`【0001】`. Claims `【請求項１】`, sections `【技術分野】` etc. The brief's assumption of square brackets doesn't hold for JP; the paragraph-number rule must accept `【…】` (and full-width digits).
- **Line numbers in the right margin** every 10 lines (10, 20, …, 50).
- Header "(4) JP 2024-177045 A 2024.12.19"; page marker in parentheses "(4)".
- Born-digital text has no ToUnicode on some fonts (pdffonts "uni no"), but pdftotext still extracts correctly.
- **0.6.0:** `【0001】` and full-width digits accepted; right-margin line numbers removed. Gates `jpd_a` (born-digital, 1.000) and `jpp_a` (raster copy with PaddleOCR, 0.963). Vertical JP text: not handled (Phase 4 leftover).
- Front page as a scan: short fields and `【図１】` above the abstract's figure, once taken for a drawing sheet; five INID codes with their fields make a front page (ADR-0211).
- Older publications in two columns (JP 11-197735 A) set `【0001】` on a line of its own above its heading: it looks like a margin number beside the other column's line; it stays in its column (ADR-0220).

### `tw-b` — TW B (samples: TW_I611548_B (EPO copy) and TW_I611548_B_tipo (TIPO copy), 58 pp.; same scan, different packaging: EPO = indexed images, TIPO = CCITT bilevel)
- **Single column** horizontal zh-Hant; no paragraph numbers or line numbers in this sample.
- Front page bilingual (Chinese + English abstract). **Drawings come right after the front page** (pp. 2+), many landscape with sideways labels (`【圖17】`), then the description.
- Header "I611548" left, an amendment date right ("106年06月29日 修正", ROC calendar). Footer "第 19 頁(發明說明書)" (page within section) plus TIPO admin text ("105132403 表單編號 A0202").
- **0.6.0:** PaddleOCR zh-Hant; sideways drawing labels via orientation detection; drawing sheets right after the front page detected (27 sheets in 0.6.0). Regression run only (no reference).

### `us-old` — older US grants, scanned (samples: US4041467, 1977; US5913228, 1999, also with an old text layer)
- **Two columns**, gutter line numbers, column numbers; claims at the end. Scans of paper copies: **skewed pages, black borders and shadows**, uneven ink; formulas (US5913228: `log₂`).
- **0.6.0:** deskew (ADR-0059): angle from the row profile, borders cleaned, page placed on Letter keeping its own horizontal layout (so line-number columns stay aligned across pages) with the top at a fixed margin (so running headers line up); OCR runs on the straightened page. Flowcharts on drawing sheets as mermaid (US5913228 FIG. 8A/8B: the flowchart benchmark, ADR-0042). Claims 23 of 23 in US5913228. Regression run.

### `wo-dithered` — WO A1 pamphlet with dithered (halftone) type (sample: `dither/` 24727998 A1PAMPHLET)
- Text printed as dot patterns: Tesseract misreads thin dotted strokes.
- **0.6.0:** detected per page by pinholes per ink pixel (`dither::is_dithered`) and thickened before OCR (ADR-0038, docs/DITHERING.md); drawing-sheet over-detection fixed (ADR-0057; 27 sheets, was 63). Gate `dith_a1` (0.965).

### `edrex` — EPO "text intended for grant" (EDREX / EDREXFINAL clean copies; samples: `edrex/` 4 files, `dither/` 24727998 EDREXFINAL)
- Scans of the applicant's text **with the examiner's edits drawn as PDF text on top** (colour `#c0c0f0`), headers with the application number, `[0001]` paragraphs, claims headed `Claims 1.` on one line.
- **0.6.0:** its own page kind, *Overlay* (ADR-0037): the scan is OCR'd without its text objects, merged with the PDF text by position; the PDF text is redrawn as image masks and the edit marks as lines, so only okra's layer is text. Paragraph grouping on overlay pages (ADR-0058); a WO number in the header is not a sheet label (`n/m` needs m < 1000, ADR-0057); rule-bordered headers (ADR-0060). Regression run (claims 11 of 11 in both EP24727998 copies).

## File-wrapper documents (generic OCR, ADR-0016)
Seen in EP17830981 and EP19193791 (EPO register downloads, with `toc.xml` listing date/type/file):
- **DESC / CLMS / EDREX / EDREXFINAL** (applicant-typed texts): single column, often `[0001]` paragraph numbers inline, sometimes with a page number at the top. Fairly regular, the best candidates for a later template.
- **HWA / ABEX** (amended text with annotations): underlining and strike-through. Struck-through text will be OCR'd like normal text (accepted limitation for generic OCR).
- **DRAW**: drawing sheets (figure labels, reference numerals; may be rotated 90°). Labels as the applicant wrote them: `Fig. 1`, `Figure 1`, `Figur 1`, `[Fig. 1]`, `Fig-1` (ADR-0219), `Abb. 1` (ADR-0221).
- **1503 / 1703 / ISRTRAN / IPRPTRAN / 2001 / 2906**: EPO forms and communications (tables, boxed fields, small fonts).
- **WOREPLY / EXRE3**: attorney letters (letterhead, single column).
- **PRIODOC**: priority document (here a Korean application with a KIPO certificate page and seals).
- **0.6.0:** all read with the generic rules. Forms with **multi-line headers/footers set off by a horizontal rule** (1503, 1703, IPRP, 2001…) have them removed from the text files when the rule recurs at the same height and the zone's words recur on other pages (ADR-0060); their tables become `[[table]]` blocks (ADR-0055), not code. Struck-through text in HWA/ABEX is still read as normal text. Regression run (27 files).

## Non-patent literature (EPO "XP" documents; docs/NPL.md)
Recognised as NPL from the `XP_` file name or page-1 text (DOI, ISO/IEC, the EPO stamp), which turns on the NPL rules and keeps claims and drawing sheets off (ADR-0056). Born-digital papers keep their own text; headings, bold and monospace come from the PDF fonts (ADR-0047).

### `paper-2col` — IEEE-style two-column papers (samples: XP_32617066 ICASSP, XP_11856392 IEEE Access, and others)
- Roman section numbers (`I. INTRODUCTION`, `II-B`), `Abstract—`/`Index Terms—` run-in, numbered equations, running headers (`VOLUME 9, 2021`), 5-digit page numbers, footnotes at column bottoms.
- **0.6.0:** `[[section N]]`, `[[abstract]]`, `[[keywords]]`, `[[references]]` (ADR-0047); journal headers/footers and page numbers removed and used as labels (ADR-0048); footnotes out of the flow (ADR-0049); multi-line formulas as one region (ADR-0051); TeX accents joined (ADR-0050).

### `paper-1col` — Springer / MDPI single-column papers (samples: XP_36894465 Springer, XP_93277307 MDPI, XP_35529167, XP_55895520)
- Decimal sections to 3 levels, `n of m` page numbers (MDPI), long reference lists (`References 1.` run in), algorithms, figures exported as cropped Word pages (hidden text).
- **0.6.0:** as `paper-2col`; hidden clipped text skipped (`raster::clipped_away`); algorithms in monospace as `[[code]]` (ADR-0053); flowcharts in figures as mermaid only when obvious (ADR-0042, NPL rule).

### `paper-scan` — scanned papers (samples: XP_2464573 and two others; iText-wrapped, EPO stamp `XP-002464573` on page 1)
- **0.6.0:** OCR'd like patent scans, with deskew; the EPO stamp tagged `[[epo stamp]]` (ADR-0054). No font information, so headings only from numbering and layout.

### `standard` — ISO/IEC and 3GPP standards (samples: XP_30277541 ISO/IEC with XML schemas, XP_51475140 3GPP, XP_30303268; tagged Word PDFs)
- Clause numbering to 4–5 levels, tables of contents with dot leaders, bitstream syntax tables (`for (…) {`, `16 uimsbf`) in ordinary fonts, ruled tables, the `downloaded by EPO` stamp line.
- **0.6.0:** `[[contents]]` with dot-leader lines never code (ADR-0054/0060); syntax tables as `[[code]]` (header row `Syntax`/`Descriptor`/`Mnemonic`, ADR-0054/0060); ruled tables as pipe tables, continued across pages (ADR-0055); XML in monospace as code (ADR-0053).

### `thesis`, `book`, `datasheet` (samples: XP_11513322 thesis 235 pp., a book 215 pp., two datasheets 278/384 pp.)
- Long documents with front matter, chapter headings, tables, figures, register tables (datasheets).
- **0.6.0:** generic NPL rules; checked by sampled pages and the regression run only. Rule-bordered running headers (ADR-0060) must not swallow a thesis's `Abstract` heading (fixed by the recurring-words check).

## Cross-cutting observations
1. Two kinds of paragraph-number placement: **inline** (DE, US A1, EP texts) and **hanging margin column** (KR, WO). Both must end up at the start of the paragraph in the text.
2. Paragraph-number format: `[\d{2,5}]` with leading zeros, WO-style `[48]` without leading zeros, and JP-style `【0001】` (full-width brackets, possibly full-width digits). Normalize full-width digits; check the sequence is monotonic. FR also has inline citation numbers `[1]` that are *not* paragraph numbers (inside the text, not at paragraph start).
3. Pages that are mostly drawings appear in every publication (often >40% of pages). Light OCR only (reference numerals, "FIG. n").
4. Front pages are dense bibliographic layouts (INID codes), so use generic OCR, not the body template.
5. Two page-number systems coexist (CN: per section + overall; US: column numbers only; WO: centred top). Decided: the main printed page number, `[[col. N]]` where columns are numbered (ADR-0017, ADR-0032).
6. Scans differ in quality more than in layout: skew and borders (old US), dithering (WO), an old OCR layer (US A1), text drawn over a scan (edrex). Each is handled by a page-level step before layout (deskew, thickening, stripping, overlay merge), not by a template.
7. Headers and footers come in three shapes: one line with a number (patents), journal lines in the corners (papers), multi-line blocks set off by a rule (forms). Each has its own document-level rule (ADR-0027, 0048, 0060), all requiring recurrence on other pages.

## Templates and classifier: still not needed (Phase 9 re-check, 2026-11-29; ADR-0027)
ADR-0027 said: generic rules first; a template only for a layout the generic rules get wrong, the classifier with the first template; re-check after the PaddleOCR layouts and with the regression corpus. Result of the re-check:
- **Gates:** all 14 `layout_eval.sh` sets pass (word F1 0.958–1.000) on 9 layouts (EP A1/B1 scan and born-digital, DE U1 both, US B2, US A1, dithered WO, KR/CN/JP with PaddleOCR, CN/JP born-digital).
- **Regression corpus:** the whole corpus (patents, file-wrapper documents, edrex, NPL) runs without a failure; every remaining error class in Open items (Korean line joins, `log₂`, struck-through text, vertical JP) is a reading or language problem, not a layout a template would fix.
- **What would change the answer:** a layout whose reading order the generic rules get wrong for a whole family (not a page), e.g. vertical JP/zh text, or a three-column layout. Then a template for that family, chosen by the document kind or a page-1 cue, as ADR-0011 described.
