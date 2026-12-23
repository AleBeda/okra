okra @VERSION@ — batch OCR for patent PDFs
==========================================

Portable: no installation, no administrator rights. Keep the files of this folder
together; okra finds pdfium, tessdata/ and models/ next to itself.

Start
-----
  Terminal UI (watches folders, shows progress):   okra
  OCR files in place:                               okra process FILE.pdf ...
  Watch folders without the UI:                     okra watch DIR ...
                    (DIR may be a pattern, quoted: "~/inbox/*", "D:/patents/**")
                    ("D:/patents/**" = every folder inside D:/patents, not the
                    folder itself; "D:/patents/**/" = those and D:/patents too)
  Several text files in one, for upload limits:     okra stitch FOLDER -o all.md.txt
  Try it on two sample patents:                     okra demo
  Forget processed files (retry failures):          okra forget --all
  Help:                                             okra --help, or ? in the UI

What it does: X.pdf gets an invisible, searchable text layer (the original is kept
as X.ORIG.pdf), and X.txt and X.md (Markdown) with the text in reading order are
written next to it. Languages: English, German, French (Tesseract); Chinese,
Japanese, Korean (PaddleOCR). The language is detected automatically.
Word files (X.docx, such as amended claims with tracked changes) are taken too:
okra reads their text directly and writes X.txt and X.md; the file stays as it
is. Struck and underlined text of marked-up documents, and Word's tracked
changes, are written as ~~deleted~~ and <ins>inserted</ins> (--critic-markup,
or K in the UI's settings: {--deleted--} and {++inserted++}).
A Finder alias, Windows shortcut or link to another folder inside a watched
folder has that folder watched too (--no-follow-links, or L in the UI's
settings, turns this off).
Recipes (stitch.toml, okra-stitch.toml) say which of a case's texts go into
which collection: okra stitch --recipes FOLDER, or --auto-stitch (A in the UI's
settings) as documents are converted; see the manual.
Chemical structures drawn on scanned patent pages are marked [[chemical structure]];
with --smiles (S in the UI's settings) they are also read as SMILES. That needs
the chemistry model add-on, okra-chem-models-@CHEM@.zip from its release page
(github.com/AleBeda/okra/releases/tag/chem-models-@CHEM@), unzipped into models/.
It has a number of its own: a newer okra usually takes the same add-on.
Display formulas are marked [[formula (N)]]; with --latex (X in the UI's settings)
a formula set apart on a scanned page is read as LaTeX in place of its OCR'd
lines. That needs the formula model add-on, okra-formula-models-@FORMULA@.zip
(github.com/AleBeda/okra/releases/tag/formula-models-@FORMULA@), unzipped into models/.

First start
-----------
macOS: files downloaded with a browser are quarantined, and macOS refuses to open
  unsigned programs. Remove the quarantine once, in Terminal:
      xattr -dr com.apple.quarantine /path/to/this/folder
Windows: if Windows says it protected your PC (SmartScreen), click "More info",
  then "Run anyway". Or before unzipping: right-click the zip, Properties,
  tick "Unblock".
Linux (experimental; x86-64, glibc 2.39 or newer, e.g. Ubuntu 24.04): unpack with
  tar xzf, run ./okra from the folder. The folder chooser (Ctrl+O in the UI) needs
  zenity; without it, type the folder's path.

Scanned pages are straightened, dark borders cropped, and laid out on US Letter
(US documents) or A4 in the output PDF (setting "deskew", on by default; key d
in the UI's settings, s; --no-deskew on the command line). Landscape drawing
sheets are turned upright; those of born-digital PDFs only with "turn sheets"
(key u; --turn-sheets), off by default. The original is
always kept, as ORIGINALS/X.ORIG.pdf next to the file unless set otherwise: the
OCR'd PDF, the originals, X.txt, the Markdown file and the per-file logs (LOGS)
can each go to a directory of their own (keys P, O, T, M, G in the UI's
settings; --pdf-dir, --originals-dir, --txt-dir, --md-dir, --log-dir).

If X.pdf is open in another program (e.g. Acrobat on Windows) when okra is done, X.pdf
stays as it is and the result is saved as X.OKRA.pdf. Once X.pdf is closed, okra puts
the result in its place (in watched folders by itself within a minute; with okra
process, run the same command again) and keeps the original as X.ORIG.pdf as usual.

Settings and state
------------------
Settings (folders, cores, language, outputs) are saved by the terminal UI:
  macOS   ~/Library/Application Support/okra/settings.toml
  Windows %APPDATA%\okra\settings.toml
  Linux   ~/.config/okra/settings.toml ($XDG_CONFIG_HOME)
Processed files are remembered in okra/state.sqlite in the local data folder
(macOS ~/Library/Application Support, Windows %LOCALAPPDATA%, Linux
~/.local/share or $XDG_DATA_HOME). Next to it,
okra.log (plain text) records per file: the folder it was found in, when it was
detected, started and finished, the pages OCR'd or born-digital, dithering, the
language and the files written (renamed to okra.log.1 beyond 5 MB).

Feedback
--------
Bug reports, suggestions and questions: https://github.com/AleBeda/okra/issues
Sample PDFs help a lot, but only if they are not confidential: share them as a
temporary link (Dropbox, WeTransfer, Storage.to) in the issue, never as an
attachment (attachments on GitHub are public and hard to remove).

Licenses
--------
okra is MIT licensed (LICENSE). It includes Tesseract, Leptonica, ONNX Runtime,
pdfium and OCR models under their own licenses: see THIRD-PARTY-NOTICES.txt.
