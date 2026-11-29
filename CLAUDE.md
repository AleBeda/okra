# okra — instructions for LLM sessions

Batch OCR of patent-publication PDFs appearing in monitored directories. Rust; TUI (ratatui); macOS 26 + Windows 11 (user mode, no admin).

## Start of every session
1. Read `docs/PROGRESS.md` (current phase, last entry, **Next step**).
2. Read `docs/PLAN.md` for the phase you are on, and `docs/DECISIONS.md` before changing any design choice.
3. Requirements: `docs/REQUIREMENTS.md`. Architecture: `docs/ARCHITECTURE.md`. Layout catalogue: `docs/LAYOUTS.md`.

## End of every session (mandatory)
- Append a dated entry to `docs/PROGRESS.md` (what was done, what's verified, what's open) and update **Next step**.
- Record new design decisions as an ADR in `docs/DECISIONS.md`. Never silently reverse an existing ADR; supersede it.
- Update `CHANGELOG.md` for user-visible changes. Bump semver in `Cargo.toml` when releasing.
- Commit and push to `origin main` (https://github.com/AleBeda/okra, public since 2026-11-29; the old private repo is `okra-archive`).

## Conventions
- `cargo fmt`, `cargo clippy -- -D warnings` and `cargo test` must pass before committing (CI enforces this on macOS and Windows).
- Keep the dependency licenses MIT-compatible: no AGPL/GPL (e.g. no MuPDF). Check before adding a crate and note it in DECISIONS.md.
- Sample PDFs live in `tests/corpus/` (gitignored, may be confidential). Don't commit them unless the owner has cleared it.
- Version + build time come from `src/version.rs` (set by `build.rs`). The UI must display `LONG_VERSION`.
- Each phase in PLAN.md says which model to use (Sonnet or Opus). If a Sonnet session hits a hard design problem, record it in PROGRESS.md as "needs Opus" instead of guessing.
