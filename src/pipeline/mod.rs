//! The per-file OCR pipeline: language → render → OCR → layout → text layer + .txt/.md.

mod assemble;
pub mod chartcache;
pub mod content;
mod detect;
pub mod docx;
pub mod engines;
pub mod imaging;
pub mod kind;
pub mod lang;
pub mod layout;
pub mod md;
pub mod ocr;
pub mod options;
pub mod page;
pub mod patent;
pub mod repair;
pub mod report;
pub mod txt;

pub use assemble::assemble;
pub use detect::detect_language;
pub use page::{chart_page, charts_on_sheet, page};

use anyhow::Result;
use content::{flowchart, tables, vflow};
use engines::Engines;
use imaging::{deskew, dither, pdfwrite, raster, render};
use lang::{Decision, Lang};
use layout::{PageLayout, digital, order};
use ocr::PageText;
use options::PageOptions;
use raster::PageKind;
use render::Render;
use repair::fixups;
use std::path::{Path, PathBuf};
use txt::PageContent;

pub const DPI: u32 = 300;

#[derive(Debug)]
pub struct Summary {
    pub pages: usize,
    pub ocr_pages: usize,
    pub born_digital_pages: usize,
    /// Scans with a text overlay (EP "edrex" pages, ADR-0037).
    pub overlay_pages: usize,
    /// The document's language and why (ADR-0021).
    pub language: Decision,
    /// OCR'd pages read in another language than the document's (1-based page, language).
    pub other_languages: Vec<(usize, Lang)>,
    /// Dithered scans thickened before OCR (ADR-0038).
    pub dithered_pages: usize,
    /// Scans Tesseract read with low confidence; of them, read again with PaddleOCR
    /// (`--preset accurate`) and its reading kept (`ocr::reread`).
    pub low_confidence_pages: usize,
    pub reread_pages: usize,
    pub reread_kept: usize,
    /// Drawing sheets (ADR-0041) and flowcharts written as mermaid (ADR-0042).
    pub drawing_sheets: usize,
    pub flowcharts: usize,
    /// Born-digital pages whose printed line numbers were made stencils (ADR-0107).
    pub reordered_pages: usize,
    /// Drawing sheets turned upright under `turn_sheets` (born-digital and text-over-scan
    /// pages; PLAN 20); 0 for a digitally signed PDF, which is never rewritten.
    pub turned_pages: usize,
    /// Sheets left as they were because the PDF is digitally signed (PLAN 20).
    pub signed_not_turned: usize,
    /// What is wrong with the paragraph and claim numbering (`patent::numbering::check`).
    pub numbering: Vec<String>,
    /// Counts in the finished text (`report::figures`).
    pub figures: report::Figures,
    /// Per page, for the per-file log's detail level: its kind and language, its drawing
    /// sheet, charts and tables (`page_details`).
    pub details: Vec<String>,
    /// The document's kind and why (`kind`).
    pub kind: kind::Kind,
    pub kind_evidence: String,
}

/// Speed against accuracy (ADR-0106, owner: day-to-day transcription for LLMs wants speed,
/// archiving many documents wants accuracy). A heuristic costing about 1 % of time or less on
/// ordinary documents runs in every preset; a costlier one only in `Accurate`.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    clap::ValueEnum,
)]
#[serde(rename_all = "lowercase")]
pub enum Preset {
    /// Fast: everyday transcription.
    #[default]
    Fast,
    /// Accurate: costlier passes too (the non-prose spots read with PaddleOCR PP-OCRv6
    /// medium instead of PP-OCRv5 Latin).
    Accurate,
}

impl Preset {
    pub fn name(self) -> &'static str {
        match self {
            Preset::Fast => "fast",
            Preset::Accurate => "accurate",
        }
    }
}

/// What `plan` found out about a document, and the options it is read with.
#[derive(Debug, Clone)]
pub struct Plan {
    pub path: PathBuf,
    pub info: render::Info,
    pub language: Decision,
    /// The language was set by the user: every page uses it.
    pub forced: bool,
    /// Patent, non-patent literature or unknown, and why (`kind`): which heuristics run.
    pub kind: kind::Kind,
    pub kind_evidence: String,
    /// The sheet for straightened pages: US Letter for US documents, A4 otherwise.
    pub sheet: deskew::Sheet,
    /// A marked-up document (`kind::marked_up`): struck and underlined words are looked for
    /// on its scanned pages (PLAN phase 16).
    pub marked_up: bool,
    /// The caller sets them; everything off until then.
    pub options: PageOptions,
}

impl Plan {
    /// Whether struck and underlined words are looked for: in a marked-up document (deleted
    /// and inserted text), and in an office or party document (an examiner's emphasis, a
    /// feature struck out: written as formatting, `txt::finish_marks`; owner, 2026-12-22).
    pub fn reads_marks(&self) -> bool {
        self.marked_up || self.kind == kind::Kind::Office
    }
}

/// A scan with a text overlay (ADR-0037, ADR-0040). Its own text is redrawn as images and
/// the text layer carries the whole merged text, so edits are selected in reading order.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct Overlay {
    /// Edit marks drawn as text (`raster::mark_boxes`): redrawn as lines.
    pub marks: Vec<[f32; 4]>,
    /// The page's visible text as stencils, drawn in its place.
    pub masks: Vec<raster::TextMask>,
}

