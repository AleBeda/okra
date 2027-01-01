# <img src="logo/okra-icon.svg" alt="" height="34"> okra user manual

okra turns patent PDFs, scanned or born-digital, into searchable PDFs and clean text, by itself, for every PDF that lands in the folders you tell it to watch. This manual walks through it from the first start; the screens are okra's own (version 0.14.0; the files shown are examples).

Contents: [Why okra](#why-okra) · [Installation](#installation) · [First run](#first-run-the-terminal-ui) · [Watching folders](#watching-folders) · [Processing and progress](#processing-files-and-progress) · [Parallel and in turn](#what-runs-in-parallel-and-what-in-turn) · [Cores](#cores) · [The log](#the-log) · [Folder patterns](#folder-patterns) · [Text outputs](#text-outputs-txt-and-md) · [Mermaid and other options](#mermaid-charts-and-other-options) · [Clearing and forgetting](#clearing-the-queue-and-the-log-forgetting-files) · [Command line](#the-command-line) · [Comparing with another text](#comparing-okra-with-another-text-experimental) · [Settings, state and log files](#settings-state-and-log-files) · [Feedback](#feedback) · [Appendix: the settings file](#appendix-the-settings-file)

## Why okra

Patent work runs on PDFs that are hard to use as they come: scans without text, scans with a poor old text layer, born-digital files whose text is fine but laid out for print. okra deals with them in bulk:

- **Searchable PDFs.** Each scanned `X.pdf` gets an invisible text layer, so you can search and copy from it in any PDF reader. The pages look as before; skewed scans are straightened. The original is kept, unchanged, as `ORIGINALS/X.ORIG.pdf`.
- **Clean text for reading, citing and AI tools.** `X.txt` and `X.md` hold the text in reading order: columns in sequence, paragraphs joined across lines and pages, line numbers and running headers removed, with markers where printed pages and columns begin (`[[page 5]]`, `[[col. 9]]`) so a passage can still be cited. Claims are tagged (`[[claim 3]]`) with a claim tree, and numbered embodiments where the description explains them in detail (`[[embodiment 2]]`); drawing sheets get a line naming their figures and reference signs; tables, formulas and code are marked. Flowcharts can be redrawn as Mermaid charts. See the [showcase](SHOWCASE.md) for real examples.
- **Hands-off.** Drop files into a watched folder (or have a download tool do it) and okra picks them up, processes them in the order you set, and remembers what it has done.
- **Many languages.** English, German, French (Tesseract); Chinese, Japanese, Korean (PaddleOCR). The language is detected per document and checked per page.
- **Private.** Everything runs on your computer; no file leaves it.

## Installation

1. Download `okra-<version>-macos-arm64.zip` (Apple silicon Macs), `okra-<version>-windows-x64.zip` or `okra-<version>-linux-x64.tar.gz` (experimental; x86-64 with glibc 2.39 or newer, e.g. Ubuntu 24.04) from the [releases page](https://github.com/AleBeda/okra/releases).
2. Unzip it (Linux: `tar xzf`) anywhere, for example in your home folder. There is no installer and no administrator rights are needed; keep the folder's files together (okra finds its PDF engine, `tessdata/` and `models/` next to itself).
3. First start:
   - **macOS:** files downloaded with a browser are quarantined, and macOS refuses to open unsigned programs. Remove the quarantine once, in the terminal: `xattr -dr com.apple.quarantine /path/to/the/okra/folder`.
   - **Windows:** if SmartScreen says it protected your PC, click *More info*, then *Run anyway* (or, before unzipping, right-click the zip → *Properties* → tick *Unblock*). On some PCs the first start takes several seconds while Windows checks the program.
   - **Linux:** nothing to do. The folder chooser (`Ctrl+O` in the UI) uses `zenity`; without it, okra asks you to type the folder's path.
4. Start it from a terminal in that folder: `./okra` (macOS, Linux) or `okra` (Windows). A terminal window of at least 110 × 34 characters is best; okra asks for one and remembers the size. Windows Terminal ignores such requests: set *Launch size* in its profile settings (for example 120 × 40).

To update, unzip the new version and use it instead; your settings and okra's memory of processed files stay where they are (see [Settings, state and log files](#settings-state-and-log-files)).

**Knowing when there is a new version.** okra doesn't go on the network unless you ask it to. With `U` in the settings (Advanced), `check_updates = true` in the settings file or `--check-updates`, it asks GitHub once a day, at start and then every 24 hours while it runs, for the latest release, and shows `0.19.0 available` in green in the header (in `okra watch`, a line; in both, an entry in the log). The address asked is `https://api.github.com/repos/AleBeda/okra/releases/latest`, through `curl` (part of macOS, Windows 10 and later, and most Linux systems); GitHub learns your computer's network address, as for any web page, and nothing else is sent. The address stays with GitHub: it doesn't reach okra's developer. The answer is remembered for a day in `update-check.txt` beside the settings file. Downloads: [the releases page](https://github.com/AleBeda/okra/releases/latest). Without a network, or behind a firewall that blocks it, nothing is shown and nothing else happens.

**Trying it first.** `okra demo` copies two sample patents into `okra-demo` in your home folder (or the folder you name), converts them and opens the folder: a scanned US grant and a born-digital German patent, two of the author's own, so you can see what okra makes of a document before giving it yours. In the terminal UI, `T` does the same while no folder is watched yet: the folder is added to the Directories, and you watch the two files being converted.

## First run: the terminal UI

Started without a command, okra opens its terminal UI:

![The terminal UI on its first start: empty Directories, Queue and Log panes, the settings line and the key line](manual/first-start.svg)

From top to bottom:

- **The header**: okra's version and build time, whether it is running, paused or in standby (both shown in orange, so a stopped okra is seen at a glance), the number of cores it may use and the estimated time for all known work (ETA). After three minutes with nothing to do, okra goes into standby: it looks at the folders every few seconds instead of twice a second, which spares the computer. A key, a click, the window brought to the front or a new file wakes it at once (a new file within a few seconds).
- **Directories (priority)**: the folders okra watches, highest priority first.
- **Queue**: the files waiting or being processed, each with its progress.
- **All work**: one progress bar for everything known: pages done this session against those still to do.
- **Log**: what okra did, newest last; it is kept between sessions.
- **The status bar** (light on dark grey): the active settings in brief: the language, the text outputs, what is switched on, the preset, and the output folders that are not the default. The number of cores is in the header.
- **The key lines**: the keys you can press now.

**Moving around.** `Tab` moves the focus from pane to pane (Directories → Queue → Log); the focused pane has a coloured border. In it, `↑` `↓` `PgUp` `PgDn` `Home` `End` (or the mouse wheel) scroll; in Directories they select a folder. Long lines can be panned sideways with `←` `→` or Shift+wheel; `Tab` brings the pane back to its left edge. `R` enters resize mode, where the arrow keys move the dividers between the panes (`Esc` when done). `s` opens the settings (see [Settings](#settings)). `?` opens the full help:

![The help overlay over the terminal UI, listing what okra does and every key](manual/help.svg)

Every key is also listed there; `q` quits. While no folder is watched, the Directories pane says how to add one, and `T` adds a folder of two sample patents to try okra on (see [Installation](#installation)). Keys that clear something (`Q`, `L`, `D`, `F`) ask first, and only an upper-case `Y` confirms.

## Watching folders

Press `a` to add a folder: type its path (`~` is your home folder, `Tab` completes names, pasted paths are fine) and press `Enter`.

![Adding a directory: the path ~/Patents/Inbox typed in the directory field](manual/add-directory.svg)

Or press `Ctrl+O` to pick folders in the system's folder browser: one, or several at once (`Cmd`-click or `Ctrl`-click, `Shift`-click); you can still open a folder by double-clicking before choosing. The browser opens in the folder holding the directory you added last, where monitored directories often sit side by side; okra remembers that folder in its settings, also after you remove the directory again. The folders chosen are added right away and okra returns to its normal mode (`Esc` in the browser means "no folder after all"). The field you type in is highlighted like the status bar.

okra then watches the folder: every PDF (and Word file, see below) already in it that okra hasn't processed is queued, and new ones are queued as they arrive, once they stop changing (a file still being copied or downloaded is left until it is complete). Only the folder itself is watched, not its subfolders; for those, see [Folder patterns](#folder-patterns).

In the Directories pane, `e` edits the selected entry, `x` removes it (its queued files leave the queue), `K` and `J` move it up and down, and `D` removes them all. The order is the priority: see the next sections.

## Processing files and progress

![okra at work: two folders watched, four files in the queue with progress bars, the log of finished files](manual/working.svg)

For each file okra:

1. checks whether it has seen the file before (by content, so a renamed or copied file is recognised) and whether the file carries okra's own marker (then it is skipped: okra never OCRs its own output again);
2. reads its pages: born-digital pages give their text directly, scanned pages are straightened and OCR'd, page by page;
3. writes the results: the searchable PDF in place of `X.pdf`, the original to `ORIGINALS/X.ORIG.pdf`, and the text files.

In the queue, each file shows its pages done out of its pages (`57/81`) with a bar; a file not yet started shows `(waiting)` until okra has looked at it. The *All work* bar and the ETA cover everything queued; the ETA learns from the pages done (scanned Latin pages, Asian pages and born-digital pages each at their own speed).

`Space` pauses: running pages finish, no new ones start; `Space` again resumes. Quitting with `q` (or `Ctrl+C`) stops at once: a file whose outputs are being written finishes first (seconds) and the pages being read are dropped. The pages already read are kept: at the next start an unfinished file goes on from where it stopped (the log says how many pages it kept), unless okra or the settings that shape a page (language, presets, charts, straightening …) changed since, which read it again from the start. In the Directories pane a green `▶` marks the folders whose files are in work.

A long file need not hold up the others. In the Queue pane (`Tab`), `↑`/`↓` select a file, then:

- `h` holds it: it keeps its place and the pages already read, but no core takes it up, also after a restart, until `h` releases it;
- `l` moves it behind the other files of its folder;
- `x` removes it from the queue: it is dismissed, as `Q` dismisses all, and taken again only if it changes (or after `F`).

A queued file deleted or moved away leaves the queue.

![Paused: the header says paused](manual/paused.svg)

Born-digital PDFs (with real text) are not modified; only their text files are written. So are Word files (`X.docx`, such as amended claims filed with tracked changes): okra reads their text directly, with Word's own list numbers, and leaves the file as it is (Word's lock files, `~$X.docx`, are ignored). A born-digital file you annotate and save again (comments in Acrobat, say) is recognised as the same document and not processed again; if you change its text, it is. A PDF that is open in another program when okra wants to replace it is retried for a while; if it stays open (Windows), the result is saved as `X.OKRA.pdf` and put in place once the file is closed.

## What runs in parallel and what in turn

okra splits files into pages and keeps every core busy:

- **Pages run in parallel**, within a file and across files: a 60-page scan on 12 cores is done in about a twelfth of the time it would take page by page.
- **Folders are served in priority order.** The first folder in the list has all the cores it can use; the second gets cores only when the first has no pages left to give, and so on. A large batch in a low-priority folder therefore never delays a file dropped into the top folder: its pages start as soon as a core is free.
- **Within a folder, files go in the order they arrived.** A file's pages start as soon as the file has been looked at, so the next file usually starts while the previous one's last pages are still running.
- **Each file is finished on its own**: its PDF and text files are written as soon as its last page is done.

Moving a folder up or down (`K`, `J`) re-ranks its queued files at once.

## Settings

`s` opens the settings over the screen; `Esc` (or `s`) closes it. `↑` `↓` select a setting, `Space`, `Enter` or `→` change it (`←` goes back: fewer cores, the previous value). Each setting also has its own key, which selects and changes it in one go. Changes apply at once and are saved; the changed value flashes twice.

![The settings: processing, text outputs, per-file log, where the files go and advanced, each with its key and value](manual/settings.svg)

| Group | Settings (key) |
|---|---|
| Processing | cores (`+` `-`), preset (`p`), deskew (`d`), reorder PDF (`r`), turn sheets (`u`), language (`l`) |
| Text outputs | txt (`t`), md (`m`), md name (`n`), charts (`c`) |
| Per-file log | log (`g`): off, summary, detail |
| Where the files go | PDF (`P`), originals (`O`), txt (`T`), md (`M`), logs (`G`) |
| Advanced (rarely needed) | smiles (`S`), latex (`X`), figure charts (`f`), critic markup (`K`), follow links (`L`), stitch by recipes (`A`), set aside stitched (`E`), check for updates (`U`) |

The main screen keeps only actions (adding folders, pausing, clearing, quitting), so a stray key never changes a setting.

## Cores

okra uses as many cores as the machine has, unless told otherwise. In the settings, `+` and `-` change the number while it runs (the header shows it); the setting is saved. Use fewer when you want the computer for other work: okra's pages run at full speed on each core it may use, so leaving two or three free keeps everything else responsive. On the command line, `--cores N` does the same for that run.

## The log

![The log pane with the focus: finished files with their pages, language, backup and times](manual/log-focus.svg)

Each line is one event, with the file and the details:

| Event | Meaning |
|---|---|
| `done` | the file was processed: pages, how many were OCR'd, the language, where the original went, the processing time and the time since it was queued; born-digital files: "text files only"; numbering problems found by the [numbering check](#text-outputs-txt-and-md) ("check the text: …", in red) |
| `failed` | (in red) an attempt failed, with the reason; a file is tried twice, then left alone until it changes (or until you forget it) |
| `skip` | the file is okra's own output (it carries okra's marker), or a born-digital document you annotated and saved again (okra recognises it as the same document). A file skipped again keeps a single line, moved to the top with how often and when last: `(×4, last 15 Dec 10:42)` |
| `dismissed` | the file left the queue unprocessed (queue cleared, folder removed) |
| `forget` | files were forgotten, so they will be processed again when seen |

The pane holds the newest 200 entries; scroll it with the focus on it (`Tab`). Warnings (failures, numbering problems) are shown in red. A fuller log, `okra.log`, which keeps every skip, is written as a plain-text file: see [Settings, state and log files](#settings-state-and-log-files).

## Folder patterns

A directory entry can be a pattern, to watch many folders at once:

| Entry | Watches |
|---|---|
| `~/Patents` | that folder only |
| `~/Patents/2024*` | every folder in `~/Patents` whose name begins with `2024` |
| `~/Patents/*` | every folder one level inside `~/Patents` |
| `~/Patents/*/*` | every folder two levels inside |
| `~/Patents/**` | every folder inside `~/Patents`, at any depth, but not `~/Patents` itself |
| `~/Patents/**/` | the same, and `~/Patents` itself |

The pane shows how many folders an entry stands for (`→ 14 dirs`). New folders that match are picked up within 30 seconds. A trailing `/` matters only after `**`; for a plain folder, `foo` and `foo/` are the same. On Windows, `\` works as well as `/`. A relative entry (`.`, `Inbox`, `../Patents`) is made absolute from the folder okra was started in, and shown so. On the command line, quote patterns so the shell leaves them alone: `okra watch "~/Patents/**"`.

**Folders reached through links.** A watched folder may hold a Finder alias, a Windows shortcut, a symbolic link or a junction to another folder: a related case kept in a sibling folder, say, so its files are not copied. okra watches that folder too, as an entry of its own shown below yours in the Directories pane (`+ ~/Patents/EP87654321/**/  ← EP12345678/parent case`): with its subfolders when the link was found through a `**` pattern, alone otherwise, with the priority of the entry where the link was found. These entries are not saved: delete the link and the entry goes within 30 seconds. A folder already watched is not added again, so links that lead back do no harm. An alias to a disk that is not connected is skipped (okra mounts nothing and asks nothing); links to single files are ignored. To turn this off: `L` in the settings (Advanced), `follow_links = false` in the settings file, or `--no-follow-links`.

## Text outputs (.txt and .md)

Two text files are written for each PDF, both by default; in the settings, `t` and `m` switch them on and off:

- **`X.txt`**: plain text in reading order, with `[[markers]]` for printed pages and columns, claims, embodiments, drawing sheets, tables and formulas. The first line says what the file is and how to read its markers. Every marker, what it means and how far it can be trusted: [the marker reference](MARKERS.md).
- **`X.md`**: the same as Markdown: headings, lists, tables and code formatted, the markers in backticks. Easier to read in an editor and well suited to AI tools.

**Patent text and other documents: the file name matters.** okra's patent rules (claims and the claim tree, paragraph-number repairs, embodiments, drawing sheets, the numbering check) apply only to patent text. Applied to a letter or a search report, they would make claims of its numbered points. okra decides what a file is mainly from its **name**, then from its first page. In the name, spaces, hyphens and underscores count as the same separator and capitals don't matter (`Written-opinion`, `written_opinion` and `WRITTEN OPINION` are read alike):

- an EPO XP number (`XP002712345.pdf`) is non-patent literature;
- a document of an EPO file wrapper, named as the European Patent Register downloads it (`17830981-2019-01-18-CLMS-Claims.pdf`: application number, date, document type), is decided by its type: claims, description, drawings, abstract, publications, texts for grant, priority and cited patent documents are patent text; any other type (communications, opinions, search reports, replies, forms, receipts) is an *office or party document*, read as plain text. A reply that contains a set of claims under a claims heading keeps its claims;
- a name that says it is an office document (`WOISA`, `ISR`, `IPRP`, `written opinion`, `search report`: `WO2014161234_WOISA.pdf`, `WOISA-Written-opinion---Form-237.pdf`) is one;
- a name that starts with a patent office's code and a number (`EP0000655B1.pdf`, `WO2014161234.pdf`, `US8676707.pdf`) is a patent publication;
- otherwise the first page decides: INID codes (`(11)`, `(21)`, `(54)` …) make a patent, an office form number (`Form PCT/ISA/237`) an office document, a DOI or ISSN an article. A file that none of this decides is treated as patent text.

Within any document, a page that carries an office form number (`EPO Form 2906`, `Formblatt 1038`, `Formulaire PCT/ISA/237`, `PTO/SB/08`; in documents not taken for patent text also one printed sideways in the margin) is an office page and is read as plain text.

So **keep the names as downloaded**. Renaming a written opinion `WO2014161234.pdf` makes it a patent publication by its name, and only the form numbers on its pages keep okra from looking for claims in them; renaming a file-wrapper document loses its type. The per-file log says how each file was decided (`kind  office or party document (file-wrapper document of type 1224)`).

**Embodiments.** Where a description numbers its embodiments explicitly (`Embodiment 1`, `第2実施形態`, `实施例3`, `실시예 4`: typical of Asian applicants), `[[embodiment N]]` marks the one place where embodiment N is explained in detail: its headline if it has one (Japanese publications head each embodiment), else its first mention after the list of drawings. Mentions elsewhere (the list of drawings, "as in Embodiment 1") are not marked, so searching for `[[embodiment 2]]` finds that spot alone.

**Numbering check.** Paragraph and claim numbers run 1, 2, 3 … by rule, so okra checks them in every patent document. Where a number is missing, okra first looks for it between its neighbours (a paragraph number with damaged brackets, `.0177]`, or claims run together on one line) and starts the paragraph or claim there. What is still missing, doubled or out of order is reported after the file (`check the text: paragraph numbers: 0206 missing`) and in the log, so you know which outputs to look at. A sequence listing is checked the same way: rows against their position numbers, codons against the amino acid printed under them (`check the text: sequence listing: 12 of 284 rows don't add up to their position numbers`).

In the settings, `n` chooses the Markdown file's name: `X.md`, `X.md.txt` or `X_md.txt`. The content is the same; the `.txt` endings help where a tool or a web upload accepts only `.txt` files, or where `.md` files would open in an app you don't want. `X.md.txt` keeps both hints; `X_md.txt` suits tools that are confused by two dots.

**Where the files go.** By default everything goes next to `X.pdf`, and the original into an `ORIGINALS` folder there. In the settings, `P` `O` `T` `M` `G` set a directory for the OCR'd PDF, the originals, `X.txt`, the Markdown file and the per-file logs (`LOGS` by default). A relative directory (`text`) is relative to each file's folder; an absolute one (`~/Patents/Text`) collects the files of all folders. Leave the field empty for "next to `X.pdf`".

**Per-file log.** With the log on (settings: `g`; `--log summary` or `--log detail` on the command line), okra writes `X.okra.log` for each PDF into the `LOGS` folder next to it. *Summary*: where the file was found, when it was detected, started and finished, its pages (scanned, born-digital, drawing sheets), the language and how it was decided, the numbered paragraphs, claims, embodiments, tables and formulas found, the numbering check's result, and what was written where. *Detail* adds each page: its kind, a drawing sheet's figures and reference signs, and each chart with its boxes and arrows, and whether it is complete by okra's rule (every box connected and readable) or which boxes are in doubt. Beside each log okra writes the same facts as JSON, `X.okra.json`, for statistics over a batch (pages, language, counts, the numbering check, times, outputs; at the detail level each page's line as in the log). The general log file, `okra.log`, gets the summary for every file in any case. A log is replaced when its file is processed again.

**One file for many** (`okra stitch`, command line only): several text or Markdown files in one collection file, for tools that accept few uploads; see [The command line](#the-command-line).

**Chemical structures.** On scanned pages of patents, a chemical structure drawn in the text is marked where it stands, `[[chemical structure (I)]]`, with the label printed beside it (or named by the sentence before it), in place of the letters OCR makes of its bonds and atom labels. With `--smiles` (or `S` in the settings, under Advanced), okra also reads each structure and writes it as [SMILES](https://en.wikipedia.org/wiki/Simplified_Molecular_Input_Line_Entry_System) after the marker: `[[chemical structure (I)]] CC(=O)Oc1ccccc1C(=O)O`. This needs the **chemistry model add-on**: download `okra-chem-models-2.zip` from [its release page](https://github.com/AleBeda/okra/releases/tag/chem-models-2) and unzip it into the `models` folder next to okra (it creates `models/molscribe/`, 136 MB). The add-on has a number of its own, which changes only when its models do: when you install a newer okra, unzip the same archive into the new okra's `models` folder (or move `molscribe` there), unless the new okra asks for another number. The add-ons attached to okra 0.16 to 0.19 (`okra-chem-models-0.19.0.zip` and the like) still work where they have the same models: those of 0.18 and 0.19 count as add-on 2. It is a machine reading of a drawing (by [MolScribe](https://github.com/thomas0809/MolScribe)), stereochemistry included, a stereocentre drawn with a wedge read from the drawing (right in all 79 structures checked), and a variable group (R, X, Ar) comes out as `*`, named after the SMILES by a CXSMILES atom label (`*C1=CC=CC=C1 |$_R1;;;;;;$|`: the first atom is the R group R¹; `X`, `Ar` as printed): check important structures against the PDF. Each structure takes about 0.2 s, and the model, once loaded, takes about 0.3 GB of memory; okra frees it again when no structure has come for a while (2 minutes at the most); a document without structures never loads it. **okra can put the add-on in place for you.** When chemistry is switched on (`S`, or `--smiles` in a terminal) and the add-on is missing, okra looks for a copy you downloaded, in its own folder, the folder above it and your Downloads folder (one folder down included): the zip, or the `molscribe` folder unzipped. If it finds one with the right number, it asks whether to install it: a zip is unzipped into `models` (the download can then be deleted), a folder is moved there (or copied, where it can't be moved; the original can then be deleted). If it finds none, it offers to download the add-on with the number it needs from its release page on GitHub (73 MB; nothing is sent but the request for the file, and GitHub learns your computer's network address, as for any download). An add-on with another number already in `models` is moved aside to `models/molscribe.old`, which can be deleted. Saying no is fine: the terminal UI asks once per session. Without a terminal (in a script), okra asks nothing. If the add-on is still not where it belongs, or is not the number this okra needs, `okra process` and `okra watch` with `--smiles` stop before reading any file and say what to download, which folder must hold its files, and where they found a misplaced copy (in the okra folder, one folder too deep, or the archive still zipped in your downloads); the terminal UI shows the same as a red warning in its log and goes on, marking the structures without SMILES, and its settings say `(add-on not installed)` beside `smiles`.

**Formulas as LaTeX.** A display formula, set apart from the text, is marked `[[formula (3)]]` (with its printed number), followed by its lines as OCR reads them, which lose sub- and superscripts, fraction bars and roots. With `--latex` (or `X` in the settings, under Advanced), okra reads each formula on a scanned page that white space sets apart from the text above and below, and each formula that a born-digital PDF holds as a picture, and writes it as LaTeX in place of those lines: `[[formula (3)]] E(n)=X(2n)` in `X.txt`; in `X.md` the formula follows the marker between `$$`, so a Markdown viewer typesets it. A formula is read twice, as it is and enlarged, and the LaTeX is written only when the two readings agree; otherwise, and for formulas run into the text, the OCR'd lines stay. It is a machine reading (by PaddleOCR's PP-FormulaNet+ L): on the formulas checked, nearly 9 in 10 of those written were right; check important ones against the PDF. In a born-digital PDF, formulas that are text stay as they are; one that is a picture has nothing after its marker without `--latex`, or when the readings differ (see the PDF there). This needs the **formula model add-on**: download `okra-formula-models-1.zip` from [its release page](https://github.com/AleBeda/okra/releases/tag/formula-models-1) and unzip it into the `models` folder next to okra (it creates `models/formulanet/`, 0.7 GB). okra offers to install it as for the chemistry add-on above (670 MB download). Each formula takes about 3 s, and the model, once loaded, adds about 2 GB to the memory okra uses (on a computer with 8 GB, close other programs); okra frees it again when no formula has come for a while (2 minutes at the most); a document without such formulas never loads it, and without `--latex` nothing of this runs.

**Marked-up documents.** Amended claims or descriptions with annotations (the EP Register's `…-HWA-` documents, or any file that says it is marked up) strike deleted text through and underline inserted text. okra finds these lines on scanned pages (and as drawn lines on born-digital pages), reads the words under them, and takes Word's tracked changes from a Word file as they are; it writes deleted text as `~~deleted~~` and inserted text as `<ins>inserted</ins>`, which GitHub and most Markdown viewers show struck and underlined. `--critic-markup` (or `critic_markup` in the [settings file](#appendix-the-settings-file)) writes CriticMarkup instead: `{--deleted--}`, `{++inserted++}`. In office and party documents (an examiner's communication, a reply), struck and underlined words are formatting, not changes: they are written as `~~struck~~` and `<u>underlined</u>`, whatever the CriticMarkup setting. See [the marker reference](MARKERS.md).

## Mermaid charts and other options

These are in the settings (`s`), each with its key.

- **`c` — Mermaid charts.** With this on, the text files get charts written in [Mermaid](https://mermaid.js.org/), which GitHub, many editors and AI tools draw as diagrams:
  - the **claim tree**: which claim depends on which, drawn from the claim texts; an independent claim of another category that refers to an earlier claim (an apparatus to carry out the method of claim 1, a use of the product of claim 7) has the rounded box of an independent claim and a dotted arrow;
  - **flowcharts and block diagrams** on drawing sheets, redrawn as charts: boxes with their numbers and texts, arrows, Yes/No labels. This is a machine reading of a drawing: simple charts on clean scans usually come out right, complex ones may be partial. Each chart starts with a comment saying so; check important charts against the drawing.

  In papers, books, datasheets and other literature, charts are found in the figures where the PDF draws them as lines and text. Figures that are pictures in a born-digital PDF are read by OCR only if you ask for it (`--npl-figure-charts`, or `f` in the settings, under Advanced): it takes several seconds per figure and finds few charts, so it is off by default.
- **`d` — deskew.** On by default: scanned pages are straightened, their dark borders cropped, and laid out on US Letter (US documents) or A4, turned to landscape for a landscape page. A page carrying annotations (highlights, stamps, comments) is left as it is, so they stay where they were put. Off: pages stay as scanned (OCR still runs).
- **`p` — preset.** `fast` (the default) for everyday transcription, for instance to give the text to a language model; `accurate` for archiving, where accuracy matters more than time: it adds passes that cost more. Scanned English, German and French pages that OCR read with low confidence (dust and scratches, heavy noise, a low resolution) are read a second time with another recogniser (PaddleOCR), and the reading that looks more like text is kept; on badly damaged scans this recovers much of the text (see [Performance](PERFORMANCE.md)), clean pages are read once as before. On these, the words the first reading was unsure of, and words that look like reference signs, are read again one by one: this puts right most misread signs (`1215` for `121b`, `Al` for `A1`) and Greek letters. Each drawing sheet of a patent is read once more, whole, with PaddleOCR, in any language: this finds most of the reference signs and figure numbers that the first reading missed, and numbers printed sideways. Formulas, Greek letters and symbol names are read again with a larger recognition model. Every improvement that costs about 1 % of time or less runs in both. With the per-file log on, the log says which pages were read again; with `fast`, it says when pages were read with low confidence.
- **`r` — reorder PDF.** Off by default. On: the line numbers okra finds in the margin or between the columns are no longer text in the PDF, so you can highlight or copy a passage without them, in any viewer (macOS Preview included). The page still shows the same digits; paragraph and claim numbers stay with their text. This applies to born-digital PDFs too, which okra otherwise leaves untouched: with this on, a born-digital PDF with line numbers is rewritten, and its original kept in `ORIGINALS` as for scans.
- **`u` — turn sheets.** Off by default. Scanned drawing sheets in landscape are always turned upright in the output PDF. With this on, so are those of born-digital PDFs, including drawings under a header printed by the patent office (the text files list the figures and reference signs of such sheets either way): the page is turned with its `/Rotate` (nothing else changes), the PDF is rewritten and its original kept in `ORIGINALS` as for scans. A digitally signed PDF is never rewritten for this: rewriting it would break the signature; the log says so.
- **`l` — language.** `auto` (detected per document, checked per page), or one language for every file: when you know all files are, say, German, this saves a little time and avoids rare mistakes on mixed documents.

## Clearing the queue and the log, forgetting files

| Key | Does | Afterwards |
|---|---|---|
| `Q` | clears the queue: its files are dismissed | dismissed files are processed again only when they change, or after `F` |
| `L` | clears the log pane | `okra.log` is kept |
| `D` | removes all directories | their queued files leave the queue |
| `F` | forgets processed, failed and dismissed files | they are queued again when seen; files okra converted still carry its marker and are skipped |

Each asks first; only an upper-case `Y` confirms.

![Clearing the queue asks first](manual/confirm-clear-queue.svg)

To OCR a converted file again (say with a newer okra), copy its `X.ORIG.pdf` to a new name in a watched folder.

## The command line

The same engine works without the UI:

```
okra                                  terminal UI
okra process FILE.pdf ...             OCR files in place (X.pdf + ORIGINALS/X.ORIG.pdf + X.txt)
okra process FILE.pdf -o OUT.pdf      one file to OUT.pdf (no backup, no state database)
okra watch DIR ...                    watch folders without the UI, until Ctrl-C
okra stitch FILES... -o all.md.txt    several text files in one collection
okra stitch --recipes FOLDER          a case's collections, by recipes
okra demo [DIR]                       try okra on two sample patents
okra crash-report                     the newest crash report, and a link to send it
okra forget FILE ...                  forget these files (processed again when seen)
okra forget --all                     forget every processed, failed and dismissed file
okra compare OKRA.txt OTHER           compare okra's text with another text of the document
okra --help, okra COMMAND --help      all options
```

The options match the UI's settings, for that run only (the settings file keeps the rest):

| Option | Setting |
|---|---|
| `--cores N` | cores |
| `--lang auto\|eng\|deu\|fra\|jpn\|kor\|chi_sim\|chi_tra` | language |
| `--text txt,md` (or `none`) | text outputs |
| `--md-name md\|md.txt\|_md.txt` | Markdown file name |
| `--mermaid` | Mermaid charts |
| `--no-deskew` | deskew off |
| `--preset fast\|accurate` | preset |
| `--reorder-pdf` | reorder PDF on |
| `--turn-sheets` | turn sheets on |
| `--npl-figure-charts` | with `--mermaid`, charts also in literature figures that are pictures |
| `--critic-markup` | struck and inserted text as `{--…--}` and `{++…++}` |
| `--smiles` | chemical structures also as SMILES; needs the chemistry model add-on |
| `--latex` | lone display formulas on scanned pages, and those that are pictures in born-digital PDFs, also as LaTeX; needs the formula model add-on |
| `--no-follow-links` | folders reached through aliases, shortcuts and links not watched |
| `--log summary\|detail` | per-file log |
| `--pdf-dir`, `--originals-dir`, `--txt-dir`, `--md-dir`, `--log-dir DIR` | where the files go |
| `--dir DIR` (UI only, repeatable) | watched folders for this session |

Options can come before or after the command: `okra --text md process X.pdf`. `process` and `watch` show progress bars in the terminal (`--no-progress` keeps only the messages). `watch` follows the same priority rules as the UI: the first folder first.

`okra stitch` puts text files into one collection for upload limits: it starts with a note that it is a composite and an index of its documents, and each document stands between its own BEGIN and END lines. A folder gives its text files; `--max-size 2MB` splits the collection into parts, each complete in itself. `--files-from LIST` adds the files LIST names, one per line (`-`: standard input), for scripts that choose them; `okra stitch --list COLLECTION` prints the documents a collection holds, in order.

**Stitch recipes.** The collections you make again and again for each case (the cited documents, the application as filed, the search opinion, each reply with its amended claims) can be written once as recipes; `okra stitch --recipes FOLDER` then writes them in the folder, from the texts okra made of its documents. A recipe names its output and the documents that go into it by patterns of their names (`*` any characters, `?` one, `{US,EP}` either); okra matches names and the dates in them, it does not work out what a document is. Two kinds:

- *a set*: `files` (each pattern must match, or nothing is written), `also` (taken if present), `unless` (another output that, written, rules this one out);
- *rounds*: `each` names a document that starts a round (a reply, a communication), `with` the documents that go with it: each joins the round whose first document is nearest in date, within `days` (10 by default), and only one, so a second reply's claims never mix with the first's. Every round is written, numbered by date (`exre-1.md`, `exre-2.md`), or only the first or the last (`rounds = "first"`, `"last"`).

```toml
dates = ["%Y-%m-%d"]          # how dates are written in your file names
days = 10

[[stitch]]
output = "exre.md"
each = "*-EXRE3-*.md"
with = ["*-CLMS-*.md", "*-DESC-*.md"]

[[stitch]]
output = "pa.md"
also = ["(D*) {US,EP,JP,KR,CN}_*.md", "{US,EP,JP,KR,CN}_*.md"]
```

The files one pattern matches come in natural order (`D2` before `D10`); a pattern ending in `.md` takes okra's Markdown however it is named (`.md`, `.md.txt`, `_md.txt`), and the collection gets the sources' suffix. Recipes are read from `stitch.toml` in okra's preferences folder, then from `okra-stitch.toml` in the case folder and the folders above it: an entry for the same output replaces yours whole, `off = ["eesr.md"]` turns one off, for a case that needs it. `--recipe-file FILE` uses FILE instead of the preferences' one. `okra stitch --recipes --explain FOLDER` writes nothing and shows each collection with its documents and their dates, and why anything was left out (no file matches, a document a few days too far from every round, no date in its name). An example with the European Patent Register's names is in `docs/stitch-recipes-example.toml`.

When two documents that start rounds were filed within `days` of each other (a reply filed again a few days later, usually to correct it), the later one replaces the earlier: its round is left out, with a warning naming both.

**Stitching as documents arrive.** With `A` in the settings (Advanced), `auto_stitch = true` in the settings file or `--auto-stitch`, okra stitches a folder by its recipes once its documents are converted: when no file of the folder is left in the queue, so a batch downloaded together is stitched once, and again when more documents arrive (a reply's claims filed later join its round). Only collections whose content changed are rewritten; each one written is in the log as `stitched`. With `E` (`set_aside_stitched`, `--set-aside-stitched`) the texts that went into a collection are moved to the folder's `STITCHED` subfolder, so a folder of a hundred documents shows its collections and what is left; okra keeps reading them there, so the collections stay up to date, and the PDFs are not converted again.

## Comparing okra with another text (experimental)

`okra compare` sets okra's text of a document against another text of the same document: the text layer a patent office put in its PDF, the office's XML, a plain text, or an older okra output. Neither side is taken as right. It shows where the two differ, so you can judge them against the scan and measure which text has fewer errors.

**Quick start**, with a scanned publication and the office's version of it:

```
okra process EP0000655B1.pdf -o okra/EP0000655B1.pdf          okra reads a copy (the download stays as it is)
okra compare okra/EP0000655B1.txt EP0000655B1.pdf --summary   okra against the office's text layer
okra compare okra/EP0000655B1.txt EP0000655B1.xml --summary   okra against the office's XML
```

The other text can be:

- **a PDF with a text layer**: the office's OCR over its scan (Espacenet, the European Publication Server, USPTO);
- **office XML**: the EPO's, USPTO's and WIPO's full-text XML and the EPO's OPS full text; paragraph numbers and claims are read from the markup, the bibliographic data left out;
- **a plain text** (`.txt`), or **another okra output** (`.txt` or `.md`).

Compare scanned documents only. A typeset PDF (the EPO's are typeset from about 1998) carries real text, which okra takes as it is, so the comparison would set the office's text against itself.

**The summary** (`--summary`, or the end of the full output) gives, for each side:

- the **claims**, set by set (a European B1 has English, German and French claims), and the **paragraph numbers**, each checked for gaps, numbers twice and numbers out of order: numbering runs 1, 2, 3 … by rule, so these are errors without any reference;
- the **page furniture and leftovers**: running headers, page and column numbers, margin line numbers left in the text, drawing sheets. They are not compared, but counted, because left in a text they mislead readers and language models;
- the **agreement**: the share of words the two texts have in common, and the differences by kind: a character (`tbe`/`the`), a word split or joined (`illus trated`), other words, text only on one side, a longer passage, text moved elsewhere. Notation alone (`R¹`/`R1`, curly or straight quotes) is no difference.

Without `--summary`, every difference is listed first, with its page and a few words of context on each side. `--html summary.html` writes the summary as a page with charts. Drawing sheets are left out, as there is no one right text of a figure; `--drawings` compares them too.

**Judging the differences against the scan.** `--review review.html` writes a page to open in a browser:

- each difference shows both readings and the snippet of the scan where it is, the differing words outlined, the characters that differ marked within them; *(nothing here)* marks a side without words at that place; where the second text has its words elsewhere on the page, a second snippet shows that place;
- keys: **1** first right, **2** second right, **3** both wrong, **0** can't tell, **4** snippet missing or not useful, **←** back;
- where neither reading is quite right but one is better, or both are acceptable: **5** first better but imperfect, **6** second better but imperfect, **7** both acceptable but imperfect. The estimates count the better side as right and the other as wrong; *both acceptable* counts for neither. The summary also says how often each side was imperfect;
- **c** opens a comment on the difference (Esc leaves it): a hint for whoever fixes the error, saved with the decisions;
- the page keeps the tally and estimates each side's errors: its share of the differences (with a 95 % range) and its number of errors in the whole document;
- each side's place is looked up in its own PDF (`X.pdf` beside each text) when both are there: a difference whose two sides lie in different places is the same text in another order, not a reading to judge, and is left out, as are differences on sequence-listing pages (`SEQ ID NO`, runs of `acgt…`); the page says how many;
- by default it shows a random sample of 100 differences, in random order, so you can stop at any point; `--sample 300` for another number, `--sample all` for every difference in reading order;
- differences of the same pattern are shown only a few times: three samples by default (`--per-pattern 10` for more, `--per-pattern all` for every one). A pattern is the same differing words (`step` / `Step`), with punctuation around them ignored; words differing only in case count as one pattern by the letter that changes (every `said` / `Said`, `space` / `Space` is "case: s → S"). Each sample then stands for its whole pattern, shown as *stands for 116 of its 347*, and the estimates count it so; their 95 % range reflects how few samples there really are;
- your decisions are kept in the browser: reopen the page to continue. **Save decisions** downloads them as a file (named after the document); **Load decisions…** continues from such a file in another browser or on another computer.

The snippets come from a PDF with a text layer over the scan: the other text, if it is one, else okra's PDF next to its text (`X.pdf` beside `X.txt`), or the one given with `--scan`.

**What the decisions are for.** `--decisions FILE` adds them to the summary: how often each side was right where they differ, each side's error share and its estimated number of errors. With decisions saved for an older okra version, the summary instead re-checks each decided spot in the new text: fixed, still wrong, still right, newly wrong. Over time the decisions become a set of checked spots for every new version.

**okra's errors, by cause.** `--errors errors.tsv` writes the first text's errors grouped by cause, the most frequent first (`l→i`, `ü→ii`, a word split, lost text …), with where they occur (front page, claims, description) and examples, then every error, tab-separated (for a spreadsheet). With `--decisions` they are the differences judged wrong; without, automatic hints: places where the first text has a non-word and the other an English word (`typicaily` / `typically`).

**Several documents in one report.** List them in a text file, one document a line, the two texts and optionally the decisions file, separated by a tab (paths relative to the list; `#` starts a comment):

```
# okra's text        the office's text             decisions (optional)
okra/EP0000655B1.txt EP0000655B1.pdf               EP0000655B1-pdf.decisions.json
okra/EP0014057B1.txt EP0014057B1.xml
```

`okra compare --pairs list.tsv --html report.html` compares each pair on its own and reports them together: a row per document and the totals over all of them (agreement, differences by kind, claim and paragraph-number faults, furniture left in, and over the reviewed documents each side's errors per 1,000 words).

Everything runs on your computer: no text or scan leaves it.

## Settings, state and log files

All plain files you can look at:

| File | macOS | Windows | Linux |
|---|---|---|---|
| Settings (TOML, editable) | `~/Library/Application Support/okra/settings.toml` | `%APPDATA%\okra\settings.toml` | `~/.config/okra/settings.toml` (`$XDG_CONFIG_HOME`) |
| State database (what was processed) | `~/Library/Application Support/okra/state.sqlite` | `%LOCALAPPDATA%\okra\state.sqlite` | `~/.local/share/okra/state.sqlite` (`$XDG_DATA_HOME`) |
| Log (plain text) | `okra.log` next to the state database | the same | the same |

- **Settings** are written by the UI when you change something. You can edit the file with any text editor while okra is not running; a missing entry takes its default. Every entry is listed in the [appendix](#appendix-the-settings-file). `--settings FILE` uses another file.
- **The state database** remembers each file by its content (and okra's outputs by theirs), with failures and dismissals. It is an SQLite file; `okra forget` is the safe way to change it. Deleting it makes okra forget everything (files okra converted are still skipped, by their marker). `--state FILE` or the `OKRA_STATE` variable uses another one.
- **Crash reports.** If okra hits an internal error (a bug), it writes a report in `crash-reports/` next to the state database and says so (in the UI, a red line in the log): the error and where in okra's code, okra's version, the system, and the last log entries with file names left out; never a document's text. `okra crash-report` shows the newest report and a link to a new issue on GitHub with the report filled in: open it, read what it says, and submit it if you agree (`--open` opens the link in your browser). Nothing is sent by okra itself.
- **Pages of unfinished files** are kept in `pages/` next to the state database (about 0.2 MB a scanned page), so a file quit half-way goes on from there. A file's pages go once it is written, given up or removed from the queue; those of a file not seen again for 30 days go at the next start. The folder can be deleted at any time while okra is not running: unfinished files are then read from the start.
- **`okra.log`** records per file: the folder it was found in, when it was detected, started and finished, the pages OCR'd or born-digital, dithering, the language and the files written. Beyond 5 MB it is renamed `okra.log.1` and a new one begun.

## Feedback

Bug reports, suggestions and questions are welcome as [issues on GitHub](https://github.com/AleBeda/okra/issues). Please say which okra version you use (the first line of the UI, or `okra --version`) and on which system.

Sample PDFs help a lot, but only if they are **not confidential**: share them as a temporary link (Dropbox, WeTransfer, Storage.to) in the issue, never as an attachment: attachments on GitHub are public and hard to remove.

## Appendix: the settings file

For advanced use. Every entry is also in the settings screen (`s`) or on the command line, and is easier to change there. Edit the file while okra is not running; a missing entry takes its default.

| Entry | Default | Values | Also in |
|---|---|---|---|
| `dirs` | `[]` | watched folders and patterns, highest priority first | `a`, `Ctrl+O`, `--dir` |
| `cores` | `0` | worker threads; `0` = all cores | `+` `-`, `--cores` |
| `language` | `"auto"` | `auto`, `eng`, `deu`, `fra`, `jpn`, `kor`, `chi_sim`, `chi_tra` | `l`, `--lang` |
| `txt` | `true` | write `X.txt` | `t`, `--text` |
| `md` | `true` | write the Markdown file | `m`, `--text` |
| `md_name` | `"md"` | `md`, `md.txt`, `_md.txt` | `n`, `--md-name` |
| `mermaid` | `false` | Mermaid charts in the text files | `c`, `--mermaid` |
| `deskew` | `true` | straighten and clean scanned pages | `d`, `--no-deskew` |
| `preset` | `"fast"` | `fast`, `accurate` | `p`, `--preset` |
| `reorder_pdf` | `false` | line numbers no longer text in the PDF | `r`, `--reorder-pdf` |
| `turn_sheets` | `false` | landscape drawing sheets of born-digital PDFs turned upright | `u`, `--turn-sheets` |
| `npl_figure_charts` | `false` | with `mermaid`, figures that are pictures in born-digital literature read by OCR to find charts (slow) | `f`, `--npl-figure-charts` |
| `critic_markup` | `false` | struck and inserted text of marked-up documents as CriticMarkup (`{--…--}`, `{++…++}`) instead of `~~…~~` and `<ins>…</ins>` | `K`, `--critic-markup` |
| `follow_links` | `true` | folders that aliases, shortcuts and links in a watched folder lead to are watched too (not saved as entries) | `L`, `--no-follow-links` |
| `auto_stitch` | `false` | a folder's collections are stitched by its recipes once its documents are converted | `A`, `--auto-stitch` |
| `set_aside_stitched` | `false` | with `auto_stitch`, the texts that went into a collection are moved to the folder's `STITCHED` | `E`, `--set-aside-stitched` |
| `check_updates` | `false` | once a day, ask GitHub (`api.github.com`) for the latest release and show a newer one in the header | `U`, `--check-updates` |
| `smiles` | `false` | chemical structures on scanned pages of patents also read as SMILES, after their marker; needs the chemistry model add-on in `models/molscribe/` | `S`, `--smiles` |
| `latex` | `false` | display formulas set apart on scanned pages, or pictures in born-digital PDFs, also read as LaTeX, after their marker and in place of their OCR'd lines; needs the formula model add-on in `models/formulanet/` | `X`, `--latex` |
| `log` | `"off"` | per-file log: `off`, `summary`, `detail` | `g`, `--log` |
| `pdf_dir`, `orig_dir`, `txt_dir`, `md_dir`, `log_dir` | `""`, `"ORIGINALS"`, `""`, `""`, `"LOGS"` | where the files go; `""` = next to `X.pdf`, a relative folder is relative to it | `P` `O` `T` `M` `G`, `--pdf-dir` … |
| `split`, `log_height` | `40`, `8` | the UI's pane sizes (percent; rows) | resize mode (`R`) |
| `window_cols`, `window_rows` | `0`, `0` | the window size asked for at start (`0` = none saved) | kept from the last session |
| `browse_dir` | `""` | where the folder browser opens | kept when a folder is added |

