# okra — instructions for LLM sessions

Batch OCR of patent-publication PDFs appearing in monitored directories. Rust; TUI (ratatui); macOS 26, Windows 11 (user mode, no admin) and Linux x86-64 (experimental).

## Start of every session
1. Read the top of `docs/PROGRESS.md` (down to `## Log`: **Next step**, open items) and the last few entries at its end.
2. Read the PLAN item you work on (`docs/PLAN.md`: the status table, then the item). Before changing a design choice, search `docs/DECISIONS.md` for it and read the ADRs found, and any that supersede them.
3. Requirements: `docs/REQUIREMENTS.md`. Architecture: `docs/ARCHITECTURE.md`. Layout catalogue: `docs/LAYOUTS.md`.

## End of every session that changed the project
- Append a dated entry to `docs/PROGRESS.md` (what was done, what's verified, what's open) and update **Next step**.
- When a PLAN item changes status, update its row in the status table at the top of PLAN's Phases and the status word after its title.
- Record new design decisions as an ADR in `docs/DECISIONS.md`. Never silently reverse an existing ADR; supersede it.
- Update `CHANGELOG.md` for user-visible changes. Bump semver in `Cargo.toml` when releasing.
- Commit and push to `origin main` (https://github.com/AleBeda/okra, public since 2026-11-29; the old private repo is `okra-archive`).

## Every release (patch releases too)
- No macOS runners (owner, 2026-12-29, `~/.claude/CLAUDE.md` section 5; ADR-0216). First the checks of Conventions here, `cargo test --release --test public` too, and CI green on the release commit. The tag makes `release.yml` build and test Windows and Linux and leave a **draft** release; then `scripts/release_macos.sh vX.Y.Z` builds the tagged commit here, tests it and adds it to the draft.
- Publish only a complete draft: the three okra bundles and the two add-ons. `gh release edit vX.Y.Z --draft=false --latest`, then download the files and compare them with what was built.
- Attach both current model add-ons, so they show on the release's page (owner, 2026-12-24: nobody reads the notes' links): `gh release upload vX.Y.Z dist/okra-chem-models-<N>.zip dist/okra-formula-models-<N>.zip`, after checking their sha256 against the add-on releases.
- Only the newest okra release keeps them (owner, 2026-12-27: 743 MB a copy, and GitHub has no links between files). Once they are on the new release, put the "**Downloads:**" line with the direct links at the top of the previous release's notes (as on v0.20.2), then `gh release delete-asset` the two files there, by name. Never delete them from the add-ons' own releases: okra downloads them from there.
- The add-ons have numbers of their own (`VERSION` in `src/pipeline/content/smiles.rs`, PLAN 49, and in `src/pipeline/content/latex.rs`, ADR-0203). Build a new one only when its models change: raise the number, run `scripts/molscribe/package.sh` or `scripts/formulanet/package.sh`, publish the zip on a release `chem-models-<N>` or `formula-models-<N>` created with `--latest=false` (the update check reads the latest release), and put the number in the MANUAL.

## Minor release (x.Y.0, not patch releases)
The pages that report results go stale between releases (owner, 2026-12-13). With each minor release:
- Run `scripts/release_data.sh` on an idle machine (hours; `QUICK=1`: regression, figures and showcase only). It writes `tests/derived/release/<version>-<date>/`.
- From its data, update `docs/PERFORMANCE.md`, `docs/SHOWCASE.md`, `docs/TESTING.md` and every `docs/heuristics/*_HEURISTICS.md` (and the table of `docs/heuristics/README.md`, the intro, whose figures name the release): figures, "where it stands" sections, rows for heuristics tried since the last update, and the appendix of commits and code locations.
- PERFORMANCE, SHOWCASE and TESTING are public pages: the owner reviews them locally before they are pushed, unless only the version or a date changed.
- The brochure (owner, 2026-12-20): `scripts/brochure.sh` rebuilds `docs/brochure/okra-brochure.pdf` (Typst) with the release's version and date; check its claims still hold (features, figures from the release data) and that it stays on two A4 pages. Commit it with the release.
- The user's manual (owner, 2026-12-13): if the UI changed since the last release (keys, screens, settings, help), `docs/MANUAL.md`, its screenshots (`cargo run --example manual_screens -- docs/manual`), the help text (`src/help.rs`) and `packaging/README.txt` match it, and every settings-file entry is in the manual's appendix. Every option has a settings-file entry and a command-line flag (owner, 2026-12-13: no settings-file-only options, so scripts can set every option without a settings file); rarely needed ones also have a row in the settings screen's Advanced group (owner, 2026-12-19, ADR-0171). Better still, update them in the commit that changes the UI or adds a setting.

## Conventions
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test` must pass before committing on the Mac (CI runs clippy and the tests on Windows and Linux only).
- A plain `cargo test` skips the public-documents test locally (no runtime files in `target/debug`). After any change to okra's output, run `cargo test --release --test public`; if the differences are intended, `OKRA_BLESS=1 cargo test --release --test public`, review the diff and commit it with the change.
- Before pushing a change to the pipeline (OCR, layout, what is written), run `scripts/quick_accuracy.sh` (about 5 minutes, PLAN 35): it reads image-only copies, which the regression does not. A score marked lower is a regression unless intended; then `ACCEPT=1`.
- Keep the dependency licenses MIT-compatible: no AGPL/GPL (e.g. no MuPDF). Check before adding a crate and note it in DECISIONS.md.
- Sample PDFs live in `tests/corpus/` (gitignored, may be confidential). Don't commit them unless the owner has cleared it.
- Version + build time come from `src/version.rs` (set by `build.rs`). The UI must display `LONG_VERSION`.
- Each phase in PLAN.md says which model to use (Sonnet or Opus). If a Sonnet session hits a hard design problem, record it in PROGRESS.md as "needs Opus" instead of guessing.
