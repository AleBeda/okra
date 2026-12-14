//! Struck and underlined words of a marked-up document (PLAN phase 16, ADR-0139): an amended
//! claim set or description with annotations strikes deleted text through and underlines
//! inserted text. The lines are found in the page image first: thin horizontal runs of ink far
//! longer than any letter stroke (an `e`'s bar, a `t`'s cross, serifs joined across `nn`). They
//! are erased in a copy that OCR reads (a strike joins the letters and words it crosses:
//! `compact optical` read `eempaet-optical`), and each word OCR finds is then marked by the
//! lines that crossed it: through its middle (struck), under its baseline (underlined). Pure:
//! image and word boxes in, lines, the cleaned image and marks out.

use crate::pipeline::ocr::Word;
use image::{GrayImage, Luma};

/// How a word is marked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mark {
    #[default]
    Plain,
    /// Struck through: deleted text.
    Struck,
    /// Underlined: inserted text.
    Underlined,
}

/// A horizontal line: its row (middle) and columns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rule {
    pub x0: u32,
    pub x1: u32,
    pub y: u32,
    /// Rows thick.
    pub thick: u32,
}

/// Grey below this is ink (annotations are often printed grey: `upon the back layer`).
const INK: u8 = 170;
/// The shortest line, in pixels at 300 dpi (about two short words: a struck or underlined
/// passage crosses the white between words; within a word, serifs or letter tops touching
/// along a row (`see`) make runs of 40–80 pixels, and erasing them spoilt the OCR: `scc`).
const MIN_RUN: u32 = 100;
/// The thickest line, rows.
const MAX_THICK: u32 = 5;

fn ink(image: &GrayImage, x: u32, y: u32) -> bool {
    image.get_pixel(x, y).0[0] < INK
}

/// The page's thin horizontal lines: runs of ink at least `MIN_RUN` long, rows of them one
/// under the other merged, at most `MAX_THICK` rows thick, with mostly white two rows above
/// and below (not a letter's stroke inside a word, nor a filled box).
pub fn rules(image: &GrayImage) -> Vec<Rule> {
    let (w, h) = image.dimensions();
    // Runs per row.
    let mut runs: Vec<(u32, u32, u32)> = Vec::new(); // (y, x0, x1)
    for y in 0..h {
        let mut x = 0;
        while x < w {
            if !ink(image, x, y) {
                x += 1;
                continue;
            }
            let start = x;
            // A gap of one pixel doesn't break a run (a scan's broken line).
            while x < w && (ink(image, x, y) || (x + 1 < w && ink(image, x + 1, y))) {
                x += 1;
            }
            if x - start >= MIN_RUN {
                runs.push((y, start, x - 1));
            }
        }
    }
    // Runs on neighbouring rows overlapping each other: one line.
    let mut lines: Vec<(u32, u32, u32, u32)> = Vec::new(); // (y0, y1, x0, x1)
    for (y, x0, x1) in runs {
        match lines
            .iter_mut()
            .rev()
            .take(64)
            .find(|l| l.1 + 1 >= y && x0 <= l.3 && x1 >= l.2)
        {
            Some(l) => {
                l.1 = y;
                l.2 = l.2.min(x0);
                l.3 = l.3.max(x1);
            }
            None => lines.push((y, y, x0, x1)),
        }
    }
    lines
        .into_iter()
        .filter(|&(y0, y1, x0, x1)| {
            let thick = y1 - y0 + 1;
            if thick > MAX_THICK {
                return false;
            }
            // Mostly white just above and below: a line, not part of a solid shape.
            let white = |y: Option<u32>| {
                y.filter(|&y| y < h).is_none_or(|y| {
                    let inked = (x0..=x1).filter(|&x| ink(image, x, y)).count() as u32;
                    2 * inked < x1 - x0 + 1
                })
            };
            white(y0.checked_sub(2)) && white(Some(y1 + 2))
        })
        .map(|(y0, y1, x0, x1)| Rule {
            x0,
            x1,
            y: (y0 + y1) / 2,
            thick: y1 - y0 + 1,
        })
        .collect()
}

/// The image with `rules` erased (white), for OCR: in each column of a line, its pixels go
/// unless a letter's stroke runs on just above or below it (the stroke crosses the line and
/// keeps its pixels there: erasing whole rows cut the letters of a struck line in two).
pub fn erased(image: &GrayImage, rules: &[Rule]) -> GrayImage {
    let mut out = image.clone();
    let h = out.height();
    for r in rules {
        let half = r.thick / 2 + 1;
        let (top, bottom) = (r.y.saturating_sub(half), (r.y + half).min(h - 1));
        for x in r.x0..=r.x1 {
            let above = top.checked_sub(1).is_some_and(|y| ink(image, x, y));
            let below = bottom + 1 < h && ink(image, x, bottom + 1);
            if above || below {
                continue;
            }
            for y in top..=bottom {
                out.put_pixel(x, y, Luma([255]));
            }
        }
    }
    out
}

