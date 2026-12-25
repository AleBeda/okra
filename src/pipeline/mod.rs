//! The per-file OCR pipeline: language → render → OCR → layout → text layer + .txt/.md.

pub mod chartcache;
pub mod content;
pub mod docx;
pub mod engines;
pub mod imaging;
pub mod kind;
pub mod lang;
pub mod layout;
pub mod md;
pub mod ocr;
pub mod patent;
pub mod repair;
pub mod report;
pub mod txt;

use anyhow::Result;
use content::{flowchart, series, tables, vflow};
use engines::Engines;
use imaging::{deskew, dither, pdfwrite, raster, render};
use lang::{Decision, Lang};
use layout::{PageLayout, digital, order};
use ocr::PageText;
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

/// What `plan` found out about a document: page kinds and its language.
#[derive(Debug, Clone)]
pub struct Plan {
    pub path: PathBuf,
    pub info: render::Info,
    pub language: Decision,
    /// The language was set by the user: every page uses it.
    pub forced: bool,
    /// Look for flowcharts on drawing sheets (ADR-0042); the caller sets it.
    pub mermaid: bool,
    /// Patent, non-patent literature or unknown, and why (`kind`): which heuristics run.
    pub kind: kind::Kind,
    pub kind_evidence: String,
    /// Straighten scanned pages and lay them out on a standard sheet (ADR-0059); the caller
    /// sets it.
    pub deskew: bool,
    /// The sheet for that: US Letter for US documents, A4 otherwise.
    pub sheet: deskew::Sheet,
    /// Speed or accuracy (ADR-0106).
    pub preset: Preset,
    /// Line numbers no longer text in the PDF (ADR-0107): left out of the OCR text layer, and
    /// on born-digital pages redrawn as stencils.
    pub reorder_pdf: bool,
    /// Landscape drawing sheets of born-digital pages and of pages with their own text over a
    /// scan turned upright with `/Rotate` (PLAN 20, ADR-0160); the caller sets it.
    pub turn_sheets: bool,
    /// Born-digital NPL pages with a figure caption also rendered and OCR'd to find charts
    /// drawn as images (ADR-0147); the caller sets it.
    pub npl_figure_charts: bool,
    /// Chemical structures read as SMILES (`content::smiles`, ADR-0170), when the model
    /// add-on is in the models directory; the caller sets it.
    pub smiles: bool,
    /// Lone display formulas on scanned pages read as LaTeX (`content::latex`, ADR-0203),
    /// when the model add-on is in the models directory; the caller sets it.
    pub latex: bool,
    /// Struck and inserted text written as CriticMarkup (`{--…--}`, `{++…++}`), not `~~…~~`
    /// and `<ins>…</ins>` (ADR-0139); the caller sets it.
    pub critic_markup: bool,
    /// A marked-up document (`kind::marked_up`): struck and underlined words are looked for
    /// on its scanned pages (PLAN phase 16).
    pub marked_up: bool,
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
    /// Saved apart, as a PNG (`resume`).
    #[serde(skip)]
    pub image: image::GrayImage,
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
        mermaid: false,
        kind,
        kind_evidence,
        deskew: false,
        sheet,
        preset: Preset::Fast,
        reorder_pdf: false,
        turn_sheets: false,
        npl_figure_charts: false,
        smiles: false,
        latex: false,
        critic_markup: false,
        marked_up,
    })
}

/// The form number on a page, from all its words (the foot's page furniture included).
fn page_form(text: &PageText) -> Option<String> {
    crate::pipeline::patent::forms::form_number(
        text.paragraphs
            .iter()
            .flat_map(|p| &p.lines)
            .flat_map(|l| &l.words)
            .map(|w| w.text.as_str()),
    )
}

/// A form number printed sideways: the page's left and right margins (7 % of its width)
/// read turned upright.
fn margin_form(engines: &mut Engines, image: &image::GrayImage) -> Option<String> {
    let (w, h) = image.dimensions();
    let strip = (w as f32 * 0.07) as u32;
    if strip < 20 {
        return None;
    }
    let left = image::imageops::crop_imm(image, 0, 0, strip, h).to_image();
    let right = image::imageops::crop_imm(image, w - strip, 0, strip, h).to_image();
    [
        image::imageops::rotate90(&left),
        image::imageops::rotate270(&right),
    ]
    .iter()
    .find_map(|m| {
        let t = engines.recognize_block(Lang::Eng, m, DPI).ok().flatten()?;
        page_form(&t)
    })
}

