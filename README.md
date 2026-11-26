# okra

Automatic batch OCR for PDF files (mainly patent publications) that appear in monitored directories. Each processed `X.pdf` becomes a searchable PDF with the same name. A metadata-identical backup `X.ORIG.pdf` and a plain-text `X.txt` (reading order, paragraph numbers kept, line numbers removed) are written next to it.

Status: **early development (0.1.0)**. See `docs/PROGRESS.md`.

- Platforms: macOS 26, Windows 11 (user mode)
- Languages: English (default), German, French, Japanese, Korean, Chinese (Simplified and Traditional)

Development setup (macOS; Windows: same steps in Git Bash with Visual Studio Build Tools):
```
brew install cmake                # tesseract-rs builds Tesseract + Leptonica from source
scripts/fetch-runtime.sh          # pdfium library + tessdata next to target/{debug,release}
cargo build --release
target/release/okra process input.pdf -o output.pdf   # also writes output.txt
target/release/okra process input.pdf --text txt,md --md-name md.txt   # + input.ocr.md.txt
```

Docs: [PLAN](docs/PLAN.md) · [PROGRESS](docs/PROGRESS.md) · [DECISIONS](docs/DECISIONS.md) · [ARCHITECTURE](docs/ARCHITECTURE.md) · [LAYOUTS](docs/LAYOUTS.md)

License: MIT (dependency audit: ADR-0022).
