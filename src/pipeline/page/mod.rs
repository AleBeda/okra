//! The second stage: one page, from its image or its own text to its layout.

mod charts;
mod margins;
mod rereading;
mod turning;

pub use charts::{chart_page, charts_on_sheet};

use super::*;
use charts::{flowchart_on, npl_figure};
use margins::{attach_labels, margin_form, margin_labels};
use rereading::{cjk_quotes, foreign_paragraphs, formula_subscripts, paddle_spots, sequence_page};
use turning::{OSD_SURE, halftone, numerals_only, real_words, sure_numerals, turned};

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
            if plan.options.mermaid && (figure || npl_figure(&layout)) {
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
            if plan.options.mermaid
                && plan.options.npl_figure_charts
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
    let normalized = (plan.options.deskew && kind == PageKind::Scan && !annotated)
        .then(|| deskew::normalize(&image, sheet))
        .flatten();
    let page_image = normalized.as_ref().map(|image| {
        Box::new(Normalized {
            image: pdfwrite::Bilevel::new(image),
            size: sheet.pt,
        })
    });
    let image = normalized.unwrap_or(image);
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
        && plan.options.preset == Preset::Accurate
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
    if plan.options.preset == Preset::Accurate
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
    if (kind == PageKind::Scan || (plan.options.turn_sheets && kind == PageKind::Overlay))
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
        paddle_spots(engines, &image, &mut text, plan.options.preset);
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
        if plan.options.smiles {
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
    if plan.options.mermaid && !(layout.drawing.is_some() && halftone(&image)) {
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
    Ok(Page::Ocr(layout, lang, overlay, page_image))
}
