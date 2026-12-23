//! Running headers and footers, printed page numbers and column numbers (ADR-0017, ADR-0027).
//!
//! A header is the group of lines at the top of the page (within `BAND`) that a blank gap of
//! at least `min_gap` separates from the rest; a footer likewise at the bottom. Each header
//! line must contain a digit (page, column or publication number, date), which keeps
//! headings such as "Description" in the body, and be short or sparse (less than
//! `SHORT` of the page width, or words covering less than `SPARSE` of its extent), which
//! keeps body lines full of reference numerals (KR, CN) in the body.

use crate::pipeline::ocr::{Line, Word};

/// Headers and footers lie within this fraction of the page height from the edge.
const BAND: f32 = 0.12;
/// A header line is shorter than this fraction of the page width…
const SHORT: f32 = 0.5;
/// …or its words cover less than this fraction of its extent.
const SPARSE: f32 = 0.6;
/// A page number is centred within this fraction of the page width.
const CENTRE: f32 = 0.08;

/// Line extent: (y0, y1).
fn extent(l: &Line) -> (f32, f32) {
    let y0 = l.words.iter().map(|w| w.y0).fold(f32::MAX, f32::min);
    let y1 = l.words.iter().map(|w| w.y1).fold(f32::MIN, f32::max);
    (y0, y1)
}

/// True if `l` can be part of a header or footer: a digit, and short or sparse.
fn marginal(l: &Line, page_width: f32) -> bool {
    let digit = l
        .words
        .iter()
        .any(|w| w.text.chars().any(|c| c.is_ascii_digit()));
    let x0 = l.words.iter().map(|w| w.x0).fold(f32::MAX, f32::min);
    let x1 = l.words.iter().map(|w| w.x1).fold(f32::MIN, f32::max);
    let covered: f32 = l.words.iter().map(|w| w.x1 - w.x0).sum();
    let width = (x1 - x0).max(1.0);
    // A bold line is a heading (`1 Introduction` at the top of an NPL page), not furniture.
    let bold = l.words.iter().all(|w| w.style.bold);
    // A line opening a numbered paragraph is body text, however sparse (EP 24943010,
    // born-digital: `[00207] FIG. 11A …` and its last line joined the header group of three
    // pages and were removed).
    let numbered = l
        .words
        .first()
        .is_some_and(|w| crate::pipeline::patent::paranum::is_paragraph_number(&w.text));
    digit && !bold && !numbered && (width < SHORT * page_width || covered / width < SPARSE)
}

