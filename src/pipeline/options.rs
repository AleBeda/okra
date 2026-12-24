//! The options of how pages are read and written: one struct from the command line and the
//! settings to the plan, so that a new option is added here and not at every step between.

use super::{Plan, Preset};

/// The default has everything off; okra's own defaults are the settings' (`config`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PageOptions {
    /// Mermaid charts in the text files: claim trees, flowcharts (ADR-0042, ADR-0068).
    pub mermaid: bool,
    /// Scanned pages straightened and laid out on a standard sheet (ADR-0059).
    pub deskew: bool,
    /// Speed or accuracy (ADR-0106).
    pub preset: Preset,
    /// Line numbers no longer text in the PDF; born-digital PDFs rewritten (ADR-0107).
    pub reorder_pdf: bool,
    /// Landscape drawing sheets of born-digital and text-over-scan pages turned (PLAN 20).
    pub turn_sheets: bool,
    /// Born-digital NPL figures read by OCR to find charts (ADR-0147).
    pub npl_figure_charts: bool,
    /// Chemical structures read as SMILES (ADR-0170).
    pub smiles: bool,
    /// Lone formulas read as LaTeX (ADR-0203).
    pub latex: bool,
    /// Struck and inserted text as CriticMarkup (ADR-0139).
    pub critic_markup: bool,
}

impl PageOptions {
    pub fn set(self, plan: &mut Plan) {
        plan.mermaid = self.mermaid;
        plan.deskew = self.deskew;
        plan.preset = self.preset;
        plan.reorder_pdf = self.reorder_pdf;
        plan.turn_sheets = self.turn_sheets;
        plan.npl_figure_charts = self.npl_figure_charts;
        plan.smiles = self.smiles;
        plan.latex = self.latex;
        plan.critic_markup = self.critic_markup;
    }
}
