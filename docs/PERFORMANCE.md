# okra — measured performance

Results of okra 0.7.1, measured on 1 December 2026. This page reports what was measured, not how okra works; the method of each measurement is described in one line so the numbers can be read correctly.

## Accuracy on scans of known text

**Method.** Born-digital publications (whose PDF carries the exact text) were rendered to image-only PDFs at 300 dpi, so okra had to OCR every page; okra's text of the scan was compared with the publication's own text. *Word F1* is the share of words read correctly, balancing missing and extra words (1.0 = every word right).

| Language | Publications | Pages | Word F1 |
|---|---|---|---|
| German | DE102023107060A1, DE102023124586A1 | 142 | 0.978, 0.992 |
| English (EP B1 with German and French claims) | EP1058924B1, EP1725046B1 | 178 | 0.976, 0.954 |
| German (EP B1) | EP4290319B1 | 22 | 0.959 |
| Chinese, simplified (HK publications) | HK40068085A, HK40075306B | 78 | 0.997, 0.970 |
| Japanese | JP2025502847A, JP7605548B1, JP7698797B2 | 78 | 0.961, 0.918, 0.968 |
| Korean | KR20240162524A, KR20250043401A, KR20250078468A | 117 | 0.989, 0.981, 0.992 |

Whole publications, including front pages, tables, formulas and drawing sheets; formulas and tables lower the scores of the EP B1 and Japanese publications.

## Robustness to scan artefacts

**Method.** A sample of ten description pages per language (French: six, from one publication; formula pages excluded) was rendered as an image-only copy, clean and with one artefact at a time, and scored as above:

- **Skew:** the page turned by 1°, 2° or 4° on the scanner glass.
- **Resolution:** scanned at 200, 150 or 120 dpi instead of 300.
- **Noise:** random black specks, one per 20, 5 or 1 characters of text, on scans at 300, 150 and 120 dpi.
- **Distortion:** wavy and slightly barrel-shaped lines, mild or strong (strong ≈ the curl of a book page).
- **JPEG:** compressed at quality 30 or 15.
- **Fax:** black and white only, at 200 dpi.

![Word F1 per language as each artefact gets stronger](perf/degradation.svg)

| Artefact | Level | English | German | French | Chinese (simpl.) | Japanese | Korean |
|---|---|---|---|---|---|---|---|
| clean |  | 0.991 | 0.997 | 0.982 | 0.999 | 0.969 | 0.995 |
| Skew | 1° | 0.992 | 0.996 | 0.982 | 0.999 | 0.970 | 0.995 |
| Skew | 2° | 0.992 | 0.997 | 0.983 | 0.999 | 0.970 | 0.995 |
| Skew | 4° | 0.992 | 0.997 | 0.982 | 0.999 | 0.969 | 0.994 |
| Resolution | 200 | 0.993 | 0.996 | 0.981 | 0.998 | 0.959 | 0.995 |
| Resolution | 150 | 0.991 | 0.996 | 0.982 | 0.997 | 0.940 | 0.993 |
| Resolution | 120 | 0.991 | 0.997 | 0.982 | 0.998 | 0.936 | 0.993 |
| Noise, 300 dpi | 1/20 | 0.991 | 0.995 | 0.982 | 0.999 | 0.972 | 0.996 |
| Noise, 300 dpi | 1/5 | 0.991 | 0.987 | 0.981 | 0.999 | 0.972 | 0.995 |
| Noise, 300 dpi | 1/1 | 0.986 | 0.947 | 0.972 | 0.999 | 0.968 | 0.993 |
| Noise, 150 dpi | 1/20 | 0.978 | 0.981 | 0.974 | 0.999 | 0.956 | 0.992 |
| Noise, 150 dpi | 1/5 | 0.944 | 0.911 | 0.878 | 0.999 | 0.942 | 0.993 |
| Noise, 150 dpi | 1/1 | 0.809 | 0.678 | 0.809 | 0.997 | 0.943 | 0.985 |
| Noise, 120 dpi | 1/20 | 0.978 | 0.966 | 0.964 | 0.999 | 0.943 | 0.994 |
| Noise, 120 dpi | 1/5 | 0.935 | 0.886 | 0.918 | 0.998 | 0.935 | 0.992 |
| Noise, 120 dpi | 1/1 | 0.729 | 0.561 | 0.727 | 0.996 | 0.936 | 0.972 |
| Distortion | mild | 0.991 | 0.996 | 0.983 | 0.999 | 0.976 | 0.995 |
| Distortion | strong | 0.944 | 0.988 | 0.925 | 0.999 | 0.686 | 0.624 |
| JPEG quality | 30 | 0.992 | 0.997 | 0.982 | 0.999 | 0.966 | 0.993 |
| JPEG quality | 15 | 0.992 | 0.997 | 0.982 | 0.998 | 0.966 | 0.993 |
| Fax (1-bit, 200 dpi) | fax | 0.992 | 0.995 | 0.979 | 0.999 | 0.953 | 0.991 |

**Summary.** Skew up to 4°, resolution down to 120 dpi, JPEG compression and fax-like black-and-white scans leave accuracy unchanged (Japanese loses about 3 points below 200 dpi). Specks matter only on low-resolution scans of Latin-script text (English, German, French): at 150 dpi and one speck per five characters, 6–12 points are lost; Chinese, Japanese and Korean are unaffected. Strongly curled pages cost Japanese and Korean about a third of the text; other languages keep 92–100%.

## Claims

**Method.** The number of claims okra marks in its text output, compared with the true number counted by hand, on scanned and born-digital documents from the EP register (claims, amended claims with annotations, texts intended for grant, claims translations, WO pamphlets) and on FR, HK, KR, TW and US publications.

| Documents | Claims | Found exactly |
|---|---|---|
| 25 | 651 | 25 of 25 documents, 651 of 651 claims |

## Speed

**Method.** The full local test corpus (132 documents, 5,426 pages: patent publications, register documents, non-patent literature) processed with the text and Markdown outputs on, on a MacBook Pro with an Apple M3 Max (14 cores, 36 GB).

| Page type | Pages per second |
|---|---|
| Born-digital pages (text taken from the PDF) | about 18 |
| Scanned pages, Latin script (OCR) | about 3.3 |
| Scanned pages, Chinese, Japanese, Korean (OCR) | about 1 |

The same work takes about five times longer on a Windows 11 ThinkPad laptop (measured with okra 0.6.2).

## Reproducing

The figures come from `scripts/degrade.sh` (the artefact series, chart data), `scripts/performance_charts.py` (the chart and the robustness table) and `scripts/regress.sh` (claims and speed); they need the local test corpus, which is not public.
