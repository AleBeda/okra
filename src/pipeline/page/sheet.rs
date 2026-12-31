//! A patent's drawing sheets read (ADR-0219): their labels apart from the line art, and the
//! reference signs that reading skipped looked at again one by one.

use super::turning::numerals_only;
use crate::pipeline::engines::Engines;
use crate::pipeline::imaging::lineart;
use crate::pipeline::lang::Lang;
use crate::pipeline::layout;
use crate::pipeline::ocr::{self, Line, PageText, Paragraph, Style, Word};
use crate::pipeline::patent::drawings;
use crate::pipeline::repair::fixups;
use crate::pipeline::{DPI, Plan, Preset};
use anyhow::Result;
use image::imageops::replace;
use image::{GrayImage, Luma};

/// A word read less surely than this leaves its place to a second look.
const READ: f32 = 60.0;
/// The confidence (0–1) in a reference sign read at the second look.
const SURE: f32 = 0.7;
/// More groups of letters than this are no reference signs but shading or a photograph: over the
/// corpus such sheets gave 5 signs in 11 second looks, each longer than the page's own reading.
const MOST: usize = 80;

/// A patent's drawing sheet, by its ink: its labels alone.
fn labels(plan: &Plan, lang: Lang, image: &GrayImage) -> Option<GrayImage> {
    (plan.kind.patent() && lang.is_latin())
        .then(|| lineart::labels(image))
        .flatten()
}

/// Whether `recognize` reads the page as a drawing sheet.
pub(super) fn is_one(plan: &Plan, lang: Lang, image: &GrayImage) -> bool {
    labels(plan, lang, image).is_some()
}

/// The page read by OCR: a drawing sheet, by its ink, without its line art and in sparse mode.
/// Its reference signs stand alone, where automatic segmentation drops most of them, and there
/// are no lines to read as letters. Without a figure or sheet label it may be a table or a
/// form: read as it is too, and a sheet only if that reading is one.
pub(super) fn recognize(
    engines: &mut Engines,
    plan: &Plan,
    lang: Lang,
    image: &GrayImage,
) -> Result<PageText> {
    let Some(labels) = read_labels(engines, plan, lang, image)? else {
        return engines.recognize(lang, image, DPI);
    };
    if let Some(d) = layout::analyze(&labels).drawing
        && (!d.figures.is_empty() || drawings::label_at_edge(&labels))
    {
        return Ok(labels);
    }
    let text = engines.recognize(lang, image, DPI)?;
    Ok(match layout::analyze(&text).drawing {
        // Its numerals alone: it may be a page of text whose chemical structures would leave
        // their letters among the paragraphs (US 2018/0028694 A1).
        Some(_) => ocr::merge_new_words(&text, &numerals_only(&labels)),
        None => text,
    })
}

/// The page read turned, to see which way is up: a sheet's labels alone, whatever they are (the
/// wrong way they are none).
pub(super) fn recognize_turned(
    engines: &mut Engines,
    plan: &Plan,
    lang: Lang,
    image: &GrayImage,
) -> Result<PageText> {
    match read_labels(engines, plan, lang, image)? {
        Some(labels) => Ok(labels),
        None => engines.recognize(lang, image, DPI),
    }
}

/// A drawing sheet's labels read without its line art; `None` if the page is no sheet by its
/// ink.
fn read_labels(
    engines: &mut Engines,
    plan: &Plan,
    lang: Lang,
    image: &GrayImage,
) -> Result<Option<PageText>> {
    let Some(labels) = labels(plan, lang, image) else {
        return Ok(None);
    };
    let mut read = engines.recognize_sparse(lang, &labels, DPI)?;
    if let Some(read) = &mut read {
        fixups::ocr(read);
    }
    Ok(read)
}

