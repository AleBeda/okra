//! Paragraph structure on top of the OCR blocks: paragraph numbers start paragraphs
//! (ADR-0006, ADR-0019), and a paragraph broken by a column change is joined again.
//!
//! A block is a list of lines (one OCR paragraph). All functions take blocks in reading
//! order and return them in reading order.

use crate::pipeline::ocr::{Line, Word};
use crate::pipeline::patent::numbering::glued_label;
use crate::pipeline::patent::paranum::{is_claim_label, is_paragraph_number};
use crate::pipeline::repair::signs;

pub type Block = Vec<Line>;

fn starts_with_number(line: &Line) -> bool {
    line.words
        .first()
        .is_some_and(|w| is_paragraph_number(&w.text) || glued_label(&w.text))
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
/// a line holding only a paragraph number (or a bullet, set a little off its text's line in some
/// PDFs) is moved to the front of the text line beside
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
            [w] if signs::lone_bullet(&w.text) => Some(w.clone()),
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
    // Where each line of text begins, without the lines that start with a paragraph number.
    let text_starts: Vec<f32> = blocks
        .iter()
        .flatten()
        .filter(|l| lone(l).is_none() && !starts_with_number(l))
        .filter_map(|l| Some(l.words.first()?.x0))
        .collect();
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
            // A bullet stands close to its text; a table's `●` does not, or has no text.
            let target = target.filter(|&(_, _, l)| {
                !signs::lone_bullet(&n.text)
                    || l.words[0].x0 - n.x1 < 3.0 * h && l.text().contains(char::is_alphabetic)
            });
            let target = target.filter(|&(_, _, l)| {
                !is_claim_number(&n.text) || n.x1 <= text_left + h || l.words[0].x0 - n.x1 < h
            });
            // A paragraph number on a line of its own in a column of text (JP: `【0001】` above
            // `【発明の属する技術分野】`) does not number the other column's line beside it. A
            // front page's field code does stand far from its value (`[22]`, US 4 038 895).
            let target = target.filter(|&(_, _, l)| {
                !crate::pipeline::patent::numbering::label(&n.text).is_some_and(|(_, w)| w >= 4)
                    || l.words[0].x0 - n.x1 < 3.0 * h
                    || text_starts
                        .iter()
                        .filter(|&&x| (x - n.x0).abs() < h)
                        .count()
                        < 3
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

/// Whether `next` starts a list item after the lines `prev` (ADR-0217). Not inside a Chinese,
/// Japanese or Korean sentence, its last line full and without punctuation: there a `●` is a
/// punch hole in the margin (TW I264943 B).
fn opens_item(prev: &[Line], next: &Line) -> bool {
    if !signs::opens_item(next) {
        return false;
    }
    let Some(last) = prev.last().and_then(|l| l.words.last()) else {
        return true;
    };
    let edge = prev.iter().map(line_right).fold(f32::MIN, f32::max);
    let full = last.x1 >= edge - 2.0 * (last.y1 - last.y0);
    let sentence = last.text.chars().last().is_some_and(super::digital::cjk)
        && last.text.ends_with(char::is_alphanumeric);
    !(full && sentence)
}

/// Whether the page's list items hang: more of them go on under their text than at the margin.
fn items_hang(blocks: &[Block]) -> bool {
    let lines: Vec<&Line> = blocks.iter().flatten().collect();
    let mut hanging = 0i32;
    for p in lines.windows(2) {
        let ([bullet, text, ..], [next, ..]) = (&p[0].words[..], &p[1].words[..]) else {
            continue;
        };
        if signs::opens_item(p[0]) && !signs::opens_item(p[1]) {
            let near = 0.5 * (text.y1 - text.y0);
            if (next.x0 - text.x0).abs() < near {
                hanging += 1;
            } else if next.x0 < bullet.x0 - near && line_start(p[1]) == Start::Lower {
                hanging -= 1;
            }
        }
    }
    hanging > 0
}

/// Whether `next` is the text after the list: it stands left of the bullet of the item `prev`,
/// though its first word would have fitted on the line before, short of the column's right
/// `edge`. On a page whose items `hang`, also after any line, or as a first line set in with the
/// line `after` it there, but not inside a sentence. Or at the bullet, after a full stop and
/// where its first word would have fitted.
fn leaves_item(
    prev: &[&Line],
    next: &Line,
    after: Option<&Line>,
    hang: bool,
    edge: impl Fn() -> f32,
) -> bool {
    let (Some([bullet, text, ..]), Some(word)) =
        (prev.first().map(|l| &l.words[..]), next.words.first())
    else {
        return false;
    };
    let near = 0.5 * (word.y1 - word.y0);
    let out = |l: &Line| l.words.first().is_some_and(|w| w.x0 < bullet.x0 - near);
    let ended = prev.last().is_some_and(|l| ends_clause(l));
    let set_in = (word.x0 - text.x0).abs() > near;
    let fits = || {
        let last = prev.last().map_or(f32::MAX, |l| line_right(l));
        last + word.x1 - word.x0 < edge() - (word.y1 - word.y0)
    };
    // `b)` starts an item of its own.
    let sentence = !ended && line_start(next) == Start::Lower && !word.text.ends_with(')');
    let stop = || prev.last().is_some_and(|l| l.text().ends_with('.'));
    if out(next) {
        !sentence && (hang || fits() && (ended || !word.text.starts_with(char::is_numeric)))
    } else {
        hang && ended && set_in && after.is_some_and(out)
            || (word.x0 - bullet.x0).abs() <= near
                && stop()
                && line_start(next) != Start::Lower
                && fits()
    }
}

/// Whether the line ends with `.`, `;`, `:`, `,`, `!` or `?`, a bracket or quote mark after it.
fn ends_clause(line: &Line) -> bool {
    line.words.last().is_some_and(|w| {
        w.text
            .trim_end_matches([')', ']', '”', '"', '’'])
            .ends_with(['.', ';', ':', ',', '!', '?'])
    })
}

/// Whether `next` is an item under the item `prev` marked with a dash or a small `o`
/// (`signs::sub_sign`), not a dash inside a sentence: right of the list's `bullet`, like the item
/// under it before, or after a line that ends; set in from that item's text, also after a line
/// well short of the column's right `edge`.
fn opens_sub_item(bullet: f32, prev: &[&Line], next: &Line, edge: impl Fn() -> f32) -> bool {
    let ([sign, _, ..], Some([mark, text, ..]), Some(last)) = (
        &next.words[..],
        prev.first().map(|l| &l.words[..]),
        prev.last(),
    ) else {
        return false;
    };
    let height = sign.y1 - sign.y0;
    let sibling = mark.text == sign.text && (mark.x0 - sign.x0).abs() < 0.5 * height;
    let short = || sign.x0 > text.x0 + 0.25 * height && line_right(last) < edge() - 2.0 * height;
    signs::sub_sign(&sign.text)
        && sign.x0 > bullet + 0.5 * height
        && (sibling || ends_clause(last) || short())
}

fn line_right(l: &Line) -> f32 {
    l.words.last().map_or(f32::MIN, |w| w.x1)
}

/// The left edges of the page's lists made of dashes: where two or more dashes, one with a word
/// after it, start a line and the line before has ended (or a block starts), or three where no
/// other line starts (`true`: there a dash is an item whatever comes before). One alone may be a
/// dash inside a sentence.
fn dash_columns(blocks: &[Block]) -> Vec<(f32, bool)> {
    // Where each stands, whether the line before has ended, whether a word follows.
    let mut dashes: Vec<(f32, bool, bool)> = Vec::new();
    let mut others: Vec<f32> = Vec::new();
    let mut height = 0.0f32;
    for b in blocks {
        for (i, l) in b.iter().enumerate() {
            let Some(x) = l.words.first().map(|w| w.x0) else {
                continue;
            };
            let word = signs::dash_item(&l.text()).is_some();
            if word || dash_number(l) {
                dashes.push((x, i == 0 || ends_item(&b[i - 1]), word));
                height = height.max(l.words[1].y1 - l.words[1].y0);
            } else {
                others.push(x);
            }
        }
    }
    let near = |a: f32, b: f32| (a - b).abs() < 0.5 * height;
    dashes
        .iter()
        .filter(|d| d.2)
        .filter_map(|&(x, ..)| {
            let beside = || dashes.iter().filter(|d| near(d.0, x));
            let alone = beside().count() > 2 && !others.iter().any(|&o| near(o, x));
            (alone || beside().filter(|d| d.1).count() > 1).then_some((x, alone))
        })
        .collect()
}

/// Whether the line starts with a dash and a number (`- 100 t/h`): an item only in a list.
fn dash_number(l: &Line) -> bool {
    matches!(&l.words[..], [dash, n, ..]
        if matches!(&*dash.text, "-" | "–" | "—") && n.text.starts_with(char::is_numeric))
}

/// Whether the line may end a list's item: a clause, or the `and` before the last one.
fn ends_item(line: &Line) -> bool {
    let and = |w: &Word| matches!(&*w.text, "and" | "or" | "et" | "ou" | "und" | "oder");
    ends_clause(line) || line.words.last().is_some_and(and)
}

/// For each line of the page's blocks, whether a list item, an item under it, or the text after
/// a list starts there (ADR-0217).
fn list_starts(blocks: &[Block]) -> Vec<Vec<bool>> {
    let hang = items_hang(blocks);
    let dashes = dash_columns(blocks);
    let opens_dash = |prev: &[Line], l: &Line| {
        let ended = prev.last().is_none_or(ends_item);
        (signs::dash_item(&l.text()).is_some() || dash_number(l))
            && dashes.iter().any(|&(x, alone)| {
                let near = 0.5 * (l.words[1].y1 - l.words[1].y0);
                (alone || ended) && (x - l.words[0].x0).abs() < near
            })
    };
    // The right edge of a line's column: of the lines that start left of its end.
    let edge = |line: &Line| {
        let before = |l: &&Line| l.words.first().is_some_and(|w| w.x0 < line_right(line));
        let lines = blocks.iter().flatten().filter(before);
        lines.map(line_right).fold(f32::MIN, f32::max)
    };
    // The lines of the item open, its block, and where the last bullet stands.
    let mut item: Vec<&Line> = Vec::new();
    let mut block = 0;
    let mut bullet = 0.0;
    let mut out = Vec::new();
    for (bi, b) in blocks.iter().enumerate() {
        let mut starts = Vec::new();
        for (li, l) in b.iter().enumerate() {
            let prev = if li > 0 {
                &b[..li]
            } else {
                blocks[..bi].last().map_or(&[][..], |p| p)
            };
            let after = b.get(li + 1).or_else(|| blocks.get(bi + 1)?.first());
            let opens = opens_item(prev, l);
            if opens {
                bullet = l.words[0].x0;
            }
            let opens = opens
                || !item.is_empty() && opens_sub_item(bullet, &item, l, || edge(l))
                || opens_dash(prev, l);
            // Past the item's block its lines are other text, whose edge says nothing of the item.
            let last_block = if li > 0 { bi } else { bi.saturating_sub(1) };
            let edge = || {
                if last_block == block {
                    edge(l)
                } else {
                    f32::MIN
                }
            };
            let leaves = !opens && !item.is_empty() && leaves_item(&item, l, after, hang, edge);
            if opens || leaves {
                item.clear();
            }
            if opens || !item.is_empty() {
                if item.is_empty() {
                    block = bi;
                }
                item.push(l);
            }
            starts.push(opens || leaves);
        }
        out.push(starts);
    }
    out
}

/// Splits blocks before every line (other than the first) that starts with a paragraph
/// number, a JP section heading or a bullet, or with a claim number (`10 .根据…`, `3. The method`)
/// right after a sentence end (ADR-0043). Returns the number of splits at numbers.
pub fn split_at_numbers(blocks: Vec<Block>) -> (Vec<Block>, usize) {
    let mut out = Vec::new();
    let mut splits = 0;
    let lists = list_starts(&blocks);
    let ended = |l: &Line| {
        l.words
            .last()
            .is_some_and(|w| w.text.ends_with(['.', '。', '．', ';', '；', ':', '：']))
    };
    for (b, lists) in blocks.into_iter().zip(lists) {
        let mut cur: Block = Vec::new();
        for (l, list) in b.into_iter().zip(lists) {
            let claim = cur.last().is_some_and(ended)
                && crate::pipeline::patent::claims::leading_number(&l.text()).is_some();
            let number = starts_item(&l) || claim;
            if (number || list) && !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
                splits += usize::from(number);
            }
            cur.push(l);
        }
        if !cur.is_empty() {
            out.push(cur);
        }
    }
    (out, splits)
}

/// A line's baseline: the median of its words' bottoms (a descender's word reaches lower).
fn baseline(l: &Line) -> f32 {
    super::median(l.words.iter().map(|w| w.y1).collect()).unwrap_or(0.0)
}

/// Whether two lines one under the other are two paragraphs, by the space between them
/// (`spacing`: their distance over the page's usual one) and by their ends: OCR takes
/// the features of a claim, or a heading and its text, for one paragraph when the space between
/// them is small. In a hanging indent (`hanging`) an indented line is a new paragraph only after
/// a finished one. Latin text only; a line ending with a hyphen always runs on, two rows of a
/// table stay together.
fn paragraph_break(
    prev: &Line,
    next: &Line,
    (left, right): (f32, f32),
    spacing: f32,
    hanging: bool,
) -> bool {
    let (Some(last), Some(first)) = (prev.words.last(), next.words.first()) else {
        return false;
    };
    let height = last.y1 - last.y0;
    let latin = |l: &Line| {
        let t = l.text();
        t.chars().any(char::is_alphabetic) && !t.chars().any(super::digital::cjk)
    };
    if !latin(prev) || !latin(next) || last.text.ends_with(['-', '–']) || height <= 0.0 {
        return false;
    }
    let row = |l: &Line| l.words.windows(2).any(|p| p[1].x0 - p[0].x1 > 2.0 * height);
    if first.text.starts_with([',', ')']) || row(prev) && row(next) {
        return false;
    }
    let short = last.x1 < right - 2.0 * height;
    let indented = first.x0 > left + 0.7 * height;
    let ended = last.text.ends_with(['.', ';', ':']);
    // Ragged lines end so too: only before an indented one, and a feature starts in lower case
    // (`Santa Clara,` / `Calif.` on a front page).
    let lower = line_start(next) == Start::Lower;
    let listed = lower && (last.text.ends_with(',') || matches!(&*last.text, "and" | "or"));
    // A heading over its text (`CLAIMS`, before a number too): well short of the edge, where a
    // ragged line before a name or an abbreviation is not.
    let capitals = |t: &str| t.chars().all(|c| c.is_uppercase() || c == ' ');
    let heading = !last.text.ends_with(',')
        && last.x1 < left + 0.6 * (right - left)
        && (capitals(&prev.text())
            || first
                .text
                .chars()
                .find(|c| c.is_alphabetic())
                .is_some_and(char::is_uppercase));
    if (MORE_SPACE..3.0).contains(&spacing) {
        indented && (ended || !hanging && (short || listed)) || short && (ended || heading)
    } else {
        (0.8..MORE_SPACE).contains(&spacing) && short && indented && !hanging && (ended || listed)
    }
}

/// How many times the page's usual line distance shows a new paragraph (1.38 in the claims
/// that shaped it).
const MORE_SPACE: f32 = 1.2;

/// Splits a scanned page's OCR paragraphs where the page shows a new one
/// (`paragraph_break`), and parts blocks `continuations` joined there: a block of one line
/// always ends at its own right edge, so it was taken for a full line; here the lines are held
/// against their whole column. Returns the number of splits.
pub fn split_at_spaces(body: &mut Vec<super::Block>) -> usize {
    let baselines: Vec<f32> = body.iter().flat_map(|b| &b.lines).map(baseline).collect();
    let distances: Vec<f32> = baselines
        .windows(2)
        .map(|p| p[1] - p[0])
        .filter(|d| *d > 0.0)
        .collect();
    if distances.len() < 5 {
        return 0;
    }
    let usual = super::median(distances).unwrap_or(1.0);
    let extent = |b: &super::Block| {
        let words = || b.lines.iter().flat_map(|l| &l.words);
        (
            words().map(|w| w.x0).fold(f32::MAX, f32::min),
            words().map(|w| w.x1).fold(f32::MIN, f32::max),
        )
    };
    let mut splits = 0;
    let extents: Vec<(f32, f32)> = body.iter().map(extent).collect();
    for i in 1..body.len() {
        let (Some(prev), Some(next)) = (body[i - 1].lines.last(), body[i].lines.first()) else {
            continue;
        };
        let column = extents
            .iter()
            .filter(|e| e.0 < extents[i].1 && e.1 > extents[i].0)
            .fold((f32::MAX, f32::MIN), |c, e| (c.0.min(e.0), c.1.max(e.1)));
        // Indented against the line above (the names of a front page's field are all set in).
        let left = prev.words.first().map_or(column.0, |w| w.x0);
        let spacing = (baseline(next) - baseline(prev)) / usual;
        if body[i].continues && paragraph_break(prev, next, (left, column.1), spacing, false) {
            body[i].continues = false;
            splits += 1;
        }
    }
    let before = body.len();
    for mut b in std::mem::take(body) {
        let edges = extent(&b);
        // All lines but the first set in: a front page's field (`[75] Inventor: …`).
        let set_in = |l: &Line| {
            let first = l.words.first();
            first.is_some_and(|w| w.x0 > edges.0 + 0.7 * (w.y1 - w.y0))
        };
        let hanging = b.lines.iter().skip(1).all(set_in);
        let breaks: Vec<usize> = (1..b.lines.len())
            .filter(|&i| {
                let (prev, next) = (&b.lines[i - 1], &b.lines[i]);
                let spacing = (baseline(next) - baseline(prev)) / usual;
                !b.listing && paragraph_break(prev, next, edges, spacing, hanging)
            })
            .collect();
        let mut pieces: Vec<Block> = breaks.iter().rev().map(|&i| b.lines.split_off(i)).collect();
        pieces.reverse();
        body.push(b);
        body.extend(pieces.into_iter().map(|lines| super::Block {
            lines,
            continues: false,
            column_label: None,
            listing: false,
        }));
    }
    splits + body.len() - before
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
/// bracket item, `line_start`, or a list item, or comes after a list). Two cases, where `hyphen` = the previous block ends in a hyphen,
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
    let lists = list_starts(blocks);
    for i in 1..blocks.len() {
        let (prev, next) = (&blocks[i - 1], &blocks[i]);
        let start = line_start(&next[0]);
        if start == Start::Bracket || lists[i][0] {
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
/// without terminal punctuation (Latin or CJK). A list item never does.
pub fn continues_page(prev: &[Line], next: &[Line]) -> bool {
    let Some(first) = next.first().and_then(|l| l.words.first()) else {
        return false;
    };
    let start = line_start(&next[0]);
    let dash = || signs::dash_item(&next[0].text()).is_some() && prev.last().is_some_and(ends_item);
    if start == Start::Bracket
        || is_paragraph_number(&first.text)
        || opens_item(prev, &next[0])
        || dash()
    {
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
    fn list_items_are_paragraphs() {
        let page = vec![
            line(
                &["The", "following", "terms", "lack", "support:"],
                100.0,
                100.0,
            ),
            line(&["•", "the", "first", "term", "in"], 160.0, 150.0),
            line(&["claim", "10;"], 187.0, 200.0),
            line(&["•", "the", "other", "terms"], 160.0, 250.0),
            line(&["–", "of", "claim", "11;"], 200.0, 300.0),
            line(&["–", "of", "claim", "12."], 200.0, 350.0),
            line(&["In", "view", "of", "this,", "all"], 100.0, 400.0),
            line(&["claims", "are", "unclear."], 100.0, 450.0),
        ];
        let (blocks, numbers) = split_at_numbers(vec![page]);
        assert_eq!(
            texts(&blocks),
            [
                "The following terms lack support:",
                "• the first term in / claim 10;",
                "• the other terms",
                "– of claim 11;",
                "– of claim 12.",
                "In view of this, all / claims are unclear."
            ]
        );
        assert_eq!(numbers, 0);
        assert!(!continuations(&blocks, 1000.0, 30.0, 40.0).contains(&true));
        // A dash inside an item's sentence, and a punch hole beside a Chinese one.
        let page = vec![
            line(&["•", "the", "first", "term", "of", "the"], 160.0, 150.0),
            line(&["–", "amended", "–", "claim"], 187.0, 200.0),
        ];
        assert_eq!(split_at_numbers(vec![page]).0.len(), 1);
        let page = vec![
            line(&["影像裝置安裝於電子"], 100.0, 150.0),
            line(&["●", "裝備內，"], 60.0, 200.0),
        ];
        assert_eq!(split_at_numbers(vec![page]).0.len(), 1);
    }

    #[test]
    fn lists_made_of_dashes() {
        let splits = |lines: &[(&str, f32)]| {
            let page = lines.iter().enumerate().map(|(i, &(text, x0))| {
                let words: Vec<&str> = text.split(' ').collect();
                line(&words, x0, 100.0 + 50.0 * i as f32)
            });
            let (blocks, _) = split_at_numbers(vec![page.collect()]);
            texts(&blocks)
        };
        // A number after the dash of the first; the text after the list stands at the dashes.
        assert_eq!(
            splits(&[
                ("The charge is fed as follows:", 100.0),
                ("- 100 t/h at a", 100.0),
                ("temperature of 90 degrees;", 100.0),
                ("- water, ethanol and", 100.0),
                ("butanol.", 100.0),
                ("The product is recycled now", 100.0),
            ]),
            [
                "The charge is fed as follows:",
                "- 100 t/h at a / temperature of 90 degrees;",
                "- water, ethanol and / butanol.",
                "The product is recycled now"
            ]
        );
        // No punctuation, but nothing else starts where the dashes do.
        let items = [
            ("The effect has", 100.0),
            ("- frequency", 160.0),
            ("- waveform", 160.0),
            ("- intensity", 160.0),
        ];
        assert_eq!(splits(&items).len(), 4);
        // Dashes inside sentences.
        let sentence = [
            ("The first bank", 100.0),
            ("– shown in the figure", 100.0),
            ("– and the second one", 100.0),
        ];
        assert_eq!(splits(&sentence).len(), 1);
    }

    #[test]
    fn text_after_a_list_whose_items_do_not_hang() {
        let page = |second: &[&str]| {
            vec![
                line(
                    &["If", "the", "flatness", "is", "high,", "one", "of"],
                    100.0,
                    100.0,
                ),
                line(&["•", "a", "compensation,"], 160.0, 150.0),
                line(second, 100.0, 200.0),
            ]
        };
        let starts = |second: &[&str]| split_at_numbers(vec![page(second)]).0.len() == 3;
        assert!(starts(&["where", "H", "is", "the"]));
        // The next word would not have fitted: the item goes on at the margin.
        assert!(!starts(&["counterclockwise-rotating", "H"]));
    }

    #[test]
    fn a_bullet_off_its_line_joins_it() {
        let blocks = vec![
            vec![line(&["•"], 100.0, 104.0)],
            vec![line(&["une", "commande"], 130.0, 100.0)],
        ];
        assert_eq!(texts(&attach_hanging(blocks).0), ["• une commande"]);
    }

    #[test]
    fn a_claims_features_are_paragraphs() {
        // Features set apart by a little more space and an indent, in one OCR paragraph.
        let long = [
            "identify", "whether", "the", "change", "amount", "in", "the", "position",
        ];
        let page = |next_x: f32, gap: f32| {
            let mut y = 100.0;
            let mut b = Vec::new();
            for _ in 0..3 {
                b.push(line(&long, next_x, y));
                y += 60.0;
                b.push(line(&long, 100.0, y));
                y += 60.0;
                b.push(line(&["the", "first", "value,"], 100.0, y));
                y += 60.0 + gap;
            }
            let mut body = vec![super::super::Block {
                lines: b,
                continues: false,
                column_label: None,
                listing: false,
            }];
            split_at_spaces(&mut body)
        };
        assert_eq!(page(200.0, 23.0), 2);
        // More space without an indent, after a comma: a ragged line. An indent without more space.
        assert_eq!(page(100.0, 23.0), 0);
        assert_eq!(page(200.0, 0.0), 2);
        // `CLAIMS` over `1.`; a line OCR began with a comma; two rows of a table.
        let parted = |a: &Line, b: &Line| paragraph_break(a, b, (100.0, 3000.0), 1.5, false);
        let mut rows = [["Soluble", "L1."], ["Table", "2"]].map(|w| line(&w, 100.0, 100.0));
        assert!(parted(&line(&["CLAIMS"], 100.0, 100.0), &rows[1]));
        assert!(parted(
            &line(&["CLAIMS"], 100.0, 100.0),
            &line(&["1.", "A"], 100.0, 190.0)
        ));
        assert!(!parted(&rows[0], &line(&[",", "which"], 100.0, 190.0)));
        assert!(parted(&rows[0], &rows[1]));
        for l in &mut rows {
            (l.words[1].x0, l.words[1].x1) = (l.words[1].x0 + 90.0, l.words[1].x1 + 90.0);
        }
        assert!(!parted(&rows[0], &rows[1]));
        // A front page's field with a hanging indent.
        let mut field = vec![super::super::Block {
            lines: vec![
                line(
                    &["[75]", "Inventor:", "A", "Name,", "Santa", "Clara,"],
                    100.0,
                    100.0,
                ),
                line(&["Calif.", "(US);", "Another", "Name,"], 200.0, 160.0),
                line(
                    &["of", "Another", "Place,", "Texas", "(US);", "and"],
                    200.0,
                    220.0,
                ),
                line(&["a", "third", "one,"], 200.0, 280.0),
                line(&["Aurora,", "Colo.", "(US)"], 200.0, 340.0),
                line(&["and", "others"], 200.0, 400.0),
            ],
            continues: false,
            column_label: None,
            listing: false,
        }];
        assert_eq!(split_at_spaces(&mut field), 0);
        // Each line a block, joined because it ends at its own right edge.
        let block = |l: Line, continues| super::super::Block {
            lines: vec![l],
            continues,
            column_label: None,
            listing: false,
        };
        let mut body: Vec<_> = (0..6)
            .map(|i| block(line(&long, 100.0, 100.0 + 60.0 * i as f32), i > 0))
            .collect();
        body.push(block(line(&["the", "first", "value,"], 100.0, 460.0), true));
        body.push(block(line(&long, 200.0, 543.0), true));
        assert_eq!(split_at_spaces(&mut body), 1);
        assert!(body[6].continues && !body[7].continues);
        // Neither: running text with a short line.
        assert_eq!(page(100.0, 0.0), 0);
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
    fn a_number_on_its_own_line_stays_in_its_column() {
        // JP 11-197735 A: `【0001】` above its heading, the other column's text beside it.
        let left = vec![
            line(&["法を提供する。"], 100.0, 100.0),
            line(&["【0001】"], 100.0, 160.0),
            line(&["【発明の属する技術分野】本発明は"], 100.0, 220.0),
            line(&["成する熱延スケールを"], 100.0, 280.0),
        ];
        let right = vec![
            line(&["ンの粗圧延前に設置されて"], 900.0, 160.0),
            line(&["る脱スケール方法も"], 900.0, 220.0),
        ];
        assert_eq!(attach_hanging(vec![left, right]).1, 0);
        // US 4 038 895's front page: a field code, its value a tab away, the names' lines below
        // starting at the codes' edge.
        let codes = vec![
            line(&["[22]"], 100.0, 100.0),
            line(&["Primary", "Examiner"], 100.0, 160.0),
            line(&["Assistant", "Examiner"], 100.0, 220.0),
            line(&["Attorney,", "Agent"], 100.0, 280.0),
        ];
        let values = vec![line(&["July", "2,", "1976"], 300.0, 100.0)];
        assert_eq!(attach_hanging(vec![codes, values]).1, 1);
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
