//! Paragraph structure on top of the OCR blocks: paragraph numbers start paragraphs
//! (ADR-0006, ADR-0019), and a paragraph broken by a column change is joined again.
//!
//! A block is a list of lines (one OCR paragraph). All functions take blocks in reading
//! order and return them in reading order.

use crate::pipeline::ocr::{Line, Word};
use crate::pipeline::patent::paranum::{is_claim_label, is_paragraph_number};

pub type Block = Vec<Line>;

fn starts_with_number(line: &Line) -> bool {
    line.words
        .first()
        .is_some_and(|w| is_paragraph_number(&w.text))
}

fn lone_number(line: &Line) -> Option<&Word> {
    match &line.words[..] {
        [w] if is_paragraph_number(&w.text) => Some(w),
        _ => None,
    }
}

/// A hanging-column line that is only a claim label (`[Revendication 3]`, after
/// `join_claim_labels`).
fn lone_label(line: &Line) -> Option<&Word> {
    match &line.words[..] {
        [w] if is_claim_label(&w.text) || is_claim_number(&w.text) => Some(w),
        _ => lone_number(line),
    }
}

/// A number of 1–3 digits without a leading zero.
fn is_bare_number(t: &str) -> bool {
    (1..=3).contains(&t.len()) && t.chars().all(|c| c.is_ascii_digit()) && !t.starts_with('0')
}

/// A claim number alone in the margin (`1.`, `12.`; OCR reads `1.` as `l.` or `I.`), as
/// the claims documents of an EP file print them. The full stop keeps out gutter line
/// numbers (`5`, `10`) and page numbers.
fn is_claim_number(t: &str) -> bool {
    match t.strip_suffix('.') {
        Some("l" | "I") => true,
        Some(n) => {
            (1..=3).contains(&n.len())
                && n.chars().all(|c| c.is_ascii_digit())
                && !n.starts_with('0')
        }
        None => false,
    }
}

/// A line that is exactly `[Revendication` `3]` becomes one word, so the label can hang
/// like a paragraph number (FR A1 claims).
fn join_claim_labels(blocks: &mut [Block]) {
    for l in blocks.iter_mut().flatten() {
        if let [a, b] = &l.words[..] {
            let text = format!("{} {}", a.text, b.text);
            if is_claim_label(&text) {
                let mut w = a.clone();
                w.text = text;
                (w.x1, w.y0, w.y1) = (b.x1.max(a.x1), a.y0.min(b.y0), a.y1.max(b.y1));
                l.words = vec![w];
            }
        }
    }
}