/// Stage 2: page `index` (0-based): OCR and layout, or layout of its own text.
pub fn page(render: &Render, plan: &Plan, index: usize, engines: &mut Engines) -> Result<Page> {
    let path = &plan.path;
    let kind = plan.info.kinds[index];
    if kind == PageKind::Digital {
        let (glyphs, w, h) = render.glyphs(path, index)?;
        return Ok(if glyphs.iter().any(|g| !g.c.is_whitespace()) {
            let text = digital::page_text_oriented(&glyphs, w, h);
            let mut layout = layout::analyze(&text);
            layout::drawn_out_of_order(&mut layout.body, h as f32);
            layout.evidence.form = page_form(&text);
            if !plan.kind.patent() {
                layout.drawing = None;
            }
            // A landscape drawing sheet, with `turn_sheets` (PLAN 20): its sideways text
            // clearly outweighs its upright text (a header band stays upright): the page gets
            // the `/Rotate` that reads it upright.
            if plan.turn_sheets && layout.drawing.is_some() {
                layout.evidence.rotated = digital::sideways_turn(&glyphs);
            }
            if std::env::var_os("OKRA_DEBUG_TURN").is_some() {
                let mut q = [0usize; 4];
                for g in glyphs.iter().filter(|g| !g.c.is_whitespace()) {
                    q[((-g.angle / 90.0).round() as i32).rem_euclid(4) as usize] += 1;
                }
                eprintln!(
                    "turn p{} digital: drawing {} quarters {q:?}",
                    index + 1,
                    layout.drawing.is_some()
                );
            }
            // A born-digital page is rendered only for a possible flowchart in NPL, and read
            // by OCR: a figure is often an embedded image whose labels are not in the PDF's
            // text, and a vector figure's labels come out of the render as well.
            let mut rules = render.rules(path, index)?;
            // A marked-up document: its struck and underlined words, from the vector lines
            // (the scanned pages' are found in the image, `page_ocr`).
            if plan.reads_marks() {
                let marked = content::redline::vector_rules(&rules);
                let marks = {
                    let words: Vec<&ocr::Word> = layout
                        .body
                        .iter()
                        .flat_map(|b| &b.lines)
                        .flat_map(|l| &l.words)
                        .collect();
                    // An office or party document: only lines ending with their words.
                    let marked = if plan.marked_up {
                        marked
                    } else {
                        content::redline::fitted(&marked, &words)
                    };
                    content::redline::marks(&marked, &words)
                };
                for (w, m) in layout
                    .body
                    .iter_mut()
                    .flat_map(|b| &mut b.lines)
                    .flat_map(|l| &mut l.words)
                    .zip(marks)
                {
                    w.style.mark = m;
                }
            }
            let lines: Vec<&ocr::Line> = layout.body.iter().flat_map(|b| &b.lines).collect();
            // No vector rules, but a table caption: a scan with a text layer (Espacenet's
            // B1), its ruling lines in the image (PLAN 15).
            let from_image = rules.is_empty() && tables::captioned(&lines);
            if from_image {
                rules = content::rules::from_image(&render.image(path, index)?, DPI);
            }
            layout.evidence.hrules = tables::wide_rules(&rules, w as f32);
            let mut found = tables::detect(&rules, &lines);
            found.extend(tables::detect_open(&rules, &lines, &found));
            let blocks: Vec<&[ocr::Line]> = layout.body.iter().map(|b| &b.lines[..]).collect();
            found.extend(tables::detect_unruled(&blocks, &found));
            for t in &mut found {
                t.from_image = from_image;
            }
            layout.tables = found;
            // Diagrams drawn as vectors are read from the PDF's shapes and text (ADR-0068),
            // each under its figure; else, in NPL, from the render.
            let figure = layout.drawing.is_some() || layout.evidence.figure_line;
            if plan.mermaid && (figure || npl_figure(&layout)) {
                let words: Vec<ocr::Word> = text
                    .paragraphs
                    .iter()
                    .flat_map(|p| &p.lines)
                    .flat_map(|l| l.words.clone())
                    .collect();
                // Not a table's cells; in NPL only a clear diagram (owner, ADR-0042).
                let in_table = |f: &flowchart::Flowchart| {
                    let inside = f
                        .nodes
                        .iter()
                        .filter(|n| {
                            let (x, y) = (
                                (n.bbox[0] + n.bbox[2]) as f32 / 2.0,
                                (n.bbox[1] + n.bbox[3]) as f32 / 2.0,
                            );
                            layout.tables.iter().any(|t| {
                                x >= t.bbox[0] && x <= t.bbox[2] && y >= t.bbox[1] && y <= t.bbox[3]
                            })
                        })
                        .count();
                    2 * inside >= f.nodes.len()
                };
                layout.flowcharts = vflow::detect(&render.paths(path, index)?, &words)
                    .into_iter()
                    .filter(|(_, f)| {
                        let readable = f.nodes.iter().filter(|n| vflow::readable(&n.text)).count();
                        !in_table(f)
                            && (plan.kind != kind::Kind::Npl
                                || (flowchart::obvious(f) && 4 * readable >= 3 * f.nodes.len()))
                    })
                    .map(|(fig, f)| match fig {
                        Some(fig) => format!("---\ntitle: {fig}\n---\n{}", f.to_mermaid()),
                        None => f.to_mermaid(),
                    })
                    .collect();
                // For the chart bench: vector charts as found (not redone there).
                if let Some(dir) = chartcache::chart_dir()
                    && !layout.flowcharts.is_empty()
                {
                    chartcache::save_vector(
                        dir,
                        &chartcache::doc_key(&plan.path),
                        index,
                        &layout.flowcharts,
                    );
                }
            }
            if plan.mermaid
                && plan.npl_figure_charts
                && layout.flowcharts.is_empty()
                && plan.kind.npl()
                && npl_figure(&layout)
            {
                let image = render.image(path, index)?;
                let read = engines.recognize(plan.language.lang, &image, DPI)?;
                layout.flowcharts = flowchart_on(
                    plan,
                    index,
                    &layout,
                    &image,
                    &read,
                    flowchart::INK_RENDERED,
                    engines,
                    plan.language.lang,
                    None,
                )?
                .into_iter()
                .collect();
            }
            // Display formulas set as pictures (PLAN 53): not on the first page (the
            // office's logo, the abstract's drawing), drawing sheets or office documents.
            if index > 0 && layout.drawing.is_none() && plan.kind != kind::Kind::Office {
                let blocks: Vec<&[ocr::Line]> = layout.body.iter().map(|b| &b.lines[..]).collect();
                let boxes = render.pictures(path, index)?;
                layout.pictures = content::formulas::pictures(&boxes, &blocks, h as f32);
                // Read as LaTeX from the rendered page (`--latex`).
                if plan.latex && !layout.pictures.is_empty() {
                    let image = render.image(path, index)?;
                    for p in &mut layout.pictures {
                        let [x0, y0, x1, y1] = p.bbox.map(|v| v.max(0.0) as u32);
                        let (x1, y1) = (x1.min(image.width()), y1.min(image.height()));
                        if x1 <= x0 || y1 <= y0 {
                            continue;
                        }
                        // On a white margin, as the scans' formulas are cropped.
                        let m = 20;
                        let mut crop = image::GrayImage::from_pixel(
                            x1 - x0 + 2 * m,
                            y1 - y0 + 2 * m,
                            image::Luma([255]),
                        );
                        image::imageops::replace(
                            &mut crop,
                            &image::imageops::crop_imm(&image, x0, y0, x1 - x0, y1 - y0).to_image(),
                            m as i64,
                            m as i64,
                        );
                        // Its number, printed in the picture, goes to the marker.
                        if let Some(read) = content::latex::read(&engines.models, &crop) {
                            let (latex, number) = content::latex::numbered(&read);
                            p.number = p.number.take().or(number);
                            p.latex = Some(latex);
                        }
                    }
                }
            }
            layout.evidence.born_digital = true;
            Page::Digital(layout)
        } else {
            Page::Extracted(render.text(path, index)?)
        });
    }
    let image = if kind == PageKind::Overlay {
        render.scan_image(path, index)?
    } else {
        render.image(path, index)?
    };
    // A scan straightened and laid out on a sheet; OCR reads that, and the PDF shows it.
    // Not overlay pages: their own text sits at fixed places over the scan. Not a page with
    // annotations: they were placed on the page as it is, and a new sheet would move them
    // (PLAN 30: highlights 0.6 inch higher on an A4 page laid out on Letter). A landscape
    // page gets the sheet turned (PLAN 28), not a portrait sheet it is shrunk into.
    let sheet = plan.sheet.oriented(image.width(), image.height());
    let annotated = plan.info.annotated.get(index).copied().unwrap_or(false);
    let normalized = (plan.deskew && kind == PageKind::Scan && !annotated)
        .then(|| deskew::normalize(&image, sheet))
        .flatten();
    let image = normalized.clone().unwrap_or(image);
    // Dithered scans: close the pinholes in the strokes before OCR (ADR-0038). Not in a
    // marked-up document: the Register's annotated copies are printed grey and pass the test,
    // and thickening merged their letters (`according` → `awordmg`; ADR-0151).
    let dithered = dither::is_dithered(&image) && !plan.marked_up;
    let image = if dithered {
        dither::thicken(&image)
    } else {
        image
    };
    let osd = engines.osd(&image, DPI);
    // A CJK document's page whose own text sits over scanned figures keeps the document's
    // language: the figures' Latin step numbers and `Yes`/`No` made OSD read them as English
    // (JP7674683B2 pages 61, 64).
    let cjk_overlay = kind == PageKind::Overlay && !plan.language.lang.is_latin();
    let lang = if plan.forced || cjk_overlay {
        plan.language.lang
    } else {
        lang::page_language(plan.language.lang, index + 1, osd.map(|o| (o.0, o.1)))
    };
    // A marked-up document's light grey insertions, darkened for OCR (PLAN 55); the PDF shows
    // the scan as it is.
    let dark = plan
        .marked_up
        .then(|| content::redline::darkened(&image))
        .flatten();
    let mut image = image;
    // A marked-up document: its strike-throughs and underlines found, and erased in the copy
    // OCR reads (PLAN phase 16); the PDF shows the scan as it is.
    let mut marked = plan
        .reads_marks()
        .then(|| content::redline::rules(dark.as_ref().unwrap_or(&image)))
        .filter(|r| !r.is_empty());
    // An office or party document: the page read with every line erased first (struck
    // words are unreadable under their line); only lines that end with the words they mark
    // are kept (a form's field lines and a table's rules run on). When some are not, the page
    // is read again with only those erased, or as it is: a form reads as before.
    let mut first = None;
    if !plan.marked_up
        && let Some(rules) = &marked
    {
        let t = engines.recognize(lang, &content::redline::erased(&image, rules), DPI)?;
        let words: Vec<&ocr::Word> = t
            .paragraphs
            .iter()
            .flat_map(|p| &p.lines)
            .flat_map(|l| &l.words)
            .collect();
        let kept = content::redline::fitted(rules, &words);
        if kept.len() == rules.len() {
            first = Some(t);
        } else {
            marked = (!kept.is_empty()).then_some(kept);
        }
    }
    let erased = marked
        .as_ref()
        .map(|rules| content::redline::erased(dark.as_ref().unwrap_or(&image), rules));
    let read_image = erased.as_ref().or(dark.as_ref()).unwrap_or(&image);
    let doc_lang = plan.language.lang;
    // A CJK document's page OSD moved to another language is read in the document's first,
    // and keeps it unless that reading is in the other script (`lang::page_switch_confirmed`).
    let mut text = None;
    let mut lang = lang;
    if lang != doc_lang && !doc_lang.is_latin() {
        let own = engines.recognize(doc_lang, read_image, DPI)?;
        if !lang::page_switch_confirmed(doc_lang, lang, &plain(&own)) {
            lang = doc_lang;
            text = Some(own);
        }
    }
    let mut text = match (text, first) {
        (Some(t), _) => t,
        (None, Some(t)) => t,
        (None, None) => engines.recognize(lang, read_image, DPI)?,
    };
    // A Latin-script scan Tesseract read with low confidence (dust, noise, low resolution)
    // is read again by PaddleOCR in the accurate preset; the more plausible reading is kept
    // (`ocr::reread`). Its failure keeps Tesseract's reading.
    // Text pages only: a drawing sheet's scattered labels always read with low confidence
    // (US 4 041 467: 117 drawing sheets among its 122 low-confidence pages).
    // Not a page with an office form number: PaddleOCR garbles a form's table (a WO
    // pamphlet's search report annex, `PCT/ISA/210`: owner's review).
    let form = patent::forms::form_number(
        text.paragraphs
            .iter()
            .flat_map(|p| &p.lines)
            .flat_map(|l| &l.words)
            .map(|w| w.text.as_str()),
    )
    .is_some();
    let low_confidence = lang.is_latin() && ocr::reread::needed(&text) && !form;
    let mut reread = None;
    if low_confidence
        && plan.preset == Preset::Accurate
        && let Ok(second) = engines.recognize_paddle(lang, &image, DPI)
    {
        let keep = ocr::reread::prefer_second(&text, &second);
        if keep {
            text = second;
        }
        reread = Some(keep);
    }
    // Lines Tesseract read with low confidence on a page that otherwise reads well (a scratch
    // or blotch over a few lines), in the accurate preset: each read again on its own by
    // PaddleOCR's line recogniser, kept where clearly more plausible (`reread::better_line`).
    // `OKRA_NO_LINE_REREAD`: off, for measuring it (scripts/degrade.sh, local damage).
    if plan.preset == Preset::Accurate
        && lang.is_latin()
        && reread != Some(true)
        && !form
        && std::env::var_os("OKRA_NO_LINE_REREAD").is_none()
    {
        let weak = ocr::reread::weak_lines(&text);
        if !weak.is_empty() {
            let (w, h) = image.dimensions();
            let crops: Vec<image::GrayImage> = weak
                .iter()
                .map(|&(pi, li)| {
                    let l = &text.paragraphs[pi].lines[li];
                    let x0 = l.words.iter().map(|w| w.x0).fold(f32::MAX, f32::min);
                    let x1 = l.words.iter().map(|w| w.x1).fold(f32::MIN, f32::max);
                    let y0 = l.words.iter().map(|w| w.y0).fold(f32::MAX, f32::min);
                    let y1 = l.words.iter().map(|w| w.y1).fold(f32::MIN, f32::max);
                    let m = 0.15 * (y1 - y0);
                    let (cx0, cy0) = ((x0 - m).max(0.0) as u32, (y0 - m).max(0.0) as u32);
                    let cx1 = ((x1 + m) as u32).min(w.saturating_sub(1)).max(cx0 + 1);
                    let cy1 = ((y1 + m) as u32).min(h.saturating_sub(1)).max(cy0 + 1);
                    image::imageops::crop_imm(&image, cx0, cy0, cx1 - cx0, cy1 - cy0).to_image()
                })
                .collect();
            if let Ok(reads) = engines.read_lines(&crops, true) {
                for (&(pi, li), read) in weak.iter().zip(&reads) {
                    if let Some(better) =
                        ocr::reread::better_line(&text.paragraphs[pi].lines[li], read)
                    {
                        text.paragraphs[pi].lines[li] = better;
                    }
                }
            }
        }
    }
    fixups::ocr(&mut text);
    if lang.is_latin() {
        repair::signs::bullets(&image, &mut text);
        repair::signs::dashes(&image, &mut text);
    }
    // A patent's front page: lines read across its column gutter split (PLAN 29).
    if index == 0 && plan.kind.patent() {
        layout::order::split_gutter(&mut text);
    }
    // A marked-up document: each word struck through, underlined or plain (PLAN phase 16).
    if let Some(rules) = &marked {
        if plan.marked_up {
            for l in text.paragraphs.iter_mut().flat_map(|p| &mut p.lines) {
                let words = std::mem::take(&mut l.words);
                l.words = words
                    .into_iter()
                    .flat_map(content::redline::spaced)
                    .collect();
            }
        }
        let words: Vec<&ocr::Word> = text
            .paragraphs
            .iter()
            .flat_map(|p| &p.lines)
            .flat_map(|l| &l.words)
            .collect();
        let marks = content::redline::marks(rules, &words);
        for (w, m) in text
            .paragraphs
            .iter_mut()
            .flat_map(|p| &mut p.lines)
            .flat_map(|l| &mut l.words)
            .zip(marks)
        {
            w.style.mark = m;
        }
        // The bars of struck `e`s went with the strike (PLAN 55).
        if lang == lang::Lang::Eng {
            let struck = |w: &ocr::Word| w.style.mark == content::redline::Mark::Struck;
            let lines = || text.paragraphs.iter().flat_map(|p| &p.lines);
            let seen = lines()
                .flat_map(|l| &l.words)
                .filter(|w| !struck(w))
                .map(|w| {
                    w.text
                        .trim_matches(|c: char| !c.is_alphabetic())
                        .to_lowercase()
                })
                .collect();
            for w in text
                .paragraphs
                .iter_mut()
                .flat_map(|p| &mut p.lines)
                .flat_map(|l| &mut l.words)
                .filter(|w| struck(w))
            {
                if let Some(t) = content::redline::barred(&w.text, &seen) {
                    w.text = t;
                }
            }
        }
    }
    // A landscape drawing sheet (ADR-0020): a page without body text whose script
    // detection finds sideways text, or can't tell (little text), is read turned 90° each
    // way; a turn that reads clearly more words wins, and the output page gets that
    // `/Rotate`. Overlay pages keep their orientation (their own text sits on them).
    let mut rotated = 0u32;
    // The sheet label as read upright (`3/8` in the header), for a sheet then turned.
    let mut upright_label: Option<(u32, u32)> = None;
    if std::env::var_os("OKRA_DEBUG_TURN").is_some() {
        eprintln!(
            "turn p{}: osd {:?} text_page {} words {}",
            index + 1,
            osd.map(|o| (o.2, o.3)),
            layout::analyze(&text).evidence.text_page,
            real_words(&text)
        );
    }
    // Also a drawing sheet whose sideways text OCR read as many garbage lines (a screenshot
    // turned on the sheet passes for a text page) when OSD is sure it is turned
    // (US8676707 sheets 24, 27: 270° at confidence 4–5).
    let upright = layout::analyze(&text);
    // Also a page read as mostly garbage that passes for a text page: a sideways circuit
    // diagram's labels read as many short lines (WO 79/00318: dozens of diagram sheets read
    // as text pages, OSD sure they are turned; layout-model trial, ADR-0128).
    let garbage =
        upright.evidence.text_page && ocr::reread::plausibility(&text) < ocr::reread::GARBAGE;
    let sure_sideways = osd.is_some_and(|o| (o.2 == 90 || o.2 == 270) && o.3 >= OSD_SURE)
        && (upright.drawing.is_some() || garbage);
    // With `turn_sheets` (PLAN 20) also a page with its own text over a scan: the turn
    // changes only how it is shown, its text and the layer stay in place.
    if (kind == PageKind::Scan || (plan.turn_sheets && kind == PageKind::Overlay))
        && plan.kind.patent()
        && ((osd.is_none_or(|o| o.2 == 90 || o.2 == 270 || o.3 < OSD_SURE)
            && (!upright.evidence.text_page || garbage))
            || sure_sideways)
    {
        let base = real_words(&text);
        let mut best: Option<(u32, image::GrayImage, PageText, usize)> = None;
        // A halftone photograph (ADR-0176): its dots hide the figure label from both turns,
        // but sparse reading finds its reference numerals the right way up (WO 2016/001908
        // sheet 3/7: `310`–`340` at confidence 92–96 turned 90°, none upright or at 270°).
        let halftone = halftone(&image);
        let sparse_numerals =
            |engines: &mut Engines, img: &image::GrayImage| -> Result<(usize, PageText)> {
                let mut t = engines
                    .recognize_sparse(lang, img, DPI)?
                    .unwrap_or_default();
                fixups::ocr(&mut t);
                Ok((sure_numerals(&t), t))
            };
        let upright_numerals = if halftone {
            sparse_numerals(engines, &image)?.0
        } else {
            0
        };
        let mut by_numerals: Option<(u32, image::GrayImage, PageText, usize)> = None;
        let mut other_numerals = 0;
        // OSD sure of the direction: only its turn (Tesseract's 270 is read upright turned 90°
        // clockwise). Text read upside down passes for words (`AHOW3W 3JNvHA`, FRAME
        // MEMORY), so the wrong turn can read as many as the right one (EP 1 725 046 B1
        // sheets 2 and 47: OSD 270 at 5.0 and 9.3, the 270° turn chosen; PLAN 20).
        let turns: &[u32] = match osd {
            Some(o) if sure_sideways => &[(360 - o.2 as u32) % 360],
            _ => &[90, 270],
        };
        for &turn in turns {
            let img = if turn == 90 {
                image::imageops::rotate90(&image)
            } else {
                image::imageops::rotate270(&image)
            };
            let mut t = engines.recognize(lang, &img, DPI)?;
            fixups::ocr(&mut t);
            let n = real_words(&t);
            if halftone {
                let (k, sparse) = sparse_numerals(engines, &img)?;
                if by_numerals.as_ref().is_none_or(|b| k > b.3) {
                    other_numerals = by_numerals.as_ref().map_or(0, |b| b.3);
                    // The page read with its numerals (they make it a drawing sheet).
                    let t = ocr::merge_new_words(&t, &numerals_only(&sparse));
                    by_numerals = Some((turn, img.clone(), t, k));
                } else {
                    other_numerals = other_numerals.max(k);
                }
            }
            if std::env::var_os("OKRA_DEBUG_TURN").is_some() {
                eprintln!(
                    "turn p{}: try {turn} words {n} labels {} text {:.120}",
                    index + 1,
                    layout::analyze(&t).drawing.map_or(0, |d| d.figures.len()),
                    t.paragraphs
                        .iter()
                        .flat_map(|p| &p.lines)
                        .map(|l| l.text())
                        .collect::<Vec<_>>()
                        .join(" | ")
                );
            }
            if best.as_ref().is_none_or(|b| n > b.3) {
                best = Some((turn, img, t, n));
            }
        }
        // A landscape figure's label turns with it: the turn must also find a figure label
        // the upright reading lacks (more "words" alone can be noise read sideways:
        // US6049854 sheet 8; and noise can pass for a sheet label `138/151`: KR B1).
        let labels = |t: &PageText| layout::analyze(t).drawing.map_or(0, |d| d.figures.len());
        // When OSD is sure, a turn that reads more words with a figure label line (`FIG.
        // 24` over a sideways screenshot, which reads as a text page: no sheet, no labels),
        // or with a figure label the upright reading lacks (EP 1 058 924 B1 sheet 49: 20
        // words against 15, `FIG. 6` beside the drawing; PLAN 20).
        // A page read as garbage upright: a turn that reads plainly more plausible text (a
        // sideways circuit diagram, its label `FIG. 1` read `FIG. |.`: WO 79/00318).
        let clearer = |t: &PageText| {
            let (before, after) = (
                ocr::reread::plausibility(&text),
                ocr::reread::plausibility(t),
            );
            garbage && after >= 0.6 && after >= before + 0.15
        };
        // OSD very sure (PLAN 34): a figure label the upright reading lacks, or a drawing
        // sheet read with as many words, is enough (EP 1 725 046 B1: Fig. 49, flowchart text
        // read sideways as 65 words against 52, OSD 6.1; Fig. 16, its label not read
        // turned, 27 words against 25, OSD 4.1). Still a drawing sheet turned: not one whose
        // header, upright, read it as a sheet (US 4 041 467 sheet 23, OSD 5.2: turned, its
        // sideways diagram read as more words of garbage and the page as text), unless every
        // page of the document is a sheet (a file wrapper's drawings).
        let very_sure = sure_sideways && osd.is_some_and(|o| o.3 >= 2.0 * OSD_SURE);
        // A file wrapper's drawings document: every page is a sheet (below), turned or not.
        let drawings_document =
            kind::drawings_document(plan.path.file_name().and_then(|n| n.to_str()).unwrap_or(""));
        if std::env::var_os("OKRA_DEBUG_TURN").is_some()
            && let Some((turn, _, t, n)) = &best
        {
            eprintln!(
                "turn p{}: best {turn} words {n} base {base} labels {} vs {} kind {kind:?} lang {:?} sure {sure_sideways} drawing {} figline {}",
                index + 1,
                labels(t),
                labels(&text),
                lang,
                upright.drawing.is_some(),
                layout::analyze(t).evidence.figure_line
            );
        }
        if let Some((turn, img, t, n)) = best
            && n >= 3
            && ((2 * n >= 3 * base.max(1) && labels(&t) > labels(&text))
                || (sure_sideways
                    && (n > base
                        || ocr::reread::plausibility(&t) > ocr::reread::plausibility(&text))
                    && (layout::analyze(&t).evidence.figure_line || labels(&t) > labels(&text)))
                || (sure_sideways && n >= base && labels(&t) > labels(&text))
                || (very_sure
                    && (labels(&t) > labels(&text)
                        || (n >= base
                            && upright.drawing.is_some()
                            && (layout::analyze(&t).drawing.is_some() || drawings_document))))
                || (n > base && clearer(&t)))
        {
            upright_label = upright.drawing.as_ref().and_then(|d| d.label);
            (image, text, rotated) = (img, t, turn);
        } else if let Some((turn, img, t, k)) = by_numerals
            && k >= 3
            && k >= 2 * upright_numerals.max(1)
            && k >= 2 * other_numerals.max(1)
        {
            upright_label = upright.drawing.as_ref().and_then(|d| d.label);
            (image, text, rotated) = (img, t, turn);
        }
    }
    // Numbers in the margin left of the text (claim numbers `2.`, `[0012]`): automatic
    // segmentation often drops these isolated tokens; on text pages (not drawing sheets,
    // whose numerals it would add to) read the strip again and attach what looks like a
    // label (ADR-0071).
    let pre = layout::analyze(&text);
    if pre.evidence.text_page
        && pre.drawing.is_none()
        && let Some(extra) = margin_labels(engines, lang, &image, &text)?
    {
        text = attach_labels(&text, &extra);
    }
    // Paragraphs in another Latin language than the page (an English B1's German and French
    // claims, on the same pages): read again with their own model (owner).
    // Text pages only: a drawing sheet's capitalised labels can pass for French or German.
    if !plan.forced && pre.evidence.text_page && pre.drawing.is_none() {
        foreign_paragraphs(engines, lang, &image, &mut text)?;
    }
    // Chinese, Japanese or Korean quoted in a Latin text, which Tesseract reads as garbage:
    // read again by PaddleOCR's PP-OCRv6 recogniser (PLAN 26). Before the spots, which would
    // take the garbage for symbols.
    if lang.is_latin() && pre.evidence.text_page && pre.drawing.is_none() {
        cjk_quotes(engines, &image, &mut text);
    }
    // Non-prose lines (Greek letters, formulas, symbol names) read again with PaddleOCR and
    // merged word by word (ADR-0105). Text pages of Latin languages only.
    if lang.is_latin()
        && pre.evidence.text_page
        && pre.drawing.is_none()
        && std::env::var_os("OKRA_NO_SPOTS").is_none()
    {
        paddle_spots(engines, &image, &mut text, plan.preset);
    }
    // Subscripts of chemical formulas that OCR garbled (`Ci-Cs` → `C₁-C₆`), read again
    // glyph by glyph (PLAN item 12).
    formula_subscripts(engines, lang, &image, &mut text)?;
    // A sequence listing's page (PLAN 38): read again line by line.
    sequence_page(engines, lang, &image, &mut text)?;
    let mut own_labels: Vec<ocr::Word> = Vec::new();
    let (mut layout, overlay) = if kind == PageKind::Overlay {
        // The scan's OCR and the PDF's own text (header, edits), merged line by line.
        let (glyphs, w, h) = render.glyphs(path, index)?;
        // A sheet turned (`turn_sheets`, PLAN 20): the PDF's own text into the turned frame.
        let own = turned(digital::page_text(&glyphs, w, h), rotated);
        // The PDF's own figure labels, for the chart stage (the scan it reads was rendered
        // without the PDF's text): they mark where each figure is.
        own_labels = own
            .paragraphs
            .iter()
            .flat_map(|p| &p.lines)
            .flat_map(|l| &l.words)
            .filter(|w| patent::drawings::figure(&[w.text.as_str()]).is_some())
            .cloned()
            .collect();
        let merged = order::overlay(&text, &own);
        let overlay = Overlay {
            marks: render.marks(path, index)?,
            masks: render.text_masks(path, index)?,
        };
        let mut layout = layout::analyze(&merged);
        // A drawing sheet whose figures are scanned images under the PDF's own labels
        // (JP7674683B2: `【図９】` over four scanned flowcharts): the figures' OCR'd text makes
        // the merged page look like text; the PDF's own text says it is a drawing sheet.
        // Only with figure labels in the PDF's text: a header alone (an edrex page's
        // `AMENDED` and page number) reads as a sparse sheet too, on every text page.
        if layout.drawing.is_none()
            && let Some(sheet) = layout::analyze(&own).drawing
            && !sheet.figures.is_empty()
        {
            layout.drawing = Some(sheet);
        }
        (layout, Some(overlay))
    } else {
        let layout = layout::analyze(&text);
        // A drawing page whose labels automatic segmentation dropped (short lines above a
        // large drawing: no sheet or figure label found): read it again in sparse mode
        // and add the words it finds where there were none.
        let unlabelled = !layout.evidence.text_page
            && layout
                .drawing
                .as_ref()
                .is_none_or(|d| d.label.is_none() && d.figures.is_empty());
        match unlabelled
            .then(|| engines.recognize_sparse(lang, &image, DPI))
            .transpose()?
            .flatten()
        {
            Some(mut sparse) => {
                fixups::ocr(&mut sparse);
                // A sheet that is mostly a halftone photograph (PLAN 33): its dots break the
                // labels; a smoothed copy reads them (CA 3 113 686 A1 Figure 3A: `24`).
                if layout.drawing.is_some() && halftone(&image) {
                    let smooth = image::imageops::blur(&image, 2.0);
                    if let Some(mut more) = engines.recognize_sparse(lang, &smooth, DPI)? {
                        fixups::ocr(&mut more);
                        sparse = ocr::merge_new_words(&sparse, &more);
                    }
                }
                let merged = ocr::merge_new_words(&text, &sparse);
                let again = layout::analyze(&merged);
                // A figure label found: noise can pass for a sheet label (`151/151` from two
                // reference numerals on a KR sheet).
                let labelled = again
                    .drawing
                    .as_ref()
                    .is_some_and(|d| !d.figures.is_empty());
                if labelled {
                    text = merged;
                    (again, None)
                } else if layout.drawing.is_some() {
                    // No figure label (printed white on a photograph): the sheet's reference
                    // numerals alone, which cannot make a sheet label (PLAN 33: CA 3 113 686
                    // A1 Figure 3A, `10`, `42`, `56` lost).
                    let numerals = numerals_only(&sparse);
                    let merged = ocr::merge_new_words(&text, &numerals);
                    let again = layout::analyze(&merged);
                    if again.drawing.is_some()
                        && again.drawing.as_ref().and_then(|d| d.label)
                            == layout.drawing.as_ref().and_then(|d| d.label)
                    {
                        text = merged;
                        (again, None)
                    } else {
                        (layout, None)
                    }
                } else {
                    (layout, None)
                }
            }
            None => (layout, None),
        }
    };
    // Paragraphs OCR joined, a claim's features most of all (PLAN 55).
    if kind == PageKind::Scan && layout.evidence.text_page {
        layout::paragraphs::split_at_spaces(&mut layout.body);
    }
    // A turned sheet keeps the label read upright: printed upright in the header, it is read
    // sideways in the turned image (`3/8` read `2/308`: EP 24727998's clean copy, sheet 3).
    if let (Some(label), Some(d)) = (upright_label, layout.drawing.as_mut()) {
        d.label = Some(label);
    }
    // A file wrapper's drawings document: every page is a drawing sheet, however much text
    // its diagrams carry (owner, EP 25927573: a landscape block diagram, two flowcharts of
    // full sentences).
    if layout.drawing.is_none()
        && kind::drawings_document(plan.path.file_name().and_then(|n| n.to_str()).unwrap_or(""))
    {
        let lines: Vec<ocr::Line> = text
            .paragraphs
            .iter()
            .flat_map(|p| p.lines.iter().cloned())
            .collect();
        layout.drawing = Some(patent::drawings::sheet_anyway(&lines));
        layout.evidence.text_page = false;
    }
    // A table on a scanned page: its ruling lines read from the image, its cells filled
    // with the OCR's words (PLAN 15). Where a table caption is (`Table 3`), ruled and open
    // tables; on other text pages only full grids that look like tables, filled cells on a
    // page with prose (PLAN 15 item 5: a table continued from the page before has no
    // caption; `tables::plausible`), not on drawing sheets or office forms, whose boxes are
    // no tables.
    {
        let lines: Vec<&ocr::Line> = layout.body.iter().flat_map(|b| &b.lines).collect();
        let captioned = tables::captioned(&lines);
        if captioned || (layout.drawing.is_none() && page_form(&text).is_none()) {
            let rules = content::rules::from_image(&image, DPI);
            let mut found = tables::detect(&rules, &lines);
            if captioned {
                found.extend(tables::detect_open(&rules, &lines, &found));
                let blocks: Vec<&[ocr::Line]> = layout.body.iter().map(|b| &b.lines[..]).collect();
                found.extend(tables::detect_unruled(&blocks, &found));
            } else {
                found.retain(|t| tables::plausible(t, &lines));
            }
            for t in &mut found {
                t.from_image = true;
            }
            layout.tables = found;
        }
        // A table without rules or caption (PLAN 25 a: an EPO communication's summary of
        // requirements), as on born-digital pages: a block that is a grid. Office forms too:
        // their boxes are rules, and no rule is looked at here.
        if !captioned && layout.drawing.is_none() {
            let blocks: Vec<&[ocr::Line]> = layout.body.iter().map(|b| &b.lines[..]).collect();
            let mut found = tables::detect_unruled(&blocks, &layout.tables);
            // A grid that reads as a table (`tables::plausible_scanned_grid`), read with
            // confidence (a mean of 70 or more, by characters): a page of garbage OCR made
            // of a photograph or a chart falls into columns too (CA 3 113 686 A1).
            found.retain(|t| {
                if !tables::plausible_scanned_grid(t) {
                    return false;
                }
                let (mut sum, mut n) = (0.0f32, 0usize);
                for w in lines
                    .iter()
                    .filter(|l| tables::holds(t, l))
                    .flat_map(|l| &l.words)
                {
                    let c = w.text.chars().count();
                    sum += w.style.conf.unwrap_or(0.0) * c as f32;
                    n += c;
                }
                n > 0 && sum >= 70.0 * n as f32
            });
            for t in &mut found {
                t.from_image = true;
            }
            layout.tables.extend(found);
        }
    }
    // Chemical structures on a scanned text page of a patent (PLAN 12, ADR-0163): found by
    // their closed rings, marked in the text in place of the garbage OCR makes of bonds and
    // atom labels. Not inside a table (a table of compounds keeps its cells), not on drawing
    // sheets or office forms.
    if plan.kind.patent() && layout.drawing.is_none() && page_form(&text).is_none() {
        let inside = |s: &content::chem::Structure, t: &content::tables::Table| {
            let (cx, cy) = ((s.bbox[0] + s.bbox[2]) / 2.0, (s.bbox[1] + s.bbox[3]) / 2.0);
            cx >= t.bbox[0] && cx <= t.bbox[2] && cy >= t.bbox[1] && cy <= t.bbox[3]
        };
        layout.structures = content::chem::find(&image, &text)
            .into_iter()
            .filter(|s| !layout.tables.iter().any(|t| inside(s, t)))
            .collect();
        // A compound's label under it read again when OCR dropped its letter (`f(1)`).
        let mut clipped = Vec::new();
        for (bi, b) in layout.body.iter().enumerate() {
            for (li, l) in b.lines.iter().enumerate() {
                for (wi, w) in l.words.iter().enumerate() {
                    if let Some(r) = content::chem::clipped_label(&layout.structures, w) {
                        clipped.push(((bi, li, wi), r));
                    }
                }
            }
        }
        for ((bi, li, wi), r) in clipped {
            let [x0, y0] = [r[0], r[1]].map(|v| v.max(0.0) as u32);
            let x1 = (r[2].max(0.0) as u32).min(image.width());
            let y1 = (r[3].max(0.0) as u32).min(image.height());
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            // On white, a word's height around it: Tesseract misreads a tight crop.
            let m = y1 - y0;
            let mut crop = image::GrayImage::from_pixel(x1 - x0 + 2 * m, 3 * m, image::Luma([255]));
            image::imageops::replace(
                &mut crop,
                &image::imageops::crop_imm(&image, x0, y0, x1 - x0, y1 - y0).to_image(),
                m as i64,
                m as i64,
            );
            // As it is and twice the size (Tesseract reads `f(1)` as `(1)`, `f()`, `fd)`).
            let big = image::imageops::resize(
                &crop,
                2 * crop.width(),
                2 * crop.height(),
                image::imageops::FilterType::Triangle,
            );
            let letter = [(&crop, DPI), (&big, 2 * DPI)]
                .into_iter()
                .find_map(|(m, dpi)| {
                    let t = engines.recognize_block(Lang::Eng, m, dpi).ok().flatten()?;
                    let reread: String = t
                        .paragraphs
                        .iter()
                        .flat_map(|p| &p.lines)
                        .map(|l| l.text())
                        .collect();
                    content::chem::letter(&reread)
                });
            if let Some(l) = letter {
                let w = &mut layout.body[bi].lines[li].words[wi];
                w.text = format!("{l}{}", w.text);
            }
        }
        // Each read as SMILES (`--smiles`, ADR-0170), from its box on the page.
        if plan.smiles {
            for s in &mut layout.structures {
                let [x0, y0, x1, y1] = s.bbox.map(|v| v.max(0.0) as u32);
                let (x1, y1) = (x1.min(image.width()), y1.min(image.height()));
                if x1 > x0 && y1 > y0 {
                    let crop = image::imageops::crop_imm(&image, x0, y0, x1 - x0, y1 - y0);
                    s.smiles = content::smiles::read(&engines.models, &crop.to_image());
                }
            }
        }
    }
    // Lone display formulas read as LaTeX (`--latex`, PLAN 41): not on drawing sheets or in
    // office documents, whose `=` lines are no formulas (`txt` marks none there).
    if plan.latex && plan.kind != kind::Kind::Office && layout.drawing.is_none() {
        let blocks: Vec<&[ocr::Line]> = layout.body.iter().map(|b| &b.lines[..]).collect();
        layout.formulas = content::latex::page(&engines.models, &image, &blocks);
    }
    layout.evidence.dithered = dithered;
    // The form number, also printed sideways in a margin (`EPO FORM P0459` up the left edge
    // of a search report's annex): the margins read turned, in office documents and those of
    // unknown kind only (two small OCR calls a page).
    layout.evidence.form = page_form(&text).or_else(|| {
        matches!(plan.kind, kind::Kind::Office | kind::Kind::Unknown)
            .then(|| margin_form(engines, &image))
            .flatten()
    });
    layout.evidence.low_confidence = low_confidence;
    layout.evidence.reread = reread;
    layout.evidence.rotated = rotated;
    layout.evidence.hrules = raster::image_rules(&image);
    // Drawing sheets are patent matters (ADR-0041); flowcharts can be in NPL too, where
    // only an obvious one counts (ADR-0042, ADR-0056).
    if !plan.kind.patent() {
        layout.drawing = None;
    }
    // Not on a halftone photograph (PLAN 33): its labels and dots passed for boxes and
    // arrows once its numerals were read (WO 2016/001908 sheet 3/7).
    if plan.mermaid && !(layout.drawing.is_some() && halftone(&image)) {
        let figure_labels = own_labels.len();
        let with_labels;
        let chart_text = if own_labels.is_empty() {
            &text
        } else {
            let mut t = text.clone();
            t.paragraphs.push(ocr::Paragraph {
                lines: vec![ocr::Line { words: own_labels }],
            });
            with_labels = t;
            &with_labels
        };
        // JP drawing sheets (figures shrunk to a quarter page, under the PDF's own labels):
        // the page also rendered at twice the resolution for reading its figures.
        let hires = if kind == PageKind::Overlay
            && !lang.is_latin()
            && figure_labels >= 2
            && !flowchart::off("hires")
        {
            Some(render.scan_image_at(path, index, 2 * DPI)?)
        } else {
            None
        };
        layout.flowcharts = flowchart_on(
            plan,
            index,
            &layout,
            &image,
            chart_text,
            128,
            engines,
            lang,
            hires.as_ref(),
        )?
        .into_iter()
        .collect();
    }
    let normalized = normalized.map(|image| {
        Box::new(Normalized {
            image,
            size: sheet.pt,
        })
    });
    Ok(Page::Ocr(layout, lang, overlay, normalized))
}

