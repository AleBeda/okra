# Changelog

Format: [Keep a Changelog](https://keepachangelog.com/), [Semantic Versioning](https://semver.org/).

## [Unreleased]
### Added
- Born-digital pages (e.g. EP, CN, JP publications) get the same clean text as scanned ones: no line numbers or running headers, paragraph numbers at paragraph starts, page and column markers. Born-digital files are left byte-for-byte unchanged.
- Layout analysis: printed line numbers, running headers and footers no longer appear in the `.txt`/Markdown; every paragraph starts with its number (hanging and JP-style numbers included); paragraphs broken by a column change are joined; page markers use the printed page number (gaps filled from the document's numbering; unnumbered leading pages are `[cover page k]`); pages with printed column numbers (US grants, EP) get `[col. N]` markers, inside paragraphs that run over a column break; misread paragraph numbers that break the sequence are repaired.
- Project renamed from `ocrauto` to `okra`.
- `--text txt,md|none` chooses the text outputs (default `txt`); the Markdown file (`## Page N` headings, escaped markup) is named by `--md-name md|md.txt|_md.txt`.
- `okra process FILE [-o OUT] [-l LANG]`: OCRs a PDF with Tesseract and writes a searchable PDF (invisible text layer in reading order, pages unchanged) and a `.txt`. Old invisible OCR layers are replaced; pages with visible text (born-digital) are not OCR'd, their text is extracted.

## [0.1.0] — 2026-11-25
### Added
- Project scaffold, docs, CI. `--version` shows the version and build time.