/// Number of lines, counted from the top (`extents` sorted by y), that form a header: the
/// largest k such that the first k lines are marginal, end above `limit`, and a gap of at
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
pub fn find(
    lines: &[Line],
    page_width: f32,
    page_height: f32,
    min_gap: f32,
) -> (Vec<usize>, Vec<usize>) {
    let ext: Vec<(f32, f32)> = lines.iter().map(extent).collect();
    let digit: Vec<bool> = lines.iter().map(|l| marginal(l, page_width)).collect();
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

/// Two candidates are the same running header or footer if they share at least this
/// share of their words (digits masked): `EP 22 917 455.2 DESCRIPTION (08.05.2026) 1→2`,
/// `… *AMENDED* 10→1` and `… CLAIMS (08.05.2026) 2→1/3` are one header.
const SIMILAR: f32 = 0.5;

/// A candidate's words in order of their text, joined without spaces: OCR spaces CJK
/// headers differently from page to page (TW `115年07月02日 所提修正` and
/// `115年07月02日所提修正`), and such lines are the same header.
fn joined(words: &std::collections::HashSet<String>) -> String {
    let mut chars: Vec<char> = words.iter().flat_map(|w| w.chars()).collect();
    chars.sort_unstable();
    chars.into_iter().collect()
}

/// For each page's header/footer candidates (texts), whether it is a running header or
/// footer: digits only (page and column numbers), or similar (`SIMILAR`) to a candidate
/// on at least `min(3, pages)` pages, its own included. A one-off line (the end of a
/// paragraph from the previous page) is not.
pub fn repeated(candidates: &[Vec<String>]) -> Vec<Vec<bool>> {
    // Words with every digit as `#`, so numbers of the same shape match.
    let words = |t: &str| -> std::collections::HashSet<String> {
        t.split_whitespace()
            .map(|w| {
                w.chars()
                    .map(|c| if c.is_ascii_digit() { '#' } else { c })
                    .collect()
            })
            .collect()
    };
    let pages: Vec<Vec<std::collections::HashSet<String>>> = candidates
        .iter()
        .map(|page| page.iter().map(|t| words(t)).collect())
        .collect();
    let similar = |a: &std::collections::HashSet<String>, b: &std::collections::HashSet<String>| {
        let shared = a.intersection(b).count() as f32;
        let all = a.union(b).count().max(1) as f32;
        shared / all >= SIMILAR || joined(a) == joined(b)
    };
    let need = candidates.len().clamp(1, 3);
    candidates
        .iter()
        .zip(&pages)
        .map(|(page, sets)| {
            page.iter()
                .zip(sets)
                .map(|(t, set)| {
                    let digits_only = t
                        .chars()
                        .all(|c| !c.is_alphanumeric() || c.is_ascii_digit());
                    digits_only
                        || pages
                            .iter()
                            .filter(|other| other.iter().any(|o| similar(set, o)))
                            .count()
                            >= need
                })
                .collect()
        })
        .collect()
}

/// Longest text (without spaces) of a page-furniture block: `-10-`, `- 9 -`, `12`.
const FURNITURE_CHARS: usize = 8;

/// How many blocks at the end of a page's body are page furniture: one short line without
/// letters, such as a page number printed right after the text of a short page (`-10-`)
/// or one whose digit OCR missed (`-`). The margin search misses them there. Not a
/// paragraph number alone above a formula image (EP 1 725 046 B1: `[0266]` at a page's
/// foot).
pub fn furniture_tail(blocks: &[Vec<Line>]) -> usize {
    blocks
        .iter()
        .rev()
        .take_while(|b| {
            let text: String = b
                .iter()
                .map(|l| l.text())
                .collect::<String>()
                .split_whitespace()
                .collect();
            b.len() == 1
                && !text.is_empty()
                && text.chars().count() <= FURNITURE_CHARS
                && (!text.chars().any(char::is_alphabetic) || inserted(&text).is_some())
                && !crate::pipeline::patent::paranum::is_paragraph_number(&text)
        })
        .count()
}

/// Whether the first line of a page's body is page furniture: one short centred line
/// without letters (a page number printed just above the text, as the claims pages of
/// edrex scans have), which the margin search misses for want of a gap below it.
pub fn furniture_head(blocks: &[Vec<Line>], page_width: f32) -> bool {
    let Some(line) = blocks.first().and_then(|b| b.first()) else {
        return false;
    };
    let text: String = line.text().split_whitespace().collect();
    let (x0, x1) = match (line.words.first(), line.words.last()) {
        (Some(a), Some(b)) => (a.x0, b.x1),
        _ => return false,
    };
    let centred = ((x0 + x1) / 2.0 - page_width / 2.0).abs() < 0.1 * page_width;
    centred
        && !text.is_empty()
        && text.chars().count() <= FURNITURE_CHARS
        && (!text.chars().any(char::is_alphabetic) || inserted(&text).is_some())
        && !crate::pipeline::patent::paranum::is_paragraph_number(&text)
}

/// Words with no other word within `gap` on the same line.
fn isolated(line: &Line, gap: f32) -> impl Iterator<Item = &Word> {
    line.words.iter().enumerate().filter_map(move |(i, w)| {
        let left = i == 0 || w.x0 - line.words[i - 1].x1 >= gap;
        let right = i + 1 == line.words.len() || line.words[i + 1].x0 - w.x1 >= gap;
        (left && right).then_some(w)
    })
}

/// An inserted page's number (`1a`, `12b`; EP amended descriptions insert pages between the
/// filed ones), as printed or as OCR reads a `1` before a letter (`la`, `Ia`): normalised.
pub fn inserted(text: &str) -> Option<String> {
    let t = text.trim_matches(|c: char| c == '-' || c.is_whitespace());
    let mut chars = t.chars();
    let letter = chars.next_back()?;
    let head: String = chars.collect();
    if !('a'..='d').contains(&letter) {
        return None;
    }
    let digits = match head.as_str() {
        "l" | "I" => "1".to_string(),
        h if (1..=3).contains(&h.len())
            && h.chars().all(|c| c.is_ascii_digit())
            && !h.starts_with('0') =>
        {
            h.to_string()
        }
        _ => return None,
    };
    Some(format!("{digits}{letter}"))
}

/// The page's own number in an edrex header (`EP 12 345 678.9  DESCRIPTION (14.03.2024)  1 →
/// 1(a)`: this page `1`, the next `1(a)`), drawn as text over the scan: exact, and on every
/// page. A drawing sheet's (`2/10 → 3/10`) is left to the sheet rules. The header may be read
/// as several lines (`EP 12 345 678.9`, `DESCRIPTION …`, `1 (part 2) → 2`): `EP` on any of them.
pub fn edrex_label<'a>(lines: impl IntoIterator<Item = &'a Line>) -> Option<String> {
    let texts: Vec<String> = lines.into_iter().map(|l| l.text()).collect();
    if !texts
        .iter()
        .any(|t| t.split_whitespace().any(|w| w == "EP"))
    {
        return None;
    }
    for text in &texts {
        let Some((before, _)) = text.split_once('→') else {
            continue;
        };
        // `1 (part 2) → 2`: the second part of page 1, labelled as printed.
        let words: Vec<&str> = before.split_whitespace().collect();
        if let [.., n, part, m] = words[..]
            && part.eq_ignore_ascii_case("(part")
            && let Some(m) = m.strip_suffix(')')
            && number(n).is_some()
            && number(m).is_some()
        {
            return Some(format!("{n} (part {m})"));
        }
        let this = before.split_whitespace().last()?;
        if this.contains('/') {
            return None;
        }
        let plain = this.replace(['(', ')'], "");
        if let Some(n) = number(&plain) {
            return Some(n.to_string());
        }
        return inserted(&plain);
    }
    None
}

