//! Charts on a page: a patent's drawing sheets, and figures of non-patent literature, read as
//! mermaid (`content::flowchart`, ADR-0042).

use crate::pipeline::content::flowchart;
use crate::pipeline::engines::Engines;
use crate::pipeline::imaging::raster::PageKind;
use crate::pipeline::imaging::render::Render;
use crate::pipeline::lang::Lang;
use crate::pipeline::layout::PageLayout;
use crate::pipeline::ocr::{self, PageText};
use crate::pipeline::repair::fixups;
use crate::pipeline::{DPI, Plan, chartcache, patent, repair};
use anyhow::Result;

/// A page of non-patent literature with a figure caption: where a flowchart may be.
pub(super) fn npl_figure(layout: &PageLayout) -> bool {
    let lines: Vec<ocr::Line> = layout.body.iter().flat_map(|b| b.lines.clone()).collect();
    patent::drawings::has_caption(&lines)
}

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

/// The charts of a scanned page. `own_labels`: the PDF's own figure labels over the scan.
#[allow(clippy::too_many_arguments)]
pub(super) fn on_scan(
    render: &Render,
    plan: &Plan,
    index: usize,
    engines: &mut Engines,
    lang: Lang,
    image: &image::GrayImage,
    mut text: PageText,
    own_labels: Vec<ocr::Word>,
    layout: &PageLayout,
) -> Result<Vec<String>> {
    // JP drawing sheets (figures shrunk to a quarter page, under the PDF's own labels):
    // the page also rendered at twice the resolution for reading its figures.
    let hires = if plan.info.kinds[index] == PageKind::Overlay
        && !lang.is_latin()
        && own_labels.len() >= 2
        && !flowchart::off("hires")
    {
        Some(render.scan_image_at(&plan.path, index, 2 * DPI)?)
    } else {
        None
    };
    if !own_labels.is_empty() {
        text.paragraphs.push(ocr::Paragraph {
            lines: vec![ocr::Line { words: own_labels }],
        });
    }
    flowchart_on(
        plan,
        index,
        layout,
        image,
        &text,
        128,
        engines,
        lang,
        hires.as_ref(),
    )
}

/// The flowchart on a page, as mermaid: on a patent's drawing sheet (or a page with a figure
/// label) any the detector finds; in non-patent literature, on a page with a figure caption,
/// only an obvious one (`flowchart::obvious`). Unknown documents: either.
#[allow(clippy::too_many_arguments)]
pub(super) fn flowchart_on(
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
    for line in text.lines() {
        let tokens: Vec<&str> = line.words.iter().map(|w| w.text.as_str()).collect();
        let mut i = 0;
        while i < tokens.len() {
            if let Some((fig, n)) = patent::drawings::figure(&tokens[i..]) {
                let ws = &line.words[i..i + n];
                let b = ocr::bounds(ws).unwrap_or_default();
                // CJK labels head their figure (JP, KR, CN publications).
                let above = !patent::drawings::fig_word(tokens[i]);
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
    // A box whose own number is all that was read in it (`1425` at the corner of a diamond:
    // US 12 008 727 Fig. 14) is as empty.
    for n in f.nodes.iter_mut().filter(|n| n.number.is_none()) {
        if flowchart::number_word(n.text.trim()) && n.shape == flowchart::Shape::Diamond {
            n.number = Some(std::mem::take(&mut n.text).trim().to_string());
        }
    }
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
            let t = read
                .plain()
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
