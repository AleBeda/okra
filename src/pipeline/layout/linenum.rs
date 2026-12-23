//! Printed line numbers (gutter or margin): detection and removal (ADR-0011).
//!
//! A band is a vertical stack of small integers, all multiples of 5, at one x position,
//! increasing downwards at a constant pitch (pixels per unit). That pitch check is what
//! separates line numbers from reference numerals in the text or on drawings.

use crate::pipeline::ocr::Word;

/// Minimum number of numbers in a band.
const MIN_COUNT: usize = 3;
/// Largest value accepted as a line number.
const MAX_VALUE: u32 = 100;
/// Allowed deviation of each step's pitch from the median pitch.
const PITCH_TOLERANCE: f32 = 0.15;

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
pub struct Band {
    /// Extent of the numbers.
    pub x0: f32,
    pub x1: f32,
    pub y0: f32,
    pub y1: f32,
    /// The numbers found, top to bottom.
    pub values: Vec<u32>,
    /// Pixels per unit of line number (5 lines apart = 5 × pitch).
    pub pitch: f32,
}

/// The line-number value of a word: a multiple of 5 up to `MAX_VALUE`, no leading zero.
pub fn value(w: &Word) -> Option<u32> {
    let n: u32 = w.text.parse().ok()?;
    (!w.text.starts_with('0') && n.is_multiple_of(5) && n <= MAX_VALUE).then_some(n)
}

fn center(w: &Word) -> f32 {
    (w.x0 + w.x1) / 2.0
}

/// Finds line-number bands among `words`. `tolerance` is the horizontal slack in pixels
/// for grouping numbers into one band (about half a text line height).
pub fn find(words: &[Word], tolerance: f32) -> Vec<Band> {
    let mut cands: Vec<(&Word, u32)> = words
        .iter()
        .filter_map(|w| value(w).map(|v| (w, v)))
        .collect();
    cands.sort_by(|a, b| center(a.0).total_cmp(&center(b.0)));

    // Group by horizontal centre.
    let mut groups: Vec<Vec<(&Word, u32)>> = Vec::new();
    for c in cands {
        match groups.last_mut() {
            Some(g) if center(c.0) - center(g.last().unwrap().0) <= tolerance => g.push(c),
            _ => groups.push(vec![c]),
        }
    }

    groups.into_iter().filter_map(|g| band(g)).collect()
}

/// The longest subsequence of `g` (sorted by y) whose values strictly increase: drops
/// strays such as a page number below the band.
fn increasing(g: &[(&Word, u32)]) -> Vec<usize> {
    let n = g.len();
    let mut len = vec![1; n];
    let mut prev = vec![usize::MAX; n];
    for i in 0..n {
        for j in 0..i {
            if g[j].1 < g[i].1 && len[j] + 1 > len[i] {
                len[i] = len[j] + 1;
                prev[i] = j;
            }
        }
    }
    let Some(mut i) = (0..n).max_by_key(|&i| len[i]) else {
        return vec![];
    };
    let mut out = vec![i];
    while prev[i] != usize::MAX {
        i = prev[i];
        out.push(i);
    }
    out.reverse();
    out
}

fn band(mut g: Vec<(&Word, u32)>) -> Option<Band> {
    g.sort_by(|a, b| a.0.y0.total_cmp(&b.0.y0));
    let g: Vec<(&Word, u32)> = increasing(&g).into_iter().map(|i| g[i]).collect();
    if g.len() < MIN_COUNT {
        return None;
    }
    let pitches: Vec<f32> = g
        .windows(2)
        .map(|p| (p[1].0.y0 - p[0].0.y0) / (p[1].1 - p[0].1) as f32)
        .collect();
    let mut sorted = pitches.clone();
    sorted.sort_by(f32::total_cmp);
    let pitch = sorted[sorted.len() / 2];
    if pitch <= 0.0
        || pitches
            .iter()
            .any(|p| (p - pitch).abs() > PITCH_TOLERANCE * pitch)
    {
        return None;
    }
    Some(Band {
        x0: g.iter().map(|c| c.0.x0).fold(f32::MAX, f32::min),
        x1: g.iter().map(|c| c.0.x1).fold(f32::MIN, f32::max),
        y0: g[0].0.y0,
        y1: g[g.len() - 1].0.y1,
        values: g.iter().map(|c| c.1).collect(),
        pitch,
    })
}

