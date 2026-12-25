//! Bullets of a list read as something else (PLAN 55): Tesseract's English model has no bullet
//! and reads `•` and `▪` as `»`, `=`, `+`, `*`, `°` or `e`. The page image settles it: a line's
//! first sign, alone before its text, that is a small filled disc or square at mid-height. So
//! with dashes: a `–` standing alone is mostly read `—`, and its length on the page tells.

use crate::pipeline::ocr::PageText;
use image::GrayImage;

/// What a bullet is read as.
const READ_AS: &[&str] = &[
    "»", "«", "=", "+", "*", "°", "¢", "®", "©", "·", "¥", ">", "<", "~", "■", "#", "e", "o", "s",
    "=»", "»=", "+»", "°*", "**",
];
/// A bullet's height and width, as shares of the height of the word after it.
const SIZE: std::ops::RangeInclusive<f32> = 0.12..=0.6;
/// The share of its box a disc fills (0.79), and a square (1), less a scan's rough edges.
const FILLED: f32 = 0.7;
const SQUARE: f32 = 0.92;

/// The bullet in the box `[x0, y0, x1, y1]` left of a word, if its ink is one: `•` or `▪`.
fn bullet(image: &GrayImage, [x0, y0, x1, y1]: [f32; 4]) -> Option<&'static str> {
    let (w, h) = image.dimensions();
    let (x0, y0) = (x0.max(0.0) as u32, y0.max(0.0) as u32);
    let (x1, y1) = ((x1.max(0.0) as u32).min(w), (y1.max(0.0) as u32).min(h));
    let ink: Vec<(u32, u32)> = (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| image.get_pixel(x, y).0[0] < 128)
        .collect();
    let (left, right) = (
        ink.iter().map(|p| p.0).min()?,
        ink.iter().map(|p| p.0).max()?,
    );
    let (top, bottom) = (
        ink.iter().map(|p| p.1).min()?,
        ink.iter().map(|p| p.1).max()?,
    );
    let (bw, bh) = ((right - left + 1) as f32, (bottom - top + 1) as f32);
    let height = (y1 - y0) as f32;
    let middle = ((top + bottom) as f32 / 2.0 - y0 as f32) / height;
    let filled = ink.len() as f32 / (bw * bh);
    let is = SIZE.contains(&(bw / height))
        && SIZE.contains(&(bh / height))
        && (0.75..=1.33).contains(&(bw / bh))
        && (0.25..=0.8).contains(&middle)
        && filled >= FILLED;
    is.then_some(if filled >= SQUARE { "▪" } else { "•" })
}

/// Rewrites the page's misread bullets; returns how many.
pub fn bullets(image: &GrayImage, text: &mut PageText) -> usize {
    let mut n = 0;
    for l in text.paragraphs.iter_mut().flat_map(|p| &mut p.lines) {
        let [first, next, ..] = &l.words[..] else {
            continue;
        };
        let height = next.y1 - next.y0;
        if !READ_AS.contains(&&*first.text) || next.x0 - first.x1 < 0.2 * height {
            continue;
        }
        let area = [first.x0 - 0.2 * height, next.y0, next.x0 - 3.0, next.y1];
        if let Some(b) = bullet(image, area) {
            l.words[0].text = b.into();
            n += 1;
        }
    }
    n
}

/// The longest `–`, as a share of the height of the word beside it: half an em against a
/// capital's 0.7 em is 0.7 to 0.8, `—` 1.3 or more.
const SHORT_DASH: f32 = 1.05;

/// Rewrites `—` standing alone as `–` where its ink is that short; returns how many.
pub fn dashes(image: &GrayImage, text: &mut PageText) -> usize {
    let (w, h) = image.dimensions();
    let mut n = 0;
    for l in text.paragraphs.iter_mut().flat_map(|p| &mut p.lines) {
        let Some(height) = crate::pipeline::layout::median(
            l.words
                .iter()
                .filter(|w| w.text.chars().any(char::is_alphanumeric))
                .map(|w| w.y1 - w.y0)
                .collect(),
        ) else {
            continue;
        };
        for word in l.words.iter_mut().filter(|w| w.text == "—") {
            let columns = |x: u32| {
                (word.y0.max(0.0) as u32..(word.y1.max(0.0) as u32 + 1).min(h))
                    .any(|y| image.get_pixel(x, y).0[0] < 128)
            };
            let (x0, x1) = (
                word.x0.max(0.0) as u32,
                (word.x1.max(0.0) as u32 + 1).min(w),
            );
            let inked: Vec<u32> = (x0..x1).filter(|&x| columns(x)).collect();
            if let (Some(a), Some(b)) = (inked.first(), inked.last())
                && ((b - a + 1) as f32) < SHORT_DASH * height
            {
                word.text = "–".into();
                n += 1;
            }
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::ocr::{Line, Paragraph, Word};
    use image::Luma;

    fn read(first: &str, ink: impl Fn(i32, i32) -> bool) -> String {
        // The sign's ink around (30, 30), its line's next word from x 60, 30 pixels high.
        let mut image = GrayImage::from_pixel(200, 60, Luma([255]));
        for (x, y, p) in image.enumerate_pixels_mut() {
            if ink(x as i32 - 30, y as i32 - 30) {
                p.0[0] = 0;
            }
        }
        let word = |t: &str, x0: f32, x1: f32| Word {
            text: t.into(),
            x0,
            y0: 15.0,
            x1,
            y1: 45.0,
            style: Default::default(),
        };
        let mut text = PageText {
            paragraphs: vec![Paragraph {
                lines: vec![Line {
                    words: vec![word(first, 24.0, 36.0), word("definition", 60.0, 180.0)],
                }],
            }],
            ..Default::default()
        };
        bullets(&image, &mut text);
        dashes(&image, &mut text);
        text.paragraphs[0].lines[0].words[0].text.clone()
    }

    #[test]
    fn dashes_by_their_length() {
        // The box is 12 wide in `read`: a dash 11 long beside a word 30 high.
        assert_eq!(read("—", |x, y| x.abs() <= 5 && y.abs() <= 1), "–");
        assert_eq!(read("—", |_, _| false), "—");
    }

    #[test]
    fn bullets_by_their_ink() {
        assert_eq!(read("»", |x, y| x * x + y * y <= 30), "•");
        assert_eq!(read("=", |x, y| x.abs() <= 4 && y.abs() <= 4), "▪");
        // A printed `=`, `+` and `e` stay.
        let equals = |x: i32, y: i32| x.abs() <= 8 && (y.abs() == 3 || y.abs() == 4);
        assert_eq!(read("=", equals), "=");
        assert_eq!(
            read("+", |x, y| x.abs() <= 1 && y.abs() <= 7
                || y.abs() <= 1 && x.abs() <= 7),
            "+"
        );
        assert_eq!(
            read("e", |x, y| (36..=81).contains(&(x * x + y * y))
                || y == 0 && x.abs() < 9),
            "e"
        );
        // A word that is no misread bullet is not looked at.
        assert_eq!(read("1", |x, y| x * x + y * y <= 30), "1");
    }
}
