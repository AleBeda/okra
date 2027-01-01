//! The figure labels of Korean publications (ADR-0222). KIPO prints `도면2a` in slanted type at
//! the left of a drawing sheet, which the Korean recogniser reads as `52`, `5면2` or `2`; PP-OCRv6,
//! which has no Hangul, reads a stray character or two and then the number as printed (`王2a`).

use crate::pipeline::engines::Engines;
use crate::pipeline::layout;
use crate::pipeline::ocr::{Line, PageText, Word};
use anyhow::Result;
use image::GrayImage;
use image::imageops::crop_imm;

/// A label printed and not recognised so surely (0–1): above it, a reference sign (`510`).
const SIGN: f32 = 0.95;

/// Reads the figure labels of a scanned drawing sheet again and puts them right in its text.
pub(super) fn figure_labels(
    engines: &mut Engines,
    image: &GrayImage,
    text: &mut PageText,
) -> Result<()> {
    if layout::analyze(text).drawing.is_none() {
        return Ok(());
    }
    let size = (text.width as f32, text.height as f32);
    let mut lines: Vec<&mut Line> = text.lines_mut().filter(|l| in_place(l, size)).collect();
    let crops: Vec<GrayImage> = lines
        .iter()
        .map(|l| {
            let [x0, y0, x1, y1] = extent(l);
            let (x, y) = ((x0 - 14.0).max(0.0), (y0 - 8.0).max(0.0));
            let (w, h) = (x1 + 14.0 - x, y1 + 8.0 - y);
            crop_imm(image, x as u32, y as u32, w as u32, h as u32).to_image()
        })
        .collect();
    if crops.is_empty() {
        return Ok(());
    }
    let read = engines.read_lines_scored(&crops, true)?;
    for (line, (read, sure)) in lines.iter_mut().zip(read) {
        if let Some(n) = number(&read).filter(|_| sure < SIGN) {
            let [x0, y0, x1, y1] = extent(line);
            line.words = vec![Word {
                text: format!("도면{n}"),
                x0,
                y0,
                x1,
                y1,
                style: line.words[0].style,
            }];
        }
    }
    Ok(())
}

fn extent(line: &Line) -> [f32; 4] {
    line.words
        .iter()
        .fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, w| {
            [
                b[0].min(w.x0),
                b[1].min(w.y0),
                b[2].max(w.x1),
                b[3].max(w.y1),
            ]
        })
}

/// Whether a line is where the labels stand and of their size, on a page of `width` by `height`
/// (measured on 38 publications of 1999 to 2024).
fn in_place(line: &Line, (width, height): (f32, f32)) -> bool {
    if line.words.is_empty() {
        return false;
    }
    let [x0, y0, x1, y1] = extent(line);
    (0.085..0.145).contains(&(x0 / width))
        && y0 > 0.06 * height
        && (0.04..0.085).contains(&((x1 - x0) / width))
        && (0.018..0.027).contains(&((y1 - y0) / height))
}

/// The number in a label read by PP-OCRv6: after what it makes of `도` (`王`, `至`, `E`, `5` …)
/// and sometimes of `면` (`到`, `图`, `电`, or `9` and `0`, with which no figure's number starts
/// when digits follow): `王2a`, `至到6b`, `595`, `E91g`.
fn number(read: &str) -> Option<String> {
    let rest = read
        .trim()
        .strip_prefix(|c: char| "王至三星呈E5".contains(c))?;
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    let mut chars = rest.chars();
    let first = chars.next();
    let n = match first? {
        '0' | '9' if digit(chars.clone().next()) => chars.as_str(),
        c if !c.is_ascii_digit() => chars.as_str(),
        _ => rest,
    };
    let digits = n.chars().take_while(char::is_ascii_digit).count();
    let suffix = &n[digits..];
    ((1..=2).contains(&digits)
        && !n.starts_with('0')
        && suffix.len() <= 1
        && suffix.chars().all(|c| c.is_ascii_lowercase()))
    .then(|| n.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_number_after_what_stands_for_the_word() {
        for (read, n) in [
            ("王2a", "2a"),
            ("至10a", "10a"),
            ("至到6b", "6b"),
            ("E9b", "9b"),
            ("E91g", "1g"),
            ("595", "5"),
            ("59b", "9b"),
            ("511", "11"),
            ("501c", "1c"),
            ("三94", "4"),
            ("EW1h", "1h"),
        ] {
            assert_eq!(number(read).as_deref(), Some(n), "{read}");
        }
        for read in ["三", "5", "102", "4700：", "王gla", "", "51400", "E"] {
            assert_eq!(number(read), None, "{read}");
        }
    }

    #[test]
    fn labels_stand_at_the_left() {
        let line = |b: [f32; 4]| Line {
            words: vec![Word {
                text: "52".into(),
                x0: b[0],
                y0: b[1],
                x1: b[2],
                y1: b[3],
                style: Default::default(),
            }],
        };
        let page = (2480.0, 3508.0);
        assert!(in_place(&line([252.0, 315.0, 405.0, 383.0]), page));
        // A reference sign in the drawing, and a small one at the left.
        assert!(!in_place(&line([1135.0, 422.0, 1290.0, 490.0]), page));
        assert!(!in_place(&line([284.0, 1469.0, 388.0, 1531.0]), page));
    }
}
