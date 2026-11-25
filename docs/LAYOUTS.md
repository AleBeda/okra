# Patent layout catalogue

Source: the samples in `tests/corpus/` (gitignored). First survey on 2026-11-25 from low-resolution page renders. Pixel/fraction coordinates still need to be measured (Phase 1, eval harness).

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
2. Paragraph-number format: `[\d{2,5}]` with leading zeros, **and** WO-style `[48]` without leading zeros. Regex: `\[\d{1,5}\]`, plus checking the sequence is monotonic.
3. Pages that are mostly drawings appear in every publication (often >40% of pages). Light OCR only (reference numerals, "FIG. n").
4. Front pages are dense bibliographic layouts (INID codes), so use generic OCR, not the body template.
5. Two page-number systems coexist (CN: per section + overall; US: column numbers only; WO: centred top). Which one goes into the .txt page markers needs an owner decision (see PROGRESS open items).