/// Runs of words that may be CJK read by Tesseract's Latin model (`repair::cjk_quotes`), each
/// read again from its strip of the page by PaddleOCR's PP-OCRv6 recogniser in one batch; a
/// reading that is mostly CJK and sure replaces the run. Returns the runs replaced; without
/// PaddleOCR's models the page stays as it is.
fn cjk_quotes(engines: &mut Engines, image: &image::GrayImage, text: &mut PageText) -> usize {
    use repair::cjk_quotes;
    let mut at: Vec<(usize, usize, usize, usize)> = Vec::new();
    let mut crops: Vec<image::GrayImage> = Vec::new();
    for (pi, p) in text.paragraphs.iter().enumerate() {
        // The line before ended in a run: a quote may run on.
        let mut continued = false;
        for (li, line) in p.lines.iter().enumerate() {
            let words: Vec<(&str, Option<f32>)> = line
                .words
                .iter()
                .map(|w| (w.text.as_str(), w.style.conf))
                .collect();
            let found = cjk_quotes::runs(&words, continued);
            continued = found.last().is_some_and(|&(_, b)| b == words.len());
            for (a, b) in found {
                let (x0, y0, x1, y1) = line.words[a..b]
                    .iter()
                    .fold((f32::MAX, f32::MAX, 0f32, 0f32), |r, w| {
                        (r.0.min(w.x0), r.1.min(w.y0), r.2.max(w.x1), r.3.max(w.y1))
                    });
                let pad = ((y1 - y0) * 0.3).max(4.0);
                let x = (x0 - pad).max(0.0) as u32;
                let y = (y0 - pad).max(0.0) as u32;
                let w = ((x1 + pad) as u32).min(image.width()).saturating_sub(x);
                let h = ((y1 + pad) as u32).min(image.height()).saturating_sub(y);
                if w < 10 || h < 6 {
                    continue;
                }
                at.push((pi, li, a, b));
                crops.push(image::imageops::crop_imm(image, x, y, w, h).to_image());
            }
        }
    }
    if crops.is_empty() {
        return 0;
    }
    let Ok(read) = engines.read_lines_scored(&crops, true) else {
        return 0;
    };
    let debug = std::env::var_os("OKRA_DEBUG_CJK").is_some();
    let mut changed = 0;
    // From the end of each line, so that earlier runs keep their word indices.
    let mut runs: Vec<_> = at.into_iter().zip(read).collect();
    runs.sort_by_key(|((pi, li, a, _), _)| std::cmp::Reverse((*pi, *li, *a)));
    for ((pi, li, a, b), (reading, score)) in runs {
        let line = &mut text.paragraphs[pi].lines[li];
        let ok = cjk_quotes::accept(&reading, score);
        if debug {
            let old: Vec<&str> = line.words[a..b].iter().map(|w| w.text.as_str()).collect();
            eprintln!(
                "cjk {} {score:.2}: {} | {reading}",
                if ok { "yes" } else { "no " },
                old.join(" ")
            );
        }
        if !ok {
            continue;
        }
        let (x0, y0, x1, y1) = line.words[a..b]
            .iter()
            .fold((f32::MAX, f32::MAX, 0f32, 0f32), |r, w| {
                (r.0.min(w.x0), r.1.min(w.y0), r.2.max(w.x1), r.3.max(w.y1))
            });
        let style = ocr::Style {
            conf: None,
            ..line.words[a].style
        };
        let parts: Vec<&str> = reading.split_whitespace().collect();
        let total: usize = parts.iter().map(|t| t.chars().count() + 1).sum();
        let mut x = x0;
        let new: Vec<ocr::Word> = parts
            .iter()
            .map(|t| {
                let share = (x1 - x0) * (t.chars().count() + 1) as f32 / total as f32;
                let word = ocr::Word {
                    text: (*t).to_string(),
                    x0: x,
                    y0,
                    x1: x + share,
                    y1,
                    style,
                };
                x += share;
                word
            })
            .collect();
        line.words.splice(a..b, new);
        changed += 1;
    }
    changed
}

