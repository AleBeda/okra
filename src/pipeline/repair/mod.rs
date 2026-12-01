//! Text repairs after OCR (owner: heuristics grouped by purpose): small, context-checked
//! corrections of what OCR gets wrong, each a pure function with its tests.
//! - `fixups`: recurring Tesseract misreads in patents and the evidence for keeping real
//!   hyphens at line ends (ADR-0033).
//! - `formulas`: small-formula repairs (`log,(4` → `log₂(4`).

pub mod fixups;
pub mod formulas;
