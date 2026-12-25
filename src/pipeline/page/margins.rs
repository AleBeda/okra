//! The margins of a scanned page: claim and paragraph numbers left of the text, which OCR of the
//! whole page often drops (ADR-0071), and a form's number printed sideways.

use super::page_form;
use crate::pipeline::engines::Engines;
use crate::pipeline::lang::Lang;
use crate::pipeline::ocr::{self, PageText};
use crate::pipeline::{DPI, layout};
use anyhow::Result;

/// A form number printed sideways: the page's left and right margins (7 % of its width)
/// read turned upright.
pub(super) fn margin_form(engines: &mut Engines, image: &image::GrayImage) -> Option<String> {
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

/// The labels in the strip left of a text page's body (claim numbers, paragraph numbers),
/// read in sparse mode; `None` for non-Latin pages, pages without a body, or a strip too
/// narrow to hold a number.
pub(super) fn margin_labels(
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
pub(super) fn attach_labels(base: &PageText, extra: &PageText) -> PageText {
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