/// The non-prose lines of a page (`repair::spots::spot_line`) read again by PaddleOCR and
/// merged with Tesseract's words (`repair::spots::merge`). Returns the lines changed; without
/// PaddleOCR's models the page stays as it is.
fn paddle_spots(
    engines: &mut Engines,
    image: &image::GrayImage,
    text: &mut PageText,
    preset: Preset,
) -> usize {
    use repair::spots;
    // The spot lines and their crops, read in one batch.
    let mut at: Vec<(usize, usize)> = Vec::new();
    let mut crops: Vec<image::GrayImage> = Vec::new();
    for (pi, p) in text.paragraphs.iter().enumerate() {
        for (li, line) in p.lines.iter().enumerate() {
            if !spots::spot_line(line.words.iter().map(|w| w.text.as_str())) {
                continue;
            }
            let (x0, y0, x1, y1) = line
                .words
                .iter()
                .fold((f32::MAX, f32::MAX, 0f32, 0f32), |b, w| {
                    (b.0.min(w.x0), b.1.min(w.y0), b.2.max(w.x1), b.3.max(w.y1))
                });
            let pad = ((y1 - y0) * 0.3).max(4.0);
            let x = (x0 - 2.0 * pad).max(0.0) as u32;
            let y = (y0 - pad).max(0.0) as u32;
            let w = ((x1 + 2.0 * pad) as u32)
                .min(image.width())
                .saturating_sub(x);
            let h = ((y1 + pad) as u32).min(image.height()).saturating_sub(y);
            if w < 10 || h < 6 {
                continue;
            }
            at.push((pi, li));
            crops.push(image::imageops::crop_imm(image, x, y, w, h).to_image());
        }
    }
    let Ok(read) = engines.read_lines(&crops, preset == Preset::Accurate) else {
        return 0;
    };
    let mut changed = 0;
    for ((pi, li), paddle) in at.into_iter().zip(read) {
        let line = &mut text.paragraphs[pi].lines[li];
        let paddle: Vec<String> = paddle.split_whitespace().map(str::to_string).collect();
        let tess: Vec<String> = line.words.iter().map(|w| w.text.clone()).collect();
        let Some(merged) = spots::merge(&tess, &paddle) else {
            if std::env::var_os("OKRA_DEBUG_SPOTS").is_some() {
                let why: Vec<&String> = tess.iter().filter(|t| spots::symbol_token(t)).collect();
                eprintln!("spot unchanged: {why:?}");
            }
            continue;
        };
        if std::env::var_os("OKRA_DEBUG_SPOTS").is_some() {
            eprintln!("spot: {} | {}", tess.join(" "), merged.join(" "));
        }
        if merged.len() == line.words.len() {
            for (word, t) in line.words.iter_mut().zip(merged) {
                word.text = t;
            }
        } else {
            // Another word count: the line's box shared out by the words' lengths.
            let (x0, y0, x1, y1) = line
                .words
                .iter()
                .fold((f32::MAX, f32::MAX, 0f32, 0f32), |b, w| {
                    (b.0.min(w.x0), b.1.min(w.y0), b.2.max(w.x1), b.3.max(w.y1))
                });
            let total: usize = merged.iter().map(|t| t.chars().count() + 1).sum();
            let style = line.words[0].style;
            let mut x = x0;
            line.words = merged
                .into_iter()
                .map(|t| {
                    let share = (x1 - x0) * (t.chars().count() + 1) as f32 / total as f32;
                    let word = ocr::Word {
                        text: t,
                        x0: x,
                        y0,
                        x1: x + share,
                        y1,
                        style,
                    };
                    x += share;
                    word
                })
                .collect();
        }
        changed += 1;
    }
    changed
}

/// Paragraphs of a Latin page written in another Latin language (`lang::foreign_language`),
/// each read again from its own area with that language's model; the new reading replaces
/// the paragraph when it reads as that language too. Returns the paragraphs replaced.
fn foreign_paragraphs(
    engines: &mut Engines,
    lang: Lang,
    image: &image::GrayImage,
    text: &mut PageText,
) -> Result<usize> {
    if !lang.is_latin() {
        return Ok(0);
    }
    let mut replaced = 0;
    for para in text.paragraphs.iter_mut() {
        let plain: String = para
            .lines
            .iter()
            .map(|l| l.text())
            .collect::<Vec<_>>()
            .join(" ");
        let Some(other) = lang::foreign_language(lang, &plain) else {
            continue;
        };
        let words = para.lines.iter().flat_map(|l| &l.words);
        let (x0, y0, x1, y1) = words.fold((f32::MAX, f32::MAX, 0f32, 0f32), |b, w| {
            (b.0.min(w.x0), b.1.min(w.y0), b.2.max(w.x1), b.3.max(w.y1))
        });
        let m = 6.0;
        let x = (x0 - m).max(0.0) as u32;
        let y = (y0 - m).max(0.0) as u32;
        let w = ((x1 + m) as u32).min(image.width()).saturating_sub(x);
        let h = ((y1 + m) as u32).min(image.height()).saturating_sub(y);
        if w < 20 || h < 10 {
            continue;
        }
        let crop = image::imageops::crop_imm(image, x, y, w, h).to_image();
        let mut again = engines.recognize(other, &crop, DPI)?;
        fixups::ocr(&mut again);
        let mut lines: Vec<ocr::Line> = Vec::new();
        for p in again.paragraphs {
            for mut l in p.lines {
                for wd in &mut l.words {
                    wd.x0 += x as f32;
                    wd.x1 += x as f32;
                    wd.y0 += y as f32;
                    wd.y1 += y as f32;
                }
                lines.push(l);
            }
        }
        let new_plain: String = lines.iter().map(|l| l.text()).collect::<Vec<_>>().join(" ");
        let agrees = lang::foreign_language(lang, &new_plain) == Some(other);
        if std::env::var_os("OKRA_DEBUG_LANG").is_some() {
            eprintln!(
                "foreign paragraph ({:?} on a {:?} page, {}): {} | {}",
                other,
                lang,
                if agrees { "kept" } else { "dropped" },
                plain.chars().take(80).collect::<String>(),
                new_plain.chars().take(80).collect::<String>()
            );
        }
        if agrees && !lines.is_empty() {
            para.lines = lines;
            replaced += 1;
        }
    }
    Ok(replaced)
}

/// The labels in the strip left of a text page's body (claim numbers, paragraph numbers),
/// read in sparse mode; `None` for non-Latin pages, pages without a body, or a strip too
/// narrow to hold a number.
/// Puts back the subscripts of formula words OCR garbled: each lowered small glyph of a
/// candidate word read alone as a digit (`repair::subscripts`); on chemistry pages also
/// the subscripts and superscripts of R-group labels (`Rs` → `R₅`, `R%` → `R⁵`,
/// `repair::superscripts`). Returns the words changed.
fn formula_subscripts(
    engines: &mut Engines,
    lang: Lang,
    image: &image::GrayImage,
    text: &mut PageText,
) -> Result<usize> {
    use repair::{subscripts, superscripts};
    if !lang.is_latin() {
        return Ok(0);
    }
    let chemistry = superscripts::chemistry_page(
        text.paragraphs
            .iter()
            .flat_map(|p| &p.lines)
            .flat_map(|l| &l.words)
            .map(|w| w.text.as_str()),
    );
    let mut changed = 0;
    for word in text
        .paragraphs
        .iter_mut()
        .flat_map(|p| &mut p.lines)
        .flat_map(|l| &mut l.words)
    {
        let sub =
            subscripts::candidate(&word.text) || (chemistry && subscripts::group_label(&word.text));
        let sup = chemistry && superscripts::candidate(&word.text);
        if !sub && !sup {
            continue;
        }
        let (x, y) = (word.x0.max(0.0) as u32, word.y0.max(0.0) as u32);
        if x >= image.width() || y >= image.height() {
            continue;
        }
        let w = ((word.x1 - word.x0) as u32 + 1).min(image.width() - x);
        let h = ((word.y1 - word.y0) as u32 + 1).min(image.height() - y);
        let crop = image::imageops::crop_imm(image, x, y, w, h).to_image();
        let mut fixed = None;
        if sub {
            let numbers = read_numbers(engines, lang, &crop, subscripts::lowered_groups(&crop))?;
            fixed = subscripts::rewrite(&word.text, &numbers);
        }
        if fixed.is_none() && sup {
            let numbers = read_numbers(engines, lang, &crop, superscripts::raised_groups(&crop))?;
            fixed = superscripts::rewrite(&word.text, &numbers);
        }
        if let Some(fixed) = fixed {
            word.text = fixed;
            changed += 1;
        }
    }
    Ok(changed)
}

