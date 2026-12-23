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

/// A real word, for telling prose from math: 4+ letters, no capitals after the first, no
/// Greek (`where`, `Matrix`; not `βBsu`, `BasWs`).
fn wordlike(t: &str) -> bool {
    let letters: Vec<char> = t.chars().filter(|c| c.is_alphabetic()).collect();
    letters.len() >= 4
        && letters[1..].iter().all(|c| !c.is_uppercase())
        && !letters.iter().any(|c| ('\u{370}'..='\u{3FF}').contains(c))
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
    let wordlike = body.iter().filter(|w| wordlike(&w.text)).count();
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

/// How a line looks to the region search.
#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Prose,
    /// Not prose, set apart or with math symbols: a fragment of a formula (`Xa βXu`).
    Math,
    /// A formula line by itself (`formula_line`), with its number.
    Anchor(Option<String>),
    /// An equation number alone at the right (`(3)`).
    Number(String),
}

/// Indentation from the column's left edge that sets a fragment apart (share of width).
const FRAGMENT_INDENT: f32 = 0.05;

fn kind(l: &Line, (left, right): (f32, f32)) -> Kind {
    // A list item (`○ Amplitude = 0`, `• x = 1`) is not a formula.
    if l.words
        .first()
        .is_some_and(|w| w.text.starts_with(['○', '•', '●', '▪', '◦', '■', '□', '–']))
    {
        return Kind::Prose;
    }
    if let Some(n) = formula_line(l, (left, right)) {
        return Kind::Anchor(n);
    }
    let words = &l.words;
    let width = right - left;
    if words.is_empty() || width <= 0.0 {
        return Kind::Prose;
    }
    if words.len() == 1
        && let Some(n) = number(&words[0].text)
        && words[0].x0 - left >= 0.5 * width
    {
        return Kind::Number(n);
    }
    let wordlike = words.iter().filter(|w| wordlike(&w.text)).count();
    let prose = wordlike as f32 > MAX_WORDS * words.len() as f32;
    let text = l.text();
    let symbols = text.contains(RELATIONS)
        || text.contains(OPERATORS)
        || text
            .chars()
            .any(|c| ('\u{391}'..='\u{3C9}').contains(&c) || "∑∏∫√∞∈∉⊂⊆∪∩⊗⊕∇".contains(c));
    let apart = words[0].x0 - left >= FRAGMENT_INDENT * width;
    if !prose && apart && (symbols || words.len() <= 6) {
        Kind::Math
    } else {
        Kind::Prose
    }
}

/// The formula regions of a page: runs of consecutive non-prose lines in reading order,
/// across blocks (born-digital layout puts a fraction's lines, a matrix's rows and the
/// number `(3)` in blocks of their own), with a formula line among them, or a lone number
/// beside math. `region[b][l]` is the region of line `l` of block `b`; `numbers[r]` its
/// printed number.
pub struct Regions {
    pub region: Vec<Vec<Option<usize>>>,
    pub numbers: Vec<Option<String>>,
}

pub fn regions(page: &[&[Line]]) -> Regions {
    let columns: Vec<Option<(f32, f32)>> = (0..page.len()).map(|b| column(page, b)).collect();
    let flat: Vec<(usize, usize, Kind)> = page
        .iter()
        .enumerate()
        .flat_map(|(b, lines)| {
            let col = columns[b];
            lines
                .iter()
                .enumerate()
                .map(move |(i, l)| (b, i, col.map_or(Kind::Prose, |c| kind(l, c))))
        })
        .collect();
    let mut region: Vec<Vec<Option<usize>>> = page.iter().map(|b| vec![None; b.len()]).collect();
    let mut numbers = Vec::new();
    let mut i = 0;
    while i < flat.len() {
        if flat[i].2 == Kind::Prose {
            i += 1;
            continue;
        }
        let start = i;
        // A numbered line closes its formula: (5) and (6) one under the other are two.
        while i < flat.len() && flat[i].2 != Kind::Prose {
            let closes = matches!(flat[i].2, Kind::Number(_) | Kind::Anchor(Some(_)));
            i += 1;
            if closes {
                break;
            }
        }
        let run = &flat[start..i];
        let anchored = run.iter().any(|r| matches!(r.2, Kind::Anchor(_)));
        let numbered = run.iter().any(|r| matches!(r.2, Kind::Number(_)));
        let math = run.iter().filter(|r| r.2 == Kind::Math).count();
        if !(anchored || numbered && math >= 1) {
            continue;
        }
        // A chart's axis: tick values and a rotated label, a character per line.
        let ticks = run
            .iter()
            .filter(|(b, l, _)| {
                let t = page[*b][*l].text();
                t.chars().filter(|c| c.is_alphanumeric()).count() <= 1
                    || t.split_whitespace()
                        .all(|w| w.chars().all(|c| c.is_ascii_digit()))
            })
            .count();
        if run.len() >= 6 && 2 * ticks > run.len() {
            continue;
        }
        let number = run.iter().find_map(|r| match &r.2 {
            Kind::Anchor(Some(n)) | Kind::Number(n) => Some(n.clone()),
            _ => None,
        });
        for (b, l, _) in run {
            region[*b][*l] = Some(numbers.len());
        }
        numbers.push(number);
    }
    beside(page, &mut region);
    Regions { region, numbers }
}

