//! `--preset accurate`: a patent's drawing sheet read whole by PaddleOCR, for the figure label no
//! other reading found and the reference signs they missed (ADR-0222). Its detector finds short
//! labels among line art that Tesseract's segmentation drops.

use super::turning::Turned;
use crate::pipeline::engines::Engines;
use crate::pipeline::imaging::lineart;
use crate::pipeline::imaging::render::Render;
use crate::pipeline::lang::Lang;
use crate::pipeline::layout;
use crate::pipeline::ocr::{Line, PageText, Paragraph, Word};
use crate::pipeline::patent::drawings;
use crate::pipeline::repair::fixups;
use crate::pipeline::{DPI, Plan, Preset};
use anyhow::Result;
use image::GrayImage;
use image::imageops::{rotate90, rotate270};

/// The least confidence (0–100) in a label or a reference sign.
const SURE: f32 = 70.0;
/// A word read less surely than this leaves its place.
const READ: f32 = 60.0;

/// Reads the sheet `t` whole: a figure label it lacks (turned, when the label stands sideways)
/// and the reference signs it lacks are added to its text. `own`: the PDF's own text on the page.
pub(super) fn sheet(
    engines: &mut Engines,
    plan: &Plan,
    lang: Lang,
    own: Option<&PageText>,
    t: &mut Turned,
) -> Result<()> {
    if !wanted(plan) {
        return Ok(());
    }
    let Some(found) = layout::analyze(&t.text).drawing else {
        return Ok(());
    };
    // Not a page with little text that may be no sheet after all.
    if found.label.is_none() && found.figures.is_empty() && lineart::labels(&t.image).is_none() {
        return Ok(());
    }
    let labelled = !lang.is_latin() // `図1` is no label to the Latin recogniser.
        || t.rotated != 0
        || !found.figures.is_empty()
        || !t.figures.is_empty()
        || own.is_some_and(|own| {
            layout::analyze(own)
                .drawing
                .is_some_and(|d| !d.figures.is_empty())
        });
    let (read, turned) = read(engines, &t.image, labelled)?;
    let mut there = found_in(&read);
    if let Some((turn, image, turned)) = turned {
        if !labelled && figures(&turned) > 0 {
            let mut text = super::sheet::recognize_turned(engines, plan, lang, &image)?;
            fixups::ocr(&mut text);
            there = found_in(&turned);
            *t = Turned {
                image,
                text,
                rotated: turn,
                label: found.label,
                figures: Vec::new(),
            };
        } else {
            there = add(&back(found_in(&turned), turn), &there, |_| true);
        }
    }
    t.text = with_labels(&t.text, there, stays);
    Ok(())
}

/// A born-digital sheet's text with the labels and signs in its pictures, which have no text of
/// their own (Korean and Japanese publications since about 2005).
pub(super) fn digital_sheet(
    engines: &mut Engines,
    plan: &Plan,
    render: &Render,
    index: usize,
    text: &PageText,
) -> Result<Option<PageText>> {
    let Some(found) = layout::analyze(text).drawing.filter(|_| wanted(plan)) else {
        return Ok(None);
    };
    let image = render.image(&plan.path, index)?;
    let (read, turned) = read(engines, &image, !found.figures.is_empty())?;
    let mut there = found_in(&read);
    if let Some((turn, _, turned)) = turned {
        there = add(&back(found_in(&turned), turn), &there, |_| true);
    }
    Ok(Some(with_labels(text, there, |_| true)))
}

fn wanted(plan: &Plan) -> bool {
    plan.options.preset == Preset::Accurate && plan.kind.patent()
}

/// The sheet read as it is and, where that shows text that runs up or down it, turned the way
/// that reads best: for its figure label if it is not `labelled`, and for its reference signs
/// (CN 105266953 B: `106` read `901` in the sheet as it is, under an upright header).
#[allow(clippy::type_complexity)]
fn read(
    engines: &mut Engines,
    image: &GrayImage,
    labelled: bool,
) -> Result<(PageText, Option<(u32, GrayImage, PageText)>)> {
    let read = engines.sheet_labels(image, DPI)?;
    let (words, numerals) = sideways(&read);
    let label = !labelled && figures(&read) == 0;
    if numerals < 3 && !(label && words > 0) {
        return Ok((read, None));
    }
    let mut best: Option<(u32, GrayImage, PageText)> = None;
    let score = |t: &PageText| (label && figures(t) > 0, signs(t).count());
    for turn in [90, 270] {
        let image = if turn == 90 {
            rotate90(image)
        } else {
            rotate270(image)
        };
        let text = engines.sheet_labels(&image, DPI)?;
        if best
            .as_ref()
            .is_none_or(|(_, _, b)| score(&text) > score(b))
        {
            best = Some((turn, image, text));
        }
    }
    Ok((read, best.filter(|(_, _, t)| score(t) > (false, 0))))
}

