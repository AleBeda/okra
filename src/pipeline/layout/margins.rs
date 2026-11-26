//! Running headers and footers, printed page numbers and column numbers (ADR-0017, ADR-0027).
//!
//! A header is the group of lines at the top of the page (within `BAND`), each containing a
//! digit (page, column or publication number, date), that a blank gap of at least `min_gap`
//! separates from the rest; a footer likewise at the bottom. The digit rule keeps headings
//! such as "Description" in the body.

use crate::pipeline::ocr::{Line, Word};

/// Headers and footers lie within this fraction of the page height from the edge.
const BAND: f32 = 0.12;
/// A page number is centred within this fraction of the page width.
const CENTRE: f32 = 0.08;

/// Line extent: (y0, y1).
fn extent(l: &Line) -> (f32, f32) {
    let y0 = l.words.iter().map(|w| w.y0).fold(f32::MAX, f32::min);
    let y1 = l.words.iter().map(|w| w.y1).fold(f32::MIN, f32::max);
    (y0, y1)
}

/// Number of lines, counted from the top (`extents` sorted by y), that form a header: the
/// largest k such that the first k lines have a digit, end above `limit`, and a gap of at
/// least `min_gap` follows them.
fn header_count(extents: &[(f32, f32)], digits: &[bool], limit: f32, min_gap: f32) -> usize {
    let mut best = 0;
    let mut bottom = f32::MIN;
    for k in 1..extents.len() {
        bottom = bottom.max(extents[k - 1].1);
        if bottom > limit || !digits[k - 1] {
            break;
        }
        if extents[k].0 - bottom >= min_gap {
            best = k;
        }
    }
    best
}

/// Indices (into `lines`) of header and footer lines.
pub fn find(lines: &[Line], page_height: f32, min_gap: f32) -> (Vec<usize>, Vec<usize>) {
    let ext: Vec<(f32, f32)> = lines.iter().map(extent).collect();
    let digit: Vec<bool> = lines
        .iter()
        .map(|l| {
            l.words
                .iter()
                .any(|w| w.text.chars().any(|c| c.is_ascii_digit()))
        })
        .collect();
    let mut by_top: Vec<usize> = (0..lines.len()).collect();
    by_top.sort_by(|&a, &b| ext[a].0.total_cmp(&ext[b].0));
    let top: Vec<(f32, f32)> = by_top.iter().map(|&i| ext[i]).collect();
    let top_digits: Vec<bool> = by_top.iter().map(|&i| digit[i]).collect();
    let header = header_count(&top, &top_digits, BAND * page_height, min_gap);

    // The footer is a header of the page turned upside down.
    let mut by_bottom: Vec<usize> = (0..lines.len()).collect();
    by_bottom.sort_by(|&a, &b| ext[b].1.total_cmp(&ext[a].1));
    let flipped: Vec<(f32, f32)> = by_bottom
        .iter()
        .map(|&i| (page_height - ext[i].1, page_height - ext[i].0))
        .collect();
    let bottom_digits: Vec<bool> = by_bottom.iter().map(|&i| digit[i]).collect();
    let footer = header_count(&flipped, &bottom_digits, BAND * page_height, min_gap);

    let h = by_top[..header].to_vec();
    let f = by_bottom[..footer]
        .iter()
        .copied()
        .filter(|i| !h.contains(i))
        .collect();
    (h, f)
}

/// Words with no other word within `gap` on the same line.
fn isolated(line: &Line, gap: f32) -> impl Iterator<Item = &Word> {
    line.words.iter().enumerate().filter_map(move |(i, w)| {
        let left = i == 0 || w.x0 - line.words[i - 1].x1 >= gap;
        let right = i + 1 == line.words.len() || line.words[i + 1].x0 - w.x1 >= gap;
        (left && right).then_some(w)
    })
}

fn number(text: &str) -> Option<u32> {
    (text.len() <= 4 && !text.starts_with('0'))
        .then(|| text.parse().ok())
        .flatten()
}

/// The printed page number in the header/footer lines: an isolated `N`, `-N-` or `N/M`
/// centred on the page, or an `(N)` anywhere (JP). Footers are checked first.
pub fn page_label(
    footer: &[&Line],
    header: &[&Line],
    page_width: f32,
    line_height: f32,
) -> Option<String> {
    for line in footer.iter().chain(header) {
        for w in isolated(line, 2.0 * line_height) {
            let t = w.text.as_str();
            if let Some(n) = t
                .strip_prefix('(')
                .and_then(|t| t.strip_suffix(')'))
                .and_then(number)
            {
                return Some(n.to_string());
            }
            let centred = ((w.x0 + w.x1) / 2.0 - page_width / 2.0).abs() <= CENTRE * page_width;
            let core = t.trim_matches('-');
            let core = core.split('/').next().unwrap_or(core);
            if centred && let Some(n) = number(core) {
                return Some(n.to_string());
            }
        }
    }
    None
}

