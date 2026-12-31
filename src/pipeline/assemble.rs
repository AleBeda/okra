//! The last stage: the document as a whole, from its pages: the document-level passes, the PDF
//! with its text layer, the text files, and the summary for the logs.

use super::content::series;
use super::imaging::pdfwrite;
use super::imaging::raster::{self, PageKind};
use super::imaging::render::Render;
use super::lang::Lang;
use super::layout::{self, PageLayout};
use super::ocr::{self, PageText};
use super::txt::{self, PageContent};
use super::{
    Normalized, Overlay, Page, Plan, Summary, chartcache, md, page, patent, repair, report,
};
use anyhow::Result;
use std::path::Path;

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

/// The text of a page read turned clockwise by `turn` but shown as it was: the PDF's own words
/// in the page's frame, and those OCR read (they have a confidence) in the turned one.
fn own_and_read(mut text: PageText, turn: u32) -> (PageText, PageText) {
    let own = text.words().filter(|w| w.style.conf.is_none()).cloned();
    let own = PageText {
        paragraphs: vec![ocr::Paragraph {
            lines: vec![ocr::Line {
                words: own.collect(),
            }],
        }],
        ..text.clone()
    };
    let mut own = page::turned(own, 360 - turn);
    // Into lines again: turned, the header and the page number stand on one.
    let words = own.words().map(|w| ocr::Line {
        words: vec![w.clone()],
    });
    own.paragraphs = layout::order::merge_baselines(words.collect(), |_, _| true)
        .into_iter()
        .map(|l| ocr::Paragraph { lines: vec![l] })
        .collect();
    for l in text.lines_mut() {
        l.words.retain(|w| w.style.conf.is_some());
    }
    (own, text)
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

    // Per OCR'd page: number, text layer, overlay, new page image, turn; and what was read
    // sideways on a page that isn't turned.
    type PageOut<'a> = (
        u32,
        PageText,
        Option<&'a Overlay>,
        Option<&'a Normalized>,
        u32,
        Option<(PageText, u32)>,
    );
    let texts: Vec<PageOut> = pages
        .iter()
        .enumerate()
        .filter_map(|(i, p)| match p {
            Page::Ocr(l, _, o, n) => {
                let mut text = l.to_page_text(!plan.options.reorder_pdf);
                let mut turn = l.evidence.rotated;
                // A page with text of its own stays as it is without `turn_sheets` (ADR-0160).
                let mut sideways = None;
                if turn != 0 && o.is_some() && !plan.options.turn_sheets {
                    let (own, read) = own_and_read(text, turn);
                    text = own;
                    sideways = Some((read, turn));
                    turn = 0;
                }
                Some((i as u32 + 1, text, o.as_ref(), n.as_deref(), turn, sideways))
            }
            Page::Digital(_) | Page::Extracted(_) => None,
        })
        .collect();
    let mut layers: Vec<pdfwrite::Layer> = texts
        .iter()
        .map(|(n, t, o, z, r, s)| pdfwrite::Layer {
            page: *n,
            text: t,
            marks: o.map_or(&[][..], |o| &o.marks[..]),
            masks: o.map_or(&[][..], |o| &o.masks[..]),
            numbers: &[],
            page_image: z.map(|z| (&z.image, z.size)),
            rotate: *r,
            sideways: s.as_ref().map(|(t, turn)| (t, *turn)),
        })
        .collect();
    let ocr_pages = layers.len();
    // `--reorder-pdf` (ADR-0107): born-digital pages' printed line numbers drawn as
    // stencils, their text taken out.
    let numbered = if plan.options.reorder_pdf {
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
            sideways: None,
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
            sideways: None,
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
    if plan.options.mermaid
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
        mermaid: plan.options.mermaid,
        kind: plan.kind,
        critic_markup: plan.options.critic_markup,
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

#[cfg(test)]
mod tests {
    use super::*;

    /// EP 3 934 120 A1 sheet 28: the header and the page number upright, the drawing sideways.
    #[test]
    fn a_page_read_sideways_keeps_its_own_words_upright() {
        let word = |text: &str, x0: f32, y0: f32, conf: Option<f32>| ocr::Word {
            text: text.into(),
            x0,
            y0,
            x1: x0 + 40.0,
            y1: y0 + 20.0,
            style: ocr::Style {
                conf,
                ..Default::default()
            },
        };
        let page_of = |words: Vec<ocr::Word>| PageText {
            confidence: None,
            width: 600,
            height: 800,
            paragraphs: vec![ocr::Paragraph {
                lines: vec![ocr::Line { words }],
            }],
        };
        let printed = page_of(vec![
            word("EP", 250.0, 40.0, None),
            word("A1", 300.0, 40.0, None),
            word("60", 280.0, 760.0, None),
        ]);
        let mut turned = page::turned(printed, 90);
        assert_eq!((turned.width, turned.height), (800, 600));
        let read = word("FIG.", 350.0, 100.0, Some(95.0));
        turned.paragraphs[0].lines[0].words.push(read.clone());
        let (own, sideways) = own_and_read(turned, 90);
        assert_eq!((own.width, own.height), (600, 800));
        let lines: Vec<String> = own.lines().map(|l| l.text()).collect();
        assert_eq!(lines, ["EP A1", "60"]);
        let ep = own.words().next().unwrap();
        assert_eq!((ep.x0, ep.y0, ep.x1, ep.y1), (250.0, 40.0, 290.0, 60.0));
        let words: Vec<&ocr::Word> = sideways.words().collect();
        assert_eq!(words, [&read]);
    }
}
