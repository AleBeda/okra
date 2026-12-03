# Public regression set

Sources of these documents and what each patent office says about reusing them:
[docs/PATENT_SOURCES.md](../../docs/PATENT_SOURCES.md).

Patent publications cleared by the project owner (2026-11-29) for publication and for use
as a regression suite: the owner's own patents, and a few publications from the local corpus
(whole or as page excerpts, made with poppler's `pdfseparate`/`pdfunite`, pages unchanged).
Kept small on purpose, since CI runs them on every push; the other cleared publications
(US4041467, US 9,977,536 B2, WO 2015/020283 A1, CN 110262743 B, DE 20 2013 012 697 U1,
KR 10-1444091 B1, TW I611548 B) stay in the local corpus run (`scripts/regress.sh`).

| File | Kind | Pages |
|---|---|---|
| `DE10313645B4.pdf` | DE B4, born-digital with drawing images | 14 |
| `US5913228.pdf` | US grant, scan (two columns, line numbers, flowcharts) | 17 |
| `US5937170.pdf` | US grant, scan | 8 |
| `US6049854.pdf` | US grant, scan | 20 |
| `FR_3147484_A1.pdf` | FR A1, scan (French, hanging paragraph numbers) | 21 |
| `WO2024238178A1_p1-8.pdf` | WO A1 (Google Patents copy), pages 1–8: dithered type | 8 |
| `US20100282467A1_p1-2_17-20.pdf` | US A1, pages 1–2 and 17–20: scan with an old OCR text layer to strip, inline `[0152]` | 6 |

`tests/public.rs` runs each through `okra process --text txt,md --mermaid -o …` on every CI
machine (macOS and Windows) and compares the text files with `expected/` (all but the first
line, which names okra's version). After an intended change:

    OKRA_BLESS=1 cargo test --release --test public

then review `git diff tests/public/expected` before committing (ADR-0064).