/// Hanging paragraph numbers (KR, WO, FR: a margin column of numbers left of the text):
/// a line holding only a paragraph number is moved to the front of the text line beside
/// it (vertical overlap of at least half its height, to its right), and that line then
/// starts a block. Numbers with no line beside them stay where they are. Returns the
/// number of numbers moved.
pub fn attach_hanging(mut blocks: Vec<Block>) -> (Vec<Block>, usize) {
    join_claim_labels(&mut blocks);
    // A bare number (`36`, printed without its full stop) hangs when it is aligned with
    // the page's claim numbers `N.` (EP13817261 CLMS: `35.`, `36`, `37.`).
    let label_xs: Vec<f32> = blocks
        .iter()
        .flatten()
        .filter_map(|l| match &l.words[..] {
            [w] if is_claim_number(&w.text) => Some(w.x0),
            _ => None,
        })
        .collect();
    let lone = |l: &Line| -> Option<Word> {
        lone_label(l).cloned().or_else(|| match &l.words[..] {
            [w] if is_bare_number(&w.text)
                && label_xs.iter().any(|&x| (x - w.x0).abs() < w.y1 - w.y0) =>
            {
                Some(w.clone())
            }
            // A paragraph number that lost a bracket in a margin column (FR A1 scans:
            // `[0061`, `[0062` beside short formula lines), its brackets restored.
            [w] => crate::pipeline::patent::numbering::bare_label(&w.text).map(|(n, width)| Word {
                text: format!("[{n:0width$}]"),
                ..w.clone()
            }),
            _ => None,
        })
    };
    // Where the page's text lines begin (see the claim-number rule below).
    let text_left = blocks
        .iter()
        .flatten()
        .filter(|l| l.words.len() >= 2 && lone(l).is_none())
        .map(|l| l.words[0].x0)
        .fold(f32::MAX, f32::min);
    // (block, line) of each lone number, and of its target line.
    let mut moves: Vec<((usize, usize), (usize, usize))> = Vec::new();
    for (bi, b) in blocks.iter().enumerate() {
        for (li, l) in b.iter().enumerate() {
            let Some(n) = lone(l) else { continue };
            let h = n.y1 - n.y0;

            let target = blocks
                .iter()
                .enumerate()
                .flat_map(|(tb, b)| b.iter().enumerate().map(move |(tl, l)| (tb, tl, l)))
                .filter(|&(_, _, l)| lone(l).is_none() && !l.words.is_empty())
                .filter(|&(_, _, l)| {
                    let (y0, y1) = (l.words[0].y0, l.words[0].y1);
                    let overlap = n.y1.min(y1) - n.y0.max(y0);
                    l.words[0].x0 > n.x1 && overlap >= 0.5 * h
                })
                .min_by(|a, b| a.2.words[0].x0.total_cmp(&b.2.words[0].x0));
            // A claim number `N.` hangs in the margin (left of where text lines begin) or at
            // a first-line indent with its text right after it; a word `100.` wrapped alone
            // at the end of a left column is a column gap away from the right column's line.
            let target = target.filter(|&(_, _, l)| {
                !is_claim_number(&n.text) || n.x1 <= text_left + h || l.words[0].x0 - n.x1 < h
            });
            if let Some((tb, tl, _)) = target {
                moves.push(((bi, li), (tb, tl)));
            }
        }
    }
    if moves.is_empty() {
        return (blocks, 0);
    }
    let count = moves.len();
    let mut blocks = blocks;
    // Prepend each number to its target line, and mark the target as a block start.
    let mut starts = std::collections::HashSet::new();
    for &((bi, li), (tb, tl)) in &moves {
        let mut w = blocks[bi][li].words[0].clone();
        if matches!(w.text.as_str(), "l." | "I.") {
            w.text = "1.".into();
        }
        blocks[tb][tl].words.insert(0, w);
        starts.insert((tb, tl));
    }
    let removed: std::collections::HashSet<(usize, usize)> =
        moves.iter().map(|&(from, _)| from).collect();
    let mut out = Vec::new();
    for (bi, b) in blocks.into_iter().enumerate() {
        let mut cur: Block = Vec::new();
        for (li, l) in b.into_iter().enumerate() {
            if removed.contains(&(bi, li)) {
                continue;
            }
            if starts.contains(&(bi, li)) && !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            cur.push(l);
        }
        if !cur.is_empty() {
            out.push(cur);
        }
    }
    (out, count)
}

/// Most line heights between a lone paragraph number and the block it numbers.
const LONE_GAP: f32 = 3.0;

/// A block that is only a paragraph number (JP `【0001】` on its own line) is merged into
/// the next block, so the paragraph starts with its number, when that block starts right
/// below it (within `LONE_GAP` line heights): a number above a formula image keeps its own
/// paragraph (EP 1 725 046 B1: `[0265]`, the image, then the heading `1-3) Isotropic …`).
pub fn merge_lone_numbers(blocks: Vec<Block>) -> Vec<Block> {
    let mut out = Vec::new();
    let mut pending: Option<Word> = None;
    for mut b in blocks {
        if let [l] = &b[..]
            && let Some(w) = lone_number(l)
        {
            if let Some(p) = pending.replace(w.clone()) {
                out.push(vec![Line { words: vec![p] }]);
            }
            continue;
        }
        if let Some(p) = pending.take() {
            let top = b[0].words.iter().map(|w| w.y0).fold(f32::MAX, f32::min);
            // Not into a paragraph with its own number (CN: `[0086]` above a table image,
            // then `[0087] 注：…`).
            if top - p.y1 <= LONE_GAP * (p.y1 - p.y0).max(1.0) && !starts_item(&b[0]) {
                b[0].words.insert(0, p);
            } else {
                out.push(vec![Line { words: vec![p] }]);
            }
        }
        out.push(b);
    }
    out.extend(pending.map(|p| vec![Line { words: vec![p] }]));
    out
}