/// A born-digital page's strikes and underlines: its thin horizontal vector paths (pixel
/// boxes, `raster::rules`) as lines, exact where the scanned page's must be found in the
/// image; none that meets a vertical one at an end (a table's grid).
pub fn vector_rules(boxes: &[[f32; 4]]) -> Vec<Rule> {
    let vertical = |b: &[f32; 4]| b[2] - b[0] <= 6.0 && b[3] - b[1] > b[2] - b[0];
    let verticals: Vec<&[f32; 4]> = boxes.iter().filter(|b| vertical(b)).collect();
    boxes
        .iter()
        .filter(|b| b[3] - b[1] <= 6.0 && b[2] - b[0] > 3.0 * (b[3] - b[1]).max(1.0))
        .filter(|b| {
            !verticals.iter().any(|v| {
                let ends = (v[0] - b[0]).abs() <= 8.0 || (v[2] - b[2]).abs() <= 8.0;
                ends && v[1] <= b[3] + 8.0 && v[3] >= b[1] - 8.0
            })
        })
        .map(|b| Rule {
            x0: b[0].max(0.0) as u32,
            x1: b[2].max(0.0) as u32,
            y: ((b[1] + b[3]) / 2.0).max(0.0) as u32,
            thick: (b[3] - b[1]).max(1.0) as u32,
        })
        .collect()
}

/// Each word's mark: a line under at least half its width, from a little above the box's
/// bottom (the baseline; a descender's box reaches lower) to a third of its height below,
/// underlines it; one through its middle strikes it through.
pub fn marks(rules: &[Rule], words: &[&Word]) -> Vec<Mark> {
    words
        .iter()
        .map(|w| {
            let h = w.y1 - w.y0;
            let width = w.x1 - w.x0;
            if h <= 0.0 || width <= 0.0 || !w.text.chars().any(char::is_alphanumeric) {
                return Mark::Plain;
            }
            let under = |r: &Rule| {
                let overlap = (r.x1 as f32).min(w.x1) - (r.x0 as f32).max(w.x0);
                overlap >= 0.5 * width
            };
            let y = |r: &Rule| r.y as f32;
            if rules
                .iter()
                .any(|r| under(r) && y(r) >= w.y1 - 0.2 * h && y(r) <= w.y1 + 0.35 * h)
            {
                Mark::Underlined
            } else if rules
                .iter()
                .any(|r| under(r) && y(r) > w.y0 + 0.3 * h && y(r) < w.y1 - 0.2 * h)
            {
                Mark::Struck
            } else {
                Mark::Plain
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_lines_mark_born_digital_words() {
        // A strike through `old`, an underline under `new`, a table's rule meeting a
        // vertical one: not a mark.
        let boxes = [
            [100.0, 128.0, 160.0, 130.0],
            [200.0, 141.0, 260.0, 143.0],
            [400.0, 140.0, 600.0, 142.0],
            [400.0, 100.0, 402.0, 142.0],
        ];
        let rules = vector_rules(&boxes);
        assert_eq!(rules.len(), 2);
        let old = word(100.0, 115.0, 160.0, 140.0);
        let new = word(200.0, 115.0, 260.0, 140.0);
        let cell = word(420.0, 115.0, 480.0, 140.0);
        assert_eq!(
            marks(&rules, &[&old, &new, &cell]),
            [Mark::Struck, Mark::Underlined, Mark::Plain]
        );
    }

    fn word(x0: f32, y0: f32, x1: f32, y1: f32) -> Word {
        Word {
            text: "word".into(),
            x0,
            y0,
            x1,
            y1,
            style: Default::default(),
        }
    }

    /// A white page with letters as short vertical strokes (one every 8 pixels) between
    /// y 20 and 40, serif-like feet 6 pixels wide, and optional horizontal lines.
    fn page(lines: &[u32]) -> GrayImage {
        let mut img = GrayImage::from_pixel(240, 80, Luma([255]));
        for x in (10..150).step_by(8) {
            for y in 20..40 {
                img.put_pixel(x, y, Luma([0]));
                img.put_pixel(x + 1, y, Luma([0]));
            }
            for dx in 0..6 {
                img.put_pixel(x + dx, 39, Luma([0]));
            }
        }
        for &y in lines {
            for x in 10..150 {
                img.put_pixel(x, y, Luma([0]));
            }
        }
        img
    }

    #[test]
    fn lines_through_and_under_words() {
        let w = word(10.0, 20.0, 150.0, 40.0);
        let mark = |lines: &[u32]| marks(&rules(&page(lines)), &[&w])[0];
        assert_eq!(mark(&[]), Mark::Plain);
        assert_eq!(mark(&[43]), Mark::Underlined);
        assert_eq!(mark(&[30]), Mark::Struck);
        // Erased: the letters stay, the line goes.
        let img = page(&[30]);
        let clean = erased(&img, &rules(&img));
        assert!(rules(&clean).is_empty());
        assert_eq!(clean.get_pixel(10, 25).0[0], 0);
    }
}