/// A scanned page straightened, cleaned and laid out on a sheet (`deskew`): the image the
/// output PDF shows instead of the scan, and the sheet's size in points.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct Normalized {
    pub image: pdfwrite::Bilevel,
    pub size: (f32, f32),
}

/// One page's result.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub enum Page {
    /// OCR'd page (gets a text layer), with the language it was read in, what is special
    /// about a scan with a text overlay (ADR-0037), and the page image that replaces the
    /// scan when it was straightened and laid out on a sheet (ADR-0059).
    Ocr(PageLayout, Lang, Option<Overlay>, Option<Box<Normalized>>),
    /// Born-digital page laid out from its own text (ADR-0015): no text layer.
    Digital(PageLayout),
    /// Born-digital page whose text pdfium can't map to characters: raw extraction.
    Extracted(String),
}

/// Stage 1: page kinds and the document's language (ADR-0021; `language` forces it).
pub fn plan(
    render: &Render,
    path: &Path,
    engines: &mut Engines,
    language: Option<Lang>,
) -> Result<Plan> {
    let info = render.info(path)?;
    anyhow::ensure!(info.pages() > 0, "no pages");
    let (decision, page1) = match language {
        Some(lang) => (
            Decision {
                lang,
                evidence: vec!["set by the user".into()],
            },
            None,
        ),
        None => detect_language(render, path, &info, engines)?,
    };
    // The document's kind, from the file name or the page-1 text already read (a born-digital
    // page 1 is read if the language was set; a scanned one is not OCR'd just for this).
    let filename = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let page1 = match page1 {
        Some(t) => Some(t),
        None if info.kinds[0] == PageKind::Digital => render.text(path, 0).ok(),
        None => None,
    };
    let (kind, kind_evidence) = kind::decide(filename, page1.as_deref());
    let marked_up = kind::marked_up(filename, page1.as_deref());
    // US documents on US Letter, the others on A4 (ADR-0059).
    let us = lang::office_from_filename(filename) == Some("US")
        || page1.as_deref().and_then(lang::office_from_text) == Some("US");
    let sheet = if us { deskew::LETTER } else { deskew::A4 };
    Ok(Plan {
        path: path.to_path_buf(),
        info,
        language: decision,
        forced: language.is_some(),
        kind,
        kind_evidence,
        sheet,
        marked_up,
        options: PageOptions::default(),
    })
}

/// A Word file (`docx`, ADR-0153): its text files, no PDF (nothing to OCR). The paragraphs
/// with Word's tracked changes go through the text writers as one page without page markers;
/// the kind and language are decided from the file name and the new text as for a PDF's
/// page 1.
pub fn docx_text(
    path: &Path,
    output_txt: Option<&Path>,
    output_md: Option<&Path>,
    critic_markup: bool,
) -> Result<Summary> {
    use anyhow::Context;
    let paras = docx::read(path)?;
    let plain = docx::plain(&paras);
    let filename = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let head: String = plain.chars().take(4000).collect();
    let (kind, kind_evidence) = kind::decide(filename, Some(&head));
    let script = {
        let count = |f: fn(char) -> bool| plain.chars().filter(|&c| f(c)).count();
        let hangul = count(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c));
        let kana = count(|c| ('\u{3040}'..='\u{30FF}').contains(&c));
        let han = count(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c));
        let latin = count(|c| c.is_ascii_alphabetic());
        if hangul > latin.max(han) {
            lang::Script::Hangul
        } else if kana > 0 && kana + han > latin {
            lang::Script::Japanese
        } else if han > latin {
            lang::Script::Han
        } else {
            lang::Script::Latin
        }
    };
    let language = lang::decide(&lang::Input {
        filename,
        page1: Some(&head),
        body_script: Some(script),
        sample: Some(&plain),
    });
    let page = docx::page(&paras);
    let contents = [PageContent::Layout(&page)];
    let source = path.file_name().unwrap_or_default().to_string_lossy();
    let opts = txt::Options {
        mermaid: false,
        kind,
        critic_markup,
        paged: false,
    };
    let text = txt::render(&contents, &source, &opts);
    if let Some(p) = output_txt {
        std::fs::write(p, &text).with_context(|| format!("cannot write {}", p.display()))?;
    }
    if let Some(p) = output_md {
        std::fs::write(p, md::render(&contents, &source, &opts))
            .with_context(|| format!("cannot write {}", p.display()))?;
    }
    let numbering = if kind.patent() {
        patent::numbering::check(&text)
    } else {
        Vec::new()
    };
    Ok(Summary {
        pages: 0,
        ocr_pages: 0,
        born_digital_pages: 0,
        overlay_pages: 0,
        language,
        other_languages: Vec::new(),
        dithered_pages: 0,
        low_confidence_pages: 0,
        reread_pages: 0,
        reread_kept: 0,
        drawing_sheets: 0,
        flowcharts: 0,
        reordered_pages: 0,
        turned_pages: 0,
        signed_not_turned: 0,
        numbering,
        figures: report::figures(&text),
        details: vec![format!("Word file: {} paragraphs", paras.len())],
        kind,
        kind_evidence,
    })
}

fn plain(text: &PageText) -> String {
    text.paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .map(|l| l.text())
        .collect::<Vec<_>>()
        .join("\n")
}
