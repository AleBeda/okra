//! The second stage: one page, from its image or its own text to its layout.

mod born_digital;
mod charts;
mod contents;
mod korean;
mod lost;
mod margins;
mod reading;
mod rereading;
mod sheet;
mod turning;
mod whole;

pub use charts::{chart_page, charts_on_sheet};

use super::content;
use super::engines::Engines;
use super::imaging::raster::{self, PageKind};
use super::imaging::render::Render;
use super::imaging::{deskew, dither, pdfwrite};
use super::lang::Lang;
use super::layout::{self, PageLayout, digital, order};
use super::ocr::{self, PageText};
use super::repair::{articles, fixups, signs};
use super::{DPI, Normalized, Overlay, Page, Plan, Preset, kind, patent};
use anyhow::Result;
use image::GrayImage;
use reading::Reading;
pub(super) use turning::turned;
use turning::{Turned, halftone, numerals_only};

/// Stage 2: page `index` (0-based): OCR and layout, or layout of its own text.
pub fn page(render: &Render, plan: &Plan, index: usize, engines: &mut Engines) -> Result<Page> {
    if plan.info.kinds[index] == PageKind::Digital {
        born_digital::page(render, plan, index, engines)
    } else {
        scan(render, plan, index, engines)
    }
}

/// A scanned page, its own text over the scan or not.
fn scan(render: &Render, plan: &Plan, index: usize, engines: &mut Engines) -> Result<Page> {
    let kind = plan.info.kinds[index];
    let (image, page_image) = straightened(render, plan, index)?;
    // Dithered scans: close the pinholes in the strokes before OCR (ADR-0038). Not in a
    // marked-up document: the Register's annotated copies are printed grey and pass the test,
    // and thickening merged their letters (`according` → `awordmg`; ADR-0151).
    let dithered = dither::is_dithered(&image) && !plan.marked_up;
    let image = if dithered {
        dither::thicken(&image)
    } else {
        image
    };
    let Reading {
        mut text,
        lang,
        osd,
        low_confidence,
        reread,
    } = reading::read(engines, plan, index, &image)?;
    if lang == Lang::Kor && kind == PageKind::Scan && plan.kind.patent() {
        korean::figure_labels(engines, &image, &mut text)?;
    }
    // The PDF's own text over the scan.
    let own = if kind == PageKind::Overlay {
        let (glyphs, w, h) = render.glyphs(&plan.path, index)?;
        Some(digital::page_text(&glyphs, w, h))
    } else {
        None
    };
    let mut sheet = turning::turn(engines, plan, index, osd, lang, image, text, own.as_ref())?;
    whole::sheet(engines, plan, lang, own.as_ref(), &mut sheet)?;
    let Turned {
        image,
        mut text,
        rotated,
        label: upright_label,
        figures: upright_figures,
    } = sheet;
    read_parts_again(engines, plan, lang, &image, &mut text)?;
    sheet::skipped_signs(engines, plan, lang, &image, &mut text)?;
    if lang.is_latin() {
        signs::bullets(&image, &mut text);
        signs::dashes(&image, &mut text);
    }
    if lang == Lang::Eng {
        articles::cut(&image, &mut text);
    }

    let (mut layout, overlay, own_labels) = if let Some(own) = own {
        // A sheet read turned: the PDF's own text into the turned frame.
        let own = turned(own, rotated);
        let (layout, overlay, labels) = with_own_text(render, plan, index, &text, &own)?;
        (layout, Some(overlay), labels)
    } else {
        let layout = with_sparse_labels(engines, plan, lang, &image, &mut text)?;
        (layout, None, Vec::new())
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
    if let Some(d) = layout.drawing.as_mut()
        && d.figures.is_empty()
    {
        d.figures = upright_figures;
    }
    // A file wrapper's drawings document: every page is a drawing sheet, however much text
    // its diagrams carry (owner: a landscape block diagram, two flowcharts of full
    // sentences).
    if layout.drawing.is_none()
        && kind::drawings_document(plan.path.file_name().and_then(|n| n.to_str()).unwrap_or(""))
    {
        let lines: Vec<ocr::Line> = text.lines().cloned().collect();
        layout.drawing = Some(patent::drawings::sheet_anyway(&lines));
        layout.evidence.text_page = false;
    }

    contents::find_tables(&image, &text, &mut layout);
    contents::find_structures(engines, plan, &image, &text, &mut layout);
    // Lone display formulas read as LaTeX (`--latex`, PLAN 41): not on drawing sheets or in
    // office documents, whose `=` lines are no formulas (`txt` marks none there).
    if plan.options.latex && plan.kind != kind::Kind::Office && layout.drawing.is_none() {
        let blocks: Vec<&[ocr::Line]> = layout.body.iter().map(|b| &b.lines[..]).collect();
        layout.formulas = content::latex::page(&engines.models, &image, &blocks);
    }
    layout.evidence.dithered = dithered;
    // The form number, also printed sideways in a margin (`EPO FORM P0459` up the left edge
    // of a search report's annex): the margins read turned, in office documents and those of
    // unknown kind only (two small OCR calls a page).
    layout.evidence.form = page_form(&text).or_else(|| {
        matches!(plan.kind, kind::Kind::Office | kind::Kind::Unknown)
            .then(|| margins::margin_form(engines, &image))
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
    if plan.options.mermaid && !(layout.drawing.is_some() && halftone(&image)) {
        layout.flowcharts = charts::on_scan(
            render, plan, index, engines, lang, &image, text, own_labels, &layout,
        )?;
    }
    Ok(Page::Ocr(layout, lang, overlay, page_image))
}

/// The page's image as OCR reads it, and the new image the PDF shows, if it was straightened
/// and laid out on a sheet.
/// Not overlay pages: their own text sits at fixed places over the scan. Not a page with
/// annotations: they were placed on the page as it is, and a new sheet would move them
/// (PLAN 30: highlights 0.6 inch higher on an A4 page laid out on Letter). A landscape
/// page gets the sheet turned (PLAN 28), not a portrait sheet it is shrunk into.
fn straightened(
    render: &Render,
    plan: &Plan,
    index: usize,
) -> Result<(GrayImage, Option<Box<Normalized>>)> {
    let kind = plan.info.kinds[index];
    let image = if kind == PageKind::Overlay {
        render.scan_image(&plan.path, index)?
    } else {
        render.image(&plan.path, index)?
    };
    let sheet = plan.sheet.oriented(image.width(), image.height());
    let annotated = plan.info.annotated.get(index).copied().unwrap_or(false);
    let normalized = (plan.options.deskew && kind == PageKind::Scan && !annotated)
        .then(|| deskew::normalize(&image, sheet))
        .flatten();
    let page_image = normalized.as_ref().map(|image| {
        Box::new(Normalized {
            image: pdfwrite::Bilevel::new(image),
            size: sheet.pt,
        })
    });
    Ok((normalized.unwrap_or(image), page_image))
}

/// The parts of a text page that need another engine or model, read again. Not of a drawing
/// sheet: its numerals would pass for margin numbers, its capitalised labels for French or
/// German.
fn read_parts_again(
    engines: &mut Engines,
    plan: &Plan,
    lang: Lang,
    image: &GrayImage,
    text: &mut PageText,
) -> Result<()> {
    let layout = layout::analyze(text);
    if layout.evidence.text_page && layout.drawing.is_none() {
        // Numbers in the margin left of the text (claim numbers `2.`, `[0012]`): automatic
        // segmentation often drops these isolated tokens; the strip is read again and what
        // looks like a label attached (ADR-0071).
        if let Some(extra) = margins::margin_labels(engines, lang, image, text)? {
            *text = margins::attach_labels(text, &extra);
        }
        lost::lines(engines, lang, image, text)?;
        // Paragraphs in another Latin language than the page (an English B1's German and
        // French claims, on the same pages): read again with their own model (owner).
        if !plan.forced {
            rereading::foreign_paragraphs(engines, lang, image, text)?;
        }
        if lang.is_latin() {
            // Chinese, Japanese or Korean quoted in a Latin text, which Tesseract reads as
            // garbage: read again by PaddleOCR's PP-OCRv6 recogniser (PLAN 26). Before the
            // spots, which would take the garbage for symbols.
            rereading::cjk_quotes(engines, image, text);
            // Single words Tesseract was unsure of, and signs (ADR-0223).
            if plan.options.preset == Preset::Accurate {
                rereading::doubtful_words(engines, image, text);
            }
            // Non-prose lines (Greek letters, formulas, symbol names) read again with
            // PaddleOCR and merged word by word (ADR-0105).
            if std::env::var_os("OKRA_NO_SPOTS").is_none() {
                rereading::paddle_spots(engines, image, text, plan.options.preset);
            }
        }
    }
    // Subscripts of chemical formulas that OCR garbled (`Ci-Cs` → `C₁-C₆`), read again
    // glyph by glyph (PLAN item 12).
    rereading::formula_subscripts(engines, lang, image, text)?;
    // A sequence listing's page (PLAN 38): read again line by line.
    rereading::sequence_page(engines, lang, image, text)?;
    Ok(())
}

/// The layout of a scan with a text overlay: the scan's OCR and the PDF's own text (header,
/// edits), merged line by line. Also the PDF's own figure labels, for the chart stage (the scan
/// it reads was rendered without the PDF's text): they mark where each figure is.
fn with_own_text(
    render: &Render,
    plan: &Plan,
    index: usize,
    text: &PageText,
    own: &PageText,
) -> Result<(PageLayout, Overlay, Vec<ocr::Word>)> {
    let path = &plan.path;
    let labels = own
        .words()
        .filter(|w| patent::drawings::figure(&[w.text.as_str()]).is_some())
        .cloned()
        .collect();
    let overlay = Overlay {
        marks: render.marks(path, index)?,
        masks: render.text_masks(path, index)?,
    };
    let mut layout = layout::analyze(&order::overlay(text, own));
    // A drawing sheet whose figures are scanned images under the PDF's own labels
    // (JP7674683B2: `【図９】` over four scanned flowcharts): the figures' OCR'd text makes
    // the merged page look like text; the PDF's own text says it is a drawing sheet.
    // Only with figure labels in the PDF's text: a header alone (an edrex page's
    // `AMENDED` and page number) reads as a sparse sheet too, on every text page.
    if layout.drawing.is_none()
        && let Some(sheet) = layout::analyze(own).drawing
        && !sheet.figures.is_empty()
    {
        layout.drawing = Some(sheet);
    }
    Ok((layout, overlay, labels))
}

/// The layout of a scan. A drawing page whose labels automatic segmentation dropped (short
/// lines above a large drawing: no sheet or figure label found) is read again in sparse mode,
/// and the words found where there were none are added to `text`. Not one read without its line
/// art, in sparse mode already (`sheet::recognize`), unless with `--preset accurate`.
fn with_sparse_labels(
    engines: &mut Engines,
    plan: &Plan,
    lang: Lang,
    image: &GrayImage,
    text: &mut PageText,
) -> Result<PageLayout> {
    let layout = layout::analyze(text);
    let unlabelled = !layout.evidence.text_page
        && layout
            .drawing
            .as_ref()
            .is_none_or(|d| d.label.is_none() && d.figures.is_empty());
    if !unlabelled || plan.options.preset == Preset::Fast && sheet::is_one(plan, lang, image) {
        return Ok(layout);
    }
    let Some(mut sparse) = engines.recognize_sparse(lang, image, DPI)? else {
        return Ok(layout);
    };
    fixups::ocr(&mut sparse);
    // A sheet that is mostly a halftone photograph (PLAN 33): its dots break the
    // labels; a smoothed copy reads them (CA 3 113 686 A1 Figure 3A: `24`).
    if layout.drawing.is_some() && halftone(image) {
        let smooth = image::imageops::blur(image, 2.0);
        if let Some(mut more) = engines.recognize_sparse(lang, &smooth, DPI)? {
            fixups::ocr(&mut more);
            sparse = ocr::merge_new_words(&sparse, &more);
        }
    }
    let merged = ocr::merge_new_words(text, &sparse);
    let again = layout::analyze(&merged);
    // A figure label found: noise can pass for a sheet label (`151/151` from two
    // reference numerals on a KR sheet).
    if again
        .drawing
        .as_ref()
        .is_some_and(|d| !d.figures.is_empty())
    {
        *text = merged;
        return Ok(again);
    }
    // No figure label (printed white on a photograph): the sheet's reference
    // numerals alone, which cannot make a sheet label (PLAN 33: CA 3 113 686
    // A1 Figure 3A, `10`, `42`, `56` lost).
    if let Some(sheet) = &layout.drawing {
        let merged = ocr::merge_new_words(text, &numerals_only(&sparse));
        let again = layout::analyze(&merged);
        if again
            .drawing
            .as_ref()
            .is_some_and(|d| d.label == sheet.label)
        {
            *text = merged;
            return Ok(again);
        }
    }
    Ok(layout)
}

/// The form number on a page, from all its words (the foot's page furniture included).
fn page_form(text: &PageText) -> Option<String> {
    patent::forms::form_number(text.words().map(|w| w.text.as_str()))
}
