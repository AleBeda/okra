# okra — measured performance

Results of okra 0.20.0, measured on 24 December 2026. This page reports what was measured, not how okra works; the method of each measurement is described in one line so the numbers can be read correctly.

## Accuracy on scans of known text

**Method.** Born-digital publications (whose PDF carries the exact text) were rendered to image-only PDFs at 300 dpi, so okra had to OCR every page; okra's text of the scan was compared with the publication's own text. *Word F1* is the share of words read correctly, balancing missing and extra words (1.0 = every word right).

| Language | Publications | Pages | Word F1 |
|---|---|---|---|
| German | DE102023107060A1, DE102023124586A1 | 142 | 0.977, 0.988 |
| English (EP B1 with German and French claims) | EP1058924B1, EP1725046B1 | 178 | 0.979, 0.948 |
| German (EP B1) | EP4290319B1 | 22 | 0.989 |
| Chinese, simplified (HK publications) | HK40068085A, HK40075306B | 78 | 0.995, 0.984 |
| Japanese | JP2025502847A, JP7605548B1, JP7698797B2 | 78 | 0.974, 0.931, 0.974 |
| Korean | KR20240162524A, KR20250043401A, KR20250078468A | 117 | 0.989, 0.993, 0.991 |

Whole publications, including front pages, tables, formulas and drawing sheets; formulas and tables lower the scores of the EP B1 and Japanese publications.

