# Changelog

Format: [Keep a Changelog](https://keepachangelog.com/), [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.20.9] — 2027-01-02
### Changed
- `--preset accurate` reads the words again that the first reading was unsure of, and reference signs, in scanned English, German and French text: far fewer signs and symbols are misread (`121b` had become `1215`, `A1` `Al`, `Dθ` `DO`, `G06F` `GO6F`), and umlauts and accents in the German and French claims of European patents are right more often.
- `--preset accurate` reads each drawing sheet of a patent once more, whole, with PaddleOCR: it finds most of the reference signs and figure numbers the first reading missed, also in the pictures of digital PDFs and on Chinese, Japanese and Korean sheets. Numbers printed sideways under an upright header are read too.
- Scanned Korean publications have the figure numbers of nearly all their drawing sheets (`도면2a` in slanted type, which had been read as `52`).
- Reference signs with a capital letter (`29A`, `122B`) are listed on drawing sheets when the description names them.
- Tables with columns or rows that no line parts are read into cells more often: several columns under one heading, values stacked in one ruled row, and the rows under a group's name in tables without lines.
- A table printed on over the page under `(continued)` is one table.

### Fixed
- `µ`, `±` and `×` were written `m`, `6` and `3` for some European patents, whose PDFs set them in a symbol font: `5 mg/g/day` for `5 µg/g/day`, `31.90 6 2.8` for `31.90 ± 2.8`. Text made with an earlier version keeps the wrong signs until the PDF is converted again.
- Tables on scans: column lines that drift sideways by a few pixels were overlooked, so columns ran together (`33 43 35` in one cell) or the table stayed running text. Many more tables of scanned publications, and the patent-family pages of search reports, have their rows and columns.
- A line of a table that OCR read as `|` is no longer part of a cell's text.
- A reference sign of the drawing on a publication's front page is no longer taken for its page number (`[[page 290b]]`).
- Korean text has a space after commas and full stops (`있다. 예를`), which OCR often left out.
- In Japanese text, characters that look alike are put right by their neighbours (`入カ` is `入力`, `デ一夕` is `データ`).
- English words in Korean, Japanese and Chinese text that OCR broke apart are joined (`Jour nal`, `navigat ion`).
- Figure numbers of 21 and more that end in 4 or 8 are no longer taken for letters (`FIG. 24` had become `FIG. 2A` in publications that have a Fig. 2A too), and the other way round.
- The signs that stand on most sheets of a Chinese, Japanese or Korean publication (the device itself, `100`) were left out of the sheets' lists as if they were page headers.
- On some drawing sheets printed sideways, all reference signs were left out, as the header up the side counted as level with them.
- Flowcharts: a decision whose number stands in its corner keeps its text with `--preset accurate`.

## [0.20.8] — 2027-01-01
### Changed
- Many more drawing sheets have their figure numbers: sheets printed sideways under an upright header are read turned. In digital PDFs whose drawings are pictures the page itself stays as it is (`--turn-sheets` turns it, as before), and the drawing's words can be searched in the PDF too. Small drawings alone on a page of such PDFs are read as well.
- Figure labels that OCR damaged (`FI1G.9A`, `F/G 6`) and German ones (`Abb. 6`) are marked `[[FIG. N]]` like the others.
- The terms of reference signs in German and French patents no longer start with an article or a preposition (`31 grundplatte`, not `31 der grundplatte`).

### Fixed
- Claims whose number OCR had lost or misread, or that ran on inside the claim before, are marked as claims of their own.
- Drawing sheets with misread numbers (`88/270` between `4/26` and `6/26`) have the number their place gives them.
- More pages of text are no longer taken for drawing sheets, which left their text out: the last page of European patents in German (`In der Beschreibung aufgeführte Dokumente`), the last claims page of German publications (`Es folgen 8 Seiten Zeichnungen`), pages of chemical structures in a publication without drawings.

## [0.20.7] — 2026-12-31
### Changed
- Drawing sheets of scanned English, German and French patents list many more of their reference signs (two thirds of those the description names, instead of two fifths), and far fewer numbers that are none. With `--preset accurate` a few more are found, for more time on documents with many drawings.
- More drawing sheets scanned sideways are turned upright: their reference signs tell which way is up. So are tables scanned sideways, where they had been read as garbage.
- Drawing sheets with their figure labels written out (`Figure 1`, `Figur 24`, `[Fig. 1]`) are marked `[[FIG. 1]]` like the others.

### Fixed
- Pages of text are no longer taken for drawing sheets because of a patent class (`H04W 24/08`), which left their text out: the second page of Korean publications, the last page of Japanese ones. Nor is the page of documents cited at the end of European patents, nor are search reports that cite `Figure 1` on a line of its own.
- German drawing sheets have their own numbers (some were all numbered `17/17` after the patent class).
- Paragraph numbers that OCR read with a damaged bracket (`(0096]`, `[0017}`, `[0007` before Japanese text) or with the text right after them (`[0103]この`) start their paragraph again; many ran on inside the paragraph before, above all in Japanese and other scanned WIPO publications.
- In Japanese publications set in two columns, a paragraph number on a line of its own no longer moves to the other column.
- One or two short claims alone on the page before the drawings no longer get lost in a false drawing sheet.
- In the lists of documents cited at the end of European patents, the paragraph numbers after each entry no longer start paragraphs of their own.

## [0.20.6] — 2026-12-31
### Changed
- The items of a list made only of dashes are paragraphs of their own too, as bulleted ones are since 0.20.5; also where a list runs over a page.

### Fixed
- On scans, short last lines that OCR dropped (`(11)”` alone at a paragraph's end), and now and then a full line, are found and read again.
- An `a` that OCR joined to the next word (`auser interface`) is parted from it where the page shows the space, in the PDF's text as well.
- The dash of `Attorney, Agent, or Firm —` on US front pages came out as `–` in some documents.

## [0.20.5] — 2026-12-31
### Changed
- Lists look the same everywhere: every item starts with `- ` in the Markdown file (printed dashes too, which were written `\-`), and with `•` in the text file and in the PDF's text (`◦` for a ring; dashes as printed). On scans the items of one list could start with `*`, `+` or `»`.
- Each list item is a paragraph of its own, and so is the text after the list; they were often run together. Lists inside lists are set in, two spaces a level, in the Markdown and text files, Word files included.

### Fixed
- Bullets that OCR did not read, or joined to the first word, are found again when the list has others.

## [0.20.4] — 2026-12-29
### Fixed
- The settings list scrolls when the window is too small for it. At 110 × 34 characters, the size okra asks for, its last three rows (stitch by recipes, set aside stitched, check for updates) were cut off.

## [0.20.3] — 2026-12-27
### Changed
- Much less memory for Chinese, Japanese and Korean documents when several are read one after another: the OCR engines of a language are let go about a second after their last page (later on a slow computer) and loaded again when needed, which takes a moment; they stayed in memory until okra was closed. Six scans in four languages, read in one session on a Mac: 5.5 GB at the peak instead of 12.7, and 0.6 GB instead of 12 once okra waits for new files, at the same speed. The texts are the same.
- A single Chinese, Japanese or Korean scan needs less memory too: 2.3 to 2.7 GB at the peak instead of 3.3 to 3.6 (four scans, on a Mac), at the same speed.
- Chemical structures as SMILES (`--smiles`): the chemistry model takes 0.3 GB of memory instead of 0.5, and is let go when no structure has come for a while (2 minutes at the most, sooner on a fast computer); it stayed in memory until okra was closed. The speed and the SMILES are the same.

### Fixed
- Front pages with the abstract's figure on them are no longer taken for drawing sheets now and then, which left their text out: the title, the numbers, the dates, the applicant and the abstract (seen on scans of Japanese, Taiwanese and WIPO publications). The same goes for the abstract page of Taiwanese publications.

## [0.20.2] — 2026-12-26
### Changed
- Formulas as LaTeX (`--latex`) need much less memory: about 1.5 GB less at the peak (a 10-page scan 3.9 GB instead of 5.5, okra's OCR included). The formulas written are the same; one takes about 2.8 s to read instead of 2.4, and a reading that runs away stops after 5 to 7 seconds instead of 25. The formula add-on stays as it is.
- The formula model is let go when no formula has come for a while (2 minutes at the most, sooner on a fast computer) and loaded again at the next one; it stayed in memory until okra was closed. Measured on a Mac, that gives back about 1.8 GB.
- macOS: okra gives memory it no longer needs back to the system at once. Its peak is 0.4 to 0.6 GB lower, with or without formulas, at the same speed.

## [0.20.1] — 2026-12-26
### Changed
- More display formulas are found on scanned pages: a formula flush left with its number right after it (German publications), the lines under a caption such as `[Equation 2]`, `[수학식 3]` or `【数4】` (numbered by the caption), formulas indented only a little, and formulas on Chinese, Japanese and Korean pages. Four scanned publications in which none was found now have theirs.
- Display formulas that a born-digital PDF holds as pictures are marked where they stand, `[[formula (3)]]`, with their printed or captioned number; they were left out without a word before. With `--latex` they are read as LaTeX too.
- Scanned pages: the features of a claim, and a heading and its text, are paragraphs of their own where the page sets them apart; they were often run together.
- Long scans that okra straightens need less memory (1.1 GB less for 144 pages) and their PDF is written much sooner (1 second instead of 9).
- Drawing sheets with much hatching are searched for flowcharts much sooner: a 64-page EPO file with such sheets is done in 34 seconds instead of 110. The charts found are the same.

### Fixed
- A model add-on unzipped or copied into the `models` folder while okra runs is seen within a few seconds: the settings no longer say "(add-on not installed)" until okra is restarted.
- okra could stop for good, its screen frozen, when a file was held or released (`h`) at the moment another one was recorded as done or failed.
- An internal error in okra while it reads a file no longer leaves that file waiting for ever (and `okra process` running without end): the file is tried once more, then marked failed, and the other files go on. The terminal UI stays usable and its log names the crash report.
- The crash report is written beside the state database given with `--state` after the command too (`okra process --state FILE …`), where `okra crash-report` looks for it.
- Linux: `THIRD-PARTY-NOTICES.txt` lists the components only the Linux version uses.
- Pages of Japanese publications whose paragraphs open with numbers such as `[0069]` are no longer taken for drawing sheets now and then, which left their text out (JP 7 443 652 B2, paragraphs 69 to 79).
- Marked-up claims and office communications: insertions printed light grey (reference signs such as `(140)`) and paragraphs struck through line by line are no longer lost, and struck words are read better (`~~usor~~` → `~~user~~`).
- A last line of a page that resembles the last line of another page (`In view of claim 5, reference is made …`) is no longer removed as a footer.
- Claim tree: a claim of another category whose reference to another claim stands in a later paragraph (`… using the system of claim 29`) is shown as such (`29 ⇠ 53`), not as a dependent claim.
- Pages kept from an interrupted run are read again if the language, the kind of document or the page size okra works with is no longer the same; they were used as they were.
- Bullets on scanned pages are read as bullets (`•`, `▪`), not as `»`, `=` or `+`, and short dashes as `–`, not `—`.
- A line of a chemical structure's own letters is no longer written once more as text when another structure stands beside it.

## [0.20.0] — 2026-12-24
### Changed
- The chemistry model add-on has a number of its own and its own release page: `okra-chem-models-2.zip` from https://github.com/AleBeda/okra/releases/tag/chem-models-2. It changes only when its models do, so a newer okra usually takes the add-on you already have (unzip it into the new okra's `models` folder). The add-ons of okra 0.18 and 0.19 count as number 2; if okra needs another number, `--smiles` says which and where to get it.
- The Markdown file (`X.md`) is written by default, next to `X.txt` in the PDF's folder: tables, headings and charts show there. `m` in the settings turns it off; for `okra process` and `okra watch`, `--text txt` writes only `X.txt`. Settings saved before keep their choice: if Markdown was off, `m` turns it on.

### Added
- okra puts the chemistry model add-on in place itself: when chemistry is switched on and the add-on is missing, it offers to install a copy you downloaded (the zip or the unzipped folder, next to okra or in your Downloads folder), or to download the add-on with the number it needs from GitHub. Asked once per session in the terminal UI; on the command line only in a terminal, never in scripts.
- Formulas as LaTeX, off by default: with `--latex` (or `X` in the settings, under Advanced), a display formula set apart by white space on a scanned page is read by a formula model and written as LaTeX after its marker, in place of its OCR'd lines (`[[formula (3)]] E(n)=X(2n)`; in `X.md` between `$$`, so it is typeset). It is written only when the model reads the formula the same twice. This needs the formula model add-on, `okra-formula-models-1.zip` (670 MB) from https://github.com/AleBeda/okra/releases/tag/formula-models-1, which okra offers to install or download as for the chemistry add-on. About 3 s a formula.
- A file quit half-way goes on from where it stopped at the next start: the pages already read are kept (in `pages/` beside the state database) instead of being read again; a 184-page scan no longer starts over.

### Fixed
- Scanned Korean: words OCR ran together are written apart again where the document spaces them elsewhere (`포함할수있다` → `포함할 수 있다`, `데이터및` → `데이터 및`), in the text and in the PDF's text layer: about 40 % fewer wrong spaces.
- Scanned EPO communications: a section number whose dot OCR lost is read whole again when the numbers around it agree (`41` → `4.1`, `45.3` → `4.5.3`), and a heading set above its section (`Novelty`) is no longer run into the section's first line.
- Page numbers of EPO files with a typed header (`… 1 → 1(a)`): an inserted page (`1a`) is no longer read `la` into the text, a page's second part is marked as printed (`[[page 1 (part 2)]]`), and the pages after them keep their own numbers (page 3 was marked `[[page 4]]`).
- A stray comma after a semicolon (`layer (124);,`) is removed.
- A display formula whose left side OCR read apart (`Pressure (load) = ρ`) is kept in one `[[formula]]`, no longer starting the next paragraph.

## [0.19.0] — 2026-12-23
### Added
- Folders reached through a Finder alias, a Windows shortcut, a symbolic link or a junction in a watched folder are watched too, as entries of their own shown below the watched folders (the folders reached this way are not saved): a related case kept in another, linked folder is converted where it is, without copying its files. On by default; `L` in the settings (Advanced), `follow_links`, `--no-follow-links`.
- In the Queue pane, the selected file can be held (`h`, also across restarts; `h` again releases it), moved behind the other files of its folder (`l`) or removed (`x`), so a long file no longer holds up the others.
- A green `▶` marks the folders whose files are in work.
- `okra demo` converts two sample patents in a folder of their own and opens it; in the terminal UI, `T` adds that folder while no folder is watched yet.
- A check for a newer release, off by default: with `U` in the settings (Advanced) or `--check-updates`, okra asks GitHub once a day and shows a newer version in the header; the address asked is in the manual.
- Crash reports: an internal error writes a report beside the state database (no document text, no file names); `okra crash-report` shows it with a link to send it as a GitHub issue, which you read before submitting.
- Stitch recipes: `okra stitch --recipes FOLDER` writes a case's usual collections (the cited documents, the application as filed, the search opinion, each reply with the claims filed with it) from recipes that name them by patterns of file names and the dates in them, in okra's preferences or in the case folder; `--explain` shows what each would take, and why not the rest. A reply filed again within a few days replaces the earlier one, with a warning. With `A` in the settings (Advanced, `--auto-stitch`), a watched folder is stitched by its recipes once its documents are converted, and again as more arrive; with `E` (`--set-aside-stitched`) the texts that went into a collection are moved to the folder's `STITCHED`. `okra stitch --list` prints a collection's documents; `--files-from` takes the files to stitch from a list.
- Struck and underlined words in office and party documents (an examiner's struck features and quoted passages, a reply's headings) are kept, as `~~struck~~` and `<u>underlined</u>`; before, only amended claims and descriptions were read this way.
- Pages of a sequence listing (WIPO ST.25 and ST.26, and the older form with `INFORMATION FOR SEQ ID NO`, in English, German or French) are marked `[[sequence listing]]` … `[[end sequence listing]]` and written a row a line as printed; on scans each row is read again in its own alphabet (nucleotides, amino-acid codes, one-letter protein codes, position numbers), so the sequences come out nearly letter for letter. Where the claims begin on a listing's last page, with or without a heading, the listing ends there and the claims are read as text, so they keep their numbers. Rows set in wide, fixed-width letters lose fewer letters. The listing is checked like the paragraph numbers: rows that don't add up to their position numbers, codons that don't code for the amino acid under them, and misread codes are reported after the file and in the log.

### Changed
- Scanned Japanese and traditional Chinese are read 2.5–4 times faster, as accurately (a lighter recogniser): a 184-page Japanese scan takes about a quarter of the time.
- Korean text has far fewer words run together where a line ended: whether a line break falls inside a word or between two is now read from the document's own words and syllables (against the office's own text, wrong breaks 12 % → 3 % in born-digital publications, 20 % → 8 % in scans).

### Fixed
- Adding `.` (or another relative path) as a watched directory no longer lists it twice, once as written and once as its full path.
- A file forgotten with `okra forget` while okra runs is checked again at once; before, it waited until it was moved out of the watched directory and back.
- Quitting (`q`, now also `Ctrl+C`) is immediate; before, okra went on until every page in work was done, minutes for a long Asian scan on a slower PC. A quit no longer counts as a failed attempt for the files in work.
- A queued file that is deleted or moved away leaves the queue.
- The terminal UI stays responsive while every core works.
- A list of reference signs set in two columns (numerals and terms, as in Taiwanese publications) is kept as text instead of being taken for a drawing sheet.
- Page headers that OCR reads with different spacing from page to page (an amendment date, a publication number) are removed like the others.
- Taiwanese publications whose file names put the office's letter before the number (`TWI938972B`, `TWM670463U`) are read as traditional Chinese; one was read as Japanese.
- Claims of older Taiwanese publications, numbered `【第1項】`, are found, with their claim tree.
- A page of short lines with few full ones (formula coefficients between numbered paragraphs, in a Japanese scan) taken for a drawing sheet and then given back as text keeps its paragraphs apart; before, they ran together.

## [0.18.0] — 2026-12-21
### Changed
- Reaction schemes in the text lose some of the junk OCR makes of their drawings: a line made only of a drawing's atom labels and bonds read as letters goes with the structure's marker.
- With `--smiles`, protecting groups written before the atom they bond to (`BnO`, `BzO`, `AcO`, `TBSO`, `TBDPSO` and others) are expanded, as `OBn` was; they came out as `*`.
- More chemical structures are marked in the text: one that OCR left no line in was found but not written (a US grant: 39 marked of 59 drawn, now 57). Its label, set above the drawing's top right in US grants, is taken as its own.
- With `--smiles`, a stereocentre drawn with a wedge or hash is read from the drawing, by MolScribe's bond predictor, now in the chemistry add-on: against the USPTO's structure files of three grants, stereo is right in all 79 structures read correctly otherwise (76 before). An older add-on reads as before.
- With `--smiles`, the SMILES carries stereochemistry (`@`, `@@` at stereocentres, `/` `\` at double bonds) as the model read the drawing: checked against the USPTO's structure files of three grants, right in 76 of 79 structures read correctly otherwise (it was dropped before).
- The terminal UI accepts relative folders (`.`, `Inbox`, `../Patents`), made absolute from the folder okra was started in and shown so.
- `paused` and `standby` in the header stand out in orange, so a stopped okra is seen at a glance.
- With `--smiles`, variable groups keep their names: after the SMILES, CXSMILES atom labels name each `*` (`|$;_R2;X$|`: the R group R², a group `X`), so the drawing's R groups can be matched with the text's definitions. An R group was written `[2*]` before.
- A code listing (JSON, XML) that runs over a page break is one `[[code]]` block, no longer two.
- A sideways drawing sheet that is mostly a greyscale photograph is turned the right way by the reference numerals found on it, and read as a drawing sheet instead of noise.
- A paragraph whose page ends on a comma runs on into the next page, in Korean, Chinese and Japanese text too.

### Fixed
- Reference numerals printed in brackets beside a photograph on a drawing sheet (`(310)`) are listed with the others, and such a photograph is no longer read as a flowchart.
- In marked-up claims, a renumbered claim at the top of a page (`1312.`: 13 struck, 12 inserted) no longer runs into the claim before it; and a claim whose struck number OCR read with a `+` (`4+512.`) is found.
- A paragraph ending with a full stop no longer runs on into the next page when that page opened with a running header that was removed.

## [0.17.0] — 2026-12-20
### Added
- Chinese quoted in an English (or other Latin-script) scanned document is read as Chinese: words Tesseract could only read as garbage are read again by the Chinese-capable line recogniser, and its reading is kept when it is mostly Chinese and sure. EPO search opinions quoting Chinese documents and the search terms in translated international search reports come out in Chinese characters.
- Chemical structures drawn on scanned pages of patents are marked where they stand, `[[chemical structure (I)]]` with the label printed beside the drawing or named by the sentence before it, in place of the garbage OCR made of bonds and atom labels. The labels of a reaction scheme's compounds are kept too (`[[chemical structure f(1)]]`), read again when OCR dropped their letter.
- `--smiles` (`smiles` in the settings file): each marked structure is also read, by MolScribe, and written as SMILES after its marker, `[[chemical structure (I)]] CC(=O)Oc1ccccc1C(=O)O`; without stereochemistry, variable groups as `*`. Needs the chemistry model add-on, `okra-chem-models-<version>.zip` (72 MB) from the releases page, unzipped into `models/`; about 0.2 s a structure.
- Tables without rules or caption on scanned pages are written as tables when their columns are clear and their cells short and well read.
- JSON and XML printed in a patent's description come out as `[[code]]` blocks with their indentation, no longer as broken tables or run-on paragraphs.

### Changed
- The settings screen has an Advanced group for the options rarely needed, which were on the command line and in the settings file only: `S` smiles, `f` figure charts (literature figures that are pictures read for charts), `K` critic markup.
- In text read by PaddleOCR (`--preset accurate`) and on born-digital pages, an indented first line starts a new paragraph in Latin-script text too, as it already did in Chinese and Japanese: typewritten pages no longer run into one paragraph.
- A scanned drawing sheet that Tesseract's orientation detection is very sure is sideways is turned also when the turned reading finds as many words, or a figure label the upright one lacks.
- Drawing sheets that are mostly a halftone photograph are also read smoothed for their reference signs, and sheets without a readable figure label keep the reference numerals found on them.

### Fixed
- Born-digital EPO communications keep their section numbers (`3`, `3.1` …), each at the start of its paragraph: the PDF draws them after the text, and okra took them for page furniture and dropped them.

## [0.16.0] — 2026-12-18
### Added
- The claim tree marks independent claims of another category that refer to an earlier claim (an apparatus or module to carry out the method of claim 1, a medium storing the program of claim 9, the use of the product of claim 7): `1 ⇠ 8` in the `[[claim tree]]` line, the rounded box of an independent claim and a dotted arrow in the Mermaid chart, instead of a dependency.
- Turn sheets (settings key `u`, `--turn-sheets`, `turn_sheets` in the settings file; off by default): landscape drawing sheets of born-digital PDFs are turned upright too, as scanned ones always are. Only the page's rotation changes; the original is kept as for scans. Digitally signed PDFs are left alone, and the log says so.
- Standby: after three minutes with nothing to do, okra looks at its folders less often and the header says `standby`; a key, a click, the window brought to the front or a new file wakes it.

### Changed
- The pages recording how okra's heuristics were tried and measured (tables, numbering, languages, scans, document kinds, chemistry, flowcharts, struck text) moved to `docs/heuristics/`, with an intro page, [`docs/heuristics/README.md`](docs/heuristics/README.md), listing them with what each covers and where it stands.
- The log pane shows warnings in red: failures, and the numbering check's "check the text: …".
- The terminal UI redraws only when something changed, no longer five times a second.
- A scanned drawing sheet that Tesseract's orientation detection is sure is sideways is turned when the turned reading finds a figure label the upright reading lacks, even with only a few more words.
- A file skipped again and again (a document you annotate and save repeatedly) keeps one line in the log pane, moved to the top with how often and when last (`(×4, last 15 Dec 10:42)`); `okra.log` still lists every skip.

### Fixed
- Marked-up amended claims: claims an amendment deletes are found even when OCR misread their struck number by one digit (`11.` for 41) or lost it.
- `scripts/regress.sh` and `scripts/release_data.sh` keep a Mac awake while they run (an idle sleep stalled an overnight run).
- Highlights, stamps and other annotations no longer move when okra reads an annotated scanned PDF again: a page carrying annotations keeps its page size and is not deskewed.
- Landscape scanned pages (drawing sheets) are laid out on a landscape sheet at full size, no longer shrunk onto a portrait one.
- A patent front page's two columns (bibliographic fields beside the abstract) are no longer run together in the text files and in the PDF's text layer, where highlighting abstract lines also caught the field beside them.
- Claim labels at the foot or the top of a page (`[Claim 4]`) are no longer dropped as running footers or headers, and a label whose closing bracket was read as a parenthesis (`[Claim 11)`) is recognised.
- `okra forget` on a file annotated since okra processed it now lets okra process it again (the annotated-document skip no longer wins).

## [0.15.0] — 2026-12-15
### Added
- Marked-up documents (annotated amendments, `…-HWA-` documents of the EP Register): struck text is written as `~~deleted~~`, underlined text as `<ins>inserted</ins>`, on scanned pages; the lines are removed before OCR, so struck words are read too. `--critic-markup` (or `critic_markup` in the settings file) writes `{--…--}` and `{++…++}` instead.
- With `--preset accurate`, lines read with low confidence on an otherwise good page (a scratch or blotch over a few lines) are read again on their own.
- Sideways tables without rules, and tables continued under `(continued)`, are written as tables; words hyphenated at a line end inside a table cell are joined.
- Austrian, Australian, Indian, Singaporean, Swiss and Canadian publications: their language from the office in the file name (Swiss and Canadian: from the text).
- Tables without any rules, columns aligned by white space only, under a table caption (`Table III`): written as tables (PLAN 15 (b)).
- `--npl-figure-charts` (and `npl_figure_charts` in the settings file): with Mermaid on, also read by OCR the figures that are pictures in born-digital papers, books and datasheets, to find charts there. Not in the settings screen; every settings-file entry is now listed in the manual's appendix.
- Word files (`.docx`), such as amended claims filed with tracked changes: their text is read directly (no OCR), deletions written as `~~…~~` and insertions as `<ins>…</ins>`, Word's own claim numbers restored; okra writes `X.txt` and `X.md` and leaves the file as it is. The watched folders and `okra process` take them beside PDFs.
- Marked-up documents that are born-digital PDFs: their strikes and underlines are read from the PDF's drawn lines.
- Tables with neither rules nor a caption (a short grid of columns, such as a list of primers or a culture medium) are written as tables; lists with bullets, front-page classifications and citations, terms with their definitions, tables of contents, program listings with line numbers and reference lists are not.

### Fixed
- Papers, books and manuals named without an XP number were often not recognised as literature (patent rules ran on them).
- A scanned page whose script could not be told was read as English without looking at its text (Swiss publications in German or French).
- Claims were missed when OCR damaged their numbers or heading (`CLAIMS,.`, a stray mark before `1.`, claim 1's number lost, old French `1°`, a Chinese number run into its text, a heading run into a single claim).
- INID markers were missing where the code runs into Japanese, Chinese or Korean text (`(19)日本国特許庁`).
- Pages of a sequence listing were taken for drawing sheets.
- The EP Register's annotated copies (printed grey) were thickened before OCR as if dithered, which merged their letters; and a file named only `…annotated` (a reader's notes) was taken for a marked-up amendment.
- A running head ending in its page number was kept in the text when the page before ended mid-sentence (`… like empathy and`).
- A line could appear both in a table without rules and in the text after it; lines a table did not read no longer disappear into it.
- On born-digital pages and scans with a text layer, a block the PDF draws late (the end of a table at the top of a page, a continued table's header, the office's name on an EP front page) was written after the text below it.
- Boxed tables whose rows have no rules between them (a list of components beside their amounts) were read as one row: one row per line now.
- A table continued over many pages was joined only every other page.
- EP description pages whose table or sequence listing is an image were taken for drawing sheets (their margin line numbers counted as reference numerals); on such pages the margin numbers no longer stay in the text.
- The numbering check no longer counts the bracketed field codes of old US front pages (`[21] Appl. No.`) as paragraph numbers, which reported dozens of numbers missing.
- A publication number in a file name now gives the document's language wherever it stands in the name, not only at its start: documents cited in an EPO procedure (`D-PCT_KR20201234567A_EP12345678.pdf`) or named `Cited KR 10-2020-1234567.pdf` are read as Korean. Before, such Korean scans could be read as English, giving garbled text.
- Drawing sheets of Korean, Japanese and Chinese documents whose labels sit beside Latin step numbers were often read in English (or another Asian language), losing their words; such a page now changes language only when reading it in the document's language shows the other script.
- Drawing sheets of Japanese and Chinese publications could list reference signs with the wrong terms, taken from a list of reference signs set numeral first (`16a` given the term of `16`); such lists no longer give terms.
- Boxed tables with lines only between their columns (a list of properties beside their ranges), and boxed rows listing several names beside their suppliers, were read as one row; amounts with units (`10 parts by weight`) beside names are now split into rows too.
- A small table the PDF draws after the paragraphs below it was written after them.
- Two pages could get the same page marker on a faint scan when okra read only one or two printed page numbers (`[[page 12]]` twice); two numbers that agree now give the page numbering.

### Changed
- With Mermaid on, figures that are pictures in born-digital literature are no longer read by OCR unless asked for (above): it took several seconds per figure and found few charts. Such documents are now about 15 times faster with Mermaid on.

## [0.14.0] — 2026-12-13
### Fixed
- Tables without vertical lines whose header runs over several lines (common in US patents) are read whole, header and body, instead of stopping at the header.
- Such tables are also read whole when a centred caption stands between their top rule and their header, or when the header has many more lines than the table has rows; a chart's frame is not taken for a table.
- A table row cut by a page break is joined again when the rest of it continues a sentence.
- Tables with a rule under every row (definition tables of standards: name, definition) are read as one table, a row per entry, instead of several small tables with entries left as text between them.
- Korean descriptions read by PaddleOCR no longer break a numbered paragraph after its first line.
- Korean lines are joined with a space where they end between two words and without one where a word is broken at the line end, decided by the document's own words; before, every Korean line end was joined without a space.
- Tables whose ruled rows each hold several numbered entries (lists of compounds in chemistry patents) are split into one row per entry instead of one cell holding several entries.
- `[[INID NN]]` markers on more front pages: codes printed beside the masthead (`(19)`, `(11)`, `(10)`) no longer disappear as a page header or turn into the page number; fields continued on the second page (`(51)`, `(52)`, `(56)`) are marked; labels of EP, FR, DE and US front pages are recognised where OCR garbled the code (`Publication number`, `Representative`, `Designated Contracting States`, `Liste des documents cités` …); a WO pamphlet's second cover page counts as front page; a field's label is no longer marked in description text after the front page.

### Added
- Tables with a heading spanning several columns are written as HTML tables (`colspan`), which keep their structure; multi-line table headers stay one header row.
- Tables on scanned pages: their ruling lines are found in the page image (on pages with a table caption), so they come out as pipe tables like born-digital ones; a table body without rules between its rows is split into one row per line.
- Tables on scanned pages without a table caption (a table continued from the page before, tables in letters and search reports) are found where their ruling lines form a grid of filled cells on a page of text; boxes in drawings are left alone.
- `[[INID NN]]` markers before the bibliographic fields of a patent's front page, by their INID code (WIPO ST.9); where OCR garbled the printed code, it is restored from the field's label.

### Changed
- The `okra compare` review page looks up each side's place in its own PDF: differences that are the same text in another order, and differences on sequence-listing pages, are left out of the sample, and the snippets show where each side's words really are.
- `Ctrl+O` opens the folder browser in the folder holding the directory added last, instead of the home folder; okra remembers that folder in its settings, also after the directory is removed again.

## [0.13.2] — 2026-12-09
### Fixed
- Every page of a file wrapper's drawings document is read as a drawing sheet, also block diagrams and flowcharts full of text; a reference to another sheet (`TO FIG. 11(b)`, `CONT. FROM FIG. 12(b)`) is no longer listed as a figure of the sheet.
- Figure labels with a suffix in parentheses (`FIG. 10(a)`, `FIG. 10 (a)`, `FIG. 3(ii)`) are recognised on drawing sheets, and a suffix glued to the label keeps its case (`FIG.4d` stays `FIG. 4d`).
- Line numbers printed before every line, zero-padded and running on (`00071`, `00072` …, as in some WO pamphlets), are removed instead of staying in the text or passing for paragraph numbers.
- With `--preset accurate`, pages carrying an office form number (a search report annex) are no longer read a second time: the second recogniser garbled their tables.

### Changed
- A marker reference, `docs/MARKERS.md`: every marker okra writes, what it means, when it is written, how far it can be trusted, and its counterpart in the patent offices' XML.
- `Ctrl+O` lets you choose several folders at once in the system's folder browser; they are added right away and okra returns to its normal mode instead of the input line. The add-directory input line is highlighted.

## [0.13.1] — 2026-12-07
### Fixed
- Marked-up amended claim sets (claims with annotations) are read as a renumbering: the new claim numbers are chosen so that they run on in sequence, past struck-out old numbers and deleted claims; on 22 such sets okra finds 95 % of the claims, from 82 %.
- Claims whose numbers OCR damaged are found: a claim 1 misread after the claims heading (`4.` for `1.`), and the renumbered claims of marked-up amended claim sets, where the new number stands beside the struck-out old one (`34.`, `{Revendication4{[Revendication 18]`).
- Office and party documents (search opinions, communications, letters) no longer get `[[code]]` blocks: prior art quoted in Courier and garbled letterheads were taken for program code.
- A document whose name doesn't say what it is but whose first page carries an office form number (`Form PCT/ISA/237`) is read as an office document, not as patent text. In file names, spaces, hyphens and underscores count as the same separator and capitals don't matter.
- PCT written opinions and other PCT forms are no longer read as patent text: their form number is recognised also when OCR garbles it at its small size (`Formblatt PCTASA/237`), in English, German and French, and a file name that says what the document is (`WO2014161234_WOISA.pdf`, `… written opinion …`) makes it an office document.

### Changed
- The manual explains how okra decides whether a file is patent text, and that the file name matters.

## [0.13.0] — 2026-12-07
### Changed
- The `okra compare` review page has three more verdicts — first better but imperfect, second better but imperfect, both acceptable but imperfect — and an optional comment per difference (key `c`), saved with the decisions.
- File-wrapper documents that are not patent text (communications, opinions, search reports, replies, forms, receipts, cited literature) are read without the patent rules: numbered points of a letter no longer become claims, `=` lines of a form no longer formulas. The document type in the file name (`…-2906-…`) decides; the log names it.
- The `okra compare` review page marks the characters that differ within the differing words. It finds the scan place more often (from the context words when the difference itself is not on the scan) and shows the second reading's place when that is elsewhere.

### Fixed
- Sideways drawing sheets that read as garbage (circuit diagrams) are turned and read; pages of tables and lists of reference signs are no longer taken for drawing sheets.
- Pages carrying an office form number (`EPO Form 2906`, `Form PCT/ISA/237`, also printed sideways) are read without the patent rules, also inside a bundle or a publication: the search report at the end of a WO pamphlet no longer adds claims. The per-file log names each page's form.
- Claims of Japanese and Chinese WO pamphlets (`[請求項1]`, `[权利要求1]`) and of Chinese publications numbered `1、` are found.
- Words of two neighbouring lines no longer interleave when a skewed scan is read by PaddleOCR (Chinese, Japanese, Korean, and `--preset accurate`'s second reading).
- A crash ("attempted to use a condition variable with two mutexes") when a Chinese, Japanese or Korean document's pages and a Latin page's formula spots were read with PaddleOCR at the same time (WO 2018/175733 A1).


## [0.12.0] — 2026-12-06
### Changed
- The performance page shows each scan artefact as a thumbnail, harsher levels (75 dpi; noise up to 16 specks per character; heavier dust and scratches) and what `--preset accurate` recovers on damaged scans.
- `--preset accurate` reads scanned English, German and French pages that OCR read with low confidence (dust and scratches, heavy noise, a low resolution) a second time with PaddleOCR and keeps the reading that looks more like text: on badly damaged scans much more of the text is recovered; clean pages are read once as before. With the per-file log on, the log names the pages read again; with `--preset fast` it notes pages read with low confidence.

### Fixed
- A claims heading run into the first claim of the next language's claims (`Patentansprüche 1. …`) no longer counts as one more claim of the set before.

## [0.11.0] — 2026-12-06
### Added
- The per-file log is also written as JSON, `X.okra.json` beside `X.okra.log`, for statistics over a batch: pages, language, counts, the numbering check, times and outputs (at the detail level each page too).

### Fixed
- Paragraph numbers that went missing are kept: a number alone above a formula or table image (it was taken for a page number, or glued to the next heading), a number printed left of a table's first row, and numbers in the margin column of French scans whose brackets OCR lost.
- A born-digital page with only a few lines of text above a large table is no longer taken for a drawing sheet, which lost its paragraphs.
- More running headers and footers are removed: a header line identical to one removed on other pages, such as a publication number on a short last page.
- Claims hidden in the claim before are split out in more cases: a number read with a comma (`4, A compound`), a claim at the top of a new column, a stray mark before the number (`~ 11.`), and Korean deleted claims run together (`청구항 3 삭제청구항 4 삭제`).

## [0.10.2] — 2026-12-06
### Fixed
- Roman numerals misread by OCR are repaired where they number something: `formula Vil` → `formula VII`, `formula Il, lll, IV` → `II, III, IV`, `Chapter Il` → `Chapter II`, `Group |` → `Group I`. Lowercase numerals such as `(iii)` stay as they are.
- Formula leftovers in chemistry documents: the label R5 read as `RS` (`NHRS` → `NHR⁵`), a subscript 2 read as a comma (`NSO,R3` → `NSO₂R3`, `NNO,,` → `NNO₂,`), and dashes in formula chains (`—A—-B` → `-A-B`).

## [0.10.1] — 2026-12-06
### Fixed
- Chemical names with letters misread by OCR are repaired by decomposing them into their parts: `l` read as `i`, `!` or `1` (`alkyi`, `chioroform`, `dimethyiformamide`, `alkoxyalky!`, `méthyithio`), azoles read as `-ote` (`thiazote`), brackets of the wrong kind (`2-{2-methylguanidino)-…`), names split at a line end (`2- methoxyethyl`), and `mi.` for `ml.` after a number. In English text, a word with `i` for `l` is repaired when the document writes it correctly elsewhere (`exampie`, `resuits`).

### Changed
- `okra compare` review page: at most three samples of each discrepancy pattern (the same differing words; words differing only in case as one pattern, `said` / `Said`, `step` / `Step`), each standing for its whole pattern in the estimates (`--per-pattern N|all`). A USPTO text layer's 472 differences need 122 verdicts instead of 472.

## [0.10.0] — 2026-12-06
### Added
- Per-file log (`--log summary|detail`, settings key **g**): `X.okra.log` for each PDF in a `LOGS` folder (`--log-dir`, key **G**), with the pages, language, the paragraphs, claims, embodiments, tables and formulas found, the numbering check, the outputs and the times; *detail* adds each page's drawing sheet and charts (boxes, arrows, complete or which boxes are in doubt). `okra.log` gets the summary for every file.

### Changed
- Terminal UI: the settings are behind **s**, in an overlay grouped as processing, text outputs, per-file log and where the files go (`↑↓`, `Space`/`Enter`, or each setting's key; `Esc` closes). The main screen keeps only actions, and a status bar above the key lines shows the active settings.

## [0.9.1] — 2026-12-05
### Fixed
- Born-digital PDFs set with wide line spacing (the EPO's translations): one-line paragraphs at page tops and bottoms no longer vanish as running headers or footers, a paragraph's last line at a page top is no longer cut off, and a paragraph is no longer split after a line ending in a colon (EP 24943010: four paragraphs lost and six cut in 0.9.0, none now).
- Lines that recur at page bottoms but are part of the text are kept; paragraphs split at a line starting with a reference numeral or a parenthesis (`100. The …`, `(ISP), a …`) are joined again.

## [0.9.0] — 2026-12-04
### Added
- `--preset fast | accurate` (also key **p** in the terminal UI and `preset` in the settings): `fast` (the default) for everyday transcription, `accurate` for archiving, with costlier passes.
- Formulas, Greek letters and symbol names in scans: lines Tesseract likely misread (`At2` for `Δt2`, `Arl` for `Ar1`, `0.5%(…)` for `0.5×(…)`, `3um` for `3μm`, NMR `/=8.42` for `J=8.42`) are read again with PaddleOCR and corrected word by word; ordinary words stay as read.
- `--reorder-pdf` (also key **r** in the terminal UI and `reorder_pdf` in the settings; off by default): the line numbers in a PDF's margin or gutter are no longer text, so a passage can be highlighted and copied without them, in every viewer (macOS Preview included). They look the same. Applies to born-digital PDFs too, which are then rewritten (the original is kept as `X.ORIG.pdf`).
- `[[embodiment N]]` in the text files: where the description explains an explicitly numbered embodiment in detail (`Embodiment 2`, `第2実施形態`, `实施例3`, `실시예 4`), at its headline or its first mention after the list of drawings; mentions elsewhere are not marked.
- Numbering check: paragraph and claim numbers missing, doubled or out of order are reported after each patent document (`check the text: …`) and in the log. Before that, okra looks for a missing number between its neighbours and starts the paragraph or claim there.
- `okra compare` review page: key **4** records that the snippet is missing or doesn't show the place (counted apart, left out of the estimates); a progress bar at the top.


### Changed
- Terminal UI: the system's folder browser opens with **Ctrl+O** (was `o`), as in the add-folder field.
- Terminal UI: the settings pane has a third row (text outputs; processing; output folders).
- Terminal UI: a setting's value flashes twice when you change it, as feedback.
- Terminal UI keys: each setting's key is now the first letter of its label: **c** charts (was `g`), **d** deskew (was `w`), **p** preset (was `s`), **r** reorder PDF (was `b`); **Space** pauses and resumes (was `p`), **R** enters resize mode (was `r`). Ctrl with a letter no longer changes a setting.
### Fixed
- Words OCR ran together are split when the document itself writes them apart (`Accordingto`, `Forexample`, `ofthe`, `6is a diagram`), and `1s` is read as `is` where a word is meant.
- A paragraph whose first line repeats at the top of several pages no longer loses that line (it was taken for a running header).
- Paragraph numbers OCR misread (`.0177]`, `[0097 第2実施形態]`) or that lost their brackets (`0096`) are recognised again; deleted claims run together on one line (`청구항3 삭제청구항4 삭제…`) are separate claims again.
- An application number printed under the header of every page (`24943010.9`) is removed like the header; it had split paragraphs at page breaks.
- Chinese descriptions keep their paragraphs (marked only by an indent); a Chinese claims heading glued to claim 1 (`权利要求书 1. 一种…`) no longer hides the claims.
- Claim numbers in the gutter of two-column scans (the right column's claims, the German claims of an EP publication) are no longer lost, and a claims heading OCR read as `Patentanspriiche` is recognised.
- `okra compare`: review snippets are found again where paragraph numbers or line-end hyphens stood in the way, show whole lines of the text column, and outline the difference in red (also where okra repaired the word, or has no text there).
- `okra compare`: five-digit paragraph numbers (`[00395]`, newer EP publications) are measured as structure, not counted as differences (they made up most differences, and most review verdicts, on such a publication).

## [0.8.1] — 2026-12-04
### Added
- `okra compare` (experimental): sets okra's text of a document against another text of it — a patent office's text layer in its PDF, the office's XML (EPO, USPTO, WIPO, OPS full text), a plain text or another okra output — without taking either as right. It lists the differences with page and context and sums them up: claims set by set and paragraph numbers on each side (gaps, doubles, order), page furniture and margin line numbers left in, agreement and differences by kind (`--summary`, `--html` for a page with charts). `--review` writes a page to judge the differences against snippets of the scan, one key each, estimating each side's errors; decisions are saved and loaded again, and `--decisions` adds them to the summary (or re-checks the decided spots in a newer okra output). `--errors` lists the first text's errors by cause (`l→i`, `ü→ii` …), `--pairs` reports several documents together. See the manual's "Comparing okra with another text".

### Fixed
- A paragraph in another language than its page (an English patent's German and French claims, a German letterhead in an English letter) is read with its own language's model: umlauts, accents and lost claims come back.
- Chemistry: R-group labels in scans are read right: superscripts (`R¹` … `R¹⁰`, `Q²`, `NR⁶R⁷`, `R¹R²C=CR³R⁴`, which OCR turned into `R’`, `R%`, `R®`, `R?`) and subscripts (`R₅` for `Rs`); real primes (`R′`, `R″`) stay.

## [0.8.0] — 2026-12-03
### Added
- Linux (experimental): `okra-<version>-linux-x64.tar.gz` for x86-64 Linux with glibc 2.39 or newer (Ubuntu 24.04 and later, Debian 13, Fedora 40, and similar). Settings in `~/.config/okra`, state and log in `~/.local/share/okra`; the folder chooser uses `zenity` (without it, type the folder's path).
- A logo on the README page.

### Fixed
- Japanese, Korean and Chinese publications whose text is born-digital but whose drawings are scanned images (JP: four drawings to a page): the drawings are now read, their figure labels (`【図９】`, `도면3`, `图5`) tagged `[[FIG. 9]]`, and flowcharts found in them, one chart per figure.
- Flowcharts: a sheet with several figures gives one chart per figure, each after its own figure tag (`[[FIG. 11]]`).
- Flowcharts: box numbers printed inside a box under its text, or beside it in small print, are found much more often.
- Flowcharts: short arrows that OCR read as a "word" (`et`, `«—>`) are no longer erased, so many more connections in block diagrams are found; a line many boxes hang on without arrowheads is written as a bus.
- Japanese drawings shrunk to a quarter page are read at twice the resolution: far more of their boxes and arrows are found.

## [0.7.6] — 2026-12-03
### Fixed
- A PDF okra converted is recognised as such even after Acrobat saved it with comments: when Acrobat drops okra's marker (files with XMP metadata, such as PDF/A) okra recognises its own text layer, and a marker moved into compressed object streams is read from the PDF. Such files are no longer OCR'd again.
- Flowcharts: arrowheads are recognised by their shape (the usual triangle and open styles), so more arrows point the right way.
- Flowcharts: sheets of mirrored or garbled text are no longer written as charts.
- Flowcharts: arrowheads a chart's generic head shapes fit only loosely are found by the shape of the chart's own heads.
- Block diagrams with two arrows side by side between boxes (a request and its response) are recognised as charts.
- Flowcharts: branches, merges and crossing lines drawn with a small gap before the line they join now give their arrows.
- Flowcharts: a decision's answers are completed (one arrow labelled `Yes` makes the other `No`), read from next to the corner an arrow leaves, and a decision asking again (`No` back to itself) keeps its arrow: about twice as many labelled arrows.
- Flowcharts: decisions are found by their four slanted sides, also when their text cuts them up or a loop beside them encloses white space; a loop coming back into the line just under a box now gives its arrows.
- Flowcharts and block diagrams drawn sideways on an upright sheet (the header reads upright, the figure is turned) are read turned.
- Block diagrams in scans: a box drawn around other boxes (a device and its parts) is written as a Mermaid subgraph holding them; a bus line many boxes connect to is a node of its own; arrows with heads at both ends link their boxes without a direction. A bus never gets a label of stray text, and an arrow ending just outside a device box joins the device, not a part inside it.

### Changed
- Flowcharts: arrowhead matching is about twice as fast (hopeless placements are given up early; same results).

## [0.7.5] — 2026-12-02
### Added
- `docs/MANUAL.md`: the user manual, from installation to the command line and the settings, log and state files, with screens of the terminal UI (made by `examples/manual_screens.rs` from okra's own drawing code).

### Fixed
- A born-digital PDF in a watched folder is no longer processed again each time it is saved with comments or other annotations (Acrobat): okra recognises the same document by an incremental save, by its XMP document ID and by its unchanged page text, without writing anything into the PDF.
- Flowcharts: box words garbled by OCR are repaired from the patent's own description, including its coined words (`Allocata` → `Allocate`, `anthenticating` → `authenticating`, `PERICD` → `PERIOD`); glued words are split (`AdmaskOperation`).
- Flowcharts: box numbers OCR missed or misread (handwritten, cut, a neighbour's) are taken from the numbers the description cites for the step, checked against the order of the boxes.
- Flowcharts: `Yes`/`No` labels on arrows out of decisions are found much more often.
- Flowcharts: decisions packed with bold text are found as boxes, and broken connector lines are joined, so more arrows come out right.
- Flowcharts: arrows between numbered boxes follow the step numbers when the drawing gives no clearer sign (a column that flows upward).

### Changed
- `docs/SHOWCASE.md` updated for 0.7.4: chemical formulas, figure tags, chart box numbers, `log₂`, line-number and hyphenation examples.

## [0.7.4] — 2026-12-02
### Fixed
- Flowcharts: a box word is no longer changed into its plural or singular because the other form appears on the sheet (`PROBE SPACING` read as `PROBES SPACING`).
- Folder chooser: on macOS it opens in front of the terminal; Esc in the chooser also closes the folder prompt (no folder added), on macOS and Windows.
- Chemical formulas in scans: subscripts OCR turned into letters or marks are read again from the image: `Ci-Cs` → `C₁-C₆`, `NH,Cl` → `NH₄Cl`, `SO,Cl,` → `SO₂Cl₂`. A digit is written only when it is read with certainty; otherwise the word stays as read.

## [0.7.3] — 2026-12-01
### Added
- Figure labels on drawing sheets are tags (`[[FIG. 3]]`, `[[FIG. 6AA]]`), as printed (`4d`, `3Q2`), so a figure can be found apart from the description's mentions of it; an annotation printed with the label stays with it (`[[FIG. 3]] (Prior Art)`).
- Flowcharts: each box shows its printed number (`300: CHOOSE …`).
- `docs/SHOWCASE.md`: real examples of the Markdown output (page and column markers, claims and the claim tree, formulas, drawing sheets, flowcharts as Mermaid), each with a snippet of the original page; linked from the README.
### Changed
- Terminal UI: the start shows only `okra <version>: starting` and the dots (no step names); `OKRA_STARTUP_TIMES` is gone.
### Fixed
- Flowcharts in scans: box texts keep their short words (`to`, `of`, `and`, `for`) and their word order; a box number OCR misread is repaired from the chart's sequence (`390` → `320`), and a word garbled by one letter from the same word elsewhere on the page (`POQINTS` → `POINTS`).
- Figure labels whose letters OCR read as digits are repaired from the document's other labels (Apple's `FIG. 6AA` read as `644`); labels with up to three letters or digits after the number are read (`3Q2`).
- Logarithms whose small base OCR lost: `log,(4 GB/256 KB)` → `log₂(4 GB/256 KB)` (base 2, e or 10 by what OCR made of it).

## [0.7.2] — 2026-12-01
### Added
- Terminal UI: while it starts, okra shows `okra <version>: starting` with a dot every half second and names any step that takes longer than a moment (reading the log, watching the folders…). `OKRA_STARTUP_TIMES=1 okra` prints how long each step took, to find out what makes a start slow.
- `docs/PERFORMANCE.md`: measured accuracy per language on scans of known text, robustness to skew, low resolution, specks, distortion, JPEG and fax-like scans (chart and table), claim detection and speed; linked from the README.
### Fixed
- Flowcharts in scanned drawings: short arrows drawn between two boxes without touching them (common in US drawings) are read, so charts made of a column of boxes are found with their arrows. Boxes whose text the page's OCR skipped, mostly the questions in decision diamonds, are read again on their own. A table or grid drawn on the same sheet no longer keeps a flowchart from being found.
- Drawing sheets with a sideways screenshot or diagram are turned for reading when the page's orientation is clear, so their labels and texts are read instead of garbage (and no false chart is made from them).
- Windows: after cancelling the folder browser (Esc), the focus returns to okra.
- README: originals go to an `ORIGINALS` folder (since 0.7.0), not next to the file.

## [0.7.1] — 2026-12-01
### Added
- `okra stitch FILE|FOLDER|PATTERN... [-o OUT] [--max-size SIZE]`: several text or Markdown files in one collection file, for LLM tools that accept only a few uploads: a warning that it is a composite, an index with the line each document begins on, every document between BEGIN and END lines naming it. `.md.txt` works for input and output (for tools that refuse `.md`); `--max-size` splits it into parts.
### Fixed
- Claims in scanned claims documents (EP file: claims, text intended for grant, claims translations; WO pamphlets) are found again: okra re-reads the margin for claim numbers that OCR dropped or misread (`4,`, `44` without its full stop, a number printed without one), and takes a claim whose number is lost as the next one when it opens like the other dependent claims. A list item read as `1.` no longer starts a second claim 1. US front pages keep their codes (`[75] Inventor`), numbered references their numbers.
- Chinese, Japanese and Korean claims and paragraphs no longer run together: paragraphs ending in `。` (or `！？：；`) count as finished, a claim written without a space after its number (`3.根据…`, `1 .一种…`) starts a new paragraph, and a page that begins with a claim is not joined to the page before (HK publications: the CN front page's publication number was glued to claim 1).
- Korean and Taiwanese claims are complete: a claim label (`청구항 12`) at the top or bottom of a page is no longer removed as a running header or footer; a claims page that opens with headings (`명 세 서`, `청구범위`) is not joined to the front page; a label whose opening bracket OCR lost (`請求項8】`) counts; and the short last page of the claims is split at its claim numbers. A claim whose number OCR lost entirely is still counted when the claims around it make its place certain.
- Korean scans whose file name doesn't name the office are read as Korean (they were read as English); Japanese publications whose front page carries a patent class like `G06N 3/08` no longer have their text pages treated as drawing sheets; paragraph numbers whose opening bracket OCR dropped (`0001]`) are restored. Scanned Chinese documents are read as traditional or simplified by their characters when the file name doesn't name the office (Taiwanese utility models were read as simplified).

## [0.7.0] — 2026-11-30
### Added
- Output directories (keys P, O, T, M; `--pdf-dir`, `--originals-dir`, `--txt-dir`, `--md-dir`): the OCR'd PDF, the originals, X.txt and the Markdown file can each go to a directory of their own, relative to each file's folder or absolute. **Originals now go to an `ORIGINALS` folder next to the file by default** (until 0.6.2: `X.ORIG.pdf` next to the file).
- Landscape drawing sheets in scans are read the right way up and shown upright in the output PDF (lossless `/Rotate`); landscape figures in born-digital PDFs are read as words instead of single letters.
- Drawing sheets whose labels Tesseract dropped (`5/24`, `FIG. 5` above a large drawing) are read again for them.
- Flowcharts and block diagrams in born-digital PDFs are read from the drawing itself (boxes, lines, arrowheads, the PDF's own text): exact box texts, whole diagrams, Yes/No branches and loops, outer boxes as groups, plain lines without arrowheads; each chart is titled with its figure (`FIG. 5`). Scans keep the image-based reader.
- A drawing sheet with several figures is described figure by figure: each figure's reference signs, numerals and words under its own label.
- Terminal UI: Shift+wheel (or a sideways wheel or trackpad swipe) and ←/→ pan the focused pane sideways for long lines; Tab moves the focus and shows that pane's left edge again. okra now captures the mouse for this: to select text with the mouse, hold Shift (Windows Terminal) or ⌥ (macOS).
### Changed
- The help shows only the current platform's details (keys, folders, the Windows-only notes).
- `g` is "mermaid charts" (claim trees as well as flowcharts and block diagrams); turning it on while a file is in work now gives that file its claim-tree chart.
- Pages with text over an image are no longer called "edrex" in the summary when they are drawing sheets.
- Vector diagrams: fewer false charts (tables, app screens, register diagrams), and in non-patent literature only clear diagrams.
- Simplified Chinese is read with the PaddleOCR tiny model: 5–7× faster on dense pages (a 60-page pamphlet: 157 s → 22 s on a Mac) for a small loss in accuracy. Traditional Chinese and Japanese stay on the medium model.
- Terminal UI: clearing the queue is now `Q` (was `c`), like the other clear commands `L`, `D`, `F`; and destructive commands ask with a plain-language question that only an upper-case `Y` confirms (any other key cancels).
- The help's overview describes the Markdown file `X.md` on its own line.
### Removed
- The temporary `OKRA_TESSERACT_LEARNING` switch of 0.6.2 (timed on Windows: learning on or off makes no difference).
### Fixed
- Born-digital Chinese publications lost their description (and claims) to false "drawing sheets": the section page numbers in the header (`说明书 1/4 页`) were taken for sheet labels.
- A monitored-directory pattern ending in a separator, `dir/**/` (Windows: `dir\**\`), keeps it when added in the terminal UI, so it watches `dir` itself as well as every folder inside it (`dir/**` watches only the folders inside). The terminal UI used to strip the trailing separator. The help (`okra --help`, `okra watch --help`, `?` in the UI, the README) explains the difference: a trailing separator matters only after `**`.

## [0.6.2] — 2026-11-30
### Added
- `okra process -o` prints where the time went: planning, pages (OCR and the rest, summed over the workers) and writing.
- Temporary, for a speed comparison on Windows: `OKRA_TESSERACT_LEARNING=1` turns Tesseract's adaptive learning back on (output then varies slightly from run to run). Will be removed again.
### Changed
- Chinese, Japanese and Korean scans need far less memory: the PaddleOCR engines are shared by the workers (at most 4), so a 56-page Korean scan peaks at 5.8 GB instead of 14 GB, for about 10 % more time.
- Planning a scanned file no longer asks pdfium for a text index on pages without text.

## [0.6.1] — 2026-11-29
### Added
- A PDF open in another program when okra saves it (Acrobat on Windows) no longer fails and gets OCR'd all over again: `X.pdf` stays unchanged and the result is saved as `X.OKRA.pdf` (text files as usual). Once `X.pdf` is closed, okra puts the result in its place and keeps the original as `X.ORIG.pdf` — in watched folders by itself (checked every 30 s), with `okra process` when run again — without OCR.
### Changed
- Faster: planning a file no longer takes minutes on born-digital pages with thousands of small text objects (one KR publication: 143 s → 4 s); the whole test corpus runs about 25 % faster.
- Repeatable: the same scan now always gives the same text (Tesseract's adaptive learning across pages is off; it made a few words differ from run to run). Quality unchanged.
### Fixed
- French publications: claims labelled `[Revendication N]` in the margin are now tagged `[[claim N]]` one by one (before: no claims found, all claim texts in one paragraph).
- A claim number that OCR read with a comma (`4, The system …`) no longer drops that claim from the claim tags.
- Deskew tilted some straight pages slightly (0.2°), which made OCR read two short columns as one: on the last claims page of a US patent, claims 21 and 22 were lost. The angle is now confirmed at a finer resolution before a page is turned.
- Options written before the command (`okra --text md --mermaid process X.pdf`) were silently ignored: `process` wrote only `X.txt`, plain text, no mermaid. They now apply to `process` and `watch` (and `--state` to `forget`); an option given after the command wins. `--dir` and `--settings` before a command are an error (they belong to the terminal UI).

## [0.6.0] — 2026-11-29
### Added
- `okra --help` and `okra -h` give the exact syntax of every command, including `okra forget FILE...` and `okra forget --all`; the terminal UI's options are listed under their own heading (no more `Terminal UI:` on every line); `forget`, `process` and `watch` describe their arguments.
- A skipped file is reported with the reason and what to do: processed before (`okra forget FILE` to process it again, for other text outputs say), already has okra's text layer (copy X.ORIG.pdf to a new name), dismissed, failed twice.
- `okra process` and `okra watch` show progress bars in place (current file and total, with ETA); `--no-progress` turns them off (off anyway when output is not a terminal).
- Windows: the folder browser is the modern Explorer folder picker (was the old tree dialog).
- Deskew (setting, on by default; `--no-deskew`, key `w`): scanned pages are straightened, dark borders and shadows cropped, and laid out on US Letter (US documents) or A4, with the running header at the same height on every page; OCR and the text layer use the straightened page.
- With `--mermaid`, flowcharts in papers and other non-patent literature too, when the diagram reads clearly (also when the figure is an embedded image).
- okra tells patents from non-patent literature (file name, else page 1) and runs only the processing that applies: no claim or drawing-sheet tags in papers and standards, no heading or footnote tags in patents. The log file records the kind and why.
- Non-patent literature: the EPO's stamp (`XP-002464573`, `downloaded by EPO on …`) is tagged `[[epo stamp]]`.
- Tables with drawn cell borders, and journal-style tables with only horizontal rules (born-digital PDFs), are written as tables (Markdown pipe tables, readable in the .txt too) between `[[table]]` and `[[end table]]`, instead of as scrambled cell fragments; a table running on to the next page is one table.
- Standards: tables of contents are tagged `[[contents]]` (their entries are no longer taken for section headings), and bitstream syntax tables (`for (…) {`, `avatarCount 16 uimsbf`) are kept as code with their columns.
### Fixed
- Running headers and footers of several lines set off by a horizontal rule (forms, legal and administrative documents) are no longer repeated in the text on every page.
- A few false code blocks (a lone brace in a book, contents entries in a datasheet).
- edrex files: paragraphs are no longer split at every line on double-spaced pages; claims headed `Claims 1. …` are tagged.
- German utility models set in a monospace font: the claims are no longer taken for program code.
- Drawing sheets: an almost empty text page is no longer taken for a drawing sheet, and sheets OCR can't read (rotated) are recognised by their label or position (edrex: all sheets now numbered).

## [0.5.0] — 2026-11-29
### Added
- Program code set in a monospace font (such as the XML schemas in ISO standards) is kept as written, with its line breaks and indentation, between `[[code]]` and `[[end code]]` (a fenced block in Markdown).
- A plain-text log file, `okra.log`, next to the state database: per file the folder it was found in, when it was detected, started and finished, pages OCR'd or born-digital, dithering, language and the files written.
- Formulas over several lines (fractions, sums, matrices) are tagged once, as a whole, with their number, instead of in fragments.
- Scientific papers: footnotes no longer interrupt the paragraph they fall into; they follow it, tagged `[[footnote]]`.
- Scientific papers and other non-patent literature: section headings are tagged `[[section 2.1]]` (as numbered in the document), and the abstract, keywords and bibliography `[[abstract]]`, `[[keywords]]`, `[[references]]`; the file header tells readers that the references are cited works, not the document's content.
- Text files: display formulas are tagged `[[formula (3)]]` (with their printed number), with a warning in the header that their transcription may be incomplete.
- Misread identifiers in a series are repaired (`al` among `a2`, `a3` becomes `a1`).
- Hyphenated compounds split at a line end keep their hyphen when both halves are words (English and French, e.g. `time-varying`).
- Terminal UI: the directory field can be edited in place (cursor, word moves, selection with Shift, select all, copy/cut/paste with the system clipboard or the terminal's paste); `e` edits the selected directory; `o` (or Ctrl+O in the field) opens the system's folder browser. Pasted or dropped paths with escaped spaces or quotes are made plain.
- Terminal UI: asks the terminal for a readable window size at start and remembers the size at quit (Terminal.app, iTerm2; Windows Terminal ignores it: set the profile's launch size).
- Claims are tagged `[[claim N]]` at the start of each claim (also several claim sets in different languages, CJK claim labels), and each claim set is preceded by its dependency tree: `[[claim tree]] 1 ← 2, 3; 4 ← 5` (claims 2 and 3 refer back to 1, …); with `--mermaid` also as a mermaid chart.
- Optional, best effort: flowcharts on drawing sheets as mermaid diagrams in the text files (`--mermaid`, or `g` in the terminal UI). Boxes and their texts are found reliably, most arrows in clean charts; each diagram carries a comment saying it is an uncertain machine reading.
- Drawing sheets are tagged `[[drawing sheet 3/7]]` in the text files and described in one line: their figures, a legend of the reference signs on them with the terms the description gives them (`12 first detection unit`), and their labels, instead of OCR fragments. Born-digital publications get their drawing sheets OCR'd for this.
- The log and `okra process` show, per file, the processing time and the time since it was queued (`12 s (since queued 1 min 05 s)`), and note edrex files.
### Changed
- First public release: feedback link in the help screen, `okra --help` and the READMEs; issue templates for bug reports and suggestions.
- Text files: the explanation at the top lists only the markers the file uses (no claim notes in a paper, no bibliography notes in a patent); the note on backticks only in Markdown.
- Terminal UI: in resize mode, ←/→ move the vertical divider by one column (was 5% of the window width).
- Terminal UI: file names in the queue are left-aligned over their progress bars.
### Fixed
- Born-digital PDFs made with TeX: accented letters are whole again (`Télécom`, `Université`, `San Martín` instead of `Tel´ ecom`, `Universite ´`, `Mart ´ın`).
- Scientific papers: running headers and footers (`VOLUME 9, 2021 75189`, author/title lines) are no longer in the text, and printed page numbers at the page corners (also 5-digit, `6 of 18`) are used for the page markers. Chinese patent raster copies: the running header is removed too.
- Born-digital PDFs with hidden text (figures embedded as whole cropped pages) no longer get that text duplicated in the output.
- Windows: no more "Number of remaining pixels = 0" flooding the terminal (Tesseract's image library was built in its debug configuration; now always optimised, and its messages are silenced).
- edrex files: in the output PDF the edits are now selected and copied in the place where they belong, together with the surrounding text.

## [0.4.0] — 2026-11-27
### Added
- Monitored directories can be patterns: `~` for the home folder (also on Windows), `foo*` (folders beginning with foo), `foo/*` (one level under foo), `foo/*/*` (two levels), `foo/**` (any depth inside foo). New matching folders are picked up within 30 seconds. Works in the terminal UI, `--dir` and `okra watch` (quote patterns on the command line).
- Terminal UI: Tab completes the path in the add-directory prompt and lists the matching folders; patterns show how many folders they match.
- Forward slashes work as path separators on Windows.
### Fixed
- The number of cores is capped at what the machine has (setting, `+` key, `--cores`).

## [0.3.0] — 2026-11-27
### Added
- Terminal UI: `?` opens a help screen (what okra does, keys, commands, things to know). `okra --help` shows the same overview and notes; `okra -h` a short summary.
### Changed
- Terminal UI: keys are highlighted. The settings have their own pane showing each key and value (`l` language, `t` txt, `m` md, `n` Markdown name, `+/-` cores), and these keys work from any pane; Tab cycles Directories, Queue and Log.
### Fixed
- EP "edrex" files (scans with a text header and the applicant's edits as text) are OCR'd again instead of being taken for born-digital files. Each edit is merged into the scanned line where it belongs; the purple-blue edit marks (bars, crosses) stay visible but are left out of the text files and okra's text layer, and can't be selected or copied. Running headers that vary (`*AMENDED*`, `CLAIMS`), page numbers in odd places and double-spaced paragraphs are handled better on all scans.
- `okra process FILE -o OUT` uses all cores (pages in parallel), like in-place processing.
- Dithered scans (thin type full of white pinholes, common at the EPO) are detected per page and their ink is thickened before OCR: on a test pamphlet word accuracy rose from 87% to 96.5% and all paragraph numbers are read correctly. Clean scans are unchanged.

## [0.2.0] — 2026-11-26
### Added
- Portable downloads: `okra-<version>-macos-arm64.zip` and `okra-<version>-windows-x64.zip` with everything needed (OCR models, pdfium, on Windows the Visual C++ runtime), a README and the third-party license notices. No installation or admin rights.
- Terminal UI: the key help is shorter and wraps onto a second line on narrow terminals; if it still doesn't fit, it ends with `…`.
- Terminal UI: the queue and the log scroll. Tab moves the focus between the directories, queue, log and settings; ↑/↓, PgUp/PgDn and Home/End scroll the focused pane, which shows a scrollbar and the visible range when its content doesn't fit.
- Terminal UI: `r` enters a resize mode where the arrow keys move the pane dividers (←/→ directories | queue, ↑/↓ the log pane); Esc leaves it. The sizes are saved.
- `okra forget FILE...` / `okra forget --all`, and `F` in the terminal UI: forget files in the state database, so failed and dismissed files are tried again. Files okra already converted stay skipped (they carry okra's marker).
- Terminal UI: run `okra` to watch the saved directories, with a progress bar per file, a global progress bar with ETA, the log and the settings (directories and their priority, cores, language, text outputs); keys to add/remove/reorder directories, pause, clear the queue, the log or the directories. Settings are saved; `--dir`, `--cores`, `--lang`, `--text` override them for one session.
- `okra watch DIR...` watches directories (top level) and processes new PDFs once they've stopped changing; the first directory has priority. Pages are OCR'd in parallel on all cores (`--cores N`), also by `okra process`; a 55-page scan takes ~11 s instead of ~87 s on 14 cores.
- `okra process FILE...` works in place: `X.pdf` gets the text layer, the original is kept as `X.ORIG.pdf` (an exact clone: times, permissions, ACLs, extended attributes/streams; an existing backup is never overwritten, the next one is `X.ORIG.2.pdf`); the replaced `X.pdf` keeps all its attributes too, `X.txt` is written next to it. Processed files are remembered in a state database (`--state`) and recognised by content or by okra's `/OkraVersion` marker, even after renaming; a file that fails twice is left untouched until it changes. Born-digital files are not modified. `--output` still writes a separate file.
- Chinese, Japanese and Korean scans are OCR'd with PaddleOCR (models in `models/` next to the program, or `--models DIR`).
- The language is detected automatically (`-l auto`, the default): from the office in the file name, else from the script of a body page and the text; each page is checked by its own script (a Korean WO pamphlet's English search report is read in English). `-l CODE` forces one language. The decision and its evidence are printed.
- Born-digital pages (e.g. EP, CN, JP publications) get the same clean text as scanned ones: no line numbers or running headers, paragraph numbers at paragraph starts, page and column markers. Born-digital files are left byte-for-byte unchanged.
- Layout analysis: printed line numbers, running headers and footers no longer appear in the `.txt`/Markdown; every paragraph starts with its number (hanging and JP-style numbers included); paragraphs broken by a column change are joined; page markers use the printed page number (gaps filled from the document's numbering; unnumbered leading pages are `[cover page k]`); pages with printed column numbers (US grants, EP) get `[col. N]` markers, inside paragraphs that run over a column break; misread paragraph numbers that break the sequence are repaired.
- Project renamed from `ocrauto` to `okra`.
- `--text txt,md|none` chooses the text outputs (default `txt`); the Markdown file (`## Page N` headings, escaped markup) is named by `--md-name md|md.txt|_md.txt`.
- `okra process FILE [-o OUT] [-l LANG]` (now `-l auto|eng|deu|fra|jpn|kor|chi_sim|chi_tra`): OCRs a PDF with Tesseract and writes a searchable PDF (invisible text layer in reading order, pages unchanged) and a `.txt`. Old invisible OCR layers are replaced; pages with visible text (born-digital) are not OCR'd, their text is extracted.
### Changed
- `.txt` and Markdown: page and column breaks are inline markers `[[page N]]`, `[[cover page N]]`, `[[col. N]]` where the page or column begins (in backticks in Markdown), the same for every break. A paragraph that runs over a page break now stays whole, like one over a column break, and a word split across the break is rejoined with the marker after it. No more form feeds or `## Page N` / `### Column N` headings. Both files start with a one-line `<!-- … -->` comment that explains the markers (hidden when Markdown is rendered).
### Fixed
- Text output: a hyphen at a line end is kept when the document writes that word with a hyphen elsewhere (`discontiguously-arranged`, `prior-art`), instead of gluing the parts together.
- OCR: claim steps read as `¢)` are written `c)`, and a closing quote read as `™` after an opening `“` is written `”`.
- Text layer: search and selection highlights now cover whole words in Chrome/Edge (the space after each word is positioned separately).

## [0.1.0] — 2026-11-25
### Added
- Project scaffold, docs, CI. `--version` shows the version and build time.
