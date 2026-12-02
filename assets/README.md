# Assets embedded in the binary

- `glyphless.ttf`: Tesseract's `pdf.ttf` (Apache-2.0, https://github.com/tesseract-ocr/tesseract/blob/main/tessdata/pdf.ttf). A font with one blank glyph, embedded in output PDFs for the invisible text layer (ADR-0012, ADR-0023).
- `words-en.txt`: ordinary English words, lower case (SCOWL / English Speller Database, size 60, US and British spellings, generated at https://app.aspell.net/create on 2026-12-02; permissive licence with notice: `packaging/licenses/scowl-LICENSE.txt`, shipped in THIRD-PARTY-NOTICES). Tells a patent's coined words from ordinary ones when chart words are repaired from the description (ADR-0079).
