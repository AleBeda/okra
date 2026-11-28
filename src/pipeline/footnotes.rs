//! Footnotes of born-digital NPL pages (docs/NPL.md §7 step 4): set smaller than the body
//! at the bottom of a column, they interrupt the paragraph that runs on to the next column
//! (`…techniques generally learn` [funding note] `the spectra of mixture components…`).
//! Found here by size and position; the text files move them after that paragraph, tagged
//! `[[footnote]]`. Pure; OCR'd pages have no font size and are left as they are.

use crate::pipeline::ocr::Line;

/// A footnote line is at least this much smaller than the body text (points).
const SMALLER: f32 = 0.75;
/// Footnotes are in the lower part of the page (share of its height from the top).
const LOWER: f32 = 0.5;
/// The bottom of the page where page furniture is (share of its height): a first page's
/// copyright line (`978-1-4799-…/$31.00 ©2014 IEEE 2129`) is no body text below a note.
const FOOTER: f32 = 0.92;
/// Shortest footnote text, in characters.
const MIN_CHARS: usize = 15;

fn size(l: &Line) -> f32 {
    l.words.iter().map(|w| w.style.size).fold(0.0, f32::max)
}

fn span(l: &Line) -> (f32, f32, f32) {
    let x0 = l.words.iter().map(|w| w.x0).fold(f32::MAX, f32::min);
    let x1 = l.words.iter().map(|w| w.x1).fold(f32::MIN, f32::max);
    let y0 = l.words.iter().map(|w| w.y0).fold(f32::MAX, f32::min);
    (x0, x1, y0)
}

/// How many lines at the end of a block are a footnote: smaller than `body` (the page's
/// body size), in the lower half of the page (`height`), no body text below them in their
/// column (among all the page's `blocks`), not a figure or table caption.
pub fn trailing(lines: &[Line], blocks: &[&[Line]], body: f32, height: f32) -> usize {
    if body <= 0.0 {
        return 0;
    }
    let small = |l: &Line| {
        let s = size(l);
        s > 0.0 && s <= body - SMALLER && span(l).2 >= LOWER * height
    };
    let k = lines.iter().rev().take_while(|l| small(l)).count();
    if k == 0 {
        return 0;
    }
    let run = &lines[lines.len() - k..];
    let text: String = run.iter().map(|l| l.text()).collect::<Vec<_>>().join(" ");
    let first = text.split_whitespace().next().unwrap_or("");
    let caption = ["figure", "fig.", "table", "tab.", "algorithm", "listing"]
        .iter()
        .any(|c| first.to_lowercase().starts_with(c));
    // A bibliography entry (`[12] A. Author, …`), set as small as footnotes.
    let entry = first.starts_with('[') && first[1..].starts_with(|c: char| c.is_ascii_digit());
    if caption || entry || text.chars().count() < MIN_CHARS {
        return 0;
    }
    // Body text below the run's top, overlapping it horizontally: not a footnote.
    let x0 = run.iter().map(|l| span(l).0).fold(f32::MAX, f32::min);
    let x1 = run.iter().map(|l| span(l).1).fold(f32::MIN, f32::max);
    let top = span(&run[0]).2;
    let below = blocks.iter().flat_map(|b| b.iter()).any(|l| {
        let (a, z, y) = span(l);
        y > top && y < FOOTER * height && a < x1 && z > x0 && size(l) > body - SMALLER
    });
    if below { 0 } else { k }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::ocr::{Style, Word};

    fn line(text: &str, x: f32, y: f32, size: f32) -> Line {
        let mut words = Vec::new();
        let mut cx = x;
        for t in text.split(' ') {
            let w = 10.0 * t.chars().count() as f32;
            words.push(Word {
                text: t.into(),
                x0: cx,
                y0: y,
                x1: cx + w,
                y1: y + 20.0,
                style: Style {
                    size,
                    ..Default::default()
                },
            });
            cx += w + 10.0;
        }
        Line { words }
    }

    #[test]
    fn small_lines_at_a_column_bottom() {
        let left = vec![
            line(
                "tions and fixed spectra. Supervised NMF techniques generally learn",
                0.0,
                2600.0,
                9.0,
            ),
            line(
                "The author would like to extend his thanks",
                0.0,
                2680.0,
                8.0,
            ),
            line("† Performed the work while visiting", 0.0, 2790.0, 8.0),
        ];
        let right = vec![line(
            "Ultrasound data is captured simultaneously",
            1300.0,
            2675.0,
            9.0,
        )];
        let blocks: Vec<&[Line]> = vec![&left, &right];
        assert_eq!(trailing(&left, &blocks, 9.0, 3500.0), 2);
        // Body text below in the same column: a small caption, not a footnote.
        let under = vec![line("more body text here and there", 0.0, 2900.0, 9.0)];
        let blocks: Vec<&[Line]> = vec![&left, &under];
        assert_eq!(trailing(&left, &blocks, 9.0, 3500.0), 0);
        // A caption at the bottom.
        let cap = vec![line(
            "Figure 2. The interface of the system",
            0.0,
            2800.0,
            8.0,
        )];
        assert_eq!(trailing(&cap, &[&cap], 9.0, 3500.0), 0);
    }
}