/// True if `w` belongs to one of the bands: a short, digit-like token inside a band's
/// horizontal extent, no more than one step (5 units) above or below it (also catches
/// numbers OCR misread, such as `1O` or `S`, and the missed first or last number).
pub fn in_band(w: &Word, bands: &[Band], tolerance: f32) -> bool {
    let short = w.text.chars().count() <= 3
        && w.text
            .chars()
            .all(|c| c.is_ascii_digit() || "OoSlI|".contains(c));
    short
        && bands.iter().any(|b| {
            let step = 5.0 * b.pitch;
            w.x0 >= b.x0 - tolerance
                && w.x1 <= b.x1 + tolerance
                && w.y0 >= b.y0 - step - tolerance
                && w.y1 <= b.y1 + step + tolerance
        })
}

/// Bands seen on at least `min_pages` pages (horizontal extents within `tolerance`): a
/// document's line-number column, for pages where too few numbers are visible to form a
/// band of their own (short pages, formulas). Returns (x0, x1) per column.
pub fn recurring(bands: &[Vec<(f32, f32)>], min_pages: usize, tolerance: f32) -> Vec<(f32, f32)> {
    let mut columns: Vec<((f32, f32), usize)> = Vec::new();
    for page in bands {
        for &(x0, x1) in page {
            match columns
                .iter_mut()
                .find(|((a, b), _)| (a - x0).abs() <= tolerance && (b - x1).abs() <= tolerance)
            {
                Some(((a, b), n)) => {
                    (*a, *b, *n) = (a.min(x0), b.max(x1), *n + 1);
                }
                None => columns.push(((x0, x1), 1)),
            }
        }
    }
    columns
        .into_iter()
        .filter(|(_, n)| *n >= min_pages)
        .map(|(c, _)| c)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, x0: f32, y0: f32) -> Word {
        Word {
            text: text.into(),
            x0,
            y0,
            x1: x0 + 28.0,
            y1: y0 + 21.0,
            style: Default::default(),
        }
    }

    #[test]
    fn gutter_numbers_form_a_band() {
        // US B2 p40: 20…65 at x≈1210, 221 px per 5 lines; a "100" in the text is ignored.
        let mut words: Vec<Word> = (4..=13)
            .map(|i| {
                word(
                    &(i * 5).to_string(),
                    1210.0,
                    1221.0 + (i - 4) as f32 * 221.0,
                )
            })
            .collect();
        words.push(word("100", 1393.0, 596.0));
        words.push(word("the", 1150.0, 600.0));
        let bands = find(&words, 15.0);
        assert_eq!(bands.len(), 1);
        assert_eq!(bands[0].values.first(), Some(&20));
        assert!((bands[0].pitch - 44.2).abs() < 0.1);
        assert!(in_band(&word("1O", 1212.0, 1500.0), &bands, 15.0));
        assert!(!in_band(&word("100", 1393.0, 596.0), &bands, 15.0));
        assert!(!in_band(&word("an", 1210.0, 900.0), &bands, 15.0));
    }

    #[test]
    fn recurring_columns() {
        let pages = vec![
            vec![(2257.0, 2321.0)],
            vec![(2253.0, 2324.0)],
            vec![],
            vec![(2258.0, 2320.0)],
            vec![(1254.0, 1285.0)],
        ];
        assert_eq!(recurring(&pages, 3, 20.0), [(2253.0, 2324.0)]);
        assert!(recurring(&pages, 4, 20.0).is_empty());
    }

    #[test]
    fn irregular_numerals_are_not_a_band() {
        // Reference numerals on a drawing: same column, but no constant pitch.
        let words = vec![
            word("10", 500.0, 100.0),
            word("20", 500.0, 900.0),
            word("30", 500.0, 1000.0),
            word("40", 500.0, 2500.0),
        ];
        assert!(find(&words, 15.0).is_empty());
        // A page number below the band doesn't break it and isn't part of it.
        let mut words: Vec<Word> = (1..=11)
            .map(|i| word(&(i * 5).to_string(), 1254.0, 290.0 + i as f32 * 246.0))
            .collect();
        words.push(word("4", 1240.0, 3300.0));
        let bands = find(&words, 17.0);
        assert_eq!(bands[0].values.len(), 11);
        assert!(!in_band(&words[11], &bands, 17.0));
        // Decreasing values are not a band.
        let words = vec![
            word("30", 500.0, 100.0),
            word("20", 500.0, 200.0),
            word("10", 500.0, 300.0),
        ];
        assert!(find(&words, 15.0).is_empty());
    }
}
