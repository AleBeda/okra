//! Program code in born-digital documents (docs/NPL.md §7 step 7): listings set in a
//! monospace font (the XML schemas of ISO standards, code in papers). Their lines are kept
//! as they are — breaks and indentation — in a `[[code]]` block (a fenced block in
//! Markdown), not joined into paragraphs. Pure; OCR'd pages have no font and are left alone.

use crate::pipeline::ocr::Line;

/// Share of a line's characters in monospace words for it to be code (an identifier set in
/// monospace inside a sentence is not: `constrain_set3_flag shall all be set to 0.`).
const MONO_SHARE: f32 = 0.8;

fn is_code(l: &Line) -> bool {
    let chars = |w: &&crate::pipeline::ocr::Word| w.text.chars().count();
    let all: usize = l.words.iter().map(|w| chars(&w)).sum();
    let mono: usize = l
        .words
        .iter()
        .filter(|w| w.style.mono)
        .map(|w| chars(&w))
        .sum();
    all > 0 && mono as f32 >= MONO_SHARE * all as f32
}

/// Code punctuation: a single monospace line counts as code only with some.
fn punctuated(l: &Line) -> bool {
    l.text()
        .contains(['{', '}', ';', '<', '>', '=', '(', ')', '[', ']'])
}

/// The code regions of a page, in reading order across blocks: runs of monospace lines,
/// at least two, or one with code punctuation. `region[b][l]` is the region of line `l` of
/// block `b`.
pub fn regions(page: &[&[Line]]) -> Vec<Vec<Option<usize>>> {
    let flat: Vec<(usize, usize, bool)> = page
        .iter()
        .enumerate()
        .flat_map(|(b, lines)| {
            lines
                .iter()
                .enumerate()
                .map(move |(i, l)| (b, i, is_code(l)))
        })
        .collect();
    let mut region: Vec<Vec<Option<usize>>> = page.iter().map(|b| vec![None; b.len()]).collect();
    let mut next = 0;
    let mut i = 0;
    while i < flat.len() {
        if !flat[i].2 {
            i += 1;
            continue;
        }
        let start = i;
        while i < flat.len() && flat[i].2 {
            i += 1;
        }
        let run = &flat[start..i];
        if run.len() >= 2 || punctuated(&page[run[0].0][run[0].1]) {
            for &(b, l, _) in run {
                region[b][l] = Some(next);
            }
            next += 1;
        }
    }
    region
}

/// A code region's lines as text, indented as printed: the offset from the region's left
/// edge in monospace character widths.
pub fn text(lines: &[&Line]) -> Vec<String> {
    let left = lines
        .iter()
        .filter_map(|l| l.words.first())
        .map(|w| w.x0)
        .fold(f32::MAX, f32::min);
    // Character width: the median of the words' width per character.
    let mut widths: Vec<f32> = lines
        .iter()
        .flat_map(|l| &l.words)
        .filter(|w| !w.text.is_empty())
        .map(|w| (w.x1 - w.x0) / w.text.chars().count() as f32)
        .collect();
    widths.sort_by(f32::total_cmp);
    let cw = widths
        .get(widths.len() / 2)
        .copied()
        .unwrap_or(1.0)
        .max(1.0);
    lines
        .iter()
        .map(|l| {
            let Some(first) = l.words.first() else {
                return String::new();
            };
            let mut out = " ".repeat(((first.x0 - left) / cw).round().max(0.0) as usize);
            for (i, w) in l.words.iter().enumerate() {
                if i > 0 {
                    // Spaces as printed between words (at least one).
                    let gap = ((w.x0 - l.words[i - 1].x1) / cw).round().max(1.0) as usize;
                    out += &" ".repeat(gap);
                }
                out += &w.text;
            }
            out
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::ocr::{Style, Word};

    /// A line of 10-unit-wide characters starting at column `col`, monospace or not.
    fn line(text: &str, col: usize, mono: bool) -> Line {
        let mut x = 10.0 * col as f32;
        let mut words = Vec::new();
        for t in text.split(' ') {
            let w = 10.0 * t.chars().count() as f32;
            words.push(Word {
                text: t.into(),
                x0: x,
                y0: 0.0,
                x1: x + w,
                y1: 20.0,
                style: Style {
                    size: 10.0,
                    bold: false,
                    mono,
                },
            });
            x += w + 10.0;
        }
        Line { words }
    }

    #[test]
    fn monospace_runs_with_indentation() {
        let prose = vec![line("This subclause specifies a language.", 0, false)];
        let listing = vec![
            line("<complexType name=\"X\">", 0, true),
            line("<sequence>", 2, true),
            line("<element name=\"Name\"/>", 4, true),
            line("</sequence>", 2, true),
        ];
        let inline = vec![line("constrain_set3_flag shall all be set to 0.", 0, false)];
        let page: Vec<&[Line]> = vec![&prose, &listing, &inline];
        let r = regions(&page);
        assert_eq!(r[1], vec![Some(0); 4]);
        assert_eq!((r[0][0], r[2][0]), (None, None));
        let lines: Vec<&Line> = listing.iter().collect();
        assert_eq!(
            text(&lines),
            [
                "<complexType name=\"X\">",
                "  <sequence>",
                "    <element name=\"Name\"/>",
                "  </sequence>"
            ]
        );
    }
}