/// True if the line starts a new item: a paragraph number, or a JP section heading in
/// lenticular brackets (`【背景技術】`, `【請求項１】`).
fn starts_item(line: &Line) -> bool {
    starts_with_number(line) || line.words.first().is_some_and(|w| w.text.starts_with('【'))
}

/// Splits blocks before every line (other than the first) that starts with a paragraph
/// number or a JP section heading, or with a claim number (`10 .根据…`, `3. The method`)
/// right after a sentence end (ADR-0043). Returns the number of splits.
pub fn split_at_numbers(blocks: Vec<Block>) -> (Vec<Block>, usize) {
    let mut out = Vec::new();
    let mut splits = 0;
    let ended = |l: &Line| {
        l.words
            .last()
            .is_some_and(|w| w.text.ends_with(['.', '。', '．', ';', '；', ':', '：']))
    };
    for b in blocks {
        let mut cur: Block = Vec::new();
        for l in b {
            let claim = cur.last().is_some_and(ended)
                && crate::pipeline::patent::claims::leading_number(&l.text()).is_some();
            if (starts_item(&l) || claim) && !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
                splits += 1;
            }
            cur.push(l);
        }
        if !cur.is_empty() {
            out.push(cur);
        }
    }
    (out, splits)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Column {
    Left,
    Right,
    Full,
}

fn column(b: &Block, page_width: f32) -> Column {
    let x0 = b
        .iter()
        .flat_map(|l| &l.words)
        .map(|w| w.x0)
        .fold(f32::MAX, f32::min);
    let x1 = b
        .iter()
        .flat_map(|l| &l.words)
        .map(|w| w.x1)
        .fold(f32::MIN, f32::max);
    if x1 <= 0.55 * page_width {
        Column::Left
    } else if x0 >= 0.45 * page_width {
        Column::Right
    } else {
        Column::Full
    }
}

fn text_end(b: &Block) -> Option<&str> {
    b.last()?.words.last().map(|w| w.text.as_str())
}

/// Minimum share of lines in each column for a two-column page.
const COLUMN_SHARE: f32 = 0.25;

/// Shares of lines lying within the left and within the right half of the page.
fn half_shares(blocks: &[Block], page_width: f32) -> (f32, f32) {
    let lines: Vec<&Line> = blocks
        .iter()
        .flatten()
        .filter(|l| !l.words.is_empty())
        .collect();
    let share = |f: &dyn Fn(&Line) -> bool| {
        lines.iter().filter(|l| f(l)).count() as f32 / lines.len().max(1) as f32
    };
    (
        share(&|l| l.words.last().unwrap().x1 <= 0.55 * page_width),
        share(&|l| l.words[0].x0 >= 0.45 * page_width),
    )
}

/// True if at least `COLUMN_SHARE` of the lines lie in each half of the page.
pub fn two_columns(blocks: &[Block], page_width: f32) -> bool {
    let (left, right) = half_shares(blocks, page_width);
    left >= COLUMN_SHARE && right >= COLUMN_SHARE
}

/// True if most lines lie within one half of the page: a two-column page, including a last
/// page whose right column is short or empty. Single-column lines span both halves.
pub fn columnar(blocks: &[Block], page_width: f32) -> bool {
    let (left, right) = half_shares(blocks, page_width);
    left + right >= 0.5
}

fn top(b: &Block) -> f32 {
    b.iter()
        .flat_map(|l| &l.words)
        .map(|w| w.y0)
        .fold(f32::MAX, f32::min)
}

fn bottom(b: &Block) -> f32 {
    b.last().map_or(f32::MIN, |l| {
        l.words.iter().map(|w| w.y1).fold(f32::MIN, f32::max)
    })
}

/// How many normal gaps a sentence running on to the next line may cross (`continuations`).
const OPEN_GAP: f32 = 3.0;

/// How a line starts, for joining it to the line before.
#[derive(Debug, PartialEq)]
enum Start {
    /// A bracket that starts a new item: INID field "(45)", "[0012]", JP section "【図1】".
    Bracket,
    Lower,
    Other,
}

