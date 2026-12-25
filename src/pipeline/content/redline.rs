//! Struck and underlined words of a marked-up document (PLAN phase 16, ADR-0139): an amended
//! claim set or description with annotations strikes deleted text through and underlines
//! inserted text. The lines are found in the page image first: thin horizontal runs of ink far
//! longer than any letter stroke (an `e`'s bar, a `t`'s cross, serifs joined across `nn`). They
//! are erased in a copy that OCR reads (a strike joins the letters and words it crosses:
//! `compact optical` read `eempaet-optical`), and each word OCR finds is then marked by the
//! lines that crossed it: through its middle (struck), under its baseline (underlined). Pure:
//! image and word boxes in, lines, the cleaned image and marks out.

use crate::pipeline::ocr::Word;
use crate::pipeline::repair::{subscripts::components, vocabulary::english};
use image::{GrayImage, Luma};
use std::collections::HashSet;

/// How a word is marked.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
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
/// The rows looked at above and below a line, to tell an underline (little ink below it:
/// descenders) from a strike-through: about half an `x` high.
const BAND: u32 = 10;
/// The share of an underline's columns where a letter's stroke ends on it, from which it lies
/// at the letters' feet: 0.07–0.09 measured there, 0.04 at most where only commas reach it.
const FEET: f32 = 0.055;

fn ink(image: &GrayImage, x: u32, y: u32) -> bool {
    image.get_pixel(x, y).0[0] < INK
}

/// Strokes whose darkest pixel lies between these are light grey print: darker ones OCR reads
/// as they are (a coloured insertion at 133 of 255), lighter ones are the paper's tint.
const LIGHT: (u8, u8) = (140, 205);
/// A page has light grey print from this many letters of it, each at least this many pixels
/// high: 20 a page or more where there is some, none on black and white scans, whose light
/// pixels are the smoothed edges and loose dots of black print.
const LETTERS: usize = 10;
const LETTER_HEIGHT: u32 = 15;
/// How far a stroke's darkest pixel is looked for, pixels each way.
const STROKE: u32 = 2;

/// How many letters' worth of strokes have nothing dark in them: a struck line's letters hang
/// together by its strike, one stroke many letters wide.
fn light_letters(image: &GrayImage) -> usize {
    let mut print = image.clone();
    for p in print.pixels_mut() {
        p.0[0] = if p.0[0] < 230 { 0 } else { 255 };
    }
    components(&print)
        .into_iter()
        .filter(|&(x0, y0, x1, y1)| {
            let darkest = (y0..y1)
                .flat_map(|y| (x0..x1).map(move |x| image.get_pixel(x, y).0[0]))
                .min();
            y1 - y0 >= LETTER_HEIGHT && darkest.is_some_and(|d| d > LIGHT.0 && d < LIGHT.1)
        })
        .map(|(x0, y0, x1, y1)| (x1 - x0).div_ceil(y1 - y0) as usize)
        .sum()
}

