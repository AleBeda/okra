//! What a scanned page holds besides its text: tables, chemical structures.

use super::page_form;
use crate::pipeline::content::{self, tables};
use crate::pipeline::engines::Engines;
use crate::pipeline::lang::Lang;
use crate::pipeline::layout::PageLayout;
use crate::pipeline::ocr::{self, PageText};
use crate::pipeline::patent::inid;
use crate::pipeline::{DPI, Plan};
use image::GrayImage;

/// A table on a scanned page: its ruling lines read from the image, its cells filled
/// with the OCR's words (PLAN 15). Where a table caption is (`Table 3`), ruled and open
/// tables; on other text pages only full grids that look like tables, filled cells on a
/// page with prose (PLAN 15 item 5: a table continued from the page before has no
/// caption; `tables::plausible`), not on drawing sheets or office forms, whose boxes are
/// no tables. Nor on a front page, whose fields a WO pamphlet sets in a ruled frame
/// (AU 199655572 B2, its first pages those of WO 96/32959).
pub(super) fn find_tables(image: &GrayImage, text: &PageText, layout: &mut PageLayout) {
    let lines: Vec<&ocr::Line> = layout.body.iter().flat_map(|b| &b.lines).collect();
    let captioned = tables::captioned(&lines);
    let own: Vec<ocr::Line> = lines.iter().map(|&l| l.clone()).collect();
    let front = inid::front_page(&own);
    if !front && (captioned || (layout.drawing.is_none() && page_form(text).is_none())) {
        let rules = content::rules::from_image(image, DPI);
        let mut found = tables::detect(&rules, &lines);
        if captioned {
            found.extend(tables::detect_open(&rules, &lines, &found));
            let blocks: Vec<&[ocr::Line]> = layout.body.iter().map(|b| &b.lines[..]).collect();
            found.extend(tables::detect_unruled(&blocks, &found));
        } else {
            found.retain(|t| tables::plausible(t, &lines));
        }
        tables::take_continued(&mut found, &lines);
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

/// Chemical structures on a scanned text page of a patent (PLAN 12, ADR-0163): found by
/// their closed rings, marked in the text in place of the garbage OCR makes of bonds and
/// atom labels. Not inside a table (a table of compounds keeps its cells), not on drawing
/// sheets or office forms.
pub(super) fn find_structures(
    engines: &mut Engines,
    plan: &Plan,
    image: &GrayImage,
    text: &PageText,
    layout: &mut PageLayout,
) {
    if !plan.kind.patent() || layout.drawing.is_some() || page_form(text).is_some() {
        return;
    }
    let inside = |s: &content::chem::Structure, t: &content::tables::Table| {
        let (cx, cy) = ((s.bbox[0] + s.bbox[2]) / 2.0, (s.bbox[1] + s.bbox[3]) / 2.0);
        cx >= t.bbox[0] && cx <= t.bbox[2] && cy >= t.bbox[1] && cy <= t.bbox[3]
    };
    layout.structures = content::chem::find(image, text)
        .into_iter()
        .filter(|s| !layout.tables.iter().any(|t| inside(s, t)))
        .collect();
    read_clipped_labels(engines, image, layout);
    // Each read as SMILES (`--smiles`, ADR-0170), from its box on the page.
    if plan.options.smiles {
        for s in &mut layout.structures {
            let [x0, y0, x1, y1] = s.bbox.map(|v| v.max(0.0) as u32);
            let (x1, y1) = (x1.min(image.width()), y1.min(image.height()));
            if x1 > x0 && y1 > y0 {
                let crop = image::imageops::crop_imm(image, x0, y0, x1 - x0, y1 - y0);
                s.smiles = content::smiles::read(&engines.models, &crop.to_image());
            }
        }
    }
}

/// A compound's label under its structure read again when OCR dropped its letter (`f(1)`).
fn read_clipped_labels(engines: &mut Engines, image: &GrayImage, layout: &mut PageLayout) {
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
            &image::imageops::crop_imm(image, x0, y0, x1 - x0, y1 - y0).to_image(),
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
                let reread: String = t.lines().map(|l| l.text()).collect();
                content::chem::letter(&reread)
            });
        if let Some(l) = letter {
            let w = &mut layout.body[bi].lines[li].words[wi];
            w.text = format!("{l}{}", w.text);
        }
    }
}