/// The words of a page turned clockwise by `turn`, in the frame of the page before.
fn back(text: PageText, turn: u32) -> PageText {
    super::turned(text, 360 - turn)
}

/// A line read surely as a figure label and nothing else (`FIG. 3`, `Fig. 5 (continued)`), level.
fn figure(line: &Line) -> Option<String> {
    let tokens: Vec<&str> = line.words.iter().map(|w| w.text.as_str()).collect();
    let (first, last) = (line.words.first()?, line.words.last()?);
    let (label, used) = drawings::figure(&tokens)?;
    let alone = tokens.len() == used || tokens[used].starts_with(['(', '-', '–']);
    let level = last.x1 - first.x0 > first.y1 - first.y0;
    (alone && level && sure(first)).then_some(label)
}

fn sure(w: &Word) -> bool {
    w.style.conf.is_some_and(|c| c >= SURE)
}

fn figures(read: &PageText) -> usize {
    read.lines().filter_map(figure).count()
}

/// Whether a word runs up or down the sheet: taller than wide, two characters by half.
fn on_its_side(w: &Word) -> bool {
    let (width, height) = (w.x1 - w.x0, w.y1 - w.y0);
    match w.text.chars().count() {
        0 | 1 => false,
        2 => height > 1.5 * width,
        _ => height > width,
    }
}

/// The words of three characters or more that run up or down the sheet, and how many of them
/// are numbers (turned the wrong way, `100` and `106` read `001` and `901`).
fn sideways(read: &PageText) -> (usize, usize) {
    let tall = |w: &&Word| w.text.chars().count() >= 3 && on_its_side(w);
    let number = |w: &&Word| {
        let t = bare(w);
        (3..=4).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit())
    };
    (
        read.words().filter(tall).count(),
        read.words().filter(tall).filter(number).count(),
    )
}

/// A word without the lead line or bracket read at its ends (`300→`, `(14)`).
fn bare(w: &Word) -> String {
    w.text
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
        .to_string()
}

/// Two digits or more, perhaps with a letter.
fn sign(t: &str) -> bool {
    drawings::is_capital_sign(t)
        || drawings::is_numeral(t) && t.chars().take_while(char::is_ascii_digit).count() >= 2
}

/// The reference signs read surely, on lines of such alone.
fn signs(read: &PageText) -> impl Iterator<Item = Word> {
    read.lines()
        .filter(|l| l.words.iter().all(|w| sure(w) && sign(&bare(w))))
        .flat_map(|l| &l.words)
        .filter(|w| !on_its_side(w))
        .map(|w| Word {
            text: bare(w),
            ..w.clone()
        })
}

/// The figure labels and the reference signs of a reading, each a line of its own.
fn found_in(read: &PageText) -> PageText {
    let labels = read.lines().filter(|l| figure(l).is_some()).cloned();
    let lines = labels.chain(signs(read).map(|w| Line { words: vec![w] }));
    PageText {
        paragraphs: lines.map(|l| Paragraph { lines: vec![l] }).collect(),
        ..read.clone()
    }
}

/// `text` with what is `found` by the whole reading; without its reference signs where these
/// would change the sheet's number (two can pass for one: `151/151`).
fn with_labels(text: &PageText, mut found: PageText, stays: fn(&Word) -> bool) -> PageText {
    let sheet = |t: &PageText| layout::analyze(t).drawing.map(|d| d.label);
    let number = sheet(text);
    for _ in 0..2 {
        let more = add(text, &found, stays);
        if sheet(&more) == number {
            return more;
        }
        found
            .paragraphs
            .retain(|p| !sign(&bare(&p.lines[0].words[0])));
    }
    text.clone()
}

/// Whether a word of the page's first reading stays where the sheet read whole has a label or a
/// sign: one read surely; of PaddleOCR's, which have no confidence, a sign, one with two letters or
/// a Chinese, Japanese or Korean one (`図11`), unless it runs up or down the sheet.
fn stays(w: &Word) -> bool {
    match w.style.conf {
        Some(c) => c >= READ && w.text.contains(char::is_alphanumeric),
        None => {
            let letters = || w.text.chars().filter(|c| c.is_alphabetic());
            !on_its_side(w)
                && (sign(&bare(w)) || letters().count() >= 2 || letters().any(|c| c > '\u{2E80}'))
        }
    }
}

