<h1><img src="docs/logo/okra-logo.svg" alt="okra" height="72"></h1>

Automatic batch OCR for PDF files (mainly patent publications) that appear in monitored directories. Each processed `X.pdf` becomes a searchable PDF with the same name. A metadata-identical backup `X.ORIG.pdf` goes to an `ORIGINALS` folder next to it (configurable), and the text is written next to it, as plain text `X.txt` and Markdown `X.md` (reading order, paragraph numbers kept, line numbers removed; the Markdown suits AI tools best).

okra marks the structure of a patent in its text: printed pages, claims and their dependencies, embodiments, drawing sheets with their figures and reference signs, tables and formulas, so that a reader or an AI tool can rely on it instead of guessing. Every marker is described in [docs/MARKERS.md](docs/MARKERS.md).

Status: **active development**; until 1.0, markers and settings may still change. See `docs/PROGRESS.md`.

- Platforms: macOS 26, Windows 11 (user mode), Linux x86-64 (experimental: glibc 2.39+, e.g. Ubuntu 24.04)
- Languages: English (default), German, French, Japanese, Korean, Chinese (Simplified and Traditional)

## Performance

On scans of known text, okra reads 93–100% of the words correctly depending on language and document (Chinese, Korean and German at the top); skew up to 4°, scans down to 120 dpi, JPEG and fax-like scans hardly change that, and all 664 claims of 26 hand-counted documents are found. Charts, tables and speed: [docs/PERFORMANCE.md](docs/PERFORMANCE.md). What the Markdown output looks like (pages, columns, line numbers removed, claims, formulas, chemical formulas, drawing sheets, flowcharts as Mermaid), with snippets of the original pages: [docs/SHOWCASE.md](docs/SHOWCASE.md). What okra was tested on (about 1,900 documents and 26,000 pages from sixteen patent offices, WIPO included, and the literature) and how: [docs/TESTING.md](docs/TESTING.md).

## Install

The [user manual](docs/MANUAL.md) explains everything step by step, with screens: installation, the terminal UI, watched folders and patterns, outputs and options, the command line, and where okra keeps its settings and log.


Download `okra-<version>-macos-arm64.zip`, `okra-<version>-windows-x64.zip` or `okra-<version>-linux-x64.tar.gz` from the [releases](https://github.com/AleBeda/okra/releases), unpack it anywhere and run `okra` from that folder (no installer, no admin rights). The folder's `README.txt` explains the first start (macOS quarantine, Windows SmartScreen). On Linux the folder chooser needs `zenity`; without it, type the folder's path.

```
okra                          # terminal UI: watch folders, progress, settings
okra process X.pdf ...        # OCR in place: X.pdf + ORIGINALS/X.ORIG.pdf + X.txt
okra watch DIR ...            # watch folders without the UI
okra forget --all             # retry failed and dismissed files
```

Settings are a TOML file you can edit (`~/Library/Application Support/okra/settings.toml`, `%APPDATA%\okra\settings.toml`, `~/.config/okra/settings.toml`). The terminal UI asks the terminal for a readable window and remembers its size; Windows Terminal ignores such requests, so set the size there under Settings → your profile → "Launch size" (e.g. 120 × 40).

A plain-text log, `okra.log`, sits next to the state database (`~/Library/Application Support/okra/`, `%LOCALAPPDATA%\okra\`): for every file the folder it was found in, when it was detected, started and finished, how many pages were OCR'd or born-digital, dithering, the language and the files written.

## Feedback

Bug reports, suggestions and questions are welcome as [issues](https://github.com/AleBeda/okra/issues). Sample PDFs help a lot, but only if they are **not confidential**: share them as a temporary link (Dropbox, WeTransfer, Storage.to) in the issue, never as an attachment — attachments on GitHub are public and hard to remove.

## Development

macOS (Windows: same steps in Git Bash with Visual Studio Build Tools):
```
brew install cmake                # tesseract-rs builds Tesseract + Leptonica from source
scripts/fetch-runtime.sh          # pdfium library + tessdata next to target/{debug,release}
cargo build --release
target/release/okra process input.pdf -o output.pdf   # also writes output.txt and output.md
target/release/okra process input.pdf --text txt      # in place, + input.txt only
scripts/bundle.sh                 # portable bundle in dist/ (needs cargo-about)
```

Release: bump `version` in `Cargo.toml`, move the CHANGELOG's Unreleased section under `## [X.Y.Z] — date`, commit, then `git tag vX.Y.Z && git push origin vX.Y.Z`. The `release` workflow builds and smoke-tests the Windows and Linux bundles and makes a draft release; `scripts/release_macos.sh vX.Y.Z`, on a Mac, builds, tests and adds the macOS one; then the draft is published (ADR-0035, ADR-0216).

Docs: [PLAN](docs/PLAN.md) · [PROGRESS](docs/PROGRESS.md) · [DECISIONS](docs/DECISIONS.md) · [ARCHITECTURE](docs/ARCHITECTURE.md) · [LAYOUTS](docs/LAYOUTS.md) · [TESTING](docs/TESTING.md)

License: MIT (dependency audit: ADR-0022).
