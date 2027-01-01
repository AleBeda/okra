//! Text repairs after OCR (owner: heuristics grouped by purpose): small, context-checked
//! corrections of what OCR gets wrong, each a pure function with its tests.
//! - `articles`: an `a` joined to the word after it, told by its ink (`auser` → `a user`).
//! - `doubtful`: words Tesseract was unsure of read again with PaddleOCR (`1215` → `121b`,
//!   `Al` → `A1`).
//! - `fixups`: recurring Tesseract misreads in patents and the evidence for keeping real
//!   hyphens at line ends (ADR-0033).
//! - `formulas`: small-formula repairs (`log,(4` → `log₂(4`).
//! - `spots`: non-prose lines (Greek, formulas, symbol names) read again with PaddleOCR and
//!   merged word by word (`At2` → `Δt2`).
//! - `runtogether`: words OCR ran together, split with the document's evidence
//!   (`Accordingto` → `According to`, `6is` → `6 is`, `1s` → `is`).
//! - `signs`: a list's bullets read as `»`, `=`, `+` or missed, and short dashes read as long
//!   ones, told by their ink; what opens a list item.
//! - `subscripts`: subscripts of chemical formulas read again from the image (`Ci-Cs` →
//!   `C₁-C₆`).
//! - `superscripts`: superscripts of R-group labels read again from the image (`R%` → `R⁵`).

pub mod articles;
pub mod chemnames;
pub mod cjk;
pub mod cjk_quotes;
pub mod doubtful;
pub mod fixups;
pub mod formulas;
pub mod groups;
pub mod roman;
pub mod runtogether;
pub mod signs;
pub mod spots;
pub mod step_numbers;
pub mod subscripts;
pub mod superscripts;
pub mod vocabulary;