/// `text` with the lines of `found`, each in place of the words there that do not `stay`.
fn add(text: &PageText, found: &PageText, stays: fn(&Word) -> bool) -> PageText {
    let mut out = text.clone();
    for line in found.lines() {
        let fold = |f: fn(f32, f32) -> f32, v: fn(&Word) -> f32| {
            line.words.iter().map(v).reduce(f).unwrap_or_default()
        };
        let (x0, x1) = (fold(f32::min, |w| w.x0), fold(f32::max, |w| w.x1));
        let (y0, y1) = (fold(f32::min, |w| w.y0), fold(f32::max, |w| w.y1));
        let there = |w: &Word| {
            let x = (w.x1.min(x1) - w.x0.max(x0)).max(0.0);
            let y = (w.y1.min(y1) - w.y0.max(y0)).max(0.0);
            let smaller = ((w.x1 - w.x0) * (w.y1 - w.y0)).min((x1 - x0) * (y1 - y0));
            x * y > 0.3 * smaller.max(1.0)
        };
        if out.words().any(|w| there(w) && stays(w)) {
            continue;
        }
        for l in out.lines_mut() {
            l.words.retain(|w| !there(w));
        }
        out.paragraphs.push(Paragraph {
            lines: vec![line.clone()],
        });
    }
    for p in &mut out.paragraphs {
        p.lines.retain(|l| !l.words.is_empty());
    }
    out.paragraphs.retain(|p| !p.lines.is_empty());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, x: f32, y: f32, conf: f32) -> Word {
        let mut w = Word {
            text: text.to_string(),
            x0: x,
            y0: y,
            x1: x + 20.0 * text.chars().count() as f32,
            y1: y + 30.0,
            style: Default::default(),
        };
        w.style.conf = Some(conf);
        w
    }

    fn page(lines: Vec<Vec<Word>>) -> PageText {
        PageText {
            width: 2480,
            height: 3508,
            confidence: None,
            paragraphs: lines
                .into_iter()
                .map(|words| Paragraph {
                    lines: vec![Line { words }],
                })
                .collect(),
        }
    }

    #[test]
    fn labels_and_signs_take_the_place_of_doubtful_words() {
        let text = page(vec![
            vec![word("12", 100.0, 100.0, 95.0)],
            vec![word("20", 300.0, 100.0, 95.0)],
            vec![word("F1", 900.0, 3000.0, 20.0)],
            vec![word("l4", 500.0, 500.0, 30.0)],
        ]);
        let read = page(vec![
            vec![word("13", 100.0, 100.0, 99.0)],
            vec![
                word("FIG.", 880.0, 3000.0, 98.0),
                word("3A", 970.0, 3000.0, 98.0),
            ],
            vec![word("(14)", 500.0, 500.0, 99.0)],
            vec![word("16", 800.0, 800.0, 50.0)],
            vec![word("7", 900.0, 800.0, 99.0)],
        ]);
        let words = |t: &PageText| t.words().map(|w| w.text.clone()).collect::<Vec<_>>();
        assert_eq!(
            words(&with_labels(&text, found_in(&read), stays)),
            ["12", "20", "FIG.", "3A", "14"]
        );
    }

    #[test]
    fn sideways_signs_are_put_back_where_they_stand() {
        // `106` at (100, 200) of a page turned clockwise: up the side of the page as it is.
        let turned = page(vec![vec![word("106", 100.0, 200.0, 99.0)]]);
        let there = back(found_in(&turned), 90);
        let w = there.words().next().unwrap();
        assert!(on_its_side(w) && (w.x0, w.y1) == (200.0, 2480.0 - 100.0));
        let text = page(vec![
            vec![word("20", 1000.0, 100.0, 95.0)],
            vec![word("30", 1000.0, 400.0, 95.0)],
        ]);
        assert_eq!(with_labels(&text, there, stays).words().count(), 3);
    }

    #[test]
    fn a_figure_label_stands_level_and_alone() {
        let label = |words| figure(&Line { words });
        let fig = |rest: &[&str], conf| {
            let mut words = vec![word("Fig.", 0.0, 0.0, conf), word("5", 90.0, 0.0, conf)];
            for (i, t) in rest.iter().enumerate() {
                words.push(word(t, 130.0 + 100.0 * i as f32, 0.0, conf));
            }
            label(words)
        };
        assert_eq!(fig(&[], 95.0).as_deref(), Some("FIG. 5"));
        assert_eq!(fig(&["(continued)"], 95.0).as_deref(), Some("FIG. 5"));
        assert_eq!(fig(&["shows", "the"], 95.0), None);
        assert_eq!(fig(&[], 40.0), None);
        // Up the side of the sheet.
        let mut tall = word("FIG.5", 0.0, 0.0, 95.0);
        tall.y1 = 300.0;
        assert_eq!(label(vec![tall.clone()]), None);
        assert_eq!(sideways(&page(vec![vec![tall]])), (1, 0));
    }
}