/// A page of a sequence listing (`content::sequences`, PLAN 38) read again line by line:
/// its printed lines found from the ink, each read as one line, nucleotide lines again in
/// their alphabet (`gtttttgtce` → `gtttttgtcc`), amino-acid lines in the codes' letters
/// and each word set to its code (`G?y` → `Gly`; one that is none, under a codon, to the
/// codon's amino acid), lines of position numbers in digits. Tesseract's own layout splits
/// the groups of ten into columns and runs a codon line into the amino acids under it.
/// Whether the page was one.
fn sequence_page(
    engines: &mut Engines,
    lang: Lang,
    image: &image::GrayImage,
    text: &mut PageText,
) -> Result<bool> {
    use crate::pipeline::content::sequences::{self, AMINO, NUCLEOTIDES};
    let lines: Vec<ocr::Line> = text
        .paragraphs
        .iter()
        .flat_map(|p| p.lines.iter().cloned())
        .collect();
    // Where the claims begin on the listing's last page: only the rows above are read again,
    // the lines below kept as the page's OCR read them (laid out as text).
    let cut = sequences::claims_cut(&lines);
    if cut.is_none() && !sequences::listing_page(&lines) {
        return Ok(false);
    }
    let below = |l: &ocr::Line| {
        let n = l.words.len().max(1) as f32;
        cut.is_some_and(|c| l.words.iter().map(|w| (w.y0 + w.y1) / 2.0).sum::<f32>() / n >= c)
    };
    // Residues and numbers are Latin in any document: a CJK page's rows are read again in
    // English (its tags keep the page's own reading, below).
    let lang = if lang.is_latin() { lang } else { Lang::Eng };
    // Columns of a vertical rule left out (an ST.26 printout is a ruled table): with them
    // every pixel row has ink, and the page is one band.
    let (w, h) = image.dimensions();
    let rule: Vec<bool> = (0..w)
        .map(|x| (0..h).filter(|&y| image.get_pixel(x, y).0[0] < 128).count() * 3 > h as usize)
        .collect();
    // Rows of a horizontal rule too; both whitened in the image the rows are read from, or
    // OCR reads them as `|` and `—` among the residues.
    let across: Vec<bool> = (0..h)
        .map(|y| (0..w).filter(|&x| image.get_pixel(x, y).0[0] < 128).count() * 5 > w as usize * 4)
        .collect();
    let mut clean = image.clone();
    for (x, y, p) in clean.enumerate_pixels_mut() {
        if rule[x as usize] || across[y as usize] {
            p.0[0] = 255;
        }
    }
    let image = &clean;
    let profile: Vec<u32> = (0..h)
        .map(|y| match cut {
            Some(c) if y as f32 >= c - 2.0 => 0,
            _ => (0..w).filter(|&x| image.get_pixel(x, y).0[0] < 128).count() as u32,
        })
        .collect();
    let codes: String = {
        let mut c: Vec<char> = AMINO.iter().flat_map(|a| a.chars()).collect();
        c.sort();
        c.dedup();
        c.into_iter().collect::<String>() + " "
    };
    let mut out = Vec::new();
    let mut codons: Option<Vec<String>> = None;
    let mut last_number: Option<usize> = None;
    // The length the last heading gave (`<211> 21`, `(A) LENGTH: 21 base pairs`).
    let mut length: Option<usize> = None;
    // The row before was one of amino acids (its numbers follow).
    let mut after_amino = false;
    for (top, bottom) in sequences::bands(&profile) {
        let pad = 4;
        let y = top.saturating_sub(pad) as u32;
        let h = ((bottom + pad) as u32).min(image.height()) - y;
        let crop = image::imageops::crop_imm(image, 0, y, image.width(), h).to_image();
        // The band (or its part left of `x1`) read as one line.
        // `x1 == 0`: the cells `spaced` holds instead, read as they are.
        let spaced: std::cell::RefCell<Option<image::GrayImage>> = Default::default();
        let mut read = |alphabet: &str, x0: u32, x1: u32| -> Result<Vec<ocr::Word>> {
            if x1 == 0 {
                let Some(cells) = spaced.borrow_mut().take() else {
                    return Ok(Vec::new());
                };
                return Ok(engines
                    .line_in(lang, &cells, DPI, alphabet)?
                    .unwrap_or_default());
            }
            let part =
                image::imageops::crop_imm(&crop, x0, 0, x1.saturating_sub(x0).max(1), h).to_image();
            let mut words = engines
                .line_in(lang, &part, DPI, alphabet)?
                .unwrap_or_default();
            for w in &mut words {
                w.x0 += x0 as f32;
                w.x1 += x0 as f32;
                w.y0 += y as f32;
                w.y1 += y as f32;
            }
            Ok(words)
        };
        let width = image.width();
        let plain = read("", 0, width)?;
        // Older listings print nucleotides in capitals (`ATG TGC`): read and checked as lower
        // case, written as printed.
        let lowered = sequences::lowered(&plain);
        let capitals = !sequences::nucleotide_row(&plain)
            && sequences::nucleotide_row(&lowered)
            && sequences::capitals(sequences::residue_words(&plain));
        let words = if capitals || sequences::nucleotide_row(&plain) {
            let printed = &plain;
            let plain = if capitals { &lowered } else { &plain };
            // In capitals, with the ambiguity codes the row was read with (`CAYACYAARG`:
            // older listings and primers print them).
            let alphabet = if capitals {
                let mut a = NUCLEOTIDES.to_ascii_uppercase();
                for c in "RYKMSWBDHV".chars() {
                    if printed.iter().any(|w| w.text.contains(c)) {
                        a.push(c);
                    }
                }
                a + " "
            } else {
                format!("{NUCLEOTIDES} ")
            };
            let mut read = |x0: u32, x1: u32| -> Result<Vec<ocr::Word>> {
                let mut words = read(&alphabet, x0, x1)?;
                for w in &mut words {
                    w.text.make_ascii_lowercase();
                }
                Ok(words)
            };
            // The residues in their alphabet, left of the position number (OCR takes a `g`
            // for a `9` where digits are allowed); a group of the wrong length read alone.
            let n = sequences::residue_words(plain).len();
            // From the first group (after a label, `3-3-5 Residues`, and a table's rules).
            let first = sequences::label_words(&plain[..n]).min(n.saturating_sub(1));
            // Without a label from the page's edge: a group's box may be short of its letters.
            let start = match first {
                0 => 0,
                _ => plain
                    .get(first)
                    .map_or(0, |w| (w.x0 as u32).saturating_sub(4)),
            };
            let end = plain
                .get(n)
                .map_or(width, |w| (w.x0 as u32).saturating_sub(4));
            let mut again = read(start, end)?;
            let g = sequences::group_size(&plain[first..n]);
            // The position numbers say how many letters the row has: when they make it full,
            // its last group is whole too.
            let number: Option<usize> = plain.get(n).and_then(|w| w.text.parse().ok());
            let full = number
                .zip(last_number)
                .is_some_and(|(b, a)| b.checked_sub(a) == Some(again.len() * g));
            last_number = number.or(last_number);
            // A short sequence of the older form has no position number: its heading's length
            // (`LÄNGE: 21 Basenpaare`) says how long its one row is.
            let k = again.len();
            let whole = match (number, length) {
                (None, Some(len)) if k > 0 && (k - 1) * g < len && len <= k * g => Some(len),
                _ => None,
            };
            // The letters' pitch where the row is set in fixed-width letters: group starts
            // a group and a space apart (`a t g g t g t c a t   c c g c …`).
            let starts: Vec<f32> = again.iter().map(|w| w.x0).collect();
            let pitch = sequences::pitch(&starts, g);
            for (i, group) in again.iter_mut().enumerate() {
                let size = if i + 1 < k || full {
                    Some(g)
                } else {
                    whole.map(|len| len - (k - 1) * g)
                };
                if let Some(size) = size
                    && group.text.len() != size
                {
                    let (x0, x1) = (group.x0 as u32, group.x1 as u32);
                    if let [alone] = &read(x0.saturating_sub(6), x1 + 6)?[..]
                        && alone.text.len() == size
                    {
                        group.text = alone.text.clone();
                    } else if let Some(p) = pitch
                        && group.text.len() < size
                    {
                        // Letters set wide (OCR runs two alike into one: `cc` → `c`): the
                        // group cut into its letters' cells, set apart, read again.
                        *spaced.borrow_mut() =
                            Some(sequences::spaced_cells(&crop, group.x0, p, size));
                        let letters: String = read(0, 0)?
                            .iter()
                            .flat_map(|w| w.text.chars())
                            .collect::<String>()
                            .to_ascii_lowercase();
                        if letters.len() == size {
                            group.text = letters;
                        }
                    }
                }
            }
            let groups: Vec<String> = again.iter().map(|w| w.text.clone()).collect();
            let ok = !groups.is_empty()
                && (sequences::fits(&groups, g, whole)
                    || (whole.is_none() && again.len() == n - first));
            let mut words = printed[..first].to_vec();
            words.extend(if ok { again } else { plain[first..n].to_vec() });
            codons = (g == 3).then(|| words[first..].iter().map(|w| w.text.clone()).collect());
            if capitals {
                for w in &mut words[first..] {
                    w.text.make_ascii_uppercase();
                }
            }
            words.extend(plain[n..].iter().cloned());
            words
        } else if sequences::protein_row(&plain) {
            // One-letter codes (ST.26): read again in their alphabet between the row's label
            // (`3-1-5 Residues`) and its position number, a group of the wrong length alone.
            let n = sequences::residue_words(&plain).len();
            let first = sequences::label_words(&plain[..n]).min(n.saturating_sub(1));
            let k = n - first;
            let number: Option<usize> = plain.get(n).and_then(|w| w.text.parse().ok());
            // As many letters as the numbers say: from the row before, or the first row's own.
            let expected = number.and_then(|b| {
                let since = last_number.and_then(|a| b.checked_sub(a));
                [since, Some(b)]
                    .into_iter()
                    .flatten()
                    .find(|&len| k > 0 && (k - 1) * 10 < len && len <= k * 10)
            });
            last_number = number.or(last_number);
            let x0 = (plain[first].x0 as u32).saturating_sub(4);
            let end = plain
                .get(n)
                .map_or(width, |w| (w.x0 as u32).saturating_sub(4));
            // Without the rare `O` and `U` (pyrrolysine, selenocysteine): OCR's `Q` read as `O`.
            let alphabet: String = sequences::PROTEIN
                .chars()
                .filter(|c| !"OU".contains(*c))
                .chain([' '])
                .collect();
            let mut again = read(&alphabet, x0, end)?;
            if again.len() == k {
                for (i, group) in again.iter_mut().enumerate() {
                    let size = if i + 1 < k {
                        Some(10)
                    } else {
                        expected.map(|len| len - (k - 1) * 10)
                    };
                    if let Some(size) = size
                        && group.text.len() != size
                    {
                        let (a, b) = (group.x0 as u32, group.x1 as u32);
                        if let [alone] = &read(&alphabet, a.saturating_sub(6), b + 6)?[..]
                            && alone.text.len() == size
                        {
                            group.text = alone.text.clone();
                        }
                    }
                }
            }
            let letters: usize = again.iter().map(|w| w.text.len()).sum();
            let ok = again.len() == k
                && again[..k.saturating_sub(1)]
                    .iter()
                    .all(|w| w.text.len() == 10)
                && expected.is_none_or(|len| letters == len);
            let mut words = plain[..first].to_vec();
            words.extend(if ok { again } else { plain[first..n].to_vec() });
            words.extend(plain[n..].iter().cloned());
            words
        } else if sequences::amino_row(&plain) {
            let again = read(&codes, 0, width)?;
            // The read in the codes' letters if it found as many words, or as many as the
            // codons above.
            // More words than codons above: those that stand for no code go.
            let again: Vec<ocr::Word> = match &codons {
                Some(c) if again.len() > c.len() => again
                    .into_iter()
                    .filter(|w| sequences::amino(&w.text).is_some())
                    .collect(),
                _ => again,
            };
            let mut words = match &codons {
                Some(c) if again.len() == c.len() => again,
                Some(c) if plain.len() == c.len() => plain,
                _ if again.len() >= plain.len() => again,
                _ => plain,
            };
            for (k, w) in words.iter_mut().enumerate() {
                let code = sequences::amino(&w.text).or_else(|| {
                    codons
                        .as_ref()
                        .and_then(|c| sequences::translate(c.get(k)?))
                });
                if let Some(code) = code {
                    w.text = code.to_string();
                }
            }
            codons = None;
            words
        } else if sequences::number_row(&plain) {
            let again = read("0123456789 ", 0, width)?;
            let mut numbers: Vec<ocr::Word> = again
                .into_iter()
                .filter(|w| !w.text.is_empty() && w.text.chars().all(|c| c.is_ascii_digit()))
                .collect();
            // Under amino acids, evenly spaced (none lost): they run in fives.
            let gaps: Vec<f32> = numbers.windows(2).map(|p| p[1].x0 - p[0].x0).collect();
            let even = gaps.iter().copied().fold(f32::MAX, f32::min) * 1.5
                >= gaps.iter().copied().fold(0.0, f32::max);
            if after_amino && even && numbers.len() >= 2 {
                let values: Vec<usize> =
                    numbers.iter().filter_map(|w| w.text.parse().ok()).collect();
                if values.len() == numbers.len()
                    && let Some(fixed) = sequences::protein_numbers(&values)
                {
                    for (w, v) in numbers.iter_mut().zip(fixed) {
                        w.text = v.to_string();
                    }
                }
            }
            numbers
        } else {
            // Any other row (tags, headings) as the page's OCR read it: its running header
            // read right (removed later), a band of specks or a stamp no line (TW 202014437 A
            // p. 90).
            let mut ocr: Vec<ocr::Word> = lines
                .iter()
                .flat_map(|l| &l.words)
                .filter(|w| (top..=bottom).contains(&(((w.y0 + w.y1) / 2.0) as usize)))
                .cloned()
                .collect();
            ocr.sort_by(|a, b| a.x0.total_cmp(&b.x0));
            let heading = ocr::Line { words: ocr.clone() };
            if let Some(len) = sequences::heading_length(&heading).or_else(|| match &ocr[..] {
                [t, n, ..] if t.text == "<211>" => n.text.parse().ok(),
                _ => None,
            }) {
                length = Some(len);
            }
            ocr
        };
        after_amino = sequences::amino_row(&words);
        if !words.is_empty() {
            out.push(ocr::Line { words });
        }
    }
    let mut paragraphs = vec![ocr::Paragraph { lines: out }];
    paragraphs.extend(text.paragraphs.iter().filter_map(|p| {
        let lines: Vec<ocr::Line> = p.lines.iter().filter(|l| below(l)).cloned().collect();
        (!lines.is_empty()).then_some(ocr::Paragraph { lines })
    }));
    text.paragraphs = paragraphs;
    Ok(true)
}

/// The numbers of a word's small glyph groups, each glyph read alone as a digit at a few
/// enlargements; empty if any glyph is in doubt (the word then stays as OCR read it).
fn read_numbers(
    engines: &mut Engines,
    lang: Lang,
    crop: &image::GrayImage,
    groups: Vec<Vec<repair::subscripts::Glyph>>,
) -> Result<Vec<String>> {
    use repair::subscripts;
    let mut numbers = Vec::new();
    for group in groups {
        let mut number = String::new();
        for glyph in group {
            let mut reads = Vec::new();
            for k in subscripts::SCALES {
                let img = subscripts::glyph_image(crop, glyph, k);
                reads.push(engines.digit(lang, &img, DPI)?);
            }
            match subscripts::accept(&reads) {
                Some(d) => number.push(d),
                None => return Ok(Vec::new()),
            }
        }
        numbers.push(number);
    }
    Ok(numbers)
}

