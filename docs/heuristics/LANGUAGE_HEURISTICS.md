# Languages: which OCR model reads each document, page and paragraph

A record of every heuristic tried for deciding the language okra reads a scanned document, page
or paragraph in, in the order tried, with its measured effect and whether it was kept (owner,
2026-12-14). Compiled from the decision records (ADR-0021, ADR-0072, ADR-0093, ADR-0100,
ADR-0149, ADR-0155, ADR-0156) and PROGRESS.
Keep it up to date: add a row for every heuristic tried, kept or not.

## Scope and how effects were measured

- **The problem:** each OCR model reads one language (Tesseract's English, German, French;
  PaddleOCR's and Tesseract's Korean, Japanese, simplified and traditional Chinese). Read with the
  wrong one, a page is garbage: Korean read with the English model gives `®CH &t 9l =&` for
  `대한민국특허청`. Documents also mix languages: a Korean WO pamphlet ends with an English search
  report, an English EP B1 with its claims in German and French, a Korean drawing sheet puts
  Latin step numbers beside Korean labels.
- **Three levels:** the document's language (a prior), each page's (OCR model per page), and
  each paragraph's (Latin languages only). Born-digital text needs none of this: its characters
  are in the PDF. `-l CODE` forces one language for every page.
- **Where the rules are:** all decisions are pure functions in `src/pipeline/lang.rs` (owner,
  ADR-0021); the pipeline gathers the evidence (file name, page-1 text, scripts, text samples)
  and logs the decision with it (`okra.log`: `language kor (office KR (file name); …)`,
  `pages in another language: p13 eng`).
- **Measured with:** the corpus's front and body pages (59 files at first, `examples/lang_detect.rs`,
  `--pages` for each page's script and language), image-only copies of 13 born-digital
  publications scored against their own text (`examples/ocr_eval`), `okra compare` against the
  EPO's XML (EP 0 000 655 B1), and the corpus regression (`scripts/regress.sh`).
- **Not measured:** how many pages get the wrong language. There is no reference of page
  languages yet; the errors below were found by the owner or by chance (see *Open*).

## The heuristics, in order