fn number(text: &str) -> Option<u32> {
    (text.len() <= 4 && !text.starts_with('0'))
        .then(|| text.parse().ok())
        .flatten()
}

/// The printed page number in the header/footer lines: an isolated `N`, `-N-` or `N/M`
/// centred on the page, or an `(N)` first on its line anywhere (JP `(4) JP 2024-177045`;
/// an equation number comes last). Footers are checked first.
pub fn page_label(
    footer: &[&Line],
    header: &[&Line],
    page_width: f32,
    line_height: f32,
) -> Option<String> {
    for line in footer.iter().chain(header) {
        for w in isolated(line, 2.0 * line_height) {
            let t = w.text.as_str();
            let first = std::ptr::eq(w, &line.words[0]);
            if first
                && let Some(n) = t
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
            if centred && let Some(n) = inserted(t) {
                return Some(n);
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
                    style: Default::default(),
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
        let (h, f) = find(&lines, 2480.0, 3508.0, 22.0);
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
        let (h, _) = find(&lines, 2480.0, 3508.0, 15.0);
        assert_eq!(h.len(), 3);
        let header: Vec<&Line> = h.iter().map(|&i| &lines[i]).collect();
        assert_eq!(column_labels(&header, 2479.0, 36.0), Some([13, 14]));
        // A heading without digits above a gap stays in the body.
        let mut lines = vec![line(&[("Description", 1100.0)], 300.0)];
        lines.extend((0..40).map(|i| line(&[("body", 318.0)], 400.0 + 46.0 * i as f32)));
        assert!(find(&lines, 2480.0, 3508.0, 15.0).0.is_empty());
        // KR: a dense body line full of reference numerals above a paragraph gap.
        let mut lines = vec![
            line(&[("등록특허10-1444091", 1805.0)], 129.0),
            line(&[("[0015]", 24.0)], 250.0),
        ];
        // Dense: words one after another, 10 px apart, across the page.
        for _ in 0..12 {
            let x = lines[1].words.last().unwrap().x1 + 10.0;
            let w = line(&[("실시예(151)", x)], 250.0).words;
            lines[1].words.extend(w);
        }
        lines.extend((0..40).map(|i| line(&[("body", 258.0)], 397.0 + 60.0 * i as f32)));
        assert_eq!(find(&lines, 2480.0, 3508.0, 16.0).0, vec![0]);
    }

    #[test]
    fn cjk_headers_match_however_ocr_spaced_them() {
        let c = |t: &str| vec![t.to_string()];
        let r = repeated(&[
            c("115年07月02日所提修正"),
            c("115年07月02日 所提修正"),
            c("115年07月02日所提修正"),
            c("115年07月02日 所提修正"),
        ]);
        assert!(r.iter().all(|p| p[0]), "{r:?}");
    }

    #[test]
    fn running_headers_repeat_one_offs_dont() {
        let pages: Vec<Vec<String>> = vec![
            vec!["등록특허10-1444091".into()],
            vec![
                "등록특허10-1444091".into(),
                "스플레이부(151)에 표시될 수 있다.".into(),
            ],
            vec!["등록특허10-1444091".into(), "7/56".into()],
            vec!["13".into(), "14".into()],
        ];
        assert_eq!(
            repeated(&pages),
            [
                vec![true],
                vec![true, false],
                vec![true, true],
                vec![true, true]
            ]
        );
        // A single page: nothing to compare with, keep.
        assert_eq!(repeated(&[vec!["Page header 1".into()]]), [vec![true]]);
    }

    #[test]
    fn a_paragraph_number_is_no_page_furniture() {
        let w = |t: &str| Word {
            text: t.into(),
            x0: 100.0,
            y0: 3000.0,
            x1: 200.0,
            y1: 3040.0,
            style: Default::default(),
        };
        let block = |t: &str| vec![Line { words: vec![w(t)] }];
        assert_eq!(furniture_tail(&[block("text"), block("-10-")]), 1);
        assert_eq!(furniture_tail(&[block("text"), block("[0266]")]), 0);
    }

    #[test]
    fn centred_footer_number_is_the_page_label() {
        let mut lines: Vec<Line> = (0..30)
            .map(|i| line(&[("body", 300.0)], 300.0 + 49.0 * i as f32))
            .collect();
        lines.push(line(&[("3/66", 1200.0)], 3350.0));
        let (h, f) = find(&lines, 2480.0, 3508.0, 22.0);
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

    #[test]
    fn inserted_pages_and_edrex_headers() {
        assert_eq!(inserted("1a").as_deref(), Some("1a"));
        assert_eq!(inserted("la").as_deref(), Some("1a"));
        assert_eq!(inserted("Ib").as_deref(), Some("1b"));
        assert_eq!(inserted("12c").as_deref(), Some("12c"));
        for t in ["a", "le", "La", "01a", "1234a", "1A", "the"] {
            assert_eq!(inserted(t), None, "{t}");
        }
        let header = |t: &str| {
            line(
                &t.split(' ').map(|w| (w, 100.0)).collect::<Vec<_>>(),
                3400.0,
            )
        };
        let label = |t: &str| edrex_label([&header(t)]);
        assert_eq!(
            label("EP 12 345 678.9 DESCRIPTION (14.03.2024) 1 → 1(a)").as_deref(),
            Some("1")
        );
        assert_eq!(
            label("EP 12 345 678.9 DESCRIPTION (14.03.2024) 1(a) → 2").as_deref(),
            Some("1a")
        );
        assert_eq!(
            label("EP 12 345 678.9 CLAIMS (14.03.2024) 2→3").as_deref(),
            Some("2")
        );
        assert_eq!(
            label("EP 12 345 678.9 DESCRIPTION (14.03.2024) *AMENDED* 1 (part 2) → 2").as_deref(),
            Some("1 (part 2)")
        );
        assert_eq!(
            label("EP 12 345 678.9 DESCRIPTION (14.03.2024) 1(a) → 2").as_deref(),
            Some("1a")
        );
        // Read as three lines.
        let parts = [
            header("EP 12 345 678.9"),
            header("CLAIMS (14.03.2024)"),
            header("1 (part 2) → 2"),
        ];
        assert_eq!(edrex_label(&parts).as_deref(), Some("1 (part 2)"));
        assert_eq!(edrex_label([&parts[2]]), None, "no EP: no edrex header");
        assert_eq!(
            label("EP 12 345 678.9 DRAWING (14.03.2024) 2/10 → 3/10"),
            None
        );
        assert_eq!(label("a → b without the office's number"), None);
    }
}