fn margin_labels(
    engines: &mut Engines,
    lang: Lang,
    image: &image::GrayImage,
    text: &PageText,
) -> Result<Option<PageText>> {
    if !lang.is_latin() {
        return Ok(None);
    }
    // The body's left edge: where lines of several words begin.
    let lines = || {
        text.paragraphs
            .iter()
            .flat_map(|p| &p.lines)
            .filter(|l| l.words.len() >= 4)
    };
    let mut starts: Vec<f32> = lines().map(|l| l.words[0].x0).collect();
    let mut heights: Vec<f32> = lines()
        .flat_map(|l| &l.words)
        .map(|w| w.y1 - w.y0)
        .collect();
    if starts.len() < 5 {
        return Ok(None);
    }
    starts.sort_by(f32::total_cmp);
    heights.sort_by(f32::total_cmp);
    let h = heights[heights.len() / 2];
    // The columns' left edges: groups of line starts (a gap of several lines' height between
    // groups), each with enough lines. A two-column page has two: the second column's claim
    // numbers stand in the gutter beside the line numbers, where automatic segmentation drops
    // them too (EP 0 197 648 B1: claims 6–9 and the German claims, owner's review).
    let mut groups: Vec<Vec<f32>> = Vec::new();
    for &x in &starts {
        match groups.last_mut() {
            Some(g) if x - g.last().copied().unwrap_or(x) <= 8.0 * h => g.push(x),
            _ => groups.push(vec![x]),
        }
    }
    let edges: Vec<f32> = groups
        .iter()
        .filter(|g| g.len() >= 5)
        .map(|g| g[g.len() / 10])
        .collect();
    let Some(&first) = edges.first() else {
        return Ok(None);
    };
    let mut paragraphs: Vec<ocr::Paragraph> = Vec::new();
    for (k, &left) in edges.iter().enumerate() {
        // The first column's strip starts at the page edge (a margin of its own needed); a
        // later column's strip takes in the gutter.
        let x0 = if k == 0 {
            if first < 120.0 {
                continue;
            }
            0.0
        } else {
            (left - 8.0 * h).max(edges[k - 1] + h)
        };
        // The strip reaches a few characters past the edge: a claim number at the edge itself
        // (`44.` before indented text) is dropped by automatic segmentation too (EP13817261
        // A2, the last claim of a page). Only tokens starting within a character of the edge
        // count.
        let right = (left + 3.0 * h).min(image.width() as f32);
        if right <= x0 + h {
            continue;
        }
        let strip =
            image::imageops::crop_imm(image, x0 as u32, 0, (right - x0) as u32, image.height())
                .to_image();
        let Some(read) = engines.recognize_block(lang, &strip, DPI)? else {
            continue;
        };
        // The strip's line-number column, if it has one: three or more bare multiples of 5
        // (`10`, `15`) in line. A label there is a line number read with a stop (`30` as
        // `5.` beside a US grant's claim 9: US 12,800,000 B2).
        let mut numbers: Vec<f32> = read
            .paragraphs
            .iter()
            .flat_map(|p| &p.lines)
            .flat_map(|l| &l.words)
            .filter(|w| layout::linenum::value(w).is_some())
            .map(|w| w.x0 + x0)
            .collect();
        numbers.sort_by(f32::total_cmp);
        let column = numbers
            .get(numbers.len() / 2)
            .copied()
            .filter(|&m| numbers.iter().filter(|&&x| (x - m).abs() < h).count() >= 3);
        paragraphs.extend(
            read.paragraphs
                .into_iter()
                .flat_map(|p| p.lines)
                .filter_map(|l| {
                    let words: Vec<ocr::Word> = l
                        .words
                        .into_iter()
                        .map(|mut w| {
                            w.x0 += x0;
                            w.x1 += x0;
                            w
                        })
                        .filter(|w| w.x0 < left + h && (k == 0 || w.x0 > left - 6.0 * h))
                        .map(|mut w| {
                            // `4,`: a claim number's full stop read as a comma.
                            if let Some(n) = w.text.strip_suffix(',')
                                && bare_number(n)
                            {
                                w.text = format!("{n}.");
                            }
                            if matches!(w.text.as_str(), "l." | "I.") {
                                w.text = "1.".into();
                            }
                            w
                        })
                        .filter(|w| margin_label(&w.text) || bare_number(&w.text))
                        .filter(|w| column.is_none_or(|c| (w.x0 - c).abs() >= h))
                        .collect();
                    (!words.is_empty()).then(|| ocr::Paragraph {
                        lines: vec![ocr::Line { words }],
                    })
                }),
        );
    }
    // A bare number (`36`, printed without its full stop) only aligned with labels: the
    // same column holds `35.` and `37.`; gutter line numbers (`5`, `10`) stand apart.
    let label_xs: Vec<f32> = paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .flat_map(|l| &l.words)
        .filter(|w| margin_label(&w.text))
        .map(|w| w.x0)
        .collect();
    let paragraphs: Vec<ocr::Paragraph> = paragraphs
        .into_iter()
        .filter(|p| {
            p.lines
                .iter()
                .flat_map(|l| &l.words)
                .all(|w| margin_label(&w.text) || label_xs.iter().any(|&x| (x - w.x0).abs() < h))
        })
        .collect();
    Ok((!paragraphs.is_empty()).then(|| PageText {
        confidence: None,
        paragraphs,
        ..text.clone()
    }))
}

/// `base` with each label of `extra` put at the front of the text line beside it (to its
/// right, overlapping it by half its height). Alone on its line a label could pass for
/// page furniture (`6.` beside a page's last line went to the footer: EP13817261 HWA), and
/// a label beside no text line is noise (`9.` on a cover page): it is dropped.
fn attach_labels(base: &PageText, extra: &PageText) -> PageText {
    let labels: Vec<&ocr::Word> = extra
        .paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .flat_map(|l| &l.words)
        .collect();
    let overlaps =
        |o: &ocr::Word, w: &ocr::Word| o.x0 < w.x1 && w.x0 < o.x1 && o.y0 < w.y1 && w.y0 < o.y1;
    let mut out = base.clone();
    // A label the first reading got without its punctuation (`44` for `44.`, read as a
    // page number later), or only its punctuation (`.` of `5.`), gives way to the label.
    for p in &mut out.paragraphs {
        for l in &mut p.lines {
            l.words.retain(|o| {
                !labels.iter().any(|w| {
                    let digits = w.text.trim_matches(|c: char| !c.is_ascii_digit());
                    w.text != o.text
                        && (digits == o.text || !o.text.chars().any(char::is_alphanumeric))
                        && overlaps(o, w)
                })
            });
        }
        p.lines.retain(|l| !l.words.is_empty());
    }
    out.paragraphs.retain(|p| !p.lines.is_empty());
    for w in labels {
        if out
            .paragraphs
            .iter()
            .flat_map(|p| &p.lines)
            .flat_map(|l| &l.words)
            .any(|o| overlaps(o, w))
        {
            continue;
        }
        let h = w.y1 - w.y0;
        let beside = out
            .paragraphs
            .iter_mut()
            .flat_map(|q| q.lines.iter_mut())
            .filter(|l| {
                l.words
                    .first()
                    .is_some_and(|f| f.x0 > w.x1 && f.y1.min(w.y1) - f.y0.max(w.y0) >= 0.5 * h)
            })
            .min_by(|a, b| a.words[0].x0.total_cmp(&b.words[0].x0));
        if let Some(l) = beside {
            l.words.insert(0, w.clone());
        }
    }
    out
}

/// A number of 1–3 digits without a leading zero.
fn bare_number(t: &str) -> bool {
    (1..=3).contains(&t.len()) && t.chars().all(|c| c.is_ascii_digit()) && !t.starts_with('0')
}

/// A token that labels the text beside it: `2.`, `l.` (OCR for `1.`), `[2]`, `[0012]`,
/// `【0001】`. Not `(19)`: INID codes on front pages became page numbers.
fn margin_label(t: &str) -> bool {
    let digits = |s: &str, n: std::ops::RangeInclusive<usize>| {
        n.contains(&s.chars().count())
            && s.chars()
                .all(|c| c.is_ascii_digit() || ('０'..='９').contains(&c))
    };
    match t.strip_suffix('.') {
        Some("l" | "I") => return true,
        Some(n) if digits(n, 1..=3) => return true,
        _ => {}
    }
    [('[', ']'), ('【', '】')].iter().any(|&(a, b)| {
        t.strip_prefix(a)
            .and_then(|r| r.strip_suffix(b))
            .is_some_and(|n| digits(n, 1..=5))
    })
}

/// A page that is mostly a halftone photograph: smoothed, at least a quarter of it mid-grey
/// (a line drawing's strokes blur into a few per cent; PLAN 33).
fn halftone(image: &image::GrayImage) -> bool {
    let small = image::imageops::resize(
        image,
        (image.width() / 4).max(1),
        (image.height() / 4).max(1),
        image::imageops::FilterType::Triangle,
    );
    let mid = small
        .pixels()
        .filter(|p| (48..=208).contains(&p.0[0]))
        .count();
    4 * mid >= small.pixels().len()
}

/// A page's reference numerals alone (`10`, `110a`), each a line of its own: two digits
/// or more, read with some confidence (a lone `3` or `4` is mostly a speck or a hatching),
/// on lines of numerals only (not a header's date, `Apr. 11, 2000 Sheet 1 of 11`).
/// The words of `text` read surely as reference numerals: two to four digits, perhaps in
/// brackets, at confidence 90 or more (a halftone's dots read as `7`, `2%` below that).
fn sure_numerals(text: &PageText) -> usize {
    text.paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .flat_map(|l| &l.words)
        .filter(|w| {
            let digits = w.text.trim_matches(['(', ')']);
            (2..=4).contains(&digits.len())
                && digits.chars().all(|c| c.is_ascii_digit())
                && w.style.conf.is_some_and(|c| c >= 90.0)
        })
        .count()
}

fn numerals_only(text: &PageText) -> PageText {
    // A numeral in brackets, `(310)`, as printed beside a photograph, is the numeral (also
    // with one bracket lost: `310)`).
    let bare = |t: &str| -> String {
        let t = t.strip_prefix('(').unwrap_or(t);
        t.strip_suffix(')').unwrap_or(t).to_string()
    };
    let words: Vec<ocr::Word> = text
        .paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .filter(|l| {
            l.words
                .iter()
                .all(|w| patent::drawings::is_numeral(&bare(&w.text)))
        })
        .flat_map(|l| &l.words)
        .filter(|w| {
            let t = bare(&w.text);
            patent::drawings::is_numeral(&t)
                && t.chars().take_while(char::is_ascii_digit).count() >= 2
                && w.style.conf.is_some_and(|c| c >= 60.0)
        })
        .map(|w| ocr::Word {
            text: bare(&w.text),
            ..w.clone()
        })
        .collect();
    PageText {
        paragraphs: words
            .into_iter()
            .map(|w| ocr::Paragraph {
                lines: vec![ocr::Line { words: vec![w] }],
            })
            .collect(),
        ..text.clone()
    }
}

/// Below this orientation confidence, Tesseract's OSD can't tell (a landscape drawing
/// with an upright header read 0° at 0.88).
const OSD_SURE: f32 = 2.0;

/// Words a reader can use (at least three letters or digits, one a letter): what a page
/// read the right way up has more of than one read sideways.
/// `text` in the frame of its page turned clockwise by `turn` (0, 90 or 270; the image turned
/// by `rotate90` or `rotate270`): each word's box moved, the reading order kept.
fn turned(mut text: PageText, turn: u32) -> PageText {
    let (w, h) = (text.width as f32, text.height as f32);
    if turn != 90 && turn != 270 {
        return text;
    }
    for word in text
        .paragraphs
        .iter_mut()
        .flat_map(|p| &mut p.lines)
        .flat_map(|l| &mut l.words)
    {
        let (x0, y0, x1, y1) = (word.x0, word.y0, word.x1, word.y1);
        (word.x0, word.y0, word.x1, word.y1) = if turn == 90 {
            (h - y1, x0, h - y0, x1)
        } else {
            (y0, w - x1, y1, w - x0)
        };
    }
    (text.width, text.height) = (text.height, text.width);
    text
}

fn real_words(t: &PageText) -> usize {
    t.paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .flat_map(|l| &l.words)
        .filter(|w| {
            let alnum = w.text.chars().filter(|c| c.is_alphanumeric()).count();
            alnum >= 3 && w.text.chars().any(char::is_alphabetic)
        })
        .count()
}

/// A page of non-patent literature with a figure caption: where a flowchart may be.
fn npl_figure(layout: &PageLayout) -> bool {
    let lines: Vec<ocr::Line> = layout.body.iter().flat_map(|b| b.lines.clone()).collect();
    patent::drawings::has_caption(&lines)
}

/// The flowchart on a page, as mermaid: on a patent's drawing sheet (or a page with a figure
/// label) any the detector finds; in non-patent literature, on a page with a figure caption,
/// only an obvious one (`flowchart::obvious`). Unknown documents: either.
/// A sheet is tried turned for a sideways chart only with this many boxes; the turn must
/// give at least this many English box words (and twice the upright reading's).
const TURN_MIN_BOXES: usize = 3;
const TURN_MIN_WORDS: usize = 4;

/// Box words of three letters or more in a chart, and those that are English.
fn box_words(f: &flowchart::Flowchart) -> usize {
    chart_words(f).count()
}

fn english_words(f: &flowchart::Flowchart) -> usize {
    chart_words(f)
        .filter(|w| repair::vocabulary::english(&w.to_lowercase()))
        .count()
}

fn chart_words(f: &flowchart::Flowchart) -> impl Iterator<Item = &str> {
    f.nodes
        .iter()
        .flat_map(|n| n.text.split(|c: char| !c.is_alphabetic()))
        .filter(|w| w.chars().count() >= 3)
}

#[allow(clippy::too_many_arguments)]
fn flowchart_on(
    plan: &Plan,
    index: usize,
    layout: &PageLayout,
    image: &image::GrayImage,
    text: &PageText,
    ink: u8,
    engines: &mut Engines,
    lang: Lang,
    hires: Option<&image::GrayImage>,
) -> Result<Vec<String>> {
    let patent = plan.kind.patent() && (layout.drawing.is_some() || layout.evidence.figure_line);
    let npl = plan.kind.npl() && npl_figure(layout);
    if !patent && !npl {
        return Ok(Vec::new());
    }
    // For the chart bench (`chartcache`): what chart detection is given.
    if let Some(dir) = chartcache::chart_dir() {
        let sheet = chartcache::Sheet {
            image: image.clone(),
            text: text.clone(),
            lang,
            ink,
            patent,
        };
        chartcache::save_sheet(dir, &chartcache::doc_key(&plan.path), index, &sheet);
    }
    charts_on_sheet(patent, image, text, ink, engines, lang, hires)
}

/// The charts on a sheet: one per figure when the sheet has several labelled figures (JP
/// publications put four drawings on every page, a quarter each; US sheets often two), each
/// read in its own region and titled with its figure; else the sheet's one chart.
#[allow(clippy::too_many_arguments)]
pub fn charts_on_sheet(
    patent: bool,
    image: &image::GrayImage,
    text: &PageText,
    ink: u8,
    engines: &mut Engines,
    lang: Lang,
    hires: Option<&image::GrayImage>,
) -> Result<Vec<String>> {
    let regions = if flowchart::off("figures") {
        Vec::new()
    } else {
        figure_regions(text, image.width(), image.height())
    };
    if regions.len() < 2 {
        return Ok(chart_page(patent, image, text, ink, engines, lang)?
            .into_iter()
            .collect());
    }
    let mut out = Vec::new();
    for (figure, [x0, y0, x1, y1]) in regions {
        // Drawings shrunk to a quarter page (JP): each figure read at twice the resolution,
        // from the page rendered so, and OCR'd again there: at that scale it is a full-page
        // drawing at 300 dpi, the scale the chart heuristics are made for.
        if let Some(hi) = hires {
            let f = hi.width() as f32 / image.width() as f32;
            let s = |v: u32| (v as f32 * f) as u32;
            let (hx0, hy0) = (s(x0), s(y0));
            let (hw, hh) = (s(x1).min(hi.width()) - hx0, s(y1).min(hi.height()) - hy0);
            let crop = image::imageops::crop_imm(hi, hx0, hy0, hw, hh).to_image();
            let mut read = engines.recognize(lang, &crop, DPI)?;
            fixups::ocr(&mut read);
            if let Some(m) = chart_page(patent, &crop, &read, ink, engines, lang)? {
                out.push(format!("---\ntitle: {figure}\n---\n{m}"));
            }
            continue;
        }
        let crop = image::imageops::crop_imm(image, x0, y0, x1 - x0, y1 - y0).to_image();
        let (fx, fy) = (x0 as f32, y0 as f32);
        let words_in = |l: &ocr::Line| -> ocr::Line {
            ocr::Line {
                words: l
                    .words
                    .iter()
                    .filter(|w| {
                        let (cx, cy) = ((w.x0 + w.x1) / 2.0, (w.y0 + w.y1) / 2.0);
                        cx >= fx && cx < x1 as f32 && cy >= fy && cy < y1 as f32
                    })
                    .map(|w| ocr::Word {
                        x0: w.x0 - fx,
                        y0: w.y0 - fy,
                        x1: w.x1 - fx,
                        y1: w.y1 - fy,
                        ..w.clone()
                    })
                    .collect(),
            }
        };
        let sub = PageText {
            confidence: None,
            width: x1 - x0,
            height: y1 - y0,
            paragraphs: text
                .paragraphs
                .iter()
                .map(|p| ocr::Paragraph {
                    lines: p
                        .lines
                        .iter()
                        .map(words_in)
                        .filter(|l| !l.words.is_empty())
                        .collect(),
                })
                .filter(|p| !p.lines.is_empty())
                .collect(),
        };
        if let Some(m) = chart_page(patent, &crop, &sub, ink, engines, lang)? {
            out.push(format!("---\ntitle: {figure}\n---\n{m}"));
        }
    }
    Ok(out)
}

