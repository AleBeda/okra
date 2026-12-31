//! Reading order for engines that return unordered text lines (PaddleOCR; ADR-0028).
//!
//! 1. Lines on the same baseline in the same column are merged left to right (a hanging
//!    paragraph number and its text line, a line number beside the text, a line the
//!    detector split in two).
//! 2. On two-column pages, lines spanning both halves divide the page into bands; within a
//!    band the left column is read before the right one. Otherwise top to bottom.
//! 3. Consecutive lines are grouped into blocks as for born-digital pages.

use super::digital::{blocks, extent};
use crate::pipeline::ocr::{Line, PageText, Paragraph};

/// Minimum share of lines lying within each half for a two-column page.
const COLUMN_SHARE: f32 = 0.25;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Side {
    Left,
    Right,
    Full,
}

fn side(l: &Line, width: f32) -> Side {
    let (x0, _, x1, _) = extent(l);
    if x1 <= 0.55 * width {
        Side::Left
    } else if x0 >= 0.45 * width {
        Side::Right
    } else {
        Side::Full
    }
}

/// Splits OCR lines read across a front page's column gutter (PLAN 29: a US publication's
/// `(21) Appl. No.: 14/582,404 if audio is to be played …`, the field on the left and the
/// abstract on the right made one line by Tesseract, in the text files and the PDF's text
/// layer, where a highlight of two abstract lines took the field words between them). The
/// gutter: a position near the middle of the page (40–60 % of its width) inside a wide gap
/// (three line heights, and 3 % of the width) of at least two lines whose words right of
/// the gap are prose (an abstract: four words or more, most of them starting lowercase; not a
/// grant's references cited in two columns, nor a figure's labels, US 5 913 228). Each
/// paragraph with such a line becomes two, its words left of the gutter, then those right.
pub fn split_gutter(text: &mut PageText) {
    let width = text.width as f32;
    let gaps: Vec<(f32, f32)> = text
        .paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .flat_map(|l| {
            let mut h: Vec<f32> = l.words.iter().map(|w| w.y1 - w.y0).collect();
            h.sort_by(f32::total_cmp);
            let h = h.get(h.len() / 2).copied().unwrap_or(0.0);
            l.words
                .windows(2)
                .enumerate()
                .filter(|&(k, p)| {
                    let (a, b) = (p[0].x1, p[1].x0);
                    b - a >= (3.0 * h).max(0.03 * width)
                        && a < 0.6 * width
                        && b > 0.4 * width
                        && prose(&l.words[k + 1..])
                })
                .map(|(_, p)| (p[0].x1, p[1].x0))
                .collect::<Vec<_>>()
        })
        .collect();
    // The position inside the most gaps, among the middles of their parts in the band.
    let Some((x, n)) = gaps
        .iter()
        .map(|&(a, b)| {
            let x = (a.max(0.4 * width) + b.min(0.6 * width)) / 2.0;
            (x, gaps.iter().filter(|&&(a, b)| a <= x && x <= b).count())
        })
        .filter(|&(x, _)| (0.4 * width..=0.6 * width).contains(&x))
        .max_by_key(|&(_, n)| n)
    else {
        return;
    };
    if n < 2 {
        return;
    }
    let across = |l: &Line| {
        l.words
            .windows(2)
            .any(|p| p[0].x1 < x && p[1].x0 > x && gaps.contains(&(p[0].x1, p[1].x0)))
    };
    let mut out = Vec::new();
    for p in std::mem::take(&mut text.paragraphs) {
        if !p.lines.iter().any(across) {
            out.push(p);
            continue;
        }
        let (mut left, mut right) = (
            Paragraph { lines: Vec::new() },
            Paragraph { lines: Vec::new() },
        );
        for l in p.lines {
            let (a, b): (Vec<_>, Vec<_>) =
                l.words.into_iter().partition(|w| (w.x0 + w.x1) / 2.0 < x);
            if !a.is_empty() {
                left.lines.push(Line { words: a });
            }
            if !b.is_empty() {
                right.lines.push(Line { words: b });
            }
        }
        out.extend([left, right].into_iter().filter(|p| !p.lines.is_empty()));
    }
    // The left column's paragraphs before the right one's (they came in turns, one pair
    // per paragraph split).
    text.paragraphs = order_columns(out, x);
}