/// A formula's left part read as a block of its own, beside the rest on the same row
/// (`Pressure (load) = ρ` left of its fractions, OCR's blocks side by side): a block of one
/// line ending in a relation sign (among its last two words), just left of a region line and
/// sharing its row (half the lower height or more), joins that region, whatever its words;
/// left out, it would start the paragraph after the formula.
fn beside(page: &[&[Line]], region: &mut [Vec<Option<usize>>]) {
    let span = |l: &Line| {
        let y0 = l.words.iter().map(|w| w.y0).fold(f32::MAX, f32::min);
        let y1 = l.words.iter().map(|w| w.y1).fold(f32::MIN, f32::max);
        (y0, y1)
    };
    let mut joins = Vec::new();
    for (b, lines) in page.iter().enumerate() {
        for (i, l) in lines.iter().enumerate() {
            // A block of this one line, its relation among its last two words (`… = ε`).
            let n = l.words.len();
            if region[b][i].is_some()
                || lines.len() != 1
                || n == 0
                || !l.words[n.saturating_sub(2)..]
                    .iter()
                    .any(|w| w.text.contains(RELATIONS))
            {
                continue;
            }
            let (y0, y1) = span(l);
            let right = l.words[n - 1].x1;
            let joined = page.iter().enumerate().find_map(|(c, other)| {
                (c != b).then_some(())?;
                other.iter().enumerate().find_map(|(j, m)| {
                    let r = region[c][j]?;
                    let (m0, m1) = span(m);
                    let overlap = y1.min(m1) - y0.max(m0);
                    // Left of the formula's line, close to it.
                    let gap = m.words.first()?.x0 - right;
                    (overlap >= 0.5 * (y1 - y0).min(m1 - m0)
                        && (0.0..=4.0 * (y1 - y0)).contains(&gap))
                    .then_some(r)
                })
            });
            if let Some(r) = joined {
                joins.push((b, i, r));
            }
        }
    }
    // A fraction's numerators or denominators read as a line of their own just above or
    // below the formula line in its block (`Ax Ax` over `= ρ … = ρ …`), half of it or
    // more over the formula line's width (a line from the margin is not), close to it (a gap
    // of 0.3 line heights at most), no paragraph number, not ending a sentence or a word
    // broken at the line's end (a chemical name run over two lines): short, they join it.
    let xs = |l: &Line| (l.words[0].x0, l.words[l.words.len() - 1].x1);
    for (b, lines) in page.iter().enumerate() {
        for (i, l) in lines.iter().enumerate() {
            let Some(r) = region[b][i] else { continue };
            if l.words.is_empty() {
                continue;
            }
            let (x0, x1) = xs(l);
            for j in [i.wrapping_sub(1), i + 1] {
                let Some(m) = lines.get(j) else { continue };
                if region[b][j].is_some() || m.words.is_empty() || m.words.len() > 4 {
                    continue;
                }
                let (m0, m1) = xs(m);
                let overlap = m1.min(x1) - m0.max(x0);
                // Close to the formula line: a numerator sits on the fraction bar, a line of
                // text a line's gap away.
                let ((ly0, ly1), (my0, my1)) = (span(l), span(m));
                let gap = if j < i { ly0 - my1 } else { my0 - ly1 };
                let close = gap <= 0.3 * (ly1 - ly0).min(my1 - my0);
                let numbered = m.words[0].text.starts_with('[')
                    && m.words[0].text[1..].starts_with(|c: char| c.is_ascii_digit());
                if overlap >= 0.5 * (m1 - m0)
                    && close
                    && !numbered
                    && !m.text().trim_end().ends_with([':', '.', '-'])
                {
                    joins.push((b, j, r));
                }
            }
        }
    }
    for (b, i, r) in joins {
        region[b][i] = Some(r);
    }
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
    fn multi_line_formula_across_blocks() {
        let prose = |y: f32| {
            let mut l = line(&[
                ("The", 0.0),
                ("model", 40.0),
                ("is", 100.0),
                ("given", 130.0),
                ("below", 190.0),
                ("here", 250.0),
            ]);
            l.words
                .iter_mut()
                .for_each(|w| (w.y0, w.y1) = (y, y + 20.0));
            l
        };
        let long = line(&[
            ("aaaa", 0.0),
            ("bbbb", 100.0),
            ("cccc", 300.0),
            ("dddd", 500.0),
            ("eeee", 700.0),
            ("ffff", 960.0),
        ]);
        // A fraction: numerator, `X =` with the bar, denominator, the number on its own.
        let b0 = vec![prose(0.0), long.clone()];
        let b1 = vec![line(&[("Xa", 400.0), ("βXu", 450.0)])];
        let b2 = vec![line(&[
            ("X", 300.0),
            ("=", 320.0),
            ("Bsa", 340.0),
            ("Bna", 400.0),
        ])];
        let b3 = vec![line(&[("(3)", 965.0)])];
        let b4 = vec![prose(200.0), long];
        let page: Vec<&[Line]> = vec![&b0, &b1, &b2, &b3, &b4];
        let r = regions(&page);
        assert_eq!(r.numbers, vec![Some("3".to_string())]);
        assert_eq!(
            (r.region[1][0], r.region[2][0], r.region[3][0]),
            (Some(0), Some(0), Some(0))
        );
        assert_eq!((r.region[0][0], r.region[4][0]), (None, None));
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

    #[test]
    fn a_formula_s_left_part_read_apart_joins_it() {
        let at = |words: &[(&str, f32)], y: f32| {
            let mut l = line(words);
            for w in &mut l.words {
                w.y0 += y;
                w.y1 += y;
            }
            l
        };
        let full = |y: f32| {
            at(
                &[
                    ("the", 0.0),
                    ("force", 200.0),
                    ("applied", 400.0),
                    ("is", 700.0),
                    ("given", 850.0),
                    ("below", 930.0),
                ],
                y,
            )
        };
        let prose = [full(0.0)];
        // The fractions, read as a block of their own.
        let fractions = [
            // Its numerators, a line of their own.
            at(&[("Ax", 610.0), ("Ax", 700.0)], 82.0),
            at(
                &[("A", 600.0), ("=", 640.0), ("x", 680.0), ("(3)", 970.0)],
                100.0,
            ),
        ];
        // Its left part, a named quantity: prose by its words.
        let left = [at(
            &[
                ("Pressure", 300.0),
                ("(load)", 430.0),
                ("=", 520.0),
                ("e", 550.0),
            ],
            105.0,
        )];
        let after = [full(200.0)];
        let page: Vec<&[Line]> = vec![&prose, &fractions, &left, &after];
        let r = regions(&page);
        assert_eq!(r.region[1][1], Some(0));
        assert_eq!(r.region[1][0], Some(0), "the numerators join it");
        assert_eq!(r.region[2][0], Some(0), "the left part joins the formula");
        assert_eq!(r.region[0][0], None);
        assert_eq!(r.region[3][0], None);
        // A short line a line's gap above the formula is text, not its numerators.
        let fractions = [
            at(&[("Table", 610.0), ("headers", 700.0)], 60.0),
            at(
                &[("A", 600.0), ("=", 640.0), ("x", 680.0), ("(3)", 970.0)],
                100.0,
            ),
        ];
        let page: Vec<&[Line]> = vec![&prose, &fractions, &after];
        let r = regions(&page);
        assert_eq!(r.region[1][1], Some(0));
        assert_eq!(r.region[1][0], None, "a line's gap away");
    }
}
