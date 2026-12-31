//! Born-digital pages (ADR-0015): groups the page's characters, in content order, into
//! words, lines and blocks, so the same layout analysis as for OCR runs on them.
//!
//! Content order is the order the PDF draws text, which for patent publications is reading
//! order (line numbers and headers come first or last; the layout removes them anyway).

use crate::pipeline::ocr::{Line, PageText, Paragraph, Style, Word};
use crate::pipeline::repair::signs;

/// A character with its box in rendered-image pixels (top-left origin).
#[derive(Debug, Clone, PartialEq)]
pub struct Glyph {
    pub c: char,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub style: Style,
    /// Direction of the text as pdfium reports it, degrees (0 upright; ±90 on a landscape
    /// figure; see `page_text_oriented`).
    pub angle: f32,
}

/// A horizontal gap wider than this fraction of the character height ends a word (for
/// PDFs that position words instead of drawing spaces).
const WORD_GAP: f32 = 0.25;
/// A vertical gap between lines wider than this fraction of the line height starts a new
/// block (paragraph spacing; the normal gap between lines is well below it).
const BLOCK_GAP: f32 = 0.6;

/// CJK characters (Han, kana, Hangul, CJK punctuation, full-width forms). A line break
/// between two of them is joined without a space (CJK text breaks lines inside words).
pub fn cjk(c: char) -> bool {
    matches!(c as u32,
        0x1100..=0x11FF | 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// Scripts written without spaces (Han, kana, CJK punctuation, full-width forms; not
/// Hangul, which separates words with spaces): justified text spaces them unevenly, so a
/// gap between two of them is not a word break.
fn unspaced(c: char) -> bool {
    cjk(c) && !matches!(c as u32, 0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF)
}

fn height(g: &Glyph) -> f32 {
    (g.y1 - g.y0).max(1.0)
}

/// A word's style: its letters' largest size, bold or monospace if most letters are.
fn word_style(chars: &[Glyph]) -> Style {
    let letters: Vec<&Style> = chars
        .iter()
        .filter(|g| g.c.is_alphanumeric())
        .map(|g| &g.style)
        .collect();
    let all: Vec<&Style> = if letters.is_empty() {
        chars.iter().map(|g| &g.style).collect()
    } else {
        letters
    };
    let most = |f: fn(&Style) -> bool| 2 * all.iter().filter(|s| f(s)).count() > all.len();
    Style {
        size: all.iter().map(|s| s.size).fold(0.0, f32::max),
        bold: most(|s| s.bold),
        mono: most(|s| s.mono),
        ..Default::default()
    }
}

fn word(chars: &[Glyph]) -> Word {
    Word {
        style: word_style(chars),
        text: chars.iter().map(|g| g.c).collect(),
        x0: chars.iter().map(|g| g.x0).fold(f32::MAX, f32::min),
        y0: chars.iter().map(|g| g.y0).fold(f32::MAX, f32::min),
        x1: chars.iter().map(|g| g.x1).fold(f32::MIN, f32::max),
        y1: chars.iter().map(|g| g.y1).fold(f32::MIN, f32::max),
    }
}

/// Splits glyphs into lines (a character whose vertical centre leaves the current line, or
/// that jumps back left, starts a new one) and lines into words (whitespace, or a gap).
pub(crate) fn lines(glyphs: &[Glyph]) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let mut line: Vec<Word> = Vec::new();
    let mut cur: Vec<Glyph> = Vec::new();
    let (mut ly0, mut ly1) = (0.0f32, 0.0f32);
    for g in glyphs {
        if g.c.is_whitespace() || g.c.is_control() {
            if !cur.is_empty() {
                line.push(word(&cur));
                cur.clear();
            }
            continue;
        }
        let centre = (g.y0 + g.y1) / 2.0;
        let last_x1 = cur
            .last()
            .map(|p| p.x1)
            .or_else(|| line.last().map(|w| w.x1));
        let new_line =
            last_x1.is_some_and(|x1| centre < ly0 || centre > ly1 || g.x0 < x1 - height(g));
        if new_line {
            if !cur.is_empty() {
                line.push(word(&cur));
                cur.clear();
            }
            lines.push(Line {
                words: std::mem::take(&mut line),
            });
        }
        if line.is_empty() && cur.is_empty() {
            (ly0, ly1) = (g.y0, g.y1);
        } else {
            (ly0, ly1) = (ly0.min(g.y0), ly1.max(g.y1));
        }
        if cur.last().is_some_and(|p| {
            g.x0 - p.x1 > WORD_GAP * height(g) && !(unspaced(p.c) && unspaced(g.c))
        }) {
            line.push(word(&cur));
            cur.clear();
        }
        cur.push(g.clone());
    }
    if !cur.is_empty() {
        line.push(word(&cur));
    }
    if !line.is_empty() {
        lines.push(Line { words: line });
    }
    lines.retain(|l| !l.words.is_empty());
    lines
}

pub(crate) fn extent(l: &Line) -> (f32, f32, f32, f32) {
    let ws = &l.words;
    (
        ws.iter().map(|w| w.x0).fold(f32::MAX, f32::min),
        ws.iter().map(|w| w.y0).fold(f32::MAX, f32::min),
        ws.iter().map(|w| w.x1).fold(f32::MIN, f32::max),
        ws.iter().map(|w| w.y1).fold(f32::MIN, f32::max),
    )
}

/// Groups lines into blocks: a new block starts when the line doesn't continue the previous
/// one downwards in the same column (it starts above it, or doesn't overlap it
/// horizontally), after a paragraph gap, or at a CJK paragraph's first-line indent: a line
/// of CJK text indented one to four characters past the line before, the line after it back
/// at that edge (Chinese descriptions mark paragraphs only so: WO 2025/255847 A1 ran each
/// page into one paragraph; a hanging indent, later lines indented, is the other shape), but
/// not after a line opening with a paragraph number, which hangs in the margin. Latin text
/// likewise (PLAN 32: a typewritten page read by PaddleOCR, FR 2 276 260 A2), from half a
/// character in, if the line before ended its paragraph (a sentence's end, or short).
pub(crate) fn blocks(lines: Vec<Line>) -> Vec<Paragraph> {
    let extents: Vec<(f32, f32, f32, f32)> = lines.iter().map(extent).collect();
    let cjk = |l: &Line| {
        let text: String = l.words.iter().map(|w| w.text.as_str()).collect();
        let n = text.chars().filter(|c| !c.is_whitespace()).count().max(1);
        let c = text
            .chars()
            .filter(|&c| {
                ('\u{3040}'..='\u{9FFF}').contains(&c) || ('\u{AC00}'..='\u{D7AF}').contains(&c)
            })
            .count();
        2 * c >= n
    };
    let breaks: Vec<bool> = (0..lines.len())
        .map(|k| {
            if k == 0 || cjk(&lines[k]) != cjk(&lines[k - 1]) {
                return false;
            }
            // Not the text beside a hanging paragraph number (KR: `[0033] 방송 …` read as one
            // line by PaddleOCR, its second line under the text, not the number), also with a
            // bracket lost (`0033]`, repaired later).
            if lines[k - 1].words.first().is_some_and(|w| {
                let t = w.text.as_str();
                let digits = t.trim_matches(['[', ']', '【', '】']);
                crate::pipeline::patent::paranum::is_paragraph_number(t)
                    || (digits.len() != t.len()
                        && (3..=5).contains(&digits.len())
                        && digits.chars().all(|c| c.is_ascii_digit()))
            }) {
                return false;
            }
            let (p, e) = (extents[k - 1], extents[k]);
            let h = (p.3 - p.1).max(e.3 - e.1);
            let step = e.0 - p.0;
            if cjk(&lines[k]) {
                let back = extents
                    .get(k + 1)
                    .is_none_or(|n| (n.0 - p.0).abs() < 0.6 * h && n.1 > e.1);
                return (1.2 * h..=4.5 * h).contains(&step) && back;
            }
            // Latin (PLAN 32): one to about eight characters in, the line after it back at
            // the edge, and the line before ending a paragraph: a sentence's end, or short
            // of the lines' right side (not a hanging indent's first line, a claim's or a
            // list item's, running on).
            let Some(n) = extents.get(k + 1) else {
                return false;
            };
            // A label and its value (`(73) Patentinhaber:` over `Lantiq …` on a front page)
            // are one paragraph.
            if lines[k - 1]
                .words
                .last()
                .is_some_and(|w| w.text.ends_with(':'))
            {
                return false;
            }
            // So are a list item's or a field's lines under a bullet or an INID code, the
            // rest hanging (`• CATES, George, A.` over `Richmond Hill, Ontario …`; `(73)
            // Proprietor: Pfizer Inc.` over `New York, NY …`: EP B1 front pages).
            let inid = |t: &str| {
                t.len() == 4
                    && t.starts_with('(')
                    && t.ends_with(')')
                    && t[1..3].chars().all(|c| c.is_ascii_digit())
            };
            if lines[k - 1]
                .words
                .first()
                .is_some_and(|w| w.text.starts_with(['•', '·', '▪', '◦', '‣']) || inid(&w.text))
            {
                return false;
            }
            let back = (n.0 - p.0).abs() < 0.3 * h && n.1 > e.1 && n.0 < e.2;
            let ended = lines[k - 1].words.last().is_some_and(|w| {
                w.text
                    .trim_end_matches(['"', '\'', '”', '’', ')', ']'])
                    .ends_with(['.', '!', '?'])
            }) || p.2 < e.2.max(n.2) - 2.0 * h;
            (0.4 * h..=4.5 * h).contains(&step) && back && ended
        })
        .collect();
    let mut out: Vec<Paragraph> = Vec::new();
    let mut prev: Option<(f32, f32, f32, f32)> = None;
    for (k, l) in lines.into_iter().enumerate() {
        let e = extents[k];
        let start = breaks[k]
            || prev.is_none_or(|p| {
                let h = (p.3 - p.1).max(e.3 - e.1);
                let below = e.1 >= p.1 + 0.5 * h;
                let overlap = e.0 < p.2 && e.2 > p.0;
                !below || !overlap || e.1 - p.3 > BLOCK_GAP * h
            });
        if start {
            out.push(Paragraph::default());
        }
        out.last_mut().unwrap().lines.push(l);
        prev = Some(e);
    }
    out
}

/// The combining mark for a spacing accent as TeX sets it (a glyph of its own over the
/// letter): `´` → U+0301 and so on.
fn combining(c: char) -> Option<char> {
    Some(match c {
        '\u{B4}' => '\u{301}',        // ´ acute
        '`' | '\u{2CB}' => '\u{300}', // grave
        '\u{A8}' => '\u{308}',        // ¨ diaeresis
        '\u{2C6}' | '^' => '\u{302}', // ˆ circumflex
        '\u{2DC}' => '\u{303}',       // ˜ tilde
        '\u{B8}' => '\u{327}',        // ¸ cedilla
        '\u{2C7}' => '\u{30C}',       // ˇ caron
        '\u{2D8}' => '\u{306}',       // ˘ breve
        '\u{2DA}' => '\u{30A}',       // ˚ ring
        '\u{AF}' => '\u{304}',        // ¯ macron
        '\u{2D9}' => '\u{307}',       // ˙ dot
        '\u{2DD}' => '\u{30B}',       // ˝ double acute
        _ => return None,
    })
}

/// Joins TeX's separate accents to their letters (`Tel´ ecom` → `Télecom`, `Universite ´`
/// → `Université`): a spacing accent whose box lies mostly within a letter's on the same
/// line becomes part of it (composed: `e` + `´` → `é`), and a space that the accent's place
/// in the content caused between touching letters goes.
fn attach_accents(glyphs: &[Glyph]) -> Vec<Glyph> {
    use unicode_normalization::UnicodeNormalization;
    let mut out: Vec<Glyph> = glyphs.to_vec();
    let mut gone = vec![false; out.len()];
    for i in 0..out.len() {
        let Some(mark) = combining(out[i].c) else {
            continue;
        };
        let a = out[i].clone();
        let width = (a.x1 - a.x0).max(1.0);
        let base = (0..out.len())
            .filter(|&j| j != i && !gone[j] && out[j].c.is_alphabetic())
            .filter(|&j| out[j].y0 < a.y1 && out[j].y1 > a.y0)
            .map(|j| (j, a.x1.min(out[j].x1) - a.x0.max(out[j].x0)))
            .filter(|&(_, overlap)| overlap >= 0.6 * width)
            .max_by(|x, y| x.1.total_cmp(&y.1));
        let Some((j, _)) = base else { continue };
        // TeX accents the dotless i and j (`ı` + `´` = `í`).
        let letter = match out[j].c {
            'ı' => 'i',
            'ȷ' => 'j',
            c => c,
        };
        let composed: String = format!("{letter}{mark}").nfc().collect();
        if let (Some(c), None) = {
            let mut cs = composed.chars();
            (cs.next(), cs.next())
        } {
            out[j].c = c;
            gone[i] = true;
        }
    }
    // A space between letters that touch, with an attached accent between them, was caused
    // by the accent's place in the content (`l ´ ␠ e`, `t ␠ ´ ␠ ´ ı`): it goes.
    let attached: Vec<bool> = (0..out.len())
        .map(|i| gone[i] && combining(out[i].c).is_some())
        .collect();
    let solid = |i: usize, gone: &[bool]| !gone[i] && !out[i].c.is_whitespace();
    for sp in 0..out.len() {
        if gone[sp] || out[sp].c != ' ' {
            continue;
        }
        let prev = (0..sp).rev().find(|&i| solid(i, &gone));
        let next = (sp + 1..out.len()).find(|&i| solid(i, &gone));
        if let (Some(p), Some(n)) = (prev, next)
            && attached[p..n].iter().any(|&a| a)
            && (out[n].x0 - out[p].x1).abs() < 0.2 * height(&out[p])
        {
            gone[sp] = true;
        }
    }
    out.into_iter()
        .zip(gone)
        .filter(|(_, g)| !g)
        .map(|(g, _)| g)
        .collect()
}

/// The clockwise turn (90 or 270) that shows a page's sideways text upright, if it clearly
/// outweighs the upright text (PLAN 20: a landscape drawing sheet of a born-digital PDF, its
/// labels and figure numbers sideways, a header band upright): at least 10 sideways
/// characters, twice the upright ones; else 0.
pub fn sideways_turn(glyphs: &[Glyph]) -> u32 {
    let mut count = [0usize; 4];
    for g in glyphs.iter().filter(|g| !g.c.is_whitespace()) {
        count[((-g.angle / 90.0).round() as i32).rem_euclid(4) as usize] += 1;
    }
    // pdfium's angle 90 (text running top to bottom, quarter 3) reads upright after a quarter
    // turn counter-clockwise: `/Rotate 270`; quarter 1, `/Rotate 90`.
    let (q, n) = if count[1] >= count[3] {
        (1, count[1])
    } else {
        (3, count[3])
    };
    if n >= 10 && n >= 2 * count[0] {
        q * 90
    } else {
        0
    }
}

/// The page's text as `PageText` (width and height of the rendered image).
/// `page_text` for a page with text in several directions (a landscape figure on an
/// upright sheet, ADR-0020): each group of turned characters (90°, 180°, 270°) is read in
/// its own upright frame, so its words come out whole (not `p a t h t g i L`), and its
/// word boxes are mapped back onto the page; upright text is read as usual.
pub fn page_text_oriented(glyphs: &[Glyph], width: u32, height: u32) -> PageText {
    // pdfium's angle turns clockwise on the page as shown: 90 is text running top to
    // bottom, which reads upright after a quarter turn counter-clockwise (quarter 3 here).
    let turn = |g: &Glyph| ((-g.angle / 90.0).round() as i32).rem_euclid(4) as u32;
    if glyphs.iter().all(|g| turn(g) == 0 || g.c.is_whitespace()) {
        return page_text(glyphs, width, height);
    }
    let (w, h) = (width as f32, height as f32);
    // Into the turned group's upright frame, and back (pixel boxes, y down).
    let into = |q: u32, b: [f32; 4]| match q {
        1 => [h - b[3], b[0], h - b[1], b[2]],
        2 => [w - b[2], h - b[3], w - b[0], h - b[1]],
        _ => [b[1], w - b[2], b[3], w - b[0]],
    };
    let back = |q: u32, b: [f32; 4]| match q {
        1 => [b[1], h - b[2], b[3], h - b[0]],
        2 => [w - b[2], h - b[3], w - b[0], h - b[1]],
        _ => [w - b[3], b[0], w - b[1], b[2]],
    };
    // Spaces have no box: they go with the characters around them.
    let mut quarter = Vec::with_capacity(glyphs.len());
    let mut last = 0;
    for g in glyphs {
        if !g.c.is_whitespace() {
            last = turn(g);
        }
        quarter.push(last);
    }
    let upright: Vec<Glyph> = glyphs
        .iter()
        .zip(&quarter)
        .filter(|(_, q)| **q == 0)
        .map(|(g, _)| g.clone())
        .collect();
    let mut out = page_text(&upright, width, height);
    for q in 1..4 {
        let turned: Vec<Glyph> = glyphs
            .iter()
            .zip(&quarter)
            .filter(|(_, x)| **x == q)
            .map(|(g, _)| {
                let b = if g.x1 > g.x0 {
                    into(q, [g.x0, g.y0, g.x1, g.y1])
                } else {
                    [0.0; 4]
                };
                Glyph {
                    x0: b[0],
                    y0: b[1],
                    x1: b[2],
                    y1: b[3],
                    angle: 0.0,
                    ..g.clone()
                }
            })
            .collect();
        if turned.iter().all(|g| g.c.is_whitespace()) {
            continue;
        }
        let (tw, th) = if q == 2 {
            (width, height)
        } else {
            (height, width)
        };
        let mut part = page_text(&turned, tw, th);
        for p in &mut part.paragraphs {
            for l in &mut p.lines {
                for wd in &mut l.words {
                    let b = back(q, [wd.x0, wd.y0, wd.x1, wd.y1]);
                    (wd.x0, wd.y0, wd.x1, wd.y1) = (b[0], b[1], b[2], b[3]);
                }
            }
        }
        out.paragraphs.extend(part.paragraphs);
    }
    out
}

pub fn page_text(glyphs: &[Glyph], width: u32, height: u32) -> PageText {
    let mut lines = lines(&attach_accents(glyphs));
    signs::typed_rings(&mut lines);
    PageText {
        confidence: None,
        width,
        height,
        paragraphs: blocks(hanging_numbers(lines, width as f32)),
    }
}

/// A section number (`3`, `3.1`, `4.5.3`, `2.`).
fn section_number(t: &str) -> bool {
    let t = t.strip_suffix('.').unwrap_or(t);
    let parts: Vec<&str> = t.split('.').collect();
    parts.len() <= 4
        && parts
            .iter()
            .all(|p| (1..=2).contains(&p.len()) && p.chars().all(|c| c.is_ascii_digit()))
}

/// Section numbers drawn apart from their text, joined to it. An EPO communication's
/// born-digital PDF draws its column of section numbers after the text, so in drawing order they
/// came last, a block of numbers at the page's end (PLAN 25); a scan's OCR orders lines by
/// position and joins them anyway. A line that is a section number alone, in the page's left
/// margin (no line ends before it), goes to the start of the nearest line beside it on its right
/// (overlapping it vertically by half its height, at most a fifth of the page width away) if that
/// line starts with a letter at a left edge of the text (where two more lines of three words or
/// more start): the number hangs in the margin. Numbers elsewhere (a datasheet's bit positions, a
/// rotated watermark's digits, a gutter's line numbers) stay as they were, and so do line numbers
/// in a page's margin.
fn hanging_numbers(mut lines: Vec<Line>, page_width: f32) -> Vec<Line> {
    // Where lines of three words or more start, to 1 % of the width: a start shared by three of
    // them is a left edge of the text.
    let step = 0.01 * page_width;
    let starts: Vec<f32> = lines
        .iter()
        .filter(|l| l.words.len() >= 3)
        .map(|l| extent(l).0)
        .collect();
    let at_edge = |x: f32| starts.iter().filter(|&&s| (s - x).abs() <= step).count() >= 3;
    // Line numbers (5, 10, 15 …): three or more multiples of 5 alone on their lines, their right
    // edges aligned. EP B1 pages print them in the margin beside full-width tables.
    let fives: Vec<f32> = lines
        .iter()
        .filter(|l| l.words.len() == 1)
        .filter(|l| {
            l.words[0]
                .text
                .parse::<u32>()
                .is_ok_and(|v| v > 0 && v % 5 == 0)
        })
        .map(|l| extent(l).2)
        .collect();
    let line_number = |l: &Line| {
        let x = extent(l).2;
        l.words[0].text.parse::<u32>().is_ok_and(|v| v % 5 == 0)
            && fives.iter().filter(|&&f| (f - x).abs() <= step).count() >= 3
    };
    let mut k = 0;
    while k < lines.len() {
        let single = lines[k].words.len() == 1
            && section_number(&lines[k].words[0].text)
            && !line_number(&lines[k]);
        if !single {
            k += 1;
            continue;
        }
        let n = extent(&lines[k]);
        let h = n.3 - n.1;
        let beside = |j: usize| {
            let e = extent(&lines[j]);
            j != k && n.3.min(e.3) - n.1.max(e.1) >= 0.5 * h
        };
        // In the page's left margin, no line ending before it: a line number in the gutter has its
        // column's text there, if not on its own row.
        let first = !(0..lines.len()).any(|j| j != k && extent(&lines[j]).2 <= n.0);
        let target = (0..lines.len())
            .filter(|&j| first && beside(j))
            .filter(|&j| {
                let e = extent(&lines[j]);
                e.0 > n.2 && e.0 - n.2 <= 0.2 * page_width && at_edge(e.0)
            })
            .min_by(|&a, &b| extent(&lines[a]).0.total_cmp(&extent(&lines[b]).0))
            // A paragraph's text starts with a letter; a number beside a number is a table's.
            .filter(|&j| lines[j].text().starts_with(char::is_alphabetic));
        match target {
            Some(j) => {
                let number = lines.remove(k).words.remove(0);
                let j = if j > k { j - 1 } else { j };
                lines[j].words.insert(0, number);
                // The lines after k moved up by one: look at k again.
            }
            None => k += 1,
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(c: char, x0: f32, x1: f32) -> Glyph {
        Glyph {
            c,
            x0,
            y0: 739.0,
            x1,
            y1: 784.0,
            style: Default::default(),
            angle: 0.0,
        }
    }

    #[test]
    fn a_sheet_turns_only_when_sideways_text_clearly_dominates() {
        let with = |c: char, angle: f32| Glyph {
            angle,
            ..g(c, 0.0, 1.0)
        };
        let page = |upright: usize, sideways: usize, angle: f32| {
            let mut gs: Vec<Glyph> = (0..upright).map(|_| with('E', 0.0)).collect();
            gs.extend((0..sideways).map(|_| with('a', angle)));
            gs.push(with(' ', angle));
            gs
        };
        // A header band upright (13 characters), the labels running top to bottom: 270.
        assert_eq!(sideways_turn(&page(13, 40, 90.0)), 270);
        assert_eq!(sideways_turn(&page(13, 40, -90.0)), 90);
        // Upright labels, or too few sideways ones against the header: left alone.
        assert_eq!(sideways_turn(&page(13, 20, 90.0)), 0);
        assert_eq!(sideways_turn(&page(0, 9, 90.0)), 0);
        assert_eq!(sideways_turn(&page(200, 0, 0.0)), 0);
    }

    #[test]
    fn turned_text_is_read_in_its_own_frame() {
        // `Light tap` set top to bottom (pdfium angle 90) next to an upright `FIG.`.
        let glyph = |c: char, b: [f32; 4], angle: f32| Glyph {
            c,
            x0: b[0],
            y0: b[1],
            x1: b[2],
            y1: b[3],
            style: Default::default(),
            angle,
        };
        let mut gs: Vec<Glyph> = Vec::new();
        let mut y = 1000.0;
        for c in "Light tap".chars() {
            if c == ' ' {
                gs.push(glyph(c, [0.0; 4], 90.0));
                y += 20.0;
                continue;
            }
            gs.push(glyph(c, [500.0, y, 530.0, y + 20.0], 90.0));
            y += 22.0;
        }
        for (k, c) in "FIG.".chars().enumerate() {
            let x = 100.0 + 25.0 * k as f32;
            gs.push(glyph(c, [x, 2000.0, x + 22.0, 2030.0], 0.0));
        }
        let t = page_text_oriented(&gs, 2480, 3508);
        let words: Vec<&crate::pipeline::ocr::Word> = t
            .paragraphs
            .iter()
            .flat_map(|p| &p.lines)
            .flat_map(|l| &l.words)
            .collect();
        let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        assert!(texts.contains(&"FIG."), "{texts:?}");
        let i = texts
            .iter()
            .position(|w| *w == "Light")
            .expect("Light read whole");
        assert_eq!(texts[i + 1], "tap");
        // The word's box is back on the page, where its letters are.
        let light = words[i];
        assert!(
            light.x0 >= 495.0 && light.x1 <= 535.0 && light.y0 >= 995.0,
            "{light:?}"
        );
    }

    #[test]
    fn tex_accents_join_their_letters() {
        let sp = Glyph {
            c: ' ',
            x0: 0.0,
            y0: 0.0,
            x1: 0.0,
            y1: 0.0,
            style: Default::default(),
            angle: 0.0,
        };
        // T e l ´ ␠ e c: the accent sits over the first e.
        let glyphs = vec![
            g('T', 1563.0, 1594.0),
            g('e', 1594.0, 1616.0),
            g('l', 1616.0, 1630.0),
            g('\u{B4}', 1597.0, 1613.0),
            sp.clone(),
            g('e', 1630.0, 1652.0),
            g('c', 1652.0, 1674.0),
        ];
        let text: String = attach_accents(&glyphs).iter().map(|g| g.c).collect();
        assert_eq!(text, "Télec");
        // t ␠ ´(of an earlier letter) ␠ ´ ı n: spaces around accents, on a dotless i.
        let glyphs = vec![
            g('e', -100.0, -80.0),
            g('t', 0.0, 14.0),
            sp.clone(),
            g('\u{B4}', -98.0, -82.0),
            sp.clone(),
            g('\u{B4}', 15.0, 27.0),
            g('ı', 14.0, 27.0),
            g('n', 27.0, 50.0),
        ];
        let text: String = attach_accents(&glyphs).iter().map(|g| g.c).collect();
        assert_eq!(text, "étín");
        // A real space between words stays; an accent over nothing stays.
        let glyphs = vec![
            g('e', 0.0, 22.0),
            sp,
            g('\u{B4}', 100.0, 116.0),
            g('x', 200.0, 220.0),
        ];
        let text: String = attach_accents(&glyphs).iter().map(|g| g.c).collect();
        assert_eq!(text, "e ´x");
    }

    /// Glyphs for `text` starting at (x, y), 20 px per char, 40 px high.
    fn run(text: &str, x: f32, y: f32) -> Vec<Glyph> {
        text.chars()
            .enumerate()
            .map(|(i, c)| Glyph {
                c,
                x0: x + 20.0 * i as f32,
                y0: y,
                x1: x + 20.0 * i as f32 + 18.0,
                y1: y + 40.0,
                style: Default::default(),
                angle: 0.0,
            })
            .collect()
    }

    fn texts(p: &PageText) -> Vec<Vec<String>> {
        p.paragraphs
            .iter()
            .map(|b| b.lines.iter().map(Line::text).collect())
            .collect()
    }

    #[test]
    fn cjk_text_beside_a_paragraph_number_is_no_indent() {
        let w = |t: &str, x0: f32, x1: f32, y: f32| Word {
            text: t.to_string(),
            x0,
            y0: y,
            x1,
            y1: y + 30.0,
            style: Default::default(),
        };
        let line = |ws: Vec<Word>| Line { words: ws };
        // KR: `[0033]` (read `0033]`) and its text one line; the second line under the text, four
        // characters right of the number; then the next numbered paragraph.
        let lines = vec![
            line(vec![
                w("0033]", 100.0, 200.0, 100.0),
                w("방송 수신 정", 230.0, 1900.0, 100.0),
            ]),
            line(vec![w("보를 수신한다.", 230.0, 500.0, 145.0)]),
            line(vec![
                w("[0034]", 100.0, 200.0, 190.0),
                w("이동통신 모듈", 230.0, 1900.0, 190.0),
            ]),
        ];
        let p = blocks(lines);
        assert_eq!(p.len(), 1, "{p:?}");
        // An indented CJK first line still starts a paragraph.
        let lines = vec![
            line(vec![w("以手机平板电脑", 100.0, 1900.0, 100.0)]),
            line(vec![w("在按键集成更多", 190.0, 1900.0, 145.0)]),
            line(vec![w("为按键的小型化", 100.0, 1900.0, 190.0)]),
        ];
        assert_eq!(blocks(lines).len(), 2);
    }

    #[test]
    fn an_indented_latin_first_line_starts_a_paragraph() {
        let w = |t: &str, x0: f32, x1: f32, y: f32| Word {
            text: t.to_string(),
            x0,
            y0: y,
            x1,
            y1: y + 30.0,
            style: Default::default(),
        };
        let line = |x0: f32, x1: f32, t: &str, y: f32| Line {
            words: vec![w(t, x0, x1, y)],
        };
        // FR 2 276 260 A2 p. 2: `On a décrit …` indented after a sentence's end.
        let lines = vec![
            line(100.0, 1900.0, "La présente invention concerne", 100.0),
            line(100.0, 1500.0, "des fumées.", 145.0),
            line(190.0, 1900.0, "On a décrit dans le brevet", 190.0),
            line(100.0, 1900.0, "principal un procédé", 235.0),
        ];
        assert_eq!(blocks(lines).len(), 2);
        // A hanging indent: a claim's second line, the claim's first running on.
        let lines = vec![
            line(100.0, 1900.0, "1. Procédé de traitement des", 100.0),
            line(190.0, 1500.0, "fumées.", 145.0),
            line(100.0, 1900.0, "2. Procédé selon la", 190.0),
            line(190.0, 1900.0, "revendication 1", 235.0),
        ];
        assert_eq!(blocks(lines).len(), 1);
        // A front page's label over its indented value (DE 103 13 645 B4).
        let lines = vec![
            line(100.0, 700.0, "(73) Patentinhaber:", 100.0),
            line(190.0, 1200.0, "Lantiq Deutschland GmbH", 145.0),
            line(100.0, 600.0, "(72) Erfinder:", 190.0),
        ];
        assert_eq!(blocks(lines).len(), 1);
        // A list item's address under its bullet (EP 97 930 274 B2's inventors).
        let lines = vec![
            line(100.0, 700.0, "• CATES, George, A.", 100.0),
            line(160.0, 1200.0, "Richmond Hill, Ontario L4C 3T5 (CA)", 145.0),
            line(100.0, 700.0, "• SANHUEZA, Sonia, E.", 190.0),
        ];
        assert_eq!(blocks(lines).len(), 1);
    }

    #[test]
    fn lines_words_and_blocks() {
        let mut g = run("[0027] Description of", 300.0, 100.0);
        g.push(Glyph {
            c: '\n',
            x0: 0.0,
            y0: 0.0,
            x1: 0.0,
            y1: 0.0,
            style: Default::default(),
            angle: 0.0,
        });
        g.extend(run("the embodiment.", 300.0, 150.0));
        // Paragraph gap, then a word positioned without a space character.
        g.extend(run("[0028]", 300.0, 260.0));
        g.extend(run("Next", 450.0, 260.0));
        // Right column: starts above the previous line.
        g.extend(run("column two", 1330.0, 100.0));
        let p = page_text(&g, 2480, 3508);
        assert_eq!(
            texts(&p),
            [
                vec!["[0027] Description of", "the embodiment."],
                vec!["[0028] Next"],
                vec!["column two"],
            ]
        );
        assert_eq!(p.paragraphs[1].lines[0].words[1].x0, 450.0);
    }

    #[test]
    fn cjk_gaps_are_not_word_breaks() {
        let mut g = run("国际申请", 300.0, 100.0);
        g.extend(run("日为", 390.0, 100.0)); // a justification gap after 请
        g.extend(run("10", 1254.0, 100.0));
        let p = page_text(&g, 2480, 3508);
        assert_eq!(texts(&p), [vec!["国际申请日为 10"]]);
    }

    #[test]
    fn hangul_gaps_are_word_breaks() {
        let mut g = run("이동", 300.0, 100.0);
        g.extend(run("단말기", 360.0, 100.0)); // a space-wide gap, no space character
        assert_eq!(texts(&page_text(&g, 2480, 3508)), [vec!["이동 단말기"]]);
    }

    #[test]
    fn section_numbers_drawn_last_join_their_lines() {
        // An EPO communication: the text first, its section numbers drawn after it.
        let mut g = run("Art. 54(1) and (2) EPC", 400.0, 1069.0);
        g.extend(run("D3 discloses a display", 400.0, 1163.0));
        g.extend(run("of claim 1 is new", 400.0, 1250.0));
        g.extend(run("3", 200.0, 1069.0));
        g.extend(run("3.1", 200.0, 1163.0));
        let p = page_text(&g, 2480, 3508);
        let all: Vec<String> = p
            .paragraphs
            .iter()
            .flat_map(|b| &b.lines)
            .map(Line::text)
            .collect();
        assert_eq!(
            all,
            [
                "3 Art. 54(1) and (2) EPC",
                "3.1 D3 discloses a display",
                "of claim 1 is new"
            ]
        );
        // A number with no text beside it stays as it is (a page number, a table cell).
        let lone = page_text(&run("12", 1200.0, 3300.0), 2480, 3508);
        assert_eq!(texts(&lone), [vec!["12"]]);
        // Line numbers in the gutter (text before them, on their row or not), a number before a
        // year.
        let mut g = run("left column", 300.0, 500.0);
        g.extend(run("right column", 1300.0, 500.0));
        g.extend(run("5", 1240.0, 500.0));
        for y in [700.0, 800.0, 900.0] {
            g.extend(run("of the right column", 1300.0, y));
        }
        g.extend(run("10", 1220.0, 700.0));
        g.extend(run("2010", 600.0, 900.0));
        g.extend(run("0", 500.0, 900.0));
        let p = page_text(&g, 2480, 3508);
        let all: Vec<String> = p
            .paragraphs
            .iter()
            .flat_map(|b| &b.lines)
            .map(Line::text)
            .collect();
        assert!(
            all.iter().any(|t| t == "0")
                && !all
                    .iter()
                    .any(|t| t.starts_with("5 ") || t.starts_with("10 ")),
            "{all:?}"
        );
        // Line numbers in the margin beside a full-width table whose rows start with a letter.
        let mut g = Vec::new();
        for (i, y) in [500.0, 750.0, 1000.0, 1250.0].into_iter().enumerate() {
            g.extend(run("I row of the table", 400.0, y));
            g.extend(run(&format!("{}", 5 * (i + 1)), 200.0, y));
        }
        let p = page_text(&g, 2480, 3508);
        let all: Vec<String> = p
            .paragraphs
            .iter()
            .flat_map(|b| &b.lines)
            .map(Line::text)
            .collect();
        assert!(
            all.iter().all(|t| t.starts_with('I') || t.len() <= 2),
            "{all:?}"
        );
        assert!(!section_number("2024") && !section_number("1.2.3.4.5") && section_number("2."));
    }

    #[test]
    fn line_numbers_in_the_gutter_stay_separate() {
        // A line number drawn after the text of the line, in the gutter.
        let mut g = run("text of the left column", 300.0, 500.0);
        g.extend(run("10", 1254.0, 505.0));
        let p = page_text(&g, 2480, 3508);
        assert_eq!(texts(&p), [vec!["text of the left column 10"]]);
        assert_eq!(p.paragraphs[0].lines[0].words.last().unwrap().x0, 1254.0);
    }
}