/// A reference numeral followed by a lower-case word ("(140) are configured", common in
/// claims) is running text starting in lower case, not a bracketed item.
fn line_start(line: &Line) -> Start {
    let mut words = line.words.iter().map(|w| w.text.as_str());
    let Some(first) = words.next() else {
        return Start::Bracket;
    };
    let lower = |w: &str| w.chars().next().is_some_and(char::is_lowercase);
    if first.starts_with(['(', '[', '【', '（']) {
        let numeral = first.strip_prefix('(').and_then(|t| t.strip_suffix(')'));
        return match numeral {
            Some(n) if n.chars().all(|c| c.is_ascii_digit()) && words.next().is_some_and(lower) => {
                Start::Lower
            }
            _ => {
                // An item marker: `(45)`, `(a)`, `(iv)`, `[0012]`, `【図1】`. An aside or
                // abbreviation in parentheses runs on (`(e.g., wheel type`, `(MCU), a`).
                let inner = first
                    .trim_start_matches(['(', '['])
                    .trim_end_matches([')', ']', ',', ';', '.']);
                let marker = !first.starts_with('(')
                    || inner.chars().all(|c| c.is_ascii_digit())
                    || inner.chars().count() == 1
                    || !inner.is_empty() && inner.chars().all(|c| "ivxlc".contains(c))
                    || !first.contains(')');
                if marker {
                    Start::Bracket
                } else if lower(inner) {
                    Start::Lower
                } else {
                    Start::Other
                }
            }
        };
    }
    // A reference numeral before a lower-case word (`140 may be implemented`) runs on.
    if first.chars().all(|c| c.is_ascii_digit()) && words.next().is_some_and(lower) {
        return Start::Lower;
    }
    if lower(first) {
        Start::Lower
    } else {
        Start::Other
    }
}

/// For each block, whether it continues the previous block (never if it starts with a
/// bracket item, `line_start`). Two cases, where `hyphen` = the previous block ends in a hyphen,
/// `lower` = this block starts in lowercase, `open` = the previous block ends without
/// sentence punctuation on a full-width line:
/// - column break, on two-column pages only: the first block of the right column after a
///   left-column block, if `hyphen || lower || open`;
/// - OCR split inside a column: the next line directly below (gap < `min_gap`), if
///   `hyphen && lower` or `lower && open` (a lowercase start alone may be a list item).
pub fn continuations(
    blocks: &[Block],
    page_width: f32,
    line_height: f32,
    min_gap: f32,
) -> Vec<bool> {
    let mut out = vec![false; blocks.len()];
    let two = two_columns(blocks, page_width);
    for i in 1..blocks.len() {
        let (prev, next) = (&blocks[i - 1], &blocks[i]);
        let start = line_start(&next[0]);
        if start == Start::Bracket {
            continue;
        }
        let Some(end) = text_end(prev) else { continue };
        let hyphen = end.ends_with(['-', '–']);
        let lower = start == Start::Lower;
        let right_edge = prev
            .iter()
            .flat_map(|l| &l.words)
            .map(|w| w.x1)
            .fold(f32::MIN, f32::max);
        let full = prev
            .last()
            .and_then(|l| l.words.last())
            .is_some_and(|w| w.x1 >= right_edge - 2.0 * line_height);
        let open =
            !end.ends_with(['.', '!', '?', ':', ';', '。', '！', '？', '：', '；', '．']) && full;
        let (cp, cn) = (column(prev, page_width), column(next, page_width));
        let column_break = two && cp == Column::Left && cn == Column::Right;
        // On a single-column page a short line lies within the left half without being in
        // a left column: there, blocks that overlap horizontally are in the same column
        // (blocks side by side, such as table cells, are not).
        let overlap = |a: &Block, b: &Block| {
            let span = |b: &Block| {
                let words = || b.iter().flat_map(|l| &l.words);
                (
                    words().map(|w| w.x0).fold(f32::MAX, f32::min),
                    words().map(|w| w.x1).fold(f32::MIN, f32::max),
                )
            };
            let ((a0, a1), (b0, b1)) = (span(a), span(b));
            a0 < b1 && b0 < a1
        };
        let same_column = cp == cn || (!two && overlap(prev, next));
        let gap = top(next) - bottom(prev);
        let adjacent = same_column && (0.0..min_gap).contains(&gap);
        // A sentence running on (full line without final punctuation, lower-case start)
        // may cross a wider gap: edrex pushes lines down to make room for an edit.
        let below = same_column && (0.0..OPEN_GAP * min_gap).contains(&gap);
        // A short line that stops mid-phrase (no punctuation on its last two words, unlike
        // "…over time, and" closing a claim item): edrex wraps edits into short lines.
        let mid_phrase = prev.last().is_some_and(|l| {
            let n = l.words.len();
            n >= 2
                && l.words[n - 2..]
                    .iter()
                    .all(|w| w.text.chars().last().is_some_and(char::is_alphanumeric))
        });
        // A full line without final punctuation runs on, also into a capitalised word
        // ("…Provisional Patent" / "Application No. …") on the next line directly below.
        out[i] = (column_break && (hyphen || lower || open))
            || (adjacent && lower && (hyphen || mid_phrase))
            || (adjacent && open)
            || (below && lower && open);
    }
    out
}