Against the office's own text instead of the PDF's (the publication's full text as the office publishes it in XML):

| Language | Publications | Pages | Word F1, whole text | Word F1, claims | Claims found |
|---|---|---|---|---|---|
| French (EP, image-only copies as above) | EP3382266B1, EP3695068B1, EP3802472B1, EP4024803A1 | 77 | 0.960, 0.935, 0.962, 0.950 | 0.988, 0.976, 0.990, 0.991 | 49 of 49 |
| Chinese, traditional (TW, real scans) | TW202014437A, TWI938972B, TWI943514B, TWI946097B | 238 | 0.997, 0.972, 0.975, 0.979 | 1.000 in all four | 64 of 64 |

For traditional Chinese the score is per character (Chinese is written without spaces between words), counting the Chinese characters only. The whole-text scores leave out okra's drawing sheets; okra's front page keeps bibliographic lines the XML holds only as codes, which costs some precision.

## Robustness to scan artefacts

**Method.** A sample of ten description pages per language (French: six, from one publication; formula pages excluded) was rendered as an image-only copy, clean and with one artefact at a time, and scored as above:

- **Skew:** the page turned by 1°, 2° or 4° on the scanner glass.
- **Resolution:** scanned at 200, 150, 120 or 75 dpi instead of 300.
- **Noise:** random black pixels, 1, 4 or 16 per character of text, on scans at 300, 150 and 120 dpi.
- **Dust and scratches:** dark specks of many sizes, small clusters, fibres and thin curved scratches, light, medium or heavy (medium ≈ a badly kept scanner glass; heavy adds specks up to the size of a letter and wider scratches crossing the text), on scans at 300 and 150 dpi.
- **Distortion:** wavy and slightly barrel-shaped lines, mild or strong (strong ≈ the curl of a book page).
- **JPEG:** compressed at quality 30 or 15.
- **Fax:** black and white only, at 200 dpi.


**What the artefacts look like.** The same four lines of the English sample (EP 1 058 924 B1, page 4, 30 × 17 mm), as each variant was made, shown at the scale of 300 dpi (lower resolutions enlarged without smoothing, so their pixels show). Dust, noise and scratches fall at random over the page, so a crop this small shows only some of them.

| Artefact | | | | |
|---|---|---|---|---|
| Original (300 dpi) | ![The original: four lines of text, clean](perf/artefacts/clean-0.png) | | | |
| Skew | 1°<br>![Skew, 1°](perf/artefacts/skew-1.png) | 2°<br>![Skew, 2°](perf/artefacts/skew-2.png) | 4°<br>![Skew, 4°](perf/artefacts/skew-4.png) |  |
| Resolution | 200 dpi<br>![Resolution, 200 dpi](perf/artefacts/dpi-200.png) | 150 dpi<br>![Resolution, 150 dpi](perf/artefacts/dpi-150.png) | 120 dpi<br>![Resolution, 120 dpi](perf/artefacts/dpi-120.png) | 75 dpi<br>![Resolution, 75 dpi](perf/artefacts/dpi-75.png) |
| Noise, 300 dpi | 1×<br>![Noise, 300 dpi, 1×](perf/artefacts/noise-1.png) | 4×<br>![Noise, 300 dpi, 4×](perf/artefacts/noise-4.png) | 16×<br>![Noise, 300 dpi, 16×](perf/artefacts/noise-16.png) |  |
| Noise, 150 dpi | 1×<br>![Noise, 150 dpi, 1×](perf/artefacts/noise150-1.png) | 4×<br>![Noise, 150 dpi, 4×](perf/artefacts/noise150-4.png) | 16×<br>![Noise, 150 dpi, 16×](perf/artefacts/noise150-16.png) |  |
| Noise, 120 dpi | 1×<br>![Noise, 120 dpi, 1×](perf/artefacts/noise120-1.png) | 4×<br>![Noise, 120 dpi, 4×](perf/artefacts/noise120-4.png) | 16×<br>![Noise, 120 dpi, 16×](perf/artefacts/noise120-16.png) |  |
| Dust and scratches, 300 dpi | light<br>![Dust and scratches, 300 dpi, light](perf/artefacts/dirt-1.png) | medium<br>![Dust and scratches, 300 dpi, medium](perf/artefacts/dirt-2.png) | heavy<br>![Dust and scratches, 300 dpi, heavy](perf/artefacts/dirt-3.png) |  |
| Dust and scratches, 150 dpi | light<br>![Dust and scratches, 150 dpi, light](perf/artefacts/dirt150-1.png) | medium<br>![Dust and scratches, 150 dpi, medium](perf/artefacts/dirt150-2.png) | heavy<br>![Dust and scratches, 150 dpi, heavy](perf/artefacts/dirt150-3.png) |  |
| Distortion | mild<br>![Distortion, mild](perf/artefacts/distortion-1.png) | strong<br>![Distortion, strong](perf/artefacts/distortion-2.png) |  |  |
| JPEG quality | 30<br>![JPEG quality, 30](perf/artefacts/jpeg-30.png) | 15<br>![JPEG quality, 15](perf/artefacts/jpeg-15.png) |  |  |
| Fax (1-bit, 200 dpi) | fax<br>![Fax (1-bit, 200 dpi), fax](perf/artefacts/fax-200.png) |  |  |  |

![Word F1 per language as each artefact gets stronger](perf/degradation.svg)

| Artefact | Level | English | German | French | Chinese (simpl.) | Japanese | Korean |
|---|---|---|---|---|---|---|---|
| clean |  | 0.992 | 0.997 | 0.988 | 0.999 | 0.974 | 0.995 |
| Skew | 1° | 0.992 | 0.996 | 0.987 | 0.999 | 0.974 | 0.995 |
| Skew | 2° | 0.993 | 0.997 | 0.988 | 0.999 | 0.973 | 0.995 |
| Skew | 4° | 0.992 | 0.997 | 0.988 | 0.999 | 0.973 | 0.994 |
| Resolution | 200 | 0.993 | 0.996 | 0.987 | 0.998 | 0.965 | 0.995 |
| Resolution | 150 | 0.992 | 0.996 | 0.987 | 0.997 | 0.942 | 0.993 |
| Resolution | 120 | 0.992 | 0.997 | 0.988 | 0.998 | 0.931 | 0.994 |
| Resolution | 75 | 0.893 | 0.832 | 0.814 | 0.996 | 0.937 | 0.972 |
| Noise, 300 dpi | 1× | 0.987 | 0.947 | 0.978 | 0.999 | 0.969 | 0.993 |
| Noise, 300 dpi | 4× | 0.964 | 0.801 | 0.958 | 0.999 | 0.960 | 0.990 |
| Noise, 300 dpi | 16× | 0.851 | 0.583 | 0.813 | 0.998 | 0.937 | 0.977 |
| Noise, 150 dpi | 1× | 0.815 | 0.682 | 0.813 | 0.997 | 0.945 | 0.985 |
| Noise, 150 dpi | 4× | 0.571 | 0.365 | 0.565 | 0.996 | 0.939 | 0.967 |
| Noise, 150 dpi | 16× | 0.009 | 0.014 | 0.011 | 0.989 | 0.929 | 0.892 |
| Noise, 120 dpi | 1× | 0.737 | 0.621 | 0.731 | 0.996 | 0.939 | 0.972 |
| Noise, 120 dpi | 4× | 0.501 | 0.287 | 0.429 | 0.992 | 0.934 | 0.939 |
| Noise, 120 dpi | 16× | 0.009 | 0.014 | 0.011 | 0.957 | 0.924 | 0.019 |
| Dust and scratches, 300 dpi | light | 0.983 | 0.986 | 0.978 | 0.999 | 0.975 | 0.994 |
| Dust and scratches, 300 dpi | medium | 0.891 | 0.860 | 0.892 | 0.994 | 0.968 | 0.988 |
| Dust and scratches, 300 dpi | heavy | 0.670 | 0.632 | 0.701 | 0.989 | 0.956 | 0.975 |
| Dust and scratches, 150 dpi | light | 0.983 | 0.984 | 0.981 | 0.999 | 0.952 | 0.992 |
| Dust and scratches, 150 dpi | medium | 0.850 | 0.825 | 0.867 | 0.994 | 0.941 | 0.987 |
| Dust and scratches, 150 dpi | heavy | 0.659 | 0.587 | 0.656 | 0.988 | 0.937 | 0.976 |
| Distortion | mild | 0.992 | 0.996 | 0.988 | 0.999 | 0.977 | 0.995 |
| Distortion | strong | 0.948 | 0.988 | 0.925 | 0.999 | 0.690 | 0.625 |
| JPEG quality | 30 | 0.993 | 0.997 | 0.988 | 0.999 | 0.960 | 0.993 |
| JPEG quality | 15 | 0.992 | 0.997 | 0.988 | 0.998 | 0.957 | 0.993 |
| Fax (1-bit, 200 dpi) | fax | 0.992 | 0.995 | 0.984 | 0.999 | 0.954 | 0.992 |

**Summary.** Skew up to 4°, resolution down to 120 dpi, JPEG compression and fax-like black-and-white scans leave accuracy unchanged (Japanese loses about 4 points below 200 dpi). Specks matter only on low-resolution scans of Latin-script text (English, German, French): at 150 dpi and one speck per five characters, 6–12 points are lost; Chinese, Japanese and Korean are unaffected. Strongly curled pages cost Japanese and Korean about a third of the text; other languages keep 92–100%.


## Damaged scans with `--preset accurate`

**Method.** The English, German and French samples above, with the artefacts that cost most, read with `--preset accurate` (okra 0.20.0, 24 December 2026) and compared with the default `--preset fast`. In `accurate`, pages read with low confidence are read a second time with another recogniser; clean pages are read as in `fast`.

![Word F1 with --preset accurate (solid) and --preset fast (dashed) on damaged scans](perf/accurate.svg)

| Artefact | Level | English | German | French |
|---|---|---|---|---|
| Resolution | 200 | 0.993 | 0.996 | 0.987 |
| Resolution | 150 | 0.992 | 0.997 | 0.987 |
| Resolution | 120 | 0.992 | 0.997 | 0.988 |
| Resolution | 75 | 0.893 → **0.964** | 0.832 → **0.869** | 0.814 → **0.900** |
| Noise, 300 dpi | 1× | 0.987 | 0.947 → **0.948** | 0.978 |
| Noise, 300 dpi | 4× | 0.964 → **0.983** | 0.801 → **0.990** | 0.958 |
| Noise, 300 dpi | 16× | 0.851 → **0.987** | 0.583 → **0.987** | 0.813 → **0.978** |
| Noise, 150 dpi | 1× | 0.815 → **0.853** | 0.682 → **0.710** | 0.813 → **0.836** |
| Noise, 150 dpi | 4× | 0.571 → **0.885** | 0.365 → **0.669** | 0.565 → **0.810** |
| Noise, 150 dpi | 16× | 0.009 | 0.014 → **0.177** | 0.011 |
| Noise, 120 dpi | 1× | 0.737 → **0.810** | 0.621 → **0.662** | 0.731 → **0.740** |
| Noise, 120 dpi | 4× | 0.501 → **0.807** | 0.287 → **0.701** | 0.429 → **0.760** |
| Noise, 120 dpi | 16× | 0.009 | 0.014 | 0.011 |
| Dust and scratches, 300 dpi | light | 0.983 → **0.984** | 0.986 → **0.987** | 0.978 |
| Dust and scratches, 300 dpi | medium | 0.891 → **0.943** | 0.860 → **0.937** | 0.892 → **0.906** |
| Dust and scratches, 300 dpi | heavy | 0.670 → **0.921** | 0.632 → **0.886** | 0.701 → **0.885** |
| Dust and scratches, 150 dpi | light | 0.983 | 0.984 → **0.985** | 0.981 |
| Dust and scratches, 150 dpi | medium | 0.850 → **0.900** | 0.825 → **0.829** | 0.867 → **0.873** |
| Dust and scratches, 150 dpi | heavy | 0.659 → **0.833** | 0.587 → **0.598** | 0.656 → **0.704** |

One value per cell where both presets read the same; otherwise fast → **accurate**. Noise 16× at 150 and 120 dpi leaves too little readable text to trigger the second reading. `accurate` takes about as long as `fast` on clean scans and up to about three times as long on scans damaged throughout.

For real old and damaged scans (typewritten pages, faint copies, a search report, typed equations, drawn formulas), with the page beside okra's text, from pages read almost as well as clean ones to pages beyond reach, see [Old and damaged scans](SHOWCASE.md#old-and-damaged-scans) in the showcase.

## Claims

**Method.** The number of claims okra marks in its text output, compared with the true number counted by hand, on scanned and born-digital documents from the EP register (claims, amended claims with annotations, texts intended for grant, claims translations, WO pamphlets) and on FR, HK, KR, TW and US publications.

| Documents | Claims | Found exactly |
|---|---|---|
| 26 | 664 | 26 of 26 documents, 664 of 664 claims |

## Reference signs on drawing sheets

**Method.** The share of the reference signs named in a description that okra lists on the drawing sheets of the same document. A sign is a number of two to four digits, perhaps with a letter, that the description puts after a word three times or more (`valve 12`), mostly after the same one; numbers of claims, figures, examples, sequences and sizes do not count (they did in the figures published with 0.20.8, which were therefore lower: 69 % where this table has 74). Some signs stand only on sheets that the document does not hold, so 100 % is out of reach. Patent publications and register documents of the local corpus with at least six signs; measured on 1 January 2027.

With the default `--preset fast`:

| Documents | Number | Sheets | Signs listed, 0.20.6 | 0.20.7 | 0.20.8 | Next release |
|---|---|---|---|---|---|---|
| Scanned, Latin script (English, German, French …) | 263 | 3,504 | 41 % | 72 % | 75 % | **76 %** |
| Scanned, Chinese, Japanese, Korean | 72 | 783 | 71 % | 71 % | 72 % | **78 %** |
| Born-digital, Latin script | 25 | 338 | 23 % | 43 % | 78 % | **81 %** |
| Born-digital, Chinese, Japanese, Korean | 25 | 243 | 66 % | 66 % | 68 % | **72 %** |
| All | 385 | 4,868 | 46 % | 69 % | 74 % | **76 %** |

Drawing sheets with their figure number, all documents of the corpus (6,199 sheets): 57 % with 0.20.6, 72 % with 0.20.7, **82 %** with 0.20.8 and after it; Korean scans (225 sheets) 76 % with 0.20.8, **92 %** after it.

With `--preset accurate`, every fifth of these documents (73, with 908 to 944 sheets):

| | 0.20.8, `fast` | 0.20.8, `accurate` | Next release, `fast` | Next release, `accurate` |
|---|---|---|---|---|
| Signs listed | 72 % | 77 % | 74 % | **84 %** |
| Sheets with their figure number | 84 % | 83 % | 86 % | **89 %** |

On documents with many drawings `accurate` takes about a fifth more processor time than it did with 0.20.8, and a tenth more elapsed time.

## Speed

**Method.** The 195 documents (6,741 pages: patent publications, register documents, non-patent literature) of the regression corpus at release 0.14.0 processed one document at a time with the default settings and the text and Markdown outputs, on a MacBook Pro with an Apple M3 Max (14 cores, 36 GB); per page type, the documents made only of that type (mixed documents left out). okra 0.14.0 and 0.7.1 were measured on 13 December 2026, okra 0.15.0 on 15 December, okra 0.16.0 on 18 December, okra 0.17.0 on 20 December, okra 0.18.0 on 21 December, okra 0.19.0 on 23 December, okra 0.20.0 on 24 December, on the same machine.

| Page type | Documents | Pages | Pages per second, 0.20.0 | 0.19.0 | 0.18.0 | 0.17.0 | 0.16.0 | 0.15.0 | 0.14.0 | 0.7.1 |
|---|---|---|---|---|---|---|---|---|---|---|
| Born-digital patent documents (text taken from the PDF) | 4 | 109 | 109 | 99 | 109 | 109 | 109 | 109 | 109 | 136 |
| Born-digital literature (papers, books, datasheets, standards) | 13 | 1,045 | 124 | 124 | 124 | 126 | 129 | 136 | 134 | 156 |
| Scanned patent documents, Latin script (OCR) | 118 | 2,813 | 2.9 | 2.9 | 3.0 | 3.0 | 3.2 | 3.1 | 3.0 | 3.2 |
| Scanned patent documents, Chinese, Japanese, Korean (OCR) | 19 | 1,017 | 1.9 | 1.9 | 1.2 | 1.2 | 1.2 | 1.2 | 1.2 | 1.2 |

Born-digital documents take a fraction of a second each; their rates move with small fixed costs (loading, the outputs) more than with the pages. With `--npl-figure-charts` (and Mermaid charts on), the figures of born-digital literature are also read by OCR to find charts: those 13 documents then take about 125 seconds instead of 8 (about 8 pages per second). Without it (the default since 0.15.0), `--mermaid` adds little to them.

The same work takes about five times longer on a Windows 11 ThinkPad laptop (measured with okra 0.6.2).

## Memory

**Method.** The most memory okra held at any moment (its peak), on the same machine as above (not measured on Windows and Linux). Before and after the changes of releases 0.20.2 (formulas) and 0.20.3 (the rest), measured on 26 and 27 December 2026; the texts are the same.

| Work | Before | After |
|---|---|---|
| One Chinese, Japanese or Korean scan (four scans) | 3.3 to 3.6 GB | **2.3 to 2.7 GB** |
| Six scans in four languages, one after another | 12.7 GB | **5.5 GB** |
| … then waiting for new files | 12 GB | **0.6 GB** |
| A 10-page scan with formulas read as LaTeX (`--latex`) | 5.5 GB | **3.9 GB** |

## Reproducing

The figures come from `scripts/degrade.sh` (the artefact series, chart data; `PRESET=accurate` for the accurate preset), `scripts/performance_charts.py` (the charts and tables; `--accurate` for the accurate preset's), `scripts/artefact_thumbs.sh` (the thumbnails) and `scripts/regress.sh` (claims and speed) and `scripts/signs_eval.py` (reference signs); they need the local test corpus, which is not public.