| # | Heuristic | Effect (measured or observed) | Kept? |
|---|---|---|---|
| 1 | **The office in the file name decides** for national offices (KR Korean, JP Japanese, CN simplified Chinese, TW traditional, DE German, FR French, US English); not EP, WO, PCT, which publish in several languages | All 59 corpus files of the time decided right | Kept; extended (#15, #17) |
| 2 | … **the office on page 1** (the first publication number, read by the English model even on Asian front pages: `CN 110262743 B`, `WO 2015/020283`) decides too | File-wrapper documents cite others on page 1 (an English search report cites `JP2017/025880`, an English abstract a DE document) | Narrowed: a hint only, choosing traditional Chinese when the script is Han |
| 3 | **The script of a body page** (Tesseract OSD) decides when the office doesn't; at 300 dpi | Korean pages read `Other` at confidence 0.02 (noise) | Changed: OSD at 150 dpi (Korean 0.2–0.7, Latin about 2, drawing sheets about 0), answers below 0.1 ignored |
| 4 | … **not page 1**: bilingual front pages (English bibliographic data) | OSD read `Latin` on the Korean and Japanese WO pamphlets' first pages; page 4 was right in all 6 test documents | Kept |
| 5 | **Statistical language** (`whatlang`) of an OCR'd body text separates English, German and French | — | Kept |
| 6 | **English by default** | — | Kept, as the last resort |
| 7 | **Each page checked against the document**: a page whose own script (OSD) differs switches to that script's language; page 1 always keeps the document's | A Korean WO's English search report read in English | Kept; narrowed (#8, #13, #18) |
| 8 | … **to a CJK script only at OSD confidence 0.5 or more** (to Latin at 0.1) | Drawing sheets read `Japanese` at 0.18–0.25 in US, DE and Korean WO documents; a US sheet went to the Japanese model (garbage). After: US B2 and A1 English throughout, the Korean WO 52 Korean and 19 English pages | Kept |
| 9 | **A vote of up to five pages** when the body page's OSD is unsure (below 0.1): the script two thirds agree on, three votes at least | Image-only copies of Korean publications (no office in the name): read as English before, character F1 0.22–0.37 → 0.98–0.99 | Kept |
| 10 | **The middle band of a middle page** (25–75 % of its height; owner): the description, without the header, footer and their Latin text | The Korean copies decided from one page (the vote no longer needed for them) | Kept |
| 11 | **Traditional or simplified Chinese by the characters**: the band read once with the full Chinese model, 38 pairs written differently (這/这, 個/个, 們/们 …), three telling characters at least, twice as many of one kind; else the office as before | TW utility models (`TWM…`, no office decided from the name then) read as traditional, had been simplified; slower (medium model) | Kept |
| 12 | **A CJK document's page whose own text lies over scanned figures keeps the document's language** | JP 7674683 B2: OSD read two sheets as English (flowcharts' Latin step numbers and `Yes`/`No`) | Kept |
| 13 | **A paragraph's own language** (Latin pages, not drawing sheets): a paragraph of 12 words or more that whatlang finds reliably (confidence 0.8) to be another of English, German, French is read again from its area with that model; kept if that reading is that language too | EP 0 000 655 B1 against the EPO's XML: differences 77 → 28, agreement 93.9 → 95.3 %, claim sets 6·5·6 → 6·6·6; +1.6 s on its 7 mixed pages; 4 corpus files changed, all better or neutral. Not on drawing sheets: capitalised labels pass for French or German | Kept |
| 14 | **More offices**: AT German; AU, IN, SG English; CH and CA several languages (the text decides); `IN`, `AT`, `CA` not looked for on page 1 (common words in capitals: `FILED IN 1998`) | AT 521 334 B1 and CH 708 287 B1 (German) and CH 709 536 B1 (French) had been read as English | Kept |
| 15 | **A scan whose script OSD can't tell is sampled as Latin text** for the statistics (#5), not English unread | The Swiss publications of #14 found German and French | Kept |
| 16 | **An office's code before a publication number anywhere in the file name**, not only at its start (owner: names vary): after a separator, a number of five digits or more that may hold separators (`KR 10-2006-0039825`, `US 5,913,228`), the code in capitals unless it touches the number (not `in 2019`, `at 25`); of several, the first with a national language (an EPO citation `D-PCT_KR20201234567A_EP12345678`: KR, not the citing case EP) | The owner's two Korean citations had no office, their 300-dpi Hangul scans were read with the English model by okra 0.14.0; now Korean, as good as the same publications under their plain names. Over 1748 corpus names only three file-wrapper names change (office EP: no language) | Kept |
| 17 | (#8's reasoning) **a CJK document's drawing sheet read in English costs little**: reference numerals are Latin | Wrong: the drawing sheets of KR 10-2006-0039825 have Korean labels beside Latin step numbers (`S41`, `case1`); OSD called them Latin (0.4–4.4) or Han, and they kept no Korean word (owner) | Replaced by #18 |
| 18 | **A switch away from a CJK document's language is confirmed by a reading in the document's language**: the page switches only when that reading is in the other script; it stays when the reading is in the document's script, or too short to tell and the document's model could have written the other script (Latin and Han; kana and Hangul only their own models write: there OSD's answer stands). One more OCR of each page OSD wanted to switch | Corpus regression (2026-12-14): 128 pages of 18 CJK documents had switched, now 23 of 13. Drawing sheets kept far more: figure labels 16 → 31 (a Chinese WO pamphlet), 19 → 32 (WO 2025/255847), 99 → 134 (JP 2010-192104 A); CJK characters on the sheets of TW I611548 B 3 → 225. Text pages read in English before now right: JP 2010-192104 A's lens data (`FEER T (REX FEEKH` → `非球面係数 … A4 =0.51919725×10-2`), the Chinese abstracts of TW I611548 B and TW 2024-27674 A, page 7 of WO 2015/020283 (Korean); KR 10-1444091 B1's page 48 now a drawing sheet with its figure. Eight pages OSD called Japanese in Chinese documents (drawing sheets, a reference list) were all Chinese. One loss: the claims of CN 85201789 U, a poor 1985 scan, read worse with the Chinese model than, by chance, with the Japanese one. No document slower | Kept |
| 19 | **Chinese quoted in a Latin-script scan read again** by the PP-OCRv6 line recogniser: runs of three or more words Tesseract read as garbage (unsure, or neither a number nor an English word), in which letters and digits make up at least half the characters (separators aside); the reading replaces the run when its score is 0.8 or more and it has three CJK characters or more, a third of its letters. The page keeps its language | An EPO search opinion's Chinese quotes and translated search reports' Chinese search terms come out in Chinese characters; regression: 9 files changed, all for the better. The time it cost (up to 4 %) fell on figures' rules and leaders read as marks: the letters-and-digits filter cut those runs from 275 to 113 on the worst file, with every kept reading still read. Not reached: a single quoted term (fewer than three garbage words) | Kept |
| 20 | **Korean line ends: a space or not, by the document's syllables.** Korean breaks a line at any syllable, inside a word or between two, without a hyphen. A break is inside a word when the document writes the two halves together elsewhere, between two when it writes both apart and never together (since 2026-11); otherwise (most breaks) by the syllables either side: two words when the last syllable mostly ends the document's words and the next mostly begins them, more than not (`참고로` / `통합되어`: `로` ends words; `측정` / `하여`: `하` seldom begins one). Before, such breaks were joined, as in Chinese and Japanese | Against KIPO's text (Google Patents) of three born-digital KR publications, line breaks wrong 212 → 55 of 1,742 (12 % → 3 %), wrong spaces between Hangul syllables 215 → 61; their OCR'd copies 355 → 141 breaks. Unseen, KR 10-1444091 B1: born-digital 108 → 30 wrong spaces, its scan 304 → 201. A rule giving a space when either half is a known word halved the errors only (103) | Kept |
| 21 | #1 **with a letter before the number**: one capital letter between the office's code and its number (`TWI938972B`: TIPO's `I` for inventions, `M` utility models; at the name's start in either case) | TW I938972 B was read as Japanese, 28 of its pages as simplified Chinese, and no claim found: now traditional Chinese, its 10 claims found. The two `TWM` files had come out right by the page script only. No other corpus name is affected | Kept |
| 22 | **Korean words OCR ran together, cut by the document's spacing** (#20 inside a line; ADR-0204): on OCR'd pages, between two syllables of a word of Hangul alone, a space when the document writes that pair apart (a word's last, the next word's first) at least twice as often as together inside a word, three times or more in all; a word's last syllable cut off only where the document writes it alone more often than it ends a longer word (so `도`, `이`, `가` stay on their word); the word's box split too, so the text layer has the spaces | Image-only copies of four KR publications against KIPO's text: spaces wrong 1,101 → 655 (the one held out while choosing the rule 283 → 192); quick check `kor` spacing 0.9939 → 0.9961. Regression: 7 of 10 Korean files changed, the scans better; one road name split (`여의 대로`). Whole words as evidence cut far less; two syllables of context no better than one | Kept |
| 23 | **A space after Korean commas and full stops** (ADR-0222): `,` `;` `:` between syllables, `.` after a syllable, also before a bracket; not in numbers, nor after a bracketed numeral that opens its line (it would look like a paragraph's label) | 193 documents in Chinese, Japanese and Korean: of 22,282 such places 6,964 had no space, 7 have none now; no paragraph number and no claim lost | Kept |
| 24 | **Japanese characters that look alike, by their neighbours** (ADR-0222): `一`/`ー`, `夕`→`タ`, `口`↔`ロ`, `卜`→`ト`, `二`→`ニ`, `カ`→`力` after a kanji, `ー`→`-` beside digits | About 900 put right in the same documents; none of the patterns occurs in the 14 digital Japanese ones, whose text is not OCR | Kept |
| 25 | **No space between Latin letters whose boxes leave a gap** in text read by PaddleOCR (`navigat ion`) | None of 7,587 regions of six Korean and Japanese scans changed: the recogniser itself writes the space, where the letters are set wide | Dropped |
| 26 | **English words in two or three pieces joined** in lines of Chinese, Japanese or Korean, when together they make an English word of five letters or more and are not all words themselves (`Jour nal`, `내비게이션(navigat ion)을`) | 76 places in 12 of 193 documents, all read: all right | Kept |

## Where it stands

The document's language comes from the office in the file name, else from the script of the
middle of the document (OSD, a vote when unsure) and the statistics of its text. Each page may
switch to another script's language, which a CJK document confirms by reading the page in its
own language first. Latin paragraphs switch among English, German and French by their text.

Open:
- **No measure of page languages.** A reference of a few hundred pages' languages from the
  corpus (the regression lists every page that switched) would give the error rate and test
  every change here. Without it, the owner's idea below can't be judged.
- **Mixed-script pages are read with one model**: a Korean drawing sheet's English labels with the
  Korean model, a front page's Latin data with the publication's. Possible: the language per text
  block, as #13 does for Latin paragraphs, across scripts (blocks that came out Latin read again
  in English, the more plausible reading kept).
- **The owner's idea (2026-12-14): sample a few words all over the page** and read them with the
  candidate models, so that no part of the page (a header, the first lines) decides. Cheap if
  limited to a few words; models' confidences aren't comparable, so the test would be the script
  or language of each reading; fixed places, not random ones, keep runs reproducible. To try
  after the page languages are measured.
- **What #18 cannot see**: a Chinese document's real Japanese page stays Chinese, since the Chinese
  models can't write kana and their reading shows Han (the corpus has none such: its eight pages
  OSD called Japanese in Chinese documents were Chinese); a Japanese document's Korean page may
  likewise stay Japanese. A reference of page languages (above) would show whether it matters.
- **A poor scan read better by the wrong model** (CN 85201789 U's claims, 1985): no rule picks a
  model by the quality of its reading across languages.
- **Korean spaces still wrong** (#20, #22): compound nouns the document writes both ways
  (`터치 스크린`, `터치스크린`), and spaces lost before a syllable the document rarely spaces.

## Appendix: where the kept heuristics are

Each kept heuristic of the table above with the commit that introduced it (`git show HASH`) and
where it is implemented now (line numbers as of the commit that last updated this appendix; later
changes move them).

| # | Commit | Where |
|---|---|---|
| 1 | 15ffc6f | `src/pipeline/lang.rs:109` (offices), `src/pipeline/lang.rs:419` (`decide`) |
| 2 | 15ffc6f | `src/pipeline/lang.rs:232` |
| 3 | 15ffc6f | `src/pipeline/detect.rs:19` (`detect_language`), `src/pipeline/lang.rs:99` |
| 4 | 15ffc6f | `src/pipeline/detect.rs:19` |
| 5 | 15ffc6f | `src/pipeline/lang.rs:294` |
| 6 | 15ffc6f | `src/pipeline/lang.rs:419` |
| 7 | 15ffc6f | `src/pipeline/lang.rs:500`, `src/pipeline/page/reading.rs:37` |
| 8 | 72a5e02 | `src/pipeline/lang.rs:105` |
| 9 | 0271be1 | `src/pipeline/detect.rs:68` |
| 10 | e908f7c | `src/pipeline/detect.rs:48` |
| 11 | e908f7c | `src/pipeline/lang.rs:399` |
| 12 | 3de15fc | `src/pipeline/page/reading.rs:37` |
| 13 | 100fca9 | `src/pipeline/lang.rs:314`, `src/pipeline/page/rereading.rs:208` |
| 14 | 594fc9a | `src/pipeline/lang.rs:109` |
| 15 | 594fc9a | `src/pipeline/detect.rs:88` |
| 16 | 55c69ed | `src/pipeline/lang.rs:144`, `src/pipeline/lang.rs:172`, `src/pipeline/kind.rs:251` |
| 18 | 55c69ed | `src/pipeline/lang.rs:480`, `src/pipeline/page/reading.rs:124` |
| 19 | cc8ac05, a1642bb | `src/pipeline/repair/cjk_quotes.rs:43` (`garbage`), `src/pipeline/repair/cjk_quotes.rs:70` (`runs`), `src/pipeline/repair/cjk_quotes.rs:120` (`accept`), `src/pipeline/page/rereading.rs:15` (`cjk_quotes`) |
| 20 | c285f1b | `src/pipeline/repair/fixups.rs:158` (`hangul_words`), `src/pipeline/repair/fixups.rs:191` (`hangul_space`), `src/pipeline/txt/wording.rs:94` (`join_lines`); `scripts/kr_spacing.py` |
| 21 | eb2d24f | `src/pipeline/lang.rs:194` (`offices_in_name`) |
| 22 | 0333f16 | `src/pipeline/repair/fixups.rs:223` (`hangul_spacing`), `src/pipeline/repair/fixups.rs:260` (`hangul_split`), `src/pipeline/assemble.rs:171` (`split_hangul_words`); `scripts/kr_spacing.py` |