/// Whether words read as prose: four or more, most of them starting with a lowercase
/// letter (a figure's labels are capitalised, references cited are numbers and names).
fn prose(words: &[crate::pipeline::ocr::Word]) -> bool {
    let wordy = words
        .iter()
        .filter(|w| w.text.chars().next().is_some_and(char::is_lowercase))
        .count();
    words.len() >= 4 && 2 * wordy > words.len()
}

/// Paragraphs in reading order around a gutter at `x`: where a run of consecutive
/// paragraphs each lies on one side of it, the left ones first, then the right ones.
fn order_columns(paras: Vec<Paragraph>, x: f32) -> Vec<Paragraph> {
    let side = |p: &Paragraph| {
        let mut ws = p.lines.iter().flat_map(|l| &l.words).peekable();
        ws.peek()?;
        let ws: Vec<_> = ws.collect();
        if ws.iter().all(|w| (w.x0 + w.x1) / 2.0 < x) {
            Some(false)
        } else if ws.iter().all(|w| (w.x0 + w.x1) / 2.0 >= x) {
            Some(true)
        } else {
            None
        }
    };
    let mut out = Vec::new();
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for p in paras {
        match side(&p) {
            Some(false) => left.push(p),
            Some(true) => right.push(p),
            None => {
                out.append(&mut left);
                out.append(&mut right);
                out.push(p);
            }
        }
    }
    out.append(&mut left);
    out.append(&mut right);
    out
}

/// Merges lines whose vertical extents overlap by at least half the smaller height, if
/// they're on the same side (`same_side`), into one line ordered by x.
pub fn merge_baselines(
    mut lines: Vec<Line>,
    same_side: impl Fn(&Line, &Line) -> bool,
) -> Vec<Line> {
    lines.sort_by(|a, b| extent(a).1.total_cmp(&extent(b).1));
    let mut out: Vec<Line> = Vec::new();
    'next: for l in lines {
        let (x0, y0, x1, y1) = extent(&l);
        for m in out.iter_mut().rev().take(4) {
            let (mx0, my0, mx1, my1) = extent(m);
            let overlap = y1.min(my1) - y0.max(my0);
            // Pieces of one line lie side by side; two lines one above the other that
            // overlap in height (a skewed scan, tall boxes) overlap across their width too,
            // and merging them interleaved their words (EP 0 014 057 B1 read by PaddleOCR:
            // `or an II, alkyl, iII, alkenyl, IV, or V, alkynyl, …`, owner's review).
            let height = (y1 - y0).min(my1 - my0);
            let side_by_side = x1.min(mx1) - x0.max(mx0) <= height;
            if overlap >= 0.5 * height && side_by_side && same_side(m, &l) {
                m.words.extend(l.words);
                m.words.sort_by(|a, b| a.x0.total_cmp(&b.x0));
                continue 'next;
            }
        }
        out.push(l);
    }
    out
}

/// Orders `lines` (any order) for reading and groups them into blocks.
pub fn arrange(lines: Vec<Line>, width: u32, height: u32) -> PageText {
    let w = width as f32;
    let lines: Vec<Line> = lines.into_iter().filter(|l| !l.words.is_empty()).collect();
    let n = lines.len().max(1) as f32;
    let share = |s: Side| lines.iter().filter(|l| side(l, w) == s).count() as f32 / n;
    let two = share(Side::Left) >= COLUMN_SHARE && share(Side::Right) >= COLUMN_SHARE;

    let lines = if two {
        merge_baselines(lines, |a, b| {
            let (sa, sb) = (side(a, w), side(b, w));
            sa == sb || sa == Side::Full || sb == Side::Full
        })
    } else {
        merge_baselines(lines, |_, _| true)
    };

    let ordered = if two {
        // Bands between full-width lines; left column, then right, within each band.
        let mut out = Vec::new();
        let mut band: Vec<Line> = Vec::new();
        let flush = |band: &mut Vec<Line>, out: &mut Vec<Line>| {
            let (left, right): (Vec<Line>, Vec<Line>) =
                band.drain(..).partition(|l| side(l, w) != Side::Right);
            out.extend(left);
            out.extend(right);
        };
        for l in lines {
            if side(&l, w) == Side::Full {
                flush(&mut band, &mut out);
                out.push(l);
            } else {
                band.push(l);
            }
        }
        flush(&mut band, &mut out);
        out
    } else {
        lines
    };

    PageText {
        confidence: None,
        width,
        height,
        paragraphs: blocks(ordered),
    }
}

