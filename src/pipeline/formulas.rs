//! Display formulas (owner's idea, 2026-11-28): lines set apart from the text, centred or
//! deeply indented, mostly symbols and short tokens with a relation (`=`, `<`, `≤` …), often
//! numbered at the right margin (`(3)`, `(2.1a)`). They are tagged `[[formula (3)]]`, not
//! transcribed: OCR loses sub- and superscripts, fraction bars and roots. Pure; geometry
//! from the OCR words.

use crate::pipeline::ocr::Line;

/// A run of formula lines in a block, `first..=last`, with its printed number.
#[derive(Debug, Clone, PartialEq)]
pub struct Formula {
    pub first: usize,
    pub last: usize,
    pub number: Option<String>,
}

/// Indentation (from either column edge, as a share of the column width) that sets a line
/// apart.
const INDENT: f32 = 0.10;
/// Gap before a right-margin number, as a share of the column width.
const NUMBER_GAP: f32 = 0.08;
/// Share of word-like tokens (4+ letters) above which a line is prose.
const MAX_WORDS: f32 = 0.35;

const RELATIONS: &[char] = &['=', '<', '>', '≤', '≥', '≈', '≠', '∝', '≡', '→'];
const OPERATORS: &[char] = &['+', '−', '×', '÷', '·', '∑', '∫', '√', '±', '∂', '/', '^'];

/// The column a block's lines sit in, `(left, right)`: the extent of the longer lines of
/// the blocks that overlap it horizontally (a block of one formula line can't tell its
/// own indentation).
pub fn column(page: &[&[Line]], block: usize) -> Option<(f32, f32)> {
    let span = |lines: &[Line]| {
        let words = lines.iter().flat_map(|l| &l.words);
        let x0 = words.clone().map(|w| w.x0).fold(f32::MAX, f32::min);
        let x1 = words.map(|w| w.x1).fold(f32::MIN, f32::max);
        (x0 < x1).then_some((x0, x1))
    };
    let (x0, x1) = span(page[block])?;
    let long: Vec<&Line> = page
        .iter()
        .filter(|b| span(b).is_some_and(|(a, z)| a < x1 && z > x0))
        .flat_map(|b| b.iter())
        .filter(|l| l.words.len() >= 6)
        .collect();
    if long.is_empty() {
        return None;
    }
    let left = long.iter().map(|l| l.words[0].x0).fold(f32::MAX, f32::min);
    let right = long
        .iter()
        .map(|l| l.words[l.words.len() - 1].x1)
        .fold(f32::MIN, f32::max);
    (left < right).then_some((left, right))
}

/// A right-margin equation number: `(3)`, `(12)`, `(2.1)`, `(4a)`.
fn number(token: &str) -> Option<String> {
    let inner = token.strip_prefix('(')?.strip_suffix(')')?;
    let digits = inner.trim_end_matches(|c: char| c.is_ascii_lowercase());
    let ok = inner.len() - digits.len() <= 1
        && (1..=6).contains(&digits.len())
        && digits.starts_with(|c: char| c.is_ascii_digit())
        && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
        && !digits.ends_with('.');
    ok.then(|| inner.to_string())
}

/// Whether line `l` is a display formula in a column `(left, right)`, and its number.
fn formula_line(l: &Line, (left, right): (f32, f32)) -> Option<Option<String>> {
    let width = right - left;
    let words = &l.words;
    if words.is_empty() || width <= 0.0 {
        return None;
    }
    // A number at the right margin, apart from the formula.
    let numbered = words.len() >= 2 && {
        let last = &words[words.len() - 1];
        let gap = last.x0 - words[words.len() - 2].x1;
        number(&last.text).is_some() && last.x1 >= right - 0.05 * width && gap >= NUMBER_GAP * width
    };
    let body = if numbered {
        &words[..words.len() - 1]
    } else {
        &words[..]
    };
    let text: String = body
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let wordlike = body
        .iter()
        .filter(|w| w.text.chars().filter(|c| c.is_alphabetic()).count() >= 4)
        .count();
    let prose = wordlike as f32 > MAX_WORDS * body.len() as f32;
    let relation = text.contains(RELATIONS);
    let operator = text.contains(OPERATORS);
    let (x0, x1) = (body[0].x0, body[body.len() - 1].x1);
    let indented = x0 - left >= INDENT * width && (right - x1 >= INDENT * width || numbered);
    let is =
        !prose && ((relation && (indented || numbered)) || (numbered && (operator || indented)));
    is.then(|| {
        numbered
            .then(|| number(&words[words.len() - 1].text))
            .flatten()
    })
}

/// The formulas among a block's lines in a column `(left, right)`; consecutive formula
/// lines are one formula, numbered if one of them is.
pub fn detect(lines: &[Line], column: (f32, f32)) -> Vec<Formula> {
    let mut out: Vec<Formula> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let Some(number) = formula_line(l, column) else {
            continue;
        };
        match out.last_mut() {
            Some(f) if f.last + 1 == i && f.number.is_none() => {
                f.last = i;
                f.number = number;
            }
            _ => out.push(Formula {
                first: i,
                last: i,
                number,
            }),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::ocr::Word;

    /// A line of words placed at x positions (each word 10 per character wide).
    fn line(words: &[(&str, f32)]) -> Line {
        Line {
            words: words
                .iter()
                .map(|&(t, x)| Word {
                    text: t.into(),
                    x0: x,
                    y0: 0.0,
                    x1: x + 10.0 * t.chars().count() as f32,
                    y1: 20.0,
                    style: Default::default(),
                })
                .collect(),
        }
    }

    const COL: (f32, f32) = (0.0, 1000.0);

    #[test]
    fn numbered_and_centred_formulas() {
        let lines = [
            line(&[
                ("The", 0.0),
                ("energy", 40.0),
                ("of", 110.0),
                ("the", 140.0),
                ("system", 180.0),
                ("is", 250.0),
            ]),
            line(&[("E", 400.0), ("=", 420.0), ("mc2", 440.0), ("(3)", 970.0)]),
            line(&[
                ("where", 0.0),
                ("c", 60.0),
                ("is", 80.0),
                ("the", 110.0),
                ("speed", 150.0),
                ("of", 210.0),
                ("light.", 240.0),
            ]),
            line(&[
                ("x", 380.0),
                ("+", 400.0),
                ("y", 420.0),
                ("≤", 440.0),
                ("2z", 460.0),
            ]),
        ];
        let f = detect(&lines, COL);
        assert_eq!(
            f,
            vec![
                Formula {
                    first: 1,
                    last: 1,
                    number: Some("3".into())
                },
                Formula {
                    first: 3,
                    last: 3,
                    number: None
                },
            ]
        );
    }

    #[test]
    fn prose_and_flush_lines_are_not_formulas() {
        let lines = [
            // An in-text reference to an equation, and a relation in prose.
            line(&[
                ("as", 0.0),
                ("given", 30.0),
                ("by", 90.0),
                ("equation", 120.0),
                ("(3)", 970.0),
            ]),
            line(&[
                ("the", 0.0),
                ("value", 40.0),
                ("x", 100.0),
                ("=", 120.0),
                ("3", 140.0),
                ("holds", 160.0),
            ]),
            // A relation at the left margin, not set apart.
            line(&[("a", 0.0), ("=", 20.0), ("b", 40.0)]),
        ];
        assert!(detect(&lines, COL).is_empty());
        assert_eq!(number("(2.1a)").as_deref(), Some("2.1a"));
        assert_eq!(number("(a)"), None);
        assert_eq!(number("(1.)"), None);
    }
}
