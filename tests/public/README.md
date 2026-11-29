# Public regression set

Patent publications by the project owner, cleared by the owner (2026-11-29) for
publication and for use as a regression suite:

| File | Kind | Pages |
|---|---|---|
| `DE10313645B4.pdf` | DE B4, born-digital with drawing images | 14 |
| `US5913228.pdf` | US grant, scan (two columns, line numbers, flowcharts) | 17 |
| `US5937170.pdf` | US grant, scan | 8 |
| `US6049854.pdf` | US grant, scan | 20 |

`tests/public.rs` runs each through `okra process --text txt,md --mermaid -o …` on every CI
machine (macOS and Windows) and compares the text files with `expected/` (all but the first
line, which names okra's version). After an intended change:

    OKRA_BLESS=1 cargo test --release --test public

then review `git diff tests/public/expected` before committing (ADR-0064).