/// A scan's OCR (`scan`) and the PDF text drawn over it (`text`: an edrex header and
/// edits, ADR-0037) as one page. The scan's paragraphs (Tesseract's grouping) stay the
/// blocks — rebuilding blocks from gaps splits the double-spaced pages at every line — and
/// each PDF line goes where it belongs: into the scanned line on its baseline (an edit
/// inserted into a line), else into the scan paragraph whose lines it lies between, else
/// into a block of its own (the header), all by position.
pub fn overlay(scan: &PageText, text: &PageText) -> PageText {
    let mut blocks: Vec<Paragraph> = scan
        .paragraphs
        .iter()
        .filter(|p| p.lines.iter().any(|l| !l.words.is_empty()))
        .cloned()
        .collect();
    let span = |b: &Paragraph| {
        let ys = b.lines.iter().map(extent);
        let (mut y0, mut y1) = (f32::MAX, f32::MIN);
        for (_, a, _, z) in ys {
            (y0, y1) = (y0.min(a), y1.max(z));
        }
        (y0, y1)
    };
    for l in text.paragraphs.iter().flat_map(|p| &p.lines) {
        if l.words.is_empty() {
            continue;
        }
        let (_, y0, _, y1) = extent(l);
        let cy = (y0 + y1) / 2.0;
        // 1. On a scanned line's baseline.
        let same = blocks
            .iter_mut()
            .flat_map(|b| b.lines.iter_mut())
            .find(|m| {
                let (_, my0, _, my1) = extent(m);
                y1.min(my1) - y0.max(my0) >= 0.5 * (y1 - y0).min(my1 - my0)
            });
        if let Some(m) = same {
            m.words.extend(l.words.iter().cloned());
            m.words.sort_by(|a, b| a.x0.total_cmp(&b.x0));
            continue;
        }
        // 2. Between the lines of a scan paragraph.
        if let Some(b) = blocks.iter_mut().find(|b| {
            let (a, z) = span(b);
            cy > a && cy < z
        }) {
            let at = b
                .lines
                .iter()
                .position(|m| extent(m).1 > y0)
                .unwrap_or(b.lines.len());
            b.lines.insert(at, l.clone());
            continue;
        }
        // 3. A block of its own, before the first block below it.
        let at = blocks
            .iter()
            .position(|b| span(b).0 > y0)
            .unwrap_or(blocks.len());
        blocks.insert(
            at,
            Paragraph {
                lines: vec![l.clone()],
            },
        );
    }
    PageText {
        confidence: None,
        width: scan.width,
        height: scan.height,
        paragraphs: blocks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::ocr::Word;

    fn line(text: &str, x0: f32, y0: f32) -> Line {
        let mut x = x0;
        Line {
            words: text
                .split(' ')
                .map(|t| {
                    let w = Word {
                        text: t.into(),
                        x0: x,
                        y0,
                        x1: x + 15.0 * t.chars().count() as f32,
                        y1: y0 + 30.0,
                        style: Default::default(),
                    };
                    x = w.x1 + 12.0;
                    w
                })
                .collect(),
        }
    }

    fn texts(p: &PageText) -> Vec<Vec<String>> {
        p.paragraphs
            .iter()
            .map(|b| b.lines.iter().map(Line::text).collect())
            .collect()
    }

    #[test]
    fn hanging_number_merges_with_its_line() {
        // Single column, detector order scrambled; number in the margin.
        let lines = vec![
            line("goes on here", 420.0, 545.0),
            line("[0015]", 200.0, 502.0),
            line("first para line", 420.0, 500.0),
        ];
        let p = arrange(lines, 2480, 3508);
        assert_eq!(texts(&p), [vec!["[0015] first para line", "goes on here"]]);
    }

    #[test]
    fn stacked_lines_overlapping_in_height_stay_apart() {
        // A skewed scan read by PaddleOCR: two full lines whose boxes overlap by more than
        // half their height (EP 0 014 057 B1); their words must not interleave.
        let lines = vec![
            line("or an alkyl, alkenyl, alkynyl,", 300.0, 500.0),
            line("radical or a radical of", 300.0, 512.0),
        ];
        let p = arrange(lines, 2480, 3508);
        let flat: Vec<String> = texts(&p).concat();
        assert_eq!(
            flat,
            ["or an alkyl, alkenyl, alkynyl,", "radical or a radical of"]
        );
    }

    #[test]
    fn a_front_page_line_read_across_the_gutter_is_split() {
        let w = |t: &str, x0: f32, y0: f32| crate::pipeline::ocr::Word {
            text: t.into(),
            x0,
            y0,
            x1: x0 + 60.0,
            y1: y0 + 30.0,
            style: Default::default(),
        };
        let line = |ws: Vec<crate::pipeline::ocr::Word>| Line { words: ws };
        let mut text = PageText {
            width: 2480,
            height: 3508,
            paragraphs: vec![Paragraph {
                lines: vec![
                    line(vec![
                        w("(21)", 100.0, 1000.0),
                        w("Appl.", 170.0, 1000.0),
                        w("if", 1300.0, 1000.0),
                        w("audio", 1370.0, 1000.0),
                        w("is", 1440.0, 1000.0),
                        w("played", 1510.0, 1000.0),
                    ]),
                    line(vec![
                        w("(22)", 100.0, 1040.0),
                        w("Filed:", 170.0, 1040.0),
                        w("haptic", 1300.0, 1040.0),
                        w("effect", 1370.0, 1040.0),
                        w("signal", 1440.0, 1040.0),
                        w("based", 1510.0, 1040.0),
                    ]),
                ],
            }],
            confidence: None,
        };
        split_gutter(&mut text);
        let paras: Vec<Vec<String>> = text
            .paragraphs
            .iter()
            .map(|p| p.lines.iter().map(Line::text).collect())
            .collect();
        assert_eq!(
            paras,
            [
                vec!["(21) Appl.", "(22) Filed:"],
                vec!["if audio is played", "haptic effect signal based"]
            ]
        );
        // One wide gap alone is no gutter.
        let mut one = PageText {
            width: 2480,
            height: 3508,
            paragraphs: vec![Paragraph {
                lines: vec![line(vec![
                    w("Total", 100.0, 1000.0),
                    w("12", 1300.0, 1000.0),
                ])],
            }],
            confidence: None,
        };
        split_gutter(&mut one);
        assert_eq!(one.paragraphs.len(), 1);
    }

    #[test]
    fn two_columns_read_left_then_right() {
        let mut lines = Vec::new();
        for i in 0..4 {
            let y = 300.0 + 45.0 * i as f32;
            lines.push(line(&format!("right {i}"), 1330.0, y));
            lines.push(line(&format!("left {i}"), 300.0, y));
        }
        lines.push(line("a heading across the whole page width", 300.0, 100.0));
        // Make the heading span both halves.
        lines.last_mut().unwrap().words.last_mut().unwrap().x1 = 2200.0;
        let p = arrange(lines, 2480, 3508);
        let flat: Vec<String> = texts(&p).concat();
        assert_eq!(
            flat,
            [
                "a heading across the whole page width",
                "left 0",
                "left 1",
                "left 2",
                "left 3",
                "right 0",
                "right 1",
                "right 2",
                "right 3"
            ]
        );
    }
}
