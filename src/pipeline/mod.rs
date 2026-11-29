//! The per-file OCR pipeline: language → render → OCR → layout → text layer + .txt/.md.

pub mod claims;
pub mod code;
pub mod deskew;
pub mod dither;
pub mod engines;
pub mod fixups;
pub mod flowchart;
pub mod footnotes;
pub mod formulas;
pub mod kind;
pub mod lang;
pub mod layout;
pub mod md;
pub mod ocr;
pub mod pdfwrite;
pub mod raster;
pub mod render;
pub mod sections;
pub mod series;
pub mod tables;
pub mod txt;

use anyhow::Result;
use engines::Engines;
use lang::{Decision, Lang};
use layout::{PageLayout, digital, order};
use ocr::PageText;
use raster::PageKind;
use render::Render;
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
    /// Drawing sheets (ADR-0041) and flowcharts written as mermaid (ADR-0042).
    pub drawing_sheets: usize,
    pub flowcharts: usize,
    /// The document's kind and why (`kind`).
    pub kind: kind::Kind,
    pub kind_evidence: String,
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
}

/// A scan with a text overlay (ADR-0037, ADR-0040). Its own text is redrawn as images and
/// the text layer carries the whole merged text, so edits are selected in reading order.
#[derive(Debug)]
pub struct Overlay {
    /// Edit marks drawn as text (`raster::mark_boxes`): redrawn as lines.
    pub marks: Vec<[f32; 4]>,
    /// The page's visible text as stencils, drawn in its place.
    pub masks: Vec<raster::TextMask>,
}

/// A scanned page straightened, cleaned and laid out on a sheet (`deskew`): the image the
/// output PDF shows instead of the scan, and the sheet's size in points.
#[derive(Debug)]
pub struct Normalized {
    pub image: image::GrayImage,
    pub size: (f32, f32),
}

/// One page's result.
#[derive(Debug)]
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
    })
}