/// Whether a page's first block `next` continues the previous page's last block `prev`
/// (a paragraph running over the page break): as at a column break, unless `next` starts
/// with a bracket or a paragraph number, `prev` ends with a hyphen, `next` starts in lower
/// case, or `prev`'s last line runs to the block's right edge (of two lines or more)
/// without terminal punctuation (Latin or CJK).
pub fn continues_page(prev: &[Line], next: &[Line]) -> bool {
    let Some(first) = next.first().and_then(|l| l.words.first()) else {
        return false;
    };
    let start = line_start(&next[0]);
    if start == Start::Bracket || is_paragraph_number(&first.text) {
        return false;
    }
    // A claim starts a paragraph (HK40075306B: the claims page is not the end of the CN
    // front page, whose last line `CN 115148217 B` reaches the right edge), also after a
    // heading in the same block (KR: `명 세 서 청구범위 청구항 1`).
    let block: String = next.iter().map(Line::text).collect::<Vec<_>>().join(" ");
    if crate::pipeline::patent::claims::leading_number(&block).is_some() {
        return false;
    }
    let Some(last) = prev.last().and_then(|l| l.words.last()) else {
        return false;
    };
    let end = last.text.as_str();
    // A word split by a hyphen: a letter before it (not `-10-`).
    let hyphen = end
        .strip_suffix(['-', '–'])
        .and_then(|stem| stem.chars().last())
        .is_some_and(char::is_alphabetic);
    let lower = start == Start::Lower;
    let right_edge = prev
        .iter()
        .flat_map(|l| &l.words)
        .map(|w| w.x1)
        .fold(f32::MIN, f32::max);
    let height = last.y1 - last.y0;
    // A one-line block always reaches its own right edge: no evidence.
    let full = prev.len() >= 2 && last.x1 >= right_edge - 2.0 * height;
    let terminal = ['.', '!', '?', ':', ';', '。', '．', '！', '？', '：', '；'];
    let open = !end.ends_with(terminal) && full;
    // A sentence never ends with a comma, however short its last line: in scripts without
    // lower case the only sign it runs on (a Korean claim's `제2항에 있어서,` closing a page;
    // these were joined only by a stale flag before, ADR-0174).
    let comma = end.ends_with([',', '，', '、']);
    hyphen || lower || open || comma
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(words: &[&str], x0: f32, y0: f32) -> Line {
        let mut x = x0;
        Line {
            words: words
                .iter()
                .map(|t| {
                    let w = Word {
                        text: t.to_string(),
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

    fn texts(blocks: &[Block]) -> Vec<String> {
        blocks
            .iter()
            .map(|b| b.iter().map(Line::text).collect::<Vec<_>>().join(" / "))
            .collect()
    }

    #[test]
    fn hanging_numbers_join_their_line() {
        // KR: numbers in a margin column (one OCR block), text in another.
        let numbers = vec![
            line(&["[0015]"], 200.0, 500.0),
            line(&["[0016]"], 200.0, 700.0),
        ];
        let text = vec![
            line(&["first", "para"], 420.0, 498.0),
            line(&["goes", "on"], 420.0, 550.0),
            line(&["second", "para"], 420.0, 702.0),
        ];
        let (b, n) = attach_hanging(vec![numbers, text]);
        assert_eq!(n, 2);
        assert_eq!(
            texts(&b),
            ["[0015] first para / goes on", "[0016] second para"]
        );
    }

    #[test]
    fn lone_number_merges_into_next_block() {
        let b = merge_lone_numbers(vec![
            vec![line(&["【0001】"], 300.0, 100.0)],
            vec![line(&["本発明は"], 340.0, 150.0)],
        ]);
        assert_eq!(texts(&b), ["【0001】 本発明は"]);
    }

    #[test]
    fn lone_number_far_above_or_before_a_number_stays() {
        // EP 1 725 046 B1: `[0265]`, a formula image, then a heading five lines down.
        let b = merge_lone_numbers(vec![
            vec![line(&["[0265]"], 300.0, 100.0)],
            vec![line(&["1-3)", "Isotropic"], 300.0, 400.0)],
        ]);
        assert_eq!(texts(&b), ["[0265]", "1-3) Isotropic"]);
        // CN: `[0086]` above a table image, then `[0087] 注：…`.
        let b = merge_lone_numbers(vec![
            vec![line(&["[0086]"], 300.0, 100.0)],
            vec![line(&["[0087]", "注"], 300.0, 150.0)],
        ]);
        assert_eq!(texts(&b), ["[0086]", "[0087] 注"]);
    }

    #[test]
    fn hanging_numbers_without_brackets_join_their_line() {
        // FR A1 scans: `[0061`, `[0062` in a margin column beside short formula lines.
        let numbers = vec![
            line(&["[0061"], 200.0, 500.0),
            line(&["[0062"], 200.0, 575.0),
        ];
        let text = vec![
            line(&["E1a(n1)=b1"], 420.0, 498.0),
            line(&["avec", "n,=1,499"], 420.0, 573.0),
        ];
        let (_, n) = attach_hanging(vec![numbers, text]);
        assert_eq!(n, 2);
    }

    #[test]
    fn inline_numbers_split_blocks() {
        let (b, n) = split_at_numbers(vec![vec![
            line(&["[0034]", "a"], 300.0, 100.0),
            line(&["b."], 300.0, 150.0),
            line(&["[0035]", "c"], 300.0, 200.0),
        ]]);
        assert_eq!(n, 1);
        assert_eq!(texts(&b), ["[0034] a / b.", "[0035] c"]);
        let (b, _) = split_at_numbers(vec![vec![
            line(&["【０００１】", "本発明は"], 300.0, 100.0),
            line(&["【背景技術】"], 300.0, 150.0),
        ]]);
        assert_eq!(texts(&b), ["【０００１】 本発明は", "【背景技術】"]);
    }

    #[test]
    fn column_break_continuation() {
        let w = 2480.0;
        let left = vec![
            line(&["[0032]", "The", "wireless", "unit", "may"], 300.0, 3000.0),
            line(&["typ-"], 300.0, 3050.0),
        ];
        let right = vec![line(&["ically", "include"], 1330.0, 300.0)];
        let numbered = vec![line(&["[0033]", "The"], 1330.0, 400.0)];
        let mut page = vec![left.clone(), right, numbered];
        // Enough left and right lines for a two-column page.
        page.extend((0..4).map(|i| vec![line(&["x"; 30], 300.0, 500.0 + 50.0 * i as f32)]));
        page.extend((0..4).map(|i| vec![line(&["x"; 30], 1330.0, 900.0 + 50.0 * i as f32)]));
        assert_eq!(
            continuations(&page, w, 34.0, 22.0)[..3],
            [false, true, false]
        );
        let ended = vec![line(&["end."], 300.0, 3000.0)];
        let capital = vec![line(&["Next", "one"], 1330.0, 300.0)];
        assert_eq!(
            continuations(&[ended, capital], w, 34.0, 22.0),
            [false, false]
        );
        // One column with a narrow block at each side (a formula, a table) is not two columns.
        let wide: Block = (0..10)
            .map(|i| line(&["a"; 60], 300.0, 100.0 + 50.0 * i as f32))
            .collect();
        let narrow_left = vec![line(&["x", "y"], 300.0, 700.0)];
        let narrow_right = vec![line(&["z"], 1400.0, 750.0)];
        assert_eq!(
            continuations(&[wide, narrow_left, narrow_right], w, 34.0, 22.0),
            [false; 3]
        );
        // OCR split inside a column: "typ-" / "ically" on adjacent lines.
        let a = vec![line(
            &["[0032]", "The", "unit", "may", "typ-"],
            1330.0,
            1080.0,
        )];
        let b = vec![line(&["ically", "include"], 1330.0, 1129.0)];
        let item = vec![line(&["a-", "nettoyage"], 1330.0, 1129.0)];
        let ended = vec![line(&["[0032]", "The", "unit", "works;"], 1330.0, 1080.0)];
        assert_eq!(continuations(&[a, b], w, 34.0, 22.0), [false, true]);
        assert_eq!(continuations(&[ended, item], w, 34.0, 22.0), [false, false]);
        let open = vec![line(&["(45)", "Bekanntmachungstag"], 1330.0, 1080.0)];
        let inid = vec![line(&["(73)", "Inhaber"], 1330.0, 1129.0)];
        assert_eq!(continuations(&[open, inid], w, 34.0, 22.0), [false, false]);
    }

    #[test]
    fn paragraphs_continue_across_pages() {
        // A full last line without terminal punctuation, then an upper-case start.
        let open = vec![
            line(&["the", "value", "of", "the", "constant"], 100.0, 3000.0),
            line(
                &["determined", "by", "the", "relationship", "of"],
                100.0,
                3040.0,
            ),
        ];
        let upper = vec![line(&["FIG.", "3", "shows"], 100.0, 300.0)];
        assert!(continues_page(&open, &upper));
        // A short last line (paragraph end) or terminal punctuation: a new paragraph.
        let short = vec![
            line(&["the", "value", "of", "the", "constant"], 100.0, 3000.0),
            line(&["Table"], 100.0, 3040.0),
        ];
        let ended = vec![line(&["as", "shown", "above."], 100.0, 3000.0)];
        let one_line = vec![line(&[">(Star)"], 100.0, 3000.0)];
        assert!(!continues_page(&short, &upper));
        assert!(!continues_page(&one_line, &upper));
        assert!(!continues_page(&ended, &upper));
        // Lower case or a hyphen continue; a paragraph number or a bracket never does.
        let lower = vec![line(&["ically", "include"], 100.0, 300.0)];
        let hyphen = vec![line(&["may", "typ-"], 100.0, 3000.0)];
        assert!(continues_page(&ended, &lower));
        assert!(continues_page(&hyphen, &upper));
        // A reference numeral then a lower-case word continues; an INID field doesn't.
        let numeral = vec![line(&["(140)", "are", "configured"], 100.0, 300.0)];
        assert!(continues_page(&open, &numeral));
        let inid_upper = vec![line(&["(73)", "Proprietor"], 100.0, 300.0)];
        assert!(!continues_page(&open, &inid_upper));
        // A page number ending in a hyphen is not a split word.
        let page_number = vec![line(&["-10-"], 100.0, 3000.0)];
        assert!(!continues_page(&page_number, &upper));
        let numbered = vec![line(&["[0013]", "Next"], 100.0, 300.0)];
        let inid = vec![line(&["(45)", "Date"], 100.0, 300.0)];
        assert!(!continues_page(&hyphen, &numbered));
        assert!(!continues_page(&hyphen, &inid));
        // A comma closing the page, however short the line: a Korean claim runs on.
        let comma = vec![
            line(
                &["상기", "임계", "변화량", "미만인지", "식별하는"],
                100.0,
                3000.0,
            ),
            line(&["단계는,"], 100.0, 3040.0),
        ];
        let korean = vec![line(&["상기", "임계", "시간", "동안"], 100.0, 300.0)];
        assert!(continues_page(&comma, &korean));
        assert!(!continues_page(&comma, &numbered));
    }
}
