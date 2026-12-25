//! Landscape drawing sheets, scanned sideways (ADR-0020).

use crate::pipeline::ocr::{self, PageText};
use crate::pipeline::patent;

/// A page that is mostly a halftone photograph: smoothed, at least a quarter of it mid-grey
/// (a line drawing's strokes blur into a few per cent; PLAN 33).
pub(super) fn halftone(image: &image::GrayImage) -> bool {
    let small = image::imageops::resize(
        image,
        (image.width() / 4).max(1),
        (image.height() / 4).max(1),
        image::imageops::FilterType::Triangle,
    );
    let mid = small
        .pixels()
        .filter(|p| (48..=208).contains(&p.0[0]))
        .count();
    4 * mid >= small.pixels().len()
}

/// The words of `text` read surely as reference numerals: two to four digits, perhaps in
/// brackets, at confidence 90 or more (a halftone's dots read as `7`, `2%` below that).
pub(super) fn sure_numerals(text: &PageText) -> usize {
    text.paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .flat_map(|l| &l.words)
        .filter(|w| {
            let digits = w.text.trim_matches(['(', ')']);
            (2..=4).contains(&digits.len())
                && digits.chars().all(|c| c.is_ascii_digit())
                && w.style.conf.is_some_and(|c| c >= 90.0)
        })
        .count()
}

/// A page's reference numerals alone (`10`, `110a`), each a line of its own: two digits
/// or more, read with some confidence (a lone `3` or `4` is mostly a speck or a hatching),
/// on lines of numerals only (not a header's date, `Apr. 11, 2000 Sheet 1 of 11`).
pub(super) fn numerals_only(text: &PageText) -> PageText {
    // A numeral in brackets, `(310)`, as printed beside a photograph, is the numeral (also
    // with one bracket lost: `310)`).
    let bare = |t: &str| -> String {
        let t = t.strip_prefix('(').unwrap_or(t);
        t.strip_suffix(')').unwrap_or(t).to_string()
    };
    let words: Vec<ocr::Word> = text
        .paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .filter(|l| {
            l.words
                .iter()
                .all(|w| patent::drawings::is_numeral(&bare(&w.text)))
        })
        .flat_map(|l| &l.words)
        .filter(|w| {
            let t = bare(&w.text);
            patent::drawings::is_numeral(&t)
                && t.chars().take_while(char::is_ascii_digit).count() >= 2
                && w.style.conf.is_some_and(|c| c >= 60.0)
        })
        .map(|w| ocr::Word {
            text: bare(&w.text),
            ..w.clone()
        })
        .collect();
    PageText {
        paragraphs: words
            .into_iter()
            .map(|w| ocr::Paragraph {
                lines: vec![ocr::Line { words: vec![w] }],
            })
            .collect(),
        ..text.clone()
    }
}

/// Below this orientation confidence, Tesseract's OSD can't tell (a landscape drawing
/// with an upright header read 0° at 0.88).
pub(super) const OSD_SURE: f32 = 2.0;

/// `text` in the frame of its page turned clockwise by `turn` (0, 90 or 270; the image turned
/// by `rotate90` or `rotate270`): each word's box moved, the reading order kept.
pub(super) fn turned(mut text: PageText, turn: u32) -> PageText {
    let (w, h) = (text.width as f32, text.height as f32);
    if turn != 90 && turn != 270 {
        return text;
    }
    for word in text
        .paragraphs
        .iter_mut()
        .flat_map(|p| &mut p.lines)
        .flat_map(|l| &mut l.words)
    {
        let (x0, y0, x1, y1) = (word.x0, word.y0, word.x1, word.y1);
        (word.x0, word.y0, word.x1, word.y1) = if turn == 90 {
            (h - y1, x0, h - y0, x1)
        } else {
            (y0, w - x1, y1, w - x0)
        };
    }
    (text.width, text.height) = (text.height, text.width);
    text
}

/// Words a reader can use (at least three letters or digits, one a letter): what a page
/// read the right way up has more of than one read sideways.
pub(super) fn real_words(t: &PageText) -> usize {
    t.paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .flat_map(|l| &l.words)
        .filter(|w| {
            let alnum = w.text.chars().filter(|c| c.is_alphanumeric()).count();
            alnum >= 3 && w.text.chars().any(char::is_alphabetic)
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_halftones_sure_numerals() {
        let word = |t: &str, conf: f32| ocr::Word {
            text: t.into(),
            x0: 0.0,
            y0: 0.0,
            x1: 1.0,
            y1: 1.0,
            style: ocr::Style {
                conf: Some(conf),
                ..Default::default()
            },
        };
        // WO 2016/001908 sheet 3/7 read sparse: its labels, and its dots read as numbers.
        let words = [
            word("7", 82.0),
            word("57", 50.0),
            word("310)", 92.0),
            word("320", 96.0),
            word("7%", 73.0),
            word("330", 96.0),
            word("340", 96.0),
            word("2016", 95.0),
            word("12345", 95.0),
            word("74", 56.0),
        ];
        let text = PageText {
            width: 100,
            height: 100,
            paragraphs: vec![ocr::Paragraph {
                lines: words
                    .into_iter()
                    .map(|w| ocr::Line { words: vec![w] })
                    .collect(),
            }],
            confidence: None,
        };
        // `2016` counts too: a year in the header is read upright and turned alike.
        assert_eq!(sure_numerals(&text), 5);
        // The labels kept as numerals, `310)` without the bracket OCR left of `(310)`.
        let kept: Vec<String> = numerals_only(&text)
            .paragraphs
            .iter()
            .flat_map(|p| &p.lines)
            .flat_map(|l| &l.words)
            .map(|w| w.text.clone())
            .collect();
        assert_eq!(kept, ["310", "320", "330", "340", "2016"]);
    }

    #[test]
    fn a_turned_sheets_own_text_follows_the_image() {
        let word = |x0, y0, x1, y1| ocr::Word {
            text: "EP".into(),
            x0,
            y0,
            x1,
            y1,
            style: Default::default(),
        };
        let text = PageText {
            width: 100,
            height: 200,
            paragraphs: vec![ocr::Paragraph {
                lines: vec![ocr::Line {
                    words: vec![word(10.0, 5.0, 30.0, 15.0)],
                }],
            }],
            confidence: None,
        };
        let w = |t: &PageText| {
            let w = &t.paragraphs[0].lines[0].words[0];
            (t.width, t.height, [w.x0, w.y0, w.x1, w.y1])
        };
        // Turned clockwise (`rotate90`): the top edge becomes the right edge.
        assert_eq!(
            w(&turned(text.clone(), 90)),
            (200, 100, [185.0, 10.0, 195.0, 30.0])
        );
        // Counter-clockwise (`rotate270`): the top edge becomes the left edge.
        assert_eq!(
            w(&turned(text.clone(), 270)),
            (200, 100, [5.0, 70.0, 15.0, 90.0])
        );
        assert_eq!(turned(text.clone(), 0), text);
    }
}