/// The regions (x0, y0, x1, y1 in pixels) of a sheet's labelled figures, when it has two
/// or more labels: by column (left and right halves when labels lie on both sides), then
/// from label to label down each column. Japanese labels (`【図９】`) head their figure;
/// others (`FIG. 3`) are printed under it.
fn figure_regions(text: &PageText, w: u32, h: u32) -> Vec<(String, [u32; 4])> {
    // (figure, label box, label above its figure)
    let mut labels: Vec<(String, [f32; 4], bool)> = Vec::new();
    for line in text.paragraphs.iter().flat_map(|p| &p.lines) {
        let tokens: Vec<&str> = line.words.iter().map(|w| w.text.as_str()).collect();
        let mut i = 0;
        while i < tokens.len() {
            if let Some((fig, n)) = patent::drawings::figure(&tokens[i..]) {
                let ws = &line.words[i..i + n];
                let b = [
                    ws.iter().map(|w| w.x0).fold(f32::MAX, f32::min),
                    ws.iter().map(|w| w.y0).fold(f32::MAX, f32::min),
                    ws.iter().map(|w| w.x1).fold(0.0, f32::max),
                    ws.iter().map(|w| w.y1).fold(0.0, f32::max),
                ];
                // CJK labels head their figure (JP, KR, CN publications).
                let above = !tokens[i].to_uppercase().starts_with("FIG");
                if !labels.iter().any(|l| l.0 == fig) {
                    labels.push((fig, b, above));
                }
                i += n;
            } else {
                i += 1;
            }
        }
    }
    if labels.len() < 2 {
        return Vec::new();
    }
    let mid = w as f32 / 2.0;
    let centre_x = |b: &[f32; 4]| (b[0] + b[2]) / 2.0;
    let two_columns =
        labels.iter().any(|l| centre_x(&l.1) < mid) && labels.iter().any(|l| centre_x(&l.1) >= mid);
    let mut out = Vec::new();
    for left in [true, false] {
        let mut col: Vec<&(String, [f32; 4], bool)> = labels
            .iter()
            .filter(|l| !two_columns || (centre_x(&l.1) < mid) == left)
            .collect();
        if col.is_empty() || (!two_columns && !left) {
            continue;
        }
        col.sort_by(|a, b| a.1[1].total_cmp(&b.1[1]));
        let (cx0, cx1) = if !two_columns {
            (0, w)
        } else if left {
            (0, mid as u32)
        } else {
            (mid as u32, w)
        };
        for (k, (fig, b, above)) in col.iter().enumerate() {
            let (y0, y1) = if *above {
                let next = col.get(k + 1).map_or(h as f32, |n| n.1[1]);
                (b[1] - 10.0, next)
            } else {
                let prev = if k == 0 { 0.0 } else { col[k - 1].1[3] };
                (prev, b[3] + 10.0)
            };
            let (y0, y1) = (y0.max(0.0) as u32, (y1 as u32).min(h));
            if y1 > y0 + 50 {
                out.push((fig.clone(), [cx0, y0, cx1, y1]));
            }
        }
    }
    out
}

/// The chart on a sheet (a patent drawing sheet, else an NPL figure where only an obvious
/// chart counts), as mermaid: the chart stage on its own, for `flowchart_on` and the chart
/// bench (`examples/chart_bench.rs`).
pub fn chart_page(
    patent: bool,
    image: &image::GrayImage,
    text: &PageText,
    ink: u8,
    engines: &mut Engines,
    lang: Lang,
) -> Result<Option<String>> {
    // Arrow labels (`Yes`, `No`): small isolated words the page's automatic segmentation
    // drops; sparse mode finds them (US8676707 sheet 2: 1 of 6 found, then 6 of 6). They
    // only label arrows: never box text.
    let sparse_labels = |engines: &mut Engines,
                         image: &image::GrayImage|
     -> Result<Vec<ocr::Word>> {
        Ok(engines
            .recognize_sparse(lang, image, DPI)?
            .map(|sparse| {
                sparse
                    .paragraphs
                    .into_iter()
                    .flat_map(|p| p.lines)
                    .flat_map(|l| l.words)
                    .filter(|w| flowchart::label_word(&w.text) || flowchart::number_word(&w.text))
                    .collect()
            })
            .unwrap_or_default())
    };
    let labels = sparse_labels(engines, image)?;
    let mut found = flowchart::detect_with(image, text, ink, &labels);
    // A chart drawn sideways on an upright sheet (the header reads upright, so the page is
    // not turned: US8676707 sheet 8): a chart found, but its box words, read sideways, are
    // mostly not English. The sheet is read turned each way; a turn whose chart has clearly
    // more English box words wins. (Sheets without a chart upright are not tried: most are
    // no charts, and the trial costs two readings of the sheet.)
    let mut turned: Option<(image::GrayImage, PageText)> = None;
    // English only: the test counts English words, and a German chart's words are not
    // (DE102023124586A1 sheets 79, 82 were turned into garbage).
    if patent
        && lang == Lang::Eng
        && found
            .as_ref()
            .is_some_and(|f| box_words(f) >= TURN_MIN_WORDS && 2 * english_words(f) < box_words(f))
        && flowchart::find_boxes(image).len() >= TURN_MIN_BOXES
    {
        let upright = found.as_ref().map_or(0, english_words);
        if std::env::var_os("OKRA_DEBUG_TURN").is_some() {
            eprintln!(
                "chart turn trial: upright {upright} English of {} box words",
                found.as_ref().map_or(0, box_words)
            );
        }
        let mut best: Option<(usize, image::GrayImage, PageText)> = None;
        for turn in [90u32, 270] {
            let img = if turn == 90 {
                image::imageops::rotate90(image)
            } else {
                image::imageops::rotate270(image)
            };
            let mut t = engines.recognize(lang, &img, DPI)?;
            fixups::ocr(&mut t);
            let n = flowchart::detect_with(&img, &t, ink, &[]).map_or(0, |f| english_words(&f));
            if best.as_ref().is_none_or(|b| n > b.0) {
                best = Some((n, img, t));
            }
        }
        if let Some((n, img, t)) = best
            && n >= TURN_MIN_WORDS
            && n >= 2 * upright
        {
            let labels = sparse_labels(engines, &img)?;
            found = flowchart::detect_with(&img, &t, ink, &labels);
            turned = Some((img, t));
        }
    }
    let image = turned.as_ref().map_or(image, |(i, _)| i);
    let Some(mut f) = found else {
        return Ok(None);
    };
    if !(patent || flowchart::obvious(&f)) {
        return Ok(None);
    }
    // Boxes the page's OCR left empty (text inside a diamond: Tesseract's page segmentation
    // skips it on a drawing sheet, US8676707 Fig. 2) are read again on their own.
    // Not a bus: it is lines, not a box (its crop read garbage into its label).
    for n in f
        .nodes
        .iter_mut()
        .filter(|n| n.text.trim().is_empty() && n.shape != flowchart::Shape::Junction)
    {
        let [x0, y0, x1, y1] = n.bbox;
        let (w, h) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
        let (cx0, cy0, cw, ch) = (x0 + 4, y0 + 4, w.saturating_sub(8), h.saturating_sub(8));
        if cw < 20 || ch < 15 || cx0 + cw > image.width() || cy0 + ch > image.height() {
            continue;
        }
        let mut crop = image::imageops::crop_imm(image, cx0, cy0, cw, ch).to_image();
        // A diamond: everything outside a slightly smaller diamond whitened, so its slanted
        // sides are not read as `/`, `\`, `l`.
        if n.shape == flowchart::Shape::Diamond {
            let (hw, hh) = (cw as f32 / 2.0, ch as f32 / 2.0);
            for (x, y, p) in crop.enumerate_pixels_mut() {
                let d = (x as f32 - hw).abs() / hw + (y as f32 - hh).abs() / hh;
                if d > 0.86 {
                    *p = image::Luma([255]);
                }
            }
        }
        let read = if lang.is_latin() {
            engines.recognize_block(lang, &crop, DPI)?
        } else {
            Some(engines.recognize(lang, &crop, DPI)?)
        };
        if let Some(read) = read {
            // Debris of the box's edges: punctuation-only tokens, quotes and underscores at a
            // token's ends; ligatures split.
            let t = plain(&read)
                .replace('ﬁ', "fi")
                .replace('ﬂ', "fl")
                .split_whitespace()
                .map(|w| w.trim_matches(|c: char| "'‘’\"“”_|`".contains(c)))
                .filter(|w| w.chars().any(char::is_alphanumeric))
                .collect::<Vec<_>>()
                .join(" ");
            if t.chars().filter(|c| c.is_alphanumeric()).count() >= 2 {
                n.text = t;
            }
        }
    }
    Ok(Some(f.to_mermaid()))
}

/// The born-digital pages' printed line numbers as stencils (index, stencils; ADR-0107).
fn digital_numbers(plan: &Plan, pages: &[Page]) -> Result<Vec<(usize, Vec<raster::TextMask>)>> {
    let mut numbered = Vec::new();
    for (i, p) in pages.iter().enumerate() {
        let Page::Digital(l) = p else { continue };
        let boxes: Vec<[f32; 4]> = l
            .removed
            .iter()
            .flat_map(|l| &l.words)
            .filter(|w| !w.text.is_empty() && w.text.bytes().all(|b| b.is_ascii_digit()))
            .map(|w| [w.x0, w.y0, w.x1, w.y1])
            .collect();
        if boxes.is_empty() {
            continue;
        }
        let masks = Render::start()?.number_masks(&plan.path, i, boxes)?;
        if !masks.is_empty() {
            numbered.push((i, masks));
        }
    }
    Ok(numbered)
}

/// The per-file log's detail lines (owner): each page's kind, a language other than the
/// document's, and what okra found on it: a drawing sheet's figures and reference signs,
/// each chart with its boxes and arrows as okra judged them, tables.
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

fn page_details(pages: &[Page], lang: Lang) -> Vec<String> {
    // Per page: its line (`page 3 (printed 2): scan`) and what okra found on it.
    let mut entries: Vec<(usize, String, String, Vec<String>)> = Vec::new();
    for (i, p) in pages.iter().enumerate() {
        let (layout, kind) = match p {
            Page::Ocr(l, page_lang, overlay, _) => {
                let mut kind = if overlay.is_some() {
                    "scan with text drawn over it".to_string()
                } else {
                    "scan".to_string()
                };
                if *page_lang != lang {
                    kind += &format!(", read in {page_lang}");
                }
                if l.evidence.dithered {
                    kind += ", dithered (thickened before OCR)";
                }
                if let Some(f) = &l.evidence.form {
                    kind += &format!(", {f}");
                }
                match l.evidence.reread {
                    Some(true) => {
                        kind += ", read with low confidence: PaddleOCR's second reading kept"
                    }
                    Some(false) => {
                        kind += ", read with low confidence: read again, Tesseract's reading kept"
                    }
                    None if l.evidence.low_confidence => kind += ", read with low confidence",
                    None => {}
                }
                if l.evidence.rotated != 0 {
                    kind += &format!(", turned {}°", l.evidence.rotated);
                }
                (Some(l), kind)
            }
            Page::Digital(l) => (Some(l), "born-digital".to_string()),
            Page::Extracted(_) => (
                None,
                "born-digital, text extracted without layout".to_string(),
            ),
        };
        let printed = match layout.and_then(|l| l.page_label.as_ref()) {
            Some(layout::pages::PageNumber::Printed(n)) => n.clone(),
            _ => String::new(),
        };
        let mut found = Vec::new();
        if let Some(l) = layout {
            if let Some(sheet) = &l.drawing {
                let label = sheet
                    .label
                    .map(|(a, b)| format!(" {a}/{b}"))
                    .unwrap_or_default();
                let figures = if sheet.figures.is_empty() {
                    "no figure label".to_string()
                } else {
                    sheet.figures.join(", ")
                };
                let n = |k: usize, one: &str, many: &str| {
                    format!("{k} {}", if k == 1 { one } else { many })
                };
                found.push(format!(
                    "drawing sheet{label}: {figures}; {} ({} with the description's terms), {}",
                    n(sheet.numerals.len(), "reference sign", "reference signs"),
                    sheet.legend.len(),
                    n(sheet.words.len(), "other word", "other words")
                ));
            }
            // A chart's figure: its title, else the sheet's one figure when it has one chart.
            let only = match (&l.drawing, l.flowcharts.len()) {
                (Some(sheet), 1) if sheet.figures.len() == 1 => Some(sheet.figures[0].as_str()),
                _ => None,
            };
            for chart in &l.flowcharts {
                let title = chart
                    .strip_prefix("---\ntitle: ")
                    .and_then(|r| r.split('\n').next())
                    .or(only);
                if let Some(line) = report::chart_line(title, chart) {
                    found.push(format!("chart {line}"));
                }
            }
            if !l.tables.is_empty() {
                found.push(format!("{} tables", l.tables.len()));
            }
        }
        entries.push((i + 1, printed, kind, found));
    }
    // Runs of plain pages of one kind on one line (`pages 1–51 (printed 1–51): born-digital`).
    let mut out = Vec::new();
    let mut k = 0;
    while k < entries.len() {
        let (first, printed, kind, found) = &entries[k];
        let mut last = k;
        if found.is_empty() {
            while last + 1 < entries.len()
                && entries[last + 1].3.is_empty()
                && entries[last + 1].2 == *kind
            {
                last += 1;
            }
        }
        let printed_end = &entries[last].1;
        let label = if last == k {
            let p = if printed.is_empty() {
                String::new()
            } else {
                format!(" (printed {printed})")
            };
            format!("page {first}{p}")
        } else {
            let p = match (printed.is_empty(), printed_end.is_empty()) {
                (false, false) => format!(" (printed {printed}–{printed_end})"),
                _ => String::new(),
            };
            format!("pages {first}–{}{p}", entries[last].0)
        };
        out.push(format!("{label}: {kind}"));
        for f in found {
            out.push(format!("  {f}"));
        }
        k = last + 1;
    }
    out
}

