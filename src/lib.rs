//! okra: batch OCR of PDF files appearing in monitored directories.
//!
//! See `docs/ARCHITECTURE.md` for the planned module layout.

pub mod eval;
pub mod fsops;
pub mod job;
pub mod pipeline;
pub mod sched;
pub mod state;
pub mod version;
pub mod watch;