/// The image with its light grey strokes darkened to black, `None` when it has none: the
/// Register prints a coloured insertion light grey (`(140)` at 160 of 255), and OCR's one
/// threshold for the page takes it for paper. Each pixel is stretched by the darkest one around
/// it, so black text and its smoothed edges stay as they are.
pub fn darkened(image: &GrayImage) -> Option<GrayImage> {
    if light_letters(image) < LETTERS {
        return None;
    }
    let (w, h) = image.dimensions();
    let raw = image.as_raw();
    let at = |x: u32, y: u32| raw[(y * w + x) as usize];
    let mut out = None;
    for y in 0..h {
        for x in 0..w {
            let v = at(x, y);
            if v <= LIGHT.0 || v >= 250 {
                continue;
            }
            let darkest = (y.saturating_sub(STROKE)..=(y + STROKE).min(h - 1))
                .flat_map(|y| {
                    (x.saturating_sub(STROKE)..=(x + STROKE).min(w - 1)).map(move |x| (x, y))
                })
                .map(|(x, y)| at(x, y))
                .min()
                .unwrap_or(v);
            if darkest > LIGHT.0 && darkest < LIGHT.1 {
                let stretched = (255 - v as u32) * 255 / (255 - darkest as u32);
                out.get_or_insert_with(|| image.clone()).put_pixel(
                    x,
                    y,
                    Luma([255 - stretched as u8]),
                );
            }
        }
    }
    out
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
/// keeps its pixels there: erasing whole rows cut the letters of a struck line in two). Of an
/// underline right at the letters' feet only the strokes that cross it stay (descenders): the
/// feet would leave dots and dashes under the word, for which Tesseract lost whole lines. Of
/// one a little lower, only the tails of commas and semicolons reach it: they stay.
pub fn erased(image: &GrayImage, rules: &[Rule]) -> GrayImage {
    let mut out = image.clone();
    let h = out.height();
    for r in rules {
        let half = r.thick / 2 + 1;
        let (top, bottom) = (r.y.saturating_sub(half), (r.y + half).min(h - 1));
        let band = |rows: std::ops::Range<u32>| {
            rows.flat_map(|y| (r.x0..=r.x1).map(move |x| (x, y)))
                .filter(|&(x, y)| ink(image, x, y))
                .count()
        };
        let inked = |y: Option<u32>, x| y.is_some_and(|y| y < h && ink(image, x, y));
        let ending = (r.x0..=r.x1)
            .filter(|&x| inked(top.checked_sub(1), x) && !inked(Some(bottom + 1), x))
            .count();
        let at_feet = 4 * band(bottom + 1..(bottom + 1 + BAND).min(h))
            < band(top.saturating_sub(BAND)..top)
            && ending as f32 >= FEET * (r.x1 - r.x0 + 1) as f32;
        for x in r.x0..=r.x1 {
            let above = inked(top.checked_sub(1), x);
            let below = inked(Some(bottom + 1), x);
            if (above && below) || (!at_feet && (above || below)) {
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

/// The rules that end where the words they mark end, within a letter's height: an
/// underline or a strike-through. A form's field lines and a table's rules run past their
/// words (`European application ______`); an office or party document keeps only these
/// (owner, 2026-12-22).
pub fn fitted(rules: &[Rule], words: &[&Word]) -> Vec<Rule> {
    // The words a rule may mark.
    let covered = |r: &Rule| -> Vec<&Word> {
        let y = r.y as f32;
        words
            .iter()
            .filter(|w| {
                let (h, width) = (w.y1 - w.y0, w.x1 - w.x0);
                let overlap = (r.x1 as f32).min(w.x1) - (r.x0 as f32).max(w.x0);
                h > 0.0
                    && width > 0.0
                    && w.text.chars().any(char::is_alphanumeric)
                    && overlap >= 0.5 * width
                    && y > w.y0 + 0.3 * h
                    && y <= w.y1 + 0.35 * h
            })
            .copied()
            .collect()
    };
    let marked: Vec<Vec<&Word>> = rules.iter().map(covered).collect();
    rules
        .iter()
        .zip(&marked)
        .filter(|(r, covered)| {
            // At least a short word: a logo or a stamp OCR reads as `b)` or `W` is none.
            let letters: usize = covered
                .iter()
                .map(|w| w.text.chars().filter(|c| c.is_alphabetic()).count())
                .sum();
            if letters < 3 {
                return false;
            }
            let Some(h) =
                crate::pipeline::layout::median(covered.iter().map(|w| w.y1 - w.y0).collect())
            else {
                return false;
            };
            let x0 = covered.iter().map(|w| w.x0).fold(f32::INFINITY, f32::min);
            let x1 = covered
                .iter()
                .map(|w| w.x1)
                .fold(f32::NEG_INFINITY, f32::max);
            // A box's edge has a twin of the same length above or below it that marks no
            // words (a form's boxed code, `MKEY`); a justified paragraph's struck lines are
            // of the same length too, each through its own words.
            let boxed = rules.iter().zip(&marked).any(|(o, on)| {
                o != *r
                    && on.is_empty()
                    && (o.x0 as f32 - r.x0 as f32).abs() <= h
                    && (o.x1 as f32 - r.x1 as f32).abs() <= h
                    && (o.y as f32 - r.y as f32).abs() <= 2.5 * h
            });
            !boxed && (r.x0 as f32 - x0).abs() <= h && (r.x1 as f32 - x1).abs() <= h
        })
        .map(|(r, _)| *r)
        .collect()
}

/// Each word's mark: a line under at least half its width, from a little above the box's
/// bottom (the baseline; a descender's box reaches lower) to a third of its height below,
/// underlines it; one through its middle strikes it through. A line under several words is
/// one mark for all of them, decided by most of them: a word with a descender (`may`,
/// `pressure`), whose box puts the underline near its middle, follows its neighbours.
pub fn marks(rules: &[Rule], words: &[&Word]) -> Vec<Mark> {
    let alnum = |w: &Word| w.y1 > w.y0 && w.x1 > w.x0 && w.text.chars().any(char::is_alphanumeric);
    let covers = |r: &Rule, w: &Word| {
        let overlap = (r.x1 as f32).min(w.x1) - (r.x0 as f32).max(w.x0);
        overlap >= 0.5 * (w.x1 - w.x0)
    };
    // The mark a rule makes on one word by its height alone.
    let by_height = |r: &Rule, w: &Word| {
        let (h, y) = (w.y1 - w.y0, r.y as f32);
        if !covers(r, w) {
            Mark::Plain
        } else if y >= w.y1 - 0.2 * h && y <= w.y1 + 0.35 * h {
            Mark::Underlined
        } else if y > w.y0 + 0.3 * h && y < w.y1 - 0.2 * h {
            Mark::Struck
        } else {
            Mark::Plain
        }
    };
    // Each rule's mark: the one most of its words see (a tie: an underline).
    let roles: Vec<Mark> = rules
        .iter()
        .map(|r| {
            let seen = words.iter().filter(|w| alnum(w)).map(|w| by_height(r, w));
            let (mut under, mut struck) = (0, 0);
            for m in seen {
                match m {
                    Mark::Underlined => under += 1,
                    Mark::Struck => struck += 1,
                    Mark::Plain => {}
                }
            }
            if struck > under {
                Mark::Struck
            } else {
                Mark::Underlined
            }
        })
        .collect();
    words
        .iter()
        .map(|w| {
            if !alnum(w) {
                return Mark::Plain;
            }
            let seen: Vec<(Mark, Mark)> = rules
                .iter()
                .zip(&roles)
                .map(|(r, role)| (by_height(r, w), *role))
                .filter(|(m, _)| *m != Mark::Plain)
                .collect();
            // An underline first, as before; a rule's own mark where the word alone is unsure.
            if seen
                .iter()
                .any(|(m, role)| *m == Mark::Underlined || *role == Mark::Underlined)
            {
                Mark::Underlined
            } else if !seen.is_empty() {
                Mark::Struck
            } else {
                Mark::Plain
            }
        })
        .collect()
}

/// A word without the underline of an inserted space, too short for a rule, which OCR read as
/// `_` after it or before a bracket (`plate_(20)`, `surface_`): one word or two. Other `_`
/// stay (`data_type`).
pub fn spaced(word: Word) -> Vec<Word> {
    let letter = |t: &str| t.ends_with(char::is_alphanumeric);
    if let Some(t) = word.text.strip_suffix('_').filter(|t| letter(t)) {
        let text = t.to_string();
        return vec![Word { text, ..word }];
    }
    let Some((a, b)) = word.text.split_once("_(").filter(|(a, _)| letter(a)) else {
        return vec![word];
    };
    let step = (word.x1 - word.x0) / word.text.chars().count() as f32;
    let end = word.x0 + step * a.chars().count() as f32;
    let (a, b) = (a.to_string(), format!("({b}"));
    vec![
        Word {
            text: a,
            x1: end,
            ..word.clone()
        },
        Word {
            text: b,
            x0: end + step,
            ..word
        },
    ]
}

/// Words of the English list that are hardly ever printed, and are what a struck `the`, `be`,
/// `being`, `one`, `use` … reads as.
const RARE: &[&str] = &[
    "tho", "bo", "ho", "ono", "uso", "sot", "boing", "lino", "imago", "whore",
];

/// A struck word whose `e`s lost their bar with the strike erased (`usor`, `imago`,
/// `switchos`, `modoe`): the ordinary English word it becomes when some of its `o`s and `c`s
/// (`oe`, `eo`) are read `e`. `None` when it is a word already, or when several words fit and
/// not exactly one of them is on the page (`seen`, lower case).
pub fn barred(word: &str, seen: &HashSet<String>) -> Option<String> {
    let is_letter = |c: char| c.is_ascii_alphabetic();
    let known = |w: &str| english(&w.to_lowercase()) && !RARE.contains(&&*w.to_lowercase());
    let (start, end) = (word.find(is_letter)?, word.rfind(is_letter)? + 1);
    let core = &word[start..end];
    // Each part of a hyphenated word on its own (`non-sharod`).
    if let Some((a, b)) = core.split_once('-') {
        let (x, y) = (barred(a, seen), barred(b, seen));
        return (x.is_some() || y.is_some()).then(|| {
            let (x, y) = (x.unwrap_or(a.into()), y.unwrap_or(b.into()));
            format!("{}{x}-{y}{}", &word[..start], &word[end..])
        });
    }
    if core.len() < 2 || !core.chars().all(is_letter) || known(core) {
        return None;
    }
    let mut found: Vec<String> = vec![String::new()];
    let mut rest = core;
    while let Some(c) = rest.chars().next() {
        let pair = rest.starts_with("oe") || rest.starts_with("eo");
        rest = &rest[1..];
        let mut next = Vec::new();
        for f in &found {
            next.push(format!("{f}{c}"));
            if matches!(c, 'o' | 'c') {
                next.push(format!("{f}e"));
            }
        }
        if pair {
            // The pair as one `e`: its first letter dropped, the second read `e`.
            next.extend(found.iter().map(|f| format!("{f}\u{0}")));
        }
        found = next;
        if found.len() > 512 {
            return None;
        }
    }
    let mut words: Vec<String> = found
        .iter()
        .map(|f| f.replace("\u{0}o", "e").replace("\u{0}e", "e"))
        .filter(|f| !f.contains('\u{0}') && known(f))
        .collect();
    words.sort();
    words.dedup();
    if words.len() > 1 {
        words.retain(|w| seen.contains(&w.to_lowercase()));
    }
    match words.as_slice() {
        [w] => Some(format!("{}{w}{}", &word[..start], &word[end..])),
        _ => None,
    }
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

    #[test]
    fn only_lines_ending_with_their_words_are_marks() {
        let label = word(100.0, 115.0, 300.0, 140.0);
        // An underline under the label; a field line running on past it.
        let under = Rule {
            x0: 98,
            x1: 303,
            y: 141,
            thick: 2,
        };
        let field = Rule {
            x0: 98,
            x1: 900,
            y: 141,
            thick: 2,
        };
        assert_eq!(fitted(&[under, field], &[&label]), [under]);
        // The bottom edge of a box around the label.
        let top = Rule {
            x0: 98,
            x1: 303,
            y: 110,
            thick: 2,
        };
        assert!(fitted(&[under, top], &[&label]).is_empty());
        // Two struck lines of a justified paragraph: as long as each other, but each through
        // its own words.
        let next = word(100.0, 165.0, 300.0, 190.0);
        let strikes = [128, 178].map(|y| Rule { y, ..under });
        assert_eq!(fitted(&strikes, &[&label, &next]), strikes);
        // A line under a logo OCR read as `b)`.
        let mut logo = word(100.0, 115.0, 130.0, 140.0);
        logo.text = "b)".into();
        assert!(
            fitted(
                &[Rule {
                    x0: 100,
                    x1: 131,
                    y: 141,
                    thick: 2
                }],
                &[&logo]
            )
            .is_empty()
        );
        // A rule under no word.
        assert!(
            fitted(
                &[Rule {
                    x0: 1000,
                    x1: 1200,
                    y: 141,
                    thick: 2
                }],
                &[&label]
            )
            .is_empty()
        );
    }

    #[test]
    fn a_word_with_a_descender_follows_its_neighbours() {
        // `Four effects may` underlined by one line at the baseline (y 140); `may`'s box
        // reaches lower (its `y`), so the line is near its middle.
        let rule = Rule {
            x0: 100,
            x1: 400,
            y: 140,
            thick: 2,
        };
        let four = word(100.0, 115.0, 160.0, 140.0);
        let effects = word(170.0, 115.0, 300.0, 140.0);
        let may = word(310.0, 115.0, 380.0, 152.0);
        assert_eq!(
            marks(&[rule], &[&four, &effects, &may]),
            [Mark::Underlined; 3]
        );
        // Alone, it is struck as before.
        assert_eq!(marks(&[rule], &[&may]), [Mark::Struck]);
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
    fn light_grey_strokes_are_darkened() {
        // A black page with smoothed edges stays as it is; the same strokes in light grey
        // (160) become black.
        let mut black = page(&[]);
        black.put_pixel(12, 30, Luma([180]));
        assert_eq!(darkened(&black), None);
        let mut grey = page(&[]);
        for p in grey.pixels_mut().filter(|p| p.0[0] == 0) {
            p.0[0] = 160;
        }
        assert_eq!(darkened(&grey), Some(page(&[])));
        // Eight loose light strokes on a black scan are none, nor is print at 133.
        let mut scan = page(&[]);
        for (_, _, p) in scan.enumerate_pixels_mut().filter(|(x, ..)| *x < 72) {
            p.0[0] = p.0[0].max(160);
        }
        assert_eq!(darkened(&scan), None);
        let mut colour = page(&[]);
        for p in colour.pixels_mut() {
            p.0[0] = p.0[0].max(133);
        }
        assert_eq!(darkened(&colour), None);
        // A light line's letters are one stroke when struck, and still count.
        let mut struck = page(&[30, 31]);
        for p in struck.pixels_mut() {
            p.0[0] = p.0[0].max(160);
        }
        assert_eq!(light_letters(&struck), 8);
        // Tinted paper is no print.
        assert_eq!(darkened(&GrayImage::from_pixel(20, 20, Luma([225]))), None);
    }

    #[test]
    fn an_underlined_space_is_a_space() {
        let read = |t: &str| {
            let w = Word {
                text: t.into(),
                ..word(100.0, 20.0, 200.0, 50.0)
            };
            spaced(w)
                .iter()
                .map(|w| (w.text.clone(), w.x0, w.x1))
                .collect::<Vec<_>>()
        };
        assert_eq!(read("surface_"), [("surface".into(), 100.0, 200.0)]);
        assert_eq!(
            read("plate_(20)"),
            [
                ("plate".into(), 100.0, 150.0),
                ("(20)".into(), 160.0, 200.0)
            ]
        );
        assert_eq!(read("data_type").len(), 1);
        assert_eq!(read("____")[0].0, "____");
    }

    #[test]
    fn struck_words_get_their_bars_back() {
        let seen: HashSet<String> = ["user", "eye"].map(String::from).into();
        for (read, printed) in [
            ("usor;", "user;"),
            ("tho", "the"),
            ("boing", "being"),
            ("imago", "image"),
            ("whoroein", "wherein"),
            ("systom", "system"),
            ("switchos", "switches"),
            ("modoe", "mode"),
            ("acceopts", "accepts"),
            ("oyo", "eye"),
            ("non-sharod", "non-shared"),
        ] {
            assert_eq!(barred(read, &seen).as_deref(), Some(printed), "{read}");
        }
        // Words already, or none however read.
        for read in ["photo", "control", "S530", "xyzo", "to", "("] {
            assert_eq!(barred(read, &seen), None, "{read}");
        }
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
        // An underline touching the feet of its letters goes whole, no dots left under them.
        let img = page(&[40, 41]);
        let clean = erased(&img, &rules(&img));
        assert!((0..240).all(|x| clean.get_pixel(x, 41).0[0] == 255));
    }
}