/// Stage 2: page `index` (0-based): OCR and layout, or layout of its own text.
pub fn page(render: &Render, plan: &Plan, index: usize, engines: &mut Engines) -> Result<Page> {
    let path = &plan.path;
    let kind = plan.info.kinds[index];
    if kind == PageKind::Digital {
        let (glyphs, w, h) = render.glyphs(path, index)?;
        return Ok(if glyphs.iter().any(|g| !g.c.is_whitespace()) {
            let text = digital::page_text(&glyphs, w, h);
            let mut layout = layout::analyze(&text);
            if !plan.kind.patent() {
                layout.drawing = None;
            }
            // A born-digital page is rendered only for a possible flowchart in NPL, and read
            // by OCR: a figure is often an embedded image whose labels are not in the PDF's
            // text, and a vector figure's labels come out of the render as well.
            if plan.mermaid && plan.kind.npl() && npl_figure(&layout) {
                let image = render.image(path, index)?;
                let read = engines.get(plan.language.lang)?.recognize(&image, DPI)?;
                layout.flowchart =
                    flowchart_on(plan, &layout, &image, &read, flowchart::INK_RENDERED);
            }
            let lines: Vec<&ocr::Line> = layout.body.iter().flat_map(|b| &b.lines).collect();
            let rules = render.rules(path, index)?;
            layout.evidence.hrules = tables::wide_rules(&rules, w as f32);
            let mut found = tables::detect(&rules, &lines);
            found.extend(tables::detect_open(&rules, &lines, &found));
            layout.tables = found;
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
    // Not overlay pages: their own text sits at fixed places over the scan.
    let normalized = (plan.deskew && kind == PageKind::Scan)
        .then(|| deskew::normalize(&image, plan.sheet))
        .flatten();
    let image = normalized.clone().unwrap_or(image);
    // Dithered scans: close the pinholes in the strokes before OCR (ADR-0038).
    let dithered = dither::is_dithered(&image);
    let image = if dithered {
        dither::thicken(&image)
    } else {
        image
    };
    let lang = if plan.forced {
        plan.language.lang
    } else {
        lang::page_language(plan.language.lang, index + 1, engines.script(&image, DPI))
    };
    let mut text = engines.get(lang)?.recognize(&image, DPI)?;
    fixups::ocr(&mut text);
    let (mut layout, overlay) = if kind == PageKind::Overlay {
        // The scan's OCR and the PDF's own text (header, edits), merged line by line.
        let (glyphs, w, h) = render.glyphs(path, index)?;
        let merged = order::overlay(&text, &digital::page_text(&glyphs, w, h));
        let overlay = Overlay {
            marks: render.marks(path, index)?,
            masks: render.text_masks(path, index)?,
        };
        (layout::analyze(&merged), Some(overlay))
    } else {
        (layout::analyze(&text), None)
    };
    layout.evidence.dithered = dithered;
    layout.evidence.hrules = raster::image_rules(&image);
    // Drawing sheets are patent matters (ADR-0041); flowcharts can be in NPL too, where
    // only an obvious one counts (ADR-0042, ADR-0056).
    if !plan.kind.patent() {
        layout.drawing = None;
    }
    if plan.mermaid {
        layout.flowchart = flowchart_on(plan, &layout, &image, &text, 128);
    }
    let normalized = normalized.map(|image| {
        Box::new(Normalized {
            image,
            size: plan.sheet.pt,
        })
    });
    Ok(Page::Ocr(layout, lang, overlay, normalized))
}

/// A page of non-patent literature with a figure caption: where a flowchart may be.
fn npl_figure(layout: &PageLayout) -> bool {
    let lines: Vec<ocr::Line> = layout.body.iter().flat_map(|b| b.lines.clone()).collect();
    layout::drawings::has_caption(&lines)
}

/// The flowchart on a page, as mermaid: on a patent's drawing sheet (or a page with a figure
/// label) any the detector finds; in non-patent literature, on a page with a figure caption,
/// only an obvious one (`flowchart::obvious`). Unknown documents: either.
fn flowchart_on(
    plan: &Plan,
    layout: &PageLayout,
    image: &image::GrayImage,
    text: &PageText,
    ink: u8,
) -> Option<String> {
    let patent = plan.kind.patent() && (layout.drawing.is_some() || layout.evidence.figure_line);
    let npl = plan.kind.npl() && npl_figure(layout);
    if !patent && !npl {
        return None;
    }
    let f = flowchart::detect_at(image, text, ink)?;
    (patent || flowchart::obvious(&f)).then(|| f.to_mermaid())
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

    let texts: Vec<(u32, PageText, Option<&Overlay>, Option<&Normalized>)> = pages
        .iter()
        .enumerate()
        .filter_map(|(i, p)| match p {
            Page::Ocr(l, _, o, n) => {
                Some((i as u32 + 1, l.to_page_text(), o.as_ref(), n.as_deref()))
            }
            Page::Digital(_) | Page::Extracted(_) => None,
        })
        .collect();
    let layers: Vec<pdfwrite::Layer> = texts
        .iter()
        .map(|(n, t, o, z)| pdfwrite::Layer {
            page: *n,
            text: t,
            marks: o.map_or(&[][..], |o| &o.marks[..]),
            masks: o.map_or(&[][..], |o| &o.masks[..]),
            page_image: z.map(|z| (&z.image, z.size)),
        })
        .collect();
    pdfwrite::write(&plan.path, &layers, output_pdf)?;

    let contents: Vec<PageContent> = pages
        .iter()
        .map(|p| match p {
            Page::Ocr(l, ..) | Page::Digital(l) => PageContent::Layout(l),
            Page::Extracted(s) => PageContent::Extracted(s),
        })
        .collect();
    let source = plan.path.file_name().unwrap_or_default().to_string_lossy();
    let opts = txt::Options {
        mermaid: plan.mermaid,
        kind: plan.kind,
    };
    if let Some(path) = output_txt {
        std::fs::write(path, txt::render(&contents, &source, &opts))?;
    }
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
        ocr_pages: layers.len(),
        born_digital_pages: pages.len() - layers.len(),
        overlay_pages: plan
            .info
            .kinds
            .iter()
            .filter(|&&k| k == PageKind::Overlay)
            .count(),
        language: plan.language.clone(),
        other_languages,
        dithered_pages: count(|l| l.evidence.dithered),
        drawing_sheets: count(|l| l.drawing.is_some()),
        flowcharts: count(|l| l.flowchart.is_some()),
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
        plain(
            &engines
                .get(Lang::Eng)?
                .recognize(&render.image(path, 0)?, DPI)?,
        )
    };
    inp.page1 = Some(&page1);
    let body = BODY_PAGE.min(info.pages() - 1);
    let sample;
    if info.kinds[body] == PageKind::Digital {
        sample = render.text(path, body)?;
        inp.body_script = lang::script_of_text(&sample);
    } else {
        let image = render.image(path, body)?;
        inp.body_script = engines
            .script(&image, DPI)
            .filter(|(_, c)| *c >= lang::MIN_OSD_CONFIDENCE)
            .map(|(s, _)| s);
        sample = if inp.body_script == Some(lang::Script::Latin) {
            plain(&engines.get(Lang::Eng)?.recognize(&image, DPI)?)
        } else {
            String::new()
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
