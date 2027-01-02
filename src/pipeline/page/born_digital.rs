//! A born-digital page, laid out from the PDF's own text (ADR-0015).

use super::charts::{flowchart_on, npl_figure};
use super::page_form;
use crate::pipeline::content::{self, flowchart, tables, vflow};
use crate::pipeline::engines::Engines;
use crate::pipeline::imaging::render::Render;
use crate::pipeline::layout::{self, PageLayout, digital};
use crate::pipeline::ocr::{self, PageText};
use crate::pipeline::{DPI, Page, Plan, chartcache, kind};
use anyhow::Result;

pub(super) fn page(
    render: &Render,
    plan: &Plan,
    index: usize,
    engines: &mut Engines,
) -> Result<Page> {
    let path = &plan.path;
    let (glyphs, w, h) = render.glyphs(path, index)?;
    if glyphs.iter().all(|g| g.c.is_whitespace()) {
        return Ok(Page::Extracted(render.text(path, index)?));
    }
    let text = digital::page_text_oriented(&glyphs, w, h);
    let mut layout = layout::analyze(&text);
    layout::drawn_out_of_order(&mut layout.body, h as f32);
    if let Some(text) = super::whole::digital_sheet(engines, plan, render, index, &text)? {
        layout.drawing = layout::analyze(&text).drawing;
    }
    layout.evidence.form = page_form(&text);
    if !plan.kind.patent() {
        layout.drawing = None;
    }
    // A landscape drawing sheet, with `turn_sheets` (PLAN 20): its sideways text
    // clearly outweighs its upright text (a header band stays upright): the page gets
    // the `/Rotate` that reads it upright.
    if plan.options.turn_sheets && layout.drawing.is_some() {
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
    let mut rules = render.rules(path, index)?;
    if plan.reads_marks() {
        mark_words(plan, &rules, &mut layout);
    }
    find_tables(render, plan, index, &mut rules, &mut layout, w)?;
    if plan.options.mermaid {
        find_charts(render, plan, index, engines, &text, &mut layout)?;
    }
    // Display formulas set as pictures (PLAN 53): not on the first page (the
    // office's logo, the abstract's drawing), drawing sheets or office documents.
    if index > 0 && layout.drawing.is_none() && plan.kind != kind::Kind::Office {
        formula_pictures(render, plan, index, engines, &mut layout, h)?;
    }
    layout.evidence.born_digital = true;
    Ok(Page::Digital(layout))
}

/// A marked-up document's struck and underlined words, from the vector lines (the scanned
/// pages' are found in the image, `reading`).
fn mark_words(plan: &Plan, rules: &[[f32; 4]], layout: &mut PageLayout) {
    let marked = content::redline::vector_rules(rules);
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

/// The page's tables, ruled, open and unruled.
fn find_tables(
    render: &Render,
    plan: &Plan,
    index: usize,
    rules: &mut Vec<[f32; 4]>,
    layout: &mut PageLayout,
    width: u32,
) -> Result<()> {
    let lines: Vec<&ocr::Line> = layout.body.iter().flat_map(|b| &b.lines).collect();
    // No vector rules, but a table caption: a scan with a text layer (Espacenet's
    // B1), its ruling lines in the image (PLAN 15).
    let from_image = rules.is_empty() && tables::captioned(&lines);
    if from_image {
        *rules = content::rules::from_image(&render.image(&plan.path, index)?, DPI);
    }
    layout.evidence.hrules = tables::wide_rules(rules, width as f32);
    let mut found = tables::detect(rules, &lines);
    found.extend(tables::detect_open(rules, &lines, &found));
    let blocks: Vec<&[ocr::Line]> = layout.body.iter().map(|b| &b.lines[..]).collect();
    found.extend(tables::detect_unruled(&blocks, &found));
    tables::take_continued(&mut found, &lines);
    for t in &mut found {
        t.from_image = from_image;
    }
    layout.tables = found;
    Ok(())
}

/// The page's charts: diagrams drawn as vectors, else with `npl_figure_charts` what OCR finds
/// in a figure of non-patent literature.
fn find_charts(
    render: &Render,
    plan: &Plan,
    index: usize,
    engines: &mut Engines,
    text: &PageText,
    layout: &mut PageLayout,
) -> Result<()> {
    let path = &plan.path;
    // Diagrams drawn as vectors are read from the PDF's shapes and text (ADR-0068),
    // each under its figure; else, in NPL, from the render.
    let figure = layout.drawing.is_some() || layout.evidence.figure_line;
    if figure || npl_figure(layout) {
        let words: Vec<ocr::Word> = text.words().cloned().collect();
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
    // Such a page is rendered only for a possible flowchart in NPL, and read by OCR: a figure
    // is often an embedded image whose labels are not in the PDF's text, and a vector figure's
    // labels come out of the render as well.
    if plan.options.npl_figure_charts
        && layout.flowcharts.is_empty()
        && plan.kind.npl()
        && npl_figure(layout)
    {
        let image = render.image(path, index)?;
        let read = engines.recognize(plan.language.lang, &image, DPI)?;
        layout.flowcharts = flowchart_on(
            plan,
            index,
            layout,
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
    Ok(())
}

/// The page's formula pictures (PLAN 53), with `--latex` read as LaTeX from the rendered page.
fn formula_pictures(
    render: &Render,
    plan: &Plan,
    index: usize,
    engines: &mut Engines,
    layout: &mut PageLayout,
    height: u32,
) -> Result<()> {
    let path = &plan.path;
    let blocks: Vec<&[ocr::Line]> = layout.body.iter().map(|b| &b.lines[..]).collect();
    let boxes = render.pictures(path, index)?;
    layout.pictures = content::formulas::pictures(&boxes, &blocks, height as f32);
    if plan.options.latex && !layout.pictures.is_empty() {
        let image = render.image(path, index)?;
        for p in &mut layout.pictures {
            let [x0, y0, x1, y1] = p.bbox.map(|v| v.max(0.0) as u32);
            let (x1, y1) = (x1.min(image.width()), y1.min(image.height()));
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            // On a white margin, as the scans' formulas are cropped.
            let m = 20;
            let mut crop =
                image::GrayImage::from_pixel(x1 - x0 + 2 * m, y1 - y0 + 2 * m, image::Luma([255]));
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
    Ok(())
}
