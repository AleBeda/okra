# Patent layout catalogue

Source: the samples in `tests/corpus/` (gitignored); second batch (us-app, ep-a-b, fr-a, jp-a, tw-b) added 2026-11-26. First survey on 2026-11-25 from low-resolution page renders. Pixel/fraction coordinates still need to be measured (Phase 1, eval harness).

Fields per layout: columns · line numbers · paragraph numbers · page number · header/footer · classifier cues · pitfalls.

## Publications (template candidates, ADR-0011)

### `us-grant` — US B1/B2 (sample: US_9977536_B2, 55 pp.)
- Page structure: front page (bibliographic data + abstract + figure), references continued (p.2, 2 columns), drawing sheets (pp.3–33, header "U.S. Patent · date · Sheet n of m · US x,xxx,xxx B2"), then description + claims in **2 columns** (pp.34–55).
- **Line numbers in the gutter**, every 5 lines (5…65), sitting very close to the end of the left column's lines (e.g. "transmits 35 communication"). A crop at the gutter centre is not enough: they need removing by position/shape (narrow band, right-aligned small integers).
- **No paragraph numbers** (US grants don't use them; US A1 applications do; no sample yet).
- Page reference = **column numbers** printed above each column (5, 6, …); header "US 9,977,536 B2". There is no conventional page number.
- Pitfall: the page image is 2560×3300 (US Letter) stretched onto an A4 page → **non-square pixels** (310×282 dpi). Resample to square pixels before OCR.

### `de-u-b` — DE U1 (likely also DE A1/B4) (sample: DE_202013012697_U1, 66 pp.)
- Front page: bibliographic block + abstract + figure. Body: **2 columns**, then drawings ("Figur n").
- **No line numbers.**
- Paragraph numbers **inline, bold**, `[0016]` (4 digits, leading zeros) at the start of each paragraph.
- Header "DE 20 2013 012 697 U1 2018.09.13"; footer page number "3/66". Centred section headings ("Vorteilhafte Wirkungen").
- Language: German.

### `kr-b` — KR B1 (sample: KR_101444091_B1, 56 pp.)
- **Single column** body; drawings at the end ("도면n").
- No line numbers.
- Paragraph numbers `[0015]` in a **hanging left-margin column**, separated from the text by a wide gap. Pitfall: generic column detection would mistake it for a 2-column layout. The number must be joined to the start of its paragraph.
- Header right "등록특허 10-1444091". Section headings in a decorative/italic font.
- Language: Korean (with embedded Latin terms).

### `wo-a1` — WO A1 pamphlet (samples: WO_2015020283_A1 in Korean, 71 pp.; EP17830981 A1PAMPHLET in Japanese, 65 pp.)
- Front page: bilingual bibliographic block (English + publication language), abstract, figure, barcode. Body: **single column**; drawings; an international search report at the end (English, tabular forms).
- No line numbers.
- Paragraph numbers in a **hanging left column**, written `[48]`: **no leading zeros**, variable digits (the brief assumed 2–5 digits with leading zeros). The JP pamphlet uses `[0001]` 4-digit style.
- Header: centred page number "5"; left "WO 2015/020283", right "PCT/KR2013/011885".
- Language: publication language (here ko, ja). The front page is partly English.

### `cn-b` — CN B (sample: CN_110262743_B, 63 pp.; **born-digital**, ADR-0015)
- **Single column**; claims are numbered "16." (no brackets); the description uses `[0001]` (to be confirmed on later pages).
- No line numbers.
- Header: "CN 110262743 B · 权利要求书 (section name) · 3/3页" (page within section); footer: overall page number "4".
- Language: zh-Hans. Text layer extractable → ground truth for OCR evaluation (raster copy in `tests/derived/`).

### `us-app` — US A1 application (sample: US_20100282467_A1, 46 pp.; scan with an existing invisible OCR layer)
- Body in **2 columns**; paragraph numbers **inline, bold**, `[0152]`. No line numbers.
- Header "US 2010/0282467 A1 · page number (centre) · date". Drawing sheets "Patent Application Publication · date · Sheet n of m".
- Chemistry content: structural formulas, tables (TABLE 4/5), sub/superscripts. Expect lower OCR quality on tables and formulas.
- Page image is 2560×3300 (US Letter) on a Letter page here, so the pixels are square (unlike the US B2 sample).
- Has an invisible OCR text layer (Courier, ImageMagick producer), so it's a test case for stripping and re-OCRing (ADR-0002).

### `ep-a-b` — EP A1 / B1 (samples: EP3614251 A1 and B1 in `gt/`, **born-digital**, 59/60 pp.; raster copies in `tests/derived/`)
- Body in **2 columns** with **gutter line numbers** every 5 lines (5…55); paragraph numbers inline `[0027]`.
- Column numbers at the top of each column ("5 · EP 3 614 251 A1 · 6"), page number at the bottom centre.
- Born-digital, so ADR-0015 applies (extract, don't OCR). The raster copies are the best 2-column + gutter-line-number test with exact ground truth.
- Same application as the EP19193791 file wrapper in the corpus.

### `fr-a` — FR A1 (sample: FR_3147484_A1, 21 pp.; scan)
- **Single column**; paragraph numbers `[0001]` in a **hanging left column** (KR-like false 2-column risk). No line numbers.
- Page number at the top centre. Bold centred headings ("Description", "Etat de la technique").
- French, with chemical formulas (sub/superscripts) and bracketed citation numbers `[1]`, which look like paragraph numbers but sit inside the text.

### `jp-a` — JP A (sample: JP2024177045A in `gt/`, **born-digital**, 22 pp.; raster copy in `tests/derived/`)
- **Single column**, horizontal text.
- Paragraph numbers in **full-width lenticular brackets** on their own line: `【０００１】`/`【0001】`. Claims `【請求項１】`, sections `【技術分野】` etc. The brief's assumption of square brackets doesn't hold for JP; the paragraph-number rule must accept `【…】` (and full-width digits).
- **Line numbers in the right margin** every 10 lines (10, 20, …, 50).
- Header "(4) JP 2024-177045 A 2024.12.19"; page marker in parentheses "(4)".
- Born-digital text has no ToUnicode on some fonts (pdffonts "uni no"), but pdftotext still extracts correctly.

### `tw-b` — TW B (samples: TW_I611548_B (EPO copy) and TW_I611548_B_tipo (TIPO copy), 58 pp.; same scan, different packaging: EPO = indexed images, TIPO = CCITT bilevel)
- **Single column** horizontal zh-Hant; no paragraph numbers or line numbers in this sample.
- Front page bilingual (Chinese + English abstract). **Drawings come right after the front page** (pp. 2+), many landscape with sideways labels (`【圖17】`), then the description.
- Header "I611548" left, an amendment date right ("106年06月29日 修正", ROC calendar). Footer "第 19 頁(發明說明書)" (page within section) plus TIPO admin text ("105132403 表單編號 A0202").

## File-wrapper documents (generic OCR, ADR-0016)
Seen in EP17830981 and EP19193791 (EPO register downloads, with `toc.xml` listing date/type/file):
- **DESC / CLMS / EDREX / EDREXFINAL** (applicant-typed texts): single column, often `[0001]` paragraph numbers inline, sometimes with a page number at the top. Fairly regular, the best candidates for a later template.
- **HWA / ABEX** (amended text with annotations): underlining and strike-through. Struck-through text will be OCR'd like normal text (accepted limitation for generic OCR).
- **DRAW**: drawing sheets (figure labels, reference numerals; may be rotated 90°).
- **1503 / 1703 / ISRTRAN / IPRPTRAN / 2001 / 2906**: EPO forms and communications (tables, boxed fields, small fonts).
- **WOREPLY / EXRE3**: attorney letters (letterhead, single column).
- **PRIODOC**: priority document (here a Korean application with a KIPO certificate page and seals).

## Cross-cutting observations
1. Two kinds of paragraph-number placement: **inline** (DE, US A1, EP texts) and **hanging margin column** (KR, WO). Both must end up at the start of the paragraph in the text.
2. Paragraph-number format: `[\d{2,5}]` with leading zeros, WO-style `[48]` without leading zeros, and JP-style `【0001】` (full-width brackets, possibly full-width digits). Normalize full-width digits; check the sequence is monotonic. FR also has inline citation numbers `[1]` that are *not* paragraph numbers (inside the text, not at paragraph start).
3. Pages that are mostly drawings appear in every publication (often >40% of pages). Light OCR only (reference numerals, "FIG. n").
4. Front pages are dense bibliographic layouts (INID codes), so use generic OCR, not the body template.
5. Two page-number systems coexist (CN: per section + overall; US: column numbers only; WO: centred top). Which one goes into the .txt page markers needs an owner decision (see PROGRESS open items).