/// On a drawing sheet, the groups of letters that look like a reference sign and that no word
/// covers, or only a doubtful one, read again; with `--preset accurate` by PaddleOCR, after two
/// more readings of the page.
pub(super) fn skipped_signs(
    engines: &mut Engines,
    plan: &Plan,
    lang: Lang,
    image: &GrayImage,
    text: &mut PageText,
) -> Result<()> {
    if !plan.kind.patent() || !lang.is_latin() {
        return Ok(());
    }
    let Some(sheet) = layout::analyze(text).drawing else {
        return Ok(());
    };
    // Not a page with little text that may be no sheet after all.
    if sheet.label.is_none() && sheet.figures.is_empty() && !is_one(plan, lang, image) {
        return Ok(());
    }
    let accurate = plan.options.preset == Preset::Accurate;
    let mut more = text.clone();
    if accurate {
        let alone = lineart::letters(image);
        let readings = [
            Some(engines.recognize(lang, &alone, DPI)?),
            engines.recognize_sparse(lang, image, DPI)?,
        ];
        for mut read in readings.into_iter().flatten() {
            fixups::ocr(&mut read);
            more = ocr::merge_new_words(&more, &numerals_only(&read));
        }
    }
    let read: Vec<[f32; 4]> = more
        .words()
        .filter(|w| w.style.conf.is_none_or(|c| c >= READ))
        .filter(|w| w.text.contains(char::is_alphanumeric))
        .map(|w| [w.x0, w.y0, w.x1, w.y1])
        .collect();
    let (boxes, crops): (Vec<_>, Vec<_>) = lineart::signs(image, &read).into_iter().unzip();
    let signs = if crops.is_empty() || crops.len() > MOST {
        Vec::new()
    } else if accurate {
        engines.read_lines_scored(&crops, true).unwrap_or_default()
    } else {
        side_by_side(engines, lang, &crops)?
    };
    for ([x0, y0, x1, y1], (sign, sure)) in boxes.into_iter().zip(signs) {
        let sign = sign.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'');
        let digits = sign.chars().take_while(char::is_ascii_digit).count();
        if sure < SURE || digits < 2 || !drawings::is_numeral(sign) {
            continue;
        }
        // In place of the doubtful words there.
        for l in more.lines_mut() {
            l.words.retain(|w| {
                let (x, y) = ((w.x0 + w.x1) / 2.0, (w.y0 + w.y1) / 2.0);
                !(x0 <= x && x <= x1 && y0 <= y && y <= y1)
            });
        }
        let word = Word {
            text: sign.to_string(),
            x0,
            y0,
            x1,
            y1,
            style: Style {
                conf: Some(100.0 * sure),
                ..Style::default()
            },
        };
        more.paragraphs.push(Paragraph {
            lines: vec![Line { words: vec![word] }],
        });
    }
    for p in &mut more.paragraphs {
        p.lines.retain(|l| !l.words.is_empty());
    }
    more.paragraphs.retain(|p| !p.lines.is_empty());
    // Still the same sheet: two numerals can pass for a sheet label (`151/151`).
    if layout::analyze(&more)
        .drawing
        .is_some_and(|d| d.label == sheet.label)
    {
        *text = more;
    }
    Ok(())
}

/// Each of `signs` read, with its confidence (0–1): all in one picture, a wide space apart, in
/// one short reading (a reading each, or PaddleOCR's model, takes longer than the page did).
fn side_by_side(
    engines: &mut Engines,
    lang: Lang,
    signs: &[GrayImage],
) -> Result<Vec<(String, f32)>> {
    const SPACE: u32 = 50;
    const WIDTH: u32 = 1200;
    let (mut x, mut y, mut row) = (SPACE, SPACE, 0);
    let mut at = Vec::new();
    for s in signs {
        let (w, h) = s.dimensions();
        if x + w + SPACE > WIDTH && x > SPACE {
            (x, y, row) = (SPACE, y + row + SPACE, 0);
        }
        at.push((x, y));
        x += w + SPACE;
        row = row.max(h);
    }
    let mut all = GrayImage::from_pixel(WIDTH, y + row + SPACE, Luma([255]));
    for (s, &(x, y)) in signs.iter().zip(&at) {
        replace(&mut all, s, x.into(), y.into());
    }
    let read = engines
        .recognize_sparse(lang, &all, DPI)?
        .unwrap_or_default();
    let words: Vec<&Word> = read.words().collect();
    let of = |(s, &(x, y)): (&GrayImage, &(u32, u32))| {
        let (x0, x1) = (x as f32, (x + s.width()) as f32);
        let (y0, y1) = (y as f32, (y + s.height()) as f32);
        let inside: Vec<&&Word> = words
            .iter()
            .filter(|w| {
                let (cx, cy) = ((w.x0 + w.x1) / 2.0, (w.y0 + w.y1) / 2.0);
                x0 < cx && cx < x1 && y0 < cy && cy < y1
            })
            .collect();
        match inside[..] {
            [w] => (w.text.clone(), w.style.conf.unwrap_or(0.0) / 100.0),
            _ => (String::new(), 0.0),
        }
    };
    Ok(signs.iter().zip(&at).map(of).collect())
}