/// The line's Hangul words cut where `fixups::hangul_split` says, each piece with its share
/// of the word's box (by characters).
fn split_hangul_words(line: &mut ocr::Line, spacing: &repair::fixups::HangulSpacing) {
    let mut words = Vec::with_capacity(line.words.len());
    for w in line.words.drain(..) {
        let pieces = repair::fixups::hangul_split(&w.text, spacing);
        if pieces.len() == 1 {
            words.push(w);
            continue;
        }
        let total = w.text.chars().count().max(1) as f32;
        let mut x = w.x0;
        for piece in pieces {
            let width = (w.x1 - w.x0) * piece.chars().count() as f32 / total;
            words.push(ocr::Word {
                text: piece,
                x0: x,
                x1: x + width,
                ..w.clone()
            });
            x += width;
        }
    }
    line.words = words;
}

/// Stage 3: the document-level pass (ADR-0017/0019/0027), the PDF with its text layer and
/// the text outputs.
pub fn assemble(
    plan: &Plan,
    mut pages: Vec<Page>,
    output_pdf: &Path,
    output_txt: Option<&Path>,
    output_md: Option<&Path>,
) -> Result<Summary> {
    let mut laid_out: Vec<Option<&mut PageLayout>> = pages
        .iter_mut()
        .map(|p| match p {
            Page::Ocr(l, ..) | Page::Digital(l) => Some(l),
            Page::Extracted(_) => None,
        })
        .collect();
    layout::reconcile(&mut laid_out);
    // Korean words OCR ran together, cut where the document spaces the same syllables
    // (PLAN 37): on OCR'd pages, with the evidence of every page (a born-digital page's
    // spaces are right).
    let spacing = repair::fixups::hangul_spacing(
        laid_out
            .iter()
            .flatten()
            .flat_map(|l| l.body.iter().flat_map(|b| &b.lines))
            .map(|l| l.text())
            .collect::<Vec<_>>()
            .iter()
            .map(String::as_str),
    );
    for p in pages.iter_mut() {
        if let Page::Ocr(l, ..) = p {
            for line in l.body.iter_mut().flat_map(|b| b.lines.iter_mut()) {
                split_hangul_words(line, &spacing);
            }
        }
    }
    // Misread members of identifier series (`al` among `a2`, `a3`), on OCR'd pages: their
    // words feed both the text layer and the text files.
    let mut words: Vec<&mut String> = pages
        .iter_mut()
        .filter_map(|p| match p {
            Page::Ocr(l, ..) => Some(l),
            _ => None,
        })
        .flat_map(|l| l.body.iter_mut().flat_map(|b| b.lines.iter_mut()))
        .flat_map(|l| l.words.iter_mut().map(|w| &mut w.text))
        .collect();
    series::repair(&mut words);

    // Per OCR'd page: number, text layer, overlay, new page image, turn.
    type PageOut<'a> = (
        u32,
        PageText,
        Option<&'a Overlay>,
        Option<&'a Normalized>,
        u32,
    );
    let texts: Vec<PageOut> = pages
        .iter()
        .enumerate()
        .filter_map(|(i, p)| match p {
            Page::Ocr(l, _, o, n) => Some((
                i as u32 + 1,
                l.to_page_text(!plan.reorder_pdf),
                o.as_ref(),
                n.as_deref(),
                l.evidence.rotated,
            )),
            Page::Digital(_) | Page::Extracted(_) => None,
        })
        .collect();
    let mut layers: Vec<pdfwrite::Layer> = texts
        .iter()
        .map(|(n, t, o, z, r)| pdfwrite::Layer {
            page: *n,
            text: t,
            marks: o.map_or(&[][..], |o| &o.marks[..]),
            masks: o.map_or(&[][..], |o| &o.masks[..]),
            numbers: &[],
            page_image: z.map(|z| (&z.image, z.size)),
            rotate: *r,
        })
        .collect();
    let ocr_pages = layers.len();
    // `--reorder-pdf` (ADR-0107): born-digital pages' printed line numbers drawn as
    // stencils, their text taken out.
    let numbered = if plan.reorder_pdf {
        digital_numbers(plan, &pages)?
    } else {
        Vec::new()
    };
    // `turn_sheets` (PLAN 20): born-digital drawing sheets turned upright, their content
    // untouched (only `/Rotate`). Never a digitally signed PDF: rewriting it would break the
    // signature; the sheets are counted and the file log says so.
    let mut digital_turns: Vec<(usize, u32)> = pages
        .iter()
        .enumerate()
        .filter_map(|(i, p)| match p {
            Page::Digital(l) if l.evidence.rotated != 0 => Some((i, l.evidence.rotated)),
            _ => None,
        })
        .collect();
    // A PDF with OCR'd pages is rewritten for their text layer anyway; a born-digital turn
    // alone would rewrite a signed one, so there it is left out.
    let signed_not_turned = if !digital_turns.is_empty() && pdfwrite::is_signed(&plan.path) {
        std::mem::take(&mut digital_turns).len()
    } else {
        0
    };
    let empty = PageText::default();
    for (index, masks) in &numbered {
        let rotate = digital_turns
            .iter()
            .find(|(i, _)| i == index)
            .map_or(0, |t| t.1);
        layers.push(pdfwrite::Layer {
            page: *index as u32 + 1,
            text: &empty,
            marks: &[],
            masks: &[],
            numbers: masks,
            page_image: None,
            rotate,
        });
    }
    for &(index, rotate) in &digital_turns {
        if numbered.iter().any(|(i, _)| *i == index) {
            continue;
        }
        layers.push(pdfwrite::Layer {
            page: index as u32 + 1,
            text: &empty,
            marks: &[],
            masks: &[],
            numbers: &[],
            page_image: None,
            rotate,
        });
    }
    let turned_pages = digital_turns.len();
    let reordered_pages = pdfwrite::write(&plan.path, &layers, output_pdf)?;

    let contents: Vec<PageContent> = pages
        .iter()
        .map(|p| match p {
            Page::Ocr(l, ..) | Page::Digital(l) => PageContent::Layout(l),
            Page::Extracted(s) => PageContent::Extracted(s),
        })
        .collect();
    // For the chart bench (`chartcache`): the description and the page markers.
    if plan.mermaid
        && let Some(dir) = chartcache::chart_dir()
    {
        let markers: Vec<(String, Option<String>)> = contents
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let figure = match c {
                    PageContent::Layout(l) => {
                        l.drawing.as_ref().and_then(|d| d.figures.first().cloned())
                    }
                    PageContent::Extracted(_) => None,
                };
                (c.marker(i + 1), figure)
            })
            .collect();
        chartcache::save_doc(
            dir,
            &chartcache::doc_key(&plan.path),
            &txt::description(&contents),
            &markers,
        );
    }
    let source = plan.path.file_name().unwrap_or_default().to_string_lossy();
    let opts = txt::Options {
        mermaid: plan.mermaid,
        kind: plan.kind,
        critic_markup: plan.critic_markup,
        paged: true,
    };
    let text = txt::render(&contents, &source, &opts);
    if let Some(path) = output_txt {
        std::fs::write(path, &text)?;
    }
    // Numbering as a sanity check (owner): gaps, doubles, order, in patent documents.
    let numbering = if plan.kind.patent() {
        patent::numbering::check(&text)
    } else {
        Vec::new()
    };
    if let Some(path) = output_md {
        std::fs::write(path, md::render(&contents, &source, &opts))?;
    }
    let count = |f: fn(&PageLayout) -> bool| {
        pages
            .iter()
            .filter(|p| match p {
                Page::Ocr(l, ..) | Page::Digital(l) => f(l),
                Page::Extracted(_) => false,
            })
            .count()
    };
    let other_languages = pages
        .iter()
        .enumerate()
        .filter_map(|(i, p)| match p {
            Page::Ocr(_, l, ..) if *l != plan.language.lang => Some((i + 1, *l)),
            _ => None,
        })
        .collect();
    Ok(Summary {
        pages: pages.len(),
        ocr_pages,
        born_digital_pages: pages.len() - ocr_pages,
        reordered_pages,
        turned_pages,
        signed_not_turned,
        numbering,
        figures: report::figures(&text),
        details: page_details(&pages, plan.language.lang),
        overlay_pages: plan
            .info
            .kinds
            .iter()
            .filter(|&&k| k == PageKind::Overlay)
            .count(),
        language: plan.language.clone(),
        other_languages,
        dithered_pages: count(|l| l.evidence.dithered),
        low_confidence_pages: count(|l| l.evidence.low_confidence),
        reread_pages: count(|l| l.evidence.reread.is_some()),
        reread_kept: count(|l| l.evidence.reread == Some(true)),
        drawing_sheets: count(|l| l.drawing.is_some()),
        flowcharts: pages
            .iter()
            .map(|p| match p {
                Page::Ocr(l, ..) | Page::Digital(l) => l.flowcharts.len(),
                Page::Extracted(_) => 0,
            })
            .sum(),
        kind: plan.kind,
        kind_evidence: plan.kind_evidence.clone(),
    })
}

/// Page 4 (or the last page) is the body page used for the script: page 1 misleads OSD on
/// bilingual front pages (ADR-0021).
const BODY_PAGE: usize = 3;

/// Gathers the inputs of the language decision (ADR-0021) and decides. Only as much as
/// needed: the file name may already name a national office. Also returns page 1's text if
/// it was read (for the document's kind).
pub fn detect_language(
    render: &Render,
    path: &Path,
    info: &render::Info,
    engines: &mut Engines,
) -> Result<(Decision, Option<String>)> {
    let filename = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let mut inp = lang::Input {
        filename,
        ..Default::default()
    };
    let decisive = |office: Option<&str>| office.and_then(lang::office_language).is_some();
    if decisive(lang::office_from_filename(filename)) {
        return Ok((lang::decide(&inp), None));
    }
    let page1 = if info.kinds[0] == PageKind::Digital {
        render.text(path, 0)?
    } else {
        plain(&engines.recognize(Lang::Eng, &render.image(path, 0)?, DPI)?)
    };
    inp.page1 = Some(&page1);
    let body = BODY_PAGE.min(info.pages() - 1);
    let sample;
    if info.kinds[body] == PageKind::Digital {
        sample = render.text(path, body)?;
        inp.body_script = lang::script_of_text(&sample);
    } else {
        // The middle band of a page in the middle of the document (owner): description,
        // without header, footer and their Latin text.
        let band = |image: &image::GrayImage| {
            let (w, h) = image.dimensions();
            image::imageops::crop_imm(image, 0, h / 4, w, h / 2).to_image()
        };
        let n = info.pages();
        let mid = if n >= 4 && info.kinds[n / 2] != PageKind::Digital {
            n / 2
        } else {
            body
        };
        let image = band(&render.image(path, mid)?);
        inp.body_script = engines
            .script(&image, DPI)
            .filter(|(_, c)| *c >= lang::MIN_OSD_CONFIDENCE)
            .map(|(s, _)| s);
        // Unsure on that page: the script most of up to five scanned pages around the
        // middle agree on, each reading however unsure (KR scans: Hangul at 0.03–0.38).
        if inp.body_script.is_none() {
            let mut votes: Vec<lang::Script> = Vec::new();
            let around = (0..n).map(|k| (n / 2 + k) % n).filter(|&i| i > 0);
            for i in around
                .filter(|&i| info.kinds[i] != PageKind::Digital)
                .take(5)
            {
                if let Some((s, _)) = engines.script(&band(&render.image(path, i)?), DPI) {
                    votes.push(s);
                }
            }
            inp.body_script = votes
                .iter()
                .copied()
                .find(|s| 3 * votes.iter().filter(|v| *v == s).count() >= 2 * votes.len().max(3));
        }
        sample = match inp.body_script {
            Some(lang::Script::Latin) => plain(&engines.recognize(Lang::Eng, &image, DPI)?),
            // Traditional or simplified: the full Chinese model reads both.
            Some(lang::Script::Han) => plain(&engines.recognize(Lang::ChiTra, &image, DPI)?),
            Some(lang::Script::Hangul | lang::Script::Japanese) => String::new(),
            // Unsure of the script (OSD's `Other`, or no answer): read as Latin, and the
            // statistics decide or don't (CH 709 536 B1, French, had defaulted to English).
            _ => plain(&engines.recognize(Lang::Eng, &image, DPI)?),
        };
    }
    inp.sample = Some(&sample);
    Ok((lang::decide(&inp), Some(page1)))
}

fn plain(text: &PageText) -> String {
    text.paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .map(|l| l.text())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_halftones_sure_numerals() {
        let word = |t: &str, conf: f32| ocr::Word {
            text: t.into(),
            x0: 0.0,
            y0: 0.0,
            x1: 1.0,
            y1: 1.0,
            style: ocr::Style {
                conf: Some(conf),
                ..Default::default()
            },
        };
        // WO 2016/001908 sheet 3/7 read sparse: its labels, and its dots read as numbers.
        let words = [
            word("7", 82.0),
            word("57", 50.0),
            word("310)", 92.0),
            word("320", 96.0),
            word("7%", 73.0),
            word("330", 96.0),
            word("340", 96.0),
            word("2016", 95.0),
            word("12345", 95.0),
            word("74", 56.0),
        ];
        let text = PageText {
            width: 100,
            height: 100,
            paragraphs: vec![ocr::Paragraph {
                lines: words
                    .into_iter()
                    .map(|w| ocr::Line { words: vec![w] })
                    .collect(),
            }],
            confidence: None,
        };
        // `2016` counts too: a year in the header is read upright and turned alike.
        assert_eq!(sure_numerals(&text), 5);
        // The labels kept as numerals, `310)` without the bracket OCR left of `(310)`.
        let kept: Vec<String> = numerals_only(&text)
            .paragraphs
            .iter()
            .flat_map(|p| &p.lines)
            .flat_map(|l| &l.words)
            .map(|w| w.text.clone())
            .collect();
        assert_eq!(kept, ["310", "320", "330", "340", "2016"]);
    }

    #[test]
    fn a_turned_sheets_own_text_follows_the_image() {
        let word = |x0, y0, x1, y1| ocr::Word {
            text: "EP".into(),
            x0,
            y0,
            x1,
            y1,
            style: Default::default(),
        };
        let text = PageText {
            width: 100,
            height: 200,
            paragraphs: vec![ocr::Paragraph {
                lines: vec![ocr::Line {
                    words: vec![word(10.0, 5.0, 30.0, 15.0)],
                }],
            }],
            confidence: None,
        };
        let w = |t: &PageText| {
            let w = &t.paragraphs[0].lines[0].words[0];
            (t.width, t.height, [w.x0, w.y0, w.x1, w.y1])
        };
        // Turned clockwise (`rotate90`): the top edge becomes the right edge.
        assert_eq!(
            w(&turned(text.clone(), 90)),
            (200, 100, [185.0, 10.0, 195.0, 30.0])
        );
        // Counter-clockwise (`rotate270`): the top edge becomes the left edge.
        assert_eq!(
            w(&turned(text.clone(), 270)),
            (200, 100, [5.0, 70.0, 15.0, 90.0])
        );
        assert_eq!(turned(text.clone(), 0), text);
    }
}