/// Column numbers printed in the header (US grants, EP): isolated numbers, not centred,
/// `n` in the left half and `n + 1` in the right half. If OCR found only one of them, the
/// other is inferred. The caller applies this only to two-column pages.
pub fn column_labels(header: &[&Line], page_width: f32, line_height: f32) -> Option<[u32; 2]> {
    let mut left = None;
    let mut right = None;
    for line in header {
        for w in isolated(line, 2.0 * line_height) {
            let c = (w.x0 + w.x1) / 2.0;
            if (c - page_width / 2.0).abs() <= CENTRE * page_width {
                continue;
            }
            if let Some(n) = number(&w.text) {
                if c < page_width / 2.0 {
                    left = Some(n);
                } else {
                    right = Some(n);
                }
            }
        }
    }
    match (left, right) {
        (Some(l), Some(r)) if r == l + 1 => Some([l, r]),
        (Some(l), None) => Some([l, l + 1]),
        (None, Some(r)) if r >= 2 => Some([r - 1, r]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(words: &[(&str, f32)], y0: f32) -> Line {
        Line {
            words: words
                .iter()
                .map(|&(t, x0)| Word {
                    text: t.into(),
                    x0,
                    y0,
                    x1: x0 + 20.0 * t.chars().count() as f32,
                    y1: y0 + 34.0,
                })
                .collect(),
        }
    }

    #[test]
    fn ep_header_gives_column_labels() {
        // EP A1 p4: "5   EP 3 614 251 A1   6" above two columns of body text.
        let header = line(
            &[
                ("5", 744.0),
                ("EP", 1050.0),
                ("3", 1110.0),
                ("614", 1140.0),
                ("251", 1220.0),
                ("A1", 1300.0),
                ("6", 1775.0),
            ],
            193.0,
        );
        let mut lines = vec![header];
        for i in 0..40 {
            lines.push(line(
                &[("body", 300.0), ("text", 400.0)],
                293.0 + 49.0 * i as f32,
            ));
        }
        let (h, f) = find(&lines, 3508.0, 22.0);
        assert_eq!(h, vec![0]);
        assert!(f.is_empty());
        let header: Vec<&Line> = h.iter().map(|&i| &lines[i]).collect();
        assert_eq!(column_labels(&header, 2480.0, 34.0), Some([5, 6]));
        assert_eq!(page_label(&[], &header, 2480.0, 34.0), None);
        // EP A1 p27: OCR missed the right column number.
        let one = line(&[("51", 744.0), ("EP", 1050.0), ("3", 1110.0)], 193.0);
        assert_eq!(column_labels(&[&one], 2480.0, 34.0), Some([51, 52]));
    }

    #[test]
    fn us_header_with_column_numbers_and_no_heading() {
        // US B2 p40: header, column numbers 22 px above the body (interline gap ~10 px).
        let mut lines = vec![
            line(
                &[("US", 1051.0), ("9,977,536", 1131.0), ("B2", 1339.0)],
                249.0,
            ),
            line(&[("13", 730.0)], 315.0),
            line(&[("14", 1672.0)], 315.0),
        ];
        for i in 0..40 {
            lines.push(line(
                &[("body", 318.0), ("text", 400.0)],
                371.0 + 46.0 * i as f32,
            ));
        }
        let (h, _) = find(&lines, 3508.0, 15.0);
        assert_eq!(h.len(), 3);
        let header: Vec<&Line> = h.iter().map(|&i| &lines[i]).collect();
        assert_eq!(column_labels(&header, 2479.0, 36.0), Some([13, 14]));
        // A heading without digits above a gap stays in the body.
        let mut lines = vec![line(&[("Description", 1100.0)], 300.0)];
        lines.extend((0..40).map(|i| line(&[("body", 318.0)], 400.0 + 46.0 * i as f32)));
        assert!(find(&lines, 3508.0, 15.0).0.is_empty());
    }

    #[test]
    fn centred_footer_number_is_the_page_label() {
        let mut lines: Vec<Line> = (0..30)
            .map(|i| line(&[("body", 300.0)], 300.0 + 49.0 * i as f32))
            .collect();
        lines.push(line(&[("3/66", 1200.0)], 3350.0));
        let (h, f) = find(&lines, 3508.0, 22.0);
        assert!(h.is_empty());
        assert_eq!(f, vec![30]);
        assert_eq!(
            page_label(&[&lines[30]], &[], 2480.0, 34.0),
            Some("3".into())
        );
        let jp = line(
            &[("(4)", 300.0), ("JP", 700.0), ("2024-177045", 760.0)],
            150.0,
        );
        assert_eq!(page_label(&[], &[&jp], 2480.0, 34.0), Some("4".into()));
    }
}
