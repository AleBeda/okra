//! Lines of a text page that automatic segmentation dropped: a paragraph's short last line
//! (`(11)”` alone) most of all. Its ink is there, under a line that was read and at the left
//! edge of its paragraph, with no word on it; that strip alone is read again.

use crate::pipeline::DPI;
use crate::pipeline::engines::Engines;
use crate::pipeline::lang::Lang;
use crate::pipeline::layout::median;
use crate::pipeline::ocr::{Line, PageText, Word};
use crate::pipeline::repair::fixups;
use anyhow::Result;
use image::GrayImage;

/// A line's height, as a share of the height of the words above it.
const HEIGHT: std::ops::RangeInclusive<f32> = 0.6..=1.5;
/// The least mean confidence of the second reading's words, and of a single letter or digit.
const SURE: f32 = 60.0;
const SURE_ALONE: f32 = 90.0;

/// Reads the lost lines again and puts them in their paragraphs.
pub(super) fn lines(
    engines: &mut Engines,
    lang: Lang,
    image: &GrayImage,
    text: &mut PageText,
) -> Result<()> {
    for (p, l, [x0, y0, x1, y1]) in unread(image, text).into_iter().rev() {
        let pad = (y1 - y0) / 2 + 4;
        let (left, top) = (x0.saturating_sub(pad), y0.saturating_sub(pad));
        // Only the strip's own ink: the padding would take in the lines above and below.
        let mut strip =
            GrayImage::from_pixel(x1 - x0 + 2 * pad, y1 - y0 + 2 * pad, image::Luma([255]));
        let ink = image::imageops::crop_imm(image, x0, y0, x1 - x0, y1 - y0).to_image();
        image::imageops::replace(&mut strip, &ink, (x0 - left).into(), (y0 - top).into());
        let Some(mut read) = engines.recognize_block(lang, &strip, DPI)? else {
            continue;
        };
        fixups::ocr(&mut read);
        let words: Vec<Word> = read
            .words()
            .cloned()
            .map(|mut w| {
                (w.x0, w.x1) = (w.x0 + left as f32, w.x1 + left as f32);
                (w.y0, w.y1) = (w.y0 + top as f32, w.y1 + top as f32);
                w
            })
            .collect();
        if read.lines().count() == 1 && sure(&words) {
            text.paragraphs[p].lines.insert(l + 1, Line { words });
        }
    }
    Ok(())
}

/// Whether the second reading is text: letters or digits, read well on the whole; a single one
/// (`C.` after `at a temperature of about -30°`) read very well.
fn sure(words: &[Word]) -> bool {
    let signs = words.iter().flat_map(|w| w.text.chars());
    let read: f32 = words.iter().map(|w| w.style.conf.unwrap_or(0.0)).sum();
    let least = match signs.filter(|c| c.is_alphanumeric()).count() {
        0 => return false,
        1 => SURE_ALONE,
        _ => SURE,
    };
    read >= least * words.len() as f32
}

/// The boxes `[x0, y0, x1, y1]` of ink like a line's that no word covers, with the paragraph
/// and the line each stands under.
fn unread(image: &GrayImage, text: &PageText) -> Vec<(usize, usize, [u32; 4])> {
    let (width, height) = image.dimensions();
    let words: Vec<&Word> = text.words().collect();
    let mut out = Vec::new();
    for (pi, p) in text.paragraphs.iter().enumerate() {
        let left = p
            .lines
            .iter()
            .filter_map(|l| l.words.first())
            .map(|w| w.x0)
            .fold(f32::MAX, f32::min);
        for (li, l) in p.lines.iter().enumerate() {
            let read = l
                .words
                .iter()
                .filter(|w| w.text.chars().any(char::is_alphanumeric));
            let Some(h) = median(read.map(|w| w.y1 - w.y0).collect()) else {
                continue;
            };
            let (Some(last), true) = (l.words.last(), l.words.len() >= 3) else {
                continue;
            };
            // From this line to the next text under it, at most two lines further.
            let bottom = median(l.words.iter().map(|w| w.y1).collect()).unwrap_or(0.0);
            let right = last.x1;
            let next = words
                .iter()
                .filter(|w| w.x0 < right && w.x1 > left - h && w.y0 > bottom - 0.3 * h)
                .map(|w| w.y0)
                .fold(bottom + 3.5 * h, f32::min);
            if next < bottom + 1.2 * h {
                continue;
            }
            let (x0, x1) = ((left - h).max(0.0) as u32, (right as u32 + 1).min(width));
            let (y0, y1) = ((bottom + 0.3 * h) as u32, (next as u32).min(height));
            if let Some(b) = band(image, [x0, y0, x1, y1], h, left) {
                out.push((pi, li, b));
            }
        }
    }
    out
}

/// The first band of ink rows in the box that is as high as a line of height `h` and starts at
/// `left`, with no wide gap in it.
fn band(image: &GrayImage, [x0, y0, x1, y1]: [u32; 4], h: f32, left: f32) -> Option<[u32; 4]> {
    let dark = |x: u32, y: u32| image.get_pixel(x, y).0[0] < 128;
    let inked = |y: u32| (x0..x1).any(|x| dark(x, y));
    // Past what hangs down from the line above.
    let start = (y0..y1).find(|&y| !inked(y))?;
    let top = (start..y1).find(|&y| inked(y))?;
    let bottom = (top..y1).find(|&y| !inked(y))?;
    if !HEIGHT.contains(&((bottom - top) as f32 / h)) {
        return None;
    }
    let columns: Vec<u32> = (x0..x1)
        .filter(|&x| (top..bottom).any(|y| dark(x, y)))
        .collect();
    let (&a, &b) = (columns.first()?, columns.last()?);
    let whole = columns.windows(2).all(|p| (p[1] - p[0]) as f32 <= 1.5 * h);
    let placed = (a as f32 - left).abs() < 0.5 * h && (b - a) as f32 >= h;
    (whole && placed).then_some([a, top, b + 1, bottom])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::ocr::Paragraph;
    use image::Luma;

    #[test]
    fn a_last_line_no_word_covers() {
        let word = |i: u32, y0: f32| Word {
            text: "words".into(),
            x0: 100.0 + 120.0 * i as f32,
            y0,
            x1: 200.0 + 120.0 * i as f32,
            y1: y0 + 30.0,
            style: Default::default(),
        };
        let line = |y0: f32| Line {
            words: (0..4).map(|i| word(i, y0)).collect(),
        };
        let paragraph = |y0: f32| Paragraph {
            lines: vec![line(y0), line(y0 + 45.0)],
        };
        // Two paragraphs, 90 pixels between them, and ink at `x`, `wide` and `high`, there.
        let found = |x: u32, wide: u32, high: u32| {
            let mut image = GrayImage::from_pixel(800, 400, Luma([255]));
            for (x, y) in (x..x + wide).flat_map(|x| (190..190 + high).map(move |y| (x, y))) {
                image.put_pixel(x, y, Luma([0]));
            }
            let text = PageText {
                paragraphs: vec![paragraph(100.0), paragraph(260.0)],
                ..Default::default()
            };
            unread(&image, &text)
        };
        assert_eq!(found(100, 80, 30), [(0, 1, [100, 190, 180, 220])]);
        // A rule, a speck, a formula set in the middle.
        assert_eq!(found(100, 400, 4), []);
        assert_eq!(found(100, 20, 25), []);
        assert_eq!(found(300, 80, 30), []);
    }
}
